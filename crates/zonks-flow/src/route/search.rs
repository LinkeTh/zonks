//! The windowed Hanan-grid A* search with heading-aware states.
use super::*;
use std::collections::hash_map::Entry;

/// A queued state in the order the search takes them: lowest score first;
/// among equal scores the deepest state (the highest cost), which keeps grid
/// plateaus from being explored breadth-first; then the lowest state. The
/// fields compare as integers in this order: scores and costs are sums of
/// lengths and never negative, so their bit patterns order as
/// `f64::total_cmp` orders them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Queue {
    /// The complement of the score's bits: greater for a lower score.
    score: u64,
    /// The cost's bits.
    cost: u64,
    /// The complement of the state: greater for a lower state.
    state: u64,
}
impl Queue {
    fn new(score: f64, cost: f64, state: usize) -> Self {
        debug_assert!(
            score.is_sign_positive() && cost.is_sign_positive(),
            "a negative score {score} or cost {cost}"
        );
        Self {
            score: !score.to_bits(),
            cost: cost.to_bits(),
            state: !(state as u64),
        }
    }
    fn cost(self) -> f64 {
        f64::from_bits(self.cost)
    }
    fn state(self) -> usize {
        !self.state as usize
    }
}

/// A state taken from the queue, with the cost it was queued at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reached {
    cost: f64,
    state: usize,
}

/// Route search expansions per charge of the work meter.
const METER_BATCH: usize = 256;

/// Give short searches time to finish, then bound the cost of checking
/// whether the target is enclosed by obstacles or committed tracks.
const TARGET_PROBE_AFTER: usize = 4096;
const TARGET_PROBE_VERTICES: usize = 512;

/// The diagnostic code of a search the target probe ended: the target is
/// unreachable in the search window. A full search would have reached the
/// same conclusion only by exhausting its forward component, and might have
/// met an expansion cap, the state cap or the budget first. So routing's
/// callers answer it as they answer a cap (the banded and staircase
/// fallbacks), and it leaves routing as `no-visibility-path`
/// (`routing::with_edge`).
pub(crate) const PROBE_UNREACHABLE: &str = "probe-unreachable";

/// Whether a failed search's code leads routing's callers to their
/// fallbacks (the staircase and banded routes): an expansion cap, the state
/// cap, or the target probe. A search that exhausted its grid without a cap
/// (`no-visibility-path`) does not.
pub(crate) fn fallback_eligible(code: &str) -> bool {
    matches!(code, "search-state-cap" | "expansion-cap" | PROBE_UNREACHABLE)
}

/// The target probe's failure of an attempt, if it ended so. Only the
/// probe's failure is carried to later attempts: where the probe never
/// fires, a search behaves as it did without it, caps included (a cap a
/// wider window or a retry overwrote stays overwritten).
pub(super) fn eligible<T>(result: &Result<T, LayoutError>) -> Option<Diagnostic> {
    match result {
        Err(LayoutError::SearchExhausted(d)) if d.code == PROBE_UNREACHABLE => Some(d.clone()),
        _ => None,
    }
}

/// A later attempt's result after an `earlier` target probe failure (a
/// narrower window): a later failure that would not lead to
/// the fallbacks reports the probe's, so the probe, which cuts a search
/// short of the cap that led there without it, never takes a fallback
/// away. Successes and every other error stand.
pub(super) fn keep_eligible<T>(earlier: Option<Diagnostic>, result: Result<T, LayoutError>) -> Result<T, LayoutError> {
    match (earlier, result) {
        (Some(d), Err(LayoutError::SearchExhausted(later))) if !fallback_eligible(&later.code) => Err(LayoutError::SearchExhausted(d)),
        (_, result) => result,
    }
}

impl Router {
    /// Search progressively wider windows, including lanes along committed tracks.
    pub(super) fn searched(
        &mut self,
        space: &RoutingSpace,
        edge: Option<EdgeId>,
        start: Point,
        end: Point,
        entry: Option<Point>,
        exit: Option<Point>,
    ) -> Result<Vec<Point>, LayoutError> {
        // Most residual routes are local: search a window around the
        // endpoints first and widen it before searching the whole scope.
        // A window the target probe finds sealed widens like any window
        // without a path; only an exhausted budget ends the search. A
        // window's fallback-eligible failure outlives the wider windows'.
        let mut earlier = None;
        let reach = start.distance(end);
        let base = (reach * 0.25).max(self.clearance * 8.0);
        let span = Rect::new(start.x.min(end.x), start.y.min(end.y), (start.x - end.x).abs(), (start.y - end.y).abs());
        for margin in [base, base * 4.0] {
            let window = intersection(span.inflate(margin), space.region);
            if window.contains_rect(space.region) {
                break;
            }
            self.work.sparse_searches += 1;
            match self.search(space, edge, window, start, end, entry, exit) {
                Ok(path) => return Ok(path),
                Err(LayoutError::BudgetExhausted(d)) => {
                    return Err(LayoutError::BudgetExhausted(d));
                }
                failed => {
                    if earlier.is_none() {
                        earlier = eligible(&failed);
                    }
                }
            }
        }
        self.work.complete_searches += 1;
        let result = self.search(space, edge, space.region, start, end, entry, exit);
        keep_eligible(earlier, result)
    }
    #[expect(clippy::too_many_arguments)]
    pub(super) fn search(
        &mut self,
        space: &RoutingSpace,
        edge: Option<EdgeId>,
        window: Rect,
        start: Point,
        end: Point,
        inbound: Option<Point>,
        outbound: Option<Point>,
    ) -> Result<Vec<Point>, LayoutError> {
        // Coordinate lines: the window border, both endpoints, obstacle
        // borders, and a parallel lane on each side of committed tracks.
        let c = self.clearance;
        let mut xs = vec![window.x, window.right(), start.x, end.x];
        let mut ys = vec![window.y, window.bottom(), start.y, end.y];
        space.obstacles.query(window, |i| {
            if space.applies(i, edge) {
                let r = space.obstacles.rect(i);
                xs.extend([r.x, r.right()]);
                ys.extend([r.y, r.bottom()]);
            }
            false
        });
        // Grid lines come from tracks touching the window; the move tests
        // also see tracks within the grid's tolerance beyond it (a grid line
        // may lie up to EPSILON outside the window). A search from its
        // segment's source stub or to its target stub may share another
        // connector's run out of or into the same (merged) port, its trunk:
        // the tracks ending at that port (`Trunks`). The search queries the
        // tracks only here, so the amortized index serves it (nothing below
        // depends on the order the tracks are visited in).
        let mut tracks = TrackLines::default();
        let trunks = Trunks::new(self.docks, start, end);
        let [mut departures, mut arrivals] = [TrackLines::default(), TrackLines::default()];
        // Other routes' tracks off the trunks: a move beside one, closer
        // than the separation, runs a hair beside it (`SideLines`). Ports
        // packed beside the route's own docks are exempt: their routes'
        // runs out of the port pass the route's own anyway (`beside_own`).
        let mut crowded = SideLines::default();
        let mut packed: Vec<Point> = vec![];
        for dock in self.docks.into_iter().flatten() {
            space.stubs_near(Rect::new(dock.point.x, dock.point.y, 0.0, 0.0).inflate(c), |p, q| {
                if p.distance(dock.point) > EPSILON && self.beside_own(p, q) {
                    packed.push(p);
                }
                false
            });
        }
        let from_packed = |a: Point, b: Point| packed.iter().any(|p| p.distance(a) <= EPSILON || p.distance(b) <= EPSILON);
        space.tracks_near(window.inflate(2.0 * EPSILON), |i, a, b| {
            if touches(segment_bounds(a, b), window) {
                for p in [a, b] {
                    xs.extend([p.x - c, p.x + c]);
                    ys.extend([p.y - c, p.y + c]);
                }
            }
            match trunks.of(a, b) {
                Trunk::Departure => departures.add(a, b),
                Trunk::Arrival => arrivals.add(a, b),
                Trunk::No => {
                    tracks.add(a, b);
                    if edge.is_none_or(|e| space.owners[i] != Some(e)) && !from_packed(a, b) {
                        crowded.add(a, b);
                    }
                }
            }
            false
        });
        // Other ends' dock-to-stub runs not yet routed, reaching a clearance
        // past the stub: their routes will start there, so a move across
        // one (or through its stub) costs a crossing.
        let mut stubs = TrackLines::default();
        // Their port lines beyond the stub, up to the first item: a move
        // along one, or beside it within a clearance, takes the run its
        // route leaves on (`SideLines`).
        let mut ports = SideLines::default();
        space.stubs_near(window, |p, q| {
            let bounds = segment_bounds(p, q);
            if self.own_stub(p, q, start, end) || p.distance(q) <= EPSILON {
                return false;
            }
            if !space.tracks_near(bounds, |_, a, b| shared_length(p, q, a, b) > EPSILON) {
                let d = p.distance(q);
                stubs.add(p, Point::new(q.x + (q.x - p.x) / d * c, q.y + (q.y - p.y) / d * c));
                if !self.beside_own(p, q) {
                    ports.add(q, port_reach(space, window, p, q));
                }
            }
            false
        });
        // Other connectors' planned runs still to come cost a crossing.
        let mut pending = TrackLines::default();
        space.pending_near(edge, window, |p, q| {
            pending.add(p, q);
            false
        });
        // The route's own dock-to-stub runs (`at_docks`), reaching a
        // clearance past the stub: crossing one is a route crossing itself.
        let mut own = TrackLines::default();
        for dock in self.docks.into_iter().flatten() {
            let (p, q) = (dock.point, dock.stub);
            let d = p.distance(q);
            if d > EPSILON {
                own.add(p, Point::new(q.x + (q.x - p.x) / d * c, q.y + (q.y - p.y) / d * c));
            }
        }
        for lines in [&mut tracks, &mut departures, &mut arrivals, &mut stubs, &mut pending, &mut own] {
            lines.sort();
        }
        ports.sort();
        crowded.sort();
        let lines = |mut v: Vec<f64>, low: f64, high: f64| {
            v.retain(|x| *x >= low - EPSILON && *x <= high + EPSILON);
            v.sort_by(f64::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < EPSILON);
            v
        };
        let xs = lines(xs, window.x, window.right());
        let ys = lines(ys, window.y, window.bottom());
        for lines in [&mut tracks, &mut departures, &mut arrivals, &mut stubs, &mut pending, &mut own] {
            lines.index(&xs, &ys);
        }
        let (nx, ny) = (xs.len(), ys.len());
        self.work.peak_grid_vertices = self.work.peak_grid_vertices.max(nx.saturating_mul(ny));
        let find = |v: &[f64], x: f64| v.iter().position(|y| (*y - x).abs() < EPSILON);
        let (Some(sx), Some(sy), Some(tx), Some(ty)) = (find(&xs, start.x), find(&ys, start.y), find(&xs, end.x), find(&ys, end.y)) else {
            return Err(LayoutError::SearchExhausted(Diagnostic::new(
                "no-visibility-path",
                "An endpoint lies outside the search window",
            )));
        };
        let (source, target) = (sy * nx + sx, ty * nx + tx);
        let mut scratch = std::mem::take(&mut self.scratch);
        let result = self.explore(
            space,
            edge,
            &mut scratch,
            window,
            (&xs, &ys, [&tracks, &departures, &arrivals, &stubs, &pending, &own]),
            [&ports, &crowded],
            trunks.headings,
            [source, target],
            [start, end],
            [inbound, outbound],
        );
        self.scratch = scratch;
        result
    }
    /// The A* search of `search` on the window's grid lines `xs` and `ys`,
    /// past the committed `tracks` and along the merged ports' trunks
    /// (`departures`, `arrivals`) only as `Trunks` allows, in its
    /// `headings`.
    #[expect(clippy::too_many_arguments)]
    fn explore(
        &mut self,
        space: &RoutingSpace,
        edge: Option<EdgeId>,
        scratch: &mut Scratch,
        window: Rect,
        (xs, ys, [tracks, departures, arrivals, stubs, pending, own]): (&[f64], &[f64], [&TrackLines; 6]),
        [ports, crowded]: [&SideLines; 2],
        headings: [Option<Point>; 2],
        [source, target]: [usize; 2],
        [start, end]: [Point; 2],
        [inbound, outbound]: [Option<Point>; 2],
    ) -> Result<Vec<Point>, LayoutError> {
        let c = self.clearance;
        let separation = c * SEPARATION;
        let (nx, ny) = (xs.len(), ys.len());
        let vertex = |x: usize, y: usize| y * nx + x;
        let point = |v: usize| Point::new(xs[v % nx], ys[v / nx]);
        // States carry the travel heading (+x, -x, +y, -y, none): bends cost,
        // and turning back along the same line is never a move.
        const NONE: usize = 4;
        let bend_cost = c * 3.0;
        let crossing_cost = c * self.crossing_cost;
        // The distance plus the fewest bends a state needs to reach the
        // target: none straight ahead (or anywhere on its line without a
        // heading), one beside its way ahead or across its heading, two
        // behind off its line, three behind on it (turning back is never a
        // move: off the line, back, and onto it again).
        let estimate = |p: Point, heading: usize| {
            let (dx, dy) = (end.x - p.x, end.y - p.y);
            let (off_x, off_y) = (dx.abs() > EPSILON, dy.abs() > EPSILON);
            let bends = if heading == NONE {
                usize::from(off_x && off_y)
            } else {
                let (along, across, ahead) = match heading {
                    0 => (off_x, off_y, dx > 0.0),
                    1 => (off_x, off_y, dx < 0.0),
                    2 => (off_y, off_x, dy > 0.0),
                    _ => (off_y, off_x, dy < 0.0),
                };
                match (along, across) {
                    (false, false) => 0,
                    (false, true) => 1,
                    (true, false) => 3 * usize::from(!ahead),
                    (true, true) => 1 + usize::from(!ahead),
                }
            };
            p.distance(end) + bends as f64 * bend_cost
        };
        // Large grids (long connectors across dense layouts) search greedily:
        // an inflated estimate trades optimality for far fewer expansions.
        let greed = if nx * ny > GREEDY_CELLS { GREED } else { 1.0 };
        // The inflated estimate overrates far states, so a cheaper way often
        // reaches a state after its expansion: reopening it each time
        // expanded each state about eight times on `medium1` forced to a
        // grid. Without reopening (`Router::reopen`) a state keeps the way
        // it was first expanded from: the route may cost a little more.
        let close = greed > 1.0 && !self.reopen;
        let initial = source * 5 + NONE;
        let directed = space.directed(edge);
        let Scratch {
            best,
            moves_seen,
            queue,
            blockers,
        } = scratch;
        // Moves stay within EPSILON of the window, and `blocked` meets
        // obstacles within EPSILON of a move: with a margin well above the
        // rounding of these coordinates, these cover every one it tests.
        let margin = slack(window);
        space.blockers(edge, window.inflate(margin), &mut blockers.rects);
        blockers.margin = margin;
        blockers.reset(nx, ny);
        // States are `vertex * 5 + heading`; move keys `vertex * 4 + heading`
        // for directed edges, `vertex * 2 + axis` otherwise.
        best.reset(nx * ny * 5);
        moves_seen.reset(nx * ny * if directed { 4 } else { 2 });
        queue.clear();
        best.update(initial, (0.0, usize::MAX, Trunk::No, false), |_| true);
        queue.push(Queue::new(estimate(start, NONE), 0.0, initial));
        // The move from vertex `v` to its neighbour `next` along `travel`: a
        // grid edge is reached from up to four headings, so its obstacles and
        // tracks are tested once per search (directed edges cross open
        // borders one way only). `None` when blocked, else its congestion
        // and the trunk it runs along.
        // `(x, y)` and `(bx, by)` are the grid columns and rows of `v` and `next`.
        let mut crossed: Vec<f64> = Vec::new();
        let mut verdict = |v: usize, next: usize, travel: usize, [(x, y), (bx, by)]: [(usize, usize); 2], tests: &mut usize| {
            let key = if directed {
                v * 4 + travel
            } else {
                v.min(next) * 2 + usize::from(travel >= 2)
            };
            moves_seen.get_or_insert_with(key, || {
                let (a, b) = (Point::new(xs[x], ys[y]), Point::new(xs[bx], ys[by]));
                let line = if travel < 2 { (false, y) } else { (true, x) };
                // The move's lower grid lines start the track scans.
                let low = (x.min(bx), y.min(by));
                if blockers.blocked(line, xs, ys, a, b, tests) {
                    return None;
                }
                let mut congestion = 0.0;
                crossed.clear();
                let mut cross = |p: Point, q: Point| {
                    if proper_crossing(a, b, p, q) {
                        let at = if travel < 2 { p.x } else { p.y };
                        if !crossed.iter().any(|&k: &f64| (k - at).abs() < EPSILON) {
                            crossed.push(at);
                            congestion += crossing_cost;
                        }
                    }
                };
                let shared = tracks.near(a, b, low, |p, q| {
                    cross(p, q);
                    shared_length(a, b, p, q) > EPSILON
                });
                if shared {
                    return None;
                }
                // Its dock-to-stub run (short of the clearance past the
                // stub) becomes that end's track: no move runs along it.
                let along_stub = stubs.near(a, b, low, |p, q| {
                    cross(p, q);
                    let d = p.distance(q);
                    let stub = Point::new(q.x - (q.x - p.x) / d * c, q.y - (q.y - p.y) / d * c);
                    shared_length(a, b, p, stub) > EPSILON
                });
                if along_stub {
                    return None;
                }
                pending.near(a, b, low, |p, q| {
                    cross(p, q);
                    false
                });
                // A move across its own run, or to or from a point on it
                // (half a crossing each: a route passing through a grid
                // vertex there pays one), save its search's ends.
                let mut touches = 0;
                own.near(a, b, low, |p, q| {
                    cross(p, q);
                    for m in [a, b] {
                        if m.distance(start) > EPSILON && m.distance(end) > EPSILON && proper_touch(m, a, b, p, q) {
                            touches += 1;
                        }
                    }
                    false
                });
                let mut along = |lines: &TrackLines| {
                    let mut shares = false;
                    lines.near(a, b, low, |p, q| {
                        cross(p, q);
                        shares |= shared_length(a, b, p, q) > EPSILON;
                        false
                    });
                    shares
                };
                let trunk = match (along(departures), along(arrivals)) {
                    (false, false) => Trunk::No,
                    (true, false) => Trunk::Departure,
                    (false, true) => Trunk::Arrival,
                    (true, true) => return None,
                };
                let beside = ports.beside(a, b, c) * PORT_LINE_COST + crowded.beside(a, b, separation) * CROWDED_COST;
                Some((congestion + touches as f64 * crossing_cost / 2.0 + beside, trunk))
            })
        };
        let mut finish = None;
        let mut since_start = 0;

        while let Some(queued) = queue.pop() {
            let entry = Reached {
                cost: queued.cost(),
                state: queued.state(),
            };
            // The trunk of the move that reached this state (its heading
            // names the move; a stored state's move was not blocked).
            let (cost, from, incoming, closed) = best.get(entry.state).expect("a queued state is stored");
            if entry.cost > cost + EPSILON || closed {
                continue;
            }
            if self.remaining == 0 {
                return Err(LayoutError::BudgetExhausted(Diagnostic::new(
                    "route-search-budget",
                    "Orthogonal search exhausted its expansion budget",
                )));
            }
            since_start += 1;
            if since_start == TARGET_PROBE_AFTER {
                // Reverse reachability is an optimistic test: check moves in
                // their forward direction (some group borders are one-way)
                // and the final dock heading. Ignore intermediate headings
                // and costs. Exhausting even this relaxed component proves
                // the source cannot reach the target in this window. On
                // hitting the probe limit, A* continues from its frontier.
                let mut reached = rustc_hash::FxHashSet::default();
                let mut frontier = vec![target];
                reached.insert(target);
                let mut possible = false;
                'probe: while let Some(next) = frontier.pop() {
                    let (bx, by) = (next % nx, next / nx);
                    let b = point(next);
                    for (travel, pred) in [
                        (0usize, bx.checked_sub(1).map(|x| (x, by))),
                        (1, (bx + 1 < nx).then_some((bx + 1, by))),
                        (2, by.checked_sub(1).map(|y| (bx, y))),
                        (3, (by + 1 < ny).then_some((bx, by + 1))),
                    ] {
                        let Some((x, y)) = pred else { continue };
                        let v = vertex(x, y);
                        let a = point(v);
                        if reached.contains(&v) || (next == target && outbound.is_some_and(|d| opposite(delta(a, b), d))) {
                            continue;
                        }
                        if verdict(v, next, travel, [(x, y), (bx, by)], &mut self.work.obstacle_tests).is_none() {
                            continue;
                        }
                        reached.insert(v);
                        if reached.len() >= TARGET_PROBE_VERTICES || v == source {
                            possible = true;
                            break 'probe;
                        }
                        frontier.push(v);
                    }
                }
                // Its own code: a full search could instead have met a cap
                // or the budget first, which its callers answer with
                // fallbacks (`PROBE_UNREACHABLE`).
                if !possible {
                    return Err(LayoutError::SearchExhausted(Diagnostic::new(
                        PROBE_UNREACHABLE,
                        "The target is enclosed in the search window",
                    )));
                }
            }
            if close {
                best.update(entry.state, (cost, from, incoming, true), |_| true);
            }
            self.remaining -= 1;
            self.expanded += 1;
            if self.expanded.is_multiple_of(METER_BATCH) {
                crate::meter::charge(METER_BATCH as u64, crate::meter::Stage::Routing)?;
            }
            let v = entry.state / 5;
            let current = entry.state % 5;
            if v == target {
                finish = Some(entry.state);
                break;
            }
            let (x, y) = (v % nx, v / nx);
            let a = Point::new(xs[x], ys[y]);
            let mut moves = [None; 4];
            if x + 1 < nx {
                moves[0] = Some((x + 1, y));
            }
            if x > 0 {
                moves[1] = Some((x - 1, y));
            }
            if y + 1 < ny {
                moves[2] = Some((x, y + 1));
            }
            if y > 0 {
                moves[3] = Some((x, y - 1));
            }
            for (travel, next) in moves.into_iter().enumerate() {
                let Some((bx, by)) = next else {
                    continue;
                };
                let next = vertex(bx, by);
                let b = Point::new(xs[bx], ys[by]);
                let step = delta(a, b);
                if (current != NONE && travel == current ^ 1)
                    || (current == NONE && inbound.is_some_and(|d| opposite(d, step)))
                    || (next == target && outbound.is_some_and(|d| opposite(step, d)))
                {
                    continue;
                }
                let Some((congestion, trunk)) = verdict(v, next, travel, [(x, y), (bx, by)], &mut self.work.obstacle_tests) else {
                    continue;
                };
                // Along a trunk only towards its port (arriving) or away from
                // it (departing), and only as one run with it: a departure
                // from the source stub on, an arrival straight on to the
                // target stub. The route then shares that run with the
                // trunk's connector, as merged ports do, and nothing else.
                let heading = |k: usize| headings[k].is_some_and(|d| d.x * step.x + d.y * step.y > 0.0);
                let ok = match trunk {
                    Trunk::No => true,
                    Trunk::Departure => heading(0) && (v == source || incoming == Trunk::Departure),
                    Trunk::Arrival => heading(1),
                };
                if !ok || (incoming == Trunk::Arrival && travel != current) {
                    continue;
                }
                let bend = if current != NONE && current / 2 != travel / 2 { bend_cost } else { 0.0 };
                let cost = entry.cost + a.distance(b) + bend + congestion;
                let state = next * 5 + travel;
                if best.update(state, (cost, entry.state, trunk, false), |&(old, .., closed)| {
                    !closed && cost + EPSILON < old
                }) {
                    // A search that outgrows its state cap failed, like one
                    // without a path; the repair loop can still revise space.
                    if best.len() > self.grid_limit {
                        return Err(LayoutError::SearchExhausted(Diagnostic::new(
                            "search-state-cap",
                            "The route search stored more grid states than the vertex budget",
                        )));
                    }
                    queue.push(Queue::new(cost + greed * estimate(b, travel), cost, state));
                }
            }
        }
        let Some(mut state) = finish else {
            return Err(LayoutError::SearchExhausted(Diagnostic::new(
                "no-visibility-path",
                "No route in the current scope geometry; revise space or attachment sides",
            )));
        };
        let mut path = vec![];
        loop {
            path.push(point(state / 5));
            if state == initial {
                break;
            }
            state = best.get(state).expect("a path's state is stored").1;
        }
        path.reverse();
        simplify(&mut path);
        Ok(path)
    }
}
/// Which merged port's trunk a committed track belongs to, for a search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Trunk {
    /// An ordinary track: no move runs along it.
    #[default]
    No,
    /// A run out of the source port: followed straight from the source stub.
    Departure,
    /// A run into the target port: joined towards the port, then followed
    /// straight to the target stub.
    Arrival,
}
/// The trunks a search may share: tracks ending at its segment's source
/// port when it starts at that dock's stub, or at the target port when it
/// ends at the target dock's stub (`Router::at_docks`), with the heading
/// along each trunk away from the source port and towards the target port.
struct Trunks {
    ports: [Option<Point>; 2],
    headings: [Option<Point>; 2],
}
impl Trunks {
    fn new(docks: [Option<Dock>; 2], start: Point, end: Point) -> Self {
        let at = |dock: Option<Dock>, stub: Point| dock.filter(|d| d.stub.distance(stub) <= EPSILON);
        let (source, target) = (at(docks[0], start), at(docks[1], end));
        Self {
            ports: [source.map(|d| d.point), target.map(|d| d.point)],
            headings: [source.map(|d| delta(d.point, d.stub)), target.map(|d| delta(d.stub, d.point))],
        }
    }
    fn of(&self, a: Point, b: Point) -> Trunk {
        let ends = |port: Option<Point>| port.is_some_and(|p| p.distance(a) <= EPSILON || p.distance(b) <= EPSILON);
        if ends(self.ports[0]) {
            Trunk::Departure
        } else if ends(self.ports[1]) {
            Trunk::Arrival
        } else {
            Trunk::No
        }
    }
}
/// A search's tables, kept across searches to reuse their allocations.
#[derive(Default)]
pub(crate) struct Scratch {
    /// Per state: its best cost, the state it was reached from, the trunk
    /// of the move that reached it and whether it was expanded for good
    /// (`Router::reopen`).
    best: Table<(f64, usize, Trunk, bool)>,
    /// Per grid edge (and heading, for directed edges): the move's
    /// congestion and trunk, `None` when it is blocked.
    moves_seen: Table<Option<(f64, Trunk)>>,
    queue: BinaryHeap<Queue>,
    blockers: Blockers,
}
#[cfg(test)]
impl Scratch {
    /// Zero exactly when the tables hold no allocation.
    pub(super) fn capacity(&self) -> usize {
        let Self {
            best,
            moves_seen,
            queue,
            blockers,
        } = self;
        best.dense.capacity()
            + best.map.capacity()
            + moves_seen.dense.capacity()
            + moves_seen.map.capacity()
            + queue.capacity()
            + blockers.rects.capacity()
            + blockers.lines.capacity()
            + blockers.pool.capacity()
    }
}
/// Key ranges up to this size are tables in a stamped vector; larger ones
/// (grids of millions of cells, where a search visits a small part) in a
/// hash map. A table of this size (32-byte entries) holds about 16.8 MB.
const DENSE_KEYS: usize = 1 << 19;
/// One search's values by key below a bound known when it starts, kept
/// across searches: a vector whose entries count only when stamped with the
/// current search, or a hash map for large bounds. Searches only look keys
/// up, never iterate them, so both behave alike.
#[derive(Default)]
struct Table<V> {
    dense: Vec<(u32, V)>,
    search: u32,
    /// The values of a search with a large bound (`sparse`).
    map: FxHashMap<usize, V>,
    sparse: bool,
    /// Keys stored in the current search.
    len: usize,
}
impl<V: Copy + Default> Table<V> {
    /// Forgets every value for a search with keys below `bound`.
    fn reset(&mut self, bound: usize) {
        self.len = 0;
        if bound > DENSE_KEYS {
            self.sparse = true;
            self.map.clear();
            return;
        }
        self.sparse = false;
        if self.dense.len() < bound {
            self.dense.resize(bound, (0, V::default()));
        }
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            self.dense.fill((0, V::default()));
            self.search = 1;
        }
    }
    fn get(&self, key: usize) -> Option<V> {
        if self.sparse {
            return self.map.get(&key).copied();
        }
        let (search, value) = self.dense[key];
        (search == self.search).then_some(value)
    }
    /// Stores `value` under `key` when the key has no value yet or
    /// `replaces` holds for the stored one, in one lookup; whether it stored.
    fn update(&mut self, key: usize, value: V, replaces: impl FnOnce(&V) -> bool) -> bool {
        if self.sparse {
            match self.map.entry(key) {
                Entry::Vacant(slot) => {
                    slot.insert(value);
                    self.len += 1;
                    true
                }
                Entry::Occupied(mut slot) => {
                    let stored = replaces(slot.get());
                    if stored {
                        slot.insert(value);
                    }
                    stored
                }
            }
        } else {
            let entry = &mut self.dense[key];
            if entry.0 != self.search {
                *entry = (self.search, value);
                self.len += 1;
                true
            } else if replaces(&entry.1) {
                entry.1 = value;
                true
            } else {
                false
            }
        }
    }
    fn get_or_insert_with(&mut self, key: usize, value: impl FnOnce() -> V) -> V {
        if self.sparse {
            return match self.map.entry(key) {
                Entry::Occupied(slot) => *slot.get(),
                Entry::Vacant(slot) => {
                    self.len += 1;
                    *slot.insert(value())
                }
            };
        }
        let entry = &mut self.dense[key];
        if entry.0 != self.search {
            *entry = (self.search, value());
            self.len += 1;
        }
        entry.1
    }
    fn len(&self) -> usize {
        self.len
    }
}
/// A search window's obstacles (`RoutingSpace::blockers`) with lazily built
/// lists of those near each grid line, so a move tests the obstacles
/// `RoutingSpace::blocked` would test, in the same order, without a tree query.
#[derive(Default)]
struct Blockers {
    rects: Vec<(Rect, Envelope, Crossing)>,
    /// How far beyond a grid line an obstacle may lie and still be tested.
    margin: f64,
    /// Per row, then per column: the list's range in `pool`, once built.
    lines: Vec<Option<(u32, u32)>>,
    rows: usize,
    pool: Vec<u32>,
}
impl Blockers {
    fn reset(&mut self, columns: usize, rows: usize) {
        self.lines.clear();
        self.lines.resize(rows + columns, None);
        self.rows = rows;
        self.pool.clear();
    }
    /// `RoutingSpace::blocked` for the move `a -> b` along row `line.1`
    /// (`line.0` false) or column `line.1` of the grid `xs`, `ys`.
    fn blocked(&mut self, (vertical, line): (bool, usize), xs: &[f64], ys: &[f64], a: Point, b: Point, tests: &mut usize) -> bool {
        let slot = if vertical { self.rows + line } else { line };
        let (from, len) = match self.lines[slot] {
            Some(range) => range,
            None => {
                // Every obstacle within a generous tolerance of the line.
                let at = if vertical { xs[line] } else { ys[line] };
                let from = self.pool.len();
                for (k, (_, envelope, _)) in self.rects.iter().enumerate() {
                    let (low, high) = envelope.across(vertical);
                    if low <= at + self.margin && high + self.margin >= at {
                        self.pool.push(k as u32);
                    }
                }
                let range = (from as u32, (self.pool.len() - from) as u32);
                self.lines[slot] = Some(range);
                range
            }
        };
        let bounds = segment_bounds(a, b);
        self.pool[from as usize..(from + len) as usize].iter().any(|&k| {
            let (r, envelope, border) = self.rects[k as usize];
            if !envelope.touches(bounds) {
                return false;
            }
            *tests += 1;
            match border {
                Crossing::Border(relation) => relation.blocks(r, a, b),
                Crossing::Area => r.intersects_segment(a, b),
            }
        })
    }
}
/// Search grids with more cells than this weight the estimate by `GREED`.
const GREEDY_CELLS: usize = 10_000;
const GREED: f64 = 1.1;
/// A search window's committed tracks by orientation, for the move tests:
/// horizontal tracks sorted by y, vertical ones by x (so a move finds its
/// neighbours by binary search instead of a tree query; long tracks make
/// tree boxes overlap), anything else scanned.
#[derive(Default)]
pub(super) struct TrackLines {
    horizontal: Vec<(f64, Point, Point)>,
    vertical: Vec<(f64, Point, Point)>,
    other: Vec<(Point, Point)>,
    /// Per grid row, then per grid column: where a scan of the horizontal
    /// (vertical) tracks from that line starts (`index`).
    from: Vec<usize>,
    rows: usize,
}
impl TrackLines {
    pub(super) fn add(&mut self, a: Point, b: Point) {
        if (a.y - b.y).abs() < EPSILON {
            self.horizontal.push((a.y, a, b));
        }
        if (a.x - b.x).abs() < EPSILON {
            self.vertical.push((a.x, a, b));
        }
        if (a.y - b.y).abs() >= EPSILON && (a.x - b.x).abs() >= EPSILON {
            self.other.push((a, b));
        }
    }
    pub(super) fn sort(&mut self) {
        self.horizontal.sort_by(|p, q| p.0.total_cmp(&q.0));
        self.vertical.sort_by(|p, q| p.0.total_cmp(&q.0));
    }
    /// The scans' starts on the sorted tracks for the grid lines `xs`, `ys`.
    pub(super) fn index(&mut self, xs: &[f64], ys: &[f64]) {
        let start = |lines: &[(f64, Point, Point)], low: f64| lines.partition_point(|l| l.0 < low - EPSILON);
        self.rows = ys.len();
        self.from.clear();
        self.from.extend(ys.iter().map(|&y| start(&self.horizontal, y)));
        self.from.extend(xs.iter().map(|&x| start(&self.vertical, x)));
    }
    /// Visits (at least) every track whose bounds touch the move `a -> b`'s
    /// bounds, as `RoutingSpace::tracks_near` would; stops on true. The
    /// move runs on the indexed grid (`index`) from column `low.0` and row
    /// `low.1` on.
    pub(super) fn near(&self, a: Point, b: Point, low: (usize, usize), mut visit: impl FnMut(Point, Point) -> bool) -> bool {
        let r = segment_bounds(a, b);
        let near = |p: Point, q: Point| touches(segment_bounds(p, q), r);
        let mut scan = |lines: &[(f64, Point, Point)], from: usize, high: f64| {
            lines[from..]
                .iter()
                .take_while(|l| l.0 <= high + EPSILON)
                .any(|&(_, p, q)| near(p, q) && visit(p, q))
        };
        scan(&self.horizontal, self.from[low.1], r.bottom())
            || scan(&self.vertical, self.from[self.rows + low.0], r.right())
            || self.other.iter().any(|&(p, q)| near(p, q) && visit(p, q))
    }
}

/// What a move along an unrouted port's line, or beside it within a
/// clearance, costs per unit of its length (`SideLines`).
const PORT_LINE_COST: f64 = 1.0;
/// What a move beside another route's committed track, closer than the
/// separation (`SEPARATION`), costs per unit of its length (`SideLines`).
/// The Hanan grid holds obstacle borders a fraction of a pixel from a
/// track, which tie with the track's clearance line: a hundredth of the
/// length decides such ties without steering searches far. Only a run beside
/// a track for over 3,000 units outweighs a crossing (`CROSSING_COST`); at a
/// tenth, an 1,800-unit run beside one traded for five crossings
/// (fuzz-elk-random-710, base layout), at a whole unit per unit the suite
/// lost crossings elsewhere too.
const CROWDED_COST: f64 = 0.01;

/// Axis-parallel lines a move pays for running along or beside:
/// - the lines of the ports whose routes are still to come, from their stub
///   outward to the first item (or the search window): the route of such a
///   port leaves along its line, so another route running along it, or
///   beside it closer than a clearance, takes that route's way out of its
///   port (it must then turn off its lane, or run a hair beside the other);
/// - other routes' committed tracks (off merged ports' trunks): a move
///   beside one closer than the separation reads as one line with it (a
///   move along one is blocked anyway).
#[derive(Default)]
pub(super) struct SideLines {
    /// Horizontal lines by y, vertical ones by x, with their extent along.
    horizontal: Vec<(f64, f64, f64)>,
    vertical: Vec<(f64, f64, f64)>,
}
impl SideLines {
    /// The line from `stub` to `reach` (one axis apart; others are left out).
    fn add(&mut self, stub: Point, reach: Point) {
        if (stub.y - reach.y).abs() < EPSILON {
            self.horizontal.push((stub.y, stub.x.min(reach.x), stub.x.max(reach.x)));
        } else if (stub.x - reach.x).abs() < EPSILON {
            self.vertical.push((stub.x, stub.y.min(reach.y), stub.y.max(reach.y)));
        }
    }
    fn sort(&mut self) {
        self.horizontal.sort_by(|p, q| p.0.total_cmp(&q.0));
        self.vertical.sort_by(|p, q| p.0.total_cmp(&q.0));
    }
    /// The length of the move `a`-`b` that runs along a line or beside it
    /// closer than `clearance` (summed over the lines).
    fn beside(&self, a: Point, b: Point, clearance: f64) -> f64 {
        let (lines, at, low, high) = if (a.y - b.y).abs() < EPSILON {
            (&self.horizontal, a.y, a.x.min(b.x), a.x.max(b.x))
        } else if (a.x - b.x).abs() < EPSILON {
            (&self.vertical, a.x, a.y.min(b.y), a.y.max(b.y))
        } else {
            return 0.0;
        };
        let near = clearance - EPSILON;
        let from = lines.partition_point(|l| l.0 <= at - near);
        lines[from..]
            .iter()
            .take_while(|l| l.0 < at + near)
            .map(|&(_, lo, hi)| (high.min(hi) - low.max(lo)).max(0.0))
            .sum()
    }
}

/// Where the line of the port docked at `dock` with its stub at `stub`
/// meets the first fixed obstacle beyond the stub, or leaves `window`.
fn port_reach(space: &RoutingSpace, window: Rect, dock: Point, stub: Point) -> Point {
    let d = dock.distance(stub);
    let u = Point::new((stub.x - dock.x) / d, (stub.y - dock.y) / d);
    // How far the line runs before it leaves the window.
    let exit = |p: f64, v: f64, lo: f64, hi: f64| {
        if v > EPSILON {
            (hi - p) / v
        } else if v < -EPSILON {
            (lo - p) / v
        } else {
            f64::INFINITY
        }
    };
    let mut far = exit(stub.x, u.x, window.x, window.right())
        .min(exit(stub.y, u.y, window.y, window.bottom()))
        .max(0.0);
    let end = Point::new(stub.x + u.x * far, stub.y + u.y * far);
    space.obstacles.query(segment_bounds(stub, end), |i| {
        if space.tags[i] != Tag::Fixed {
            return false;
        }
        let r = space.obstacles.rect(i);
        // Only a rectangle the line runs into, not one it grazes.
        let (across, lo, hi, near, far_side) = if u.x.abs() > u.y.abs() {
            (stub.y, r.y, r.bottom(), r.x, r.right())
        } else {
            (stub.x, r.x, r.right(), r.y, r.bottom())
        };
        if across <= lo + EPSILON || across >= hi - EPSILON {
            return false;
        }
        let (p, v) = if u.x.abs() > u.y.abs() { (stub.x, u.x) } else { (stub.y, u.y) };
        let entry = if v > 0.0 { near - p } else { p - far_side };
        if entry >= -EPSILON {
            far = far.min(entry.max(0.0));
        }
        false
    });
    Point::new(stub.x + u.x * far, stub.y + u.y * far)
}

/// Whether `m`, an end of the move `a`-`b`, lies inside the run `p`-`q`
/// (short of its ends) with the move across it, not along it.
fn proper_touch(m: Point, a: Point, b: Point, p: Point, q: Point) -> bool {
    let horizontal = |d: Point| d.x.abs() > d.y.abs();
    let inside = |v: f64, lo: f64, hi: f64| v > lo.min(hi) + EPSILON && v < lo.max(hi) - EPSILON;
    match (horizontal(delta(p, q)), horizontal(delta(a, b))) {
        (true, false) => (m.y - p.y).abs() <= EPSILON && inside(m.x, p.x, q.x),
        (false, true) => (m.x - p.x).abs() <= EPSILON && inside(m.y, p.y, q.y),
        _ => false,
    }
}

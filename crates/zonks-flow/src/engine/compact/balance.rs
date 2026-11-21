//! Balancing across the flow after the compaction. The compaction moves
//! every part as far toward the start as it can, so a part with free space
//! there ends at the drawing's edge however far its connectors run. The
//! balance moves each set of parts that translate together (a node with its
//! docked runs, markers and labels; a route's run; a group with its title
//! and outermost members) toward the runs its connectors continue in, in
//! either direction, pushing the sets in its way: parts whose along-flow
//! spans meet keep their order and gaps (the compaction's constraints), no
//! group changes its width and nothing leaves the drawing's extent.
use super::*;
use rustc_hash::FxHashSet;
use std::collections::VecDeque;

/// Visits per initially movable set before the pass stops (each move
/// shortens the routes).
const MAX_MOVES: usize = 40;
const BALANCE_SKIPPED: &str = "balance-skipped";

/// Balance `best`'s scene (its stairs slid again) when that shortens its
/// routes, stays valid and gets no more crossings or bends. A pass that
/// gives up, also on the work budget (`meter::optional`), keeps the scene
/// and records why (`balance-skipped`).
pub(in crate::engine) fn balance(graph: &MeasuredGraph, options: &LayoutOptions, best: &mut Candidate, reserve: u64) -> Result<(), LayoutError> {
    if options.lanes {
        return Ok(());
    }
    // A balance not kept for its flattened steps (a flatten may lengthen the
    // routes the moves shortened) is tried again without them.
    for flatten in [true, false] {
        let result = crate::meter::optional(crate::meter::Stage::Improvement, reserve, || {
            balanced(graph, options, &best.scene, flatten)
        })?;
        let Some(result) = result else {
            best.diagnostics
                .push(Diagnostic::new(BALANCE_SKIPPED, "The balance gave up: it ran out of work budget"));
            return Ok(());
        };
        let (outcome, flattened) = result?;
        let (trial, metrics) = match outcome {
            // Flattens can move the moves' sets back where they were.
            Outcome::Unchanged | Outcome::Skipped(_) if flattened => continue,
            Outcome::Unchanged => return Ok(()),
            Outcome::Skipped(d) => {
                best.diagnostics.push(d);
                return Ok(());
            }
            Outcome::Compacted(trial, metrics) => (trial, *metrics),
        };
        let m = &mut best.metrics;
        let shorter = metrics.route_length + EPSILON < m.route_length;
        let straighter = metrics.bends < m.bends && metrics.route_length <= m.route_length + EPSILON;
        if metrics.crossings <= m.crossings && metrics.bends <= m.bends && (shorter || straighter) {
            m.crossings = metrics.crossings;
            m.bends = metrics.bends;
            m.route_length = metrics.route_length;
            m.area = metrics.area;
            best.scene = trial;
            return Ok(());
        }
        if !flattened {
            break;
        }
    }
    Ok(())
}

/// The balanced scene (its Z steps flattened under `flatten`) and
/// whether a step was flattened.
fn balanced(graph: &MeasuredGraph, options: &LayoutOptions, scene: &LayoutScene, flatten: bool) -> Result<(Outcome, bool), LayoutError> {
    let clearance = options.edge_clearance;
    let transposed = options.direction.horizontal();
    let framed;
    let scene = if transposed {
        framed = transpose(scene);
        &framed
    } else {
        scene
    };
    let mut f = features(graph, options, scene, transposed);
    // The hugs let a group's start side follow its members toward the
    // start; here the groups stay and their outermost members with them.
    let hugs = std::mem::take(&mut f.hugs);
    let Some(arcs) = constraints(&f, clearance)? else {
        return Ok((
            Outcome::Skipped(Diagnostic::new(BALANCE_SKIPPED, "The balance gave up: too many constraints")),
            false,
        ));
    };
    let (shift, flattened) = moves(&f, &hugs, &arcs, clearance, flatten)?;
    // A flattened step's runs share a line, closer than their separation.
    let flat = |i: usize, j: usize| {
        i.abs_diff(j) == 1 && step(&f, i.min(j)) && (f.parts[i].bounds.x - shift[i] - f.parts[j].bounds.x + shift[j]).abs() <= 1e-6
    };
    debug_assert!(
        (arcs.iter().enumerate()).all(|(j, a)| a.iter().all(|&(i, gap)| shift[i] <= shift[j] + gap + 1e-6 || flat(i, j))),
        "the balance broke a constraint"
    );
    if shift.iter().all(|d| d.abs() <= EPSILON) {
        return Ok((Outcome::Unchanged, flattened));
    }
    let mut trial = apply(scene, &f, &shift, clearance);
    // A flattened step leaves its two bends on one line.
    for e in &mut trial.edges {
        if e.points.windows(2).any(|w| w[0].distance(w[1]) <= EPSILON) {
            crate::geometry::simplify(&mut e.points);
        }
    }
    let width = crate::components::content_bounds(scene).inflate(clearance).width;
    let wider = trial.bounds.width > width + EPSILON
        || (trial.groups.iter().zip(&scene.groups)).any(|(new, old)| new.bounds.width > old.bounds.width + EPSILON);
    if wider {
        return Ok((
            Outcome::Skipped(Diagnostic::new(BALANCE_SKIPPED, "The balanced scene is wider")),
            flattened,
        ));
    }
    let mut trial = if transposed { transpose(&trial) } else { trial };
    // Moved runs can free stairs the pass after routing could not slide.
    crate::routing::stairs::flatten(graph, clearance, &mut trial);
    match validate::built(graph, options, &trial) {
        Ok(()) => {
            let mut metrics = QualityMetrics::default();
            measure(&trial, &mut metrics)?;
            Ok((Outcome::Compacted(trial, Box::new(metrics)), flattened))
        }
        Err(error @ LayoutError::WorkLimit(_)) => Err(error),
        Err(error) => {
            debug_assert!(
                !matches!(error, LayoutError::Internal(_)),
                "the balance broke an engine invariant: {error}"
            );
            Ok((
                Outcome::Skipped(Diagnostic::new(BALANCE_SKIPPED, format!("The balanced scene is invalid: {error}"))),
                flattened,
            ))
        }
    }
}

/// The parts that translate together and what holds them.
struct Sets {
    /// Each part's set.
    of: Vec<usize>,
    members: Vec<Vec<usize>>,
    /// Each set's runs with the run of another set its route continues in.
    links: Vec<Vec<(usize, usize)>>,
    /// Each set's least and largest total move toward the end that keeps it
    /// within the drawing's extent.
    low: Vec<f64>,
    high: Vec<f64>,
}

impl Sets {
    /// Parts held at no gap both ways (ties, overlaps, rigid pairs) form a
    /// set, and so do a group's sides, its title and its outermost members
    /// (`hugs`): a group translates whole, hugging its content.
    fn new(f: &Features, hugs: &[(usize, usize)], arcs: &Arcs) -> Self {
        let parts = &f.parts;
        let n = parts.len();
        let mut root: Vec<usize> = (0..n).collect();
        fn find(root: &mut [usize], mut i: usize) -> usize {
            while root[i] != i {
                root[i] = root[root[i]];
                i = root[i];
            }
            i
        }
        let mut join = |a: usize, b: usize| {
            let (a, b) = (find(&mut root, a), find(&mut root, b));
            root[a.max(b)] = a.min(b);
        };
        let zero: FxHashSet<(usize, usize)> = (arcs.iter().enumerate())
            .flat_map(|(j, a)| a.iter().filter(|a| a.1 == 0.0).map(move |a| (j, a.0)))
            .collect();
        for (j, a) in arcs.iter().enumerate() {
            for &(i, gap) in a {
                if gap == 0.0 && zero.contains(&(i, j)) {
                    join(i, j);
                }
            }
        }
        for (k, p) in parts.iter().enumerate() {
            if let Part::Title(i) = p.part {
                join(k, f.sides[i].0);
            }
        }
        for &(left, right) in &f.sides {
            join(left, right);
        }
        // A member's extent: a nested group's from its left to its right side.
        let extent = |member: usize| match parts[member].part {
            Part::GroupLeft(i) => (parts[member].bounds.x, parts[f.sides[i].1].bounds.right()),
            _ => (parts[member].bounds.x, parts[member].bounds.right()),
        };
        let mut groups: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        for &(member, left) in hugs {
            let (a, b) = extent(member);
            let (first, last) = groups.entry(left).or_insert((a, b));
            *first = first.min(a);
            *last = last.max(b);
        }
        for &(member, left) in hugs {
            let ((a, b), (first, last)) = (extent(member), groups[&left]);
            if a <= first + EPSILON || b >= last - EPSILON {
                join(member, left);
            }
        }
        let mut of = vec![usize::MAX; n];
        let mut members: Vec<Vec<usize>> = Vec::new();
        for p in 0..n {
            let r = find(&mut root, p);
            if of[r] == usize::MAX {
                of[r] = members.len();
                members.push(Vec::new());
            }
            of[p] = of[r];
            members[of[p]].push(p);
        }
        let count = members.len();
        let start = parts.iter().map(|p| p.bounds.x).fold(f64::INFINITY, f64::min);
        let end = (parts.iter().map(|p| p.bounds.right())).fold(f64::NEG_INFINITY, f64::max);
        let mut low = vec![f64::NEG_INFINITY; count];
        let mut high = vec![f64::INFINITY; count];
        for (p, &s) in parts.iter().zip(&of) {
            low[s] = low[s].max(start - p.bounds.x);
            high[s] = high[s].min(end - p.bounds.right());
        }
        let mut links: Vec<Vec<(usize, usize)>> = vec![Vec::new(); count];
        let mut previous: Option<(usize, usize)> = None;
        for (k, p) in parts.iter().enumerate() {
            let Part::Segment(edge, ..) = p.part else {
                continue;
            };
            if let Some((e, r)) = previous
                && e == edge
                && of[r] != of[k]
            {
                links[of[r]].push((r, k));
                links[of[k]].push((k, r));
            }
            previous = Some((edge, k));
        }
        Sets {
            of,
            members,
            links,
            low,
            high,
        }
    }
}

/// Sets reached by a push.
const MAX_REACH: usize = 64;

/// Each feature's shift toward the start (as [`apply`] takes it). In turn,
/// each set with routes moves toward the median offset of the runs they
/// continue in, pushing the sets in its way (`arcs`: a part `j`'s
/// `(i, gap)` moves at most `gap` further toward the end than `i`) within
/// the drawing's extent, by the distance among those it tries that shortens the routes most.
/// Every move shortens the routes, and every state on the way satisfies the
/// constraints.
fn moves(f: &Features, hugs: &[(usize, usize)], arcs: &Arcs, clearance: f64, flatten: bool) -> Result<(Vec<f64>, bool), LayoutError> {
    let parts = &f.parts;
    let sets = Sets::new(f, hugs, arcs);
    let count = sets.members.len();
    let mut incoming: Arcs = vec![Vec::new(); parts.len()];
    for (j, a) in arcs.iter().enumerate() {
        for &(i, gap) in a {
            incoming[i].push((j, gap));
        }
    }
    let x = |p: usize| parts[p].bounds.x;
    let mut moved = vec![0.0; count];
    let movable: Vec<bool> = sets.links.iter().map(|l| !l.is_empty()).collect();
    let mut queue: VecDeque<usize> = (0..count).filter(|&s| movable[s]).collect();
    let mut queued = movable.clone();
    let mut budget = MAX_MOVES * queue.len();
    // The push distance of each reached set, and the reached sets by it.
    let mut reached = vec![f64::INFINITY; count];
    let mut order: Vec<(usize, f64)> = Vec::new();
    let mut heap = BinaryHeap::new();
    let mut offsets = Vec::new();
    let mut work = 0;
    // Each set's pushes toward the end and toward the start (`push_arcs`),
    // built when the set is first reached that way.
    let mut pushes: [Vec<Option<Pushes>>; 2] = [vec![None; count], vec![None; count]];
    while let Some(s) = queue.pop_front() {
        queued[s] = false;
        if budget == 0 {
            break;
        }
        budget -= 1;
        offsets.clear();
        offsets.extend((sets.links[s].iter()).map(|&(r, q)| x(q) + moved[sets.of[q]] - x(r) - moved[s]));
        offsets.sort_by(f64::total_cmp);
        let k = offsets.len();
        // The median; between two, the move closest to none.
        let target = if k % 2 == 1 {
            offsets[k / 2]
        } else {
            0.0_f64.clamp(offsets[k / 2 - 1], offsets[k / 2])
        };
        if target.abs() <= EPSILON {
            continue;
        }
        let (sign, along, pushes) = if target > 0.0 {
            (1.0, arcs, &mut pushes[0])
        } else {
            (-1.0, &incoming, &mut pushes[1])
        };
        // Shortest push distances from `s` (Dijkstra): moving `s` by `d`
        // moves a set reached at `g` by `d - g`.
        let mut limit = target.abs();
        heap.push(Entry(s, 0.0));
        while let Some(Entry(u, g)) = heap.pop() {
            if g >= limit {
                break;
            }
            if reached[u] < f64::INFINITY {
                continue;
            }
            if order.len() == MAX_REACH {
                // The sets reached beyond move no further than this one.
                limit = g;
                break;
            }
            reached[u] = g;
            order.push((u, g));
            let room = if sign > 0.0 { sets.high[u] - moved[u] } else { moved[u] - sets.low[u] };
            limit = limit.min(g + room.max(0.0));
            let (arcs_of_u, to) = pushes[u].get_or_insert_with(|| push_arcs(&sets, along, u));
            work += *arcs_of_u;
            for &(v, gap) in to.iter() {
                let slack = (gap + sign * (moved[v] - moved[u])).max(0.0);
                if reached[v] == f64::INFINITY && g + slack < limit {
                    heap.push(Entry(v, g + slack));
                }
            }
        }
        heap.clear();
        // The distance that shortens the routes most: where a route of `s`
        // straightens, or as far as the push goes.
        let gain = |d: f64| {
            let mut gain = 0.0;
            for &(u, g) in order.iter().take_while(|&&(_, g)| g < d) {
                for &(r, q) in &sets.links[u] {
                    let v = sets.of[q];
                    let other = (d - reached[v]).max(0.0);
                    if other > 0.0 && v < u {
                        continue;
                    }
                    let o = x(q) + moved[v] - x(r) - moved[u];
                    gain += o.abs() - (o + sign * (other - (d - g))).abs();
                }
            }
            gain
        };
        // Each candidate visits the reached sets' links.
        let visits = order.len() + (order.iter()).map(|&(u, _)| sets.links[u].len()).sum::<usize>();
        let mut best = (EPSILON, 0.0);
        for d in (offsets.iter().map(|o| sign * o)).filter(|&d| d > EPSILON && d < limit).chain([limit]) {
            work += visits;
            let g = gain(d);
            if g > best.0 {
                best = (g, d);
            }
        }
        let d = best.1;
        for &(u, g) in &order {
            if g < d {
                moved[u] += sign * (d - g);
                let neighbours = (sets.members[u].iter())
                    .flat_map(|&m| arcs[m].iter().chain(&incoming[m]).map(|a| sets.of[a.0]))
                    .chain(sets.links[u].iter().map(|&(_, q)| sets.of[q]));
                for t in neighbours {
                    if movable[t] && !queued[t] {
                        queued[t] = true;
                        queue.push_back(t);
                    }
                }
            }
        }
        for (u, _) in order.drain(..) {
            reached[u] = f64::INFINITY;
        }
        if work >= 1 << 16 {
            crate::meter::charge(work as u64 / crate::meter::CHECKS_PER_UNIT, crate::meter::Stage::Improvement)?;
            work = 0;
        }
    }
    let (w, flattened) = if flatten {
        flatten_steps(f, &sets, arcs, &incoming, clearance, &mut moved)
    } else {
        (0, false)
    };
    work += w;
    crate::meter::charge(work as u64 / crate::meter::CHECKS_PER_UNIT, crate::meter::Stage::Improvement)?;
    Ok((sets.of.iter().map(|&s| -moved[s]).collect(), flattened))
}

/// A set's arcs counted over its members, and the other sets they reach
/// with the least gap to each, in set order.
type Pushes = (usize, Vec<(usize, f64)>);

/// The pushes of set `u` along `along` (`moves`): its members' arcs to
/// other sets, only the least gap to each (the push distance grows with the
/// gap, so the others never reach a set first).
fn push_arcs(sets: &Sets, along: &Arcs, u: usize) -> Pushes {
    let mut count = 0;
    let mut to = vec![];
    for &m in &sets.members[u] {
        count += along[m].len();
        to.extend((along[m].iter()).map(|&(i, gap)| (sets.of[i], gap)));
    }
    to.retain(|&(v, _)| v != u);
    to.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    to.dedup_by_key(|a| a.0);
    (count, to)
}

/// Flattens each Z step (`step`) whose one run's set can move onto the
/// other run's line on its own: within the drawing's extent, every
/// constraint of its parts but the step's own separation kept: a short step
/// (of at most two clearances) where that leaves fewer short steps, a wider
/// one where it leaves fewer bends and no new short step, and its routes
/// longer by no more than the step it removes. Returns
/// the work done and whether a step went flat.
fn flatten_steps(f: &Features, sets: &Sets, arcs: &Arcs, incoming: &Arcs, clearance: f64, moved: &mut [f64]) -> (usize, bool) {
    let parts = &f.parts;
    // Two clearances included: the compaction closes a step to that floor
    // (`steps`), and the moves stop a push there, short of the line.
    let short = |o: f64| o.abs() > EPSILON && o.abs() <= 2.0 * clearance + EPSILON;
    let is_step = |a: usize, b: usize| a.abs_diff(b) == 1 && step(f, a.min(b));
    let (mut work, mut any) = (0, false);
    for k in (0..parts.len().saturating_sub(1)).filter(|&k| step(f, k)) {
        for (r, q) in [(k, k + 1), (k + 1, k)] {
            let at = |p: usize, moved: &[f64]| parts[p].bounds.x + moved[sets.of[p]];
            let (s, o) = (sets.of[q], at(r, moved) - at(q, moved));
            if o.abs() <= EPSILON {
                break;
            }
            let m = moved[s] + o;
            if s == sets.of[r] || m < sets.low[s] - EPSILON || m > sets.high[s] + EPSILON {
                continue;
            }
            // `shift[i] <= shift[j] + gap`, shifts being the negated moves.
            let holds = |i: usize, j: usize, gap: f64| {
                let mv = |p: usize| {
                    if sets.of[p] == s { m } else { moved[sets.of[p]] }
                };
                (i, j) == (q, r) || (i, j) == (r, q) || mv(j) <= mv(i) + gap + EPSILON
            };
            let kept = sets.members[s].iter().all(|&a| {
                work += arcs[a].len() + incoming[a].len();
                arcs[a].iter().all(|&(i, gap)| holds(i, a, gap)) && incoming[a].iter().all(|&(j, gap)| holds(a, j, gap))
            });
            if !kept {
                continue;
            }
            // A link off its run's line is a step: two bends (one where a run
            // of zero height leaves a node's side; the scene's metrics decide).
            let (mut longer, mut steps, mut bends) = (0.0, 0_isize, 0_isize);
            for &(a, b) in &sets.links[s] {
                let before = at(b, moved) - at(a, moved);
                let after = before - o;
                longer += after.abs() - before.abs();
                bends += 2 * (isize::from(after.abs() > EPSILON) - isize::from(before.abs() > EPSILON));
                if is_step(a, b) {
                    steps += isize::from(short(after)) - isize::from(short(before));
                }
            }
            // A short step: fewer short steps. A longer one (the moves stop a
            // push at a step's own separation, and a later move can widen it
            // again): fewer bends without a new short step.
            let gains = if short(o) { steps < 0 } else { bends < 0 && steps <= 0 };
            if longer <= o.abs() + EPSILON && gains {
                moved[s] = m;
                any = true;
                break;
            }
        }
    }
    (work, any)
}

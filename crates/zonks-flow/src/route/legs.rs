//! Routes without a grid search: direct and L-shaped routes, staircases, and
//! band-by-band corridor legs.
use super::*;

impl Router {
    /// An unobstructed straight or L-shaped route that crosses no committed
    /// track, meets no other end's dock-to-stub run (a route still to come
    /// would cross it there) and crosses no other connector's pending run:
    /// an exact lower bound for length and bends.
    pub fn direct(
        &mut self,
        space: &RoutingSpace,
        edge: Option<EdgeId>,
        start: Point,
        end: Point,
        entry: Option<Point>,
        exit: Option<Point>,
    ) -> Option<Vec<Point>> {
        if !space.region.contains(start) || !space.region.contains(end) || space.interior(edge, start) || space.interior(edge, end) {
            return None;
        }
        if start.distance(end) <= EPSILON {
            return Some(vec![start]);
        }
        for corner in [Point::new(end.x, start.y), Point::new(start.x, end.y)] {
            let mut path = vec![start, corner, end];
            simplify(&mut path);
            let first = delta(path[0], path[1]);
            let last = delta(path[path.len() - 2], path[path.len() - 1]);
            if entry.is_some_and(|d| opposite(d, first)) || exit.is_some_and(|d| opposite(last, d)) {
                continue;
            }
            if path.windows(2).all(|p| {
                !space.blocked(edge, p[0], p[1], &mut self.work.obstacle_tests)
                    && !space.stubs_near(segment_bounds(p[0], p[1]), |dock, stub| !self.own_stub(dock, stub, start, end))
                    && !space.meets_pending(edge, p[0], p[1])
                    && !space.tracks_near(segment_bounds(p[0], p[1]), |_, a, b| {
                        proper_crossing(p[0], p[1], a, b) || shared_length(p[0], p[1], a, b) > EPSILON
                    })
                    && !space.crowds(edge, space.committed_len(), p[0], p[1], &[])
            }) {
                return Some(path);
            }
        }
        None
    }
    /// A three-segment route for a leg whose search grid is too large: out
    /// of `start` along its entry axis, across on one track, and into
    /// `end`. Tracks lie between the two ends, beside obstacles and
    /// committed tracks (at clearance) or midway; a track must clear every
    /// obstacle, never run along or within clearance of a committed track,
    /// and is chosen by fewest crossings, then nearest the middle.
    /// The track runs across the entry axis first; when that would reverse
    /// the entry (the leg arrives heading away), across the other axis.
    pub fn staircase(
        &mut self,
        space: &RoutingSpace,
        edge: Option<EdgeId>,
        start: Point,
        end: Point,
        entry: Option<Point>,
        exit: Option<Point>,
    ) -> Option<Vec<Point>> {
        let vertical = entry.is_none_or(|d| d.y.abs() >= d.x.abs());
        let first = self.stairs(space, edge, start, end, entry, exit, vertical);
        if first.as_ref().is_some_and(|(n, _)| *n == 0) {
            return first.map(|(_, p)| p);
        }
        let second = self.stairs(space, edge, start, end, entry, exit, !vertical);
        match (first, second) {
            (Some(a), Some(b)) if b.0 < a.0 => Some(b.1),
            (Some(a), _) => Some(a.1),
            (None, b) => b.map(|(_, p)| p),
        }
    }
    /// A leg across several rows of obstacles (a sparse long edge between
    /// far ranks), split at the free bands between those rows: a waypoint
    /// sits mid-band, interpolated between the ends across the flow, and
    /// each piece crosses one row with a search of at most `cap` expansions
    /// or a staircase. `SearchExhausted` (code `no-band-route`) when there
    /// is no band or a piece fails; an exhausted budget stays
    /// `BudgetExhausted`.
    #[expect(clippy::too_many_arguments)]
    pub fn banded(
        &mut self,
        space: &RoutingSpace,
        edge: Option<EdgeId>,
        start: Point,
        end: Point,
        entry: Option<Point>,
        exit: Option<Point>,
        cap: usize,
    ) -> Result<Vec<Point>, LayoutError> {
        let failed = || {
            LayoutError::SearchExhausted(Diagnostic::new(
                "no-band-route",
                "No route through the bands between the rows of a long connector",
            ))
        };
        let c = self.clearance;
        let vertical = entry.is_none_or(|d| d.y.abs() >= d.x.abs());
        let along = |p: Point| if vertical { p.y } else { p.x };
        let across = |p: Point| if vertical { p.x } else { p.y };
        let (lo, hi) = (along(start).min(along(end)), along(start).max(along(end)));
        let span = Rect::new(start.x.min(end.x), start.y.min(end.y), (start.x - end.x).abs(), (start.y - end.y).abs());
        let mut rows = Vec::new();
        space.obstacles.query(span, |i| {
            if space.applies(i, edge) {
                let r = space.obstacles.rect(i);
                rows.push(if vertical { (r.y - c, r.bottom() + c) } else { (r.x - c, r.right() + c) });
            }
            false
        });
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Free bands between the merged rows, strictly between the ends.
        let mut bands = Vec::new();
        let mut reach = lo;
        for (a, b) in rows {
            if a > reach + 2.0 * c && a < hi {
                bands.push((reach + a) / 2.0);
            }
            reach = reach.max(b);
        }
        bands.retain(|m| *m > lo + c && *m < hi - c);
        if bands.is_empty() {
            return Err(failed());
        }
        let ascending = along(end) >= along(start);
        if !ascending {
            bands.reverse();
        }
        let mut result = vec![start];
        let mut heading = entry;
        let stops: Vec<Point> = bands
            .iter()
            .map(|&m| {
                let t = (m - along(start)) / (along(end) - along(start));
                let x = across(start) + t * (across(end) - across(start));
                let at = |x: f64| {
                    if vertical { Point::new(x, m) } else { Point::new(m, x) }
                };
                // Off any obstacle or committed track, nearest first.
                (0..16)
                    .map(|k| x + c * if k % 2 == 0 { k as f64 / 2.0 } else { -(k as f64 + 1.0) / 2.0 })
                    .map(at)
                    .find(|p| {
                        space.region.contains(*p)
                            && !space.interior(edge, *p)
                            && !space.tracks_near(Rect::new(p.x - c / 2.0, p.y - c / 2.0, c, c), |_, _, _| true)
                    })
                    .unwrap_or(at(x))
            })
            .collect();
        let count = stops.len();
        for (i, stop) in stops.into_iter().chain([end]).enumerate() {
            let from = *result.last().unwrap();
            let out = (i == count).then_some(exit).flatten();
            // Every failure short of the budget, a cap or the target
            // probe's `PROBE_UNREACHABLE` alike, takes a staircase.
            let piece = match self.limited(cap, |r| r.path(space, edge, from, stop, heading, out)) {
                Ok(p) => p,
                Err(error @ LayoutError::BudgetExhausted(_)) => return Err(error),
                Err(_) => self.staircase(space, edge, from, stop, heading, out).ok_or_else(failed)?,
            };
            heading = piece
                .windows(2)
                .rev()
                .map(|w| delta(w[0], w[1]))
                .find(|d| d.x.abs() + d.y.abs() > EPSILON)
                .or(heading);
            result.extend(piece);
        }
        simplify(&mut result);
        Ok(result)
    }
    /// Staircases whose track runs at a fixed y (`vertical`: the ends are
    /// left and entered vertically) or a fixed x, with their crossings.
    #[expect(clippy::too_many_arguments)]
    fn stairs(
        &mut self,
        space: &RoutingSpace,
        edge: Option<EdgeId>,
        start: Point,
        end: Point,
        entry: Option<Point>,
        exit: Option<Point>,
        vertical: bool,
    ) -> Option<(usize, Vec<Point>)> {
        let c = self.clearance;
        // `along` reads the track's coordinate; tracks run across it.
        let along = |p: Point| if vertical { p.y } else { p.x };
        let (lo, hi) = (along(start).min(along(end)), along(start).max(along(end)));
        if hi - lo <= 2.0 * c {
            return None;
        }
        let band = Rect::new(start.x.min(end.x), start.y.min(end.y), (start.x - end.x).abs(), (start.y - end.y).abs());
        let mut tracks = vec![(lo + hi) / 2.0];
        space.obstacles.query(band, |i| {
            if space.applies(i, edge) {
                let r = space.obstacles.rect(i);
                let (a, b) = if vertical { (r.y, r.bottom()) } else { (r.x, r.right()) };
                tracks.extend([a - c, b + c]);
            }
            false
        });
        space.tracks_near(band, |_, a, b| {
            if along(a) == along(b) {
                tracks.extend([along(a) - c, along(a) + c]);
            }
            false
        });
        let mid = (lo + hi) / 2.0;
        tracks.retain(|t| *t > lo + c - EPSILON && *t < hi - c + EPSILON);
        tracks.sort_by(|a, b| (a - mid).abs().total_cmp(&(b - mid).abs()).then(a.total_cmp(b)));
        tracks.dedup_by(|a, b| (*a - *b).abs() <= EPSILON);
        let mut best: Option<(usize, Vec<Point>)> = None;
        for t in tracks {
            let (p, q) = if vertical {
                (Point::new(start.x, t), Point::new(end.x, t))
            } else {
                (Point::new(t, start.y), Point::new(t, end.y))
            };
            let mut path = vec![start, p, q, end];
            simplify(&mut path);
            if path.len() < 2 {
                continue;
            }
            let first = delta(path[0], path[1]);
            let last = delta(path[path.len() - 2], path[path.len() - 1]);
            if entry.is_some_and(|d| opposite(d, first)) || exit.is_some_and(|d| opposite(last, d)) {
                continue;
            }
            if !path.iter().all(|p| space.region.contains(*p))
                || path.windows(2).any(|w| space.blocked(edge, w[0], w[1], &mut self.work.obstacle_tests))
            {
                continue;
            }
            // No committed track along or within clearance of a segment.
            let crowded = path.windows(2).any(|w| {
                let (a, b) = (w[0], w[1]);
                let r = segment_bounds(a, b);
                let near = Rect::new(r.x - c, r.y - c, r.width + 2.0 * c, r.height + 2.0 * c);
                space.tracks_near(near, |_, u, v| {
                    let horizontal = (a.y - b.y).abs() < EPSILON;
                    let parallel = if horizontal {
                        (u.y - v.y).abs() < EPSILON
                            && (u.y - a.y).abs() < c - EPSILON
                            && u.x.max(v.x).min(a.x.max(b.x)) - u.x.min(v.x).max(a.x.min(b.x)) > EPSILON
                    } else {
                        (u.x - v.x).abs() < EPSILON
                            && (u.x - a.x).abs() < c - EPSILON
                            && u.y.max(v.y).min(a.y.max(b.y)) - u.y.min(v.y).max(a.y.min(b.y)) > EPSILON
                    };
                    parallel || shared_length(a, b, u, v) > EPSILON
                })
            });
            if crowded {
                continue;
            }
            let crossings = space.crossings(&path);
            if best.as_ref().is_none_or(|(n, _)| crossings < *n) {
                let done = crossings == 0;
                best = Some((crossings, path));
                if done {
                    break;
                }
            }
        }
        best
    }
}

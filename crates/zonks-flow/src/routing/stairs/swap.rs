//! Swaps: two routes that cross twice, each where a middle run of one cuts
//! a run beside the other's parallel middle run (two jogs taken in the
//! wrong order), exchange the lines of those two runs. The runs beside
//! them stretch or shorten and keep their directions, so neither route
//! gains a bend and both crossings go. A swap is taken only where its new
//! pieces are free as a slide's (`Stairs::blocked`; the partner's own
//! runs aside), keep the clearance from the partner's new route and from
//! their own route's other runs, cross the other routes no more often than
//! the removed pieces did, carry no label and keep the routes' portals on
//! their runs; removed pieces meet no group border.
use super::*;

/// A middle run moved onto another line: the route's new points, the
/// pieces it adds (with the end whose docking run a piece extends) and
/// the pieces it removes.
struct Shift {
    points: Vec<Point>,
    added: Vec<(Point, Point, Option<Endpoint>)>,
    removed: Vec<(Point, Point)>,
}

/// A route's ends and the least length of its first and last (docking)
/// runs: its markers' and a clearance.
#[derive(Clone, Copy)]
struct Ends {
    start: Endpoint,
    end: Endpoint,
    docking: (f64, f64),
}

/// Run `i` of `p` (not the first or last) moved onto the parallel line
/// through `to`, where the runs beside it keep their directions and a
/// docking run keeps its least length.
fn shift(p: &[Point], i: usize, to: Point, ends: Ends) -> Option<Shift> {
    let Ends { start, end, docking } = ends;
    let n = p.len().checked_sub(1)?;
    if i == 0 || i + 1 >= n {
        return None;
    }
    let vertical = (p[i].x - p[i + 1].x).abs() <= EPSILON;
    let moved = |q: Point| {
        if vertical { Point::new(to.x, q.y) } else { Point::new(q.x, to.y) }
    };
    let (a, b) = (moved(p[i]), moved(p[i + 1]));
    let d = crate::route::delta;
    if !same_direction(d(p[i - 1], p[i]), d(p[i - 1], a)) || !same_direction(d(p[i + 1], p[i + 2]), d(b, p[i + 2])) {
        return None;
    }
    let mut added = vec![(a, b, None)];
    let mut removed = vec![(p[i], p[i + 1])];
    // The run before ends at `a`, the run after starts at `b`.
    if (i == 1 && p[0].distance(a) + EPSILON < docking.0) || (i + 2 == n && p[n].distance(b) + EPSILON < docking.1) {
        return None;
    }
    if p[i - 1].distance(a) > p[i - 1].distance(p[i]) {
        added.push((p[i], a, (i == 1).then_some(start)));
    } else {
        removed.push((a, p[i]));
    }
    if p[i + 2].distance(b) > p[i + 2].distance(p[i + 1]) {
        added.push((b, p[i + 1], (i + 2 == n).then_some(end)));
    } else {
        removed.push((p[i + 1], b));
    }
    let points = (p[..i].iter().copied()).chain([a, b]).chain(p[i + 2..].iter().copied()).collect();
    Some(Shift { points, added, removed })
}

impl Stairs {
    /// Whether route `k`'s shift of run `i` of `p` is free (`partner`'s
    /// runs aside); collects the routes its new pieces cross.
    fn shift_fits(&self, scene: &LayoutScene, (k, partner): (usize, usize), p: &[Point], i: usize, s: &Shift, crossed: &mut Vec<usize>) -> bool {
        let c = self.clearance;
        let route = &scene.edges[k];
        if (self.labels.get(route.id)).any(|l| (i - 1..=i + 1).any(|r| scene.labels[l].bounds.intersects_segment(p[r], p[r + 1]))) {
            return false;
        }
        let n = s.points.len();
        let (before, after) = ((p[i - 1], s.points[i]), (s.points[i + 1], p[i + 2]));
        for x in self.portals.get(route.id) {
            let q = scene.portals[x].position;
            if on_segment(q, p[i], p[i + 1])
                || (on_segment(q, p[i - 1], p[i]) && !on_segment(q, before.0, before.1))
                || (on_segment(q, p[i + 1], p[i + 2]) && !on_segment(q, after.0, after.1))
            {
                return false;
            }
        }
        for &(a, b) in &s.removed {
            if self
                .boxes
                .query(segment_bounds(a, b), |g| !crate::border::hits(scene.groups[g].bounds, &[a, b]).is_empty())
            {
                return false;
            }
        }
        let mut mine = vec![];
        for &(a, b, terminal) in &s.added {
            if self.blocked(k, a, b, terminal, &[], &mut mine, Some(partner)) {
                return false;
            }
            let own = band(a, b, c);
            if (0..n - 1)
                .filter(|&r| r + 1 < i || r > i + 1)
                .any(|r| own.intersects_segment(s.points[r], s.points[r + 1]))
            {
                return false;
            }
        }
        crossed.extend(mine.into_iter().filter(|&e| e != partner));
        true
    }

    /// Routes `k` and `e` (`k`'s run `i`, `e`'s run `j`) exchanging their
    /// runs' lines: both new routes, where the swap is free.
    fn swap(&self, scene: &LayoutScene, (k, i): (usize, usize), (e, j): (usize, usize), ends: [Ends; 2]) -> Option<(Shift, Shift)> {
        let (p, q) = (&scene.edges[k].points, &scene.edges[e].points);
        let vertical = |r: &[Point], i: usize| (r[i].x - r[i + 1].x).abs() <= EPSILON;
        if vertical(p, i) != vertical(q, j) {
            return None;
        }
        let a = shift(p, i, q[j], ends[0])?;
        let b = shift(q, j, p[i], ends[1])?;
        let c = self.clearance;
        // The two new routes neither cross nor come closer than the clearance
        // at their new pieces.
        let segments = |r: &Shift| -> Vec<(Point, Point)> { r.points.windows(2).map(|w| (w[0], w[1])).collect() };
        let (sa, sb) = (segments(&a), segments(&b));
        if sa.iter().any(|x| sb.iter().any(|y| segments_cross(x.0, x.1, y.0, y.1)))
            || (a.added.iter()).any(|x| sb.iter().any(|y| band(x.0, x.1, c).intersects_segment(y.0, y.1)))
            || (b.added.iter()).any(|x| sa.iter().any(|y| band(x.0, x.1, c).intersects_segment(y.0, y.1)))
        {
            return None;
        }
        let mut crossed = vec![];
        if !self.shift_fits(scene, (k, e), p, i, &a, &mut crossed) || !self.shift_fits(scene, (e, k), q, j, &b, &mut crossed) {
            return None;
        }
        crossed.sort_unstable();
        crossed.dedup();
        let count = |runs: &mut dyn Iterator<Item = (Point, Point)>| -> usize {
            runs.map(|(x, y)| {
                (crossed.iter())
                    .flat_map(|&o| scene.edges[o].points.windows(2))
                    .filter(|w| segments_cross(x, y, w[0], w[1]))
                    .count()
            })
            .sum()
        };
        let added = (a.added.iter().chain(&b.added)).map(|r| (r.0, r.1));
        let removed = a.removed.iter().chain(&b.removed).copied();
        (count(&mut added.into_iter()) <= count(&mut removed.into_iter())).then_some((a, b))
    }
}

/// The pairs of routes that cross exactly twice at runs beside each other's
/// (`k`, `e`, and the crossings' runs of each), in route order.
fn candidates(scene: &LayoutScene) -> Vec<(usize, usize, [usize; 2], [usize; 2])> {
    // A middle run needs four points; routes are orthogonal, so a crossing
    // is a horizontal run over a vertical one: verticals by x, each
    // horizontal's range found by bisection.
    let mut verticals = vec![];
    let mut horizontals = vec![];
    for (k, r) in scene.edges.iter().enumerate().filter(|(_, r)| r.points.len() >= 4) {
        for (s, w) in r.points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if (a.x - b.x).abs() <= EPSILON {
                verticals.push((a.x, a.y.min(b.y), a.y.max(b.y), k, s));
            } else if (a.y - b.y).abs() <= EPSILON {
                horizontals.push((a.y, a.x.min(b.x), a.x.max(b.x), k, s));
            }
        }
    }
    verticals.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut crossings = vec![];
    for &(y, x0, x1, k, s) in &horizontals {
        let from = verticals.partition_point(|v| v.0 <= x0 + EPSILON);
        for &(x, y0, y1, e, t) in &verticals[from..] {
            if x >= x1 - EPSILON {
                break;
            }
            if e != k && y > y0 + EPSILON && y < y1 - EPSILON {
                crossings.push(if k < e { (k, e, s, t) } else { (e, k, t, s) });
            }
        }
    }
    crossings.sort_unstable();
    (crossings.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)))
        .filter_map(|pair| match *pair {
            [(k, e, s1, t1), (_, _, s2, t2)] if s1.abs_diff(s2) == 1 && t1.abs_diff(t2) == 1 => Some((k, e, [s1, s2], [t1, t2])),
            _ => None,
        })
        .collect()
}

/// Swaps the runs of every pair of routes that cross exactly twice as two
/// jogs taken in the wrong order, in route order; a route swaps once.
pub(super) fn untangle(graph: &MeasuredGraph, clearance: f64, scene: &mut LayoutScene, ends: &Keyed<EdgeId>) {
    let pairs = candidates(scene);
    if pairs.is_empty() {
        return;
    }
    let mut stairs = Stairs::new(graph, scene, clearance);
    let edges = &graph.semantic.edges;
    let mut swapped = vec![false; scene.edges.len()];
    for (k, e, [s1, s2], [t1, t2]) in pairs {
        if swapped[k] || swapped[e] {
            continue;
        }
        let end = |r: usize| {
            let m = &edges[ends.get(scene.edges[r].id).next()?];
            let d = graph.edge(scene.edges[r].id);
            Some(Ends {
                start: m.source,
                end: m.target,
                docking: (d.source_marker.length + clearance, d.target_marker.length + clearance),
            })
        };
        let (Some(ka), Some(eb)) = (end(k), end(e)) else {
            continue;
        };
        // Run `s1` cuts the run beside `t2`, or run `s2` the one beside `t1`.
        let found = (stairs.swap(scene, (k, s1), (e, t2), [ka, eb])).or_else(|| stairs.swap(scene, (k, s2), (e, t1), [ka, eb]));
        let Some((a, b)) = found else {
            continue;
        };
        for (r, s) in [(k, a), (e, b)] {
            (stairs.added).extend(s.added.iter().map(|x| (r, x.0, x.1)));
            scene.edges[r].points = s.points;
            swapped[r] = true;
        }
    }
}

#[cfg(test)]
mod tests;

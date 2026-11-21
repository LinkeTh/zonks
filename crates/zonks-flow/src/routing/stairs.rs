//! Stairs: after routing, a route's run between two runs of its own
//! direction (H-V-H-V or V-H-V-H, part of a longer stair) slides onto the
//! line of the run two before or after it, which removes two bends. A
//! connector across a closed group's border is routed in pieces joined at
//! portals, each at most a Z, so the routing passes never see such a stair
//! as a whole. A slide moves only the run and the portals on it, along their
//! sides; it is taken only where the area the route newly covers is clear of
//! nodes, labels, titles, markers, group borders, other routes (but for
//! segments straight across a new run, at least the clearance from its
//! ends, where the routes they belong to together cross the new runs no
//! more often than they crossed the removed ones: no slide adds a crossing)
//! and the rooms other routes' terminal labels are first tried in, and
//! where the moved portals keep their side and spacing (one may pass a peer
//! whose route crosses the removed runs, unless that route ends at the
//! peer's group or the two routes' order at another side they both cross
//! would then disagree). The route's label on the slid run moves with it
//! where its new place keeps the clearance (from every group border too)
//! and the scene's bounds, stays clear of the route's own markers and
//! meets no group border on the way; one on a vanishing run keeps the
//! slide from being taken.
//! The route keeps its ends and docking directions, and a stair its length.
//! A bump (the runs beside the middle one opposite, H-V-H stepping out and
//! back) slides the same way and shortens the run after it (never the last),
//! which keeps its direction or vanishes (two more bends gone): the route
//! gets shorter. A second sweep retries the routes near the boxes the first
//! one's slides swept. The compaction and the balance run the pass again on
//! their trials, where the placed terminal labels block every route.
use crate::{
    geometry::*,
    model::*,
    spatial::{Index, segment_bounds},
};

mod detour;
mod swap;
#[cfg(test)]
mod tests;

/// What an indexed rectangle stands for.
#[derive(Clone, Copy)]
enum Obstacle {
    /// A label, marker, terminal label's first choice or title band
    /// (inflated by the clearance), owned by a route (index) whose own
    /// route may pass it.
    Box(Option<usize>),
    /// A node's box, inflated by the clearance.
    Node(NodeId),
    /// A group's side (its rectangle is the line).
    Border(usize, Side),
    /// A route's segment as routed (its rectangle is the line; a slid
    /// route's old segments stay: they only block more).
    Segment(usize),
}

/// Scene index and new position of each moved portal.
type MovedPortals = Vec<(usize, Point)>;
/// A slid route's points and the portals and labels it moves.
type Slide = (Vec<Point>, MovedPortals, Vec<(usize, Rect)>);

/// The obstacles in a uniform grid: built in linear time, cheaper per
/// candidate than a tree, and every query only asks whether anything blocks,
/// so the order it visits them in does not matter.
struct Grid {
    origin: Point,
    /// Cells per unit length.
    scale: f64,
    columns: usize,
    rows: usize,
    rects: Vec<Rect>,
    /// Each cell's range in `items` (cells in row order).
    starts: Vec<u32>,
    items: Vec<u32>,
}

impl Grid {
    fn new(rects: Vec<Rect>) -> Self {
        let Some(bounds) = rects.iter().copied().reduce(Rect::union) else {
            return Self {
                origin: Point::new(0.0, 0.0),
                scale: 1.0,
                columns: 1,
                rows: 1,
                rects,
                starts: vec![0, 0],
                items: vec![],
            };
        };
        // About two obstacles' share of the area per cell, at most 2^20 cells.
        let share = (bounds.width.max(1.0) * bounds.height.max(1.0) / rects.len() as f64).sqrt();
        let cell = (2.0 * share).max(bounds.width.max(bounds.height) / 1024.0).max(1.0);
        let columns = (bounds.width / cell) as usize + 1;
        let rows = (bounds.height / cell) as usize + 1;
        let mut grid = Self {
            origin: Point::new(bounds.x, bounds.y),
            scale: 1.0 / cell,
            columns,
            rows,
            rects,
            starts: vec![0; columns * rows + 1],
            items: vec![],
        };
        for r in &grid.rects {
            let (xs, ys) = grid.span(*r);
            for y in ys {
                for x in xs.clone() {
                    grid.starts[y * columns + x + 1] += 1;
                }
            }
        }
        for c in 1..grid.starts.len() {
            grid.starts[c] += grid.starts[c - 1];
        }
        let mut next = grid.starts.clone();
        grid.items = vec![0; *grid.starts.last().expect("a cell") as usize];
        for (i, r) in grid.rects.iter().enumerate() {
            let (xs, ys) = grid.span(*r);
            for y in ys {
                for x in xs.clone() {
                    let slot = &mut next[y * columns + x];
                    grid.items[*slot as usize] = i as u32;
                    *slot += 1;
                }
            }
        }
        grid
    }

    /// The cells `r` (widened by `EPSILON`) meets, clamped to the grid.
    fn span(&self, r: Rect) -> (std::ops::RangeInclusive<usize>, std::ops::RangeInclusive<usize>) {
        let at = |v: f64, origin: f64, count: usize| (((v - origin) * self.scale).max(0.0) as usize).min(count - 1);
        (
            at(r.x - EPSILON, self.origin.x, self.columns)..=at(r.right() + EPSILON, self.origin.x, self.columns),
            at(r.y - EPSILON, self.origin.y, self.rows)..=at(r.bottom() + EPSILON, self.origin.y, self.rows),
        )
    }

    /// Whether `visit` holds for an obstacle whose rectangle touches `r`.
    fn any(&self, r: Rect, mut visit: impl FnMut(usize) -> bool) -> bool {
        let (xs, ys) = self.span(r);
        ys.into_iter().any(|y| {
            xs.clone().any(|x| {
                let c = y * self.columns + x;
                (self.items[self.starts[c] as usize..self.starts[c + 1] as usize].iter())
                    .any(|&i| touches(self.rects[i as usize], r) && visit(i as usize))
            })
        })
    }
}

fn touches(a: Rect, b: Rect) -> bool {
    a.x <= b.right() + EPSILON && a.right() + EPSILON >= b.x && a.y <= b.bottom() + EPSILON && a.bottom() + EPSILON >= b.y
}

pub(crate) struct Stairs {
    clearance: f64,
    index: Grid,
    obstacles: Vec<Obstacle>,
    /// The groups' boxes, by scene index.
    boxes: Index,
    /// The runs slides added, by route.
    added: Vec<(usize, Point, Point)>,
    /// The boxes slides swept (their old and new runs lie on them).
    swept: Vec<Rect>,
    /// The labels slides carried, inflated by the clearance, by route.
    carried: Vec<(usize, Rect)>,
    /// Portals by route and by group side, labels by route, groups by id.
    portals: Keyed<EdgeId>,
    sides: Keyed<(GroupId, Side)>,
    labels: Keyed<EdgeId>,
    groups: Keyed<GroupId>,
    /// The routes ending at a group, with it.
    group_ends: Vec<(EdgeId, GroupId)>,
}

/// Scene indices sorted by a key (one sort, no allocation per key).
struct Keyed<K>(Vec<(K, usize)>);

impl<K: Ord + Copy> Keyed<K> {
    fn new(keys: impl Iterator<Item = K>) -> Self {
        let mut v: Vec<_> = keys.enumerate().map(|(i, k)| (k, i)).collect();
        v.sort_unstable();
        Self(v)
    }
    fn get(&self, k: K) -> impl Iterator<Item = usize> + '_ {
        let start = self.0.partition_point(|e| e.0 < k);
        self.0[start..].iter().take_while(move |e| e.0 == k).map(|e| e.1)
    }
}

/// At most this many sweeps: a chain of routes each freed by a later one's
/// slide can take as many as it has routes, and the later sweeps free few.
const SWEEPS: usize = 2;

/// Slides every stair of `scene`'s routes that is free, in route and run
/// order, then sweeps again (`SWEEPS`) over the routes with a stair near a
/// box the last sweep's slides swept: a later route's slide can free an
/// earlier one. `graph` gives the routes' endpoints and terminal labels.
pub(crate) fn flatten(graph: &MeasuredGraph, clearance: f64, scene: &mut LayoutScene) {
    let edges = &graph.semantic.edges;
    let ends = Keyed::new(edges.iter().map(|e| e.id));
    swap::untangle(graph, clearance, scene, &ends);
    let mut swept: Option<Grid> = None;
    for _ in 0..SWEEPS {
        if scene.edges.iter().all(|e| e.points.len() < 5) {
            return;
        }
        let mut stairs = Stairs::new(graph, scene, clearance);
        for k in 0..scene.edges.len() {
            let points = &scene.edges[k].points;
            if points.len() < 5
                || swept.as_ref().is_some_and(|g| {
                    // A slide's runs and clearances lie on its own box.
                    !(points.windows(3)).any(|w| g.any(segment_bounds(w[0], w[2]).inflate(clearance), |_| true))
                })
            {
                continue;
            }
            let Some(e) = ends.get(scene.edges[k].id).next() else {
                continue;
            };
            let (source, target) = (edges[e].source, edges[e].target);
            while let Some((points, moved, labels)) = stairs.slide(scene, k, source, target) {
                for (p, position) in moved {
                    scene.portals[p].position = position;
                }
                for (l, bounds) in labels {
                    scene.labels[l].bounds = bounds;
                }
                scene.edges[k].points = points;
            }
        }
        if stairs.swept.is_empty() {
            return;
        }
        swept = Some(Grid::new(stairs.swept));
    }
}

/// A coordinate's sign beyond `EPSILON`.
fn sign(v: f64) -> i8 {
    if v > EPSILON {
        1
    } else if v < -EPSILON {
        -1
    } else {
        0
    }
}

fn same_direction(a: Point, b: Point) -> bool {
    (sign(a.x), sign(a.y)) == (sign(b.x), sign(b.y))
}

fn on_segment(q: Point, a: Point, b: Point) -> bool {
    (a.distance(q) + q.distance(b) - a.distance(b)).abs() < EPSILON
}

/// A segment's band: its bounds widened by `c` across its line only.
fn band(a: Point, b: Point, c: f64) -> Rect {
    let r = segment_bounds(a, b);
    if (a.y - b.y).abs() <= EPSILON {
        Rect::new(r.x, r.y - c, r.width, 2.0 * c)
    } else {
        Rect::new(r.x - c, r.y, 2.0 * c, r.height)
    }
}

fn side_line(r: Rect, side: Side) -> (Point, Point) {
    match side {
        Side::Top => (Point::new(r.x, r.y), Point::new(r.right(), r.y)),
        Side::Bottom => (Point::new(r.x, r.bottom()), Point::new(r.right(), r.bottom())),
        Side::Left => (Point::new(r.x, r.y), Point::new(r.x, r.bottom())),
        Side::Right => (Point::new(r.right(), r.y), Point::new(r.right(), r.bottom())),
    }
}

impl Stairs {
    pub(crate) fn new(graph: &MeasuredGraph, scene: &LayoutScene, c: f64) -> Self {
        let count = scene.nodes.len()
            + scene.labels.len()
            + scene.terminal_labels.len()
            + 5 * scene.groups.len()
            + (scene.edges.iter()).map(|e| e.points.len() + 2).sum::<usize>();
        let mut rects = Vec::with_capacity(count);
        let mut obstacles = Vec::with_capacity(count);
        let mut push = |r: Rect, o: Obstacle| {
            rects.push(r);
            obstacles.push(o);
        };
        for n in &scene.nodes {
            push(n.bounds.inflate(c), Obstacle::Node(n.id));
        }
        let owner = Keyed::new(scene.edges.iter().map(|e| e.id));
        for l in &scene.labels {
            push(l.bounds.inflate(c), Obstacle::Box(owner.get(l.edge).next()));
        }
        // Placed terminal labels (a pass after `terminals::place`) block
        // every route.
        for t in &scene.terminal_labels {
            push(t.bounds.inflate(c), Obstacle::Box(None));
        }
        for (k, g) in scene.groups.iter().enumerate() {
            if let Some(t) = g.title_band(c) {
                push(t, Obstacle::Box(None));
            }
            for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
                let (a, b) = side_line(g.bounds, side);
                push(segment_bounds(a, b), Obstacle::Border(k, side));
            }
        }
        for (k, e) in scene.edges.iter().enumerate() {
            for m in [e.source_marker, e.target_marker].into_iter().flatten() {
                push(m.inflate(c), Obstacle::Box(Some(k)));
            }
            for w in e.points.windows(2) {
                push(segment_bounds(w[0], w[1]), Obstacle::Segment(k));
            }
            // `terminals::place` runs after the first pass (the re-runs
            // also see the placed labels); `spacing::plan` reserved its
            // first choice's room at the dock.
            let m = graph.edge(e.id);
            for (end, marker) in [(EdgeEnd::Source, m.source_marker), (EdgeEnd::Target, m.target_marker)] {
                let Some(size) = m.terminal_label(end) else {
                    continue;
                };
                let mut points = e.points.clone();
                if end == EdgeEnd::Target {
                    points.reverse();
                }
                let offset = marker.width / 2.0 + c;
                if let Some(first) = crate::terminals::along_candidates(&points, size, offset, c).next() {
                    push(first.inflate(c), Obstacle::Box(Some(k)));
                }
            }
        }
        Self {
            clearance: c,
            index: Grid::new(rects),
            obstacles,
            boxes: Index::new(scene.groups.iter().map(|g| g.bounds).collect()),
            added: vec![],
            swept: vec![],
            carried: vec![],
            portals: Keyed::new(scene.portals.iter().map(|p| p.edge)),
            sides: Keyed::new(scene.portals.iter().map(|p| (p.group, p.side))),
            labels: Keyed::new(scene.labels.iter().map(|l| l.edge)),
            groups: Keyed::new(scene.groups.iter().map(|g| g.id)),
            group_ends: {
                let mut v: Vec<_> = (graph.semantic.edges.iter())
                    .flat_map(|e| [(e.id, e.source), (e.id, e.target)])
                    .filter_map(|(id, end)| match end {
                        Endpoint::Group(g) => Some((id, g)),
                        Endpoint::Node(_) => None,
                    })
                    .collect();
                v.sort_unstable();
                v
            },
        }
    }

    /// The first free slide of route `k`: its new points and the portals it
    /// moves. Records the runs it adds.
    fn slide(&mut self, scene: &LayoutScene, k: usize, source: Endpoint, target: Endpoint) -> Option<Slide> {
        let points = &scene.edges[k].points;
        let n = points.len().checked_sub(1)?;
        if n < 4 {
            return None;
        }
        let reversed: Vec<Point> = points.iter().rev().copied().collect();
        for i in 1..n - 1 {
            // Onto the run two before, then onto the run two after (the
            // same slide on the reversed route).
            if i >= 2
                && let Some(found) = self.try_slide(scene, k, points, i, source, target)
            {
                return Some(found);
            }
            if i + 2 < n
                && let Some((mut p, moved, labels)) = self.try_slide(scene, k, &reversed, n - 1 - i, target, source)
            {
                p.reverse();
                return Some((p, moved, labels));
            }
        }
        None
    }

    /// Run `i` of `p` (its start's end `start`, its last point's `end`)
    /// slid onto the line of run `i - 2`, where that is free.
    fn try_slide(&mut self, scene: &LayoutScene, k: usize, p: &[Point], i: usize, start: Endpoint, end: Endpoint) -> Option<Slide> {
        let c = self.clearance;
        let n = p.len() - 1;
        let d = |s: usize| crate::route::delta(p[s], p[s + 1]);
        if !same_direction(d(i - 2), d(i)) {
            return None;
        }
        let shift = crate::route::delta(p[i], p[i - 1]);
        let moved_point = |q: Point| Point::new(q.x + shift.x, q.y + shift.y);
        let corner = moved_point(p[i + 1]);
        // A bump (runs `i - 1` and `i + 1` opposite): run `i + 1`, not the
        // last, shortens by run `i - 1`'s length, keeping its direction or
        // vanishing where run `i + 2` then continues run `i - 2`'s line.
        let stair = same_direction(d(i - 1), d(i + 1));
        let rest = (i + 2 < n).then(|| crate::route::delta(corner, p[i + 2]));
        let flat = rest.is_some_and(|r| same_direction(r, Point::new(0.0, 0.0)) && same_direction(d(i + 2), d(i)));
        let bump = !stair && (flat || rest.is_some_and(|r| same_direction(r, d(i + 1))));
        if !stair && !bump {
            return None;
        }
        let route = &scene.edges[k];
        // A label on a vanishing run stays (its carrier must remain); one on
        // run `i` only moves with it, where its new place is free.
        let mut labels = vec![];
        for l in self.labels.get(route.id) {
            let r = scene.labels[l].bounds;
            if r.intersects_segment(p[i - 1], p[i]) || (bump && r.intersects_segment(p[i + 1], corner)) {
                return None;
            }
            if r.intersects_segment(p[i], p[i + 1]) {
                let to = r.translated(shift);
                if !self.label_fits(scene, k, r, to) {
                    return None;
                }
                labels.push((l, to));
            }
        }
        let vertical = (p[i].x - p[i + 1].x).abs() <= EPSILON;
        // The portals on the run move with it, along their sides.
        let mut moved = vec![];
        let mut exempt = vec![];
        for x in self.portals.get(route.id) {
            let portal = &scene.portals[x];
            let q = portal.position;
            if on_segment(q, p[i - 1], p[i]) && q.distance(p[i - 1]) > EPSILON {
                return None;
            }
            if !on_segment(q, p[i], p[i + 1]) {
                continue;
            }
            let across_side = matches!(portal.side, Side::Top | Side::Bottom) == vertical;
            if q.distance(p[i + 1]) <= EPSILON || q.distance(p[i]) <= EPSILON || !across_side {
                return None;
            }
            let g = self.groups.get(portal.group).next()?;
            let to = moved_point(q);
            if !self.portal_fits(scene, x, g, to, |y, after| self.passes(scene, x, y, after)) {
                return None;
            }
            moved.push((x, to));
            exempt.push((g, portal.side));
        }
        // The removed runs meet no border but at the moved portals.
        let at_portal = |hit: Point| (moved.iter()).any(|&(x, _)| scene.portals[x].position.distance(hit) <= EPSILON);
        let removed = [(p[i - 1], p[i], false), (p[i], p[i + 1], true)];
        let shortened = bump.then_some((p[i + 1], corner, false));
        for (a, b, run) in removed.into_iter().chain(shortened) {
            let meets = self.boxes.query(segment_bounds(a, b), |g| {
                (crate::border::hits(scene.groups[g].bounds, &[a, b]).iter()).any(|&(hit, _)| !run || !at_portal(hit))
            });
            if meets {
                return None;
            }
        }
        // A bump's run `i + 1` only shortens: the new run is the first piece.
        let pieces = [
            (p[i - 1], corner, (i == 2).then_some(start), &exempt[..]),
            (corner, p[i + 1], (i + 2 == n).then_some(end), &[][..]),
        ];
        let added = &pieces[..if bump { 1 } else { 2 }];
        let mut crossed = vec![];
        for &(a, b, terminal, exempt) in added {
            if self.blocked(k, a, b, terminal, exempt, &mut crossed, None) {
                return None;
            }
            // Clear of the route's own other runs, also of a bump's run
            // `i + 2` where it turns back alongside the new run.
            let own = band(a, b, c);
            let back = bump && !same_direction(d(i + 2), d(i));
            if (0..n)
                .filter(|&s| s + 3 < i || s > i + 2 || (back && s == i + 2))
                .any(|s| own.intersects_segment(p[s], p[s + 1]))
            {
                return None;
            }
        }
        // The routes the new runs cross: no more crossings with them than
        // the removed runs had (the other runs stay).
        crossed.sort_unstable();
        crossed.dedup();
        if !crossed.is_empty() {
            // All these runs lie on the box of `p[i - 1]`, `p[i]`, `p[i + 1]`
            // and `corner`: the crossed routes' segments that meet it.
            let area = segment_bounds(p[i - 1], p[i + 1]);
            let near: Vec<(Point, Point)> = (crossed.iter())
                .flat_map(|&e| scene.edges[e].points.windows(2))
                .filter(|w| touches(segment_bounds(w[0], w[1]), area))
                .map(|w| (w[0], w[1]))
                .collect();
            let crossings = |runs: &mut dyn Iterator<Item = (Point, Point)>| -> usize {
                runs.map(|(a, b)| (near.iter()).filter(|s| segments_cross(a, b, s.0, s.1)).count()).sum()
            };
            if crossings(&mut added.iter().map(|r| (r.0, r.1))) > crossings(&mut removed.into_iter().chain(shortened).map(|r| (r.0, r.1))) {
                return None;
            }
        }
        self.swept.push(segment_bounds(p[i - 1], p[i + 1]));
        self.added.push((k, p[i - 1], corner));
        if !bump {
            self.added.push((k, corner, p[i + 1]));
        }
        // A flat bump's corner is `p[i + 2]`, on one line with its neighbours.
        let points = (p[..i - 1].iter().copied())
            .chain((!flat).then_some(corner))
            .chain(p[i + 2 + flat as usize..].iter().copied())
            .collect();
        (self.carried).extend(labels.iter().map(|&(_, to)| (k, to.inflate(c))));
        Some((points, moved, labels))
    }

    /// The new run `a`-`b` of route `k` meets something it must keep clear
    /// of. `terminal` is the end whose docking run it extends (its node's
    /// box may hold it); `exempt` are the group sides it crosses at a moved
    /// portal. Another route's segment that crosses the run straight through
    /// its lane, at least the clearance from its ends, only adds the route to
    /// `crossed`. A swap's `partner` route does not block it.
    // The slide's and the swap's checks share it; a struct per call would
    // only rename these.
    #[expect(clippy::too_many_arguments)]
    fn blocked(
        &self,
        k: usize,
        a: Point,
        b: Point,
        terminal: Option<Endpoint>,
        exempt: &[(usize, Side)],
        crossed: &mut Vec<usize>,
        partner: Option<usize>,
    ) -> bool {
        let c = self.clearance;
        let lane = band(a, b, c);
        let run = segment_bounds(a, b);
        let through = |r: Rect| {
            if (a.y - b.y).abs() <= EPSILON {
                r.width <= EPSILON
                    && r.y <= lane.y + EPSILON
                    && r.bottom() >= lane.bottom() - EPSILON
                    && (r.x - run.x).min(run.right() - r.x) >= c - EPSILON
            } else {
                r.height <= EPSILON
                    && r.x <= lane.x + EPSILON
                    && r.right() >= lane.right() - EPSILON
                    && (r.y - run.y).min(run.bottom() - r.y) >= c - EPSILON
            }
        };
        let foreign = |e: usize, s: Point, t: Point| e != k && Some(e) != partner && lane.intersects_segment(s, t);
        self.index.any(lane, |o| {
            let r = self.index.rects[o];
            let line = || lane.intersects_segment(Point::new(r.x, r.y), Point::new(r.right(), r.bottom()));
            match self.obstacles[o] {
                Obstacle::Box(owner) => owner != Some(k) && r.intersects_segment(a, b),
                Obstacle::Node(id) => terminal != Some(Endpoint::Node(id)) && r.intersects_segment(a, b),
                Obstacle::Border(g, side) => !exempt.contains(&(g, side)) && line(),
                Obstacle::Segment(e) if Some(e) == partner => false,
                Obstacle::Segment(e) if e != k && line() && through(r) => {
                    crossed.push(e);
                    false
                }
                Obstacle::Segment(e) => e != k && line(),
            }
        }) || self.added.iter().any(|&(e, s, t)| foreign(e, s, t))
            || (self.carried.iter()).any(|&(e, r)| e != k && r.intersects_segment(a, b))
    }

    /// Route `k`'s label `from`, carried to `to`, keeps the clearance from
    /// everything but its own route, stays clear of the route's own
    /// markers and inside the scene's bounds (the compaction's and the
    /// balance's trials fix them before the pass), and the area between
    /// them meets no group border (the label keeps its scope).
    fn label_fits(&self, scene: &LayoutScene, k: usize, from: Rect, to: Rect) -> bool {
        let route = &scene.edges[k];
        if !scene.bounds.contains_rect(to) || [route.source_marker, route.target_marker].into_iter().flatten().any(|m| m.overlaps(to)) {
            return false;
        }
        let room = to.inflate(self.clearance);
        let swept = from.union(to);
        let line = |r: Rect| (Point::new(r.x, r.y), Point::new(r.right(), r.bottom()));
        !self.index.any(swept.union(room), |o| {
            let r = self.index.rects[o];
            match self.obstacles[o] {
                Obstacle::Box(owner) => owner != Some(k) && r.overlaps(to),
                Obstacle::Node(_) => r.overlaps(to),
                // Also the clearance `validate`'s `label-group` keeps from an
                // unrelated group (conservatively from every border).
                Obstacle::Border(..) => swept.intersects_segment(line(r).0, line(r).1) || room.intersects_segment(line(r).0, line(r).1),
                Obstacle::Segment(e) => e != k && room.intersects_segment(line(r).0, line(r).1),
            }
        }) && !(self.added.iter()).any(|&(e, s, t)| e != k && room.intersects_segment(s, t))
            && !(self.carried.iter()).any(|&(e, r)| e != k && r.overlaps(to))
    }

    /// Portal `x` of group `g` at `to` keeps its side (clear of its corners
    /// and of a title beside it by `2 * clearance`, as `attach` keeps them),
    /// and a clearance from its peers (or as close as it was each time;
    /// `may_pass` decides the order of transit peers): the spacing of the docks
    /// the runs inside continue from can be below `attach`'s
    /// `2 * clearance` between border ports.
    fn portal_fits(&self, scene: &LayoutScene, x: usize, g: usize, to: Point, may_pass: impl Fn(usize, i8) -> bool) -> bool {
        let portal = &scene.portals[x];
        let group = &scene.groups[g];
        let b = group.bounds;
        let room = 2.0 * self.clearance;
        let horizontal = matches!(portal.side, Side::Top | Side::Bottom);
        let along = |q: Point| if horizontal { q.x } else { q.y };
        let (low, high) = if horizontal {
            (b.x, b.right())
        } else {
            let title = group.title.map_or(0.0, |t| t.bottom() - b.y);
            (b.y + title, b.bottom())
        };
        let (from, to) = (along(portal.position), along(to));
        let keeps = |gap_from: f64, gap_to: f64, room: f64| gap_to >= gap_from.min(room) - EPSILON;
        if !keeps(from - low, to - low, room) || !keeps(high - from, high - to, room) {
            return false;
        }
        self.sides.get((portal.group, portal.side)).all(|y| {
            if y == x {
                return true;
            }
            let peer = &scene.portals[y];
            let at = along(peer.position);
            keeps((at - from).abs(), (at - to).abs(), self.clearance)
                && (sign(at - from) == sign(at - to)
                    || (self.group_ends.binary_search(&(peer.edge, peer.group)).is_err() && may_pass(y, sign(at - to))))
        })
    }

    /// Portal `x` may pass peer `y` (to end on side `after` of it along
    /// their side): their routes then cross no more (the peer's route
    /// crosses the removed runs). Not past a link's end at its group (its
    /// dock beside the member links is chosen), and wherever else both
    /// cross one group side along the same axis, the peer already lies on
    /// that side of `x`'s route (one across the other axis forbids it).
    fn passes(&self, scene: &LayoutScene, x: usize, y: usize, after: i8) -> bool {
        let (p, q) = (&scene.portals[x], &scene.portals[y]);
        let horizontal = |s: Side| matches!(s, Side::Top | Side::Bottom);
        self.portals.get(p.edge).filter(|&a| a != x).all(|a| {
            let a = &scene.portals[a];
            self.portals.get(q.edge).all(|b| {
                let b = &scene.portals[b];
                let along = |r: Point| if horizontal(a.side) { r.x } else { r.y };
                (a.group, a.side) != (b.group, b.side)
                    || (horizontal(a.side) == horizontal(p.side) && sign(along(b.position) - along(a.position)) == after)
            })
        })
    }
}

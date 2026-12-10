//! Orthogonal routing on an implicit Hanan grid with heading-aware A* states.
//!
//! A scope's obstacles are indexed once per candidate (markers tagged with
//! their edge, which may pass its own), committed tracks lazily. A search only
//! collects the coordinate lines inside a window around its endpoints, the
//! window's Hanan grid is searched without materializing it, and the window
//! widens to the whole scope when it holds no path.
use crate::border::Relation;
use crate::spatial::{Envelope, Index, segment_bounds, touches};
use crate::{diagnostics::*, geometry::*, model::*};
use rustc_hash::{FxHashMap, FxHashSet};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BinaryHeap},
};

mod legs;
mod search;

pub(crate) use search::Scratch;
pub(crate) use search::{PROBE_UNREACHABLE, fallback_eligible};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Dock {
    pub point: Point,
    pub stub: Point,
}

/// Which edges an obstacle blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tag {
    /// Every edge.
    Fixed,
    /// Every edge but this one (its own marker).
    Edge(EdgeId),
    /// An open group's box: edges without an end inside the group.
    Open(GroupId),
    /// The space outside an open group: edges with both ends inside it.
    Outside(GroupId),
    /// An open group's border: an edge with one end inside crosses it only
    /// outward when its source is inside and only inward otherwise, so its
    /// route crosses the border exactly once; an edge with both ends inside
    /// never meets it (`border::Relation`).
    Border(GroupId),
    /// A closed group's own box, its scope's region: no route inside meets
    /// its border (its portals' docks lie on it, their stubs inside).
    Scope,
}
pub(crate) use crate::border::Ends;
/// One layout scope's region, static obstacles and committed tracks.
pub(crate) struct RoutingSpace {
    pub region: Rect,
    tags: Vec<Tag>,
    /// Which ends of an edge lie inside each open group.
    inside: FxHashMap<(EdgeId, GroupId), Ends>,
    /// Edges with exactly one end inside some open group here.
    directed: FxHashSet<EdgeId>,
    obstacles: Index,
    committed: Vec<(Point, Point)>,
    /// The edge each committed track belongs to, when known.
    owners: Vec<Option<EdgeId>>,
    /// Committed tracks set aside (`hide_owned`): every query skips them,
    /// and the index keeps them, so hiding needs no rebuild.
    hidden: Vec<bool>,
    tracks: RefCell<(usize, Index)>,
    /// Every end's dock-to-stub run, the first run of its route (they stay
    /// after that route commits, where its own tracks cover them): a route
    /// through one forces a later route across it (`set_stubs`).
    stubs: Vec<(Point, Point)>,
    stub_index: Index,
    /// The planned runs of connectors not committed yet (labeled lanes and
    /// lanes with unplanned pieces, taken at their turn), by owner: a
    /// route across one meets that connector there (`set_pending`).
    pending: Vec<(EdgeId, Point, Point)>,
    pending_index: Index,
    /// Owners whose pending runs are taken (`retire`): every query skips them.
    retired: FxHashSet<EdgeId>,
}
impl RoutingSpace {
    /// Obstacles tagged with an edge do not block that edge.
    #[cfg(test)]
    pub fn new(region: Rect, obstacles: Vec<(Rect, Option<EdgeId>)>) -> Self {
        Self::tagged(
            region,
            obstacles.into_iter().map(|(r, owner)| (r, owner.map_or(Tag::Fixed, Tag::Edge))).collect(),
            BTreeMap::new(),
        )
    }
    /// `inside` holds only the groups with a `Tag::Border` among `obstacles`
    /// (the only groups any tag here names).
    pub fn tagged(region: Rect, obstacles: Vec<(Rect, Tag)>, inside: BTreeMap<(EdgeId, GroupId), Ends>) -> Self {
        let (rects, tags): (Vec<_>, Vec<_>) = obstacles.into_iter().unzip();
        let directed = inside
            .iter()
            .filter(|(_, ends)| matches!(ends.relation(), Relation::OneEnd { .. }))
            .map(|((e, _), _)| *e)
            .collect();
        Self {
            region,
            tags,
            inside: inside.into_iter().collect(),
            directed,
            obstacles: Index::new(rects),
            committed: vec![],
            owners: vec![],
            hidden: vec![],
            tracks: RefCell::new((0, Index::new(vec![]))),
            stubs: vec![],
            stub_index: Index::new(vec![]),
            pending: vec![],
            pending_index: Index::new(vec![]),
            retired: FxHashSet::default(),
        }
    }
    fn ends(&self, e: EdgeId, g: GroupId) -> Ends {
        self.inside.get(&(e, g)).copied().unwrap_or_default()
    }
    /// Whether obstacle `i` blocks `edge` as an area (borders are not areas).
    fn applies(&self, i: usize, edge: Option<EdgeId>) -> bool {
        match (self.tags[i], edge) {
            (Tag::Fixed, _) | (Tag::Open(_), None) => true,
            (Tag::Outside(_) | Tag::Border(_), None) | (Tag::Border(_) | Tag::Scope, _) => false,
            (Tag::Edge(owner), edge) => edge != Some(owner),
            // Connectors may cross unrelated open groups (as ELK draws them).
            // An edge to the group itself docks on its border from outside
            // and never enters the box.
            (Tag::Open(g), Some(e)) => self.ends(e, g).docked,
            (Tag::Outside(g), Some(e)) => self.ends(e, g).relation() == Relation::Inside,
        }
    }
    /// Whether moves of `edge` depend on their direction here.
    pub fn directed(&self, edge: Option<EdgeId>) -> bool {
        edge.is_some_and(|e| self.directed.contains(&e))
    }
    /// How obstacle `i` blocks `edge` as a border, if it is one.
    fn border(&self, i: usize, edge: Option<EdgeId>) -> Option<Relation> {
        match (self.tags[i], edge) {
            (Tag::Border(g), Some(e)) => Some(self.ends(e, g).relation()),
            (Tag::Scope, _) => Some(Relation::Inside),
            _ => None,
        }
    }
    pub fn blocked(&self, edge: Option<EdgeId>, a: Point, b: Point, tests: &mut usize) -> bool {
        self.obstacles.query(segment_bounds(a, b), |i| {
            if let Some(relation) = self.border(i, edge) {
                *tests += 1;
                return relation.blocks(self.obstacles.rect(i), a, b);
            }
            if !self.applies(i, edge) {
                return false;
            }
            *tests += 1;
            self.obstacles.rect(i).intersects_segment(a, b)
        })
    }
    /// The obstacles `blocked` may test for `edge` near `window`, in the
    /// order it visits them: areas and the borders the edge may not meet
    /// freely.
    fn blockers(&self, edge: Option<EdgeId>, window: Rect, into: &mut Vec<(Rect, Envelope, Crossing)>) {
        into.clear();
        self.obstacles.query_envelopes(window, |i, envelope| {
            let r = self.obstacles.rect(i);
            match self.border(i, edge) {
                Some(Relation::Unrelated) => {}
                Some(relation) => into.push((r, envelope, Crossing::Border(relation))),
                None if self.applies(i, edge) => into.push((r, envelope, Crossing::Area)),
                None => {}
            }
        });
    }
    pub fn interior(&self, edge: Option<EdgeId>, p: Point) -> bool {
        self.obstacles.query(Rect::new(p.x, p.y, 0.0, 0.0), |i| {
            self.applies(i, edge) && self.obstacles.rect(i).interior(p)
        })
    }
    pub fn set_stubs(&mut self, stubs: Vec<(Point, Point)>) {
        self.stub_index = Index::new(stubs.iter().map(|&(p, q)| segment_bounds(p, q)).collect());
        self.stubs = stubs;
    }
    /// Visit the dock-to-stub runs near `bounds`; stops when `visit` returns true.
    pub fn stubs_near(&self, bounds: Rect, mut visit: impl FnMut(Point, Point) -> bool) -> bool {
        self.stub_index.query(bounds, |i| {
            let (p, q) = self.stubs[i];
            visit(p, q)
        })
    }
    pub fn set_pending(&mut self, pending: Vec<(EdgeId, Point, Point)>) {
        self.pending_index = Index::new(pending.iter().map(|&(_, p, q)| segment_bounds(p, q)).collect());
        self.pending = pending;
    }
    /// `owner`'s connector takes its turn: its pending runs no longer count.
    pub fn retire(&mut self, owner: EdgeId) {
        self.retired.insert(owner);
    }
    /// Visit the pending runs of connectors other than `edge` near `bounds`;
    /// stops when `visit` returns true.
    pub fn pending_near(&self, edge: Option<EdgeId>, bounds: Rect, mut visit: impl FnMut(Point, Point) -> bool) -> bool {
        self.pending_index.query(bounds, |i| {
            let (owner, p, q) = self.pending[i];
            Some(owner) != edge && !self.retired.contains(&owner) && visit(p, q)
        })
    }
    /// Whether the run `a`-`b` properly crosses another connector's pending run.
    pub fn meets_pending(&self, edge: Option<EdgeId>, a: Point, b: Point) -> bool {
        self.pending_near(edge, segment_bounds(a, b), |p, q| proper_crossing(a, b, p, q))
    }
    pub fn committed_len(&self) -> usize {
        self.committed.len()
    }
    /// Commit a routed polyline's segments as tracks.
    pub fn commit(&mut self, path: &[Point]) {
        self.commit_owned(path, None);
    }
    /// Commit a routed polyline's segments as tracks of `owner`.
    pub fn commit_owned(&mut self, path: &[Point], owner: Option<EdgeId>) {
        self.committed.extend(path.windows(2).map(|p| (p[0], p[1])));
        self.owners.resize(self.committed.len(), owner);
        self.hidden.resize(self.committed.len(), false);
    }
    /// Drop tracks committed after `mark`.
    pub fn rollback(&mut self, mark: usize) {
        self.committed.truncate(mark);
        self.owners.truncate(mark);
        self.hidden.truncate(mark);
        let cache = self.tracks.get_mut();
        if mark < cache.0 {
            *cache = (0, Index::new(vec![]));
        }
    }
    /// Re-index committed tracks only when the unindexed tail grows past a
    /// quarter of the index, so indexing stays amortized while each routed
    /// edge appends its tracks; the tail is scanned directly.
    fn sync_tracks(&self) {
        let mut cache = self.tracks.borrow_mut();
        let len = self.committed.len();
        if len - cache.0 > (cache.0 / 4).max(32) {
            *cache = (len, Index::new(self.committed.iter().map(|&(a, b)| segment_bounds(a, b)).collect()));
        }
    }
    /// Visit committed tracks near `bounds`; stops when `visit` returns true.
    fn tracks_near(&self, bounds: Rect, mut visit: impl FnMut(usize, Point, Point) -> bool) -> bool {
        self.sync_tracks();
        let cache = self.tracks.borrow();
        let indexed = cache.0;
        cache.1.query(bounds, |i| {
            let (a, b) = self.committed[i];
            !self.hidden[i] && visit(i, a, b)
        }) || self.committed[indexed..]
            .iter()
            .enumerate()
            .any(|(k, &(a, b))| touches(segment_bounds(a, b), bounds) && !self.hidden[indexed + k] && visit(indexed + k, a, b))
    }
    /// A planned path stays in the region, avoids obstacles and never runs
    /// along one of the first `committed` tracks.
    /// Proper crossings of `path` with the committed tracks.
    pub fn crossings(&self, path: &[Point]) -> usize {
        let mut count = 0;
        for p in path.windows(2) {
            self.tracks_near(segment_bounds(p[0], p[1]), |_, a, b| {
                count += usize::from(proper_crossing(p[0], p[1], a, b));
                false
            });
        }
        count
    }
    /// Proper crossings of `path` with the committed tracks, by owner.
    pub fn crossed(&self, path: &[Point]) -> BTreeMap<Option<EdgeId>, usize> {
        let mut count = BTreeMap::new();
        for p in path.windows(2) {
            self.tracks_near(segment_bounds(p[0], p[1]), |i, a, b| {
                if proper_crossing(p[0], p[1], a, b) {
                    *count.entry(self.owners[i]).or_insert(0) += 1;
                }
                false
            });
        }
        count
    }
    /// Set the visible committed tracks of `edge` aside (every query
    /// skips them); returns them for `unhide`.
    pub fn hide_owned(&mut self, edge: EdgeId) -> Vec<usize> {
        let mine: Vec<usize> = (0..self.owners.len())
            .filter(|&i| self.owners[i] == Some(edge) && !self.hidden[i])
            .collect();
        for &i in &mine {
            self.hidden[i] = true;
        }
        mine
    }
    /// Bring tracks set aside by `hide_owned` back.
    pub fn unhide(&mut self, tracks: &[usize]) {
        for &i in tracks {
            self.hidden[i] = false;
        }
    }
    pub fn clear(&self, edge: EdgeId, committed: usize, path: &[Point]) -> bool {
        self.clear_sharing(edge, committed, path, &[])
    }
    /// Like `clear`, except that the path may run along the committed
    /// tracks of another edge within their common trunk (a merged departure
    /// or arrival): `trunks` lists the edge and the trunk's segments.
    pub fn clear_sharing(&self, edge: EdgeId, committed: usize, path: &[Point], trunks: &[(EdgeId, (Point, Point))]) -> bool {
        let mut tests = 0;
        let within = |i: usize, p: (Point, Point), a: Point, b: Point| {
            let overlap = shared_length(p.0, p.1, a, b);
            trunks.iter().any(|&(owner, t)| {
                self.owners[i] == Some(owner)
                    && shared_length(t.0, t.1, p.0, p.1) >= overlap - EPSILON
                    && shared_length(t.0, t.1, a, b) >= overlap - EPSILON
            })
        };
        let ends = [path.first(), path.last()].map(|p| p.copied().unwrap_or_default());
        path.iter().all(|p| self.region.contains(*p))
            && path.windows(2).all(|p| {
                !self.blocked(Some(edge), p[0], p[1], &mut tests)
                    // Another end's dock-to-stub run is its route's track.
                    && !self.stubs_near(segment_bounds(p[0], p[1]), |d, q| {
                        ends.iter().all(|e| q.distance(*e) > EPSILON) && shared_length(p[0], p[1], d, q) > EPSILON
                    })
                    && !self.tracks_near(segment_bounds(p[0], p[1]), |i, a, b| {
                        i < committed && shared_length(p[0], p[1], a, b) > EPSILON && !within(i, (p[0], p[1]), a, b)
                    })
            })
    }
}
/// What a crossing costs a search, in clearances: a bit more than a bend
/// (three clearances).
pub(crate) const CROSSING_COST: f64 = 4.0;
pub(crate) struct Router {
    pub remaining: usize,
    /// Expansions left for improvement probes (`capped`) in this candidate.
    pub probes: usize,
    /// The docks of the segment being routed (`at_docks`; `None`: no
    /// segment, nothing is exempt): committed tracks that end at one of
    /// their ports are merged trunks a search from or to its stub may join.
    docks: [Option<Dock>; 2],
    pub expanded: usize,
    /// The other search work (`QualityMetrics`).
    pub work: SearchWork,
    pub grid_limit: usize,
    pub clearance: f64,
    /// What a crossing costs a search, in clearances (`CROSSING_COST`).
    pub crossing_cost: f64,
    /// Whether a search with an inflated estimate (large grids) expands a
    /// state again when a cheaper way reaches it after its expansion. The
    /// grid placement does not (its searches spent most of their work on
    /// it); the layered layout keeps it until measured over the suite.
    pub reopen: bool,
    /// Search tables reused across searches.
    scratch: Scratch,
    /// What routing reports to the attribution (feature `attribution`).
    pub probe: crate::recorder::Recorded<crate::attribution::RouteProbe>,
}
impl Router {
    pub fn new(budget: WorkBudget, clearance: f64) -> Self {
        Self {
            remaining: budget.search_expansions,
            probes: budget.search_expansions / 10,
            docks: [None; 2],
            expanded: 0,
            work: SearchWork::default(),
            grid_limit: budget.grid_vertices,
            clearance,
            crossing_cost: CROSSING_COST,
            reopen: true,
            scratch: Scratch::default(),
            probe: Default::default(),
        }
    }
    /// Hands the search tables over once this router's routing has ended:
    /// a routed candidate waits for its round's judgement with only the
    /// counters, work and records the selection reads, and a later router
    /// reuses the tables (`reuse_scratch`). A later search of this one
    /// would allocate them anew.
    pub fn release_scratch(&mut self) -> Scratch {
        std::mem::take(&mut self.scratch)
    }
    /// Searches with `scratch`'s allocations (its tables hold nothing of
    /// an earlier search: each search starts them anew).
    pub fn reuse_scratch(&mut self, scratch: Scratch) {
        self.scratch = scratch;
    }
    /// Zero exactly when the search tables hold no allocation
    /// (`release_scratch`).
    #[cfg(test)]
    pub fn scratch_capacity(&self) -> usize {
        self.scratch.capacity()
    }
    /// Runs `route` for the segment at `docks` (source, target): a search
    /// from or to one of its stubs may join another connector's run into or
    /// out of that dock's port (a merged port's trunk) on its first or last
    /// move instead of being sealed off by it.
    pub fn at_docks<T>(&mut self, docks: [Dock; 2], route: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.docks, docks.map(Some));
        let result = route(self);
        self.docks = outer;
        result
    }
    /// Whether a route from `start` to `end` may run along the
    /// dock-to-stub run `dock`-`stub`: one of its segment's own docks
    /// (`at_docks`; a merged port's is the same dock), or else a run whose
    /// stub is one of its ends. A label's carrier end is no stub of the
    /// route, and another end's stub meeting its own is not its own.
    fn own_stub(&self, dock: Point, stub: Point, start: Point, end: Point) -> bool {
        match self.docks {
            [Some(a), Some(b)] => [a, b]
                .iter()
                .any(|d| d.point.distance(dock) <= EPSILON && d.stub.distance(stub) <= EPSILON),
            _ => stub.distance(start) <= EPSILON || stub.distance(end) <= EPSILON,
        }
    }
    /// Route from `start` to `end` for `edge`. `entry` is the travel direction
    /// arriving at `start` and `exit` the direction leaving `end`; the path
    /// never turns back against either, so joined legs cannot double back.
    /// Runs an improvement probe (a search that only tries to beat a route
    /// already found) with at most `cap` expansions. Exhausting it, or the
    /// whole budget, means "no improvement", never a failed layout: the
    /// feasible route stays. Unused expansions return to the budget.
    pub fn capped<T>(&mut self, cap: usize, probe: impl FnOnce(&mut Self) -> Result<T, LayoutError>) -> Result<T, LayoutError> {
        let cap = cap.min(self.probes);
        if cap == 0 {
            return Err(LayoutError::SearchExhausted(Diagnostic::new(
                "probe-budget",
                "The improvement probes used their share of the search budget",
            )));
        }
        let before = self.expanded;
        // A target probe's `PROBE_UNREACHABLE`, like every other failure
        // here, means "no improvement" (the feasible route stays).
        let result = self.limited(cap, probe);
        self.probes -= self.expanded - before;
        result.map_err(|error| match error {
            LayoutError::BudgetExhausted(d) => LayoutError::SearchExhausted(d),
            other => other,
        })
    }
    /// Runs `search` with at most `cap` expansions; running out of the cap
    /// (not of the whole budget) is a `SearchExhausted` with code
    /// `expansion-cap`. Unused expansions return to the budget.
    pub fn limited<T>(&mut self, cap: usize, search: impl FnOnce(&mut Self) -> Result<T, LayoutError>) -> Result<T, LayoutError> {
        let total = self.remaining;
        self.remaining = total.min(cap);
        let result = search(self);
        let used = total.min(cap) - self.remaining;
        self.remaining = total - used;
        match result {
            Err(LayoutError::BudgetExhausted(mut d)) if cap < total => {
                d.code = "expansion-cap".into();
                Err(LayoutError::SearchExhausted(d))
            }
            other => other,
        }
    }
    pub fn path(
        &mut self,
        space: &RoutingSpace,
        edge: Option<EdgeId>,
        start: Point,
        end: Point,
        entry: Option<Point>,
        exit: Option<Point>,
    ) -> Result<Vec<Point>, LayoutError> {
        if !space.region.contains(start) || !space.region.contains(end) || space.interior(edge, start) || space.interior(edge, end) {
            return Err(LayoutError::SearchExhausted(Diagnostic::new(
                "blocked-terminal",
                "A terminal or channel needs more space",
            )));
        }
        if start.distance(end) <= EPSILON {
            return Ok(vec![start]);
        }
        if let Some(path) = self.direct(space, edge, start, end, entry, exit) {
            return Ok(path);
        }
        self.searched(space, edge, start, end, entry, exit)
    }
}

/// How an obstacle blocks a move: as an area, or as a border the move may
/// meet only as its edge's relation to the group allows.
#[derive(Clone, Copy)]
enum Crossing {
    Area,
    Border(Relation),
}
/// A margin beyond `EPSILON` and the rounding of coordinates around `r`.
fn slack(r: Rect) -> f64 {
    let scale = r.x.abs().max(r.y.abs()) + r.width.abs() + r.height.abs();
    4.0 * EPSILON + scale * 1e-12
}
fn intersection(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Rect::new(x, y, (a.right().min(b.right()) - x).max(0.0), (a.bottom().min(b.bottom()) - y).max(0.0))
}
pub(crate) fn delta(a: Point, b: Point) -> Point {
    Point::new(b.x - a.x, b.y - a.y)
}
/// Two travel directions that reverse each other along one axis: both
/// travel along it (by more than `EPSILON`) and against each other. A
/// component within `EPSILON` is the rounding of a run's ends, not travel:
/// a dot product weighs it with the other direction's length, and calls a
/// corner between two long runs a reversal.
pub(crate) fn opposite(a: Point, b: Point) -> bool {
    let reverses = |p: f64, q: f64| p.abs() > EPSILON && q.abs() > EPSILON && p * q < -EPSILON;
    reverses(a.x, b.x) || reverses(a.y, b.y)
}
pub(crate) fn proper_crossing(a: Point, b: Point, c: Point, d: Point) -> bool {
    if (a.y - b.y).abs() < EPSILON && (c.x - d.x).abs() < EPSILON {
        c.x > a.x.min(b.x) + EPSILON && c.x < a.x.max(b.x) - EPSILON && a.y > c.y.min(d.y) + EPSILON && a.y < c.y.max(d.y) - EPSILON
    } else if (a.x - b.x).abs() < EPSILON && (c.y - d.y).abs() < EPSILON {
        proper_crossing(c, d, a, b)
    } else {
        false
    }
}
pub(crate) fn shared_length(a: Point, b: Point, c: Point, d: Point) -> f64 {
    if (a.x - b.x).abs() < EPSILON && (c.x - d.x).abs() < EPSILON && (a.x - c.x).abs() < EPSILON {
        (a.y.max(b.y).min(c.y.max(d.y)) - a.y.min(b.y).max(c.y.min(d.y))).max(0.0)
    } else if (a.y - b.y).abs() < EPSILON && (c.y - d.y).abs() < EPSILON && (a.y - c.y).abs() < EPSILON {
        (a.x.max(b.x).min(c.x.max(d.x)) - a.x.min(b.x).max(c.x.min(d.x))).max(0.0)
    } else {
        0.0
    }
}
/// A marker's clearance envelope: its bounds grown by `margin`, but never
/// past its dock towards its own node (the envelope keeps lines off the
/// arrowhead outside the node; its growth around the node's corner would
/// otherwise cover the first stretch of a neighbouring side's connectors).
/// `outward` points from the dock away from the node.
pub(crate) fn marker_envelope(bounds: Rect, dock: Point, outward: Point, margin: f64) -> Rect {
    let r = bounds.inflate(margin);
    let (mut x0, mut y0, mut x1, mut y1) = (r.x, r.y, r.right(), r.bottom());
    if outward.y.abs() >= outward.x.abs() {
        if outward.y < 0.0 {
            y1 = y1.min(dock.y);
        } else {
            y0 = y0.max(dock.y);
        }
    } else if outward.x < 0.0 {
        x1 = x1.min(dock.x);
    } else {
        x0 = x0.max(dock.x);
    }
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}
pub(crate) fn marker_bounds(point: Point, next: Point, marker: Marker) -> Option<Rect> {
    if marker.length <= 0.0 || marker.width <= 0.0 {
        return None;
    }
    let dx = (next.x - point.x).signum();
    let dy = (next.y - point.y).signum();
    if (next.x - point.x).abs() > EPSILON {
        Some(Rect::new(
            point.x.min(point.x + dx * marker.length),
            point.y - marker.width / 2.0,
            marker.length,
            marker.width,
        ))
    } else {
        Some(Rect::new(
            point.x - marker.width / 2.0,
            point.y.min(point.y + dy * marker.length),
            marker.width,
            marker.length,
        ))
    }
}
#[cfg(test)]
mod tests;

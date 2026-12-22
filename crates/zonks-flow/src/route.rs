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
    /// Every edge but this one: its stub's strip on a `shared-track` retry
    /// (`routing::space`), which another stub may meet.
    Stub(EdgeId),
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
    tracks: RefCell<TrackAxes>,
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
    /// The least distance between parallel runs of two routes that is not
    /// one line (`SEPARATION` clearances; zero tests nothing): a direct
    /// route closer beside another route's track is refused (`crowds`).
    pub separation: f64,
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
            tracks: RefCell::default(),
            stubs: vec![],
            stub_index: Index::new(vec![]),
            pending: vec![],
            pending_index: Index::new(vec![]),
            retired: FxHashSet::default(),
            separation: 0.0,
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
            (Tag::Edge(owner) | Tag::Stub(owner), edge) => edge != Some(owner),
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
    /// Whether an area obstacle other than `own` (an item's obstacle, as
    /// `routing::space` inflates it) and the stub strips meets the run
    /// `a`-`b` of `edge`.
    pub fn blocked_beside(&self, edge: Option<EdgeId>, a: Point, b: Point, own: Rect) -> bool {
        self.obstacles.query(segment_bounds(a, b), |i| {
            !matches!(self.tags[i], Tag::Stub(_))
                && self.border(i, edge).is_none()
                && self.applies(i, edge)
                && self.obstacles.rect(i) != own
                && self.obstacles.rect(i).intersects_segment(a, b)
        })
    }
    /// Whether `p` lies inside an obstacle that blocks every edge (an
    /// item's clearance, a label, a title band) other than `own`.
    pub fn fixed_beside(&self, p: Point, own: Rect) -> bool {
        self.obstacles.query(Rect::new(p.x, p.y, 0.0, 0.0), |i| {
            self.tags[i] == Tag::Fixed && self.obstacles.rect(i) != own && self.obstacles.rect(i).interior(p)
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
        self.tracks.get_mut().truncate(mark);
    }
    /// Visit committed tracks near `bounds` (those whose bounds touch it);
    /// stops when `visit` returns true.
    fn tracks_near(&self, bounds: Rect, mut visit: impl FnMut(usize, Point, Point) -> bool) -> bool {
        let mut axes = self.tracks.borrow_mut();
        axes.extend(&self.committed);
        axes.near(bounds, |i, a, b| !self.hidden[i] && visit(i, a, b))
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
    /// The visible committed tracks as they are now, for `crossed` over many
    /// paths while nothing commits: by orientation and sorted across it, so
    /// a run finds the tracks it may cross by binary search (long tracks
    /// make the index's boxes overlap).
    pub fn crossing_lines(&self) -> CrossingLines<'_> {
        let mut lines = CrossingLines {
            owners: &self.owners,
            horizontal: vec![],
            vertical: vec![],
        };
        for (i, &(a, b)) in self.committed.iter().enumerate() {
            if self.hidden[i] {
                continue;
            }
            // Only a horizontal run and a vertical one cross properly
            // (`proper_crossing`).
            if (a.y - b.y).abs() < EPSILON {
                lines.horizontal.push((a.y, a, b, i));
            }
            if (a.x - b.x).abs() < EPSILON {
                lines.vertical.push((a.x, a, b, i));
            }
        }
        lines.horizontal.sort_by(|p, q| p.0.total_cmp(&q.0));
        lines.vertical.sort_by(|p, q| p.0.total_cmp(&q.0));
        lines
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
    /// Whether the run `p`-`q` runs beside one of the first `committed`
    /// tracks of another route closer than `separation` (but not along it):
    /// the two would read as one line. The tracks of the edges whose trunks
    /// the run may share (`trunks`) are exempt.
    pub fn crowds(&self, edge: Option<EdgeId>, committed: usize, p: Point, q: Point, trunks: &[(EdgeId, (Point, Point))]) -> bool {
        let apart = self.separation;
        apart > EPSILON
            && self.tracks_near(segment_bounds(p, q).inflate(apart), |i, a, b| {
                let owner = self.owners[i];
                i < committed
                    && (edge.is_none() || owner != edge)
                    && !trunks.iter().any(|&(o, _)| owner == Some(o))
                    && beside_length(p, q, a, b, apart) > EPSILON
            })
    }
}
/// A snapshot of a space's visible committed tracks for crossing counts
/// (`RoutingSpace::crossing_lines`).
pub(crate) struct CrossingLines<'a> {
    owners: &'a [Option<EdgeId>],
    /// Horizontal tracks by y, vertical ones by x, with their track index.
    horizontal: Vec<(f64, Point, Point, usize)>,
    vertical: Vec<(f64, Point, Point, usize)>,
}
impl CrossingLines<'_> {
    /// `RoutingSpace::crossed` over the snapshot's tracks.
    pub fn crossed(&self, path: &[Point]) -> BTreeMap<Option<EdgeId>, usize> {
        let mut count = BTreeMap::new();
        for p in path.windows(2) {
            let (a, b) = (p[0], p[1]);
            // A proper crossing lies strictly inside the run, across it.
            let across = if (a.y - b.y).abs() < EPSILON {
                Some((&self.vertical, a.x.min(b.x), a.x.max(b.x)))
            } else if (a.x - b.x).abs() < EPSILON {
                Some((&self.horizontal, a.y.min(b.y), a.y.max(b.y)))
            } else {
                None
            };
            let Some((lines, low, high)) = across else { continue };
            let from = lines.partition_point(|l| l.0 <= low);
            for &(_, c, d, i) in lines[from..].iter().take_while(|l| l.0 < high) {
                if proper_crossing(a, b, c, d) {
                    *count.entry(self.owners[i]).or_insert(0) += 1;
                }
            }
        }
        count
    }
}
/// The committed tracks indexed so far, by orientation: horizontal ones
/// sorted by y, vertical ones by x (a query finds them by binary search;
/// long tracks would make a tree's boxes overlap), anything else scanned.
#[derive(Default)]
struct TrackAxes {
    /// How many committed tracks (a prefix) are indexed.
    len: usize,
    horizontal: Vec<(f64, Point, Point, usize)>,
    vertical: Vec<(f64, Point, Point, usize)>,
    other: Vec<(Point, Point, usize)>,
}
impl TrackAxes {
    /// Index the committed tracks past the indexed prefix.
    fn extend(&mut self, committed: &[(Point, Point)]) {
        let insert = |lines: &mut Vec<(f64, Point, Point, usize)>, key: f64, a: Point, b: Point, i: usize| {
            let at = lines.partition_point(|l| l.0 <= key);
            lines.insert(at, (key, a, b, i));
        };
        for (i, &(a, b)) in committed.iter().enumerate().skip(self.len) {
            if (a.y - b.y).abs() < EPSILON {
                insert(&mut self.horizontal, a.y, a, b, i);
            } else if (a.x - b.x).abs() < EPSILON {
                insert(&mut self.vertical, a.x, a, b, i);
            } else {
                self.other.push((a, b, i));
            }
        }
        self.len = self.len.max(committed.len());
    }
    /// Forget the tracks from `mark` on.
    fn truncate(&mut self, mark: usize) {
        if mark < self.len {
            self.horizontal.retain(|l| l.3 < mark);
            self.vertical.retain(|l| l.3 < mark);
            self.other.retain(|l| l.2 < mark);
            self.len = mark;
        }
    }
    /// Visit every indexed track whose bounds touch `bounds`; stops when
    /// `visit` returns true.
    fn near(&self, bounds: Rect, mut visit: impl FnMut(usize, Point, Point) -> bool) -> bool {
        let mut hit = |a: Point, b: Point, i: usize| touches(segment_bounds(a, b), bounds) && visit(i, a, b);
        // A track's key is its first point's coordinate across it, within
        // `EPSILON` of both ends': one touching `bounds` lies within twice
        // that of its extent.
        let mut scan = |lines: &[(f64, Point, Point, usize)], low: f64, high: f64| {
            let from = lines.partition_point(|l| l.0 < low - 2.0 * EPSILON);
            lines[from..]
                .iter()
                .take_while(|l| l.0 <= high + 2.0 * EPSILON)
                .any(|&(_, a, b, i)| hit(a, b, i))
        };
        scan(&self.horizontal, bounds.y, bounds.bottom())
            || scan(&self.vertical, bounds.x, bounds.right())
            || self.other.iter().any(|&(a, b, i)| hit(a, b, i))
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
    /// Whether the dock-to-stub run `dock`-`stub` leaves in the direction of
    /// one of the segment's own (`at_docks`), closer than a clearance beside
    /// it: a neighbouring port whose line the route's own run out of or into
    /// its port passes anyway (`search::SideLines` skips it).
    fn beside_own(&self, dock: Point, stub: Point) -> bool {
        let u = delta(dock, stub);
        self.docks.iter().flatten().any(|own| {
            let v = delta(own.point, own.stub);
            let parallel = (u.x * v.y - u.y * v.x).abs() <= EPSILON * (u.x.abs() + u.y.abs() + v.x.abs() + v.y.abs()) && u.x * v.x + u.y * v.y > 0.0;
            let apart = if u.x.abs() > u.y.abs() {
                (dock.y - own.point.y).abs()
            } else {
                (dock.x - own.point.x).abs()
            };
            parallel && apart < self.clearance - EPSILON
        })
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
/// The least distance, in clearances, between parallel runs of two routes
/// that do not share one line: closer, two runs read as one line (or a
/// line drawn twice). Half a clearance, the least spacing the channel
/// planner gives tracks in a tight band (`channel::TRACK_SPACING`); the
/// router's own grid keeps a clearance beside committed tracks. A search
/// pays for moves closer than this beside another route's track
/// (`search::CROWDED_COST`), a direct route is refused there
/// (`RoutingSpace::crowds`), and the channel planner orders verticals this
/// close like verticals on one line (`channel::levels_with`). Lane and
/// channel acceptance do not test it: refusing those runs sent so many
/// connectors to the general search that large graphs ran out of their
/// search budget (jdi #337).
pub(crate) const SEPARATION: f64 = 0.5;

/// The length along which the runs `a`-`b` and `c`-`d` lie parallel, more
/// than `EPSILON` and less than `apart` beside each other (runs on one line
/// share their length instead, `shared_length`).
pub(crate) fn beside_length(a: Point, b: Point, c: Point, d: Point, apart: f64) -> f64 {
    let near = |gap: f64| gap > EPSILON && gap < apart - EPSILON;
    if (a.x - b.x).abs() < EPSILON && (c.x - d.x).abs() < EPSILON && near((a.x - c.x).abs()) {
        (a.y.max(b.y).min(c.y.max(d.y)) - a.y.min(b.y).max(c.y.min(d.y))).max(0.0)
    } else if (a.y - b.y).abs() < EPSILON && (c.y - d.y).abs() < EPSILON && near((a.y - c.y).abs()) {
        (a.x.max(b.x).min(c.x.max(d.x)) - a.x.min(b.x).max(c.x.min(d.x))).max(0.0)
    } else {
        0.0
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

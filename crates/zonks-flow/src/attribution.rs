//! Crossing attribution (feature `attribution`, for measurement only).
//!
//! Every candidate the engine judges records its identity, its phase
//! timings and its crossing events at four stages:
//!
//! - `order`: link inversions of the final layer orders (the ordering's own
//!   view: normalized positions and interpolated long links, using the
//!   settled slots at the incoming or outgoing end of a nested group
//!   where transit and group-ending links share that side);
//! - `placement`: straight polylines through each connector's docks, stubs
//!   and dummies after coordinates, ports and label alignment;
//! - `channels`: the paths planned before the general router (channels,
//!   lanes, chains, and the lanes' direct or searched replacements); every
//!   other connector keeps its placement polyline;
//! - `routed`: the trial's routes, counted like `geometry::route_crossings`.
//!   The selected trial uses its component's routes in the finished drawing.
//!
//! An event is one proper crossing between two connectors, keyed by the
//! layer gap it lies in (the upper layer's rank) or the layer it lies on.
//! Without the feature this is compiled but never run (`recorder::Recorded`).
use crate::{RoutingMethods, geometry::*, model::*, order::Layered};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

#[cfg(test)]
mod tests;

/// Stage names, in pipeline order.
#[cfg_attr(not(feature = "attribution"), expect(dead_code))]
pub const STAGES: [&str; 4] = ["order", "placement", "channels", "routed"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CandidateRecord {
    /// The component (in `components::layout`'s order) and the trial's
    /// sequence number within it.
    pub component: usize,
    pub trial: usize,
    /// The refinement round.
    pub round: usize,
    /// The candidate's alignment (`candidate`, kept for older readers,
    /// equals `alignment`) and its variant.
    pub candidate: usize,
    pub alignment: usize,
    pub variant: String,
    pub replayed: bool,
    /// Hashes of every placed scope's ranking (working ranks and arcs) and
    /// final layer orders.
    pub rank_hash: u64,
    pub order_hash: u64,
    /// `ok`, or the error code that failed the candidate (its record then
    /// holds what it completed).
    pub outcome: String,
    /// A failed candidate's diagnostic (edge, scope and space of the
    /// failure).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<crate::Diagnostic>,
    /// Whether the trial passed the selection rule against its incumbent
    /// (always true for a round's candidates) and whether it is the
    /// component's result.
    pub admitted: bool,
    pub selected: bool,
    pub crossings: usize,
    pub bends: usize,
    /// Phase timings in milliseconds (scope phases summed over scopes).
    pub timings: Timings,
    /// The ordering scorer's totals over the final orders: crossings and
    /// cluster-side detours (penalties, not crossings).
    pub scorer_crossings: usize,
    pub scorer_detours: usize,
    /// Events per stage (`STAGES`); a stage a failed candidate did not
    /// reach is absent.
    pub stages: BTreeMap<String, Vec<Event>>,
    /// The first pair of connectors the layer orders model whose routed
    /// crossings exceed those of its order: pairs crossing more than once
    /// first, then in id order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_mismatch: Option<PairMismatch>,
    /// Each routed connector segment.
    pub edges: Vec<EdgeRecord>,
    /// Each placed scope's layers: rank and along-flow position.
    pub layers: Vec<ScopeLayers>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub a: EdgeId,
    pub b: EdgeId,
    pub scope: ScopeId,
    /// The upper layer's rank of the gap, or the layer's own rank when
    /// `on_layer`.
    pub gap: i64,
    pub on_layer: bool,
    /// Where the segments cross (none for `order`).
    pub point: Option<Point>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PairMismatch {
    pub pair: [EdgeId; 2],
    /// The stage that introduces the excess that lasts to the final geometry
    /// (`placement`, `channels`, `routed` or `improvement`).
    pub stage: String,
    /// Order, placement, channels, routed before improvements, and final.
    pub crossings: [usize; 5],
}

impl CandidateRecord {
    /// The first mismatched pair (`first_mismatch`) of a routed candidate
    /// whose final crossings are `finished`: its routed stage's, or the
    /// finished drawing's once improvements moved its routes. Only among
    /// connectors with order segments (`EdgeRecord::order_segments`, so after
    /// the edges are recorded): one the orders do not model (a loop, a
    /// connector within one rank or beside a portal, any on a grid) has no
    /// order to exceed.
    pub(crate) fn mismatch(&self, finished: &[Event]) -> Option<PairMismatch> {
        let baseline = self.stages.get("order")?;
        let routed = self.stages.get("routed")?;
        let modeled: std::collections::BTreeSet<EdgeId> = (self.edges.iter()).filter(|e| !e.order_segments.is_empty()).map(|e| e.edge).collect();
        let counts = |events: &[Event]| {
            let mut pairs = BTreeMap::<_, usize>::new();
            for e in events {
                *pairs.entry([e.a, e.b]).or_default() += 1;
            }
            pairs
        };
        let ordered = counts(baseline);
        let (pair, total) = counts(finished)
            .into_iter()
            .filter(|(p, n)| *n > ordered.get(p).copied().unwrap_or(0) && p.iter().all(|e| modeled.contains(e)))
            .min_by_key(|(p, n)| (*n < 2, *p))?;
        let occurrences = |events: &[Event]| events.iter().filter(|e| [e.a, e.b] == pair).count();
        let crossings = [
            ordered.get(&pair).copied().unwrap_or(0),
            occurrences(self.stages.get("placement")?),
            occurrences(self.stages.get("channels")?),
            occurrences(routed),
            total,
        ];
        let last_agreement = crossings[..4]
            .iter()
            .rposition(|&n| n <= crossings[0])
            .expect("the order agrees with itself");
        Some(PairMismatch {
            pair,
            stage: ["placement", "channels", "routed", "improvement"][last_agreement].into(),
            crossings,
        })
    }
}

/// A working link as it crosses one occupied rank gap, including port offsets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrderSegment {
    pub ranks: [i64; 2],
    pub positions: [f64; 2],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EdgeRecord {
    pub edge: EdgeId,
    pub scope: ScopeId,
    /// Working ranks (the layers' ranks; items on even ranks) of the
    /// upstream and downstream end, and whether the connector runs against
    /// the flow.
    pub upper: Option<i64>,
    pub lower: Option<i64>,
    pub reversed: bool,
    pub labeled: bool,
    /// Physical sides and dock positions of the source and target in the
    /// pre-routing component frame.
    #[serde(default)]
    pub docks: [Option<(Side, Point)>; 2],
    /// Normalized positions in the settled layer orders, one per rank gap
    /// its links span, in the layering's ranks: at an open group's end the
    /// chain starts at the group's anchor, not at `upper` or `lower`, and a
    /// border port's layer is a rank of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order_segments: Vec<OrderSegment>,
    /// Only the segment in the layout owner holds the reservation. A carrier
    /// beside a dock or on a shelf has no working rank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<CarrierRecord>,
    /// How the segment was routed (a `RoutingMethods` field name).
    pub method: String,
    /// Planning outcomes before the final router (`lane_unaligned`,
    /// `label_lane_unaligned`, `lane_rejected`, `label_lane_rejected`,
    /// `lane_partial`, `channel_rejected`) and after it (`rerouted`).
    pub flags: Vec<String>,
    /// Working ranks of the item layers above the gaps where a chain
    /// changes column (a label layer may lie inside such a gap).
    pub middles: Vec<i64>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CarrierRecord {
    pub rank: Option<i64>,
    pub envelope: Rect,
    pub start: Point,
    pub end: Point,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScopeLayers {
    pub scope: ScopeId,
    /// `(rank, along)` per layer, along increasing downstream
    /// (`channel::to_frame`), in scene coordinates.
    pub layers: Vec<(i64, f64)>,
}

/// What a scope's placement reports (`scope::place`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ScopeRecord {
    pub events: Vec<Event>,
    pub order_segments: BTreeMap<EdgeId, Vec<OrderSegment>>,
    pub label_ranks: BTreeMap<EdgeId, i64>,
    pub scorer: (usize, usize),
    pub rank_hash: u64,
    pub order_hash: u64,
    pub timings: Timings,
    /// `(rank, along)` per layer, scope-relative.
    pub layers: Vec<(i64, f64)>,
}
/// What routing reports (`routing::route_scene`).
#[derive(Clone, Debug, Default)]
pub(crate) struct RouteProbe {
    /// Planned paths per segment before the general router.
    pub planned: BTreeMap<(EdgeId, ScopeId), Vec<Point>>,
    /// Whether planning finished (`planned` is complete).
    pub planned_done: bool,
    pub methods: BTreeMap<(EdgeId, ScopeId), String>,
    pub flags: BTreeMap<(EdgeId, ScopeId), Vec<String>>,
    pub middles: BTreeMap<(EdgeId, ScopeId), Vec<i64>>,
    /// The candidate's record as far as it got (kept when it fails).
    pub partial: Option<Box<CandidateRecord>>,
}

impl RouteProbe {
    pub fn flag(&mut self, edge: EdgeId, scope: ScopeId, flag: &str) {
        self.flags.entry((edge, scope)).or_default().push(flag.into());
    }
}

/// What routing reports, recorded through the router (`Router::probe`).
impl crate::recorder::Recorded<RouteProbe> {
    /// A planning outcome of the segment (`RouteProbe::flag`).
    #[inline]
    pub(crate) fn flag(&mut self, edge: EdgeId, scope: ScopeId, flag: &str) {
        self.with(|p| p.flag(edge, scope, flag));
    }
    /// How the segment was routed: the method counter that grew from
    /// `before` to `after`.
    #[inline]
    pub(crate) fn method(&mut self, edge: EdgeId, scope: ScopeId, before: &crate::recorder::Recorded<RoutingMethods>, after: &RoutingMethods) {
        self.with(|p| {
            before.read(|before| {
                p.methods.insert((edge, scope), method(before, after));
            });
        });
    }
}

/// Phase timings in milliseconds. They are measurements, not results: any
/// two compare equal, so repeated layouts stay equal (determinism checks).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timings(pub BTreeMap<String, f64>);
impl PartialEq for Timings {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Work counters of the ordering's scorer and sweeps on this thread, summed
/// since the last `take_order_counters` (measurement only: which paths run
/// how often and on what sizes). Histograms count by `bucket`: entry `i`
/// holds the values `2^(i-1) ..= 2^i - 1` (entry 0 the zeros), the last
/// entry everything above.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OrderCounters {
    /// Window counts: general (by pieces, with a histogram of their
    /// pieces) and unit (`Scorer::count_window`).
    pub count_general: u64,
    pub count_general_pieces: [u64; 12],
    pub count_unit: u64,
    /// Small sorts by caller: calls and elements sorted.
    pub sort_count_keys: (u64, u64),
    pub sort_neighbors: (u64, u64),
    pub sort_unit_pairs: (u64, u64),
}
/// The histogram entry of `n` (`OrderCounters`).
pub(crate) fn bucket(histogram: &mut [u64], n: usize) {
    let i = (usize::BITS - n.leading_zeros()) as usize;
    histogram[i.min(histogram.len() - 1)] += 1;
}
#[cfg(feature = "attribution")]
thread_local! {
    static ORDER: std::cell::RefCell<OrderCounters> = Default::default();
}
/// Records into this thread's `OrderCounters` (not run without the
/// feature, as `recorder::Recorded::with`).
#[inline]
#[cfg_attr(not(feature = "attribution"), expect(unused_variables))]
pub(crate) fn order(record: impl FnOnce(&mut OrderCounters)) {
    #[cfg(feature = "attribution")]
    ORDER.with_borrow_mut(record);
}
/// This thread's `OrderCounters` since the last call, reset.
#[cfg(feature = "attribution")]
pub fn take_order_counters() -> OrderCounters {
    ORDER.take()
}

pub(crate) fn add_time(timings: &mut Timings, key: &str, since: crate::recorder::Stamp) {
    *timings.0.entry(key.into()).or_default() += since.elapsed_ms();
}

pub(crate) fn hash(value: impl Hash) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    value.hash(&mut h);
    h.finish()
}

/// The routing method whose counter grew between two snapshots.
pub(crate) fn method(before: &RoutingMethods, after: &RoutingMethods) -> String {
    let fields = |m: &RoutingMethods| {
        [
            ("channel", m.channel),
            ("lane", m.lane),
            ("chain", m.chain),
            ("label_lane", m.label_lane),
            ("direct", m.direct),
            ("corridor", m.corridor),
            ("label", m.label),
            ("search", m.search),
        ]
    };
    fields(before)
        .iter()
        .zip(fields(after))
        .filter(|(a, b)| b.1 > a.1)
        .map(|(a, _)| a.0)
        .collect::<Vec<_>>()
        .join("+")
}

/// Link inversions between adjacent layers of the final orders (`events`)
/// and every link's positions in each gap (`order_segments`), positions
/// shifted to their ports and long links interpolated as the ordering scorer does.
/// Pairs of links of one edge are skipped.
pub(crate) fn record_order(g: &Layered, scope: ScopeId, record: &mut ScopeRecord) {
    use crate::ix::{IxVec, LayerIx, VertexIx};
    let n = g.nodes.len();
    // Layer positions (window `w` lies between layers `w` and `w + 1`).
    let mut layer_of = IxVec::filled(n, usize::MAX);
    let mut pos = IxVec::filled(n, 0);
    let mut width = IxVec::filled(n, 1);
    for (li, layer) in g.layers.iter_enumerated() {
        for (k, &v) in layer.iter().enumerate() {
            layer_of[v] = li.index();
            pos[v] = k;
            width[v] = layer.len();
        }
    }
    let at = |v: VertexIx, port| (pos[v] as f64 + 0.5) / width[v] as f64 + crate::order::port_shift(port, width[v]);
    for w in 0..g.layers.len().saturating_sub(1) {
        let (low, high) = (g.nodes[g.layers[LayerIx::new(w)][0]].rank, g.nodes[g.layers[LayerIx::new(w + 1)][0]].rank);
        let segments: Vec<(EdgeId, f64, f64)> = g
            .links
            .iter()
            .filter(|l| layer_of[l.source] <= w && layer_of[l.target] > w)
            .filter(|l| layer_of[l.source] < layer_of[l.target])
            .map(|l| {
                let (s, t) = (g.nodes[l.source].rank, g.nodes[l.target].rank);
                let (x, y) = (at(l.source, l.source_port), at(l.target, l.target_port));
                let length = (t - s) as f64;
                (l.edge, x + (y - x) * (low - s) as f64 / length, x + (y - x) * (high - s) as f64 / length)
            })
            .collect();
        for &(edge, x, y) in &segments {
            record.order_segments.entry(edge).or_default().push(OrderSegment {
                ranks: [low, high],
                positions: [x, y],
            });
        }
        for (p, q) in crossing_pairs(segments) {
            if p == q {
                continue;
            }
            record.events.push(Event {
                a: p.min(q),
                b: p.max(q),
                scope,
                gap: low,
                on_layer: false,
                point: None,
            });
        }
    }
}

/// The crossing pairs of one window's segments `(edge, start, end)`, with
/// the ordering scorer's tie handling (`Scorer::count_window`): segments in
/// `(start, end)` order, ends within `EPSILON` of a group's first end in
/// that group; an earlier segment crosses a later one ending in a lower
/// group.
fn crossing_pairs(mut segments: Vec<(EdgeId, f64, f64)>) -> Vec<(EdgeId, EdgeId)> {
    segments.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.total_cmp(&b.2)));
    let mut ends: Vec<f64> = segments.iter().map(|s| s.2).collect();
    ends.sort_by(f64::total_cmp);
    let mut targets: Vec<f64> = vec![];
    for end in ends {
        if targets.last().is_none_or(|t| (end - *t).abs() >= EPSILON) {
            targets.push(end);
        }
    }
    let group: Vec<usize> = segments.iter().map(|s| targets.partition_point(|&t| t < s.2 - EPSILON)).collect();
    let mut pairs = vec![];
    for (j, q) in segments.iter().enumerate() {
        for (i, p) in segments[..j].iter().enumerate() {
            if group[i] > group[j] {
                pairs.push((p.0, q.0));
            }
        }
    }
    pairs
}

/// The point where two segments cross (they do, by `segments_cross`).
fn intersection(a: Point, b: Point, c: Point, d: Point) -> Point {
    let (r, s) = (Point::new(b.x - a.x, b.y - a.y), Point::new(d.x - c.x, d.y - c.y));
    let denominator = r.x * s.y - r.y * s.x;
    let t = ((c.x - a.x) * s.y - (c.y - a.y) * s.x) / denominator;
    Point::new(a.x + t * r.x, a.y + t * r.y)
}

/// Rebuild a selected candidate's routed stage after edges move in the packed
/// scene. Its recorded layer coordinates are local to the original component.
pub(crate) struct PackedComponent {
    pub offset: Point,
    scopes: Vec<(Rect, Direction)>,
    edges: Vec<EdgeId>,
}
impl PackedComponent {
    pub fn new(h: &crate::hierarchy::Hierarchy, scene: &LayoutScene, offset: Point) -> Self {
        let groups: BTreeMap<_, _> = scene.groups.iter().map(|g| (g.id, g.bounds)).collect();
        let scopes = h
            .scopes
            .iter()
            .map(|s| {
                let bounds = s.group.map_or(scene.bounds, |g| groups[&g]);
                (bounds, s.direction)
            })
            .collect();
        Self {
            offset,
            scopes,
            edges: scene.edges.iter().map(|e| e.id).collect(),
        }
    }

    pub fn record(&self, routes: &BTreeMap<EdgeId, &EdgeRoute>, record: &mut CandidateRecord) {
        let undo = Point::new(-self.offset.x, -self.offset.y);
        let locator = Locator {
            scopes: record
                .layers
                .iter()
                .map(|s| {
                    let (bounds, direction) = self.scopes[s.scope.0 as usize];
                    (s.scope, bounds, direction, s.layers.as_slice())
                })
                .collect(),
        };
        let routes = self.edges.iter().map(|id| (*id, routes[id].points.as_slice()));
        record.bends = routes.clone().map(|(_, p)| p.len().saturating_sub(2)).sum();
        let events = locator.events(routes, undo);
        record.first_mismatch = record.mismatch(&events);
        record.crossings = events.len();
        record.stages.insert("routed".into(), events);
    }
}

/// A placed scope as the locator sees it: its region, direction and layers
/// `(rank, along)`.
pub(crate) type LocatedScope<'a> = (ScopeId, Rect, Direction, &'a [(i64, f64)]);
/// Where an event lies: the innermost scope region holding the point, and
/// its gap or layer there.
pub(crate) struct Locator<'a> {
    pub scopes: Vec<LocatedScope<'a>>,
}
impl Locator<'_> {
    fn locate(&self, p: Point) -> (ScopeId, i64, bool) {
        let Some(&(scope, _, d, layers)) = self
            .scopes
            .iter()
            .filter(|s| s.1.contains(p))
            .min_by(|a, b| (a.1.width * a.1.height).total_cmp(&(b.1.width * b.1.height)))
        else {
            return (ScopeId(0), i64::MIN, false);
        };
        let along = crate::channel::to_frame(d, p).1;
        if let Some(&(rank, _)) = layers.iter().find(|l| (l.1 - along).abs() <= EPSILON) {
            return (scope, rank, true);
        }
        let upper = layers
            .iter()
            .filter(|l| l.1 < along)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(i64::MIN, |l| l.0);
        (scope, upper, false)
    }
    /// Crossing events between connector routes, counted like
    /// `geometry::route_crossings` (simplified routes, proper crossings).
    /// Intersections use the routes' coordinates. `to_local` translates the
    /// resulting points into the component frame of the recorded layers.
    pub fn events<'a>(&self, routes: impl Iterator<Item = (EdgeId, &'a [Point])>, to_local: Point) -> Vec<Event> {
        let simplified: Vec<(EdgeId, Vec<Point>, Rect)> = routes
            .map(|(e, p)| {
                let p = crossing_points(p);
                let bounds = p
                    .iter()
                    .fold(Rect::new(p[0].x, p[0].y, 0.0, 0.0), |r, q| r.union(Rect::new(q.x, q.y, 0.0, 0.0)));
                (e, p, bounds)
            })
            .collect();
        let mut events = vec![];
        for (i, (e, p, r)) in simplified.iter().enumerate() {
            for (f, q, s) in &simplified[i + 1..] {
                if !r.inflate(EPSILON).overlaps(s.inflate(EPSILON)) {
                    continue;
                }
                for u in p.windows(2) {
                    for v in q.windows(2) {
                        if segments_cross(u[0], u[1], v[0], v[1]) {
                            let point = intersection(u[0], u[1], v[0], v[1]).translated(to_local);
                            let (scope, gap, on_layer) = self.locate(point);
                            events.push(Event {
                                a: (*e).min(*f),
                                b: (*e).max(*f),
                                scope,
                                gap,
                                on_layer,
                                point: Some(point),
                            });
                        }
                    }
                }
            }
        }
        events
    }
}

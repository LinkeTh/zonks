//! Planning a scope's connectors before the general router: ordinary
//! connectors between adjacent layers as channels, long connectors along
//! their corridors (`CorridorPlan`), whose pieces in each layer gap that
//! gap's channel plans with everything else crossing it.
use super::{Inputs, LabelParts, PlannedRoutes, assemble};
use crate::{
    channel,
    diagnostics::*,
    geometry::*,
    hierarchy::*,
    labels::LabelReservation,
    meter,
    model::*,
    route::{Router, RoutingSpace},
    spatial::segment_bounds,
};
use std::collections::BTreeMap;

/// Which piece of a connector a channel plans.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Piece {
    /// A connector between adjacent layers.
    Whole,
    /// The `k`-th gap piece of a corridor plan.
    Gap(usize),
}

/// A long connector's way through its corridor, upstream to downstream: gap
/// pieces, each planned by its gap's channel together with everything else
/// crossing that gap, joined by fixed runs. A run is straight through the
/// layers between two pieces (one piece's end and the next one's start share
/// their column); one run may hold the label's carrier.
pub(super) struct CorridorPlan {
    /// Index of the segment in the scope that produced the plan.
    pub segment: usize,
    pub edge: EdgeId,
    /// Whether the connector runs against the flow: it is planned upstream
    /// to downstream, then reversed.
    pub reversed: bool,
    /// Upstream first: the first piece leaves the upper stub, the last one
    /// enters the lower stub.
    pub pieces: Vec<GapPiece>,
    /// A labeled connector's carrier.
    pub carrier: Option<Carrier>,
}
/// A piece of a corridor plan in one layer gap.
pub(super) struct GapPiece {
    /// The upper rank of its gap.
    pub gap: i64,
    pub start: Point,
    pub end: Point,
}
/// A label's carrier on a corridor plan's run after the piece `after`,
/// upstream end first.
pub(super) struct Carrier {
    pub after: usize,
    pub near: Point,
    pub far: Point,
}
impl CorridorPlan {
    /// Whether its column changes between layers: pieces between the first
    /// and the last.
    pub fn chain(&self) -> bool {
        self.pieces.len() > 2
    }
    /// The upper ranks of the gaps of its pieces between the first and the
    /// last (crossing attribution).
    pub fn middles(&self) -> Vec<i64> {
        let inner = 1..self.pieces.len().saturating_sub(1);
        self.pieces.get(inner).map_or(vec![], |p| p.iter().map(|p| p.gap).collect())
    }
}

/// A connector segment between two layers of its scope, upstream to
/// downstream.
struct Span {
    segment: usize,
    edge: EdgeId,
    reversed: bool,
    /// The upper and the lower stub.
    start: Point,
    end: Point,
    /// The upper and the lower layer.
    top: i64,
    bottom: i64,
}

/// A scope's layers along the flow: its occupied ranks and the free band
/// between two layers.
pub(super) struct Bands {
    clearance: f64,
    occupied: Vec<i64>,
    /// Per rank, in the same visiting order as a scan per call: the
    /// furthest outgoing stub, the nearest incoming stub and the items'
    /// extent along the flow (`band` runs per lane gap).
    outgoing_stub: rustc_hash::FxHashMap<i64, f64>,
    incoming_stub: rustc_hash::FxHashMap<i64, f64>,
    extents: rustc_hash::FxHashMap<i64, (f64, f64)>,
}
impl Bands {
    pub fn new(cx: &Inputs<'_>, scope: &ScopePlan) -> Self {
        let (h, index) = (cx.h, cx.index);
        let d = scope.direction;
        let rank = |item: Endpoint| index.items[&item].rank;
        let mut occupied: Vec<i64> = scope.items.iter().map(|&i| rank(i)).collect();
        occupied.sort_unstable();
        occupied.dedup();
        let mut outgoing_stub = rustc_hash::FxHashMap::<i64, f64>::default();
        let mut incoming_stub = rustc_hash::FxHashMap::<i64, f64>::default();
        for end in cx.docks.in_scope(scope.id) {
            let Some(item) = end.item.filter(|item| !matches!(item, Endpoint::Group(g) if h.is_open(*g))) else {
                continue;
            };
            let along = channel::to_frame(d, end.dock.stub).1;
            let r = rank(item);
            if end.side == d.outgoing() {
                let e = outgoing_stub.entry(r).or_insert(f64::NEG_INFINITY);
                *e = e.max(along);
            }
            if end.side == d.incoming() {
                let e = incoming_stub.entry(r).or_insert(f64::INFINITY);
                *e = e.min(along);
            }
        }
        // Border ports: the stubs of the scope's own portals at their ranks.
        for (segment, source) in (scope.segments.iter()).flat_map(|s| [(s, true), (s, false)]) {
            let Some(end) = cx.docks.get(segment, source) else {
                continue;
            };
            let Some((r, _)) = border_end(cx, scope, &occupied, segment, source, end) else {
                continue;
            };
            let along = channel::to_frame(d, end.dock.stub).1;
            let stubs = if r < occupied[0] { &mut outgoing_stub } else { &mut incoming_stub };
            let e = stubs.entry(r).or_insert(along);
            *e = if r < occupied[0] { e.max(along) } else { e.min(along) };
        }
        let mut extents = rustc_hash::FxHashMap::<i64, (f64, f64)>::default();
        for &i in &scope.items {
            let rect = index.rect(i);
            let p = channel::to_frame(d, Point::new(rect.x, rect.y)).1;
            let q = channel::to_frame(d, Point::new(rect.right(), rect.bottom())).1;
            let e = extents.entry(rank(i)).or_insert((f64::INFINITY, f64::NEG_INFINITY));
            *e = (e.0.min(p.min(q)), e.1.max(p.max(q)));
        }
        let mut ranks: Vec<i64> = outgoing_stub
            .keys()
            .chain(incoming_stub.keys())
            .copied()
            .filter(|r| occupied.binary_search(r).is_err())
            .collect();
        ranks.sort_unstable();
        ranks.dedup();
        occupied.extend(ranks);
        occupied.sort_unstable();
        Self {
            clearance: cx.request.options.edge_clearance,
            occupied,
            outgoing_stub,
            incoming_stub,
            extents,
        }
    }
    /// The occupied ranks, ascending.
    pub fn occupied(&self) -> &[i64] {
        &self.occupied
    }
    /// The next occupied rank after `r`.
    pub fn next(&self, r: i64) -> Option<i64> {
        self.occupied.get(self.occupied.partition_point(|&x| x <= r)).copied()
    }
    /// The last occupied rank before `r`.
    pub fn previous(&self, r: i64) -> Option<i64> {
        self.occupied.partition_point(|&x| x < r).checked_sub(1).map(|i| self.occupied[i])
    }
    /// The free band between two layers: their stubs, or the layers' own
    /// extents when one side has no stub (a lane passing a layer).
    pub fn band(&self, upper_rank: i64, lower_rank: i64) -> Option<(f64, f64)> {
        let mut upper = self.outgoing_stub.get(&upper_rank).copied().unwrap_or(f64::NEG_INFINITY);
        let mut lower = self.incoming_stub.get(&lower_rank).copied().unwrap_or(f64::INFINITY);
        let extent = |r: i64| self.extents.get(&r).copied().unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
        if upper == f64::NEG_INFINITY {
            upper = extent(upper_rank).1 + self.clearance;
        }
        if lower == f64::INFINITY {
            lower = extent(lower_rank).0 - self.clearance;
        }
        (upper < lower).then_some((upper, lower))
    }
}

/// An end on the scope's own portal whose place a border port fixed
/// (`scope::layering::border_ports`, nested groups only): the port gave it
/// a corridor through the layers, so it is planned like an item's end at a
/// rank before the first (the incoming side; it leaves along the flow) or
/// after the last (`occupied`, the items' ranks). Its rank and the side it
/// acts as.
fn border_end(
    cx: &Inputs<'_>,
    scope: &ScopePlan,
    occupied: &[i64],
    segment: &ScopeSegment,
    source: bool,
    end: &crate::docks::End,
) -> Option<(i64, Side)> {
    let Terminal::Boundary(id) = segment.terminal(source) else {
        return None;
    };
    let portal = &cx.h.portals[id.0 as usize];
    let d = scope.direction;
    let (&first, &last) = (occupied.first()?, occupied.last()?);
    if end.item.is_some() || scope.group != Some(portal.group) || !cx.border_ports.contains(&id) {
        return None;
    }
    if end.side == d.incoming() {
        Some((first - 1, d.outgoing()))
    } else if end.side == d.outgoing() {
        Some((last + 1, d.incoming()))
    } else {
        None
    }
}

/// Plan `scope`'s channels and corridors: ordinary connectors between
/// adjacent layers get coordinated channel tracks first, and so do the gap
/// pieces of long connectors that follow their corridor (`CorridorPlan`);
/// everything else is routed against them afterwards.
pub(super) fn scope(
    cx: &Inputs<'_>,
    scope: &ScopePlan,
    spaces: &mut BTreeMap<ScopeId, RoutingSpace>,
    router: &mut Router,
    methods: &mut RoutingMethods,
    planned: &mut PlannedRoutes,
    label_lanes: &mut BTreeMap<(EdgeId, ScopeId), LabelParts>,
) -> Result<(), LayoutError> {
    let c = cx.request.options.edge_clearance;
    let (h, index, docks) = (cx.h, cx.index, cx.docks);
    let d = scope.direction;
    let rank = |item: Endpoint| index.items[&item].rank;
    let bands = Bands::new(cx, scope);
    let mut items: Vec<i64> = scope.items.iter().map(|&i| rank(i)).collect();
    items.sort_unstable();
    items.dedup();
    // Keyed by edge, whether the connector runs against the flow, and which
    // piece of it a channel plans.
    let mut channels = BTreeMap::<i64, (Vec<channel::Connector<_>>, Vec<_>)>::new();
    let mut plans = Vec::new();
    // Built for the first lane that asks what lies beside it.
    let corridors = std::cell::OnceCell::new();
    // The runs of the lanes moved onto a port's line so far.
    let mut moved = Vec::new();
    // Each item with its loops' room beyond its sides: their stubs and the
    // turn past them (`spacing::EndSides::loop_reach`). Lanes keep off it.
    let mut looped = BTreeMap::<Endpoint, Rect>::new();
    // The items' boxes (with their loops' room) by rank, built for the
    // first lane that asks.
    let boxes = std::cell::OnceCell::new();
    for segment in scope.segments.iter().filter(|s| cx.facts.visible(s.edge)) {
        let (Some(a), Some(b)) = (docks.get(segment, true), docks.get(segment, false)) else {
            continue;
        };
        let Some(item) = a.item.filter(|_| a.item == b.item) else {
            continue;
        };
        let m = cx.request.graph.edge(segment.edge);
        let reach = -(m.source_marker.length.max(m.target_marker.length) + 3.0 * c);
        let grow = match a.side {
            Side::Top => Insets {
                top: reach,
                ..Insets::default()
            },
            Side::Right => Insets {
                right: reach,
                ..Insets::default()
            },
            Side::Bottom => Insets {
                bottom: reach,
                ..Insets::default()
            },
            Side::Left => Insets {
                left: reach,
                ..Insets::default()
            },
        };
        let room = looped.get(&item).copied().unwrap_or_else(|| index.rect(item));
        looped.insert(item, room.union(index.rect(item).inset(grow)));
    }
    for (i, segment) in scope.segments.iter().enumerate() {
        if !cx.facts.visible(segment.edge) {
            continue;
        }
        let label = cx.reservations.get(&segment.edge).filter(|l| l.scope == scope.id);
        let (Some(a), Some(b)) = (docks.get(segment, true), docks.get(segment, false)) else {
            continue;
        };
        // Each end's rank and the side it acts as.
        let at = |end: &crate::docks::End, source: bool| match end.item {
            Some(item) => Some((rank(item), end.side)),
            None => border_end(cx, scope, &items, segment, source, end),
        };
        let (Some((ra, sa)), Some((rb, sb))) = (at(a, true), at(b, false)) else {
            continue;
        };
        let (ia, ib) = (a.item, b.item);
        // An end on an open group's box is planned like any other: its
        // dock lies on the box border, its stub outside the box.
        if matches!(ia, Some(Endpoint::Group(g)) if h.is_open(g)) || matches!(ib, Some(Endpoint::Group(g)) if h.is_open(g)) {
            methods.open_box += 1;
        }
        if ia == ib {
            continue;
        }
        let (upper, lower, reversed) = if sa == d.outgoing() && sb == d.incoming() {
            ((a, ra), (b, rb), false)
        } else if sa == d.incoming() && sb == d.outgoing() {
            ((b, rb), (a, ra), true)
        } else {
            continue;
        };
        let span = Span {
            segment: i,
            edge: segment.edge,
            reversed,
            start: upper.0.dock.stub,
            end: lower.0.dock.stub,
            top: upper.1,
            bottom: lower.1,
        };
        let (top, bottom) = (span.top, span.bottom);
        if let Some(label) = label {
            // A long labeled connector whose corridor changes column (with
            // a transit per layer) is a chain through its carrier.
            let lane = labeled_lane(cx, scope, &bands, &span, label).or_else(|| {
                let corridor = cx.corridors.get(&(scope.id, segment.edge))?;
                chain(scope, &bands, &span, corridor, Some(label))
            });
            match lane {
                Some(plan) => plans.push(plan),
                None => {
                    methods.label_lane_unaligned += 1;
                    router.probe.flag(segment.edge, scope.id, "label_lane_unaligned");
                }
            }
            continue;
        }
        if bands.next(top) == Some(bottom) {
            channels.entry(top).or_default().0.push(channel::Connector {
                key: (segment.edge, reversed, Piece::Whole),
                start: span.start,
                end: span.end,
            });
            continue;
        }
        let (Some(_), Some(_)) = (bands.next(top), bands.previous(bottom)) else {
            continue;
        };
        if top >= bottom {
            continue;
        }
        let Some(corridor) = cx.corridors.get(&(scope.id, segment.edge)) else {
            continue;
        };
        let first = channel::to_frame(d, corridor[0]).0;
        if corridor.iter().any(|&p| (channel::to_frame(d, p).0 - first).abs() > EPSILON) {
            match chain(scope, &bands, &span, corridor, None) {
                Some(plan) => plans.push(plan),
                None => {
                    methods.lane_unaligned += 1;
                    router.probe.flag(segment.edge, scope.id, "lane_unaligned");
                }
            }
            continue;
        }
        plans.extend(straight_lane(
            cx,
            scope,
            &bands,
            &spaces[&scope.id],
            &corridors,
            &|| boxes.get_or_init(|| ranked_boxes(scope, cx.index, &looped)),
            &mut moved,
            &span,
            first,
        ));
    }
    beyond_labels(cx, scope, &bands, &mut channels, &mut plans)?;
    for plan in &plans {
        for (k, piece) in plan.pieces.iter().enumerate() {
            let (connectors, carriers) = channels.entry(piece.gap).or_default();
            if plan.carrier.as_ref().is_some_and(|carrier| carrier.after + 1 == k) && plan.pieces[k - 1].gap == piece.gap {
                carriers.push((connectors.len() - 1, connectors.len()));
            }
            connectors.push(channel::Connector {
                key: (plan.edge, plan.reversed, Piece::Gap(k)),
                start: piece.start,
                end: piece.end,
            });
        }
    }
    let mut pieces = BTreeMap::<(EdgeId, Piece), Vec<Point>>::new();
    // Every planned channel path, upstream to downstream: a corridor may
    // share a merged port's trunk with them.
    let mut siblings = Vec::<(EdgeId, Vec<Point>)>::new();
    // In a vertical flow the scope's own title lies across its tracks and
    // blocks them as labels do (`space::build` makes it an obstacle): a
    // track planned through it is rejected and searched alone.
    let titled = scope.group.filter(|_| !d.horizontal()).into_iter().filter_map(|g| {
        let item = &index.items[&Endpoint::Group(g)];
        Some(crate::model::title_band(item.bounds, item.title?, c))
    });
    let labels: Vec<Rect> = (cx.reservations.values())
        .filter(|r| r.scope == scope.id)
        .map(|r| r.envelope.inflate(c))
        .chain(titled)
        .collect();
    // Each edge's first segment here.
    let mut segment_of = rustc_hash::FxHashMap::<EdgeId, &ScopeSegment>::default();
    for segment in scope.segments.iter().rev() {
        segment_of.insert(segment.edge, segment);
    }
    for (upper_rank, (connectors, carriers)) in channels {
        let Some(lower_rank) = bands.next(upper_rank) else {
            continue;
        };
        let Some((upper, lower)) = bands.band(upper_rank, lower_rank) else {
            continue;
        };
        let mut paths = channel::plan(d, &connectors, (upper, lower), &labels, c);
        channel::coordinate_labels(d, &connectors, (upper, lower), &labels, c, &carriers, &mut paths)?;
        if !plans.is_empty() {
            siblings.extend(paths.iter().map(|(key, path)| (key.0, path.clone())));
        }
        let space = spaces.get_mut(&scope.id).unwrap();
        // Planned paths only share a merged port's trunk with each other;
        // check them against what was committed before this channel.
        let before = space.committed_len();
        for connector in &connectors {
            let (edge, reversed, piece) = connector.key;
            let Some(mut path) = paths.remove(&connector.key) else {
                continue;
            };
            if piece != Piece::Whole {
                pieces.insert((edge, piece), path);
                continue;
            }
            // The planner works upstream to downstream; a feedback path
            // is checked in its semantic direction, since an open
            // group's border may be crossed one way only.
            if reversed {
                path.reverse();
            }
            if !space.clear(edge, before, &path) {
                methods.channel_rejected += 1;
                router.probe.flag(edge, scope.id, "channel_rejected");
                continue;
            }
            let segment = segment_of[&edge];
            let mut full = vec![docks.dock(segment, true).point];
            full.extend(path);
            full.push(docks.dock(segment, false).point);
            simplify(&mut full);
            space.commit_owned(&full, Some(edge));
            planned.insert((edge, scope.id), (full, assemble::Planned::Channel));
        }
    }
    let space = spaces.get_mut(&scope.id).unwrap();
    assemble::corridors(cx, scope, space, &plans, &pieces, &siblings, router, methods, planned, label_lanes);
    Ok(())
}

/// A labeled connector's lane straight through its label's carrier: its
/// entry piece reaches the carrier's near end, its exit piece leaves the far
/// end, and the corridor's other dummies must lie on the carrier's line.
fn labeled_lane(cx: &Inputs<'_>, scope: &ScopePlan, bands: &Bands, span: &Span, label: &LabelReservation) -> Option<CorridorPlan> {
    let d = scope.direction;
    let (top, bottom) = (span.top, span.bottom);
    let (x0, p0) = channel::to_frame(d, label.carrier_start);
    let (x1, p1) = channel::to_frame(d, label.carrier_end);
    if top >= bottom || (x0 - x1).abs() > EPSILON {
        return None;
    }
    let (near, far) = if p0 <= p1 {
        (label.carrier_start, label.carrier_end)
    } else {
        (label.carrier_end, label.carrier_start)
    };
    let (lo, hi) = (p0.min(p1), p0.max(p1));
    let corridor = cx.corridors.get(&(scope.id, span.edge))?;
    let off = corridor.iter().any(|&p| {
        let (x, along) = channel::to_frame(d, p);
        (along < lo - EPSILON || along > hi + EPSILON) && (x - x0).abs() > EPSILON
    });
    let exit = bands.previous(bottom)?;
    let entry_band = bands.band(top, bands.next(top)?)?;
    let exit_band = bands.band(exit, bands.next(exit)?)?;
    if off || lo < entry_band.0 + EPSILON || hi > exit_band.1 - EPSILON {
        return None;
    }
    let entry_end = if lo < entry_band.1 {
        near
    } else {
        channel::from_frame(d, x0, entry_band.1)
    };
    let exit_start = if hi > exit_band.0 {
        far
    } else {
        channel::from_frame(d, x0, exit_band.0)
    };
    Some(CorridorPlan {
        segment: span.segment,
        edge: span.edge,
        reversed: span.reversed,
        pieces: vec![
            GapPiece {
                gap: top,
                start: span.start,
                end: entry_end,
            },
            GapPiece {
                gap: exit,
                start: exit_start,
                end: span.end,
            },
        ],
        carrier: Some(Carrier { after: 0, near, far }),
    })
}

/// A chain: a corridor with a transit at every occupied rank between its
/// ends (a visible long connector's dense links).
/// Straight runs through the layers, joined in every gap where the column
/// changes by a piece that gap's channel plans along with everything else
/// crossing it. A labeled chain's
/// carrier is a fixed run in the gap that holds it: pieces join it from the
/// columns above and below where those differ from the carrier's.
fn chain(scope: &ScopePlan, bands: &Bands, span: &Span, corridor: &[Point], label: Option<&LabelReservation>) -> Option<CorridorPlan> {
    let d = scope.direction;
    let (top, bottom) = (span.top, span.bottom);
    let interior: Vec<i64> = bands.occupied().iter().copied().filter(|&r| r > top && r < bottom).collect();
    // Each layer between the ends holds exactly one transit (between the
    // gaps above and below it); transits at label ranks lie inside a gap,
    // which plans its own way (`beyond_labels` covers whole channels only,
    // not a chain's gap pieces).
    let points: Vec<(f64, f64)> = corridor.iter().map(|&p| channel::to_frame(d, p)).collect();
    bands.band(top, *interior.first()?)?;
    bands.band(*interior.last()?, bottom)?;
    let mut columns = Vec::with_capacity(interior.len());
    for (i, &r) in interior.iter().enumerate() {
        let above = if i == 0 { top } else { interior[i - 1] };
        let below = interior.get(i + 1).copied().unwrap_or(bottom);
        let (lo, hi) = (bands.band(above, r)?.1, bands.band(r, below)?.0);
        let mut inside = points.iter().filter(|p| p.1 >= lo - EPSILON && p.1 <= hi + EPSILON);
        let (Some(&t), None) = (inside.next(), inside.next()) else {
            return None;
        };
        columns.push(t.0);
    }
    // The carrier: its column, its ends upstream first and its gap.
    let carrier = match label {
        Some(label) => {
            let (x0, p0) = channel::to_frame(d, label.carrier_start);
            let (x1, p1) = channel::to_frame(d, label.carrier_end);
            if (x0 - x1).abs() > EPSILON {
                return None;
            }
            let (near, far) = if p0 <= p1 {
                (label.carrier_start, label.carrier_end)
            } else {
                (label.carrier_end, label.carrier_start)
            };
            let (lo, hi) = (p0.min(p1), p0.max(p1));
            let gap = std::iter::once(top).chain(interior.iter().copied()).find(|&u| {
                bands
                    .band(u, bands.next(u).unwrap_or(bottom))
                    .is_some_and(|b| lo >= b.0 + EPSILON && hi <= b.1 - EPSILON)
            })?;
            Some((x0, near, far, gap))
        }
        None => None,
    };
    let mut pieces = vec![];
    let mut after = None;
    for i in 0..=interior.len() {
        let (u, w) = (if i == 0 { top } else { interior[i - 1] }, interior.get(i).copied().unwrap_or(bottom));
        let (upper, lower) = bands.band(u, w)?;
        // The columns above and below the gap; none at the ends' stubs.
        let (from, to) = ((i > 0).then(|| columns[i - 1]), interior.get(i).map(|_| columns[i]));
        let piece = |start: Point, end: Point| GapPiece { gap: u, start, end };
        let join = |x: Option<f64>, at: f64, stub: Point| x.map_or(stub, |x| channel::from_frame(d, x, at));
        match carrier {
            Some((x, near, far, gap)) if gap == u => {
                if from.is_none_or(|c| (c - x).abs() > EPSILON) {
                    pieces.push(piece(join(from, upper, span.start), near));
                }
                after = Some(pieces.len() - 1);
                if to.is_none_or(|c| (c - x).abs() > EPSILON) {
                    pieces.push(piece(far, join(to, lower, span.end)));
                }
            }
            _ => {
                let turns = match (from, to) {
                    (Some(a), Some(b)) => (a - b).abs() > EPSILON,
                    _ => true,
                };
                if turns {
                    pieces.push(piece(join(from, upper, span.start), join(to, lower, span.end)));
                }
            }
        }
    }
    let carrier = match carrier {
        Some((_, near, far, _)) => Some(Carrier { after: after?, near, far }),
        None => None,
    };
    Some(CorridorPlan {
        segment: span.segment,
        edge: span.edge,
        reversed: span.reversed,
        pieces,
        carrier,
    })
}

/// A channel's connectors, keyed by edge, direction and piece, and its
/// carriers.
type Channel = (Vec<channel::Connector<(EdgeId, bool, Piece)>>, Vec<(usize, usize)>);

/// Unlabeled connectors that pass a label rank beyond a label. A connector
/// planned whole across a gap (a chain's gap pieces are not covered) has its
/// only transit inside the gap beyond a fixed run there: the transit lies on
/// one side of a labeled connector's carrier, neither of the connector's
/// ends clears the label (its envelope and a clearance) on that side, and
/// the labeled connector's ends lie behind the connector's. Ordering and
/// placement keep the pair apart, but a path straight between the
/// connector's ends passes the label at an end's column, on the other side,
/// and crosses the labeled connector out to its label and back. The connector gets two pieces in that gap
/// around a fixed run at its transit, spanning the carrier along the flow;
/// that run is a fixed run for the others in turn.
fn beyond_labels(
    cx: &Inputs<'_>,
    scope: &ScopePlan,
    bands: &Bands,
    channels: &mut BTreeMap<i64, Channel>,
    plans: &mut Vec<CorridorPlan>,
) -> Result<(), LayoutError> {
    /// Where a run or a candidate lies: its edge, its gap, its ends'
    /// columns (where it enters and leaves the gap).
    #[derive(Clone, Copy)]
    struct Passing {
        edge: EdgeId,
        gap: i64,
        ends: [f64; 2],
    }
    let d = scope.direction;
    let cross = |p: Point| channel::to_frame(d, p).0;
    // The fixed runs by gap (owner, column, along extent): the labeled
    // lanes' carriers with the pieces that join them in their gap (a side
    // without one runs straight on), then each run a candidate takes.
    let same = |p: Point, q: Point| p.distance(q) <= EPSILON;
    let band = |gap: i64| bands.next(gap).and_then(|next| bands.band(gap, next));
    // A run's extent across the flow: its label's envelope and a clearance,
    // or its column alone (a run a candidate takes).
    let c = cx.request.options.edge_clearance;
    let label_extent = |edge: EdgeId, x: f64| {
        cx.reservations.get(&edge).filter(|r| r.scope == scope.id).map_or((x, x), |r| {
            let e = r.envelope.inflate(c);
            let (a, b) = (cross(Point::new(e.x, e.y)), cross(Point::new(e.right(), e.bottom())));
            (a.min(b), a.max(b))
        })
    };
    let mut runs = BTreeMap::<i64, Vec<(Passing, f64, f64, f64, (f64, f64))>>::new();
    for plan in plans.iter() {
        let Some(carrier) = &plan.carrier else {
            continue;
        };
        let (x, p0) = channel::to_frame(d, carrier.near);
        let p1 = channel::to_frame(d, carrier.far).1;
        let into = plan.pieces.iter().find(|p| same(p.end, carrier.near));
        let out = plan.pieces.iter().find(|p| same(p.start, carrier.far));
        let Some(gap) = into.or(out).map(|p| p.gap) else {
            continue;
        };
        let (lo, hi) = (p0.min(p1), p0.max(p1));
        // A run's along extent lies inside its gap, where a taker's pieces
        // end; runs a candidate takes reuse their root's extent.
        if band(gap).is_some_and(|b| b.0 < lo && hi < b.1) {
            let ends = [into.map_or(x, |p| cross(p.start)), out.map_or(x, |p| cross(p.end))];
            runs.entry(gap)
                .or_default()
                .push((Passing { edge: plan.edge, gap, ends }, x, lo, hi, label_extent(plan.edge, x)));
        }
    }
    if runs.is_empty() {
        return Ok(());
    }
    // Each candidate in a gap with a run: where it is, and its transit
    // (column, along).
    let mut candidates = vec![];
    let mut add = |j: usize, edge: EdgeId, start: Point, end: Point, gap: i64| {
        if !runs.contains_key(&gap) {
            return;
        }
        let Some(band) = band(gap) else {
            return;
        };
        let Some(corridor) = cx.corridors.get(&(scope.id, edge)) else {
            return;
        };
        let mut inside = corridor
            .iter()
            .map(|&p| channel::to_frame(d, p))
            .filter(|p| p.1 > band.0 + EPSILON && p.1 < band.1 - EPSILON);
        if let (Some(transit), None) = (inside.next(), inside.next()) {
            let ends = [cross(start), cross(end)];
            candidates.push((j, Passing { edge, gap, ends }, transit));
        }
    };
    for (&gap, (connectors, _)) in channels.iter() {
        for (j, c) in connectors.iter().enumerate().filter(|(_, c)| c.key.2 == Piece::Whole) {
            add(j, c.key.0, c.start, c.end, gap);
        }
    }
    if candidates.is_empty() {
        return Ok(());
    }
    let mut by_gap = BTreeMap::<i64, Vec<usize>>::new();
    for (i, c) in candidates.iter().enumerate() {
        by_gap.entry(c.1.gap).or_default().push(i);
    }
    // Each gap's runs, at most its carriers and its candidates, each tested
    // against its candidates.
    let pairs = by_gap.iter().fold(0u64, |sum, (gap, list)| {
        let n = list.len() as u64;
        sum.saturating_add((runs[gap].len() as u64).saturating_add(n).saturating_mul(n))
    });
    meter::charge(1 + pairs / meter::PAIRS_PER_UNIT, meter::Stage::Routing)?;
    let mut taken: Vec<Option<(f64, f64)>> = vec![None; candidates.len()];
    for (gap, list) in &by_gap {
        let runs = runs.get_mut(gap).expect("a candidate's gap has a run");
        let mut next = 0;
        while let Some(&(owner, x, lo, hi, (x0, x1))) = runs.get(next) {
            next += 1;
            for &i in list {
                let (_, c, (t, along)) = &candidates[i];
                // The side of the run the transit passes, and whether an
                // end's column clears the run's extent on that side.
                let before = *t < x - EPSILON;
                let clears = |a: f64| if before { a < x0 - EPSILON } else { a > x1 + EPSILON };
                // The owner's end lies on the far side of the connector's.
                let behind = |o: f64, a: f64| if before { o > a + EPSILON } else { o < a - EPSILON };
                if taken[i].is_none()
                    && c.edge != owner.edge
                    && (*t - x).abs() > EPSILON
                    && lo <= *along
                    && *along <= hi
                    && c.ends.iter().all(|&a| !clears(a))
                    && behind(owner.ends[0], c.ends[0])
                    && behind(owner.ends[1], c.ends[1])
                {
                    taken[i] = Some((lo, hi));
                    runs.push((*c, *t, lo, hi, (*t, *t)));
                }
            }
        }
    }
    // Remove in reverse, so that earlier indexes stay valid.
    for (i, &(j, c, (t, _))) in candidates.iter().enumerate().rev() {
        let Some((lo, hi)) = taken[i] else {
            continue;
        };
        let (near, far) = (channel::from_frame(d, t, lo), channel::from_frame(d, t, hi));
        let gap = c.gap;
        let piece = |start: Point, end: Point| GapPiece { gap, start, end };
        let whole = channels.get_mut(&gap).expect("a whole connector's channel").0.remove(j);
        plans.push(CorridorPlan {
            segment: scope
                .segments
                .iter()
                .position(|s| s.edge == c.edge)
                .expect("a channel connector's segment"),
            edge: c.edge,
            reversed: whole.key.1,
            pieces: vec![piece(whole.start, near), piece(far, whole.end)],
            carrier: None,
        });
    }
    Ok(())
}

/// A scope's corridors as boxes, each with its edge: every dummy, and every
/// run between two dummies. Indexed: a lane asks which of them lie between
/// its column and a port's line (`straight_lane`), and a scope of many long
/// connectors has as many lanes as corridors.
struct CorridorBoxes {
    index: crate::spatial::Index,
    edges: Vec<EdgeId>,
}
impl CorridorBoxes {
    fn new(cx: &Inputs<'_>, scope: ScopeId) -> Self {
        let mut rects = vec![];
        let mut edges = vec![];
        for (&(_, edge), points) in cx.corridors.iter().filter(|((s, _), _)| *s == scope) {
            rects.extend(points.iter().map(|p| Rect::new(p.x, p.y, 0.0, 0.0)));
            rects.extend(points.windows(2).map(|w| segment_bounds(w[0], w[1])));
            edges.resize(rects.len(), edge);
        }
        Self {
            index: crate::spatial::Index::new(rects),
            edges,
        }
    }
    /// Whether `test` holds for a box (with its edge) among those touching
    /// `bounds`, which every box `test` could hold for must touch.
    fn any(&self, bounds: Rect, mut test: impl FnMut(Rect, EdgeId) -> bool) -> bool {
        (self.index).query(bounds, |i| test(self.index.rect(i), self.edges[i]))
    }
}

/// Each item of `scope` with its box, grown by its loops' room
/// (`looped`), by rank.
fn ranked_boxes(scope: &ScopePlan, index: &crate::docks::SceneIndex, looped: &BTreeMap<Endpoint, Rect>) -> Vec<(i64, Rect)> {
    let mut boxes: Vec<(i64, Rect)> = (scope.items.iter())
        .map(|&i| (index.items[&i].rank, looped.get(&i).copied().unwrap_or_else(|| index.rect(i))))
        .collect();
    boxes.sort_by_key(|b| b.0);
    boxes
}

/// A lane: the corridor's dummies straight across the flow in column
/// `dummy`. It may move onto a port's line (one jog fewer) when that line is
/// clear across the layers between and nothing lies between it and the
/// dummies (an item with its loops' room, `looped`; `moved`: nor any lane
/// moved before, so that two lanes moving towards each other cannot swap
/// their order): the connector then keeps its order against everything
/// placed there.
#[expect(clippy::too_many_arguments, reason = "the scope's planning state")]
fn straight_lane<'b>(
    cx: &Inputs<'_>,
    scope: &ScopePlan,
    bands: &Bands,
    space: &RoutingSpace,
    corridors: &std::cell::OnceCell<CorridorBoxes>,
    boxes: &dyn Fn() -> &'b [(i64, Rect)],
    moved: &mut Vec<Rect>,
    span: &Span,
    dummy: f64,
) -> Option<CorridorPlan> {
    let c = cx.request.options.edge_clearance;
    let d = scope.direction;
    let (top, bottom) = (span.top, span.bottom);
    let exit = bands.previous(bottom)?;
    let entry_band = bands.band(top, bands.next(top)?)?;
    let exit_band = bands.band(exit, bands.next(exit)?)?;
    let along = (entry_band.1, exit_band.0);
    let (from, to) = (channel::to_frame(d, span.start).0, channel::to_frame(d, span.end).0);
    let between = |x: f64| {
        let (lo, hi) = (dummy.min(x) - c, dummy.max(x) + c);
        let crosses_in = |r: Rect, along: (f64, f64)| {
            let p = channel::to_frame(d, Point::new(r.x, r.y));
            let q = channel::to_frame(d, Point::new(r.right(), r.bottom()));
            p.0.max(q.0) > lo && p.0.min(q.0) < hi && p.1.max(q.1) > along.0 && p.1.min(q.1) < along.1
        };
        let crosses = |r: Rect| crosses_in(r, along);
        let boxes = boxes();
        let first = boxes.partition_point(|b| b.0 <= top);
        boxes[first..].iter().take_while(|b| b.0 < bottom).any(|b| crosses(b.1))
            // A label in the entry or exit gap too: the moved lane's piece
            // there passes it on the other side than the dummies do, so the
            // label's connector would cross it out to the label and back.
            || cx
                .reservations
                .values()
                .filter(|r| r.scope == scope.id && r.edge != span.edge)
                .any(|r| crosses_in(r.envelope, (entry_band.0, exit_band.1)))
            // Other corridors are sparse: their runs between dummies
            // count, not only the dummies.
            || {
                let low = channel::from_frame(d, lo, along.0);
                let high = channel::from_frame(d, hi, along.1);
                let boxes = corridors.get_or_init(|| CorridorBoxes::new(cx, scope.id));
                boxes.any(segment_bounds(low, high), |r, edge| edge != span.edge && crosses(r))
            }
            || moved.iter().any(|&r| crosses(r))
    };
    let clear = |x: f64| {
        let mut tests = 0;
        !space.blocked(
            Some(span.edge),
            channel::from_frame(d, x, along.0),
            channel::from_frame(d, x, along.1),
            &mut tests,
        ) && !between(x)
    };
    let cross = [from, to]
        .into_iter()
        .filter(|&x| (x - dummy).abs() > EPSILON)
        .min_by(|a, b| (a - dummy).abs().total_cmp(&(b - dummy).abs()))
        .filter(|&x| clear(x))
        .or_else(|| [from, to].into_iter().find(|&x| clear(x)))
        .unwrap_or(dummy);
    if (cross - dummy).abs() > EPSILON {
        moved.push(segment_bounds(
            channel::from_frame(d, cross, along.0),
            channel::from_frame(d, cross, along.1),
        ));
    }
    Some(CorridorPlan {
        segment: span.segment,
        edge: span.edge,
        reversed: span.reversed,
        pieces: vec![
            GapPiece {
                gap: top,
                start: span.start,
                end: channel::from_frame(d, cross, entry_band.1),
            },
            GapPiece {
                gap: exit,
                start: channel::from_frame(d, cross, exit_band.0),
                end: span.end,
            },
        ],
        carrier: None,
    })
}

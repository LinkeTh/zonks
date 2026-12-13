//! Assembling routes: planned lanes committed scope by scope, then every
//! connector's segments in declaration order, from their plans or the
//! general router.
use super::plan::{CorridorPlan, Piece};
use super::{Inputs, LabelParts, PlannedRoutes, general, with_edge};
use crate::recorder::Recorded;
use crate::{
    diagnostics::*,
    geometry::*,
    hierarchy::*,
    labels::LabelReservation,
    model::*,
    route::{self, Router, RoutingSpace},
};
use std::collections::BTreeMap;

/// How a segment planned before the general router was routed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Planned {
    Channel,
    Lane,
    /// Instead of its lane: a clear straight or L-shaped route.
    Direct,
    /// A lane whose transits change column between layers.
    Chain,
}
impl Planned {
    /// Count a segment routed this way.
    fn count(self, methods: &mut RoutingMethods) {
        match self {
            Planned::Channel => methods.channel += 1,
            Planned::Lane => methods.lane += 1,
            Planned::Chain => methods.chain += 1,
            Planned::Direct => methods.direct += 1,
        }
    }
}

/// Assemble and commit `scope`'s corridor plans from their planned pieces,
/// joined by their runs. An assembled corridor must clear every obstacle
/// and committed track like any other route; it may share a merged port's
/// trunk with the channel paths planned beside its first and last piece.
/// Labeled corridors are only assembled here: their parts before and after
/// the carrier are checked at their connector's turn.
#[expect(clippy::too_many_arguments)]
pub(super) fn corridors(
    cx: &Inputs<'_>,
    scope: &ScopePlan,
    space: &mut RoutingSpace,
    plans: &[CorridorPlan],
    pieces: &BTreeMap<(EdgeId, Piece), Vec<Point>>,
    siblings: &[(EdgeId, Vec<Point>)],
    router: &mut Router,
    methods: &mut RoutingMethods,
    planned: &mut PlannedRoutes,
    label_lanes: &mut BTreeMap<(EdgeId, ScopeId), LabelParts>,
) {
    if plans.is_empty() {
        return;
    }
    let docks = cx.docks;
    // Every planned piece's segments, by plan, with the runs between two
    // planned pieces: a replacement that saves crossings is judged against
    // the pieces not committed yet too (those of later corridors, and
    // labeled ones chosen only at their turn), not only against the tracks
    // committed so far (`replacement`).
    let segments: Vec<(usize, Point, Point)> = plans
        .iter()
        .enumerate()
        .flat_map(|(j, plan)| {
            let piece = move |k: usize| pieces.get(&(plan.edge, Piece::Gap(k)));
            (0..plan.pieces.len())
                .filter_map(piece)
                .flat_map(move |p| p.windows(2).map(move |w| (j, w[0], w[1])))
                .chain((1..plan.pieces.len()).filter_map(move |k| Some((j, *piece(k - 1)?.last()?, *piece(k)?.first()?))))
        })
        .collect();
    let index = crate::spatial::Index::new(segments.iter().map(|s| crate::spatial::segment_bounds(s.1, s.2)).collect());
    // Lanes between one group border and one node form an ordered fan,
    // whether the node is inside the group or outside it.
    // A bend saved now must not cut across a later lane of that fan.
    let fans: Vec<_> = plans
        .iter()
        .map(|plan| {
            if !cx.request.options.nested() {
                return None;
            }
            let s = &scope.segments[plan.segment];
            let (p, n) = match (s.source, s.target) {
                (Terminal::Boundary(p), Terminal::Item(Endpoint::Node(n))) | (Terminal::Item(Endpoint::Node(n)), Terminal::Boundary(p)) => (p, n),
                _ => return None,
            };
            let p = &cx.h.portals[p.0 as usize];
            (p.kind == PortalKind::Transit).then(|| (p.group, cx.index.portals[&p.id].side, n))
        })
        .collect();
    // The siblings by the abscissa of their first and of their last point:
    // only those starting where a lane's entry piece starts share its
    // departure, only those ending where its exit piece ends its arrival.
    let ends_by_x = |end: fn(&[Point]) -> Option<&Point>| {
        let mut list: Vec<(f64, usize)> = (siblings.iter().enumerate())
            .filter_map(|(k, (_, path))| end(path).map(|p| (p.x, k)))
            .collect();
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        list
    };
    let (by_first, by_last) = (ends_by_x(<[Point]>::first), ends_by_x(<[Point]>::last));
    let near = |list: &[(f64, usize)], at: Option<&Point>, into: &mut Vec<usize>| {
        if let Some(at) = at {
            let from = list.partition_point(|e| e.0 < at.x - EPSILON);
            into.extend(list[from..].iter().take_while(|e| e.0 <= at.x + EPSILON).map(|e| e.1));
        }
    };
    let mut candidates = vec![];
    let mut settled = vec![false; plans.len()];
    for (i, plan) in plans.iter().enumerate() {
        let edge = plan.edge;
        let pending = |path: &[Point]| {
            let mut count = 0;
            let mut fan = 0;
            for w in path.windows(2) {
                index.query(crate::spatial::segment_bounds(w[0], w[1]), |k| {
                    let (j, p, q) = segments[k];
                    if j != i && !settled[j] && route::proper_crossing(w[0], w[1], p, q) {
                        count += 1;
                        fan += usize::from(fans[i].is_some() && fans[i] == fans[j]);
                    }
                    false
                });
            }
            (count, fan)
        };
        router.probe.with(|p| {
            p.middles.insert((edge, scope.id), plan.middles());
        });
        let slots: Vec<Option<&Vec<Point>>> = (0..plan.pieces.len()).map(|k| pieces.get(&(edge, Piece::Gap(k)))).collect();
        let none: &[Point] = &[];
        let (entry, exit) = (slots[0].map_or(none, Vec::as_slice), slots[slots.len() - 1].map_or(none, Vec::as_slice));
        let mut trunks = vec![];
        let reversed = |p: &[Point]| p.iter().rev().copied().collect::<Vec<_>>();
        // The exit piece from its port backwards, once it meets a sibling
        // ending there.
        let mut arrival = None;
        // Any other sibling shares neither (`same` holds within `EPSILON`
        // in each coordinate): visited in their order all the same.
        candidates.clear();
        near(&by_first, entry.first(), &mut candidates);
        near(&by_last, exit.last(), &mut candidates);
        candidates.sort_unstable();
        candidates.dedup();
        for (owner, other) in candidates.iter().map(|&k| &siblings[k]).filter(|(e, _)| *e != edge) {
            let owned = |t: Vec<(Point, Point)>| t.into_iter().map(|t| (*owner, t));
            trunks.extend(owned(common_trunk(entry, other)));
            // Only paths into one port share an arrival (`common_trunk`):
            // every other sibling is left as it is.
            if !exit.last().zip(other.last()).is_some_and(|(&p, &q)| same(p, q)) {
                continue;
            }
            let arrival = arrival.get_or_insert_with(|| reversed(exit));
            trunks.extend(owned(common_trunk(arrival, &reversed(other))));
        }
        let carrier = plan.carrier.as_ref().map(|c| (c.after, c.near, c.far));
        // A piece its gap's channel left unplanned is searched between its
        // ends at the connector's turn: the lane keeps its planned pieces
        // and their order.
        if slots.iter().any(Option::is_none) {
            router.probe.flag(edge, scope.id, "lane_partial");
            label_lanes.insert(
                (edge, scope.id),
                LabelParts {
                    parts: vec![],
                    trunks,
                    chain: plan.chain(),
                    slots: Some(Slots {
                        pieces: (plan.pieces.iter().zip(slots)).map(|(p, path)| (p.start, p.end, path.cloned())).collect(),
                        reversed: plan.reversed,
                        direction: scope.direction,
                        carrier,
                    }),
                },
            );
            settled[i] = true;
            continue;
        }
        let paths: Vec<&[Point]> = slots.iter().map(|p| p.unwrap().as_slice()).collect();
        if let Some(carrier) = carrier {
            // Only the carrier may enter the label's envelope: the parts
            // before and after it are checked on their own, when the
            // connector's turn comes in declaration order.
            label_lanes.insert(
                (edge, scope.id),
                LabelParts {
                    parts: label_parts(&paths, carrier, plan.reversed),
                    trunks,
                    chain: plan.chain(),
                    slots: None,
                },
            );
            continue;
        }
        let mut path = paths.concat();
        if plan.reversed {
            path.reverse();
        }
        if !space.clear_sharing(edge, space.committed_len(), &path, &trunks) {
            methods.lane_rejected += 1;
            router.probe.flag(edge, scope.id, "lane_rejected");
            settled[i] = true;
            continue;
        }
        let segment = &scope.segments[plan.segment];
        let (a, b) = (docks.dock(segment, true), docks.dock(segment, false));
        let (path, how) = match replacement(router, space, &pending, edge, a, b, &path) {
            Some(direct) => (direct, Planned::Direct),
            None if plan.chain() => (path, Planned::Chain),
            None => (path, Planned::Lane),
        };
        // Committed here, in declaration order, so that later corridors
        // see the route that was chosen.
        let mut full = vec![a.point];
        full.extend(path);
        full.push(b.point);
        simplify(&mut full);
        space.commit_owned(&full, Some(edge));
        planned.insert((edge, scope.id), (full, how));
        settled[i] = true;
    }
}

/// A labeled lane's parts before and after its carrier (after the piece
/// `after`, near and far end), in the connector's direction.
fn label_parts(paths: &[&[Point]], (after, near, far): (usize, Point, Point), reversed: bool) -> Vec<Vec<Point>> {
    let (before, beyond) = paths.split_at(after + 1);
    let mut parts = vec![[&before.concat()[..], &[near]].concat(), [&[far][..], &beyond.concat()[..]].concat()];
    if reversed {
        parts.reverse();
        parts.iter_mut().for_each(|p| p.reverse());
    }
    for part in &mut parts {
        simplify(part);
    }
    parts
}

/// A lane whose gap channels left pieces unplanned, routed at its
/// connector's turn.
pub(super) struct Slots {
    /// Upstream to downstream: each piece's start and end and its planned
    /// path, if its channel planned one.
    pieces: Vec<(Point, Point, Option<Vec<Point>>)>,
    reversed: bool,
    direction: Direction,
    /// A labeled lane's carrier: after which piece, its near and far end.
    carrier: Option<(usize, Point, Point)>,
}
impl Slots {
    /// The planned pieces, consecutive ones joined by their run.
    pub fn planned(&self) -> Vec<Vec<Point>> {
        let mut runs: Vec<Vec<Point>> = vec![];
        let mut joined = false;
        for (_, _, path) in &self.pieces {
            match (path, runs.last_mut()) {
                (Some(path), Some(last)) if joined => last.extend(path),
                (Some(path), _) => runs.push(path.clone()),
                (None, _) => {}
            }
            joined = path.is_some();
        }
        runs
    }
    /// The lane's route stub to stub (unlabeled) or its parts before and
    /// after the carrier, in the connector's direction: each missing piece
    /// searched between its ends against the tracks committed so far,
    /// leaving and arriving along the flow like the runs it joins; `None`
    /// when a search fails. An exhausted budget or work limit stays an error.
    pub fn parts(&self, router: &mut Router, space: &RoutingSpace, edge: EdgeId) -> Result<Option<Vec<Vec<Point>>>, LayoutError> {
        let flow = crate::channel::from_frame(self.direction, 0.0, 1.0);
        let mut paths = Vec::with_capacity(self.pieces.len());
        for (start, end, path) in &self.pieces {
            paths.push(match path {
                Some(path) => path.clone(),
                None => {
                    // Searched in the connector's direction: an open
                    // group's border may be crossed one way only.
                    let (from, to, along) = if self.reversed {
                        (*end, *start, Point::new(-flow.x, -flow.y))
                    } else {
                        (*start, *end, flow)
                    };
                    let mut path = match router.limited(general::LEG_EXPANSIONS, |r| r.path(space, Some(edge), from, to, Some(along), Some(along))) {
                        Ok(path) => path,
                        Err(error @ (LayoutError::BudgetExhausted(_) | LayoutError::WorkLimit(_))) => return Err(error),
                        Err(_) => return Ok(None),
                    };
                    path.insert(0, from);
                    if self.reversed {
                        path.reverse();
                    }
                    path
                }
            });
        }
        let paths: Vec<&[Point]> = paths.iter().map(Vec::as_slice).collect();
        Ok(Some(match self.carrier {
            Some(carrier) => label_parts(&paths, carrier, self.reversed),
            None => {
                let mut path = paths.concat();
                if self.reversed {
                    path.reverse();
                }
                simplify(&mut path);
                vec![path]
            }
        }))
    }
}

/// A corridor follows the order the layers were given, but it is not always
/// the better drawing: a clear straight or L-shaped route crosses nothing
/// and bends less. The direct route replaces the
/// corridor `path` (stub to stub) only when strictly better in crossings
/// with the committed tracks, then bends. One that saves crossings must save
/// them counting the `pending` planned pieces too, so that it does not trade
/// them for crossings with later corridors. A route that only saves bends
/// crosses no more pending pieces (a bend is not worth a crossing, and a
/// short cut along the stubs can cross a later lane twice) and preserves the
/// planned lanes of its group-to-node fan. Other pending pieces may still
/// move or be rejected at their own turn.
fn replacement(
    router: &mut Router,
    space: &RoutingSpace,
    pending: &dyn Fn(&[Point]) -> (usize, usize),
    edge: EdgeId,
    a: route::Dock,
    b: route::Dock,
    path: &[Point],
) -> Option<Vec<Point>> {
    let entry = Some(route::delta(a.point, a.stub));
    let exit = Some(route::delta(b.stub, b.point));
    // Routes are scored as they would be committed: dock to dock,
    // simplified: crossings with the committed tracks and with the pending
    // pieces, and bends.
    let score = |p: &[Point]| {
        let mut p = [&[a.point][..], p, &[b.point]].concat();
        simplify(&mut p);
        (space.crossings(&p), pending(&p), p.len().saturating_sub(2))
    };
    let direct = router.direct(space, Some(edge), a.stub, b.stub, entry, exit)?;
    replaces(score(path), score(&direct)).then_some(direct)
}

/// Whether a route scored `other` replaces a corridor scored `incumbent`,
/// counting committed crossings, pending crossings (all and same fan), and bends.
fn replaces(incumbent: (usize, (usize, usize), usize), other: (usize, (usize, usize), usize)) -> bool {
    let ((c, (p, fan), b), (crossings, (planned, other_fan), bends)) = (incumbent, other);
    if crossings < c {
        crossings + planned < c + p
    } else {
        crossings == c && planned <= p && bends < b && other_fan <= fan
    }
}

/// Every visible connector's route, its segments in declaration order:
/// planned segments as planned, the others through the general router
/// against everything committed before them.
pub(super) fn routes(
    cx: &Inputs<'_>,
    scene: &mut LayoutScene,
    spaces: &mut BTreeMap<ScopeId, RoutingSpace>,
    mut planned: PlannedRoutes,
    label_lanes: &BTreeMap<(EdgeId, ScopeId), LabelParts>,
    router: &mut Router,
    methods: &mut RoutingMethods,
) -> Result<(), LayoutError> {
    let (h, docks, facts) = (cx.h, cx.docks, cx.facts);
    // Every visible connector's segments as routed: their scope, segment
    // and path.
    let mut routed = Vec::<Routed>::new();
    for edge in &h.edges {
        if !facts.visible(edge.edge) {
            continue;
        }
        let mut parts = vec![];
        for segment in &edge.segments {
            let before = Recorded::new(|| *methods);
            spaces.get_mut(&segment.scope).unwrap().retire(edge.edge);
            if let Some((path, how)) = planned.remove(&(edge.edge, segment.scope)) {
                let ends = [docks.dock(segment, true), docks.dock(segment, false)];
                parts.push((segment.scope, ends, path));
                how.count(methods);
                router.probe.method(edge.edge, segment.scope, &before, methods);
                continue;
            }
            let a = docks.dock(segment, true);
            let b = docks.dock(segment, false);
            let space = spaces.get_mut(&segment.scope).unwrap();
            let mark = space.committed_len();
            let mut path = vec![a.point, a.stub];
            let label = cx.reservations.get(&edge.edge).filter(|l| l.scope == segment.scope);
            let routed = router.at_docks([a, b], |router| match label {
                Some(label) => labeled(
                    router,
                    space,
                    edge.edge,
                    segment.scope,
                    mark,
                    a,
                    b,
                    label,
                    label_lanes.get(&(edge.edge, segment.scope)),
                    methods,
                ),
                None => general::route(
                    cx,
                    router,
                    space,
                    edge.edge,
                    segment,
                    a,
                    b,
                    label_lanes.get(&(edge.edge, segment.scope)),
                    methods,
                ),
            });
            let routed = routed.map_err(|error| {
                // A blocked stub needs space at its own end.
                let blocked = |p: Point| !space.region.contains(p) || space.interior(Some(edge.edge), p);
                let end = match &error {
                    LayoutError::SearchExhausted(d) if d.code == "blocked-terminal" => match (blocked(a.stub), blocked(b.stub)) {
                        (true, false) => Some(true),
                        (false, true) => Some(false),
                        _ => None,
                    },
                    // A grid's target probe proved an item's stub enclosed:
                    // room around the items, not at a border of the source
                    // (a labeled route's searches also end at its carrier).
                    // The layered layout keeps its repairs.
                    LayoutError::SearchExhausted(d)
                        if d.code == crate::route::PROBE_UNREACHABLE
                            && label.is_none()
                            && matches!(segment.target, Terminal::Item(_))
                            && cx.request.options.placement != Placement::Layered =>
                    {
                        Some(false)
                    }
                    _ => None,
                };
                with_edge(error, edge.edge, segment.scope, super::failure_target(cx, segment, end))
            })?;
            path.extend(routed);
            path.push(b.point);
            simplify(&mut path);
            space.rollback(mark);
            space.commit_owned(&path, Some(edge.edge));
            parts.push((segment.scope, [a, b], path));
            router.probe.method(edge.edge, segment.scope, &before, methods);
        }
        routed.push((edge.edge, parts));
    }
    // Part of the base: routes crossing twice are searched again.
    reroute_crossed_twice(cx.reservations, spaces, router, &mut routed, methods);
    for (edge, parts) in routed {
        let mut points: Vec<Point> = parts.into_iter().flat_map(|p| p.2).collect();
        simplify(&mut points);
        // Only coordinates too large for `EPSILON` collapse a route to a point.
        if points.len() < 2 {
            let mut d = Diagnostic::new(
                "coordinate-precision",
                "A route collapsed: layout coordinates exceed the geometric precision",
            );
            d.edge = Some(edge);
            return Err(LayoutError::ConstraintConflict(d));
        }
        let source_marker = route::marker_bounds(points[0], points[1], facts.marker(edge, true));
        let end = points.len() - 1;
        let target_marker = route::marker_bounds(points[end], points[end - 1], facts.marker(edge, false));
        scene.edges.push(EdgeRoute {
            id: edge,
            points,
            source_marker,
            target_marker,
        });
    }
    Ok(())
}

/// What a crossing costs the second search of a pair crossed twice
/// (`reroute_crossed_twice`), in clearances.
const REROUTE_CROSSING_COST: f64 = 12.0;

/// The expansions a probe of `reroute_crossed_twice` may take.
const REROUTE_EXPANSIONS: usize = 5_000;

/// A connector's segments as routed: their scope, docks and path.
type Routed = (EdgeId, Vec<(ScopeId, [route::Dock; 2], Vec<Point>)>);

/// Two segments in one scope that cross each other more than once: one of
/// them (the later first) is searched again against every other route
/// there, and the new route replaces it when it crosses fewer routes more
/// than once, then fewer routes, then bends less. Labeled segments keep
/// their carriers. When neither search is taken, both are searched again
/// with crossings at `REROUTE_CROSSING_COST`: at the usual cost two
/// crossings are cheaper than the two bends and the length of a detour
/// around the other's label or lane.
fn reroute_crossed_twice(
    reservations: &BTreeMap<EdgeId, LabelReservation>,
    spaces: &mut BTreeMap<ScopeId, RoutingSpace>,
    router: &mut Router,
    routed: &mut [Routed],
    methods: &mut RoutingMethods,
) {
    let mut by_scope = BTreeMap::<ScopeId, Vec<(usize, usize)>>::new();
    for (i, (_, parts)) in routed.iter().enumerate() {
        for (k, part) in parts.iter().enumerate() {
            by_scope.entry(part.0).or_default().push((i, k));
        }
    }
    for (scope, list) in by_scope {
        let space = spaces.get_mut(&scope).unwrap();
        let mut pairs = vec![];
        let lines = space.crossing_lines();
        for &(i, k) in &list {
            let edge = routed[i].0;
            for (other, n) in lines.crossed(&routed[i].1[k].2) {
                if let Some(o) = other
                    && n > 1
                    && o > edge
                {
                    pairs.push((edge, o));
                }
            }
        }
        let at: BTreeMap<EdgeId, (usize, usize)> = list.iter().map(|&(i, k)| (routed[i].0, (i, k))).collect();
        for (e, f) in pairs {
            let attempts = [
                (f, route::CROSSING_COST),
                (e, route::CROSSING_COST),
                (f, REROUTE_CROSSING_COST),
                (e, REROUTE_CROSSING_COST),
            ];
            // An edge whose probe found no route at the usual cost is not
            // searched again at the higher one: dearer crossings only widen
            // the search, which already found no route within its cap.
            let mut unrouted = vec![];
            for (x, cost) in attempts {
                if unrouted.contains(&x) {
                    continue;
                }
                let (i, k) = at[&x];
                let other = if x == e { f } else { e };
                let old = routed[i].1[k].2.clone();
                let crossed = |space: &RoutingSpace, p: &[Point]| {
                    let c = space.crossed(p);
                    (
                        c.values().filter(|&&n| n > 1).count(),
                        c.values().sum::<usize>(),
                        p.len().saturating_sub(2),
                    )
                };
                // Cheap checks first: a labeled segment keeps its carrier, a
                // spent probe budget searches nothing, and an earlier
                // reroute may have parted the pair already.
                if reservations.get(&x).is_some_and(|l| l.scope == scope)
                    || router.probes == 0
                    || space.crossed(&old).get(&Some(other)).is_none_or(|&n| n < 2)
                {
                    continue;
                }
                let hidden = space.hide_owned(x);
                let [a, b] = routed[i].1[k].1;
                let entry = Some(route::delta(a.point, a.stub));
                let exit = Some(route::delta(b.stub, b.point));
                let usual = std::mem::replace(&mut router.crossing_cost, cost);
                let searched = router.at_docks([a, b], |r| {
                    r.capped(REROUTE_EXPANSIONS, |r| r.path(space, Some(x), a.stub, b.stub, entry, exit))
                });
                router.crossing_cost = usual;
                if searched.is_err() {
                    unrouted.push(x);
                }
                if let Ok(p) = searched {
                    let mut full = vec![a.point, a.stub];
                    full.extend(p);
                    full.push(b.point);
                    simplify(&mut full);
                    if crossed(space, &full) < crossed(space, &old) {
                        router.probe.flag(x, scope, "rerouted");
                        methods.rerouted += 1;
                        space.commit_owned(&full, Some(x));
                        routed[i].1[k].2 = full;
                        break;
                    }
                }
                space.unhide(&hidden);
            }
        }
    }
}

/// A labeled segment's route from its source stub to its target stub (the
/// source stub excluded): its labeled lane when the parts before and after
/// the carrier are still clear; otherwise a route searched through the
/// carrier.
#[expect(clippy::too_many_arguments)]
fn labeled(
    router: &mut Router,
    space: &mut RoutingSpace,
    edge: EdgeId,
    scope: ScopeId,
    mark: usize,
    a: route::Dock,
    b: route::Dock,
    label: &LabelReservation,
    lane: Option<&LabelParts>,
    methods: &mut RoutingMethods,
) -> Result<Vec<Point>, LayoutError> {
    if let Some(LabelParts { parts, trunks, chain, slots }) = lane {
        let searched;
        let parts = match slots {
            Some(slots) => {
                searched = slots.parts(router, space, edge)?.unwrap_or_default();
                &searched
            }
            None => parts,
        };
        if !parts.is_empty() && parts.iter().all(|p| space.clear_sharing(edge, mark, p, trunks)) {
            let lane = parts.concat();
            methods.label_lane += 1;
            methods.label_chain += usize::from(*chain);
            return Ok(lane);
        }
        methods.label_lane_rejected += 1;
        router.probe.flag(edge, scope, "label_lane_rejected");
    }
    let p = general::label_route(router, space, edge, a, b, label)?;
    methods.label += 1;
    Ok(p)
}

/// Whether two path points are one place (a port, a bend).
fn same(p: Point, q: Point) -> bool {
    p.distance(q) <= EPSILON
}

/// The segments two paths from the same port share before they part: the
/// common trunk of a merged departure (or, reversed, arrival): none unless
/// both start at one place.
fn common_trunk(a: &[Point], b: &[Point]) -> Vec<(Point, Point)> {
    let mut trunk = vec![];
    if a.is_empty() || b.is_empty() || !same(a[0], b[0]) {
        return trunk;
    }
    for k in 0..a.len().min(b.len()) - 1 {
        if !same(a[k], b[k]) {
            break;
        }
        if same(a[k + 1], b[k + 1]) {
            trunk.push((a[k], a[k + 1]));
            continue;
        }
        // Parting along one line: the shorter run is shared.
        let shared = route::shared_length(a[k], a[k + 1], b[k], b[k + 1]);
        if shared > EPSILON {
            let end = if a[k].distance(a[k + 1]) <= b[k].distance(b[k + 1]) {
                a[k + 1]
            } else {
                b[k + 1]
            };
            trunk.push((a[k], end));
        }
        break;
    }
    trunk
}

#[cfg(test)]
mod tests;

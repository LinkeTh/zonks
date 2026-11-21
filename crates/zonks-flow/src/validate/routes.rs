//! Checks of the routes: shape, docking, markers, surroundings and portals.
use super::*;

impl<'a> Boxes<'a> {
    /// A route's own geometry: continuity (false when broken, which skips
    /// its further checks), docking, clearance from nodes, other edges'
    /// labels and titles, and its markers' fit.
    pub(crate) fn route_shape(
        &self,
        route: &EdgeRoute,
        edge: &Edge,
        bounds: crate::geometry::Rect,
        labels: &Labels<'_>,
        issue: &mut dyn FnMut(&str, String),
    ) -> bool {
        use crate::geometry::*;
        let scene = self.scene;
        let c = self.clearance;
        if route.points.len() < 2
            || route.points.iter().any(|p| !p.finite() || !bounds.contains(*p))
            || route.points.windows(2).any(|p| !orthogonal(p[0], p[1]) || p[0].distance(p[1]) <= EPSILON)
        {
            issue("route-continuity", format!("Invalid orthogonal route {:?}", edge.id));
            return false;
        }
        if route
            .points
            .windows(3)
            .any(|w| crate::route::opposite(crate::route::delta(w[0], w[1]), crate::route::delta(w[1], w[2])))
        {
            issue("route-reversal", format!("Route {:?} doubles back on itself", edge.id));
        }
        for (endpoint, point) in [(edge.source, route.points[0]), (edge.target, *route.points.last().unwrap())] {
            let valid = match endpoint {
                Endpoint::Node(id) => {
                    let n = self.nodes[&id];
                    self.measured_nodes[&id].shape.on_outline(n.outline, point)
                }
                Endpoint::Group(id) => Shape::Rectangle.on_outline(self.rect(Endpoint::Group(id)), point),
            };
            if !valid {
                issue("docking", format!("{:?} does not dock on {endpoint:?}", edge.id));
            }
        }
        for (index, pair) in route.points.windows(2).enumerate() {
            let segment = crate::spatial::segment_bounds(pair[0], pair[1]);
            for k in self.node_clearance.find(segment, |k| {
                let node = &scene.nodes[k];
                // Only the first/last docking corridor may enter an endpoint's conservative box.
                let terminal = (index == 0 && edge.source == Endpoint::Node(node.id))
                    || (index + 2 == route.points.len() && edge.target == Endpoint::Node(node.id));
                !terminal && node.bounds.inflate(c).intersects_segment(pair[0], pair[1])
            }) {
                issue("route-node", format!("{:?} intersects {:?}", edge.id, scene.nodes[k].id));
            }
            for j in labels.clearance.find(segment, |j| {
                let label = labels.list[j];
                label.edge != edge.id && label.bounds.inflate(c).intersects_segment(pair[0], pair[1])
            }) {
                issue("route-label", format!("{:?} intersects label {:?}", edge.id, labels.list[j].edge));
            }
            for k in self.titles.find(segment, |k| {
                scene.groups[self.title_groups[k]]
                    .title_band(c)
                    .is_some_and(|t| t.intersects_segment(pair[0], pair[1]))
            }) {
                issue(
                    "route-title",
                    format!("{:?} intersects title {:?}", edge.id, scene.groups[self.title_groups[k]].id),
                );
            }
        }
        let measurements = self.measured_edges[&edge.id];
        let last = route.points.len() - 1;
        let expected_source = crate::route::marker_bounds(route.points[0], route.points[1], measurements.source_marker);
        let expected_target = crate::route::marker_bounds(route.points[last], route.points[last - 1], measurements.target_marker);
        if !same_marker(route.source_marker, expected_source) || !same_marker(route.target_marker, expected_target) {
            issue("marker-envelope", format!("Marker geometry does not match measurements on {:?}", edge.id));
        }
        for (endpoint, point, next, marker) in [
            (edge.source, route.points[0], route.points[1], measurements.source_marker),
            (edge.target, route.points[last], route.points[last - 1], measurements.target_marker),
        ] {
            if point.distance(next) + EPSILON < marker.length {
                issue("marker-stub", format!("Docking segment is too short on {:?}", edge.id));
            }
            // The terminal segment leaves the outline along its outward
            // normal at the dock (within the corner's normal cone): on a
            // slanted edge, the center's direction would misjudge it.
            if let Endpoint::Node(id) = endpoint {
                let outline = self.nodes[&id].outline;
                if !self.measured_nodes[&id]
                    .shape
                    .faces_outward(outline, point, crate::route::delta(point, next))
                {
                    issue("docking-direction", format!("Route {:?} enters its endpoint interior", edge.id));
                }
            }
        }
        true
    }
    /// A continuous route's markers among the boxes and labels, and its
    /// group border crossings: each must be one of `portals` (the edge's,
    /// by group) or a group end. A crossed open group (`open`) that holds
    /// neither end is free to cross.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn route_surroundings(
        &self,
        route: &EdgeRoute,
        edge: &Edge,
        bounds: crate::geometry::Rect,
        labels: &Labels<'_>,
        portals: &[(GroupId, crate::geometry::Point)],
        open: impl Fn(GroupId) -> bool,
        issue: &mut dyn FnMut(&str, String),
    ) {
        use crate::geometry::EPSILON;
        let scene = self.scene;
        for marker in [route.source_marker, route.target_marker].into_iter().flatten() {
            if !marker.valid() || !bounds.contains_rect(marker) {
                issue("marker-bounds", format!("Invalid marker on {:?}", edge.id));
            }
            for k in self.node_bounds.find(marker, |k| {
                let node = &scene.nodes[k];
                edge.source != Endpoint::Node(node.id) && edge.target != Endpoint::Node(node.id) && marker.overlaps(node.bounds)
            }) {
                issue("marker-node", format!("Marker {:?} overlaps {:?}", edge.id, scene.nodes[k].id));
            }
            for j in labels.bounds.find(marker, |j| marker.overlaps(labels.list[j].bounds)) {
                issue("marker-label", format!("Marker {:?} overlaps label {:?}", edge.id, labels.list[j].edge));
            }
        }
        // Every boundary intersection must be a declared transit or semantic
        // group endpoint. An open group that contains neither end may be
        // crossed freely (as ELK draws such connectors). Only a box that a
        // segment's bounds touch can be met.
        let parent_of = |g: GroupId| self.semantic_groups.get(&g).and_then(|x| x.parent);
        // The groups around each end.
        let around = |end: Endpoint| {
            let mut current = match end {
                Endpoint::Node(n) => self.semantic_nodes.get(&n).and_then(|x| x.parent),
                Endpoint::Group(x) => parent_of(x),
            };
            let mut groups = BTreeSet::new();
            while let Some(c) = current {
                groups.insert(c);
                current = parent_of(c);
            }
            groups
        };
        let (source_in, target_in) = (around(edge.source), around(edge.target));
        let mut met = BTreeSet::new();
        for p in route.points.windows(2) {
            met.extend(self.group_extents.find(crate::spatial::segment_bounds(p[0], p[1]), |_| true));
        }
        for k in met {
            let group = &scene.groups[k];
            let ends = crate::border::Ends {
                source: source_in.contains(&group.id),
                target: target_in.contains(&group.id),
                docked: edge.source == Endpoint::Group(group.id) || edge.target == Endpoint::Group(group.id),
            };
            let unrelated = ends.relation() == crate::border::Relation::Unrelated && !ends.docked;
            if unrelated && open(group.id) {
                continue;
            }
            let allowed: Vec<_> = portals
                .iter()
                .filter(|p| p.0 == group.id)
                .map(|p| p.1)
                .chain((edge.source == Endpoint::Group(group.id)).then_some(route.points[0]))
                .chain((edge.target == Endpoint::Group(group.id)).then_some(*route.points.last().unwrap()))
                .collect();
            for (hit, _) in crate::border::hits(group.bounds, &route.points) {
                if !allowed.iter().any(|a| a.distance(hit) <= EPSILON) {
                    issue("boundary-crossing", format!("{:?} crosses {:?} without a portal", edge.id, group.id));
                }
            }
        }
    }
    /// A visible edge's portal of `kind`: on its group's outline and on its
    /// route, and a transit never at the route's ends.
    pub(crate) fn portal(
        &self,
        placement: &PortalPlacement,
        kind: crate::hierarchy::PortalKind,
        route: &EdgeRoute,
        issue: &mut dyn FnMut(&str, String),
    ) {
        use crate::geometry::EPSILON;
        let r = self.rect(Endpoint::Group(placement.group));
        let side_point = placement.side.point(r, 0.5);
        let on_side = if matches!(placement.side, Side::Top | Side::Bottom) {
            (side_point.y - placement.position.y).abs() < EPSILON
        } else {
            (side_point.x - placement.position.x).abs() < EPSILON
        };
        if !placement.position.finite() || !on_side || !Shape::Rectangle.on_outline(r, placement.position) {
            issue("portal-outline", format!("Invalid portal {:?}", placement.id));
        }
        if route.points.len() < 2 {
            return;
        }
        if !route
            .points
            .windows(2)
            .any(|s| (s[0].distance(placement.position) + placement.position.distance(s[1]) - s[0].distance(s[1])).abs() < EPSILON)
        {
            issue("portal-route", format!("Route misses portal {:?}", placement.id));
        }
        if kind == crate::hierarchy::PortalKind::Transit
            && (placement.position.distance(route.points[0]) < EPSILON || placement.position.distance(*route.points.last().unwrap()) < EPSILON)
        {
            issue("transit-endpoint", format!("Transit {:?} became an endpoint", placement.id));
        }
    }
}
pub(super) fn same_marker(a: Option<crate::geometry::Rect>, b: Option<crate::geometry::Rect>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.approx_eq(b),
        _ => false,
    }
}

/// A crowded end: whether it docks on a top or bottom side, and for a
/// stacking marker its neighbour distances below and above along the side.
pub(super) type Crowding = (bool, Option<(f64, f64)>);

/// The crowded route ends: another route ends on the same endpoint in the
/// same terminal direction within half the marker's width plus clearance
/// (see `docks::crowded`). Ends are grouped by endpoint and direction, so
/// only neighbours on one side are compared. Each maps to whether it docks
/// on a top or bottom side and, for a stacking marker (`Marker::stacks`),
/// the distances to its nearest neighbour below and above along the side
/// (infinite where none: `docks::packed_envelope` narrows each half by its
/// own).
pub(super) fn crowded_ends(graph: &MeasuredGraph, scene: &LayoutScene, clearance: f64) -> std::collections::BTreeMap<(EdgeId, bool), Crowding> {
    use crate::geometry::EPSILON;
    let semantic = first(graph.semantic.edges.iter().map(|e| (e.id, e)));
    let measured = first(graph.edges.iter().map(|e| (e.id, e)));
    let mut sides = std::collections::BTreeMap::<(Endpoint, (i8, i8)), Vec<(EdgeId, bool, crate::geometry::Point)>>::new();
    for route in &scene.edges {
        let Some(edge) = semantic.get(&route.id) else {
            continue;
        };
        if route.points.len() < 2 {
            continue;
        }
        for source in [true, false] {
            let (point, next) = if source {
                (route.points[0], route.points[1])
            } else {
                (route.points[route.points.len() - 1], route.points[route.points.len() - 2])
            };
            // The side a route leaves or enters by: its terminal segment's
            // dominant axis (signum would map +0.0 to +1).
            let d = crate::route::delta(point, next);
            let direction: (i8, i8) = if d.x.abs() > d.y.abs() {
                (if d.x > 0.0 { 1 } else { -1 }, 0)
            } else {
                (0, if d.y > 0.0 { 1 } else { -1 })
            };
            let endpoint = if source { edge.source } else { edge.target };
            sides.entry((endpoint, direction)).or_default().push((route.id, source, point));
        }
    }
    let mut crowded = std::collections::BTreeMap::new();
    for (&(_, direction), ends) in &sides {
        // `docks::crowded` against the side's other ends: positions along
        // the port axis (a vertical terminal segment docks on a top or
        // bottom side), sorted. A distance `|x - o|` only grows away from
        // `x` (subtraction rounds monotonically), so the nearest position
        // beyond `EPSILON` on either side decides.
        let across = |p: crate::geometry::Point| if direction.0 == 0 { p.x } else { p.y };
        let mut positions: Vec<f64> = ends.iter().map(|e| across(e.2)).filter(|v| !v.is_nan()).collect();
        positions.sort_by(f64::total_cmp);
        for &(id, source, point) in ends {
            let m = measured[&id];
            let marker = if source { m.source_marker } else { m.target_marker };
            let width = marker.width;
            let x = across(point);
            let near = |o: f64| (x - o).abs() < width / 2.0 + clearance - EPSILON;
            let below = positions.partition_point(|&o| x - o > EPSILON);
            let above = positions.partition_point(|&o| o - x <= EPSILON);
            if (below > 0 && near(positions[below - 1])) || positions.get(above).is_some_and(|&o| near(o)) {
                let low = (below > 0).then(|| x - positions[below - 1]);
                let high = positions.get(above).map(|&o| o - x);
                let nearest = (low.unwrap_or(f64::INFINITY), high.unwrap_or(f64::INFINITY));
                // Only a stacking marker narrows to a packed neighbour.
                crowded.insert((id, source), (direction.0 == 0, marker.stacks.then_some(nearest)));
            }
        }
    }
    crowded
}

/// The side of its item a route end docks on: the one its terminal segment
/// (from the dock `point` to `next`) leaves by, on its dominant axis.
pub(crate) fn docked_side(point: crate::geometry::Point, next: crate::geometry::Point) -> Side {
    let d = crate::route::delta(point, next);
    if d.x.abs() > d.y.abs() {
        if d.x > 0.0 { Side::Right } else { Side::Left }
    } else if d.y > 0.0 {
        Side::Bottom
    } else {
        Side::Top
    }
}

/// The ends of `route`, when it is a flat edge's, that do not dock on the
/// facing side of their item (`flat::sides` in the direction of the scope
/// laying the edge out): the source end or not, the item and its facing
/// side. A route without two points has none (continuity reports it).
pub(crate) fn flat_ends_off(
    hierarchy: &crate::hierarchy::Hierarchy,
    sem: &SemanticGraph,
    same_rank: &crate::flat::SameRank,
    route: &EdgeRoute,
    plan: &crate::hierarchy::EdgePlan,
) -> Vec<(bool, Endpoint, Side)> {
    let points = &route.points;
    if points.len() < 2 {
        return vec![];
    }
    let owner = hierarchy.layout_owner(plan);
    let Some(segment) = plan.segments.iter().find(|s| s.scope == owner) else {
        return vec![];
    };
    let (Some(a), Some(b)) = (hierarchy.project(owner, segment.source), hierarchy.project(owner, segment.target)) else {
        return vec![];
    };
    let direction = hierarchy[owner].direction;
    let Some((source_side, target_side)) = crate::flat::sides(sem, same_rank, direction, a, b) else {
        return vec![];
    };
    let last = points.len() - 1;
    [
        (true, a, source_side, points[0], points[1]),
        (false, b, target_side, points[last], points[last - 1]),
    ]
    .into_iter()
    .filter(|&(_, _, facing, point, next)| docked_side(point, next) != facing)
    .map(|(source, item, facing, ..)| (source, item, facing))
    .collect()
}

/// The flat-edge docking issues of `scene`, by edge: each end of a flat
/// edge docks on its item's facing side or, spilled off a crowded side
/// (`spacing::end_sides`, which leaves at least one end on it), elsewhere
/// while another route end docks on that facing side. An end with a
/// requested side docks there instead (checked as `requested-side`).
pub(super) fn flat_docking(graph: &MeasuredGraph, hierarchy: &crate::hierarchy::Hierarchy, scene: &LayoutScene) -> Vec<(EdgeId, String)> {
    let sem = &graph.semantic;
    if sem.same_rank_constraints.is_empty() {
        return vec![];
    }
    let same_rank = crate::flat::SameRank::new(sem);
    let semantic = first(sem.edges.iter().map(|e| (e.id, e)));
    let plans = first(hierarchy.edges.iter().map(|e| (e.edge, e)));
    let mut docked = BTreeSet::new();
    for route in scene.edges.iter().filter(|r| r.points.len() >= 2) {
        let Some(edge) = semantic.get(&route.id) else {
            continue;
        };
        let (p, last) = (&route.points, route.points.len() - 1);
        docked.insert((edge.source, docked_side(p[0], p[1])));
        docked.insert((edge.target, docked_side(p[last], p[last - 1])));
    }
    let mut issues = vec![];
    for route in &scene.edges {
        let Some(plan) = plans.get(&route.id) else {
            continue;
        };
        let requested = |source: bool| semantic.get(&route.id).and_then(|e| e.requested_side(source));
        for (source, item, facing) in flat_ends_off(hierarchy, sem, &same_rank, route, plan) {
            if requested(source).is_none() && !docked.contains(&(item, facing)) {
                let end = if source { "source" } else { "target" };
                issues.push((
                    route.id,
                    format!(
                        "The {end} end of the flat edge {:?} does not dock on the {facing:?} side of {item:?}",
                        route.id
                    ),
                ));
            }
        }
    }
    issues
}

/// Both routes start (or end) at the same semantic endpoint and dock point.
pub(super) fn shares_terminal(graph: &MeasuredGraph, a: &EdgeRoute, b: &EdgeRoute, source: bool) -> bool {
    use crate::geometry::EPSILON;
    let endpoint = |route: &EdgeRoute| graph.semantic_edge(route.id).map(|e| if source { e.source } else { e.target });
    let point = |route: &EdgeRoute| if source { route.points.first() } else { route.points.last() }.copied();
    // The points first: the endpoint lookups scan the edges.
    point(a).zip(point(b)).is_some_and(|(p, q)| p.distance(q) <= EPSILON) && endpoint(a).is_some() && endpoint(a) == endpoint(b)
}
/// Length over which two orthogonal polylines from the same point coincide.
/// The walk goes from point to point, to the nearer of the two next ones,
/// so it ends on any input: a step along one axis never arrives at the end
/// of a slanted run.
pub(super) fn common_run(a: &[crate::geometry::Point], b: &[crate::geometry::Point]) -> f64 {
    use crate::geometry::{EPSILON, Point};
    let direction = |from: Point, to: Point| {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        if dx.abs() > EPSILON { (dx.signum(), 0.0) } else { (0.0, dy.signum()) }
    };
    let (mut i, mut j) = (1, 1);
    let mut at = a[0];
    let mut total = 0.0;
    while i < a.len() && j < b.len() {
        let (la, lb) = (at.distance(a[i]), at.distance(b[j]));
        if la <= EPSILON {
            i += 1;
            continue;
        }
        if lb <= EPSILON {
            j += 1;
            continue;
        }
        if direction(at, a[i]) != direction(at, b[j]) {
            break;
        }
        total += la.min(lb);
        if la <= lb {
            at = a[i];
            i += 1;
        } else {
            at = b[j];
            j += 1;
        }
    }
    total
}

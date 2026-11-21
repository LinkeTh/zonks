//! Checks on grid cells in a completed, possibly packed scene.
use super::*;
use crate::hierarchy::Hierarchy;

pub(super) fn scene(graph: &SemanticGraph, hierarchy: &Hierarchy, boxes: &Boxes<'_>, issue: &mut impl FnMut(&str, String)) {
    let components = crate::components::component_ids(graph, false);
    let mut occupied = BTreeSet::new();
    for scope in &hierarchy.scopes {
        let mut cells = BTreeSet::new();
        for child in &scope.children {
            let cell = boxes.placement(*child);
            let position = (components.of(*child), cell);
            let leaf = match child {
                Endpoint::Node(_) => true,
                Endpoint::Group(id) => hierarchy[hierarchy.scope(Some(*id))].children.is_empty(),
            };
            if !cells.insert(position) || (leaf && !occupied.insert(position)) {
                issue("grid-cell", format!("{child:?} shares grid cell {cell:?}"));
            }
        }
    }
    for hint in &graph.align_constraints {
        if hint.first == hint.second {
            continue;
        }
        let a = boxes.placement(hint.first);
        let b = boxes.placement(hint.second);
        let cells_align = if hint.row { a.1 == b.1 && a.0 < b.0 } else { a.0 == b.0 && a.1 < b.1 };
        let center = |end| {
            let Endpoint::Node(id) = end else {
                unreachable!("validated grid alignment member")
            };
            boxes.measured_nodes[&id].shape.dock_center(boxes.nodes[&id].outline)
        };
        let (a, b) = (center(hint.first), center(hint.second));
        let docks_align = if hint.row {
            same_coordinate(a.y, b.y) && a.x < b.x
        } else {
            same_coordinate(a.x, b.x) && a.y < b.y
        };
        if !cells_align || !docks_align {
            issue("grid-alignment", format!("Grid alignment {hint:?} was violated"));
        }
    }
}

/// An explicit group endpoint docks on its requested face at the actual
/// end of the route. Transit portals follow the path between frames.
pub(super) fn portal(
    plan: &crate::hierarchy::EdgePlan,
    edge: &Edge,
    p: &crate::hierarchy::Portal,
    placement: &PortalPlacement,
    route: &EdgeRoute,
    issue: &mut impl FnMut(&str, String),
) {
    if let Some(side) = crate::scope::grid::requested_face(edge, p, plan)
        && side != placement.side
    {
        issue("requested-side", format!("Portal {:?} must dock on {side:?}", p.id));
    }
    if p.kind == crate::hierarchy::PortalKind::GroupEndpoint {
        let source = plan.segments[0].source == crate::hierarchy::Terminal::Boundary(p.id);
        let dock = if source { route.points.first() } else { route.points.last() };
        if dock.is_none_or(|pt| pt.distance(placement.position) > crate::geometry::EPSILON) {
            issue("group-endpoint", format!("Route {:?} must end at its group portal {:?}", edge.id, p.id));
        }
    }
}

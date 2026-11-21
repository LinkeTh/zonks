//! Requested sides (`Edge::source_side`, `Edge::target_side`): only on the
//! node ends of an edge that is no loop, and each docked on its side, the
//! route leaving (or entering) along the side's outward normal.
use crate::{geometry::*, model::*};
use rustc_hash::FxHashMap;

pub(super) fn input(graph: &MeasuredGraph, placement: Placement, issue: &mut impl FnMut(String)) {
    for e in &graph.semantic.edges {
        for (source, end) in [(true, e.source), (false, e.target)] {
            if e.requested_side(source).is_none() {
                continue;
            }
            if placement == Placement::Layered && !matches!(end, Endpoint::Node(_)) {
                issue(format!("A requested side needs a node end, not {end:?}, on {:?}", e.id));
            } else if e.source == e.target {
                issue(format!("The loop {:?} cannot request sides", e.id));
            }
        }
    }
}

pub(super) fn scene(
    graph: &MeasuredGraph,
    routes: &FxHashMap<EdgeId, &EdgeRoute>,
    nodes: &FxHashMap<NodeId, &NodePlacement>,
    issue: &mut impl FnMut(&str, String),
) {
    let requests = (graph.semantic.edges.iter()).filter(|e| e.visible && (e.source_side.is_some() || e.target_side.is_some()));
    for e in requests {
        let Some(route) = routes.get(&e.id) else {
            continue;
        };
        let points = &route.points;
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            continue;
        };
        for (source, end) in [(true, e.source), (false, e.target)] {
            let (Some(side), Endpoint::Node(id)) = (e.requested_side(source), end) else {
                continue;
            };
            let Some(node) = nodes.get(&id) else {
                continue;
            };
            // The dock and the next point along the route away from it.
            let (dock, next) = if source {
                (first, points.iter().copied().find(|p| p.distance(first) > EPSILON))
            } else {
                (last, points.iter().rev().copied().find(|p| p.distance(last) > EPSILON))
            };
            let n = side.normal();
            let center = node.outline.center();
            let outward = (dock.x - center.x) * n.x + (dock.y - center.y) * n.y;
            // A non-finite point docks nowhere.
            let along = dock.finite()
                && next.is_some_and(|p| {
                    let (dx, dy) = (p.x - dock.x, p.y - dock.y);
                    let across = dx * n.y - dy * n.x;
                    p.finite() && dx * n.x + dy * n.y > EPSILON && across.abs() <= EPSILON
                });
            if outward <= EPSILON || !along {
                issue(
                    "requested-side",
                    format!(
                        "The {} end of {:?} does not dock on its requested {side:?} side",
                        if source { "source" } else { "target" },
                        e.id
                    ),
                );
            }
        }
    }
}

//! Terminal labels: each declared one of a visible edge placed once, at its
//! measured size, inside the scene's bounds and its edge's owning group and
//! out of every group its end is not in, clear of nodes, group title bands
//! (`GroupPlacement::title_band`), other labels and markers, and entered by
//! no route.
use crate::{geometry::*, hierarchy::Hierarchy, model::*};
use std::collections::BTreeSet;

pub(super) fn input(graph: &MeasuredGraph, issue: &mut impl FnMut(String)) {
    for e in &graph.edges {
        let labels = [e.source_label, e.target_label];
        if labels.iter().flatten().any(|s| !s.valid()) {
            issue(format!("Invalid terminal label size for {:?}", e.id));
        }
        if labels.iter().any(Option::is_some) && graph.semantic_edge(e.id).is_some_and(|s| !s.visible) {
            issue(format!("Terminal labels on the invisible edge {:?}", e.id));
        }
    }
}

/// The terminal labels' share of the conservative layout extent (both
/// validators' `MAX_EXTENT` guard): each label's width and height.
pub(super) fn extent(e: &EdgeMeasurement) -> f64 {
    [e.source_label, e.target_label].iter().flatten().map(|s| s.width + s.height).sum()
}

pub(super) fn scene(graph: &MeasuredGraph, hierarchy: &Hierarchy, clearance: f64, scene: &LayoutScene, issue: &mut impl FnMut(&str, String)) {
    let expected: BTreeSet<_> = graph
        .semantic
        .edges
        .iter()
        .filter(|e| e.visible)
        .flat_map(|e| {
            let m = graph.edge(e.id);
            [EdgeEnd::Source, EdgeEnd::Target]
                .into_iter()
                .filter(move |&end| m.terminal_label(end).is_some())
                .map(move |end| (e.id, end))
        })
        .collect();
    let actual: BTreeSet<_> = scene.terminal_labels.iter().map(|l| (l.edge, l.end)).collect();
    if expected != actual || actual.len() != scene.terminal_labels.len() {
        issue("terminal-label-coverage", "Each terminal label of a visible edge must appear once".into());
        return;
    }
    let parents = crate::terminals::parents(graph);
    for (i, label) in scene.terminal_labels.iter().enumerate() {
        let r = label.bounds;
        let size = graph.edge(label.edge).terminal_label(label.end);
        let mut fail = |what: &str| issue("terminal-label", format!("{:?} label of {:?} {what}", label.end, label.edge));
        if !r.valid() || size.is_none_or(|s| (r.width - s.width).abs() > EPSILON || (r.height - s.height).abs() > EPSILON) {
            fail("has invalid bounds");
            continue;
        }
        if !scene.bounds.contains_rect(r) {
            fail("lies outside the scene's bounds");
        }
        let Some(semantic) = graph.semantic_edge(label.edge) else {
            fail("has no edge");
            continue;
        };
        let owner = hierarchy
            .edges
            .iter()
            .find(|e| e.edge == label.edge)
            .and_then(|e| hierarchy[e.owner].group);
        let endpoint = match label.end {
            EdgeEnd::Source => semantic.source,
            EdgeEnd::Target => semantic.target,
        };
        let end_group = match endpoint {
            Endpoint::Node(n) => graph.semantic.nodes.iter().find(|x| x.id == n).and_then(|x| x.parent),
            Endpoint::Group(g) => Some(g),
        };
        let required = crate::terminals::ancestors(&parents, owner);
        let allowed = crate::terminals::ancestors(&parents, end_group);
        if scene.nodes.iter().any(|n| n.bounds.overlaps(r)) {
            fail("overlaps a node");
        }
        for g in &scene.groups {
            let inside = g.bounds.contains_rect(r);
            let outside = !g.bounds.overlaps(r);
            let ok = if required.contains(&g.id) {
                inside
            } else if allowed.contains(&g.id) {
                inside || outside
            } else {
                outside
            };
            if !ok {
                fail("crosses a group's border");
            }
            if g.title_band(clearance).is_some_and(|t| t.overlaps(r)) {
                fail("overlaps a group's title band");
            }
        }
        if scene.labels.iter().any(|l| l.bounds.overlaps(r)) || scene.terminal_labels[i + 1..].iter().any(|l| l.bounds.overlaps(r)) {
            fail("overlaps another label");
        }
        for route in &scene.edges {
            if [route.source_marker, route.target_marker].iter().flatten().any(|m| m.overlaps(r)) {
                fail("overlaps a marker");
            }
            if route.points.windows(2).any(|w| crate::terminals::segment_enters(r, w[0], w[1])) {
                fail("is entered by a route");
            }
        }
    }
}

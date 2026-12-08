//! The routing spaces: per layout scope, its region and obstacles.
use super::Inputs;
use crate::{
    geometry::*,
    hierarchy::*,
    model::*,
    route::{self, RoutingSpace, Tag},
};
use rustc_hash::FxHashSet;
use std::collections::BTreeMap;

/// Each closed scope's obstacles, indexed once: its children, its title
/// band, the open groups it places, the labels it hosts, every marker in
/// reach (tagged with its edge, which may pass its own marker) and, on a
/// grid's `shared-track` retry, every end's stub (tagged likewise).
pub(super) fn build(cx: &Inputs<'_>, markers: &[(EdgeId, Rect)]) -> BTreeMap<ScopeId, RoutingSpace> {
    let (h, index) = (cx.h, cx.index);
    let c = cx.request.options.edge_clearance;
    let mut spaces = BTreeMap::new();
    let inside = open_ends(cx.request.graph, h);
    for scope in h.scopes.iter().filter(|s| !s.open) {
        let region = cx.regions[&scope.id];
        let mut obstacles: Vec<(Rect, Tag)> = scope.items.iter().map(|&item| (index.rect(item).inflate(c), Tag::Fixed)).collect();
        if cx.protect_stubs {
            for segment in &scope.segments {
                for source in [true, false] {
                    if let Some(end) = cx.docks.get(segment, source) {
                        // Only widen across the stub. Another stub can meet
                        // its tip without sharing any track. An item's
                        // neighbouring ports can lie `packed_gap` apart, so
                        // its strip stays narrower than that and only keeps
                        // routes off its line.
                        let half = match segment.terminal(source) {
                            Terminal::Boundary(_) => c / 2.0,
                            Terminal::Item(_) => crate::docks::packed_gap(c) / 4.0,
                        };
                        let dock = end.dock;
                        let mut strip = crate::spatial::segment_bounds(dock.point, dock.stub);
                        if strip.width > strip.height {
                            strip.y -= half;
                            strip.height += 2.0 * half;
                        } else {
                            strip.x -= half;
                            strip.width += 2.0 * half;
                        }
                        obstacles.push((strip, Tag::Edge(segment.edge)));
                    }
                }
            }
        }
        // A closed group's box is its scope's region: routes inside never
        // meet its border.
        if scope.group.is_some() {
            obstacles.push((region, Tag::Scope));
        }
        if let Some(group) = scope.group
            && let Some(title) = index.items[&Endpoint::Group(group)].title
        {
            obstacles.push((crate::model::title_band(index.rect(Endpoint::Group(group)), title, c), Tag::Fixed));
        }
        // An open group's box keeps out edges without an end inside it, the
        // space around it keeps in edges with both ends inside it, and its
        // title band blocks everyone.
        let mut borders = FxHashSet::default();
        for open in h.scopes.iter().filter(|s| s.open && s.layout == scope.id) {
            let group = h.group_of(open.id);
            borders.insert(group);
            let item = index.items[&Endpoint::Group(group)];
            let r = item.bounds;
            obstacles.push((r.inflate(c), Tag::Open(group)));
            obstacles.push((r, Tag::Border(group)));
            if let Some(title) = item.title {
                obstacles.push((crate::model::title_band(r, title, c), Tag::Fixed));
            }
            for strip in [
                Rect::new(region.x, region.y, region.width, r.y - region.y),
                Rect::new(region.x, r.bottom(), region.width, region.bottom() - r.bottom()),
                Rect::new(region.x, r.y, r.x - region.x, r.height),
                Rect::new(r.right(), r.y, region.right() - r.right(), r.height),
            ] {
                if strip.width > EPSILON && strip.height > EPSILON {
                    obstacles.push((strip, Tag::Outside(group)));
                }
            }
        }
        obstacles.extend(
            cx.reservations
                .values()
                .filter(|r| r.scope == scope.id)
                .map(|r| (r.envelope.inflate(c), Tag::Fixed)),
        );
        obstacles.extend(
            markers
                .iter()
                .map(|&(owner, rect)| (rect, Tag::Edge(owner)))
                .filter(|(rect, _)| rect.overlaps(region)),
        );
        let mut space = RoutingSpace::tagged(
            region,
            obstacles,
            inside.iter().filter(|((_, g), _)| borders.contains(g)).map(|(&k, &v)| (k, v)).collect(),
        );
        space.set_stubs(
            (scope.segments.iter())
                .flat_map(|s| [true, false].map(|source| cx.docks.get(s, source)))
                .flatten()
                .map(|end| (end.dock.point, end.dock.stub))
                .collect(),
        );
        spaces.insert(scope.id, space);
    }
    spaces
}

/// Which ends of each edge lie strictly inside each open group (an edge
/// ending on a group lies inside its ancestors, not inside the group).
fn open_ends(graph: &MeasuredGraph, h: &Hierarchy) -> BTreeMap<(EdgeId, GroupId), route::Ends> {
    let parent: BTreeMap<GroupId, Option<GroupId>> = graph.semantic.groups.iter().map(|g| (g.id, g.parent)).collect();
    let open = |g: GroupId| h[h.scope(Some(g))].open;
    let mut result = BTreeMap::<_, route::Ends>::new();
    for edge in &graph.semantic.edges {
        for (end, source) in [(edge.source, true), (edge.target, false)] {
            if let Endpoint::Group(id) = end
                && open(id)
            {
                result.entry((edge.id, id)).or_default().docked = true;
            }
            let mut current = match end {
                Endpoint::Node(id) => graph.semantic.nodes.iter().find(|n| n.id == id).unwrap().parent,
                // An edge to an open group docks on its box from outside.
                Endpoint::Group(id) => parent[&id],
            };
            while let Some(g) = current {
                if open(g) {
                    let ends = result.entry((edge.id, g)).or_default();
                    if source {
                        ends.source = true;
                    } else {
                        ends.target = true;
                    }
                }
                current = parent[&g];
            }
        }
    }
    result
}

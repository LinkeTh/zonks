//! Checks of the scene's boxes: structure, containment, constraints and labels.
use super::*;

/// A scene's placed boxes, found by identity and by area, for the checks of
/// the boxes themselves and of each label, route and portal among them.
pub(crate) struct Boxes<'a> {
    graph: &'a MeasuredGraph,
    pub(super) clearance: f64,
    pub(super) scene: &'a LayoutScene,
    pub(super) nodes: rustc_hash::FxHashMap<NodeId, &'a NodePlacement>,
    pub(crate) groups: rustc_hash::FxHashMap<GroupId, &'a GroupPlacement>,
    pub(super) measured_nodes: rustc_hash::FxHashMap<NodeId, &'a NodeMeasurement>,
    /// Each placed node's outline, prepared once for the docking checks.
    pub(super) outlines: rustc_hash::FxHashMap<NodeId, crate::model::Outline<'a>>,
    measured_groups: rustc_hash::FxHashMap<GroupId, &'a GroupMeasurement>,
    pub(crate) measured_edges: rustc_hash::FxHashMap<EdgeId, &'a EdgeMeasurement>,
    pub(super) semantic_nodes: rustc_hash::FxHashMap<NodeId, &'a Node>,
    pub(super) semantic_groups: rustc_hash::FxHashMap<GroupId, &'a Group>,
    /// `scene.nodes`' bounds, and grown by the clearance.
    pub(super) node_bounds: Area,
    pub(super) node_clearance: Area,
    /// `scene.groups`' bounds as normalized extents (a border test holds for
    /// a box of either sign), and grown by the clearance.
    pub(super) group_extents: Area,
    group_clearance: Area,
    /// The title bands of `scene.groups[title_groups[k]]`.
    pub(super) titles: Area,
    pub(super) title_groups: Vec<usize>,
}
impl<'a> Boxes<'a> {
    /// Call with a graph that passed `input` and a scene that covers it.
    pub(crate) fn new(graph: &'a MeasuredGraph, options: &LayoutOptions, scene: &'a LayoutScene) -> Self {
        use crate::geometry::Rect;
        let c = options.edge_clearance;
        let title_groups: Vec<usize> = scene
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.title.is_some())
            .map(|(i, _)| i)
            .collect();
        let nodes = first(scene.nodes.iter().map(|n| (n.id, n)));
        let measured_nodes: rustc_hash::FxHashMap<NodeId, &NodeMeasurement> = first(graph.nodes.iter().map(|n| (n.id, n)));
        let outlines = (nodes.iter())
            .filter_map(|(id, n)| Some((*id, measured_nodes.get(id)?.shape.outline(n.outline))))
            .collect();
        Self {
            graph,
            clearance: c,
            scene,
            nodes,
            groups: first(scene.groups.iter().map(|g| (g.id, g))),
            measured_nodes,
            outlines,
            measured_groups: first(graph.groups.iter().map(|g| (g.id, g))),
            measured_edges: first(graph.edges.iter().map(|e| (e.id, e))),
            semantic_nodes: first(graph.semantic.nodes.iter().map(|n| (n.id, n))),
            semantic_groups: first(graph.semantic.groups.iter().map(|g| (g.id, g))),
            node_bounds: Area::new(scene.nodes.iter().map(|n| n.bounds).collect()),
            node_clearance: Area::new(scene.nodes.iter().map(|n| n.bounds.inflate(c)).collect()),
            group_extents: Area::new(
                scene
                    .groups
                    .iter()
                    .map(|g| {
                        let r = g.bounds;
                        let (x, y) = (r.x.min(r.right()), r.y.min(r.bottom()));
                        Rect::new(x, y, r.x.max(r.right()) - x, r.y.max(r.bottom()) - y)
                    })
                    .collect(),
            ),
            group_clearance: Area::new(scene.groups.iter().map(|g| g.bounds.inflate(c)).collect()),
            titles: Area::new(title_groups.iter().map(|&i| scene.groups[i].title_band(c).unwrap()).collect()),
            title_groups,
        }
    }
    pub(super) fn rect(&self, e: Endpoint) -> crate::geometry::Rect {
        match e {
            Endpoint::Node(id) => self.nodes[&id].bounds,
            Endpoint::Group(id) => self.groups[&id].bounds,
        }
    }
    /// An item's reported rank and order.
    pub(crate) fn placement(&self, e: Endpoint) -> (i64, usize) {
        match e {
            Endpoint::Node(id) => {
                let n = self.nodes[&id];
                (n.rank, n.order)
            }
            Endpoint::Group(id) => {
                let g = self.groups[&id];
                (g.rank, g.order)
            }
        }
    }
    /// Boxes, titles, containment and the hard rank and order constraints.
    pub(crate) fn structure(&self, hierarchy: &crate::hierarchy::Hierarchy, bounds: crate::geometry::Rect, issue: &mut dyn FnMut(&str, String)) {
        use crate::geometry::EPSILON;
        let scene = self.scene;
        for n in &scene.nodes {
            let measured = self.measured_nodes[&n.id];
            if !n.bounds.valid()
                || !n.outline.valid()
                || !bounds.contains_rect(n.bounds)
                || !n.bounds.contains_rect(n.outline)
                || !n.outline.approx_eq(n.bounds.inset(measured.margins))
                || (n.outline.width - measured.size.width).abs() > EPSILON
                || (n.outline.height - measured.size.height).abs() > EPSILON
            {
                issue("node-bounds", format!("Invalid bounds for {:?}", n.id));
            }
        }
        for g in &scene.groups {
            if g.title.map(|t| t.size()) != self.measured_groups[&g.id].title {
                issue("title-measurement", format!("Title measurement missing or altered on {:?}", g.id));
            }
            if !g.bounds.valid() || !bounds.contains_rect(g.bounds) || g.title.is_some_and(|t| !t.valid() || !g.bounds.contains_rect(t)) {
                issue("group-bounds", format!("Invalid bounds for {:?}", g.id));
            }
        }
        for scope in &hierarchy.scopes {
            let parent = scope
                .group
                .map_or(bounds, |g| self.rect(Endpoint::Group(g)).inset(self.measured_groups[&g].padding));
            let children: Vec<_> = scope.children.iter().map(|&c| self.rect(c)).collect();
            let siblings = Area::new(children.clone());
            for (i, &child) in scope.children.iter().enumerate() {
                let r = children[i];
                if !parent.contains_rect(r) {
                    issue("containment", format!("{child:?} escapes {:?}", scope.group));
                }
                for j in siblings.find(r, |j| j > i && r.overlaps(children[j])) {
                    let other = scope.children[j];
                    issue("node-overlap", format!("{child:?} overlaps {other:?}"));
                }
                if let Some(g) = scope.group
                    && self.groups[&g].title.is_some_and(|title| r.overlaps(title))
                {
                    issue("title-overlap", format!("{child:?} overlaps group title"));
                }
            }
        }
        // Hard constraints hold for the reported ranks and orders and for
        // the boxes, in the frame of the layering that places them.
        let scopes = first(hierarchy.scopes.iter().map(|s| (s.group, s)));
        let direction = |e: Endpoint| {
            let parent = match e {
                Endpoint::Node(id) => self.semantic_nodes.get(&id).and_then(|n| n.parent),
                Endpoint::Group(id) => self.semantic_groups.get(&id).and_then(|g| g.parent),
            };
            hierarchy[scopes[&parent].layout].direction
        };
        for c in &self.graph.semantic.rank_constraints {
            let d = direction(c.source);
            if (self.placement(c.target).0 as i128) - (self.placement(c.source).0 as i128) < (c.min_span as i128)
                || !self.frame(c.source, d).1.precedes(self.frame(c.target, d).1)
            {
                issue(
                    "rank-constraint",
                    format!("Hard rank constraint {:?} -> {:?} was violated", c.source, c.target),
                );
            }
        }
        // Same-rank items share the rank and their centre along the flow.
        for c in &self.graph.semantic.same_rank_constraints {
            let d = direction(c.first);
            let along = |e: Endpoint| self.frame(e, d).1.center();
            if self.placement(c.first).0 != self.placement(c.second).0 || !same_coordinate(along(c.first), along(c.second)) {
                issue(
                    "same-rank-constraint",
                    format!("Same-rank constraint {:?}, {:?} was violated", c.first, c.second),
                );
            }
        }
        for c in &self.graph.semantic.order_constraints {
            let d = direction(c.before);
            let a = self.placement(c.before);
            let b = self.placement(c.after);
            if a.0 == b.0 && (a.1 >= b.1 || !self.frame(c.before, d).0.centered_before(self.frame(c.after, d).0)) {
                issue(
                    "order-constraint",
                    format!("Hard precedence {:?} before {:?} was violated", c.before, c.after),
                );
            }
        }
    }
    /// An item's extents across and along a flow direction.
    pub(crate) fn frame(&self, e: Endpoint, d: Direction) -> (Extent, Extent) {
        let r = self.rect(e);
        let (a0, l0) = crate::channel::to_frame(d, crate::geometry::Point::new(r.x, r.y));
        let (a1, l1) = crate::channel::to_frame(d, crate::geometry::Point::new(r.right(), r.bottom()));
        (Extent::new(a0, a1), Extent::new(l0, l1))
    }
    /// Whether two items on different ranks share part of the flow (ranks
    /// are disjoint bands along it).
    pub(crate) fn overlap_along(&self, a: Endpoint, b: Endpoint, d: Direction) -> bool {
        let (a, b) = (self.frame(a, d).1, self.frame(b, d).1);
        !(a.precedes(b) || b.precedes(a))
    }
    /// The checks of `labels.list[i]`, an expected label owned by `owner`,
    /// against its route, the boxes and the labels after it.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn label(
        &self,
        hierarchy: &crate::hierarchy::Hierarchy,
        owner: ScopeId,
        labels: &Labels<'_>,
        i: usize,
        route: Option<&EdgeRoute>,
        bounds: crate::geometry::Rect,
        issue: &mut dyn FnMut(&str, String),
    ) {
        use crate::geometry::EPSILON;
        let scene = self.scene;
        let c = self.clearance;
        let label = labels.list[i];
        let owner_rect = hierarchy[owner].group.map_or(bounds, |g| self.rect(Endpoint::Group(g)));
        let size = self.measured_edges[&label.edge].label.unwrap();
        if label.scope != owner
            || !label.bounds.valid()
            || !owner_rect.contains_rect(label.bounds)
            || (label.bounds.width - size.width).abs() > EPSILON
            || (label.bounds.height - size.height).abs() > EPSILON
        {
            issue("label-bounds", format!("Invalid owner or measurement on {:?}", label.edge));
        }
        if let Some(route) = route
            && !route.points.windows(2).any(|p| label.bounds.intersects_segment(p[0], p[1]))
        {
            issue("label-carrier", format!("Label {:?} has no carrier segment", label.edge));
        }
        let hosts = crate::border::LabelHosts::new(hierarchy, owner);
        if hosts.outside_lanes(&scene.groups, label.bounds) {
            issue("label-lane", format!("Label {:?} lies in no single lane", label.edge));
        }
        for k in self.group_clearance.find(label.bounds, |k| {
            let group = &scene.groups[k];
            // A lane holds the label wholly or not at all: `label-lane`.
            !hosts.is_lane(group.id) && hosts.excludes(group.id, group.bounds, label.bounds, c)
        }) {
            issue(
                "label-group",
                format!("Label {:?} overlaps unrelated group {:?}", label.edge, scene.groups[k].id),
            );
        }
        let grown = label.bounds.inflate(c);
        for k in self.node_bounds.find(grown, |k| grown.overlaps(scene.nodes[k].bounds)) {
            issue("label-node", format!("Label {:?} overlaps {:?}", label.edge, scene.nodes[k].id));
        }
        for j in labels
            .bounds
            .find(label.bounds, |j| j > i && label.bounds.overlaps(labels.list[j].bounds))
        {
            issue("label-overlap", format!("Labels {:?} and {:?} overlap", label.edge, labels.list[j].edge));
        }
        for _ in self.titles.find(label.bounds, |k| {
            scene.groups[self.title_groups[k]].title_band(c).is_some_and(|t| t.overlaps(label.bounds))
        }) {
            issue("label-title", format!("Label {:?} overlaps group title", label.edge));
        }
    }
}

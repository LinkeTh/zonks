use super::*;
fn group(g: &mut MeasuredGraph, id: u32, parent: Option<u32>, direction: Option<Direction>) {
    let mut group = Group::new(id);
    group.parent = parent.map(GroupId);
    group.direction = direction;
    g.add_group(group, GroupMeasurement::new(id));
}
fn node(g: &mut MeasuredGraph, id: u32, parent: Option<u32>) {
    let mut node = Node::new(id);
    node.parent = parent.map(GroupId);
    g.add_node(node, NodeMeasurement::new(id, 40.0, 30.0));
}
fn edge(g: &mut MeasuredGraph, id: u32, source: Endpoint, target: Endpoint) {
    g.add_edge(Edge::new(id, source, target), EdgeMeasurement::new(id));
}
/// The lane [`in_lane`] adds.
const LANE: u32 = 99;
/// Lane mode, which keeps shared layers: linked groups are open.
fn lanes() -> LayoutOptions {
    LayoutOptions {
        lanes: true,
        ..Default::default()
    }
}
/// `g` in a lane (`model::in_lane`); its scope ids follow `g`'s.
fn in_lane(g: &MeasuredGraph) -> MeasuredGraph {
    crate::model::in_lane(g, LANE)
}
/// The hierarchy of `g` [`in_lane`] in lane mode.
fn shared(g: &MeasuredGraph) -> Hierarchy {
    Hierarchy::build(&in_lane(g), &lanes()).unwrap()
}
const fn n(id: u32) -> Endpoint {
    Endpoint::Node(NodeId(id))
}
/// Root holds b, open O (holding a, open P and closed C) and closed K.
fn nested() -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    group(&mut g, 0, None, Some(Direction::Right)); // O
    group(&mut g, 1, Some(0), None); // P
    group(&mut g, 2, Some(0), None); // C
    group(&mut g, 3, None, Some(Direction::Right)); // K
    node(&mut g, 0, Some(0)); // a
    node(&mut g, 1, Some(1)); // p
    node(&mut g, 2, Some(2)); // c1
    node(&mut g, 3, Some(2)); // c2
    node(&mut g, 4, Some(3)); // k1
    node(&mut g, 5, Some(3)); // k2
    node(&mut g, 6, None); // b
    edge(&mut g, 0, n(0), n(6));
    edge(&mut g, 1, n(1), n(0));
    edge(&mut g, 2, n(2), n(3));
    edge(&mut g, 3, n(4), n(5));
    g
}
#[test]
fn open_groups_map_to_their_nearest_closed_ancestor() {
    let g = nested();
    let h = shared(&g);
    let scope = |id: u32| &h[h.scope(Some(GroupId(id)))];
    assert!(scope(0).open && scope(1).open);
    assert!(!scope(2).open && !scope(3).open);
    assert_eq!(scope(0).layout, ScopeId(0));
    assert_eq!(scope(1).layout, ScopeId(0));
    assert_eq!(scope(2).layout, scope(2).id);
    assert_eq!(scope(3).layout, scope(3).id);
    // An open group ignores its own direction; an unlinked one keeps it.
    assert_eq!(scope(0).direction, Direction::Down);
    assert_eq!(scope(1).direction, Direction::Down);
    assert_eq!(scope(2).direction, Direction::Down);
    assert_eq!(scope(3).direction, Direction::Right);
    // The root's layering holds the open groups' members and closed boxes.
    assert_eq!(
        h.scopes[0].items,
        vec![n(0), n(1), n(6), Endpoint::Group(GroupId(2)), Endpoint::Group(GroupId(3))]
    );
    assert!(scope(0).items.is_empty() && scope(1).items.is_empty());
    assert_eq!(scope(2).items, vec![n(2), n(3)]);
    // Containment is unchanged.
    assert_eq!(scope(0).children, vec![n(0), Endpoint::Group(GroupId(1)), Endpoint::Group(GroupId(2))]);
}
#[test]
fn segments_split_only_at_closed_borders_while_portals_follow_containment() {
    let g = nested();
    let h = shared(&g);
    let plan = |id: u32| h.edges.iter().find(|e| e.edge == EdgeId(id)).unwrap();
    let portals = |id: u32| {
        h.portals
            .iter()
            .filter(|p| p.edge == EdgeId(id))
            .map(|p| (p.group, p.kind))
            .collect::<Vec<_>>()
    };
    // a -> b leaves open O: owned by the open lane, one segment in the
    // root, one portal on O.
    assert_eq!(plan(0).owner, h.scope(Some(GroupId(LANE))));
    assert_eq!(h.layout_owner(plan(0)), ScopeId(0));
    assert_eq!(plan(0).segments.len(), 1);
    assert_eq!(plan(0).segments[0].scope, ScopeId(0));
    assert_eq!(plan(0).segments[0].source, Terminal::Item(n(0)));
    assert_eq!(plan(0).segments[0].target, Terminal::Item(n(6)));
    assert_eq!(portals(0), vec![(GroupId(0), PortalKind::Transit)]);
    // p -> a is owned by O but routed in the root's layering.
    let owned = plan(1);
    assert_eq!(owned.owner, h.scope(Some(GroupId(0))));
    assert_eq!(h.layout_owner(owned), ScopeId(0));
    assert_eq!(owned.segments.len(), 1);
    assert_eq!(owned.segments[0].scope, ScopeId(0));
    assert_eq!(portals(1), vec![(GroupId(1), PortalKind::Transit)]);
    // Edges inside closed groups stay in their group.
    assert_eq!(plan(2).segments[0].scope, h.scope(Some(GroupId(2))));
    assert!(portals(2).is_empty());
    assert_eq!(h.scopes[0].segments.len(), 2);
    assert!(h[h.scope(Some(GroupId(0)))].segments.is_empty());
}
#[test]
fn closed_border_crossings_split_segments_at_their_portals() {
    // c1 in C inside open O links to b outside; a rank constraint keeps
    // C closed.
    let mut g = nested();
    g.semantic.rank_constraints.push(RankConstraint {
        source: Endpoint::Group(GroupId(2)),
        target: n(0),
        min_span: 1,
        provenance: None,
    });
    edge(&mut g, 4, n(2), n(6));
    let h = shared(&g);
    let c = h.scope(Some(GroupId(2)));
    assert!(!h[c].open);
    let plan = h.edges.iter().find(|e| e.edge == EdgeId(4)).unwrap();
    let scopes: Vec<_> = plan.segments.iter().map(|s| s.scope).collect();
    assert_eq!(scopes, vec![c, ScopeId(0)]);
    let groups: Vec<_> = h.portals.iter().filter(|p| p.edge == EdgeId(4)).map(|p| p.group).collect();
    assert_eq!(groups, vec![GroupId(2), GroupId(0)]);
    // The segment boundary is C's portal; O's portal is crossed inside
    // the root segment.
    let c_portal = h.portals.iter().find(|p| p.edge == EdgeId(4) && p.group == GroupId(2)).unwrap();
    assert_eq!(plan.segments[0].target, Terminal::Boundary(c_portal.id));
    assert_eq!(plan.segments[1].source, Terminal::Boundary(c_portal.id));
    assert_eq!(h.outer(GroupId(2)), ScopeId(0));
}
#[test]
fn constraints_inward_endpoints_and_emptiness_keep_linked_groups_closed() {
    let open = |g: &MeasuredGraph, id: u32| {
        let h = shared(g);
        let scope = &h[h.scope(Some(GroupId(id)))];
        (scope.open, scope.direction)
    };
    // An edge from outside to the group itself does not cross its
    // border: the group stays closed and keeps its own direction.
    let mut g = nested();
    edge(&mut g, 4, n(6), Endpoint::Group(GroupId(3)));
    assert_eq!(open(&g, 3), (false, Direction::Right));
    // A constraint keeps a linked group closed, but its own direction
    // is still ignored.
    let mut g = nested();
    g.semantic.rank_constraints.push(RankConstraint {
        source: Endpoint::Group(GroupId(0)),
        target: n(6),
        min_span: 1,
        provenance: None,
    });
    assert_eq!(open(&g, 0), (false, Direction::Down));
    let h = shared(&g);
    let o = h.scope(Some(GroupId(0)));
    assert!(h[h.scope(Some(GroupId(1)))].open);
    assert_eq!(h[h.scope(Some(GroupId(1)))].layout, o);
    // So does an edge from the group into its own interior, or a loop.
    let mut g = nested();
    edge(&mut g, 4, Endpoint::Group(GroupId(0)), n(0));
    assert_eq!(open(&g, 0), (false, Direction::Down));
    let mut g = nested();
    edge(&mut g, 4, Endpoint::Group(GroupId(0)), Endpoint::Group(GroupId(0)));
    assert!(!open(&g, 0).0);
    // An empty linked group has nothing to lay out in a layering.
    let mut g = nested();
    group(&mut g, 4, None, None);
    edge(&mut g, 4, n(6), Endpoint::Group(GroupId(4)));
    assert!(!open(&g, 4).0);
}

#[test]
fn portal_chain_has_one_owner_and_preserves_direction() {
    // Two open groups: the edge is one segment in the root's layering with
    // its span, and crosses each group border at one transit portal.
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        g.add_group(Group::new(i), GroupMeasurement::new(i));
        let mut n = Node::new(i);
        n.parent = Some(GroupId(i));
        g.add_node(n, NodeMeasurement::new(i, 40.0, 30.0));
    }
    let mut e = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
    e.min_span = 4;
    g.add_edge(e, EdgeMeasurement::new(0));
    let (g, options) = (in_lane(&g), lanes());
    let h = Hierarchy::build(&g, &options).unwrap();
    let e = &h.edges[0];
    assert_eq!(e.owner, h.scope(Some(GroupId(LANE))));
    assert_eq!(h.layout_owner(e), ScopeId(0));
    assert_eq!(e.segments.len(), 1);
    assert_eq!(e.segments[0].min_span, 4);
    assert_eq!(e.segments[0].source, Terminal::Item(Endpoint::Node(NodeId(0))));
    assert_eq!(e.segments[0].target, Terminal::Item(Endpoint::Node(NodeId(1))));
    let groups: Vec<_> = h.portals.iter().map(|p| (p.group, p.kind)).collect();
    assert_eq!(groups, vec![(GroupId(0), PortalKind::Transit), (GroupId(1), PortalKind::Transit)]);
    let result = crate::layout(LayoutRequest::new(&g, &options)).unwrap();
    let rank = |id| result.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().rank;
    assert!(rank(1) - rank(0) >= 4);
    // The recorded portals lie where the route crosses each box.
    let route = &result.scene.edges[0];
    for portal in &result.scene.portals {
        assert!(
            route
                .points
                .windows(2)
                .any(|s| { (s[0].distance(portal.position) + portal.position.distance(s[1]) - s[0].distance(s[1])).abs() < 1e-6 })
        );
    }
}
#[test]
fn group_to_descendant_is_an_endpoint_not_a_transit() {
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(0), GroupMeasurement::new(0));
    let mut n = Node::new(0);
    n.parent = Some(GroupId(0));
    g.add_node(n, NodeMeasurement::new(0, 30.0, 30.0));
    g.add_edge(
        Edge::new(0, Endpoint::Group(GroupId(0)), Endpoint::Node(NodeId(0))),
        EdgeMeasurement::new(0),
    );
    let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
    assert_eq!(h.edges[0].owner, ScopeId(1));
    assert_eq!(h.portals[0].kind, PortalKind::GroupEndpoint);
    assert!(matches!(h.edges[0].segments[0].source, Terminal::Boundary(_)));
}
/// Nested groups with one node each, in a lane: linked, every group but the
/// outermost (which holds both ends of every edge) is open; unlinked, all
/// are closed.
#[test]
fn nested_groups_open_when_linked() {
    for linked in [false, true] {
        let mut g = MeasuredGraph::default();
        for i in 0..8 {
            group(&mut g, i, i.checked_sub(1), None);
            node(&mut g, i, Some(i));
            if linked && i > 0 {
                edge(&mut g, i, n(i - 1), n(i));
            }
        }
        let h = shared(&g);
        for s in &h.scopes {
            assert_eq!(s.open, s.group.is_some_and(|g| g.0 == LANE || linked && g.0 > 0));
        }
    }
}
/// U (0, right, linked to nothing outside) holds node 1 and L (1, up),
/// linked to it by 0 -> 1; L holds I (2, left) and N (3, no direction),
/// each a chain linked to nothing outside.
#[test]
fn a_linked_group_takes_its_parents_direction_in_both_modes() {
    let mut g = MeasuredGraph::default();
    group(&mut g, 0, None, Some(Direction::Right)); // U
    group(&mut g, 1, Some(0), Some(Direction::Up)); // L
    group(&mut g, 2, Some(1), Some(Direction::Left)); // I
    group(&mut g, 3, Some(1), None); // N
    for (id, parent) in [(0, 1), (1, 0), (2, 2), (3, 2), (4, 3), (5, 3)] {
        node(&mut g, id, Some(parent));
    }
    edge(&mut g, 0, n(0), n(1));
    edge(&mut g, 1, n(2), n(3));
    edge(&mut g, 2, n(4), n(5));
    for (g, options) in [(in_lane(&g), lanes()), (g.clone(), LayoutOptions::default())] {
        let h = Hierarchy::build(&g, &options).unwrap();
        let direction = |id: u32| h[h.scope(Some(GroupId(id)))].direction;
        // Unlinked U keeps its own; linked L ignores its own for U's;
        // unlinked I inside it keeps its own, and N inherits through L.
        assert_eq!(direction(0), Direction::Right);
        assert_eq!(direction(1), Direction::Right);
        assert_eq!(direction(2), Direction::Left);
        assert_eq!(direction(3), Direction::Right);
        assert_eq!(h[h.scope(Some(GroupId(1)))].open, !options.nested());
    }
}
#[test]
fn nested_groups_close_every_linked_group_in_its_parents_direction() {
    let g = nested();
    let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
    let scope = |id: u32| &h[h.scope(Some(GroupId(id)))];
    for id in 0..4 {
        assert!(!scope(id).open, "group {id}");
        assert_eq!(scope(id).layout, scope(id).id);
    }
    // Linked O ignores its direction as an open group does; P and unlinked
    // C inherit through it; unlinked K keeps its own.
    assert_eq!(scope(0).direction, Direction::Down);
    assert_eq!(scope(1).direction, Direction::Down);
    assert_eq!(scope(2).direction, Direction::Down);
    assert_eq!(scope(3).direction, Direction::Right);
    assert_eq!(h.scopes[0].items, vec![n(6), Endpoint::Group(GroupId(0)), Endpoint::Group(GroupId(3))]);
    assert_eq!(scope(0).items, vec![n(0), Endpoint::Group(GroupId(1)), Endpoint::Group(GroupId(2))]);
    // p -> a splits at P's border: p to the portal inside P, the
    // portal to a in O.
    let plan = h.edges.iter().find(|e| e.edge == EdgeId(1)).unwrap();
    let scopes: Vec<ScopeId> = plan.segments.iter().map(|s| s.scope).collect();
    assert_eq!(scopes, vec![scope(1).id, scope(0).id]);
    // a -> b: a to O's portal inside O, the portal to b in the root.
    let plan = h.edges.iter().find(|e| e.edge == EdgeId(0)).unwrap();
    let scopes: Vec<ScopeId> = plan.segments.iter().map(|s| s.scope).collect();
    assert_eq!(scopes, vec![scope(0).id, ScopeId(0)]);
}
/// Lane mode keeps shared layers: a linked subgroup in a lane is open.
#[test]
fn lane_mode_opens_linked_groups() {
    let mut g = MeasuredGraph::default();
    group(&mut g, 0, None, None);
    group(&mut g, 1, Some(0), Some(Direction::Right));
    node(&mut g, 0, Some(1));
    node(&mut g, 1, Some(0));
    edge(&mut g, 0, n(0), n(1));
    let h = Hierarchy::build(&g, &lanes()).unwrap();
    assert!(h[h.scope(Some(GroupId(1)))].open);
}
/// Groups nest in every mode but layered lane mode (`LayoutOptions::nested`);
/// an options JSON that still carries the removed `nested_groups` key
/// deserializes, the key ignored.
#[test]
fn groups_nest_outside_lane_mode() {
    assert!(LayoutOptions::default().nested());
    let json = |extra: &str| -> LayoutOptions {
        serde_json::from_str(&format!(
            r#"{{"direction":"Down","node_spacing":32.0,"rank_spacing":48.0,"edge_clearance":8.0,"component_spacing":48.0{extra}}}"#
        ))
        .unwrap()
    };
    assert!(json("").nested());
    assert_eq!(json(r#","nested_groups":false"#), json(""));
    assert!(!json(r#","lanes":true"#).nested());
    assert!(json(r#","lanes":true,"placement":"Grid""#).nested());
}

/// Group W (`direction` right, members w1 -> w2) inside A (holding s),
/// itself inside G (holding x) when `grandparent`, else at the top; q at the
/// top. `top` puts W at the top instead. The edges are `(source, target)`.
fn edge_to_group(top: bool, grandparent: bool, edges: &[(Endpoint, Endpoint)]) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    group(&mut g, 2, None, None); // G
    group(&mut g, 0, grandparent.then_some(2), None); // A
    group(&mut g, 1, (!top).then_some(0), Some(Direction::Right)); // W
    node(&mut g, 0, None); // q
    node(&mut g, 1, Some(0)); // s
    node(&mut g, 2, Some(1)); // w1
    node(&mut g, 3, Some(1)); // w2
    node(&mut g, 4, Some(2)); // x
    edge(&mut g, 0, n(2), n(3));
    for (i, &(a, b)) in edges.iter().enumerate() {
        edge(&mut g, i as u32 + 1, a, b);
    }
    g
}

/// Probed against Mermaid 12.2.0: an edge ending on a nested group itself
/// drops the group's own direction only where its other end does not lie
/// strictly inside the group's parent; it opens nothing.
#[test]
fn an_edge_to_a_nested_group_from_beyond_its_parent_drops_its_direction() {
    let w = Endpoint::Group(GroupId(1));
    let (q, s, x) = (n(0), n(1), n(4));
    let direction = |top: bool, grandparent: bool, edges: &[(Endpoint, Endpoint)]| {
        let g = edge_to_group(top, grandparent, edges);
        let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
        let shared = shared(&g);
        assert!(!shared[shared.scope(Some(GroupId(1)))].open, "{edges:?}");
        h[h.scope(Some(GroupId(1)))].direction
    };
    // From beyond the parent, also through a grandparent, and to the parent
    // or the grandparent itself.
    let (a, gp) = (Endpoint::Group(GroupId(0)), Endpoint::Group(GroupId(2)));
    assert_eq!(direction(false, false, &[(q, w)]), Direction::Down);
    assert_eq!(direction(false, true, &[(x, w)]), Direction::Down);
    assert_eq!(direction(false, false, &[(w, a)]), Direction::Down);
    assert_eq!(direction(false, true, &[(w, gp)]), Direction::Down);
    // At the top, or from inside the parent (also with the parent linked).
    assert_eq!(direction(true, false, &[(q, w)]), Direction::Right);
    assert_eq!(direction(false, false, &[(s, w)]), Direction::Right);
    assert_eq!(direction(false, false, &[(s, q), (s, w)]), Direction::Right);
    // Isolated members wrap through the group's direction only where it holds.
    let wraps = |edges: &[(Endpoint, Endpoint)]| {
        let options = LayoutOptions {
            wrap_isolated: true,
            ..Default::default()
        };
        let h = Hierarchy::build(&edge_to_group(false, false, edges), &options).unwrap();
        h[h.scope(Some(GroupId(1)))].wraps
    };
    assert!(!wraps(&[(q, w)]));
    assert!(wraps(&[(s, w)]));
}

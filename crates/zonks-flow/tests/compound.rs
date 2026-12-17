use zonks_flow::*;
fn compound() -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for (i, parent, direction) in [
        (10, None, Direction::Right),
        (20, Some(GroupId(10)), Direction::Up),
        (30, None, Direction::Left),
        // Linked to nothing outside (an edge to the group itself does not
        // link it): it alone keeps its direction, against every flow.
        (40, None, Direction::Left),
    ] {
        let mut group = Group::new(i);
        group.parent = parent;
        group.direction = Some(direction);
        let mut m = GroupMeasurement::new(i);
        m.title = Some(Size::new(100.0, 24.0));
        m.padding = Insets {
            top: 12.0,
            right: 18.0,
            bottom: 25.0,
            left: 30.0,
        };
        g.add_group(group, m);
    }
    for (i, parent) in [
        (0, Some(GroupId(20))),
        (1, Some(GroupId(20))),
        (2, Some(GroupId(10))),
        (3, Some(GroupId(30))),
        (4, None),
        (5, Some(GroupId(40))),
        (6, Some(GroupId(40))),
    ] {
        let mut n = Node::new(i);
        n.parent = parent;
        g.add_node(n, NodeMeasurement::new(i, 65.0 + i as f64 * 10.0, 32.0));
    }
    let node = |id| Endpoint::Node(NodeId(id));
    let group = |id| Endpoint::Group(GroupId(id));
    for (i, (s, t)) in [
        (node(0), node(1)),
        (node(1), node(2)),
        (node(2), node(0)),
        (node(1), node(3)),
        (node(3), node(4)),
        (node(4), node(0)),
        (group(20), node(0)),
        (node(1), group(10)),
        (group(30), group(30)),
        (group(10), group(30)),
        (node(5), node(6)),
        (group(10), group(40)),
    ]
    .into_iter()
    .enumerate()
    {
        let mut m = EdgeMeasurement::new(i as u32);
        if i == 3 {
            m.label = Some(Size::new(210.0, 30.0));
            m.target_marker = Marker {
                length: 12.0,
                width: 9.0,
                stacks: false,
            };
        }
        g.add_edge(Edge::new(i as u32, s, t), m);
    }
    g
}
#[test]
fn nested_mixed_directions_group_endpoints_and_transit_portals() {
    let graph = compound();
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{direction:?}: {e}"));
        validate::scene(&graph, &options, &result.scene).unwrap();
        assert_eq!(result.scene.edges.len(), 12);
        assert_eq!(result.scene.labels.len(), 1);
        assert!(result.scene.portals.len() >= 8);
    }
}
#[test]
fn projected_group_cycles_are_handled_locally() {
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(0), GroupMeasurement::new(0));
    for i in 0..3 {
        let mut n = Node::new(i);
        if i != 1 {
            n.parent = Some(GroupId(0));
        }
        g.add_node(n, NodeMeasurement::new(i, 40.0, 30.0));
    }
    for i in 0..2 {
        g.add_edge(
            Edge::new(i, Endpoint::Node(NodeId(i)), Endpoint::Node(NodeId(i + 1))),
            EdgeMeasurement::new(i),
        );
    }
    // Nested, and in a lane, where the linked group is open.
    for lanes in [false, true] {
        let g = if lanes { in_lane(&g) } else { g.clone() };
        let options = LayoutOptions { lanes, ..Default::default() };
        let r = layout(LayoutRequest::new(&g, &options)).unwrap();
        assert!(r.metrics.feedback_arcs >= 1, "lanes {lanes}");
        assert_eq!(r.scene.edges.len(), 2);
    }
}
#[test]
fn containment_declaration_order_is_not_topological() {
    let mut g = MeasuredGraph::default();
    let mut child = Group::new(1);
    child.parent = Some(GroupId(0));
    g.add_group(child, GroupMeasurement::new(1));
    let mut parent = Group::new(0);
    parent.direction = Some(Direction::Left);
    g.add_group(parent, GroupMeasurement::new(0));
    let mut n = Node::new(0);
    n.parent = Some(GroupId(1));
    g.add_node(n, NodeMeasurement::new(0, 50.0, 30.0));
    let result = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap();
    assert_eq!(result.scene.groups[0].id, GroupId(1));
}

#[test]
fn empty_group_endpoints_have_distinct_marker_corridors() {
    let mut graph = MeasuredGraph::default();
    for i in 0..2 {
        let mut measurement = GroupMeasurement::new(i);
        measurement.title = Some(Size::new(140.0, 20.0));
        graph.add_group(Group::new(i), measurement);
    }
    for (i, (s, t)) in [(0, 1), (0, 1), (1, 1)].into_iter().enumerate() {
        let mut m = EdgeMeasurement::new(i as u32);
        m.source_marker = Marker {
            length: 18.0,
            width: 12.0,
            stacks: false,
        };
        m.target_marker = m.source_marker;
        graph.add_edge(Edge::new(i as u32, Endpoint::Group(GroupId(s)), Endpoint::Group(GroupId(t))), m);
    }
    let result = layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    assert_eq!(result.scene.portals.len(), 6);
    assert_ne!(result.scene.edges[0].points, result.scene.edges[1].points);
}
#[test]
fn deep_hierarchy_uses_iterative_traversals() {
    let mut graph = MeasuredGraph::default();
    for i in 0..64 {
        let mut group = Group::new(i);
        group.parent = i.checked_sub(1).map(GroupId);
        graph.add_group(group, GroupMeasurement::new(i));
    }
    let mut node = Node::new(0);
    node.parent = Some(GroupId(63));
    graph.add_node(node, NodeMeasurement::new(0, 40.0, 30.0));
    let result = layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    assert_eq!(result.scene.groups.len(), 64);
}

#[test]
fn spread_border_ports_have_room_for_their_channel_tracks() {
    let mut graph = MeasuredGraph::default();
    let mut group = GroupMeasurement::new(0);
    group.padding = Insets::uniform(24.0);
    graph.add_group(Group::new(0), group);
    for i in 0..8 {
        let mut node = Node::new(i);
        node.parent = (i < 2).then_some(GroupId(0));
        graph.add_node(node, NodeMeasurement::new(i, 152.0, 87.0));
    }
    // Six connectors leave the group on the same border. Their straight
    // inner corridors must turn to reach the group's evenly spread slots.
    for (edge, (src, dst)) in [(0, 1), (1, 2), (0, 3), (0, 4), (0, 5), (0, 6), (0, 7)].into_iter().enumerate() {
        let id = edge as u32;
        let mut measured = EdgeMeasurement::new(id);
        measured.target_marker = Marker {
            length: 14.5,
            width: 14.0,
            stacks: false,
        };
        graph.add_edge(Edge::new(id, Endpoint::Node(NodeId(src)), Endpoint::Node(NodeId(dst))), measured);
    }
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        let options = LayoutOptions {
            direction,
            node_spacing: 50.0,
            rank_spacing: 50.0,
            ..Default::default()
        };
        let mut request = LayoutRequest::new(&graph, &options);
        request.budget.candidates = 1;
        let result = layout(request).unwrap();
        validate::scene(&graph, &options, &result.scene).unwrap();
        assert_eq!(result.metrics.search_expansions, 0, "{direction:?}");
        assert_eq!(result.metrics.crossings, 0, "{direction:?}");
    }
}

#[test]
fn a_self_loop_does_not_choose_which_group_comes_first() {
    // Groups A (a1) and B (b1) link both ways. The root sources are s,
    // whose first segment is its own loop, and t, which links into B first.
    // Mermaid's subgraph feedback pass skips the loop, starts at t and puts
    // B ahead of A; a loop counted as s's first use would put A ahead.
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        g.add_group(Group::new(i), GroupMeasurement::new(i));
    }
    for (i, parent) in [(0, None), (1, None), (2, Some(0)), (3, Some(1))] {
        let mut n = Node::new(i);
        n.parent = parent.map(GroupId);
        g.add_node(n, NodeMeasurement::new(i, 40.0, 30.0));
    }
    for (i, (s, t)) in [(0, 0), (1, 3), (0, 2), (2, 3), (3, 2)].into_iter().enumerate() {
        g.add_edge(
            Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
            EdgeMeasurement::new(i as u32),
        );
    }
    let r = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap();
    let top = |id| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds.y;
    assert!(top(3) < top(2), "B's b1 at {} must lie above A's a1 at {}", top(3), top(2));
}

/// `g` with its top-level nodes and groups in one lane, group 999 (lane mode
/// keeps shared layers: linked groups are open).
fn in_lane(g: &MeasuredGraph) -> MeasuredGraph {
    let mut g = g.clone();
    for n in g.semantic.nodes.iter_mut().filter(|n| n.parent.is_none()) {
        n.parent = Some(GroupId(999));
    }
    for x in g.semantic.groups.iter_mut().filter(|x| x.parent.is_none()) {
        x.parent = Some(GroupId(999));
    }
    g.add_group(Group::new(999), GroupMeasurement::new(999));
    g
}

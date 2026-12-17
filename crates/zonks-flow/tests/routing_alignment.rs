use zonks_flow::*;
#[test]
fn label_alignment_uses_shape_attachments_in_each_direction() {
    let mut graph = MeasuredGraph::default();
    for i in 0..5 {
        let mut m = NodeMeasurement::new(i, 150.0, 40.0);
        if i == 1 {
            m.shape = Shape::Diamond;
            m.size.height = 150.0;
        }
        graph.add_node(Node::new(i), m);
    }
    for (id, (a, b)) in [(0, 1), (1, 2), (1, 3), (2, 4), (3, 4)].into_iter().enumerate() {
        let mut m = EdgeMeasurement::new(id as u32);
        if a == 1 {
            m.label = Some(Size::new(30.0, 20.0));
        }
        m.target_marker = Marker {
            length: 12.0,
            width: 8.0,
            stacks: false,
        };
        graph.add_edge(Edge::new(id as u32, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b))), m);
    }
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
        validate::scene(&graph, &options, &result.scene).unwrap();
        assert!(result.metrics.bends <= 4, "{direction:?}: {:?}", result.metrics);
    }
}
#[test]
fn invisible_boundary_links_do_not_request_physical_docks() {
    let mut graph = MeasuredGraph::default();
    for i in 0..2 {
        graph.add_group(Group::new(i), GroupMeasurement::new(i));
        let mut n = Node::new(i);
        n.parent = Some(GroupId(i));
        graph.add_node(n, NodeMeasurement::new(i, 90.0, 40.0));
    }
    let mut edge = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
    edge.visible = false;
    graph.add_edge(edge, EdgeMeasurement::new(0));
    // Nested, and in a lane, where the linked groups are open.
    for lanes in [false, true] {
        let graph = if lanes { in_lane(&graph) } else { graph.clone() };
        let options = LayoutOptions { lanes, ..Default::default() };
        let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
        assert!(result.scene.edges.is_empty());
        validate::scene(&graph, &options, &result.scene).unwrap();
    }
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

use zonks_flow::*;

fn options() -> LayoutOptions {
    LayoutOptions {
        placement: Placement::Grid,
        ..LayoutOptions::default()
    }
}

fn node(i: u32) -> Endpoint {
    Endpoint::Node(NodeId(i))
}

#[test]
fn validation_checks_packed_components_cells_and_physical_alignment() {
    let mut graph = MeasuredGraph::default();
    for id in [9, 3, 11] {
        graph.add_node(Node::new(id), NodeMeasurement::new(id, 40.0, 30.0));
    }
    graph.semantic.align_constraints.push(AlignConstraint {
        first: node(9),
        second: node(3),
        row: true,
    });
    let opts = options();
    let mut scene = layout(LayoutRequest::new(&graph, &opts)).unwrap().scene;
    validate::scene(&graph, &opts, &scene).unwrap();
    let (a, b) = (scene.nodes[0].clone(), &mut scene.nodes[1]);
    assert!(b.outline.center().x > a.outline.center().x);
    b.rank = a.rank;
    b.order = a.order;
    b.bounds.y += 1.0;
    b.outline.y += 1.0;
    let Err(LayoutError::InvalidGeometry(errors)) = validate::scene(&graph, &opts, &scene) else {
        panic!("a duplicated cell and a displaced row passed validation");
    };
    assert!(errors.iter().any(|d| d.code == "grid-cell"));
    assert!(errors.iter().any(|d| d.code == "grid-alignment"));
}

#[test]
fn unknown_and_mismatched_alignment_inputs_fail_before_layout() {
    let mut graph = MeasuredGraph::default();
    graph.add_node(Node::new(1), NodeMeasurement::new(1, 30.0, 30.0));
    graph.semantic.align_constraints.push(AlignConstraint {
        first: node(1),
        second: node(2),
        row: false,
    });
    assert!(matches!(
        layout(LayoutRequest::new(&graph, &options())),
        Err(LayoutError::InvalidInput(_))
    ));
    graph.add_node(Node::new(2), NodeMeasurement::new(2, 30.0, 30.0));
    assert!(matches!(
        layout(LayoutRequest::new(&graph, &LayoutOptions::default())),
        Err(LayoutError::InvalidInput(_))
    ));
}

#[test]
fn cells_are_unique_across_sibling_groups_in_a_component() {
    let mut graph = MeasuredGraph::default();
    for id in [0, 1] {
        graph.add_group(Group::new(id), GroupMeasurement::new(id));
        let mut member = Node::new(id);
        member.parent = Some(GroupId(id));
        graph.add_node(member, NodeMeasurement::new(id, 30.0, 30.0));
    }
    let mut edge = Edge::new(0, node(0), node(1));
    edge.source_side = Some(Side::Right);
    edge.target_side = Some(Side::Left);
    graph.add_edge(edge, EdgeMeasurement::new(0));
    let opts = options();
    let mut scene = layout(LayoutRequest::new(&graph, &opts)).unwrap().scene;
    scene.nodes[1].rank = scene.nodes[0].rank;
    scene.nodes[1].order = scene.nodes[0].order;
    assert!(matches!(validate::scene(&graph, &opts, &scene),
        Err(LayoutError::InvalidGeometry(errors)) if errors.iter().any(|d| d.code == "grid-cell")));
}

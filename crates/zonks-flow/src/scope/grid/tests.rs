use super::*;

fn options() -> LayoutOptions {
    LayoutOptions {
        placement: Placement::Grid,
        ..Default::default()
    }
}

#[test]
fn one_label_only_widens_its_own_gap() {
    let mut graph = MeasuredGraph::default();
    for id in 0..32 {
        graph.add_node(Node::new(id), NodeMeasurement::new(id, 80.0, 90.0));
        if id > 0 {
            let mut e = Edge::new(id - 1, Endpoint::Node(NodeId(id - 1)), Endpoint::Node(NodeId(id)));
            e.source_side = Some(Side::Right);
            e.target_side = Some(Side::Left);
            graph.add_edge(e, EdgeMeasurement::new(id - 1));
        }
    }
    let options = options();
    let before = crate::layout(LayoutRequest::new(&graph, &options)).unwrap().scene;
    graph.edges[0].label = Some(Size::new(220.0, 25.0));
    let after = crate::layout(LayoutRequest::new(&graph, &options)).unwrap().scene;
    let gap = |a: &NodePlacement, b: &NodePlacement| b.outline.x - a.outline.right();
    assert_eq!(after.labels.len(), 1);
    assert!(gap(&after.nodes[0], &after.nodes[1]) >= 220.0);
    for (a, b) in before.nodes[1..].windows(2).zip(after.nodes[1..].windows(2)) {
        assert!((gap(&a[0], &a[1]) - gap(&b[0], &b[1])).abs() < EPSILON);
    }
}

#[test]
fn labelled_cross_group_edge_clears_markers_and_keeps_its_column() {
    let mut graph = MeasuredGraph::default();
    let mut source = Node::new(0);
    source.parent = Some(GroupId(0));
    graph.add_group(Group::new(0), GroupMeasurement::new(0));
    let mut m = NodeMeasurement::new(0, 80.0, 30.0);
    m.margins.right = 18.0;
    graph.add_node(source, m);
    graph.add_node(Node::new(1), NodeMeasurement::new(1, 50.0, 100.0));
    let mut e = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
    e.source_side = Some(Side::Bottom);
    e.target_side = Some(Side::Top);
    let mut m = EdgeMeasurement::new(0);
    m.label = Some(Size::new(44.0, 25.0));
    m.target_marker = Marker {
        length: 16.0,
        width: 9.0,
        stacks: false,
    };
    graph.add_edge(e, m);
    let result = crate::layout(LayoutRequest::new(&graph, &options())).unwrap();
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let scene = result.scene;
    let x = scene.nodes[0].outline.center().x;
    assert_eq!(scene.labels.len(), 1);
    assert!((scene.nodes[1].outline.center().x - x).abs() < EPSILON);
    assert!(scene.edges[0].points.iter().all(|p| (p.x - x).abs() < EPSILON));
    assert!(!scene.labels[0].bounds.inflate(8.0).overlaps(scene.edges[0].target_marker.unwrap()));
}

#[test]
fn a_wide_group_already_has_room_for_its_ports() {
    const N: u32 = 32;
    let mut graph = MeasuredGraph::default();
    for group in 0..2 {
        graph.add_group(Group::new(group), GroupMeasurement::new(group));
        for col in 0..N {
            let id = group * N + col;
            let mut n = Node::new(id);
            n.parent = Some(GroupId(group));
            graph.add_node(n, NodeMeasurement::new(id, 80.0, 80.0));
            if col > 0 {
                graph.semantic.align_constraints.push(AlignConstraint {
                    first: Endpoint::Node(NodeId(id - 1)),
                    second: Endpoint::Node(NodeId(id)),
                    row: true,
                });
            }
        }
    }
    for col in 0..N {
        let mut e = Edge::new(col, Endpoint::Node(NodeId(col)), Endpoint::Node(NodeId(N + col)));
        e.source_side = Some(Side::Bottom);
        e.target_side = Some(Side::Top);
        graph.add_edge(e, EdgeMeasurement::new(col));
    }
    let options = options();
    let h = Hierarchy::build(&graph, &options).unwrap();
    let (scopes, _) = place(&LayoutRequest::new(&graph, &options), &h, &Repairs::new(Placement::Grid)).unwrap();
    for g in 0..2 {
        let placed = &scopes[&h.scope(Some(GroupId(g)))];
        let content = placed.children.iter().map(|c| c.bounds).reduce(Rect::union).unwrap();
        assert!(placed.size.width - content.width <= 6.0 * options.edge_clearance + EPSILON);
    }
}

#[test]
fn a_nested_groups_portal_stubs_have_separate_turning_tracks() {
    let mut graph = MeasuredGraph::default();
    for id in 0..2 {
        let mut group = Group::new(id);
        if id == 1 {
            group.parent = Some(GroupId(0));
        }
        graph.add_group(group, GroupMeasurement::new(id));
    }
    for id in 0..5 {
        let mut n = Node::new(id);
        n.parent = match id {
            0 | 1 => Some(GroupId(0)),
            3 | 4 => Some(GroupId(1)),
            _ => None,
        };
        graph.add_node(n, NodeMeasurement::new(id, 80.0, 80.0));
    }
    for (id, a, b, source, target) in [
        (0, 0, 1, Side::Bottom, Side::Right),
        (1, 1, 2, Side::Right, Side::Right),
        (2, 4, 1, Side::Left, Side::Right),
    ] {
        let mut e = Edge::new(id, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b)));
        e.source_side = Some(source);
        e.target_side = Some(target);
        graph.add_edge(e, EdgeMeasurement::new(id));
    }
    let result = crate::layout(LayoutRequest::new(&graph, &options())).unwrap();
    assert_eq!(result.scene.edges.len(), 3);
}

#[test]
fn a_label_exactly_as_long_as_its_reserved_gap_keeps_its_edge_straight() {
    // The row gap reserves the label's carrier exactly (`tracks::build`); a
    // leg one rounding error shorter must still hold it, or the label moves
    // to a shelf and its edge detours (jdi #311: Noto's 79.104 px).
    for height in (0..400).map(|step| 40.0 + f64::from(step) * 0.137).chain([79.104]) {
        let mut graph = MeasuredGraph::default();
        for id in 0..2 {
            graph.add_node(Node::new(id), NodeMeasurement::new(id, 80.0, 80.0));
        }
        let mut e = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
        e.source_side = Some(Side::Bottom);
        e.target_side = Some(Side::Top);
        let mut m = EdgeMeasurement::new(0);
        m.label = Some(Size::new(88.272, height));
        graph.add_edge(e, m);
        let scene = crate::layout(LayoutRequest::new(&graph, &options())).unwrap().scene;
        assert_eq!(scene.edges[0].points.len(), 2, "label height {height}: {:?}", scene.edges[0].points);
    }
}

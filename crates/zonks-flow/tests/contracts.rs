use zonks_flow::*;

#[test]
fn repeated_declarations_keep_order() {
    let mut g = SemanticGraph::default();
    g.upsert_node(Node::new(7));
    g.upsert_node(Node::new(2));
    let mut n = Node::new(7);
    n.label = "resolved".into();
    g.upsert_node(n);
    assert_eq!(g.nodes.iter().map(|n| n.id).collect::<Vec<_>>(), vec![NodeId(7), NodeId(2)]);
    assert_eq!(g.nodes[0].label, "resolved");
}
#[test]
fn validates_measurements_and_containment() {
    let mut g = MeasuredGraph::default();
    g.add_node(Node::new(0), NodeMeasurement::new(0, f64::NAN, 20.0));
    assert!(validate::input(&g, &LayoutOptions::default()).is_err());
    g.nodes[0].size.width = 30.0;
    g.semantic.nodes[0].parent = Some(GroupId(4));
    let mut group = Group::new(4);
    group.parent = Some(GroupId(4));
    g.add_group(group, GroupMeasurement::new(4));
    assert!(validate::input(&g, &LayoutOptions::default()).is_err());
}
#[test]
fn shape_attachments_are_on_the_outline() {
    for shape in [Shape::Rectangle, Shape::Diamond, Shape::Ellipse] {
        for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
            for fraction in [0.2, 0.5, 0.8] {
                let r = Rect::new(10.0, 20.0, 90.0, 30.0);
                assert!(shape.on_outline(r, shape.attachment(r, side, fraction)));
            }
        }
    }
}

#[test]
fn grid_options_and_alignments_round_trip_without_changing_layered_requests() {
    let options = LayoutOptions::default();
    let stored = serde_json::to_value(&options).unwrap();
    assert!(stored.get("placement").is_none());
    assert_eq!(serde_json::from_value::<LayoutOptions>(stored).unwrap(), options);
    let mut semantic = SemanticGraph::default();
    let stored = serde_json::to_value(&semantic).unwrap();
    assert!(stored.get("align_constraints").is_none());
    assert_eq!(serde_json::from_value::<SemanticGraph>(stored).unwrap(), semantic);

    let grid = LayoutOptions {
        placement: Placement::Grid,
        ..options
    };
    semantic.align_constraints.push(AlignConstraint {
        first: Endpoint::Node(NodeId(8)),
        second: Endpoint::Node(NodeId(3)),
        row: true,
    });
    assert_eq!(
        serde_json::from_value::<LayoutOptions>(serde_json::to_value(&grid).unwrap()).unwrap(),
        grid
    );
    assert_eq!(
        serde_json::from_value::<SemanticGraph>(serde_json::to_value(&semantic).unwrap()).unwrap(),
        semantic
    );
}

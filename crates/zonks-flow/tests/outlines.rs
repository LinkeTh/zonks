use zonks_flow::*;
#[test]
fn polygon_and_cylinder_docks_remain_on_outlines_in_all_directions() {
    let shapes = [
        Shape::Polygon(vec![
            Point::new(0.2, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.8, 1.0),
            Point::new(0.0, 1.0),
        ]),
        Shape::Cylinder { depth: 0.2 },
        Shape::HorizontalCylinder { depth: 0.2 },
    ];
    for shape in shapes {
        let r = Rect::new(13.0, 17.0, 120.0, 60.0);
        for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
            for fraction in [0.15, 0.25, 0.5, 0.75, 0.85] {
                let p = shape.attachment(r, side, fraction);
                assert!(shape.on_outline(r, p), "{shape:?} {side:?} {p:?}");
                let projected = side.point(r, fraction);
                assert!(if matches!(side, Side::Top | Side::Bottom) {
                    (p.x - projected.x).abs() < 1e-6
                } else {
                    (p.y - projected.y).abs() < 1e-6
                });
            }
        }
        for direction in [Direction::Down, Direction::Up, Direction::Left, Direction::Right] {
            let mut graph = MeasuredGraph::default();
            for i in 0..3 {
                let mut m = NodeMeasurement::new(i, 120.0, 60.0);
                m.shape = shape.clone();
                graph.add_node(Node::new(i), m);
            }
            for i in 0..2 {
                graph.add_edge(
                    Edge::new(i, Endpoint::Node(NodeId(i)), Endpoint::Node(NodeId(i + 1))),
                    EdgeMeasurement::new(i),
                );
            }
            let options = LayoutOptions {
                direction,
                ..Default::default()
            };
            let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
            validate::scene(&graph, &options, &result.scene).unwrap();
        }
    }
}
#[test]
fn invalid_outline_parameters_are_reported() {
    for shape in [
        Shape::Polygon(vec![]),
        Shape::Cylinder { depth: 0.0 },
        Shape::HorizontalCylinder { depth: f64::NAN },
    ] {
        let mut graph = MeasuredGraph::default();
        let mut m = NodeMeasurement::new(0, 40.0, 40.0);
        m.shape = shape;
        graph.add_node(Node::new(0), m);
        assert!(matches!(
            layout(LayoutRequest::new(&graph, &LayoutOptions::default())),
            Err(LayoutError::InvalidInput(_))
        ));
    }
}

#[test]
fn a_polygon_tip_a_rounding_error_off_the_middle_still_docks() {
    // Mermaid's hexagon as measured: the side vertices lie at 0.4999999944.
    let shape = Shape::Polygon(vec![
        Point::new(0.1221590922021669, 0.9999999889107638),
        Point::new(0.8778409267629478, 0.9999999889107638),
        Point::new(1.0, 0.4999999944553819),
        Point::new(0.8778409267629478, 0.0),
        Point::new(0.1221590922021669, 0.0),
        Point::new(0.0, 0.4999999944553819),
    ]);
    let outline = Rect::new(281.7861328125, 24.0, 201.14285278320313, 86.0);
    for side in [Side::Left, Side::Right] {
        let p = shape.attachment(outline, side, 0.5);
        assert!(shape.on_outline(outline, p), "{side:?} {p:?}");
    }
}

#[test]
fn corner_separation_keeps_ports_within_a_small_outline() {
    // A small diamond in the corner of a 1000x1000 box (it spans [0, 0.04] of
    // both axes), seven arrivals on top with distinct arrowheads and a loop
    // on the right side. Corner separation widened the top's span past the
    // outline (to 0.05), and the last two ports attached at one point.
    let mut graph = MeasuredGraph::default();
    graph.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
    let mut m = NodeMeasurement::new(1, 1000.0, 1000.0);
    m.shape = Shape::Polygon(vec![
        Point::new(0.02, 0.0),
        Point::new(0.04, 0.02),
        Point::new(0.02, 0.04),
        Point::new(0.0, 0.02),
    ]);
    graph.add_node(Node::new(1), m);
    for (i, length) in [8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0].into_iter().enumerate() {
        let mut e = EdgeMeasurement::new(i as u32);
        e.target_marker = Marker {
            length,
            width: 2.0,
            stacks: false,
        };
        graph.add_edge(Edge::new(i as u32, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), e);
    }
    let n = Endpoint::Node(NodeId(1));
    graph.add_edge(Edge::new(9, n, n), EdgeMeasurement::new(9));
    let result = layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap_or_else(|e| panic!("{e}"));
    let docks: Vec<Point> = result
        .scene
        .edges
        .iter()
        .filter(|e| e.id != EdgeId(9))
        .map(|e| *e.points.last().unwrap())
        .collect();
    for (i, a) in docks.iter().enumerate() {
        for b in &docks[i + 1..] {
            assert!(a.distance(*b) > 1e-6, "{docks:?}");
        }
    }
}

#[test]
fn ports_stay_within_an_outline_short_of_its_box() {
    // An outline spanning [0.4, 0.6] of a 100x100 box gets four arrivals with
    // distinct arrowheads. Allocated over the whole box and then clamped to
    // the outline, two pairs shared a dock (a repair then moved one arrival
    // to another side).
    let mut graph = MeasuredGraph::default();
    graph.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
    let mut m = NodeMeasurement::new(1, 100.0, 100.0);
    m.shape = Shape::Polygon(vec![
        Point::new(0.4, 0.4),
        Point::new(0.6, 0.4),
        Point::new(0.6, 0.6),
        Point::new(0.4, 0.6),
    ]);
    graph.add_node(Node::new(1), m);
    for (i, length) in [2.0, 4.0, 6.0, 8.0].into_iter().enumerate() {
        let mut e = EdgeMeasurement::new(i as u32);
        e.target_marker = Marker {
            length,
            width: 2.0,
            stacks: false,
        };
        graph.add_edge(Edge::new(i as u32, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), e);
    }
    let result = layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    let node = result.scene.nodes.iter().find(|n| n.id == NodeId(1)).unwrap();
    let mut xs: Vec<f64> = result
        .scene
        .edges
        .iter()
        .map(|e| {
            let dock = *e.points.last().unwrap();
            // Every arrival docks on the outline's top.
            assert!((dock.y - (node.bounds.y + 40.0)).abs() < 1e-6, "{dock:?}");
            dock.x - node.bounds.x
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    assert!(xs.windows(2).all(|w| w[1] - w[0] > 1.0), "{xs:?}");
    assert!(xs.iter().all(|&x| (40.0..=60.0).contains(&x)), "{xs:?}");
}

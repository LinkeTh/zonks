//! Docking on measured outlines and crowded sides.
use super::*;

#[test]
fn markers_near_a_corner_leave_the_next_side_free() {
    // Seeds where a self-loop's arrowhead near a node's corner (or a crowded
    // side's outermost one) would grow its clearance around the corner over
    // the first stretch of a connector leaving the neighbouring side
    // (`route-marker`). Envelopes stop at their dock's line.
    for seed in [0, 3, 16, 28, 29, 45, 51, 58, 66, 73, 76, 77, 80, 89, 95, 125, 135, 136, 139, 158, 173] {
        let g = random_multigraph(seed, 14, false);
        for large in [usize::MAX, 1] {
            for direction in DIRECTIONS {
                let options = LayoutOptions {
                    direction,
                    large_layout_connectors: large,
                    ..Default::default()
                };
                let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("seed {seed} {direction:?}: {e}"));
                validate::scene(&g, &options, &r.scene).unwrap();
            }
        }
    }
}

#[test]
fn docks_on_a_slanted_outline_face_outward() {
    // Fuzz seed 1254: nine loops on a parallelogram (Mermaid's lean shapes)
    // in a right-to-left flow dock on its top side. The outer ports project
    // onto the slanted left edge below the center, and their routes leave
    // the dock upward, toward the shape's center's height but away from the
    // edge: the validator judges the outline's outward normal at the dock.
    let mut g = graph(&[(85.016208, 110.937555)], &[]);
    g.nodes[0].shape = Shape::Polygon(vec![
        Point::new(0.2, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.8, 1.0),
        Point::new(0.0, 1.0),
    ]);
    let x = Endpoint::Node(NodeId(0));
    for id in 0..9 {
        g.add_edge(Edge::new(id, x, x), EdgeMeasurement::new(id));
    }
    for direction in DIRECTIONS {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        lays_out(&g, &options);
    }
}

#[test]
fn a_chain_through_an_hourglass_stays_straight() {
    // Suite case hand-drawn-polygons: across the flow the middle dock of a
    // side is the hourglass's waist, where its outline crosses itself.
    let mut g = graph(&[(152.0, 45.0), (30.0, 30.0), (152.0, 45.0)], &[(0, 1), (1, 2)]);
    g.nodes[1].shape = Shape::Polygon(vec![
        Point::new(0.0, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.0, 1.0),
        Point::new(1.0, 1.0),
    ]);
    for direction in DIRECTIONS {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let r = lays_out(&g, &options);
        for edge in &r.scene.edges {
            assert_eq!(edge.points.len(), 2, "{direction:?}: {:?}", edge.points);
        }
    }
}

/// A layout without repair rounds: docking alone must be valid.
fn lays_out_unrepaired(g: &MeasuredGraph, options: &LayoutOptions) -> LayoutResult {
    let mut request = LayoutRequest::new(g, options);
    request.budget.refinement_rounds = 0;
    let r = layout(request).unwrap_or_else(|e| panic!("{:?}: {e}", options.direction));
    validate::scene(g, options, &r.scene).unwrap();
    r
}

#[test]
fn ports_of_adjacent_sides_do_not_interleave_on_a_diamond() {
    // Fuzz seed 121: a flat decision node with a loop (on its right side in
    // a vertical flow) and arrivals on top. The outer ports of both sides
    // reach the same slanted edges and interleave there, so a stub ran
    // through the other side's arrowhead. Adjacent sides keep to their
    // own part of the outline at a shared corner.
    let mut g = graph(&[(60.0, 30.0), (60.0, 30.0), (150.09876, 26.950925)], &[]);
    g.nodes[2].shape = Shape::Diamond;
    let marker = Marker {
        length: 7.488915,
        width: 10.038528,
        stacks: false,
    };
    for (id, source) in [(0, 0), (1, 1), (2, 0)] {
        let mut m = EdgeMeasurement::new(id);
        m.target_marker = marker;
        g.add_edge(Edge::new(id, Endpoint::Node(NodeId(source)), Endpoint::Node(NodeId(2))), m);
    }
    let x = Endpoint::Node(NodeId(2));
    let mut m = EdgeMeasurement::new(9);
    m.target_marker = marker;
    g.add_edge(Edge::new(9, x, x), m);
    for direction in DIRECTIONS {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        lays_out_unrepaired(&g, &options);
        lays_out(&g, &options);
    }
}

#[test]
fn ports_of_adjacent_sides_do_not_interleave_on_a_parallelogram() {
    // Fuzz seed 27: a loop with arrowheads at both ends on a parallelogram
    // (Mermaid's lean shape) beside two departures. The bottom side's ports
    // reached the slanted right edge below the loop's ports there.
    let mut g = graph(&[(131.634545, 97.573974), (60.0, 30.0), (60.0, 30.0)], &[]);
    g.nodes[0].shape = Shape::Polygon(vec![
        Point::new(0.2, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.8, 1.0),
        Point::new(0.0, 1.0),
    ]);
    let x = Endpoint::Node(NodeId(0));
    for (id, target) in [(7, 1), (10, 2)] {
        g.add_edge(Edge::new(id, x, Endpoint::Node(NodeId(target))), EdgeMeasurement::new(id));
    }
    let mut m = EdgeMeasurement::new(11);
    m.source_marker = Marker {
        length: 12.524355,
        width: 7.063332,
        stacks: false,
    };
    m.target_marker = Marker {
        length: 8.744745,
        width: 3.04692,
        stacks: false,
    };
    g.add_edge(Edge::new(11, x, x), m);
    for direction in DIRECTIONS {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        lays_out_unrepaired(&g, &options);
        lays_out(&g, &options);
    }
}

#[test]
fn several_loops_on_a_diamond_spill_to_the_next_side() {
    // Fuzz seed 344: five loops, three with arrowheads, on a flat decision
    // node. Its side across the flow holds about two; the others shared
    // ports there or crowded each other's arrowheads. A loop moves to
    // the next side with room.
    let mut g = graph(&[(164.174826, 25.540061)], &[]);
    g.nodes[0].shape = Shape::Diamond;
    let x = Endpoint::Node(NodeId(0));
    for (id, length, width) in [
        (0, 0.0, 0.0),
        (1, 0.0, 0.0),
        (2, 2.87112, 8.668224),
        (3, 6.23574, 2.117484),
        (5, 4.34322, 7.425132),
    ] {
        let mut m = EdgeMeasurement::new(id);
        m.target_marker = Marker {
            length,
            width,
            stacks: false,
        };
        g.add_edge(Edge::new(id, x, x), m);
    }
    for direction in DIRECTIONS {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        lays_out_unrepaired(&g, &options);
        let r = lays_out(&g, &options);
        // In a vertical flow the loops do not all leave by one (short) side;
        // the long top side of a horizontal flow holds them all.
        let leaving = |e: &EdgeRoute| route_side(e.points[0], e.points[1]);
        let first = leaving(&r.scene.edges[0]);
        let spread = r.scene.edges.iter().any(|e| leaving(e) != first);
        assert_eq!(spread, matches!(direction, Direction::Down | Direction::Up), "{direction:?}");
    }
}

/// The direction a route leaves its first point by.
fn route_side(a: Point, b: Point) -> (i8, i8) {
    if (a.x - b.x).abs() > (a.y - b.y).abs() {
        (if b.x > a.x { 1 } else { -1 }, 0)
    } else {
        (0, if b.y > a.y { 1 } else { -1 })
    }
}

#[test]
fn loops_on_a_short_side_take_the_next_side() {
    // Fuzz seed 7: two loops on a node three units tall in an upward flow,
    // beside an arrival. Its side across the flow is shorter than an
    // arrowhead: the loops' ports there crowded the other loop's
    // arrowhead. The loops dock on sides with room.
    let mut g = graph(&[(60.0, 30.0), (87.787283, 3.011695)], &[]);
    g.nodes[1].shape = Shape::HorizontalCylinder { depth: 0.37539594 };
    let mut m = EdgeMeasurement::new(3);
    m.source_marker = Marker {
        length: 0.89787,
        width: 2.300256,
        stacks: false,
    };
    m.target_marker = Marker {
        length: 10.971315,
        width: 1.99254,
        stacks: false,
    };
    g.add_edge(Edge::new(3, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), m);
    let x = Endpoint::Node(NodeId(1));
    let mut m = EdgeMeasurement::new(1);
    m.target_marker = Marker {
        length: 10.119075,
        width: 6.429084,
        stacks: false,
    };
    g.add_edge(Edge::new(1, x, x), m);
    g.add_edge(Edge::new(7, x, x), EdgeMeasurement::new(7));
    for direction in DIRECTIONS {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        lays_out_unrepaired(&g, &options);
        lays_out(&g, &options);
    }
}

#[test]
fn short_outline_sides_keep_their_own_docking_direction() {
    // A side shorter than the shape-scaled corner tolerance is still a side:
    // a flat bar docks straight across it, and a tiny square docks at all.
    for (w, h) in [(1_000_000.0, 0.5), (5e-7, 5e-7)] {
        let g = graph(&[(w, h); 2], &[(0, 1)]);
        let r = solve(&g, Direction::Right);
        assert_eq!(r.metrics.crossings, 0, "{w}x{h}");
        if w > 1.0 {
            assert_eq!(r.metrics.bends, 0, "{w}x{h}");
        }
    }
}

#[test]
fn near_duplicate_polygon_vertices_keep_their_corner() {
    // Rounding-scale edges between two corners' vertices belong to the
    // corner: the shape still docks like its plain outline.
    let outline = [
        (0.0, 0.0),
        (0.499999997, 0.0),
        (0.4999999991, 0.0),
        (0.5, 0.0),
        (0.5, 0.5),
        (1.0, 1.0),
        (0.0, 1.0),
    ];
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        let mut m = NodeMeasurement::new(i, 120.0, 60.0);
        m.shape = Shape::Polygon(outline.iter().map(|&(x, y)| Point::new(x, y)).collect());
        g.add_node(Node::new(i), m);
    }
    g.add_edge(
        Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
        EdgeMeasurement::new(0),
    );
    assert_eq!(solve(&g, Direction::Down).metrics.bends, 0);
}

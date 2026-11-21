//! Ranks, orders, spacing and edits.
use super::*;

#[test]
fn feedback_edges_are_reversed_connectors_and_model_order_keeps_requests_forward() {
    // A request and its response, declared in that order.
    let g = graph(&[(80.0, 40.0); 3], &[(0, 1), (1, 2), (2, 1)]);
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        let rank = |i: usize| r.scene.nodes[i].rank;
        assert!(rank(0) < rank(1) && rank(1) < rank(2), "{direction:?}");
        // The response leaves its source against the flow and arrives on the
        // target's outgoing side: no loop around either node.
        let response = &r.scene.edges[2];
        let (first, last) = (response.points[0], *response.points.last().unwrap());
        let source = r.scene.nodes[2].outline;
        let target = r.scene.nodes[1].outline;
        let on = |p: Point, side: Side, rect: Rect| {
            let q = side.point(rect, 0.5);
            if matches!(side, Side::Top | Side::Bottom) {
                (p.y - q.y).abs() < 1e-6
            } else {
                (p.x - q.x).abs() < 1e-6
            }
        };
        assert!(on(first, direction.incoming(), source), "{direction:?}");
        assert!(on(last, direction.outgoing(), target), "{direction:?}");
        assert!(response.points.len() <= 4, "{direction:?}: {:?}", response.points);
        assert_eq!(r.metrics.crossings, 0, "{direction:?}");
    }
}

/// The distance between two layers' boxes along the flow.
fn layer_gap(r: &LayoutResult, direction: Direction) -> f64 {
    let (a, b) = (r.scene.nodes[0].bounds, r.scene.nodes[1].bounds);
    match direction {
        Direction::Down => b.y - a.bottom(),
        Direction::Up => a.y - b.bottom(),
        Direction::Right => b.x - a.right(),
        Direction::Left => a.x - b.right(),
    }
}

#[test]
fn rank_spacing_is_the_gap_between_layer_boxes() {
    // As dagre's `ranksep`: the configured gap when it is roomy enough, a
    // multiple of it for a longer edge, and otherwise what the connector
    // needs (both layers' clearances, one track and the arrowhead).
    let options = LayoutOptions::default();
    let c = options.edge_clearance;
    let needed = c * 2.0 + c * 2.0 + 10.0;
    for direction in DIRECTIONS {
        for (spacing, span, expected) in [(50.0, 1, 50.0), (100.0, 1, 100.0), (50.0, 2, 100.0), (0.0, 1, needed), (20.0, 1, needed)] {
            let mut g = graph(&[(80.0, 40.0); 2], &[(0, 1)]);
            g.semantic.edges[0].min_span = span;
            let options = LayoutOptions {
                direction,
                rank_spacing: spacing,
                ..Default::default()
            };
            let r = layout(LayoutRequest::new(&g, &options)).unwrap();
            validate::scene(&g, &options, &r.scene).unwrap();
            let gap = layer_gap(&r, direction);
            assert!((gap - expected).abs() < 1e-6, "{direction:?} spacing {spacing} span {span}: {gap}");
        }
    }
}

#[test]
fn components_sit_side_by_side_across_the_flow() {
    // Two disconnected chains: beside each other across the flow, their
    // first layers level (as dagre and ELK draw them), in every direction.
    let g = graph(&[(80.0, 40.0); 4], &[(0, 1), (2, 3)]);
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        let node = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds;
        let (a, b) = (node(0), node(2));
        if direction.horizontal() {
            assert!((a.x - b.x).abs() < 1e-6, "{direction:?}: {a:?} {b:?}");
            assert!(a.y != b.y, "{direction:?}");
        } else {
            assert!((a.y - b.y).abs() < 1e-6, "{direction:?}: {a:?} {b:?}");
            assert!(a.x != b.x, "{direction:?}");
        }
    }
}

#[test]
fn feedback_edges_keep_the_declared_reading_order() {
    in_modes(|| {
        // Mermaid's styled-subgraphs case: A..G = 0..6, foo = {C, D}, bar = {E, F}.
        // Greedy feedback selection reverses A -> B and puts A at the bottom;
        // depth-first selection (as ELK's) keeps A on top, without crossings.
        let mut g = graph(
            &[(80.0, 40.0); 7],
            &[(0, 1), (1, 2), (2, 3), (1, 3), (3, 4), (4, 0), (4, 5), (5, 3), (5, 6), (1, 6), (6, 3)],
        );
        for (group, members) in [(0, [2, 3]), (1, [4, 5])] {
            let mut m = GroupMeasurement::new(group);
            m.title = Some(Size::new(100.0, 20.0));
            g.add_group(Group::new(group), m);
            for n in members {
                g.semantic.nodes[n].parent = Some(GroupId(group));
            }
        }
        let r = solve(&g, Direction::Down);
        assert_eq!(r.metrics.crossings, 0);
        let y = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds.y;
        assert!(y(0) < y(1) && y(1) < y(4), "A above B above E");
    });
}

#[test]
fn unlinked_nodes_keep_their_hard_order() {
    // Fuzz seed 126: node 0 must precede group 100 (closed: an order
    // constraint names it), whose empty child 101 links to group 102 outside.
    // Node 0 has no links, and gathering unlinked vertices at their
    // context's end moved it behind the group, against the precedence.
    let mut g = graph(&[(60.0, 30.0)], &[]);
    for (id, parent) in [(100, None), (101, Some(GroupId(100))), (102, None)] {
        let mut group = Group::new(id);
        group.parent = parent;
        g.add_group(group, GroupMeasurement::new(id));
    }
    g.add_edge(
        Edge::new(0, Endpoint::Group(GroupId(101)), Endpoint::Group(GroupId(102))),
        EdgeMeasurement::new(0),
    );
    g.semantic.order_constraints.push(OrderConstraint {
        before: Endpoint::Node(NodeId(0)),
        after: Endpoint::Group(GroupId(100)),
        provenance: None,
    });
    for direction in DIRECTIONS {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        lays_out(&g, &options);
    }
}

#[test]
fn isolated_nodes_fill_the_free_space_beside_a_narrow_start() {
    // A chain of three into a fan over six targets, then two isolated
    // nodes. The isolated nodes sit beside the chain, inside the fan's
    // bounding box, rather than widening or lengthening the drawing.
    let mut sizes = vec![(80.0, 40.0); 9];
    sizes.extend([(60.0, 30.0); 2]);
    let mut edges = vec![(0, 1), (1, 2)];
    edges.extend((3..9).map(|t| (2, t)));
    let g = graph(&sizes, &edges);
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        let fan = (r.scene.nodes[..9].iter().map(|n| n.bounds))
            .chain((r.scene.edges.iter()).flat_map(|e| e.points.iter().map(|p| Rect::new(p.x, p.y, 0.0, 0.0))))
            .reduce(Rect::union)
            .unwrap();
        for n in &r.scene.nodes[9..] {
            assert!(fan.contains_rect(n.bounds), "{direction:?}: {n:?} outside {fan:?}");
        }
    }
}

#[test]
fn a_source_moves_past_its_neighbours_label_vertices() {
    // Reduced from `dev-performance-flowcharts-medium1`: four sources, two
    // targets, every connector labeled, so a layer of label vertices lies
    // between them. From the declared order (a, b, c, d) the sweeps and
    // the switches keep one crossing: moving b past c and d alone crosses
    // their label vertices first. Sifted across the label layer, nothing
    // crosses (as with the sources in the order a, c, d, b).
    let sizes = [
        (152.0, 192.0),
        (152.0, 192.0),
        (152.0, 192.0),
        (152.0, 213.0),
        (152.0, 150.0),
        (152.0, 150.0),
    ];
    // a, b, c, d = 0..4; Y = 4, X = 5 (declared in that order).
    let mut g = graph(&sizes, &[(0, 5), (1, 4), (2, 5), (3, 4), (3, 5)]);
    for e in g.edges.iter_mut() {
        e.label = Some(Size::new(15.6, 21.0));
    }
    let options = LayoutOptions {
        direction: Direction::Down,
        ..LayoutOptions::default()
    };
    let r = lays_out(&g, &options);
    assert_eq!(r.metrics.crossings, 0, "{:?}", r.metrics);
}

#[test]
fn sifting_moves_a_vertex_past_more_than_one_neighbour() {
    // Reduced from a corpus flowchart (three groups, no labels, so no
    // transparent layer): the greedy switching stops at three crossings,
    // where no single exchange of neighbours helps; sifting moves a vertex
    // further and leaves two.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/order");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/groups-past-neighbours.{ext}.json")).unwrap();
    let g: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&g, &options, &r.scene).unwrap();
    assert!(r.metrics.crossings <= 2, "{:?}", r.metrics);
}

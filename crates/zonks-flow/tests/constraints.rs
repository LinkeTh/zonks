use zonks_flow::*;
fn graph() -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for i in 0..3 {
        g.add_node(Node::new(i), NodeMeasurement::new(i, 70.0, 40.0));
    }
    g
}
fn node(i: u32) -> Endpoint {
    Endpoint::Node(NodeId(i))
}
#[test]
fn hard_rank_constraints_survive_opposing_semantic_edges() {
    let mut g = graph();
    g.add_edge(Edge::new(0, node(0), node(1)), EdgeMeasurement::new(0));
    g.semantic.rank_constraints.push(RankConstraint {
        source: node(1),
        target: node(0),
        min_span: 3,
        provenance: None,
    });
    let result = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap();
    assert!(result.scene.nodes[0].rank - result.scene.nodes[1].rank >= 3);
    assert!(result.metrics.feedback_arcs >= 1);
}
/// Contract of hard rank constraints, which callers rely on to pin an item
/// first (zonks' `elk.keepEntryNodeOnTop`): constraints from one item of a
/// cycle to every other one rank it above them, against the model order, and
/// the cycle's edge into it turns back; flat and inside a group.
#[test]
fn rank_constraints_pin_a_cycle_entry_to_the_first_rank() {
    for nested in [false, true] {
        let mut g = graph();
        if nested {
            g.add_group(Group::new(3), GroupMeasurement::new(3));
            for n in &mut g.semantic.nodes {
                n.parent = Some(GroupId(3));
            }
        }
        for (i, (a, b)) in [(0, 1), (1, 2), (2, 0)].into_iter().enumerate() {
            g.add_edge(Edge::new(i as u32, node(a), node(b)), EdgeMeasurement::new(i as u32));
        }
        let ranks = |g: &MeasuredGraph| {
            let scene = layout(LayoutRequest::new(g, &LayoutOptions::default())).unwrap().scene;
            scene.nodes.iter().map(|n| n.rank).collect::<Vec<_>>()
        };
        // Model order alone puts the first declared node first.
        let free = ranks(&g);
        assert!(free[0] < free[1] && free[1] < free[2], "{free:?}");
        for other in [0, 1] {
            g.semantic.rank_constraints.push(RankConstraint {
                source: node(2),
                target: node(other),
                min_span: 1,
                provenance: None,
            });
        }
        let pinned = ranks(&g);
        assert!(pinned[2] < pinned[0] && pinned[0] < pinned[1], "{pinned:?}");
    }
}
#[test]
fn contradictory_rank_constraints_report_provenance() {
    let mut g = graph();
    for (a, b) in [(0, 1), (1, 0)] {
        g.semantic.rank_constraints.push(RankConstraint {
            source: node(a),
            target: node(b),
            min_span: 1,
            provenance: Some(SourceSpan { start: 4, end: 8 }),
        });
    }
    let error = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap_err();
    match error {
        LayoutError::ConstraintConflict(d) => {
            assert_eq!(d.code, "hard-rank-cycle");
            assert_eq!(d.provenance, Some(SourceSpan { start: 4, end: 8 }));
        }
        e => panic!("{e}"),
    }
}
#[test]
fn hard_order_is_preserved_by_the_ordering() {
    let mut g = graph();
    g.semantic.order_constraints.push(OrderConstraint {
        before: node(2),
        after: node(0),
        provenance: None,
    });
    g.semantic.order_constraints.push(OrderConstraint {
        before: node(0),
        after: node(1),
        provenance: None,
    });
    let result = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap();
    assert!(result.scene.nodes[2].order < result.scene.nodes[0].order);
    assert!(result.scene.nodes[0].order < result.scene.nodes[1].order);
}
#[test]
fn contradictory_order_constraints_do_not_panic() {
    let mut g = graph();
    for (a, b) in [(0, 1), (1, 0)] {
        g.semantic.order_constraints.push(OrderConstraint {
            before: node(a),
            after: node(b),
            provenance: None,
        });
    }
    assert!(matches!(
        layout(LayoutRequest::new(&g, &LayoutOptions::default())),
        Err(LayoutError::ConstraintConflict(_))
    ));
}
#[test]
fn validator_rejects_removed_markers_and_inward_docking() {
    let mut g = graph();
    let mut m = EdgeMeasurement::new(0);
    m.target_marker = Marker {
        width: 10.0,
        length: 12.0,
        stacks: false,
    };
    g.add_edge(Edge::new(0, node(0), node(1)), m);
    let options = LayoutOptions::default();
    let mut result = layout(LayoutRequest::new(&g, &options)).unwrap();
    result.scene.edges[0].target_marker = None;
    assert!(validate::scene(&g, &options, &result.scene).is_err());
}
#[test]
fn corrupted_scenes_are_rejected_without_panicking() {
    let mut g = graph();
    g.add_group(Group::new(0), GroupMeasurement::new(0));
    g.semantic.nodes[0].parent = Some(GroupId(0));
    g.add_edge(Edge::new(0, node(0), node(1)), EdgeMeasurement::new(0));
    let options = LayoutOptions::default();
    let result = layout(LayoutRequest::new(&g, &options)).unwrap();
    let mut broken = result.scene.clone();
    broken.edges[0].points.clear();
    assert!(validate::scene(&g, &options, &broken).is_err());
    let mut broken = result.scene.clone();
    broken.portals[0].side = Side::Top;
    assert!(validate::scene(&g, &options, &broken).is_err());
    let mut broken = result.scene.clone();
    broken.portals.push(broken.portals[0].clone());
    assert!(validate::scene(&g, &options, &broken).is_err());
    let mut broken = result.scene;
    broken.nodes[0].bounds.x = f64::INFINITY;
    assert!(validate::scene(&g, &options, &broken).is_err());
}

/// Constraints hold for the placed boxes, not only for the reported ranks
/// and orders: a scene whose indices look consistent but whose boxes
/// violate a constraint is rejected, in every direction.
#[test]
fn constraints_are_checked_against_the_boxes() {
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        let mut g = graph();
        g.semantic.order_constraints.push(OrderConstraint {
            before: node(0),
            after: node(1),
            provenance: None,
        });
        g.semantic.rank_constraints.push(RankConstraint {
            source: node(1),
            target: node(2),
            min_span: 1,
            provenance: None,
        });
        let mut hidden = Edge::new(0, node(0), node(2));
        hidden.visible = false;
        g.add_edge(hidden, EdgeMeasurement::new(0));
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let result = layout(LayoutRequest::new(&g, &options)).unwrap();
        validate::scene(&g, &options, &result.scene).unwrap();
        let codes = |scene: &LayoutScene| -> Vec<String> {
            match validate::scene(&g, &options, scene) {
                Err(LayoutError::InvalidGeometry(d)) => d.into_iter().map(|d| d.code).collect(),
                other => panic!("{direction:?}: {other:?}"),
            }
        };
        // Swap two boxes, keep the indices.
        let swapped = |a: usize, b: usize| {
            let mut scene = result.scene.clone();
            let (x, y) = (scene.nodes[a].clone(), scene.nodes[b].clone());
            (scene.nodes[a].bounds, scene.nodes[a].outline) = (y.bounds, y.outline);
            (scene.nodes[b].bounds, scene.nodes[b].outline) = (x.bounds, x.outline);
            scene
        };
        let order = codes(&swapped(0, 1));
        assert!(order.contains(&"order-constraint".into()), "{direction:?} {order:?}");
        let rank = codes(&swapped(1, 2));
        assert!(rank.contains(&"rank-constraint".into()), "{direction:?} {rank:?}");
        // Node 2 beside node 0 on its rank, far across the flow.
        let mut beside = result.scene.clone();
        let (from, to) = (beside.nodes[2].bounds, beside.nodes[0].bounds);
        let shift = if direction.horizontal() {
            Point::new(to.x - from.x, 1000.0)
        } else {
            Point::new(1000.0, to.y - from.y)
        };
        beside.nodes[2].bounds = from.translated(shift);
        beside.nodes[2].outline = beside.nodes[2].outline.translated(shift);
        beside.bounds = beside.bounds.inflate(2000.0);
        let span = codes(&beside);
        assert!(span.contains(&"minimum-span".into()), "{direction:?} {span:?}");
    }
}

/// A same-rank pair joined by a flat edge, beside a chain: node 3 notes
/// node 1 on its `left` or right side.
fn noted(direction: Direction, left: bool, marker: bool) -> (MeasuredGraph, LayoutOptions) {
    let mut g = graph();
    g.add_node(Node::new(3), NodeMeasurement::new(3, 120.0, 60.0));
    let arrow = Marker {
        length: 12.0,
        width: 12.0,
        stacks: false,
    };
    for (id, a, b) in [(0, 0, 1), (1, 1, 2)] {
        let mut m = EdgeMeasurement::new(id);
        m.target_marker = arrow;
        g.add_edge(Edge::new(id, node(a), node(b)), m);
    }
    let (source, target) = if left { (3, 1) } else { (1, 3) };
    let mut flat = EdgeMeasurement::new(2);
    if marker {
        flat.target_marker = arrow;
    }
    g.add_edge(Edge::new(2, node(source), node(target)), flat);
    g.semantic.same_rank_constraints.push(SameRankConstraint {
        first: node(1),
        second: node(3),
        provenance: None,
    });
    g.semantic.order_constraints.push(OrderConstraint {
        before: node(if left { 3 } else { 1 }),
        after: node(if left { 1 } else { 3 }),
        provenance: None,
    });
    let options = LayoutOptions {
        direction,
        ..Default::default()
    };
    (g, options)
}

#[test]
fn same_rank_items_share_a_rank_and_flat_edges_face_each_other() {
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        for left in [true, false] {
            for marker in [false, true] {
                let (g, options) = noted(direction, left, marker);
                let result = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("{direction:?} {left}: {e}"));
                validate::scene(&g, &options, &result.scene).unwrap();
                let at = |i: u32| result.scene.nodes.iter().find(|n| n.id.0 == i).unwrap();
                assert_eq!(at(1).rank, at(3).rank, "{direction:?}");
                let route = result.scene.edges.iter().find(|e| e.id.0 == 2).unwrap();
                // One straight segment across the flow between the two.
                assert_eq!(route.points.len(), 2, "{direction:?} {left}: {:?}", route.points);
                let (b, n) = (at(1).bounds.center(), at(3).bounds.center());
                let before = if direction.horizontal() { n.y < b.y } else { n.x < b.x };
                assert_eq!(before, left, "{direction:?}");
            }
        }
    }
}

/// A short sink shares a layer with a tall, two-input sink. Its direct
/// attachment stays straight at the near edge of the rank. An authored
/// equality between the sinks pins them to one feasible centre.
#[test]
fn an_aligned_terminal_can_use_the_slack_in_its_rank() {
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let mut g = MeasuredGraph::default();
        for (i, (across, along)) in [(64., 40.), (70., 90.), (48., 24.), (90., 32.)].into_iter().enumerate() {
            let (w, h) = if direction.horizontal() { (along, across) } else { (across, along) };
            g.add_node(Node::new(i as u32), NodeMeasurement::new(i as u32, w, h));
        }
        for (i, (from, to)) in [(0, 1), (3, 2), (3, 1)].into_iter().enumerate() {
            let id = i as u32;
            let mut measure = EdgeMeasurement::new(id);
            measure.target_marker = Marker {
                length: 14.5,
                width: 14.,
                stacks: true,
            };
            g.add_edge(Edge::new(id, node(from), node(to)), measure);
        }
        let displacement = |g: &MeasuredGraph| {
            let result = layout(LayoutRequest::new(g, &options)).unwrap();
            validate::scene(g, &options, &result.scene).unwrap();
            let at = |i: usize| result.scene.nodes[i].bounds.center();
            let delta = if direction.horizontal() { at(1).x - at(2).x } else { at(1).y - at(2).y };
            let route = result.scene.edges.iter().find(|e| e.id == EdgeId(1));
            (delta, route.map(|e| e.points.len()), result.metrics.crossings)
        };
        let sign = if matches!(direction, Direction::Down | Direction::Right) {
            1.
        } else {
            -1.
        };
        assert_eq!(displacement(&g), (sign * 33., Some(2), 0), "{direction:?}");
        g.semantic.same_rank_constraints.push(SameRankConstraint {
            first: node(1),
            second: node(2),
            provenance: None,
        });
        let (delta, _, crossings) = displacement(&g);
        assert_eq!((delta, crossings), (0., 0), "{direction:?}");
        g.semantic.same_rank_constraints.clear();
        // A second visible link keeps the node centred.
        let mut two = g.clone();
        two.add_edge(Edge::new(3, node(0), node(2)), EdgeMeasurement::new(3));
        assert_eq!(displacement(&two).0, 0., "{direction:?}, two links");

        g.semantic.edges[1].visible = false;
        assert_eq!(displacement(&g), (0., None, 0), "{direction:?}");
        g.semantic.edges[1].visible = true;
        // Hold the ranks while reversing the semantic arrow: the downstream
        // vertex then carries the source end, with the opposite dock face.
        g.semantic.rank_constraints.push(RankConstraint {
            source: node(3),
            target: node(2),
            min_span: 1,
            provenance: None,
        });
        for feedback in [false, true] {
            let edge = &mut g.semantic.edges[1];
            if feedback {
                std::mem::swap(&mut edge.source, &mut edge.target);
            }
            let facing = if feedback { direction.opposite() } else { direction };
            edge.source_side = Some(facing.outgoing());
            edge.target_side = Some(facing.incoming());
            assert_eq!(displacement(&g).0, sign * 33., "{direction:?}, feedback {feedback}");
            let away = if direction.horizontal() { Side::Bottom } else { Side::Right };
            g.semantic.edges[1].target_side = Some(away);
            assert_eq!(displacement(&g).0, 0., "{direction:?}, feedback {feedback}");
        }
    }
}

#[test]
fn flat_edges_need_an_order_constraint_and_no_span() {
    let (mut g, options) = noted(Direction::Down, false, false);
    g.semantic.order_constraints.clear();
    assert!(matches!(layout(LayoutRequest::new(&g, &options)), Err(LayoutError::InvalidInput(_))));
    let (mut g, options) = noted(Direction::Down, false, false);
    g.semantic.rank_constraints.push(RankConstraint {
        source: node(1),
        target: node(3),
        min_span: 1,
        provenance: None,
    });
    assert!(matches!(
        layout(LayoutRequest::new(&g, &options)),
        Err(LayoutError::ConstraintConflict(_))
    ));
}

/// An edge from the second member of a same-rank class is laid out from
/// that member, not from the class's first: `same(A, B)`, `A < B`, `B -> C`
/// puts C under B with a straight edge.
#[test]
fn edges_of_a_same_rank_member_leave_that_member() {
    for direction in [Direction::Down, Direction::Right] {
        let mut g = graph();
        g.add_edge(Edge::new(0, node(1), node(2)), EdgeMeasurement::new(0));
        g.semantic.same_rank_constraints.push(SameRankConstraint {
            first: node(0),
            second: node(1),
            provenance: None,
        });
        g.semantic.order_constraints.push(OrderConstraint {
            before: node(0),
            after: node(1),
            provenance: None,
        });
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let result = layout(LayoutRequest::new(&g, &options)).unwrap();
        validate::scene(&g, &options, &result.scene).unwrap();
        let at = |i: u32| result.scene.nodes.iter().find(|n| n.id.0 == i).unwrap();
        let across = |i: u32| {
            let c = at(i).bounds.center();
            if direction.horizontal() { c.y } else { c.x }
        };
        assert_eq!(across(2), across(1), "{direction:?}");
        let route = result.scene.edges.iter().find(|e| e.id.0 == 0).unwrap();
        assert_eq!(route.points.len(), 2, "{direction:?}: {:?}", route.points);
    }
}

/// The validator holds same-rank items to one centre along the flow and
/// flat edges to their facing sides, not only to the reported ranks.
#[test]
fn same_rank_boxes_and_flat_sides_are_checked_against_the_geometry() {
    for direction in [Direction::Down, Direction::Right] {
        let (g, options) = noted(direction, false, false);
        let result = layout(LayoutRequest::new(&g, &options)).unwrap();
        validate::scene(&g, &options, &result.scene).unwrap();
        let codes = |scene: &LayoutScene| -> Vec<String> {
            match validate::scene(&g, &options, scene) {
                Err(LayoutError::InvalidGeometry(d)) => d.into_iter().map(|d| d.code).collect(),
                other => panic!("{direction:?}: {other:?}"),
            }
        };
        let horizontal = direction.horizontal();
        // Node 3 moved along the flow, its rank kept.
        let mut moved = result.scene.clone();
        let k = moved.nodes.iter().position(|n| n.id.0 == 3).unwrap();
        let shift = if horizontal { Point::new(7.0, 0.0) } else { Point::new(0.0, 7.0) };
        moved.nodes[k].bounds = moved.nodes[k].bounds.translated(shift);
        moved.nodes[k].outline = moved.nodes[k].outline.translated(shift);
        let issues = codes(&moved);
        assert!(issues.contains(&"same-rank-constraint".into()), "{direction:?} {issues:?}");
        // The flat edge 1 -> 3 rerouted over both nodes' incoming sides
        // instead of between their facing sides.
        let mut detour = result.scene.clone();
        let at = |i: u32| detour.nodes.iter().find(|n| n.id.0 == i).unwrap().bounds;
        let (a, b) = (at(1), at(3));
        let points = if horizontal {
            let x = a.x.min(b.x) - 20.0;
            let (ya, yb) = (a.center().y, b.center().y);
            vec![Point::new(a.x, ya), Point::new(x, ya), Point::new(x, yb), Point::new(b.x, yb)]
        } else {
            let y = a.y.min(b.y) - 20.0;
            let (xa, xb) = (a.center().x, b.center().x);
            vec![Point::new(xa, a.y), Point::new(xa, y), Point::new(xb, y), Point::new(xb, b.y)]
        };
        let route = detour.edges.iter_mut().find(|e| e.id.0 == 2).unwrap();
        route.points = points;
        detour.bounds = detour.bounds.inflate(100.0);
        let flat = codes(&detour).into_iter().filter(|c| c == "flat-docking").count();
        assert_eq!(flat, 2, "{direction:?}");
    }
}

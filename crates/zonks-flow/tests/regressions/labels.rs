//! Edge labels and loops.
use super::*;

#[test]
fn loop_and_boundary_labels_stay_beside_their_node() {
    in_modes(|| {
        let clearance = LayoutOptions::default().edge_clearance;
        let near = |label: Rect, node: Rect| {
            let dx = (label.x - node.right()).max(node.x - label.right()).max(0.0);
            let dy = (label.y - node.bottom()).max(node.y - label.bottom()).max(0.0);
            dx.max(dy) <= 10.0 + clearance * 4.0
        };
        // A labeled loop on the first node of a chain.
        let mut g = graph(&[(80.0, 40.0); 5], &[(0, 0), (0, 1), (1, 2), (2, 3), (3, 4)]);
        g.edges[0].label = Some(Size::new(40.0, 18.0));
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            let node = r.scene.nodes[0].bounds;
            assert!(near(r.scene.labels[0].bounds, node), "{direction:?}");
            assert!(r.scene.edges[0].points.len() <= 5, "{direction:?}");
        }
        // A labeled edge from a group to its own child.
        let mut g = group_entry(None);
        let id = g.semantic.edges.len() as u32;
        let mut m = EdgeMeasurement::new(id);
        m.label = Some(Size::new(40.0, 18.0));
        g.add_edge(Edge::new(id, Endpoint::Group(GroupId(0)), Endpoint::Node(NodeId(2))), m);
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            let child = r.scene.nodes[2].bounds;
            assert!(near(r.scene.labels[0].bounds, child), "{direction:?}");
        }
    });
}

#[test]
fn a_second_loop_label_stacks_beside_its_node() {
    // `regressions/flowchart/fuzz-elk-random-452.mmd`: node 6 holds two
    // labeled loops (edges 1 and 11) and two labeled connectors to node 1
    // (edges 2 and 4). The second loop label stacks beyond the first beside
    // the node, so no loop runs out to a label across the node's own
    // connectors.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/labels");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/fuzz-elk-452.{ext}.json")).unwrap();
    let g: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&g, &options, &r.scene).unwrap();
    let node = r.scene.nodes.iter().find(|n| n.id == NodeId(6)).unwrap().bounds;
    for edge in [EdgeId(1), EdgeId(11)] {
        let b = r.scene.labels.iter().find(|l| l.edge == edge).unwrap().bounds;
        let gap = (b.x - node.right())
            .max(node.x - b.right())
            .max(b.y - node.bottom())
            .max(node.y - b.bottom());
        assert!(gap <= b.width + b.height, "{edge:?}: {b:?} beside {node:?}");
    }
    let edges = &r.scene.edges;
    for (i, a) in edges.iter().enumerate() {
        for b in &edges[i + 1..] {
            assert!(geometry::route_crossings(&a.points, &b.points) < 2, "{:?} and {:?}", a.id, b.id);
        }
    }
}

#[test]
fn labels_are_layout_objects_on_their_own_connector() {
    // Three labeled connectors fanning out of one node share one label layer.
    let mut g = graph(&[(80.0, 40.0); 4], &[(0, 1), (0, 2), (0, 3)]);
    for (i, m) in g.edges.iter_mut().enumerate() {
        m.label = Some(Size::new(60.0 + 20.0 * i as f64, 20.0));
    }
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        assert_eq!(r.metrics.crossings, 0, "{direction:?}");
        for label in &r.scene.labels {
            let route = r.scene.edges.iter().find(|e| e.id == label.edge).unwrap();
            let c = label.bounds.center();
            // The connector runs straight through its label's center.
            assert!(
                route.points.windows(2).any(|p| {
                    let (lo_x, hi_x) = (p[0].x.min(p[1].x), p[0].x.max(p[1].x));
                    let (lo_y, hi_y) = (p[0].y.min(p[1].y), p[0].y.max(p[1].y));
                    (lo_x - 1e-6..=hi_x + 1e-6).contains(&c.x) && (lo_y - 1e-6..=hi_y + 1e-6).contains(&c.y)
                }),
                "{direction:?} {:?}",
                label.edge
            );
        }
    }
}

#[test]
fn loops_use_a_side_across_the_flow() {
    let g = graph(&[(80.0, 40.0); 3], &[(0, 1), (1, 1), (1, 2)]);
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        let node = r.scene.nodes[1].outline;
        let side = if direction.horizontal() { Side::Top } else { Side::Right };
        let loop_route = &r.scene.edges[1];
        for p in [loop_route.points[0], *loop_route.points.last().unwrap()] {
            let q = side.point(node, 0.5);
            assert!(
                if direction.horizontal() {
                    (p.y - q.y).abs() < 1e-6
                } else {
                    (p.x - q.x).abs() < 1e-6
                },
                "{direction:?}"
            );
        }
        assert_eq!(r.metrics.crossings, 0, "{direction:?}");
    }
}

#[test]
fn a_loop_in_an_open_group_turns_inside_its_box() {
    in_modes(|| {
        // Fuzz seed 1656, shrunk: a flat member of an open group (padding 20)
        // with a loop whose arrowhead makes its stubs reach beyond the padding;
        // its neighbour has two loops, one labeled.
        let mut g = graph(&[(60.0, 30.0), (68.6, 5.4)], &[(0, 0), (1, 1), (0, 1), (0, 0)]);
        for (i, e) in g.edges.iter_mut().enumerate() {
            e.target_marker = Marker::default();
            if i == 1 {
                e.target_marker = Marker {
                    length: 4.9,
                    width: 10.6,
                    stacks: false,
                };
            }
        }
        g.edges[0].label = Some(Size::new(52.6, 9.4));
        g.semantic.edges[0].label = Some("label".into());
        g.add_group(Group::new(0), GroupMeasurement::new(0));
        g.semantic.nodes[1].parent = Some(GroupId(0));
        let r = solve(&g, Direction::Right);
        let group = r.scene.groups[0].bounds;
        assert!(r.scene.edges[1].points.iter().all(|&p| group.contains(p)));
    });
}

#[test]
fn a_label_beside_a_dock_clears_the_longer_stubs_of_its_side() {
    in_modes(|| {
        // Fuzz seed 2246, shrunk: edges from an open group to its member, one
        // labeled without an arrowhead beside the member's dock, the others
        // with arrowheads longer than two clearances.
        let mut g = graph(&[(60.0, 30.0)], &[]);
        g.add_group(Group::new(0), GroupMeasurement::new(0));
        g.semantic.nodes[0].parent = Some(GroupId(0));
        for (i, length) in [(0, 0.0), (1, 4.9), (2, 14.9), (3, 14.4)] {
            let mut m = EdgeMeasurement::new(i);
            m.target_marker = Marker {
                length,
                width: 10.0,
                stacks: false,
            };
            let mut e = Edge::new(i, Endpoint::Group(GroupId(0)), Endpoint::Node(NodeId(0)));
            if i == 0 {
                m.label = Some(Size::new(112.8, 21.3));
                e.label = Some("label".into());
            }
            g.add_edge(e, m);
        }
        for direction in DIRECTIONS {
            solve(&g, direction);
        }
    });
}

#[test]
fn a_loop_label_clears_both_of_its_stubs() {
    // Seeds with a labeled self-loop whose label, placed beside its source
    // dock by the source marker's length (none), would cover its target
    // stub: the target end docks on the same side with an arrowhead
    // (`blocked-terminal`).
    for seed in [346, 433, 491, 542, 553, 654, 779, 911, 928, 952, 967, 980] {
        let g = random_multigraph(seed, 20, true);
        for direction in DIRECTIONS {
            let options = LayoutOptions {
                direction,
                ..Default::default()
            };
            let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("seed {seed} {direction:?}: {e}"));
            validate::scene(&g, &options, &r.scene).unwrap();
        }
    }
}

#[test]
fn a_long_labeled_branch_keeps_its_side() {
    // Mermaid's 8292 case: A -> B{Decision}; B -Yes-> C; B -No-> D;
    // D -> E{Again?}; E -Yes-> C; E -No-> F. The long "Yes" branch must pass
    // beside the D/E column on the side of C, not cross E -> F.
    let mut g = graph(
        &[(80.0, 40.0), (100.0, 100.0), (80.0, 40.0), (80.0, 40.0), (100.0, 100.0), (80.0, 40.0)],
        &[(0, 1), (1, 2), (1, 3), (3, 4), (4, 2), (4, 5)],
    );
    for i in [1, 2, 4, 5] {
        g.edges[i].label = Some(Size::new(30.0, 20.0));
    }
    assert_eq!(solve(&g, Direction::Down).metrics.crossings, 0);
}

#[test]
fn repairs_revise_loops_inside_open_groups() {
    in_modes(|| {
        // Fuzz seed 7: two loops on a flat node in an open group (0 -> 2 leaves
        // it). One loop's stub crossed the other's arrowhead; the validator names
        // the open group as the edge's scope, and the repair rotated terminals
        // under that key, which docking (keyed by the layout scope) never read.
        let mut g = graph(&[(60.0, 30.0), (87.787283, 3.011695), (60.0, 30.0)], &[]);
        g.nodes[1].shape = Shape::HorizontalCylinder { depth: 0.37539594 };
        let mut group = Group::new(100);
        group.direction = Some(Direction::Left);
        let mut m = GroupMeasurement::new(100);
        m.title = Some(Size::new(109.66352, 7.506375));
        m.padding = Insets::uniform(26.06484);
        g.add_group(group, m);
        g.semantic.nodes[0].parent = Some(GroupId(100));
        g.semantic.nodes[1].parent = Some(GroupId(100));
        let mut arrow = EdgeMeasurement::new(1);
        arrow.target_marker = Marker {
            length: 10.119075,
            width: 6.429084,
            stacks: false,
        };
        let (x, y, out) = (Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(2)));
        g.add_edge(Edge::new(1, x, x), arrow);
        g.add_edge(Edge::new(4, y, out), EdgeMeasurement::new(4));
        g.add_edge(Edge::new(7, x, x), EdgeMeasurement::new(7));
        lays_out(&g, &LayoutOptions::default());
    });
}

/// Groups 100 ⊃ 101 ⊃ node 0, with `0 -> 1` leaving both (so both are open).
fn nested_open_groups(title: Option<Size>) -> MeasuredGraph {
    let mut g = graph(&[(60.0, 30.0); 2], &[(0, 1)]);
    for (id, parent) in [(100, None), (101, Some(GroupId(100)))] {
        let mut group = Group::new(id);
        group.parent = parent;
        let mut m = GroupMeasurement::new(id);
        m.title = title;
        g.add_group(group, m);
    }
    g.semantic.nodes[0].parent = Some(GroupId(101));
    g
}

#[test]
fn loop_labels_in_nested_open_groups_stay_inside_every_box() {
    in_modes(|| {
        // Mermaid: subgraph A { subgraph B { X } }; X --> Y; X -->|retry| X.
        // Both boxes grew over the loop's label by the label alone (not its
        // reach beyond the dock, nor the loop's turn beyond it), on both sides,
        // and each box grew by its own padding: B's border met A's and the loop
        // could not turn inside B ("Group B escapes A", or a blocked terminal).
        for title in [None, Some(Size::new(20.0, 24.0))] {
            let mut g = nested_open_groups(title);
            let mut m = EdgeMeasurement::new(1);
            m.label = Some(Size::new(62.60125, 22.85581));
            m.target_marker = Marker {
                length: 10.0,
                width: 8.0,
                stacks: false,
            };
            let x = Endpoint::Node(NodeId(0));
            g.add_edge(Edge::new(1, x, x), m);
            for direction in DIRECTIONS {
                let options = LayoutOptions {
                    direction,
                    ..Default::default()
                };
                let r = lays_out(&g, &options);
                let bounds = |id: u32| r.scene.groups.iter().find(|b| b.id == GroupId(id)).unwrap().bounds;
                let outer = bounds(100).inset(Insets::uniform(20.0));
                assert!(outer.contains_rect(bounds(101)), "{direction:?}");
            }
        }
    });
}

#[test]
fn wide_loop_labels_stay_inside_their_open_group() {
    in_modes(|| {
        // Fuzz seeds 149, 1058, 1505: in a horizontal flow a loop's label sits
        // above its node, centered on the departure's port line; wider than the
        // node, it stuck out of the open box, which hugs its members along the
        // flow.
        for width in [90.0, 140.0] {
            let mut g = nested_open_groups(Some(Size::new(20.0, 24.0)));
            let mut m = EdgeMeasurement::new(1);
            m.label = Some(Size::new(width, 24.0));
            let x = Endpoint::Node(NodeId(0));
            g.add_edge(Edge::new(1, x, x), m);
            for direction in DIRECTIONS {
                let options = LayoutOptions {
                    direction,
                    ..Default::default()
                };
                lays_out(&g, &options);
            }
        }
    });
}

#[test]
fn a_label_on_an_edge_to_a_descendant_stays_out_of_the_groups_between() {
    in_modes(|| {
        // Mermaid: subgraph A { subgraph B { X } }; A -->|starts| X. A is closed
        // (an edge into its own interior), B is open. The label sits beside the
        // segment's child end, X's dock, which lies inside B: "label overlaps
        // unrelated group B". It goes beyond B's box on the dock's line.
        for title in [None, Some(Size::new(20.0, 24.0))] {
            for size in [Size::new(57.708515, 7.05331), Size::new(60.0, 20.0)] {
                let mut g = nested_open_groups(title);
                g.semantic.edges.clear();
                g.edges.clear();
                let mut m = EdgeMeasurement::new(0);
                m.label = Some(size);
                g.add_edge(Edge::new(0, Endpoint::Group(GroupId(100)), Endpoint::Node(NodeId(0))), m);
                for direction in DIRECTIONS {
                    let options = LayoutOptions {
                        direction,
                        ..Default::default()
                    };
                    let r = lays_out(&g, &options);
                    let inner = r.scene.groups.iter().find(|b| b.id == GroupId(101)).unwrap();
                    assert!(!inner.bounds.overlaps(r.scene.labels[0].bounds), "{direction:?}");
                }
            }
        }
    });
}

#[test]
fn a_loop_label_clears_the_stubs_of_every_loop_on_its_side() {
    // Fuzz seed 175: two loops on a flat decision node in a left-to-right
    // flow, both on its top side; the labeled one's label sat beyond its own
    // arrowheads only, over the other loop's longer stub (blocked terminal,
    // and after the repairs moved it, route-marker).
    let mut g = graph(&[(60.0, 30.0), (92.264385, 28.316212)], &[(0, 1)]);
    g.nodes[1].shape = Shape::Diamond;
    let x = Endpoint::Node(NodeId(1));
    let marker = |length, width| Marker {
        length,
        width,
        stacks: false,
    };
    let mut m = EdgeMeasurement::new(1);
    m.source_marker = marker(14.276115, 7.557864);
    m.target_marker = marker(7.759905, 3.617988);
    g.add_edge(Edge::new(1, x, x), m);
    let mut m = EdgeMeasurement::new(2);
    m.label = Some(Size::new(148.75561, 39.776665));
    m.source_marker = marker(6.008685, 6.397812);
    m.target_marker = marker(9.74448, 1.98834);
    g.add_edge(Edge::new(2, x, x), m);
    for direction in DIRECTIONS {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        lays_out(&g, &options);
    }
}

#[test]
fn a_loop_label_beside_a_member_clears_its_open_group_title() {
    in_modes(|| {
        // Fuzz seed 1491: a labeled loop on the first member of a titled open
        // group. Its label, as tall as the node and centered on a port near the
        // node's top, reached up into the title band.
        let mut g = graph(&[(60.0, 30.0); 2], &[(0, 1)]);
        g.edges[0].target_marker = Marker::default();
        g.add_group(Group::new(102), {
            let mut m = GroupMeasurement::new(102);
            m.title = Some(Size::new(36.12629, 28.645125));
            m.padding = Insets::uniform(1.66856);
            m
        });
        g.semantic.nodes[0].parent = Some(GroupId(102));
        let mut m = EdgeMeasurement::new(9);
        m.label = Some(Size::new(35.39374, 29.997315));
        let x = Endpoint::Node(NodeId(0));
        g.add_edge(Edge::new(9, x, x), m);
        let options = LayoutOptions {
            node_spacing: 4.485135,
            rank_spacing: 2.259705,
            edge_clearance: 0.91415849,
            ..Default::default()
        };
        lays_out(&g, &options);
    });
}

#[test]
fn loops_that_find_no_route_spilled_go_back_to_their_documented_side() {
    // Five loops on a small cylinder: spilling them to other sides left no
    // route; on the documented side they share its ports.
    let mut g = MeasuredGraph::default();
    let mut m = NodeMeasurement::new(0, 24.0, 93.0);
    m.shape = Shape::Cylinder { depth: 0.26 };
    g.add_node(Node::new(0), m);
    for i in 0..5 {
        let mut m = EdgeMeasurement::new(i);
        if i == 2 {
            m.label = Some(Size::new(38.0, 34.0));
        }
        g.add_edge(Edge::new(i, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(0))), m);
    }
    solve(&g, Direction::Left);
}

#[test]
fn a_loop_label_beside_its_node_may_lie_within_two_clearances_of_a_closed_group() {
    // A loop's 108 x 108 label beside its node reaches down to 12 (between
    // one and two clearances) above a closed group on the next rank. The
    // validator keeps labels one clearance from unrelated boxes; the
    // beside placement asked for two and moved the label to the shelf.
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(100), GroupMeasurement::new(100));
    g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 40.0));
    let mut member = Node::new(1);
    member.parent = Some(GroupId(100));
    g.add_node(member, NodeMeasurement::new(1, 40.0, 40.0));
    let n = Endpoint::Node(NodeId(0));
    let mut m = EdgeMeasurement::new(0);
    m.label = Some(Size::new(108.0, 108.0));
    g.add_edge(Edge::new(0, n, n), m);
    g.semantic.rank_constraints.push(RankConstraint {
        source: n,
        target: Endpoint::Group(GroupId(100)),
        min_span: 1,
        provenance: None,
    });
    let options = LayoutOptions {
        rank_spacing: 20.0,
        ..Default::default()
    };
    let r = lays_out(&g, &options);
    let c = options.edge_clearance;
    let label = r.scene.labels[0].bounds;
    let node = r.scene.nodes.iter().find(|x| x.id == NodeId(0)).unwrap().bounds;
    let group = r.scene.groups[0].bounds;
    // Beside the node's right side, not on the shelf below the scope.
    assert!(label.x > node.right() && label.y < node.bottom(), "{label:?}");
    assert!(label.x < group.right() && label.right() > group.x, "{label:?} {group:?}");
    let gap = group.y - label.bottom();
    assert!(gap >= c - 1e-6 && gap < 2.0 * c, "gap {gap}");
}

#[test]
fn a_label_beside_its_dock_keeps_clear_of_later_edges_labels() {
    // `FUZZ_EDIT` seed 1931, the edited graph: a label beside its node's
    // dock is checked against every label, also a later edge's label on its
    // label vertex, which would overlap it.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/labels");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/edit-1931.{ext}.json")).unwrap();
    let g: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let request = LayoutRequest {
        budget: WorkBudget {
            retry_relaxed: false,
            ..Default::default()
        },
        ..LayoutRequest::new(&g, &options)
    };
    let r = layout(request).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&g, &options, &r.scene).unwrap();
}

#[test]
fn a_label_does_not_move_across_its_neighbours_lines() {
    // Reduced from a corpus diagram: Monitoring's three labeled
    // connectors and Helm's six share one row of labels. A label moved
    // onto its dock's line across another connector's line takes its
    // connector across it twice: Monitoring's connectors to Accounting and
    // to Redis crossed each other twice. Laid out with each label move
    // weighed by the crossings it adds, no connector crosses another.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/labels");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/fan-across-labels.{ext}.json")).unwrap();
    let g: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&g, &options, &r.scene).unwrap();
    assert_eq!(r.metrics.crossings, 0, "{:?}", r.metrics);
}

#[test]
fn a_loop_label_on_the_shelf_stays_below_the_labels_on_label_vertices() {
    // `FUZZ_BASE` seed 526, shrunk: a loop's label with no room beside its
    // node goes to the shelf below the scope, which started below the items
    // only; a label vertex's label in the last layer reached past them, and
    // the two labels overlapped (a release build returns that scene; a
    // debug build's own validation takes another alignment).
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/labels");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/fuzz-526-base.{ext}.json")).unwrap();
    let g: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let request = LayoutRequest {
        budget: WorkBudget {
            retry_relaxed: false,
            ..Default::default()
        },
        ..LayoutRequest::new(&g, &options)
    };
    let r = layout(request).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&g, &options, &r.scene).unwrap();
}

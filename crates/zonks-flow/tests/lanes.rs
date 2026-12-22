//! Lane mode (`LayoutOptions::lanes`): top-level groups as contiguous bands.
use zonks_flow::*;

const DIRECTIONS: [Direction; 4] = [Direction::Down, Direction::Up, Direction::Right, Direction::Left];

/// Lanes `0..lanes` (group ids 100 + k) with a title; nodes `(id, lane)`.
fn lanes(count: u32, nodes: &[(u32, u32)], title: bool) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for k in 0..count {
        let mut m = GroupMeasurement::new(100 + k);
        m.padding = Insets::uniform(16.0);
        if title {
            m.title = Some(Size::new(60.0, 20.0));
        }
        g.add_group(Group::new(100 + k), m);
    }
    for &(id, lane) in nodes {
        let mut n = Node::new(id);
        n.parent = Some(GroupId(100 + lane));
        g.add_node(n, NodeMeasurement::new(id, 80.0, 40.0));
    }
    g
}

fn edge(g: &mut MeasuredGraph, id: u32, a: u32, b: u32, label: bool) {
    let e = Edge::new(id, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b)));
    let mut m = EdgeMeasurement::new(id);
    m.target_marker = Marker {
        length: 10.0,
        width: 10.0,
        stacks: false,
    };
    if label {
        m.label = Some(Size::new(40.0, 16.0));
    }
    g.add_edge(e, m);
}

fn options(direction: Direction) -> LayoutOptions {
    LayoutOptions {
        direction,
        lanes: true,
        ..Default::default()
    }
}

/// Lays out and validates; returns each lane's box in lane order.
fn check(g: &MeasuredGraph, options: &LayoutOptions) -> Vec<Rect> {
    let result = layout(LayoutRequest::new(g, options)).unwrap();
    validate::scene(g, options, &result.scene).unwrap();
    g.semantic
        .groups
        .iter()
        .filter(|l| l.parent.is_none())
        .map(|l| result.scene.groups.iter().find(|s| s.id == l.id).unwrap().bounds)
        .collect()
}

#[test]
fn a_chain_across_three_lanes_keeps_them_in_order() {
    for direction in DIRECTIONS {
        let mut g = lanes(3, &[(0, 0), (1, 0), (2, 1), (3, 1), (4, 2), (5, 2)], true);
        for (k, (a, b)) in [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)].into_iter().enumerate() {
            edge(&mut g, k as u32, a, b, k == 2);
        }
        let boxes = check(&g, &options(direction));
        for pair in boxes.windows(2) {
            if direction.horizontal() {
                assert!((pair[0].bottom() - pair[1].y).abs() < 1e-6, "{direction:?}");
            } else {
                assert!((pair[0].right() - pair[1].x).abs() < 1e-6, "{direction:?}");
            }
        }
    }
}

#[test]
fn lanes_go_back_and_forth_and_may_be_empty() {
    for direction in DIRECTIONS {
        // A request and its response between lanes, a cycle, an empty lane
        // in the middle and a lane without links.
        let mut g = lanes(4, &[(0, 0), (1, 2), (2, 0), (3, 2), (4, 3)], true);
        edge(&mut g, 0, 0, 1, true);
        edge(&mut g, 1, 1, 2, false);
        edge(&mut g, 2, 2, 3, false);
        edge(&mut g, 3, 3, 0, true);
        check(&g, &options(direction));
    }
}

#[test]
fn nested_groups_stay_inside_their_lane() {
    for direction in DIRECTIONS {
        let mut g = lanes(2, &[(0, 0), (2, 1)], false);
        let mut inner = Group::new(50);
        inner.parent = Some(GroupId(100));
        let mut m = GroupMeasurement::new(50);
        m.title = Some(Size::new(40.0, 16.0));
        g.add_group(inner, m);
        let mut n = Node::new(1);
        n.parent = Some(GroupId(50));
        g.add_node(n, NodeMeasurement::new(1, 80.0, 40.0));
        edge(&mut g, 0, 0, 1, false);
        edge(&mut g, 1, 1, 2, false);
        edge(&mut g, 2, 2, 0, false);
        check(&g, &options(direction));
    }
}

/// A labeled loop wider than its node, beside a lane title (lane fuzz seeds
/// 209 and 255): the label keeps clear of the title without the lane growing
/// across over its neighbour; the title strip of a horizontal flow moves
/// along the flow instead.
#[test]
fn a_wide_loop_label_keeps_clear_of_the_lane_title() {
    for direction in DIRECTIONS {
        for nested in [false, true] {
            let mut g = lanes(2, &[(0, 1)], true);
            if nested {
                let mut inner = Group::new(50);
                inner.parent = Some(GroupId(101));
                g.add_group(inner, GroupMeasurement::new(50));
                g.semantic.nodes[0].parent = Some(GroupId(50));
            }
            let e = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(0)));
            let mut m = EdgeMeasurement::new(0);
            m.label = Some(Size::new(134.0, 21.0));
            g.add_edge(e, m);
            let boxes = check(&g, &options(direction));
            if direction.horizontal() {
                assert!((boxes[0].bottom() - boxes[1].y).abs() < 1e-6, "{direction:?}");
            } else {
                assert!((boxes[0].right() - boxes[1].x).abs() < 1e-6, "{direction:?}");
            }
        }
    }
}

#[test]
fn lanes_without_members_lay_out() {
    for direction in DIRECTIONS {
        for count in [1, 3] {
            for title in [true, false] {
                let g = lanes(count, &[], title);
                let boxes = check(&g, &options(direction));
                assert_eq!(boxes.len(), count as usize);
                for b in &boxes {
                    assert!(b.width > 0.0 && b.height > 0.0, "{direction:?} {b:?}");
                }
            }
        }
    }
}

#[test]
fn lane_mode_rejects_loose_nodes_and_edges_to_lanes() {
    let mut g = lanes(1, &[(0, 0)], false);
    g.add_node(Node::new(1), NodeMeasurement::new(1, 80.0, 40.0));
    let error = layout(LayoutRequest::new(&g, &options(Direction::Down))).unwrap_err();
    assert!(matches!(error, LayoutError::InvalidInput(_)), "{error:?}");
    let mut g = lanes(2, &[(0, 0)], false);
    let e = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Group(GroupId(101)));
    g.add_edge(e, EdgeMeasurement::new(0));
    let error = layout(LayoutRequest::new(&g, &options(Direction::Down))).unwrap_err();
    assert!(matches!(error, LayoutError::InvalidInput(_)), "{error:?}");
}

/// Lane edit fuzz seed 472, shrunk: in a horizontal flow a labeled loop
/// sits beside the middle lane's title. The title is cleared along the
/// flow and the lanes keep their shared borders; growing that lane across
/// (up over its neighbour's border) would leave a connector into the
/// neighbour lane without a border (`open-group-crossing`).
#[test]
fn lane_edit_seed_472_lays_out() {
    let build = |edited: bool| {
        let mut g = MeasuredGraph::default();
        for k in 0..3 {
            let id = 30_000 + k;
            let mut m = GroupMeasurement::new(id);
            if k == 1 {
                m.title = Some(Size::new(109.72677, 23.826645999999997));
                m.padding = Insets::uniform(14.462040000000002);
            } else {
                m.padding = Insets::uniform(20.0);
            }
            g.add_group(Group::new(id), m);
        }
        let width0 = if edited { 70.0 } else { 60.0 };
        for (id, lane, size) in [
            (0, 2, (width0, 30.0)),
            (1, 1, (111.65872599999999, 80.783193)),
            (2, 1, (60.0, 30.0)),
            (3, 0, (60.0, 30.0)),
            (4, 1, (60.0, 30.0)),
        ] {
            let mut n = Node::new(id);
            n.parent = Some(GroupId(30_000 + lane));
            let mut m = NodeMeasurement::new(id, size.0, size.1);
            if id == 1 {
                m.margins = Insets::uniform(0.00863);
            }
            g.add_node(n, m);
        }
        let mut edges = vec![(1, 3, 0), (5, 2, 3), (7, 1, 1), (8, 0, 3), (9, 2, 2), (10, 2, 2), (11, 2, 0), (12, 4, 1)];
        if edited {
            edges.retain(|e| e.0 != 10);
            edges.push((10_000, 0, 4));
        }
        for (id, a, b) in edges {
            let mut m = EdgeMeasurement::new(id);
            let mut e = Edge::new(id, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b)));
            if id == 7 {
                e.label = Some("label".into());
                m.label = Some(Size::new(80.36752, 29.142335));
            }
            g.add_edge(e, m);
        }
        g
    };
    let o = LayoutOptions {
        direction: Direction::Left,
        node_spacing: 2.7937650000000005,
        rank_spacing: 1.305655,
        edge_clearance: 0.46780149000000004,
        lanes: true,
        ..Default::default()
    };
    for edited in [false, true] {
        let g = build(edited);
        let result = layout(LayoutRequest::new(&g, &o)).unwrap();
        validate::scene(&g, &o, &result.scene).unwrap();
    }
}

/// Fuzz lane seed 1885 (shrunk): a thin trapezoid (4 wide, 116 high) takes
/// an arrow on its bottom from a wide cylinder below. A side that short has
/// almost no central part, and following the cylinder's dock a short step
/// (`docks::sides::align_facing`) must not carry the arrow past it: beyond
/// the bottom's outline the dock lies up the slanted side, beside another
/// connector's stub (`route-marker`).
#[test]
fn lane_seed_1885_keeps_an_arrow_on_a_thin_side() {
    let mut g = MeasuredGraph::default();
    for id in 30_000..30_003 {
        g.add_group(Group::new(id), GroupMeasurement::new(id));
    }
    let trapezoid = Shape::Polygon(vec![
        Point::new(0.2, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.8, 1.0),
        Point::new(0.0, 1.0),
    ]);
    for (id, lane, size, shape) in [
        (0, 2, (60.0, 30.0), Shape::Rectangle),
        (2, 0, (43.037158, 2.033872), Shape::Cylinder { depth: 0.01244167 }),
        (3, 2, (60.0, 30.0), Shape::Rectangle),
        (4, 1, (60.0, 30.0), Shape::Rectangle),
        (6, 0, (4.258426, 115.563561), trapezoid),
    ] {
        let mut n = Node::new(id);
        n.parent = Some(GroupId(30_000 + lane));
        let mut m = NodeMeasurement::new(id, size.0, size.1);
        m.shape = shape;
        if id == 2 {
            m.margins = Insets::uniform(8.80832);
        }
        g.add_node(n, m);
    }
    for (id, a, b, span) in [(2, 6, 3, 1), (4, 2, 6, 1), (7, 2, 4, 3), (8, 6, 0, 1)] {
        let mut e = Edge::new(id, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b)));
        e.min_span = span;
        let mut m = EdgeMeasurement::new(id);
        if id == 4 {
            m.target_marker = Marker {
                length: 14.31831,
                width: 3.774036,
                stacks: false,
            };
        }
        g.add_edge(e, m);
    }
    let o = LayoutOptions {
        direction: Direction::Up,
        node_spacing: 10.0,
        rank_spacing: 10.0,
        ..options(Direction::Up)
    };
    let result = layout(LayoutRequest::new(&g, &o)).unwrap();
    validate::scene(&g, &o, &result.scene).unwrap();
}

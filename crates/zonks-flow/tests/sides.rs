//! Requested port sides (`Edge::source_side`, `Edge::target_side`).
use zonks_flow::*;

const SIDES: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

fn node(i: u32) -> Endpoint {
    Endpoint::Node(NodeId(i))
}

fn graph(nodes: u32) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for i in 0..nodes {
        g.add_node(Node::new(i), NodeMeasurement::new(i, 80.0, 80.0));
    }
    g
}

fn edge(g: &mut MeasuredGraph, id: u32, a: u32, b: u32, sides: [Option<Side>; 2]) {
    let mut e = Edge::new(id, node(a), node(b));
    [e.source_side, e.target_side] = sides;
    let mut m = EdgeMeasurement::new(id);
    m.target_marker = Marker {
        length: 10.0,
        width: 10.0,
        stacks: false,
    };
    g.add_edge(e, m);
}

/// The side of `rect` a dock lies on.
fn side_of(rect: Rect, p: Point) -> Side {
    let c = rect.center();
    let (dx, dy) = ((p.x - c.x) / rect.width, (p.y - c.y) / rect.height);
    if dx.abs() >= dy.abs() {
        if dx > 0.0 { Side::Right } else { Side::Left }
    } else if dy > 0.0 {
        Side::Bottom
    } else {
        Side::Top
    }
}

fn check(g: &MeasuredGraph, options: &LayoutOptions) -> LayoutScene {
    let result = layout(LayoutRequest::new(g, options)).unwrap();
    validate::scene(g, options, &result.scene).unwrap();
    for e in &g.semantic.edges {
        let route = result.scene.edges.iter().find(|r| r.id == e.id).unwrap();
        for (source, end) in [(true, e.source), (false, e.target)] {
            let (Some(side), Endpoint::Node(id)) = (e.requested_side(source), end) else {
                continue;
            };
            let n = result.scene.nodes.iter().find(|n| n.id == id).unwrap();
            let p = if source { route.points[0] } else { *route.points.last().unwrap() };
            assert_eq!(side_of(n.outline, p), side, "{:?} {source}", e.id);
        }
    }
    result.scene
}

#[test]
fn every_side_pair_docks_as_requested() {
    for direction in [Direction::Right, Direction::Down] {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        for a in SIDES {
            for b in SIDES {
                let mut g = graph(2);
                edge(&mut g, 0, 0, 1, [Some(a), Some(b)]);
                check(&g, &options);
            }
        }
    }
}

#[test]
fn requested_sides_mix_with_free_ends_and_crowded_sides() {
    let options = LayoutOptions {
        direction: Direction::Right,
        ..Default::default()
    };
    let mut g = graph(6);
    // A hub with every neighbour on one requested side, and free edges.
    for (i, side) in [(1, Side::Top), (2, Side::Top), (3, Side::Bottom), (4, Side::Left)] {
        edge(&mut g, i, 0, i, [Some(side), None]);
    }
    edge(&mut g, 5, 5, 0, [None, Some(Side::Right)]);
    edge(&mut g, 6, 1, 2, [None, None]);
    check(&g, &options);
}

#[test]
fn requested_sides_inside_groups() {
    let options = LayoutOptions {
        direction: Direction::Right,
        ..Default::default()
    };
    let mut g = graph(3);
    let mut group = Group::new(10);
    group.label = "G".into();
    let mut m = GroupMeasurement::new(10);
    m.title = Some(Size::new(40.0, 20.0));
    g.add_group(group, m);
    g.semantic.nodes[1].parent = Some(GroupId(10));
    g.semantic.nodes[2].parent = Some(GroupId(10));
    edge(&mut g, 0, 0, 1, [Some(Side::Bottom), Some(Side::Top)]);
    edge(&mut g, 1, 1, 2, [Some(Side::Right), Some(Side::Left)]);
    edge(&mut g, 2, 2, 0, [Some(Side::Bottom), Some(Side::Bottom)]);
    // Nested, and in a lane, where the linked group is open.
    for lanes in [false, true] {
        let g = if lanes { in_lane(&g) } else { g.clone() };
        let options = LayoutOptions { lanes, ..options.clone() };
        check(&g, &options);
    }
}

#[test]
fn requested_sides_need_node_ends_and_no_loop() {
    let options = LayoutOptions::default();
    let mut g = graph(1);
    edge(&mut g, 0, 0, 0, [Some(Side::Top), None]);
    assert!(matches!(layout(LayoutRequest::new(&g, &options)), Err(LayoutError::InvalidInput(_))));
    let mut g = graph(1);
    g.add_group(Group::new(10), GroupMeasurement::new(10));
    g.semantic.nodes[0].parent = Some(GroupId(10));
    let mut e = Edge::new(0, Endpoint::Group(GroupId(10)), node(0));
    e.source_side = Some(Side::Left);
    g.add_edge(e, EdgeMeasurement::new(0));
    assert!(matches!(layout(LayoutRequest::new(&g, &options)), Err(LayoutError::InvalidInput(_))));
}

/// A junction (Mermaid's architecture diagrams): a point-like node whose
/// edges meet at its center, ports on one side merged, flat edges to the
/// nodes above and below it.
#[test]
fn point_like_junctions_merge_their_ports() {
    let options = LayoutOptions {
        direction: Direction::Right,
        ..Default::default()
    };
    let mut g = graph(6);
    g.nodes[0].size = Size::new(1.0, 1.0);
    let s = Some;
    edge(&mut g, 0, 1, 0, [s(Side::Right), s(Side::Left)]);
    edge(&mut g, 1, 2, 0, [s(Side::Right), s(Side::Left)]);
    edge(&mut g, 2, 0, 3, [s(Side::Right), s(Side::Left)]);
    edge(&mut g, 3, 0, 4, [s(Side::Bottom), s(Side::Top)]);
    edge(&mut g, 4, 5, 0, [s(Side::Bottom), s(Side::Top)]);
    for (a, b) in [(5, 0), (0, 4)] {
        g.semantic.same_rank_constraints.push(SameRankConstraint {
            first: node(a),
            second: node(b),
            provenance: None,
        });
        g.semantic.order_constraints.push(OrderConstraint {
            before: node(a),
            after: node(b),
            provenance: None,
        });
    }
    let scene = check(&g, &options);
    let junction = scene.nodes.iter().find(|n| n.id == NodeId(0)).unwrap();
    let center = junction.outline.center();
    for route in &scene.edges {
        let ends = [route.points[0], *route.points.last().unwrap()];
        assert!(ends.iter().any(|p| p.distance(center) <= 1.0), "{:?} misses the junction", route.id);
    }
}

#[test]
fn the_validator_checks_requested_sides() {
    let options = LayoutOptions {
        direction: Direction::Right,
        ..Default::default()
    };
    let mut g = graph(2);
    edge(&mut g, 0, 0, 1, [None, None]);
    let result = layout(LayoutRequest::new(&g, &options)).unwrap();
    g.semantic.edges[0].source_side = Some(Side::Top);
    assert!(matches!(
        validate::scene(&g, &options, &result.scene),
        Err(LayoutError::InvalidGeometry(_))
    ));
}

/// Requested-sides seed 4713, shrunk (jdi #30): two connectors between a
/// same-rank pair at `node_spacing` 10 meet across the node gap, one on the
/// upper node's padded bottom (its stub a margin longer), the other on the
/// diamond's top below; their stubs part instead of overlapping
/// (`shared-track`; their lines differed in the last bits, so the two ends
/// sorted out of place order and were never paired).
#[test]
fn facing_stubs_of_different_connectors_part_across_a_node_gap() {
    let g: MeasuredGraph = serde_json::from_str(include_str!("fixtures/sides/facing-stubs.graph.json")).unwrap();
    let o: LayoutOptions = serde_json::from_str(include_str!("fixtures/sides/facing-stubs.options.json")).unwrap();
    let r = layout(LayoutRequest::new(&g, &o)).unwrap();
    validate::scene(&g, &o, &r.scene).unwrap();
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

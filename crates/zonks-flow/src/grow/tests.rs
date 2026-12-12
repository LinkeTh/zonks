use super::*;

const C: f64 = 8.0;

/// Nodes of the given sizes and shapes, and unmarked connectors.
fn graph(nodes: &[(f64, f64, Shape)], edges: &[(u32, u32)]) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for (i, (w, h, shape)) in nodes.iter().enumerate() {
        let mut m = NodeMeasurement::new(i as u32, *w, *h);
        m.shape = shape.clone();
        g.add_node(Node::new(i as u32), m);
    }
    for (i, &(s, t)) in edges.iter().enumerate() {
        g.add_edge(
            Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
            EdgeMeasurement::new(i as u32),
        );
    }
    g
}

fn options(direction: Direction) -> LayoutOptions {
    let options = LayoutOptions {
        direction,
        ..LayoutOptions::default()
    };
    assert_eq!(options.edge_clearance, C);
    options
}

fn grow(g: &MeasuredGraph, options: &LayoutOptions) -> Option<MeasuredGraph> {
    let h = Hierarchy::build(g, options).unwrap();
    grown(g, &h, options)
}

fn size(g: &MeasuredGraph, id: u32) -> (f64, f64) {
    let s = g.node(NodeId(id)).size;
    (s.width, s.height)
}

fn assert_near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

/// The tight length of `ends` unmarked ends: packed a quarter clearance
/// apart (`docks::pitch`) over 0.9 of the side.
fn tight(ends: usize) -> f64 {
    (ends - 1) as f64 * (C / 4.0) / 0.9
}

#[test]
fn parallel_connectors_grow_their_nodes_across_the_flow() {
    let edges = vec![(0, 1); 20];
    let g = graph(&[(40.0, 30.0, Shape::Rectangle), (40.0, 30.0, Shape::Rectangle)], &edges);
    let down = grow(&g, &options(Direction::Down)).expect("20 ends do not fit 40 units");
    for id in 0..2 {
        let (w, h) = size(&down, id);
        assert_near(w, tight(20));
        assert_eq!(h, 30.0);
    }
    // Left to right the ends lie on the left and right sides.
    let right = grow(&g, &options(Direction::Right)).unwrap();
    for id in 0..2 {
        let (w, h) = size(&right, id);
        assert_eq!(w, 40.0);
        assert_near(h, tight(20));
    }
}

#[test]
fn sides_are_predicted_for_loops_feedback_and_requested_ends() {
    // Loops leave and return across the flow (right in a vertical flow):
    // both ends of each on that side, half a clearance apart (a loop keeps
    // the full pitch).
    let g = graph(&[(40.0, 30.0, Shape::Rectangle)], &[(0, 0); 6]);
    let (w, h) = size(&grow(&g, &options(Direction::Down)).unwrap(), 0);
    assert_eq!(w, 40.0);
    assert_near(h, 11.0 * (C / 2.0) / 0.9);
    // Feedback connectors (a cycle) leave the incoming side and enter the
    // outgoing one: a second chain node's 20 back edges and one forward
    // edge put 21 ends on each node's flow side.
    let mut edges = vec![(0, 1)];
    edges.extend([(1, 0); 20]);
    let g = graph(&[(40.0, 30.0, Shape::Rectangle), (40.0, 30.0, Shape::Rectangle)], &edges);
    let down = grow(&g, &options(Direction::Down)).unwrap();
    for id in 0..2 {
        assert_near(size(&down, id).0, tight(21));
    }
    // A requested side keeps the uncrowded spacing (half the marker plus a
    // clearance over 0.7); the other ends stay within their 40 units.
    let mut g = graph(&[(40.0, 30.0, Shape::Rectangle), (40.0, 30.0, Shape::Rectangle)], &[(0, 1); 6]);
    for e in &mut g.semantic.edges {
        e.source_side = Some(Side::Left);
    }
    let requested = grow(&g, &options(Direction::Down)).unwrap();
    assert_eq!(size(&requested, 0).0, 40.0);
    assert_near(size(&requested, 0).1, 5.0 * C / 0.7);
    assert_eq!(size(&requested, 1), (40.0, 30.0));
}

#[test]
fn a_shortfall_below_one_pitch_keeps_the_size() {
    // 21 ends need 44.4 units: a 43-wide side is short by less than a
    // pitch (a quarter clearance), a 42-wide one by more.
    let edges = vec![(0, 1); 21];
    let options = options(Direction::Down);
    let short = graph(&[(43.0, 30.0, Shape::Rectangle), (100.0, 30.0, Shape::Rectangle)], &edges);
    assert!(grow(&short, &options).is_none());
    let shorter = graph(&[(42.0, 30.0, Shape::Rectangle), (100.0, 30.0, Shape::Rectangle)], &edges);
    let grown = grow(&shorter, &options).unwrap();
    assert_near(size(&grown, 0).0, tight(21));
    assert_eq!(size(&grown, 1), (100.0, 30.0));
}

#[test]
fn circles_grow_in_both_axes_and_ellipses_in_one() {
    let edges = vec![(0, 1); 20];
    let options = options(Direction::Down);
    let circle = graph(&[(30.0, 30.0, Shape::Ellipse), (100.0, 30.0, Shape::Rectangle)], &edges);
    let (w, h) = size(&grow(&circle, &options).unwrap(), 0);
    assert_near(w, tight(20));
    assert_eq!(w, h);
    let ellipse = graph(&[(40.0, 30.0, Shape::Ellipse), (100.0, 30.0, Shape::Rectangle)], &edges);
    let (w, h) = size(&grow(&ellipse, &options).unwrap(), 0);
    assert_near(w, tight(20));
    assert_eq!(h, 30.0);
}

#[test]
fn point_like_junctions_keep_their_size_and_merge() {
    // Twenty arrivals at an 8x8 junction: it stays, its ends merge.
    let mut nodes = vec![(80.0, 40.0, Shape::Rectangle); 20];
    nodes.push((C, C, Shape::Ellipse));
    let edges: Vec<_> = (0..20).map(|i| (i, 20)).collect();
    let g = graph(&nodes, &edges);
    assert!(grow(&g, &options(Direction::Down)).is_none());
}

#[test]
fn grid_placement_grows_all_but_fixed_sizes() {
    let mut g = graph(&[(40.0, 30.0, Shape::Rectangle), (40.0, 30.0, Shape::Rectangle)], &[(0, 1); 20]);
    let options = LayoutOptions {
        placement: Placement::Grid,
        ..LayoutOptions::default()
    };
    assert!(grow(&g, &options).is_some());
    // Architecture diagrams measure their nodes so.
    for n in &mut g.nodes {
        n.fixed_size = true;
    }
    assert!(grow(&g, &options).is_none());
}

/// Sets every connector's target marker to `width`, stacking or not.
fn marked(mut g: MeasuredGraph, width: f64, stacks: bool) -> MeasuredGraph {
    for e in &mut g.edges {
        e.target_marker = Marker { length: 10.0, width, stacks };
    }
    g
}

#[test]
fn loops_take_the_full_pitch_between_their_own_ends() {
    // 20 loops with a 14-wide marker that does not stack on a 55-wide
    // circle: 39 gaps of half the marker.
    let g = marked(graph(&[(55.0, 55.0, Shape::Ellipse)], &[(0, 0); 20]), 14.0, false);
    let (w, h) = size(&grow(&g, &options(Direction::Down)).unwrap(), 0);
    assert_near(h, 39.0 * 7.0 / 0.9);
    assert_eq!(w, h);
    // Stacking arrowheads take the full pitch on a loop too.
    let g = marked(graph(&[(55.0, 55.0, Shape::Ellipse)], &[(0, 0); 20]), 14.0, true);
    let (w, h) = size(&grow(&g, &options(Direction::Down)).unwrap(), 0);
    assert_near(h, 39.0 * 7.0 / 0.9);
    assert_eq!(w, h);
}

#[test]
fn markers_that_do_not_stack_keep_their_pitch() {
    // 20 parallel connectors with a 14-wide arrowhead: a stacking one packs
    // (tight), a hollow one keeps a line out of its neighbour (half its
    // width); both ends of a connector take its wider marker.
    let edges = vec![(0, 1); 20];
    let plain = graph(&[(40.0, 30.0, Shape::Rectangle), (40.0, 30.0, Shape::Rectangle)], &edges);
    let stacked = grow(&marked(plain.clone(), 14.0, true), &options(Direction::Down)).unwrap();
    let hollow = grow(&marked(plain, 14.0, false), &options(Direction::Down)).unwrap();
    for id in 0..2 {
        assert_near(size(&stacked, id).0, tight(20));
        assert_near(size(&hollow, id).0, 19.0 * 7.0 / 0.9);
    }
}

#[test]
fn a_requested_side_grows_only_for_a_shortfall_of_its_own_pitch() {
    // Requested ends need a clearance plus half the marker (8 here) each:
    // 5 ends need 57.1 units, so a 52-wide side is short by less than a
    // pitch and a 48-wide one by more.
    let edges = vec![(0, 1); 6];
    for (height, grows) in [(52.0, false), (48.0, true)] {
        let mut g = graph(&[(40.0, height, Shape::Rectangle), (100.0, 30.0, Shape::Rectangle)], &edges);
        for e in &mut g.semantic.edges {
            e.source_side = Some(Side::Left);
        }
        let grown = grow(&g, &options(Direction::Down));
        assert_eq!(grown.is_some(), grows, "{height}");
    }
}

#[test]
fn a_side_beside_an_occupied_one_keeps_beyond_the_diagonal() {
    // A diamond's bottom with the loops' right side occupied keeps to the
    // part left of the bottom-right diagonal (three quarters of it).
    let mut edges = vec![(0, 1); 30];
    let alone = graph(&[(60.0, 40.0, Shape::Diamond), (400.0, 30.0, Shape::Rectangle)], &edges);
    let width = size(&grow(&alone, &options(Direction::Down)).unwrap(), 0).0;
    assert_near(width, tight(30));
    edges.extend([(0, 0); 10]);
    let beside = graph(&[(60.0, 40.0, Shape::Diamond), (400.0, 30.0, Shape::Rectangle)], &edges);
    let width = size(&grow(&beside, &options(Direction::Down)).unwrap(), 0).0;
    assert_near(width, tight(30) / 0.75);
    // A rectangle's corner leaves its sides whole.
    let rect = graph(&[(60.0, 40.0, Shape::Rectangle), (400.0, 30.0, Shape::Rectangle)], &edges);
    assert_near(size(&grow(&rect, &options(Direction::Down)).unwrap(), 0).0, tight(30));
}

#[test]
fn fixed_sizes_stay_and_grown_graphs_do_not_grow_again() {
    let edges = vec![(0, 1); 20];
    let mut g = graph(&[(40.0, 30.0, Shape::Ellipse), (40.0, 30.0, Shape::Diamond)], &edges);
    g.nodes[0].fixed_size = true;
    let options = options(Direction::Down);
    let grown = grow(&g, &options).expect("the diamond grows");
    assert_eq!(size(&grown, 0), (40.0, 30.0));
    assert!(size(&grown, 1).0 > 40.0);
    assert!(grow(&grown, &options).is_none());
}
#[test]
fn a_hollow_end_keeps_its_side_at_the_full_pitch() {
    // 20 connectors with a stacking 14-wide head at the target and a
    // hollow 5-wide marker at the source: both sides take half the head
    // (7), as a mixed pair docks, not the packed gap.
    let mut g = marked(
        graph(&[(40.0, 30.0, Shape::Rectangle), (40.0, 30.0, Shape::Rectangle)], &[(0, 1); 20]),
        14.0,
        true,
    );
    for e in &mut g.edges {
        e.source_marker = Marker {
            length: 5.0,
            width: 5.0,
            stacks: false,
        };
    }
    let grown = grow(&g, &options(Direction::Down)).unwrap();
    for id in 0..2 {
        assert_near(size(&grown, id).0, 19.0 * 7.0 / 0.9);
    }
    // A side mixing one hollow connector into packed ones takes the
    // hollow marker's pitch for all of them.
    let mut g = marked(
        graph(&[(40.0, 30.0, Shape::Rectangle), (40.0, 30.0, Shape::Rectangle)], &[(0, 1); 30]),
        14.0,
        true,
    );
    g.edges[0].target_marker.stacks = false;
    let grown = grow(&g, &options(Direction::Down)).unwrap();
    assert_near(size(&grown, 1).0, 29.0 * 7.0 / 0.9);
}
#[test]
fn a_loop_takes_its_own_full_pitch_not_its_sides_widest() {
    // 20 flat connectors with stacking 14-wide heads leave node 0's right
    // side beside two unmarked loops: the loops' full pitch is half a
    // clearance (4), not half the side's widest head (7).
    let mut edges = vec![(0, 1); 20];
    edges.extend([(0, 0); 2]);
    let mut g = marked(
        graph(&[(40.0, 30.0, Shape::Rectangle), (40.0, 30.0, Shape::Rectangle)], &edges),
        14.0,
        true,
    );
    for e in g.edges.iter_mut().skip(20) {
        e.target_marker = Marker::default();
    }
    g.semantic.same_rank_constraints.push(SameRankConstraint {
        first: Endpoint::Node(NodeId(0)),
        second: Endpoint::Node(NodeId(1)),
        provenance: None,
    });
    g.semantic.order_constraints = vec![OrderConstraint {
        before: Endpoint::Node(NodeId(0)),
        after: Endpoint::Node(NodeId(1)),
        provenance: None,
    }];
    let grown = grow(&g, &options(Direction::Down)).unwrap();
    assert_near(size(&grown, 0).1, 23.0 * (C / 2.0) / 0.9);
    assert_near(size(&grown, 1).1, tight(20));
}

use super::{Grid, flatten};
use crate::spatial::touches;
use crate::{geometry::*, model::*};

fn node(id: u32, x: f64, y: f64) -> NodePlacement {
    let bounds = Rect::new(x, y, 40.0, 20.0);
    NodePlacement {
        id: NodeId(id),
        bounds,
        outline: bounds,
        rank: 0,
        order: 0,
    }
}

fn route(points: &[(f64, f64)]) -> EdgeRoute {
    EdgeRoute {
        id: EdgeId(0),
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        source_marker: None,
        target_marker: None,
    }
}

/// `a` (0..40 x 0..20) to `b` (200..240 x 100..120) by an H-V-H-V-H
/// stair, the extra Z inside a group whose left side it crosses.
fn stair(extra: Option<NodePlacement>) -> (MeasuredGraph, LayoutScene) {
    let mut graph = MeasuredGraph::default();
    graph.add_edge(
        Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
        EdgeMeasurement::new(0),
    );
    let mut scene = LayoutScene {
        nodes: [node(0, 0.0, 0.0), node(1, 200.0, 100.0)].into_iter().chain(extra).collect(),
        groups: vec![GroupPlacement {
            id: GroupId(0),
            bounds: Rect::new(150.0, 40.0, 120.0, 120.0),
            title: None,
            rank: 0,
            order: 0,
        }],
        edges: vec![route(&[
            (40.0, 10.0),
            (80.0, 10.0),
            (80.0, 90.0),
            (170.0, 90.0),
            (170.0, 110.0),
            (200.0, 110.0),
        ])],
        bounds: Rect::new(0.0, 0.0, 300.0, 200.0),
        ..LayoutScene::default()
    };
    scene.portals.push(PortalPlacement {
        id: PortalId(0),
        edge: EdgeId(0),
        group: GroupId(0),
        side: Side::Left,
        position: Point::new(150.0, 90.0),
    });
    (graph, scene)
}

#[test]
fn a_free_stair_slides_its_middle_run_and_portal() {
    let (graph, mut scene) = stair(None);
    flatten(&graph, 8.0, &mut scene);
    let points: Vec<(f64, f64)> = scene.edges[0].points.iter().map(|p| (p.x, p.y)).collect();
    // The middle run (and the portal on it) slides down onto the last run's line.
    assert_eq!(points, [(40.0, 10.0), (80.0, 10.0), (80.0, 110.0), (200.0, 110.0)]);
    assert_eq!(scene.portals[0].position, Point::new(150.0, 110.0));
}

#[test]
fn a_stair_keeps_its_bends_where_a_slide_would_cross_a_node() {
    // A node on the down-slid run's line and one on the up-slid one's.
    let (graph, mut scene) = stair(Some(node(2, 100.0, 100.0)));
    scene.nodes.push(node(3, 100.0, 0.0));
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
    assert_eq!(scene.portals[0].position, Point::new(150.0, 90.0));
}

/// `stair` with another connector (edge 1, `target`) along `points` whose
/// portal on the group's left side lies between the old and the slid place.
fn stair_with_peer(target: Endpoint, points: &[(f64, f64)]) -> (MeasuredGraph, LayoutScene) {
    let (mut graph, mut scene) = stair(None);
    graph.add_edge(Edge::new(1, Endpoint::Node(NodeId(1)), target), EdgeMeasurement::new(1));
    let mut other = route(points);
    other.id = EdgeId(1);
    scene.edges.push(other);
    scene.portals.push(PortalPlacement {
        id: PortalId(1),
        edge: EdgeId(1),
        group: GroupId(0),
        side: Side::Left,
        position: Point::new(150.0, 100.0),
    });
    (graph, scene)
}

#[test]
fn a_portal_passes_a_peer_whose_route_crossed_the_stair_twice() {
    // The peer's route leaves the swept area across both removed runs (the
    // new runs keep clear of it), so the pass removes two crossings.
    let (graph, mut scene) = stair_with_peer(Endpoint::Node(NodeId(0)), &[(190.0, 60.0), (190.0, 100.0), (120.0, 100.0), (120.0, 20.0)]);
    let crossings = |s: &LayoutScene| route_crossings(&s.edges[0].points, &s.edges[1].points);
    assert_eq!(crossings(&scene), 2);
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.portals[0].position, Point::new(150.0, 110.0));
    assert_eq!(scene.edges[0].points.len(), 4);
    assert_eq!(crossings(&scene), 0);
}

#[test]
fn a_portal_never_passes_the_end_of_a_link_to_its_group() {
    // The peer ends at the group's left side (its portal is its end).
    let (graph, mut scene) = stair_with_peer(Endpoint::Group(GroupId(0)), &[(120.0, 20.0), (120.0, 100.0), (150.0, 100.0)]);
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
    assert_eq!(scene.portals[0].position, Point::new(150.0, 90.0));
}

/// Whether route 0 keeps its stair where both routes also cross side
/// `side` of a group 1 at `bounds`, route 0 at `at.0`, the peer (along
/// `peer`) at `at.1`.
fn kept_with_another_side(peer: &[(f64, f64)], bounds: Rect, side: Side, at: [Point; 2]) -> bool {
    let (graph, mut scene) = stair_with_peer(Endpoint::Node(NodeId(0)), peer);
    scene.groups.push(GroupPlacement {
        id: GroupId(1),
        bounds,
        title: None,
        rank: 0,
        order: 0,
    });
    for (edge, position) in at.into_iter().enumerate() {
        scene.portals.push(PortalPlacement {
            id: PortalId(2 + edge as u32),
            edge: EdgeId(edge as u32),
            group: GroupId(1),
            side,
            position,
        });
    }
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    scene.edges[0].points == before
}

#[test]
fn a_portal_never_passes_a_peer_it_is_ordered_against_elsewhere() {
    // Both routes also cross group 1's bottom side, the peer left of the
    // stair there as it would lie above it on the left side after the pass
    // (their order agrees), but across the other axis: not taken.
    assert!(kept_with_another_side(
        &[(190.0, 60.0), (190.0, 100.0), (120.0, 100.0), (120.0, 70.0), (70.0, 70.0), (70.0, 20.0),],
        Rect::new(60.0, 0.0, 40.0, 60.0),
        Side::Bottom,
        [Point::new(80.0, 60.0), Point::new(70.0, 60.0)],
    ));
    // Group 1's right side (the same axis), the peer below the stair there
    // as it lies before the pass: their order would disagree.
    assert!(kept_with_another_side(
        &[(190.0, 60.0), (190.0, 100.0), (120.0, 100.0), (120.0, 70.0), (50.0, 70.0), (50.0, 20.0),],
        Rect::new(-10.0, -10.0, 70.0, 100.0),
        Side::Right,
        [Point::new(60.0, 10.0), Point::new(60.0, 70.0)],
    ));
}

#[test]
fn a_portal_passes_a_peer_where_their_order_agrees_elsewhere() {
    // As above, the peer above the stair on group 1's right side.
    assert!(!kept_with_another_side(
        &[(190.0, 60.0), (190.0, 100.0), (120.0, 100.0), (120.0, 70.0), (50.0, 70.0), (50.0, 0.0),],
        Rect::new(-10.0, -10.0, 70.0, 100.0),
        Side::Right,
        [Point::new(60.0, 10.0), Point::new(60.0, 0.0)],
    ));
}

#[test]
fn the_grid_finds_exactly_the_rectangles_a_query_touches() {
    let rects = vec![
        Rect::new(0.0, 0.0, 10.0, 10.0),
        Rect::new(500.0, 0.0, 0.0, 300.0),
        Rect::new(0.0, 290.0, 600.0, 0.0),
    ];
    let grid = Grid::new(rects.clone());
    for probe in [
        Rect::new(5.0, 5.0, 1.0, 1.0),
        Rect::new(490.0, 100.0, 20.0, 2.0),
        Rect::new(100.0, 280.0, 2.0, 20.0),
        Rect::new(200.0, 100.0, 50.0, 50.0),
        Rect::new(-50.0, -50.0, 10.0, 10.0),
    ] {
        let mut found = vec![];
        grid.any(probe, |i| {
            found.push(i);
            false
        });
        found.sort_unstable();
        found.dedup();
        let expected: Vec<usize> = (0..rects.len()).filter(|&i| touches(rects[i], probe)).collect();
        assert_eq!(found, expected, "{probe:?}");
    }
    assert!(!Grid::new(vec![]).any(Rect::new(0.0, 0.0, 1.0, 1.0), |_| true));
}

#[test]
fn a_stair_keeps_its_bends_where_a_slide_would_cross_another_route() {
    let (mut graph, mut scene) = stair(None);
    graph.add_edge(
        Edge::new(1, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(0))),
        EdgeMeasurement::new(1),
    );
    // Across the down-slid run's line (y = 110).
    let mut other = route(&[(120.0, 100.0), (120.0, 130.0)]);
    other.id = EdgeId(1);
    scene.edges.push(other);
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
}

#[test]
fn a_slide_may_cross_a_route_the_removed_runs_crossed_as_often() {
    let (mut graph, mut scene) = stair(None);
    graph.add_edge(
        Edge::new(1, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(0))),
        EdgeMeasurement::new(1),
    );
    // Across the slid run's old line (y = 90) and its new one (y = 110).
    let mut other = route(&[(120.0, 60.0), (120.0, 130.0)]);
    other.id = EdgeId(1);
    scene.edges.push(other);
    let crossings = |s: &LayoutScene| route_crossings(&s.edges[0].points, &s.edges[1].points);
    assert_eq!(crossings(&scene), 1);
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points.len(), 4);
    assert_eq!(crossings(&scene), 1);
}

#[test]
fn a_stair_keeps_its_bends_where_its_label_sits_on_a_vanishing_run() {
    let (graph, mut scene) = stair(None);
    scene.labels.push(LabelPlacement {
        edge: EdgeId(0),
        scope: ScopeId(0),
        bounds: Rect::new(165.0, 95.0, 10.0, 10.0),
    });
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
}

fn label(bounds: Rect) -> LabelPlacement {
    LabelPlacement {
        edge: EdgeId(0),
        scope: ScopeId(0),
        bounds,
    }
}

#[test]
fn a_label_on_the_slid_run_moves_with_it() {
    let (graph, mut scene) = stair(None);
    // On the run y = 90 that slides down to y = 110.
    scene.labels.push(label(Rect::new(100.0, 84.0, 20.0, 12.0)));
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points.len(), 4);
    assert_eq!(scene.labels[0].bounds, Rect::new(100.0, 104.0, 20.0, 12.0));
}

#[test]
fn a_carried_label_keeps_clear_of_its_own_marker() {
    let (graph, mut scene) = stair(None);
    let from = Rect::new(100.0, 84.0, 20.0, 12.0);
    scene.labels.push(label(from));
    // A marker of the route itself under the label's new place (104..116).
    scene.edges[0].target_marker = Some(Rect::new(104.0, 113.0, 8.0, 6.0));
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.labels[0].bounds, from);
}

#[test]
fn a_carried_label_stays_inside_the_scene_bounds() {
    let (graph, mut scene) = stair(None);
    let from = Rect::new(100.0, 84.0, 20.0, 12.0);
    scene.labels.push(label(from));
    // The new place ends at 116.
    scene.bounds.height = 115.0;
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.labels[0].bounds, from);
}

#[test]
fn a_carried_label_keeps_the_clearance_from_an_unrelated_group() {
    let (graph, mut scene) = stair(None);
    scene.labels.push(label(Rect::new(100.0, 84.0, 20.0, 12.0)));
    // An unrelated group 10 below the new run (clear of its lane), 4 below
    // the label's new place (104..116).
    scene.groups.push(GroupPlacement {
        id: GroupId(1),
        bounds: Rect::new(95.0, 120.0, 30.0, 30.0),
        title: None,
        rank: 0,
        order: 0,
    });
    flatten(&graph, 8.0, &mut scene);
    let grown = scene.groups[1].bounds.inflate(8.0);
    assert!(!grown.overlaps(scene.labels[0].bounds));
}

#[test]
fn a_label_on_the_slid_run_keeps_its_place_where_the_new_one_is_taken() {
    let (graph, mut scene) = stair(None);
    let from = Rect::new(100.0, 84.0, 20.0, 12.0);
    scene.labels.push(label(from));
    // Another connector's label just below the slid run's new line.
    let mut other = label(Rect::new(100.0, 120.0, 20.0, 10.0));
    other.edge = EdgeId(1);
    scene.labels.push(other);
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
    assert_eq!(scene.labels[0].bounds, from);
}

const LABEL: Size = Size { width: 20.0, height: 12.0 };

#[test]
fn a_slide_keeps_out_of_another_routes_terminal_label_room() {
    let (mut graph, mut scene) = stair(Some(node(2, 100.0, 125.0)));
    // Edge 1 leaves node 2's left side; its source label's first choice
    // (above its first run, right of leaving leftwards) lies across the
    // down-slid run's line (y = 110).
    graph.add_edge(
        Edge::new(1, Endpoint::Node(NodeId(2)), Endpoint::Node(NodeId(0))),
        EdgeMeasurement {
            source_label: Some(LABEL),
            ..EdgeMeasurement::new(1)
        },
    );
    let mut other = route(&[(100.0, 135.0), (20.0, 135.0), (20.0, 20.0)]);
    other.id = EdgeId(1);
    scene.edges.push(other);
    let c = 8.0;
    let first = crate::terminals::along_candidates(&scene.edges[1].points, LABEL, c, c)
        .next()
        .expect("a first choice");
    let room = first.inflate(c);
    let enters = |scene: &LayoutScene| (scene.edges[0].points.windows(2)).any(|w| crate::terminals::segment_enters(room, w[0], w[1]));
    assert!(!enters(&scene));
    flatten(&graph, c, &mut scene);
    assert!(!enters(&scene), "{:?}", scene.edges[0].points);
}

#[test]
fn a_moved_portal_keeps_twice_the_clearance_below_a_title() {
    // The title ends 20 (2c..4c) above the slid portal: it slides.
    assert_eq!(mirrored_below_title(70.0), Point::new(150.0, 90.0));
    // 14 (under 2c, the title band clear of the run): the stair stays.
    assert_eq!(mirrored_below_title(76.0), Point::new(150.0, 110.0));
}

/// The stair mirrored top to bottom (the portal would slide up, 110 -> 90)
/// under a title ending at `bottom`: the portal's position after the pass.
fn mirrored_below_title(bottom: f64) -> Point {
    let (graph, mut scene) = stair(None);
    let flip = |r: Rect| Rect::new(r.x, 200.0 - r.bottom(), r.width, r.height);
    for n in &mut scene.nodes {
        n.bounds = flip(n.bounds);
        n.outline = n.bounds;
    }
    for p in &mut scene.edges[0].points {
        p.y = 200.0 - p.y;
    }
    scene.portals[0].position.y = 200.0 - scene.portals[0].position.y;
    scene.groups[0].title = Some(Rect::new(160.0, 50.0, 60.0, bottom - 50.0));
    flatten(&graph, 8.0, &mut scene);
    scene.portals[0].position
}

/// `a` (0..40 x 0..20) down to `b` (`b_x`.. x 200..220) by a D-L-D-R-D
/// bump: a 12 px step left, then right to `b`'s top centre.
fn bump(b_x: f64) -> (MeasuredGraph, LayoutScene) {
    let mut graph = MeasuredGraph::default();
    graph.add_edge(
        Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
        EdgeMeasurement::new(0),
    );
    let x = b_x + 20.0;
    let scene = LayoutScene {
        nodes: vec![node(0, 0.0, 0.0), node(1, b_x, 200.0)],
        edges: vec![route(&[(20.0, 20.0), (20.0, 50.0), (8.0, 50.0), (8.0, 120.0), (x, 120.0), (x, 200.0)])],
        bounds: Rect::new(0.0, 0.0, 300.0, 300.0),
        ..LayoutScene::default()
    };
    (graph, scene)
}

#[test]
fn a_bump_slides_its_middle_run_back_onto_the_line_it_left() {
    let (graph, mut scene) = bump(40.0);
    flatten(&graph, 8.0, &mut scene);
    let points: Vec<(f64, f64)> = scene.edges[0].points.iter().map(|p| (p.x, p.y)).collect();
    assert_eq!(points, [(20.0, 20.0), (20.0, 120.0), (60.0, 120.0), (60.0, 200.0)]);
}

#[test]
fn a_bump_back_to_its_own_line_becomes_straight() {
    let (graph, mut scene) = bump(0.0);
    flatten(&graph, 8.0, &mut scene);
    let points: Vec<(f64, f64)> = scene.edges[0].points.iter().map(|p| (p.x, p.y)).collect();
    assert_eq!(points, [(20.0, 20.0), (20.0, 200.0)]);
}

#[test]
fn a_placed_terminal_label_blocks_a_slide() {
    let (graph, mut scene) = bump(40.0);
    scene.terminal_labels.push(TerminalLabelPlacement {
        edge: EdgeId(1),
        end: EdgeEnd::Source,
        bounds: Rect::new(15.0, 80.0, 10.0, 10.0),
    });
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
}

/// `bump(40.0)` with its route's points replaced.
fn bump_route(points: &[(f64, f64)], target: NodePlacement) -> (MeasuredGraph, LayoutScene) {
    let (graph, mut scene) = bump(40.0);
    scene.nodes[1] = target;
    scene.edges[0] = route(points);
    (graph, scene)
}

#[test]
fn a_bump_keeps_its_bends_where_its_label_sits_on_the_shortened_run() {
    let (graph, mut scene) = bump(40.0);
    scene.labels.push(LabelPlacement {
        edge: EdgeId(0),
        scope: ScopeId(0),
        bounds: Rect::new(12.0, 116.0, 4.0, 8.0),
    });
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
}

#[test]
fn a_bump_keeps_its_bends_where_the_shortened_run_crosses_a_border() {
    let (graph, mut scene) = bump(40.0);
    // A small group whose sides the shortened run (8..20 at y 120) crosses.
    scene.groups.push(GroupPlacement {
        id: GroupId(0),
        bounds: Rect::new(10.0, 115.0, 2.0, 10.0),
        title: None,
        rank: 0,
        order: 0,
    });
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
}

#[test]
fn a_bump_keeps_its_bends_where_the_shortened_run_is_the_last() {
    let points = [(20.0, 20.0), (20.0, 50.0), (8.0, 50.0), (8.0, 120.0), (60.0, 120.0)];
    let (graph, mut scene) = bump_route(&points, node(1, 60.0, 110.0));
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
}

#[test]
fn a_bump_keeps_its_bends_where_its_next_run_turns_back_too_close() {
    // D-L-D-R-U: run 4 climbs 4 px beside where the middle run would slide.
    let points = [
        (20.0, 20.0),
        (20.0, 50.0),
        (8.0, 50.0),
        (8.0, 120.0),
        (24.0, 120.0),
        (24.0, 30.0),
        (60.0, 30.0),
    ];
    let (graph, mut scene) = bump_route(&points, node(1, 60.0, 20.0));
    let before = scene.edges[0].points.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges[0].points, before);
}

#[test]
fn a_stair_freed_by_a_later_routes_slide_slides_in_the_next_sweep() {
    let mut graph = MeasuredGraph::default();
    for id in 0..2 {
        graph.add_edge(
            Edge::new(id, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
            EdgeMeasurement::new(id),
        );
    }
    // Route 0's slide up onto y = 0 meets route 1's bump (5 below that
    // line) and its slide down onto y = 200 meets node 2; route 1, later
    // in order, flattens onto y = -30 and so frees the first.
    let mut later = route(&[(100.0, -30.0), (140.0, -30.0), (140.0, 5.0), (160.0, 5.0), (160.0, -30.0), (220.0, -30.0)]);
    later.id = EdgeId(1);
    let mut scene = LayoutScene {
        nodes: vec![node(2, 120.0, 190.0)],
        edges: vec![
            route(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (200.0, 100.0), (200.0, 200.0), (300.0, 200.0)]),
            later,
        ],
        bounds: Rect::new(-50.0, -50.0, 400.0, 300.0),
        ..LayoutScene::default()
    };
    flatten(&graph, 8.0, &mut scene);
    let points = |k: usize| -> Vec<(f64, f64)> { scene.edges[k].points.iter().map(|p| (p.x, p.y)).collect() };
    assert_eq!(points(1), [(100.0, -30.0), (220.0, -30.0)]);
    assert_eq!(points(0), [(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (300.0, 200.0)]);
}

#[test]
fn a_detour_uses_the_other_track_if_its_elbow_would_touch_a_peer() {
    let mut graph = MeasuredGraph::default();
    for id in 0..2 {
        graph.add_edge(
            Edge::new(id, Endpoint::Node(NodeId(2 * id)), Endpoint::Node(NodeId(2 * id + 1))),
            EdgeMeasurement::new(id),
        );
    }
    let detour = route(&[(0.0, 0.0), (0.0, 10.0), (-80.0, 10.0), (-80.0, 90.0), (30.0, 90.0), (30.0, 100.0)]);
    let mut peer = route(&[(30.0, -20.0), (30.0, 10.0), (70.0, 10.0)]);
    peer.id = EdgeId(1);
    let scene = LayoutScene {
        edges: vec![detour, peer],
        groups: vec![GroupPlacement {
            id: GroupId(0),
            bounds: Rect::new(-120.0, -100.0, 240.0, 150.0),
            title: None,
            rank: 0,
            order: 0,
        }],
        portals: vec![PortalPlacement {
            id: PortalId(0),
            edge: EdgeId(0),
            group: GroupId(0),
            side: Side::Bottom,
            position: Point::new(-80.0, 50.0),
        }],
        ..LayoutScene::default()
    };
    let mut stairs = super::Stairs::new(&graph, &scene, 1.0);
    let edges = graph.semantic.edges.iter().collect::<Vec<_>>();
    let (points, _) = stairs.shorten_detour(&scene, 0, &edges).unwrap();
    assert_eq!(points, route(&[(0.0, 0.0), (0.0, 90.0), (30.0, 90.0), (30.0, 100.0)]).points);
}

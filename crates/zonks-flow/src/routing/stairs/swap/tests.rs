use super::*;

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

/// Two routes down from 0 and 1 to 2 and 3 whose jogs come in the
/// wrong order: the first jogs at y = 100 across the second's
/// vertical, the second at y = 130 across the first's.
fn jogs() -> (MeasuredGraph, LayoutScene) {
    let mut graph = MeasuredGraph::default();
    for (e, (s, t)) in [(0, 2), (1, 3)].into_iter().enumerate() {
        graph.add_edge(
            Edge::new(e as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
            EdgeMeasurement::new(e as u32),
        );
    }
    let route = |id: u32, points: &[(f64, f64)]| EdgeRoute {
        id: EdgeId(id),
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        source_marker: None,
        target_marker: None,
    };
    let scene = LayoutScene {
        nodes: vec![node(0, 0.0, 0.0), node(1, 50.0, 0.0), node(2, 100.0, 200.0), node(3, 150.0, 200.0)],
        edges: vec![
            route(0, &[(20.0, 20.0), (20.0, 100.0), (120.0, 100.0), (120.0, 200.0)]),
            route(1, &[(70.0, 20.0), (70.0, 130.0), (170.0, 130.0), (170.0, 200.0)]),
        ],
        bounds: Rect::new(0.0, 0.0, 300.0, 300.0),
        ..LayoutScene::default()
    };
    (graph, scene)
}

fn crossings(scene: &LayoutScene) -> usize {
    route_crossings(&scene.edges[0].points, &scene.edges[1].points)
}

#[test]
fn jogs_in_the_wrong_order_swap_their_lines() {
    let (graph, mut scene) = jogs();
    assert_eq!(crossings(&scene), 2);
    flatten(&graph, 8.0, &mut scene);
    let points = |k: usize| -> Vec<(f64, f64)> { scene.edges[k].points.iter().map(|p| (p.x, p.y)).collect() };
    assert_eq!(points(0), [(20.0, 20.0), (20.0, 130.0), (120.0, 130.0), (120.0, 200.0)]);
    assert_eq!(points(1), [(70.0, 20.0), (70.0, 100.0), (170.0, 100.0), (170.0, 200.0)]);
    assert_eq!(crossings(&scene), 0);
}

#[test]
fn jogs_keep_their_lines_where_a_new_run_would_cross_a_node() {
    let (graph, mut scene) = jogs();
    // On the first route's new line (y = 130), off both old routes.
    scene.nodes.push(node(4, 25.0, 125.0));
    let before = scene.edges.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges, before);
}

/// The second route's docking run would keep 10 of a 14.5 marker
/// (`marker-stub`).
#[test]
fn jogs_keep_their_lines_where_a_docking_run_would_lose_its_marker() {
    let (mut graph, mut scene) = jogs();
    graph.edges[1].source_marker = Marker {
        length: 14.5,
        width: 14.0,
        stacks: false,
    };
    scene.nodes[0] = node(0, 0.0, -120.0);
    scene.bounds = Rect::new(0.0, -150.0, 300.0, 450.0);
    scene.edges[0].points = [(20.0, -100.0), (20.0, 30.0), (120.0, 30.0), (120.0, 200.0)]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .collect();
    assert_eq!(crossings(&scene), 2);
    let before = scene.edges.clone();
    flatten(&graph, 8.0, &mut scene);
    assert_eq!(scene.edges, before);
}

#[test]
fn a_shift_stretches_and_shortens_the_runs_beside() {
    let p = Point::new;
    let route = [p(0.0, 0.0), p(0.0, 10.0), p(20.0, 10.0), p(20.0, 30.0)];
    let ends = Ends {
        start: Endpoint::Node(NodeId(0)),
        end: Endpoint::Node(NodeId(1)),
        docking: (8.0, 8.0),
    };
    let moved = shift(&route, 1, p(5.0, 20.0), ends).expect("a shift");
    assert_eq!(moved.points, vec![p(0.0, 0.0), p(0.0, 20.0), p(20.0, 20.0), p(20.0, 30.0)]);
    // Not past the next run's end.
    assert!(shift(&route, 1, p(5.0, 30.0), ends).is_none());
    // Never the first or last run.
    assert!(shift(&route, 0, p(5.0, 0.0), ends).is_none());
    // The last (docking) run keeps its least length: 5 < 8 here.
    assert!(shift(&route, 1, p(5.0, 25.0), ends).is_none());
}

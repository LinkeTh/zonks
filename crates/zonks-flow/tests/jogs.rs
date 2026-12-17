//! Micro-jogs and detours across group borders. Graphs captured with
//! `FLOW_CAPTURE`, with their options, under `tests/fixtures/jogs/`:
//!
//! - `flowchart-elk`: two subgraphs and a two-way edge between them
//!   (`conformance/cases/flow-families-svg/flowchart-elk.mmd`);
//! - `styled-subgraphs`: three styled subgraphs
//!   (`corpus/upstream/flowchart/e2e-flowchart-nightly-check-handdrawn-should-render-styled-subgraphs.mmd`);
//! - `semantic-router`: detours across group borders;
//! - `nested-pipeline`: five subgraphs in a row, three holding subgraphs of
//!   their own, linked node to node across their borders (jdi #103, #366).
use zonks_flow::*;

fn fixture(name: &str) -> (MeasuredGraph, LayoutOptions) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/jogs");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/{name}.{ext}.json")).unwrap_or_else(|e| panic!("{name}.{ext}.json: {e}"));
    (
        serde_json::from_str(&read("graph")).unwrap(),
        serde_json::from_str(&read("options")).unwrap(),
    )
}

/// The interior steps of `points` shorter than `limit` between two runs
/// that point the same way.
fn jogs(points: &[Point], limit: f64) -> Vec<(Point, Point)> {
    let mut p = points.to_vec();
    geometry::simplify(&mut p);
    (p.windows(4))
        .filter(|w| {
            let (a, b, c, d) = (w[0], w[1], w[2], w[3]);
            b.distance(c) < limit && (b.x - a.x) * (d.x - c.x) + (b.y - a.y) * (d.y - c.y) > 0.0
        })
        .map(|w| (w[1], w[2]))
        .collect()
}

/// No route takes an interior step shorter than two edge clearances
/// between two runs that continue in the same direction (a Z that reads as
/// a kink).
#[test]
fn no_route_takes_a_short_z_step() {
    for name in ["flowchart-elk", "styled-subgraphs"] {
        let (graph, options) = fixture(name);
        let result = layout(LayoutRequest::new(&graph, &options)).expect("a layout");
        validate::scene(&graph, &options, &result.scene).unwrap();
        for e in &result.scene.edges {
            let found = jogs(&e.points, 2.0 * options.edge_clearance);
            let steps: Vec<f64> = found.iter().map(|(a, b)| (a.distance(*b) * 100.0).round() / 100.0).collect();
            assert!(steps.is_empty(), "{name}: edge {:?} steps {found:?}", e.id);
        }
    }
}

/// Three detours of the semantic-router graph span group borders. Each can
/// move its existing crossing to the other side of a border. The first
/// alignment's routes that cross twice part with the reroute's higher
/// crossing cost.
#[test]
fn semantic_router_detours_take_few_bends() {
    let (graph, options) = fixture("semantic-router");
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
    validate::scene(&graph, &options, &result.scene).unwrap();
    let edges = &result.scene.edges;
    // Edge 14 took 4 bends while a reroute escalated to the second
    // alignment; without that escalation it takes 6 (flow-arch, to review).
    // Since the hierarchy sweep's starts vary as a scope's own do, edge 14
    // crosses edge 12 too. Edge 22 takes 2 bends crossing nothing (4
    // around edge 23 while a label could move onto its dummy). Metrics to
    // Envoy (edge 26) leaves both boxes straight down and steps once to
    // Envoy, crossing nothing: while the ExtProc box and the gateway kept
    // its border ports in the order the hierarchy sweep entered them, it
    // crossed edge 1 inside ExtProc and made a round trip around Envoy (4
    // bends; `order::exchange` up to a shared end).
    for (edge, bends, peers) in [(22, 2, &[][..]), (14, 6, &[10, 12][..]), (30, 2, &[1, 28][..]), (26, 2, &[][..])] {
        let points = &edges[edge].points;
        assert_eq!(points.len() - 2, bends, "edge {edge}: {points:?}");
        for (i, other) in edges.iter().enumerate().filter(|&(i, _)| i != edge) {
            let crossings = geometry::route_crossings(points, &other.points);
            assert!(crossings <= usize::from(peers.contains(&i)), "edges {edge} and {i}: {crossings}");
        }
    }
    // Warning and Model Files leaves its own group and the next one in the
    // source column. The backend return reaches the ExtProc border in its
    // target column. Edge 30 leaves its group in its source column and
    // steps to its target column before the next group's border.
    for (edge, group, dock) in [(22, 5, 0), (22, 4, 0), (14, 2, 3), (30, 0, 0), (30, 2, 2)] {
        let portal = result
            .scene
            .portals
            .iter()
            .find(|p| p.edge == EdgeId(edge) && p.group == GroupId(group))
            .unwrap();
        assert!((portal.position.x - edges[edge as usize].points[dock].x).abs() < geometry::EPSILON);
    }
    // elk: 88 bends, 9 crossings; 66 bends before the reroute stopped escalating.
    assert!(result.metrics.bends <= 76 && result.metrics.crossings <= 6);
    #[cfg(feature = "attribution")]
    assert_eq!(
        result.attribution.iter().filter(|r| r.selected).map(|r| r.bends).sum::<usize>(),
        result.metrics.bends
    );
}

/// Edges between nodes in two sibling subgraphs, one or both of them
/// inside a nested subgraph, run straight: the parent aligns the boxes on
/// the ports' real places, not on even slots below the titles. Only
/// Lookup's two edges to Database and Cache (3 and 4) bend, as one node
/// lines up with one of its two targets at most.
#[test]
fn links_between_sibling_boxes_run_straight() {
    let (graph, options) = fixture("nested-pipeline");
    let result = layout(LayoutRequest::new(&graph, &options)).expect("a layout");
    validate::scene(&graph, &options, &result.scene).unwrap();
    for (i, e) in result.scene.edges.iter().enumerate() {
        let mut points = e.points.clone();
        geometry::simplify(&mut points);
        let bends = points.len() - 2;
        if [3, 4].contains(&i) {
            assert!(bends <= 2, "edge {i}: {points:?}");
        } else {
            assert_eq!(bends, 0, "edge {i}: {points:?}");
        }
    }
}

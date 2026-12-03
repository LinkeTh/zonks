//! Micro-jogs: no route takes an interior step shorter than two edge
//! clearances between two runs that continue in the same direction (a Z
//! that reads as a kink). Graphs captured with `FLOW_CAPTURE`, with their
//! options, under `tests/fixtures/jogs/`:
//!
//! - `flowchart-elk`: two subgraphs and a two-way edge between them
//!   (`conformance/cases/flow-families-svg/flowchart-elk.mmd`): a step
//!   between two docked runs the compaction can close to their line
//!   margins (1.5 clearances);
//! - `styled-subgraphs`: three styled subgraphs in the hand-drawn look
//!   (`corpus/upstream/flowchart/e2e-flowchart-nightly-check-handdrawn-should-render-styled-subgraphs.mmd`);
//!   the placement leaves a step of 13 px between two docked runs, which the
//!   balance flattens;
//! - `redux-subgraphs`: five sibling subgraphs chained top to bottom
//!   (`corpus/upstream/flowchart/e2e-flowchart-nightly-check-redux-color-subgraphs-05-should-render-subgraphs-subgraph-containers.mmd`);
//!   the balance pushes the last subgraph toward its connector's line until
//!   the step's own separation stops it, exactly two clearances short;
//! - `sibling-subgraphs`: three sibling subgraphs chained top to bottom
//!   (`corpus/upstream/flowchart/e2e-flowchart-visual-check-issue-4648-sibling-subgraphs-with-different-directions-and-external-c.mmd`);
//!   a push the step's separation stops, and a later move that straightens
//!   the first link widens the second link's step to four clearances.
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

/// Fuzz seed 752 in shared layers (`FUZZ_SHARED`): the balance's moves
/// shorten the routes, and its one flatten lengthens them past where they
/// started. The balance without the flatten is kept, not none at all.
#[test]
fn a_flatten_that_lengthens_the_routes_keeps_the_balance_without_it() {
    let (mut graph, options) = fixture("fuzz-shared-752");
    // Captured when invisible edges' labels took no room: keep that geometry.
    let hidden: Vec<_> = graph.semantic.edges.iter().filter(|e| !e.visible).map(|e| e.id).collect();
    for m in graph.edges.iter_mut().filter(|m| hidden.contains(&m.id)) {
        m.label = None;
    }
    let result = layout(LayoutRequest::new(&graph, &options)).expect("a layout");
    validate::scene(&graph, &options, &result.scene).unwrap();
    let m = &result.metrics;
    assert_eq!(m.bends, 6, "{m:?}");
    assert!(m.route_length < 650.0, "{m:?}");
}

#[test]
fn no_route_takes_a_short_z_step() {
    for name in ["flowchart-elk", "styled-subgraphs"] {
        let (graph, options) = fixture(name);
        let result = layout(LayoutRequest::new(&graph, &options)).expect("a layout");
        validate::scene(&graph, &options, &result.scene).unwrap();
        for e in &result.scene.edges {
            let found = jogs(&e.points, 2.0 * options.edge_clearance);
            assert!(found.is_empty(), "{name}: edge {:?} steps {found:?}", e.id);
        }
    }
}

/// Three detours of the semantic-router graph span group borders. Each can
/// move its existing crossing to the other side of a border. The first
/// alignment's routes that cross twice part with the reroute's higher
/// crossing cost, and the trade rule takes that smaller drawing (area
/// 0.74×), where two detours bend more.
#[test]
fn semantic_router_detours_take_few_bends() {
    let (graph, options) = fixture("semantic-router");
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
    validate::scene(&graph, &options, &result.scene).unwrap();
    let edges = &result.scene.edges;
    for (edge, bends, peers) in [(22, 4, &[23][..]), (14, 6, &[10][..]), (30, 2, &[1, 28][..])] {
        let points = &edges[edge].points;
        assert_eq!(points.len() - 2, bends, "edge {edge}: {points:?}");
        for (i, other) in edges.iter().enumerate().filter(|&(i, _)| i != edge) {
            let crossings = geometry::route_crossings(points, &other.points);
            assert!(crossings <= usize::from(peers.contains(&i)), "edges {edge} and {i}: {crossings}");
        }
    }
    // Warning leaves its inner group in the source column and its outer one
    // after its jog; Model Files leaves both in the source column. The
    // backend return reaches the ExtProc border in its target column.
    for (edge, group, dock) in [(22, 5, 0), (22, 4, 2), (14, 2, 3), (30, 0, 0), (30, 2, 0)] {
        let portal = result
            .scene
            .portals
            .iter()
            .find(|p| p.edge == EdgeId(edge) && p.group == GroupId(group))
            .unwrap();
        assert!((portal.position.x - edges[edge as usize].points[dock].x).abs() < geometry::EPSILON);
    }
    assert!(result.metrics.bends <= 78 && result.metrics.crossings <= 8);
    #[cfg(feature = "attribution")]
    assert_eq!(
        result.attribution.iter().filter(|r| r.selected).map(|r| r.bends).sum::<usize>(),
        result.metrics.bends
    );
}

/// A push the step's own separation stops two clearances short of the line
/// it aimed for leaves that step to the flatten: the chain runs straight.
#[test]
fn a_step_of_two_clearances_left_by_the_balance_goes_flat() {
    let (graph, options) = fixture("redux-subgraphs");
    let result = layout(LayoutRequest::new(&graph, &options)).expect("a layout");
    validate::scene(&graph, &options, &result.scene).unwrap();
    assert_eq!(result.metrics.bends, 0, "{:?}", result.metrics);
}

/// A step a later move widened beyond two clearances still goes flat where
/// that removes its bends: the three subgraphs line up.
#[test]
fn a_wider_step_goes_flat_where_that_removes_its_bends() {
    let (graph, options) = fixture("sibling-subgraphs");
    let result = layout(LayoutRequest::new(&graph, &options)).expect("a layout");
    validate::scene(&graph, &options, &result.scene).unwrap();
    assert_eq!(result.metrics.bends, 0, "{:?}", result.metrics);
}

use zonks_flow::*;

fn flat() -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for (i, (w, h)) in [(80.0, 35.0), (150.0, 50.0), (55.0, 65.0), (100.0, 40.0)].into_iter().enumerate() {
        let mut m = NodeMeasurement::new(i as u32, w, h);
        m.shape = match i {
            1 => Shape::Diamond,
            2 => Shape::Ellipse,
            _ => Shape::Rectangle,
        };
        g.add_node(Node::new(i as u32), m);
    }
    for (i, (s, t)) in [(0, 1), (0, 2), (1, 3), (2, 3), (3, 0), (0, 1), (2, 2)].into_iter().enumerate() {
        let mut e = Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t)));
        let mut m = EdgeMeasurement::new(i as u32);
        if i == 2 {
            e.label = Some("long label".into());
            m.label = Some(Size::new(190.0, 28.0));
        }
        if i == 0 {
            m.target_marker = Marker {
                length: 10.0,
                width: 8.0,
                stacks: false,
            };
        }
        g.add_edge(e, m);
    }
    g
}
#[test]
fn flat_layouts_preserve_arrows_loops_labels_and_parallel_edges() {
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        let graph = flat();
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{direction:?}: {e}"));
        assert_eq!(result.scene.edges.len(), 7);
        assert_eq!(result.scene.labels.len(), 1);
        assert!(result.metrics.feedback_arcs > 0);
        assert_ne!(result.scene.edges[0].points, result.scene.edges[5].points);
        assert!(result.scene.edges[6].points.first().unwrap() != result.scene.edges[6].points.last().unwrap());
        validate::scene(&graph, &options, &result.scene).unwrap();
    }
}
/// The base layout (`refinement` off) is valid in every direction; the
/// option is serialized only when off.
#[test]
fn the_base_layout_is_valid_and_skips_the_quality_passes() {
    for direction in [Direction::Down, Direction::Right] {
        let graph = flat();
        let refined = LayoutOptions {
            direction,
            ..Default::default()
        };
        let base = LayoutOptions {
            refinement: false,
            ..refined.clone()
        };
        let b = layout(LayoutRequest::new(&graph, &base)).unwrap();
        validate::scene(&graph, &base, &b.scene).unwrap();
    }
    let text = |o: &LayoutOptions| serde_json::to_string(o).unwrap();
    assert!(!text(&LayoutOptions::default()).contains("refinement"));
    let base = LayoutOptions {
        refinement: false,
        ..Default::default()
    };
    assert!(!serde_json::from_str::<LayoutOptions>(&text(&base)).unwrap().refinement);
}
#[test]
fn repeated_requests_are_byte_deterministic() {
    let graph = flat();
    let options = LayoutOptions::default();
    #[cfg_attr(not(feature = "attribution"), expect(unused_mut))]
    let mut a = layout(LayoutRequest::new(&graph, &options)).unwrap();
    #[cfg_attr(not(feature = "attribution"), expect(unused_mut))]
    let mut b = layout(LayoutRequest::new(&graph, &options)).unwrap();
    // Crossing attribution's phase timings are clock readings.
    #[cfg(feature = "attribution")]
    for r in a.attribution.iter_mut().chain(&mut b.attribution) {
        r.timings.0.clear();
    }
    assert_eq!(serde_json::to_vec(&a).unwrap(), serde_json::to_vec(&b).unwrap());
}
#[test]
fn invisible_links_influence_ranks_without_paint() {
    let mut graph = MeasuredGraph::default();
    for i in 0..2 {
        graph.add_node(Node::new(i), NodeMeasurement::new(i, 30.0, 20.0));
    }
    let mut e = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
    e.visible = false;
    e.min_span = 7;
    graph.add_edge(e, EdgeMeasurement::new(0));
    let result = layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    assert!(result.scene.edges.is_empty());
    assert!(result.scene.nodes[1].rank - result.scene.nodes[0].rank >= 7);
}
#[test]
fn huge_minimum_span_is_sparse() {
    let mut graph = MeasuredGraph::default();
    for i in 0..2 {
        graph.add_node(Node::new(i), NodeMeasurement::new(i, 30.0, 20.0));
    }
    let mut e = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
    e.min_span = 100_000;
    graph.add_edge(e, EdgeMeasurement::new(0));
    let result = layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    assert_eq!(result.metrics.working_nodes, 2);
    assert!(result.scene.nodes[1].rank >= 100_000);
}
#[test]
fn span_beyond_the_supported_extent_is_invalid_input() {
    let mut graph = MeasuredGraph::default();
    for i in 0..2 {
        graph.add_node(Node::new(i), NodeMeasurement::new(i, 30.0, 20.0));
    }
    let mut e = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
    let source = SourceSpan { start: 5, end: 18 };
    e.source_span = Some(source.clone());
    graph.add_edge(e, EdgeMeasurement::new(0));
    // The first span alone fits (the largest whose ranks fit, a rank pitch
    // of the rank spacing and four clearances). Its endpoints and their
    // spacing put it over the limit.
    let o = LayoutOptions::default();
    let fits = (validate::MAX_EXTENT / (o.rank_spacing + 4.0 * o.edge_clearance)).floor() as u32;
    for span in [fits, 1_000_000] {
        graph.semantic.edges[0].min_span = span;
        assert!(matches!(
            layout(LayoutRequest::new(&graph, &LayoutOptions::default())),
            Err(LayoutError::InvalidInput(ds)) if ds.iter().any(|d| d.edge == Some(EdgeId(0)) && d.provenance.as_ref() == Some(&source))
        ));
    }
}
#[test]
fn exhausted_budget_is_an_error_not_partial_geometry() {
    let graph = flat();
    let options = LayoutOptions::default();
    let mut request = LayoutRequest::new(&graph, &options);
    request.budget.search_expansions = 0;
    request.budget.search_expansions_per_edge = 0;
    request.budget.retry_relaxed = false;
    assert!(matches!(layout(request), Err(LayoutError::BudgetExhausted(_))));
}
#[test]
fn an_exhausted_budget_is_retried_relaxed() {
    let graph = flat();
    let options = LayoutOptions::default();
    let mut request = LayoutRequest::new(&graph, &options);
    request.budget.search_expansions = 0;
    request.budget.search_expansions_per_edge = 0;
    let result = layout(request).unwrap();
    validate::scene(&graph, &options, &result.scene).unwrap();
    let relaxed = result
        .diagnostics
        .iter()
        .find(|d| d.code == "budget-relaxed")
        .expect("the retry is reported");
    assert!(relaxed.message.contains("route-search-budget"), "{relaxed:?}");
}
#[test]
fn empty_graph_is_valid() {
    let graph = MeasuredGraph::default();
    let result = layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    assert!(result.scene.nodes.is_empty());
}

/// A long connector's lane beside the widest member of its layer lies
/// beyond every member. The scope spans it, a clearance beyond that member,
/// so the connector takes its lane: outside the scope's region the lane
/// could not be routed and the connector would be searched across the
/// whole scope.
#[test]
fn a_lane_beyond_every_member_lies_in_the_scope() {
    let mut g = MeasuredGraph::default();
    for (i, (width, height)) in [(40.0, 30.0), (240.0, 120.0), (40.0, 30.0)].into_iter().enumerate() {
        g.add_node(Node::new(i as u32), NodeMeasurement::new(i as u32, width, height));
    }
    for (i, (s, t)) in [(0, 1), (1, 2), (0, 2)].into_iter().enumerate() {
        g.add_edge(
            Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
            EdgeMeasurement::new(i as u32),
        );
    }
    for direction in [Direction::Down, Direction::Right] {
        let options = LayoutOptions {
            direction,
            ..LayoutOptions::default()
        };
        let result = layout(LayoutRequest::new(&g, &options)).unwrap();
        validate::scene(&g, &options, &result.scene).unwrap();
        let routing = result.metrics.routing;
        assert_eq!(
            (routing.lane, routing.lane_rejected, routing.search),
            (1, 0, 0),
            "{direction:?}: {routing:?}"
        );
        assert_eq!(result.metrics.crossings, 0, "{direction:?}");
        // The lane runs a clearance beyond the widest member.
        let wide = result.scene.nodes.iter().find(|n| n.id == NodeId(1)).unwrap();
        let long = result.scene.edges.iter().find(|e| e.id == EdgeId(2)).unwrap();
        let (member, lane) = if direction.horizontal() {
            (wide.bounds.bottom(), long.points.iter().map(|p| p.y).fold(f64::MIN, f64::max))
        } else {
            (wide.bounds.right(), long.points.iter().map(|p| p.x).fold(f64::MIN, f64::max))
        };
        assert!(
            (lane - member - options.edge_clearance).abs() < 1e-6,
            "{direction:?}: the lane at {lane}, the member's edge at {member}"
        );
    }
}

#[test]
fn a_complete_candidate_survives_later_quality_budget_exhaustion() {
    // The candidates of these graphs (captured suite cases,
    // `regressions/flowchart/fuzz-elk-random-{117,357}.mmd`, with their own
    // options) need different amounts of route search, so under a budget
    // between their needs one runs out while another completes; which one
    // runs out is not pinned. (The corpus fixtures route without a search:
    // only improvement probes search there, and those never run out.) The
    // budget is bisected between none and the conservative first
    // candidate's need for the largest budget at which a candidate runs out.
    // Without the relaxed retry the budget is a hard limit: a retry after
    // every candidate ran out (`the_relaxed_retry_searches_beyond_the_requested_budget`) searches with its own,
    // larger budget, and its expansions count on top.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/captures");
    for name in ["fuzz-elk-random-117", "fuzz-elk-random-357"] {
        let read = |ext: &str| std::fs::read_to_string(format!("{dir}/{name}.{ext}.json")).unwrap();
        let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
        let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
        let mut baseline = LayoutRequest::new(&graph, &options);
        baseline.budget.candidates = 1;
        baseline.budget.ordering_sweeps = 2;
        baseline.budget.rank_pivots = 16;
        let first = layout(baseline).unwrap();
        assert!(first.metrics.search_expansions > 0);
        let run = |budget: usize| {
            let mut limited = LayoutRequest::new(&graph, &options);
            limited.budget.search_expansions = budget;
            limited.budget.search_expansions_per_edge = 0;
            limited.budget.retry_relaxed = false;
            let result = layout(limited);
            match &result {
                Ok(result) => {
                    validate::scene(&graph, &options, &result.scene).unwrap();
                    assert!(result.metrics.search_expansions <= budget, "{name}: {budget}");
                }
                Err(error) => assert!(matches!(error, LayoutError::BudgetExhausted(_)), "{name}: {budget}: {error:?}"),
            }
            result.ok().filter(|r| !r.diagnostics.iter().any(|d| d.code == "route-search-budget"))
        };
        // Each of the four alignments gets an equal share: four times the
        // first candidate's need completes every candidate.
        let (mut short, mut enough) = (0, 4 * (first.metrics.search_expansions + 1));
        assert!(run(enough).is_some(), "{name}: every candidate completes");
        while enough - short > 1 {
            let mid = short + (enough - short) / 2;
            if run(mid).is_some() {
                enough = mid;
            } else {
                short = mid;
            }
        }
        let mut limited = LayoutRequest::new(&graph, &options);
        limited.budget.search_expansions = short;
        limited.budget.search_expansions_per_edge = 0;
        limited.budget.retry_relaxed = false;
        let result = layout(limited).expect("a complete candidate survives");
        // The candidate that ran out was not the only one: another
        // alignment completed.
        assert!(result.diagnostics.iter().any(|d| d.code == "route-search-budget"), "{name}");
        assert!(result.metrics.candidates > 1, "{name}");
    }
}

#[test]
fn the_relaxed_retry_searches_beyond_the_requested_budget() {
    // Every candidate of this capture runs out of 100 expansions (its
    // candidates complete from 416 on): the layout fails within the budget,
    // and the relaxed retry searches with its own (`WorkBudget::relaxed`).
    // The metrics count both attempts, so they exceed the request's budget
    // without any search drawing more than it was given.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/captures");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/fuzz-elk-random-452.{ext}.json")).unwrap();
    let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let request = |retry_relaxed| {
        let mut request = LayoutRequest::new(&graph, &options);
        request.budget.search_expansions = 100;
        request.budget.search_expansions_per_edge = 0;
        request.budget.retry_relaxed = retry_relaxed;
        request
    };
    assert!(matches!(layout(request(false)), Err(LayoutError::BudgetExhausted(_))));
    let result = layout(request(true)).unwrap();
    validate::scene(&graph, &options, &result.scene).unwrap();
    assert!(result.diagnostics.iter().any(|d| d.code == "budget-relaxed"));
    assert!(result.metrics.search_expansions > 100);
}

#[test]
fn every_component_keeps_its_per_connector_allowance() {
    // Without a fixed budget, each component routes on its own allowance
    // (per visible connector), whatever the components before it used.
    let mut graph = flat();
    for id in [10, 11] {
        graph.add_node(Node::new(id), NodeMeasurement::new(id, 80.0, 40.0));
    }
    graph.add_edge(
        Edge::new(20, Endpoint::Node(NodeId(10)), Endpoint::Node(NodeId(11))),
        EdgeMeasurement::new(20),
    );
    let options = LayoutOptions::default();
    let mut request = LayoutRequest::new(&graph, &options);
    request.budget.search_expansions = 0;
    request.budget.search_expansions_per_edge = 0;
    request.budget.retry_relaxed = false;
    assert!(matches!(layout(request), Err(LayoutError::BudgetExhausted(_))));
    let mut request = LayoutRequest::new(&graph, &options);
    request.budget.search_expansions = 0;
    request.budget.search_expansions_per_edge = 1_000;
    let result = layout(request).unwrap();
    validate::scene(&graph, &options, &result.scene).unwrap();
}

/// Packed side by side, components start their first layers together, in
/// upward and leftward flows too.
#[test]
fn packed_components_line_up_their_first_layers_in_every_direction() {
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        let mut graph = MeasuredGraph::default();
        for i in 0..4 {
            graph.add_node(Node::new(i), NodeMeasurement::new(i, 60.0, 40.0));
        }
        for (id, (a, b)) in [(0, 1), (1, 2)].into_iter().enumerate() {
            let id = id as u32;
            graph.add_edge(
                Edge::new(id, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b))),
                EdgeMeasurement::new(id),
            );
        }
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
        let bounds = |id: u32| result.scene.nodes.iter().find(|n| n.id.0 == id).unwrap().bounds;
        let (first, alone) = (bounds(0), bounds(3));
        let (start, across_apart) = match direction {
            Direction::Down => ((first.y, alone.y), alone.x >= first.right() || alone.right() <= first.x),
            Direction::Up => ((first.bottom(), alone.bottom()), alone.x >= first.right() || alone.right() <= first.x),
            Direction::Right => ((first.x, alone.x), alone.y >= first.bottom() || alone.bottom() <= first.y),
            Direction::Left => ((first.right(), alone.right()), alone.y >= first.bottom() || alone.bottom() <= first.y),
        };
        assert!(across_apart, "{direction:?}: {first:?} {alone:?}");
        assert!((start.0 - start.1).abs() < 1e-6, "{direction:?}: {first:?} {alone:?}");
    }
}

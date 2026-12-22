use super::*;
use crate::ix::{LayerIx, VertexIx};
use crate::select::Unchecked;
#[test]
fn a_replayed_order_rebuilds_its_candidate() {
    // A chain 0 -> 1 -> 2 and a long edge 0 -> 2 beside 1.
    let mut graph = MeasuredGraph::default();
    for n in 0..3 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    for (i, (s, t)) in [(0, 1), (1, 2), (0, 2)].into_iter().enumerate() {
        graph.add_edge(
            Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
            EdgeMeasurement::new(i as u32),
        );
    }
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    // One cache for all runs: a replay must not reuse its geometry.
    let cache = std::cell::RefCell::new(BTreeMap::new());
    let run = |replay: Option<&BTreeMap<ScopeId, OrderTrace>>| {
        solve(
            &cx,
            &Repairs::default(),
            &mut cache.borrow_mut(),
            CandidateSpec::initial(1),
            replay,
            &mut Router::new(request.budget, 8.0),
        )
    };
    let first = run(None).unwrap();
    let traces = solve::place(&cx, &Repairs::default(), None, CandidateSpec::initial(1), None)
        .unwrap()
        .traces;
    let again = run(Some(&traces)).unwrap();
    assert_eq!(again.scene, first.scene);
    // The middle layer holds node 1 and the long edge's vertex: the other
    // order is legal and changes the drawing.
    let mut swapped = traces.clone();
    let layer = swapped
        .get_mut(&ScopeId(0))
        .unwrap()
        .layers
        .as_raw_mut()
        .iter_mut()
        .find(|l| l.len() == 2)
        .unwrap();
    layer.swap(0, 1);
    let other = run(Some(&swapped)).unwrap();
    validate::scene(&graph, &options, &other.scene).unwrap();
    assert_ne!(other.scene, first.scene);
    // A trace that does not hold this layering's vertices is refused as
    // an engine invariant failure.
    let mut broken = traces.clone();
    broken.get_mut(&ScopeId(0)).unwrap().layers[LayerIx::new(0)].push(VertexIx::new(99));
    assert!(matches!(
        run(Some(&broken)),
        Err(LayoutError::Internal(d)) if d.code == "order-replay"
    ));
}
/// Debug builds fail on an engine invariant failure outside the tests
/// that inject one.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "engine invariant failed")]
fn an_invariant_failure_fails_debug_builds() {
    let graph = MeasuredGraph::default();
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let mut selection = Selection::new(&request);
    selection.discarded(&LayoutError::Internal(Diagnostic::new("arrange-layer", "engine invariant")));
}
#[test]
fn a_visible_long_connector_gets_a_vertex_per_rank_an_invisible_one_two() {
    // A chain 0 -> 1 -> 2 -> 3 -> 4 and a long edge 0 -> 4 past three
    // occupied ranks: visible, it gets a vertex per rank (dense links);
    // invisible, an entry and an exit.
    let working_nodes = |visible: bool| {
        let mut graph = MeasuredGraph::default();
        for n in 0..5 {
            graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
        }
        for (i, (s, t)) in [(0, 1), (1, 2), (2, 3), (3, 4), (0, 4)].into_iter().enumerate() {
            let mut edge = Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t)));
            edge.visible = visible || i < 4;
            graph.add_edge(edge, EdgeMeasurement::new(i as u32));
        }
        let options = LayoutOptions::default();
        let request = LayoutRequest::new(&graph, &options);
        let h = Hierarchy::build(&graph, &options).unwrap();
        let cx = Component {
            request: &request,
            orders: &crate::scope::Orders::default(),
            h: &h,
            validation: crate::components::Validation::Each,
            scratch: Default::default(),
        };
        let result = solve(
            &cx,
            &Repairs::default(),
            &mut BTreeMap::new(),
            CandidateSpec::initial(1),
            None,
            &mut Router::new(request.budget, 8.0),
        )
        .unwrap();
        validate::scene(&graph, &options, &result.scene).unwrap();
        result.metrics.working_nodes
    };
    assert_eq!(working_nodes(true), working_nodes(false) + 1);
}
#[test]
fn label_ranks_give_a_labeled_connector_a_layer_of_its_own() {
    // 0 -> 1 labeled, 1 -> 2 plain: with label ranks the labeled
    // connector spans two ranks, the plain one still one.
    let mut graph = MeasuredGraph::default();
    for n in 0..3 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    for (i, (s, t)) in [(0, 1), (1, 2)].into_iter().enumerate() {
        let mut edge = Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t)));
        let mut m = EdgeMeasurement::new(i as u32);
        if i == 0 {
            edge.label = Some("label".into());
            m.label = Some(Size::new(40.0, 16.0));
        }
        graph.add_edge(edge, m);
    }
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let ranks = |label_ranks: bool| {
        let variant = Variant { label_ranks };
        let result = solve(
            &cx,
            &Repairs::default(),
            &mut BTreeMap::new(),
            CandidateSpec {
                variant,
                ..CandidateSpec::initial(1)
            },
            None,
            &mut Router::new(request.budget, 8.0),
        )
        .unwrap();
        validate::scene(&graph, &options, &result.scene).unwrap();
        let mut ranks = vec![0; 3];
        for n in &result.scene.nodes {
            ranks[n.id.0 as usize] = n.rank;
        }
        ranks
    };
    assert_eq!(ranks(false), [0, 1, 2]);
    assert_eq!(ranks(true), [0, 2, 3]);
}

/// Two nodes joined by one labeled connector of `min_span` ranks, and by a
/// rank constraint of `constraint` ranks if any: the gap between their boxes
/// along the flow, laid out in `variant`.
fn labeled_gap(min_span: u32, constraint: Option<u32>, variant: Variant) -> f64 {
    labeled_chain_gap(1, min_span, constraint, variant)
}

/// The distance from the first to the last node of a chain of `links`
/// labeled connectors (each of `min_span`), with an optional rank
/// constraint of `constraint` ranks from the first to the last node.
fn labeled_chain_gap(links: u32, min_span: u32, constraint: Option<u32>, variant: Variant) -> f64 {
    let mut graph = MeasuredGraph::default();
    for n in 0..=links {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    for e in 0..links {
        let mut edge = Edge::new(e, Endpoint::Node(NodeId(e)), Endpoint::Node(NodeId(e + 1)));
        edge.label = Some("label".into());
        edge.min_span = min_span;
        let mut m = EdgeMeasurement::new(e);
        m.label = Some(Size::new(40.0, 16.0));
        graph.add_edge(edge, m);
    }
    if let Some(min_span) = constraint {
        graph.semantic.rank_constraints.push(RankConstraint {
            source: Endpoint::Node(NodeId(0)),
            target: Endpoint::Node(NodeId(links)),
            min_span,
            provenance: None,
        });
    }
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec {
        variant,
        ..CandidateSpec::initial(1)
    };
    let result = solve(
        &cx,
        &Repairs::default(),
        &mut BTreeMap::new(),
        spec,
        None,
        &mut Router::new(request.budget, 8.0),
    )
    .unwrap();
    validate::scene(&graph, &options, &result.scene).unwrap();
    let [a, b] = [0, links].map(|n| result.scene.nodes.iter().find(|p| p.id == NodeId(n)).unwrap().bounds);
    b.y - (a.y + a.height)
}

/// A labeled graph's ordering option is the label-ranked layering (the
/// ordering stage orders the dense one beside it), any other's the dense
/// one; an invisible connector's label does not count.
#[test]
fn a_labeled_graph_has_the_label_ranked_option() {
    let option = |label: bool, visible: bool| {
        let mut graph = MeasuredGraph::default();
        for n in 0..2 {
            graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
        }
        let mut edge = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
        edge.visible = visible;
        let mut m = EdgeMeasurement::new(0);
        if label {
            edge.label = Some("label".into());
            m.label = Some(Size::new(40.0, 16.0));
        }
        graph.add_edge(edge, m);
        let options = LayoutOptions::default();
        let h = Hierarchy::build(&graph, &options).unwrap();
        ordering::option(&graph, &options, &h, &Repairs::default()).variant.label_ranks
    };
    assert!(option(true, true));
    assert!(!option(false, true));
    assert!(!option(true, false));
}

/// A longer labeled link (an authored minimum of two ranks) keeps its extra
/// rank in the label-ranked layering, on top of the rank its label fills
/// (the label shares an item rank, as ELK's label layer).
#[test]
fn a_longer_labeled_link_keeps_its_length_in_the_label_ranked_layering() {
    let labels = Variant { label_ranks: true };
    let (short, long) = (labeled_gap(1, None, labels), labeled_gap(2, None, labels));
    assert!(long > short + 1.0, "{long} against {short}");
}

/// A rank constraint keeps its authored length beside a labeled connector
/// in the label-ranked layering: two ranks are the labeled connector's own
/// (its label fills one), three and four each add one.
#[test]
fn a_rank_constraint_keeps_its_length_in_the_label_ranked_layering() {
    let labels = Variant { label_ranks: true };
    let gaps = [2, 3, 4].map(|c| labeled_gap(1, Some(c), labels));
    assert!((gaps[0] - labeled_gap(1, None, labels)).abs() < 1e-9, "{gaps:?}");
    assert!(gaps[0] < gaps[1] && gaps[1] < gaps[2], "{gaps:?}");
}

/// A constraint longer than its labeled chain gets back only the missing
/// length: two labeled links span four ranks, so a five-rank constraint
/// adds one rank to the chain, not a full rank to every gap.
#[test]
fn a_rank_constraint_gets_back_only_its_missing_length() {
    let labels = Variant { label_ranks: true };
    let rank = labeled_gap(1, Some(3), labels) - labeled_gap(1, Some(2), labels);
    let (free, held) = (labeled_chain_gap(2, 1, None, labels), labeled_chain_gap(2, 1, Some(5), labels));
    assert!((held - free - rank).abs() < 1e-9, "{held} against {free}, rank {rank}");
}

#[test]
fn orderings_are_shared_by_their_whole_input_only() {
    // Two crossing connectors over two layers: one scope, one layering.
    let mut graph = MeasuredGraph::default();
    for n in 0..4 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    for (i, (s, t)) in [(0, 3), (1, 2)].into_iter().enumerate() {
        let edge = Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t)));
        graph.add_edge(edge, EdgeMeasurement::new(i as u32));
    }
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let orders = crate::scope::Orders::default();
    let cx = Component {
        request: &request,
        orders: &orders,
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let entries = |k: usize, variant: Variant| {
        solve(
            &cx,
            &Repairs::default(),
            &mut BTreeMap::new(),
            CandidateSpec {
                variant,
                ..CandidateSpec::initial(k)
            },
            None,
            &mut Router::new(request.budget, 8.0),
        )
        .unwrap();
        orders.len()
    };
    // Other alignments share the reduction.
    assert_eq!(entries(1, Variant::default()), 1);
    assert_eq!(entries(2, Variant::default()), 1);
    assert_eq!(entries(3, Variant::default()), 1);
    // One ranking serves them all, and label ranks without labels too.
    assert_eq!(orders.rankings(), 1);
    let labels = Variant { label_ranks: true };
    entries(1, labels);
    entries(0, Variant::default());
    assert_eq!(orders.rankings(), 1);
}
#[test]
fn channel_repair_reuses_siblings_and_repacks_ancestors() {
    let mut graph = MeasuredGraph::default();
    for id in 0..2 {
        graph.add_group(Group::new(id), GroupMeasurement::new(id));
        for n in id * 2..id * 2 + 2 {
            let mut node = Node::new(n);
            node.parent = Some(GroupId(id));
            graph.add_node(node, NodeMeasurement::new(n, 60.0, 30.0));
        }
        graph.add_edge(
            Edge::new(id, Endpoint::Node(NodeId(id * 2)), Endpoint::Node(NodeId(id * 2 + 1))),
            EdgeMeasurement::new(id),
        );
    }
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let mut repairs = Repairs::default();
    let mut cache = BTreeMap::new();
    solve(
        &cx,
        &repairs,
        &mut cache,
        CandidateSpec::initial(0),
        None,
        &mut Router::new(request.budget, 8.0),
    )
    .unwrap();
    let before = cache.clone();
    let changed = h.scope(Some(GroupId(0)));
    let sibling = h.scope(Some(GroupId(1)));
    repairs.apply(
        &h,
        &LayoutFeedback::NeedSpace(SpaceDemand {
            scope: changed,
            additional: 80.0,
            target: SpaceTarget::RankGap { after_rank: 0 },
            reason: "test channel demand".into(),
        }),
    );
    let result = solve(
        &cx,
        &repairs,
        &mut cache,
        CandidateSpec::initial(0),
        None,
        &mut Router::new(request.budget, 8.0),
    )
    .unwrap();
    assert_eq!(before[&sibling], cache[&sibling]);
    assert!((cache[&changed].size.height - before[&changed].size.height - 80.0).abs() < 1e-6);
    assert_eq!(result.metrics.reused_repair_scopes, 1);
    assert!(repairs.dirty.contains(&ScopeId(0)));
    repairs.apply(
        &h,
        &LayoutFeedback::NeedTopologyRevision(TopologyDemand {
            scope: changed,
            edge: Some(EdgeId(0)),
            reason: "test attachment demand".into(),
        }),
    );
    assert_ne!(repairs.terminal_side(changed, EdgeId(0), Side::Bottom), Side::Bottom);
    assert_eq!(repairs.terminal_side(sibling, EdgeId(1), Side::Bottom), Side::Bottom);
}
/// An initial round validates lazily (`Selection::initial_round`) and chooses
/// the best valid solve, preserving the first candidate on a geometry tie.
#[test]
fn lazy_validation_chooses_as_validating_every_solve() {
    // K(3,3): its two layers cannot be ordered without crossings.
    let mut graph = MeasuredGraph::default();
    for n in 0..6 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    for s in 0..3u32 {
        for t in 3..6u32 {
            let id = s * 3 + t - 3;
            graph.add_edge(
                Edge::new(id, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
                EdgeMeasurement::new(id),
            );
        }
    }
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let candidate = |k| {
        solve(
            &cx,
            &Repairs::default(),
            &mut BTreeMap::new(),
            CandidateSpec::initial(k),
            None,
            &mut Router::new(request.budget, 8.0),
        )
        .unwrap()
    };
    let mut a = candidate(1);
    let mut b = a.clone();
    b.metrics.declaration_displacement += 1;
    b.metrics.route_length += 10.0;
    a.diagnostics.push(Diagnostic::new("first", "stable tie"));
    let invalid = |mut c: Candidate, crossings: usize| {
        c.scene.nodes[0].bounds = c.scene.nodes[1].bounds;
        c.metrics.crossings = crossings;
        assert!(crate::validate::scene(&graph, &options, &c.scene).is_err());
        c
    };
    let best = invalid(candidate(3), 0);
    let worst = invalid(candidate(0), usize::MAX);
    for exact in [false, true] {
        let mut selection = Selection::new(&request);
        let outcomes = [&best, &a, &b, &worst]
            .into_iter()
            .map(|c| Ok(Unchecked::new(c.clone(), false)))
            .collect();
        let errors = selection.initial_round(outcomes, exact).unwrap();
        assert!(errors.iter().all(|e| matches!(e, LayoutError::InvalidGeometry(_))));
        assert_eq!(errors.len(), if exact { 2 } else { 1 });
        let winner = selection.winner.unwrap();
        assert_eq!(winner.diagnostics, a.diagnostics);
        assert_eq!(winner.metrics.route_length, a.metrics.route_length);
    }
}
#[test]
fn the_bending_floor_shrinks_a_crowded_rank_gap() {
    // Twenty straight connectors between two layers: no bending demand, so
    // the gap's tracks come from the connectors crossing it.
    let mut graph = MeasuredGraph::default();
    for n in 0..40 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    for i in 0..20 {
        graph.add_edge(
            Edge::new(i, Endpoint::Node(NodeId(i)), Endpoint::Node(NodeId(i + 20))),
            EdgeMeasurement::new(i),
        );
    }
    // Order constraints join the chains into one component without adding
    // a connector across the gap.
    for i in 0..19 {
        graph.semantic.order_constraints.push(OrderConstraint {
            before: Endpoint::Node(NodeId(i)),
            after: Endpoint::Node(NodeId(i + 1)),
            provenance: None,
        });
    }
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let top = |scene: &LayoutScene, n: u32| {
        let node = scene.nodes.iter().find(|p| p.id == NodeId(n));
        node.unwrap().bounds.y
    };
    let gap = |track_floor: crate::select::TrackFloor| {
        let result = solve(
            &cx,
            &Repairs::default(),
            &mut BTreeMap::new(),
            CandidateSpec {
                track_floor,
                ..CandidateSpec::initial(1)
            },
            None,
            &mut Router::new(request.budget, 8.0),
        )
        .unwrap();
        validate::scene(&graph, &options, &result.scene).unwrap();
        top(&result.scene, 20) - top(&result.scene, 0)
    };
    use crate::select::TrackFloor;
    let spanning = gap(TrackFloor::Spanning);
    // The bending floor reserves nothing for straight connectors.
    let bending = gap(TrackFloor::Bending);
    assert!(bending < spanning);
    // The attempt routes its order with the bending floor; a single
    // candidate keeps the spanning one.
    let laid = |candidates: u32| {
        let mut request = LayoutRequest::new(&graph, &options);
        request.budget.candidates = candidates;
        let scene = crate::layout(request).unwrap().scene;
        top(&scene, 20) - top(&scene, 0)
    };
    assert!((laid(4) - bending).abs() < 1e-9);
    assert!((laid(1) - spanning).abs() < 1e-9);
}

#[test]
fn a_sparse_gap_reserves_room_for_its_predicted_tracks() {
    // Eight sources, each linked to three hubs by a labeled connector: 24
    // connectors cross the gap between the sources and their labels, each
    // short and beside its neighbours, so few tracks are predicted there.
    let mut graph = MeasuredGraph::default();
    for n in 0..11 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 120.0, 40.0));
    }
    for s in 0..8 {
        for t in 0..3 {
            let id = s * 3 + t;
            let mut edge = Edge::new(id, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(8 + t)));
            edge.label = Some("label".into());
            let mut m = EdgeMeasurement::new(id);
            m.label = Some(Size::new(28.0, 16.0));
            graph.add_edge(edge, m);
        }
    }
    let options = LayoutOptions::default();
    let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    validate::scene(&graph, &options, &result.scene).unwrap();
    let sources = result
        .scene
        .nodes
        .iter()
        .filter(|p| p.id.0 < 8)
        .map(|p| p.bounds.bottom())
        .fold(f64::MIN, f64::max);
    let labels = result.scene.labels.iter().map(|l| l.bounds.y).fold(f64::MAX, f64::min);
    // Most of them bend a little and two tracks are predicted: one track per
    // two bending connectors made the gap 144 px (eight tracks of two
    // clearances, 8 px each, and two clearances for the layers); the capped
    // floor reserves five (96 px).
    let gap = labels - sources;
    assert!((gap - 96.0).abs() < 1e-9, "gap {gap}");
}

/// A layout's routed solves: the attempt routes its order in its first
/// alignment, a second only where that one routes more crossings than the
/// order predicted (`finish::route`); a single candidate once.
#[test]
fn an_attempt_routes_a_well_judged_order_once() {
    // A chain: no crossings, in the order or routed.
    let mut graph = MeasuredGraph::default();
    for n in 0..4 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    for i in 0..3 {
        graph.add_edge(
            Edge::new(i, Endpoint::Node(NodeId(i)), Endpoint::Node(NodeId(i + 1))),
            EdgeMeasurement::new(i),
        );
    }
    let options = LayoutOptions::default();
    let solves = |candidates: u32| {
        let mut request = LayoutRequest::new(&graph, &options);
        request.budget.candidates = candidates;
        let m = crate::layout(request).unwrap().metrics;
        m.candidates
    };
    assert_eq!(solves(4), 1);
    assert_eq!(solves(2), 1);
    assert_eq!(solves(1), 1);
}
/// Three chains 0 -> 1 -> 2 with long edges past the middle nodes, across
/// the chains and back, and a loop; every other connector requests a side
/// at one end, so some need a grid search (`solve_chains`).
fn crossing_chains() -> MeasuredGraph {
    let mut graph = MeasuredGraph::default();
    for n in 0..9 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    let edges = [
        (0, 1),
        (1, 2),
        (3, 4),
        (4, 5),
        (6, 7),
        (7, 8),
        (0, 2),
        (3, 5),
        (6, 8),
        (0, 8),
        (6, 2),
        (3, 8),
        (0, 5),
        (2, 0),
        (8, 3),
        (5, 6),
        (4, 4),
    ];
    for (i, (s, t)) in edges.into_iter().enumerate() {
        let mut edge = Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t)));
        // A loop cannot request sides.
        if s != t {
            if i % 2 == 0 {
                edge.source_side = Some(Side::Left);
            } else {
                edge.target_side = Some(Side::Right);
            }
        }
        graph.add_edge(edge, EdgeMeasurement::new(i as u32));
    }
    graph
}
/// `crossing_chains` solved in alignment 1 with `budget`: the result and
/// its router.
fn solve_chains(budget: WorkBudget) -> (Result<Candidate, LayoutError>, Router) {
    let graph = crossing_chains();
    let options = LayoutOptions::default();
    let mut request = LayoutRequest::new(&graph, &options);
    request.budget = budget;
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let mut router = Router::new(request.budget, 8.0);
    let solved = solve(
        &cx,
        &Repairs::default(),
        &mut BTreeMap::new(),
        CandidateSpec::initial(1),
        None,
        &mut router,
    );
    (solved, router)
}
#[test]
fn a_routed_solve_leaves_its_router_without_search_tables() {
    let (solved, router) = solve_chains(WorkBudget::default());
    solved.unwrap();
    // The counters the selection reads stay.
    assert!(router.expanded > 0);
    assert_eq!(router.scratch_capacity(), 0);
}
#[test]
fn a_failed_routing_releases_its_tables_and_keeps_its_record() {
    // Too few expansions for the grid searches: routing fails after
    // searching.
    let (solved, router) = solve_chains(WorkBudget {
        search_expansions: 100,
        ..WorkBudget::default()
    });
    assert!(matches!(solved, Err(LayoutError::BudgetExhausted(_))));
    assert_eq!(router.expanded, 100);
    assert_eq!(router.scratch_capacity(), 0);
    // With the feature `attribution`, the partial record of the failure
    // outlives the release.
    assert_eq!(
        router.probe.get().map(|p| p.partial.is_some()),
        crate::recorder::RECORDING.then_some(true)
    );
}

/// A small graph for `portals_face_before_placement_as_placed_ranks_do`:
/// nodes and groups by id (a group's parent and direction), labeled edges.
struct Small {
    graph: MeasuredGraph,
}
impl Small {
    fn new() -> Self {
        Self {
            graph: MeasuredGraph::default(),
        }
    }
    fn node(mut self, id: u32, parent: Option<u32>) -> Self {
        let mut node = Node::new(id);
        node.parent = parent.map(GroupId);
        self.graph.add_node(node, NodeMeasurement::new(id, 60.0, 30.0));
        self
    }
    fn group(mut self, id: u32, parent: Option<u32>, direction: Option<Direction>) -> Self {
        let mut group = Group::new(id);
        group.parent = parent.map(GroupId);
        group.direction = direction;
        self.graph.add_group(group, GroupMeasurement::new(id));
        self
    }
    fn edge(mut self, source: Endpoint, target: Endpoint, label: bool) -> Self {
        let id = self.graph.semantic.edges.len() as u32;
        let mut edge = Edge::new(id, source, target);
        let mut m = EdgeMeasurement::new(id);
        if label {
            edge.label = Some("label".into());
            m.label = Some(Size::new(40.0, 16.0));
        }
        self.graph.add_edge(edge, m);
        self
    }
}

/// `graph` in a lane (`model::in_lane`).
fn in_lane(graph: &MeasuredGraph) -> MeasuredGraph {
    crate::model::in_lane(graph, 999)
}

/// `graph` with the default options (nested groups), and [`in_lane`] in
/// lane mode (open groups).
fn in_modes(graph: &MeasuredGraph) -> [(MeasuredGraph, LayoutOptions); 2] {
    [
        (graph.clone(), LayoutOptions::default()),
        (
            in_lane(graph),
            LayoutOptions {
                lanes: true,
                ..LayoutOptions::default()
            },
        ),
    ]
}

/// The sides closed children's portals face by their scope's ranks before
/// placement (`scope::portal_faces`) are the sides the placed ranks give
/// (`attach::assign_portals` asserts it in debug builds, which every layout
/// here runs through), and the cases that should decide a side do.
#[test]
fn portals_face_before_placement_as_placed_ranks_do() {
    let (n, g) = (|i| Endpoint::Node(NodeId(i)), |i| Endpoint::Group(GroupId(i)));
    let lr = Some(Direction::Right);
    // (name, graph, nested (else in a lane), wrap, portals that get a side at least).
    let cases: Vec<(&str, Small, bool, bool, usize)> = vec![
        // A feedback edge into a group (an endpoint portal) and a forward one.
        (
            "feedback",
            Small::new()
                .group(100, None, None)
                .node(1, Some(100))
                .node(2, None)
                .node(3, None)
                .edge(n(2), g(100), false)
                .edge(g(100), n(3), false)
                .edge(n(3), g(100), false),
            false,
            false,
            3,
        ),
        // An open group (`x --> a` crosses its border) as the other end of
        // a closed group's portals, one of them a feedback edge (`O --> C`
        // with `C --> a`): faced by the open group's first rank.
        (
            "open",
            Small::new()
                .group(100, None, None)
                .group(101, None, None)
                .node(1, Some(100))
                .node(2, None)
                .node(3, Some(101))
                .edge(n(2), n(1), false)
                .edge(g(101), n(1), false)
                .edge(g(100), g(101), false),
            false,
            false,
            2,
        ),
        // Two closed siblings linked to each other: both portals.
        (
            "siblings",
            Small::new()
                .group(100, None, None)
                .group(101, None, None)
                .node(1, Some(100))
                .node(2, Some(101))
                .edge(g(100), g(101), true),
            false,
            false,
            4,
        ),
        // The other end inside another closed group (two transit portals),
        // and a group endpoint against a transit portal.
        (
            "transit",
            Small::new()
                .group(100, None, None)
                .group(101, None, lr)
                .node(1, Some(100))
                .node(2, Some(101))
                .node(3, Some(101))
                .edge(n(1), n(2), false)
                .edge(g(100), n(3), true)
                .edge(n(3), n(1), false),
            true,
            false,
            4,
        ),
        // Three closed levels: the innermost portal's other end is the
        // middle scope's own boundary there (no entry), the outer portal
        // faces the outside node.
        (
            "levels",
            Small::new()
                .group(100, None, None)
                .group(101, Some(100), None)
                .group(102, Some(101), None)
                .node(1, Some(102))
                .node(2, None)
                .node(3, Some(100))
                .edge(n(2), n(1), false)
                .edge(n(3), n(1), true),
            true,
            false,
            1,
        ),
        // A wrapping scope (isolated members, a direction, no linked border)
        // whose closed child has portals.
        (
            "wrapping",
            Small::new()
                .group(100, None, lr)
                .group(101, Some(100), None)
                .node(1, Some(101))
                .node(2, Some(100))
                .node(3, Some(100))
                .node(4, Some(100))
                .node(5, Some(100))
                .node(6, Some(100))
                .edge(n(2), g(101), false)
                .edge(g(101), n(3), true),
            false,
            true,
            2,
        ),
    ];
    for (name, small, nested, wrap, at_least) in cases {
        let mut graph = small.graph;
        if name == "siblings" {
            // A same-rank class whose member is a portal's other end.
            for id in [9, 10] {
                graph.add_node(Node::new(id), NodeMeasurement::new(id, 60.0, 30.0));
            }
            for (s, t) in [(n(9), g(100)), (n(10), g(101))] {
                let id = graph.semantic.edges.len() as u32;
                graph.add_edge(Edge::new(id, s, t), EdgeMeasurement::new(id));
            }
            graph.semantic.same_rank_constraints.push(SameRankConstraint {
                first: n(9),
                second: n(10),
                provenance: None,
            });
        }
        let (graph, options) = in_modes(&graph)[usize::from(!nested)].clone();
        let options = LayoutOptions {
            wrap_isolated: wrap,
            ..options
        };
        let request = LayoutRequest::new(&graph, &options);
        let h = Hierarchy::build(&graph, &options).unwrap();
        assert_eq!(h.scopes.iter().any(|s| s.wraps), wrap, "{name}");
        let cx = Component {
            request: &request,
            orders: &crate::scope::Orders::default(),
            h: &h,
            validation: crate::components::Validation::Each,
            scratch: Default::default(),
        };
        let placed = solve::place(&cx, &Repairs::default(), None, CandidateSpec::initial(0), None).unwrap();
        assert!(placed.faces.len() >= at_least, "{name}: {:?}", placed.faces);
        // Every candidate (label ranks among them) through `assign_portals`.
        let result = crate::layout(LayoutRequest::new(&graph, &options)).expect(name);
        validate::scene(&graph, &options, &result.scene).unwrap();
    }
}

/// A closed group 10 (padding 24, an optional 100 x 24 title) holding node
/// 0 (60 x 30), and `fan` nodes outside, each linked to node 0 (`inward`:
/// into it; `visible`: drawn), all in a downward flow.
fn border_fan(fan: u32, title: bool, inward: bool, visible: bool) -> MeasuredGraph {
    let mut graph = MeasuredGraph::default();
    let group = Group::new(10);
    let mut m = GroupMeasurement::new(10);
    m.padding = crate::geometry::Insets::uniform(24.0);
    m.title = title.then(|| Size::new(100.0, 24.0));
    graph.add_group(group, m);
    let mut inner = Node::new(0);
    inner.parent = Some(GroupId(10));
    graph.add_node(inner, NodeMeasurement::new(0, 60.0, 30.0));
    for i in 1..=fan {
        graph.add_node(Node::new(i), NodeMeasurement::new(i, 40.0, 30.0));
        let (s, t) = (Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(i)));
        let mut edge = Edge::new(i, s, t);
        if inward {
            edge = Edge::new(i, t, s);
        }
        edge.visible = visible;
        graph.add_edge(edge, EdgeMeasurement::new(i));
    }
    graph
}

/// Nodes 2 and 3 share both an upstream source (4) and a downstream sink (5).
#[test]
fn members_follow_the_port_order_when_both_fans_agree() {
    let n = |id| Endpoint::Node(NodeId(id));
    let graph = Small::new()
        .group(10, None, None)
        .group(20, None, None)
        .group(30, None, None)
        .node(0, Some(20))
        .node(1, Some(20))
        .node(2, Some(20))
        .node(3, Some(20))
        .node(4, Some(10))
        .node(5, Some(30))
        .edge(n(3), n(5), false)
        .edge(n(0), n(5), true)
        .edge(n(4), n(3), false)
        .edge(n(4), n(1), false)
        .edge(n(2), n(5), false)
        .edge(n(1), n(5), true)
        .edge(n(4), n(2), false)
        .edge(n(3), n(4), false)
        .graph;
    let options = LayoutOptions {
        node_spacing: 50.0,
        rank_spacing: 50.0,
        wrap_isolated: true,
        ..LayoutOptions::default()
    };
    let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    let routes = &result.scene.edges;
    for (a, b) in [(0, 4), (2, 6)] {
        assert_eq!(crate::geometry::route_crossings(&routes[a].points, &routes[b].points), 0);
    }
}

/// Places `graph` in alignment `k`; the closed group 10's geometry.
fn group_geometry(graph: &MeasuredGraph, options: &LayoutOptions, k: usize) -> ScopeGeometry {
    let request = LayoutRequest::new(graph, options);
    let h = Hierarchy::build(graph, options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec::initial(k);
    let mut placed = solve::place(&cx, &Repairs::default(), None, spec, None).unwrap();
    placed.geometries.remove(&h.scope(Some(GroupId(10)))).unwrap()
}

/// A fan of border ports wider than the group's member keeps distinct
/// places on the border in every alignment: the content spans the ports
/// across the flow, so none is clamped onto the box's edge.
#[test]
fn a_fan_of_border_ports_keeps_distinct_places() {
    let graph = border_fan(20, false, false, true);
    for k in 0..4 {
        let g = group_geometry(&graph, &LayoutOptions::default(), k);
        assert_eq!(g.border_ports.len(), 20, "alignment {k}");
        let mut x: Vec<f64> = g.border_ports.values().map(|p| p.x).collect();
        x.sort_by(f64::total_cmp);
        assert!(x[0] > 0.0 && x[19] < 1.0, "alignment {k}: {x:?}");
        assert!(x.windows(2).all(|w| w[1] - w[0] > 1e-6), "alignment {k}: {x:?}");
    }
}

/// A fan of marked transits from a member alone on its rank packs its
/// border ports a clearance each apart, as portal assignment keeps them,
/// not their markers apart too: those stretched the box across its flow far
/// beyond the member (jdi #372). Beside another member on that rank the
/// ports keep their markers apart.
#[test]
fn border_ports_of_a_lone_members_fan_pack_by_their_clearance() {
    let marked = |graph: &mut MeasuredGraph| {
        for edge in &mut graph.edges {
            edge.target_marker = Marker {
                length: 14.5,
                width: 14.0,
                stacks: true,
            };
        }
    };
    let gaps = |graph: &MeasuredGraph, k: usize| {
        let g = group_geometry(graph, &LayoutOptions::default(), k);
        assert_eq!(g.border_ports.len(), 6, "alignment {k}");
        let mut x: Vec<f64> = g.border_ports.values().map(|p| p.x * g.size.width).collect();
        x.sort_by(f64::total_cmp);
        x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()
    };
    let c = LayoutOptions::default().edge_clearance;
    let mut lone = border_fan(6, false, false, true);
    marked(&mut lone);
    let mut beside = lone.clone();
    let mut sibling = Node::new(100);
    sibling.parent = Some(GroupId(10));
    beside.add_node(sibling, NodeMeasurement::new(100, 60.0, 30.0));
    for k in 0..4 {
        let fan = gaps(&lone, k);
        assert!(fan.iter().all(|g| (g - 2.0 * c).abs() < 1e-6), "alignment {k}: {fan:?}");
        let kept = gaps(&beside, k);
        assert!(kept.iter().all(|&g| g >= 14.0 + 2.0 * c - 1e-6), "alignment {k}: {kept:?}");
    }
}

/// A straight transit takes no room beyond the padding and the perimeter
/// the group keeps anyway; a fan wider than its member's side (whose ports
/// cannot all line up with their docks) takes its tracks.
#[test]
fn border_room_grows_only_for_bending_connectors() {
    let options = LayoutOptions::default();
    let c = options.edge_clearance;
    let kept = 30.0 + 2.0 * (24.0 + 3.0 * c);
    let straight = group_geometry(&border_fan(1, false, false, true), &options, 0);
    assert_eq!(straight.border_ports.len(), 1);
    assert!((straight.size.height - kept).abs() < 1e-6, "{:?}", straight.size);
    let bending = group_geometry(&border_fan(6, false, false, true), &options, 0);
    assert_eq!(bending.border_ports.len(), 6);
    assert!(bending.size.height > kept + c, "{:?}", bending.size);
}

/// An invisible link draws nothing: it gets no border port and no room.
#[test]
fn an_invisible_transit_takes_no_border_port() {
    let options = LayoutOptions::default();
    let hidden = group_geometry(&border_fan(4, false, false, false), &options, 0);
    assert!(hidden.border_ports.is_empty());
    let alone = group_geometry(&border_fan(0, false, false, true), &options, 0);
    assert_eq!(hidden.size, alone.size);
}

/// Border ports under a titled top: the title floats beside them, the
/// portals keep their places, and routing plans every corridor through the
/// border (`routing::plan::border_end`), without the general search.
#[test]
fn a_titled_top_keeps_its_border_ports_beside_the_title() {
    let graph = border_fan(3, true, true, true);
    let options = LayoutOptions::default();
    let c = options.edge_clearance;
    for k in 0..4 {
        let g = group_geometry(&graph, &options, k);
        assert_eq!(g.border_ports.len(), 3, "alignment {k}");
        let title = g.title.expect("a title");
        for p in g.border_ports.values() {
            let x = p.x * g.size.width;
            assert!(
                x <= title.x - c || x >= title.right() + c,
                "alignment {k}: port at {x} under the title {title:?}"
            );
        }
    }
    let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    crate::validate::scene(&graph, &options, &result.scene).unwrap();
    let routing = &result.metrics.routing;
    assert_eq!(routing.search, 0, "{routing:?}");
    let group = result.scene.groups.iter().find(|g| g.id == GroupId(10)).unwrap();
    let title = group.title.unwrap();
    for portal in result.scene.portals.iter().filter(|p| p.group == GroupId(10)) {
        assert_eq!(portal.side, Side::Top);
        let x = portal.position.x;
        assert!(x <= title.x || x >= title.right(), "{portal:?} {title:?}");
    }
}

/// `border_fan(1, ..)` (one link into the group's member, a border port on
/// the top) plus `targets` nodes above, each linked to the group itself:
/// those portals have no inner end, so no place of their own.
fn border_port_beside_group_targets(targets: u32) -> MeasuredGraph {
    let mut graph = border_fan(1, false, true, true);
    for i in 2..2 + targets {
        graph.add_node(Node::new(i), NodeMeasurement::new(i, 40.0, 30.0));
        let edge = Edge::new(i, Endpoint::Node(NodeId(i)), Endpoint::Group(GroupId(10)));
        graph.add_edge(edge, EdgeMeasurement::new(i));
    }
    graph
}

/// The closed group 10's portal of `edge` in `scene`.
fn group_portal(scene: &LayoutScene, edge: u32) -> &PortalPlacement {
    (scene.portals.iter()).find(|p| p.group == GroupId(10) && p.edge == EdgeId(edge)).unwrap()
}

/// `graph`'s single component solved in alignment `k` with aligned
/// attachments and the bending track floor, as the finish routes an order
/// (`ordering::finishing`), validated.
fn solved_in(graph: &MeasuredGraph, options: &LayoutOptions, k: usize) -> Candidate {
    let request = LayoutRequest::new(graph, options);
    let h = Hierarchy::build(graph, options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = ordering::finishing(CandidateSpec::initial(k), k);
    solve(
        &cx,
        &Repairs::default(),
        &mut BTreeMap::new(),
        spec,
        None,
        &mut Router::new(request.budget, options.edge_clearance),
    )
    .unwrap()
}

/// A side's peers without a place (edges to the group itself) leave the
/// border port beside them where the child's layering put it
/// (`attach::keep_border_places`); they share the free run after it (the
/// shared key puts the port first). The alignment, the fallback, would
/// pull the port toward their wanted places. Both alignments the finish
/// routes first.
#[test]
fn a_border_port_keeps_its_place_beside_peers_without_one() {
    let graph = border_port_beside_group_targets(2);
    // At the spacing before 2026-12-07: the group is then wide enough for
    // both peers beside the port (at the tighter default it is not, and
    // every peer moves the least, `attach::nearest_border_places`).
    let options = LayoutOptions {
        node_spacing: 32.0,
        rank_spacing: 48.0,
        component_spacing: 48.0,
        ..LayoutOptions::default()
    };
    for k in [0, 1] {
        let full = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
        let result = solved_in(&graph, &options, k);
        let group = (result.scene.groups.iter()).find(|g| g.id == GroupId(10)).unwrap();
        let b = group.bounds;
        let g = group_geometry(&graph, &options, k);
        let port = group_portal(&result.scene, 1);
        let at = g.border_ports[&port.id].x;
        assert_eq!(port.side, Side::Top);
        assert!(
            (port.position.x - (b.x + at * b.width)).abs() < 1e-6,
            "alignment {k}: {port:?} {at:?} {b:?}"
        );
        // Both to its right, their lines apart from it (a later step can
        // still move an end at the group itself along the side).
        let c = options.edge_clearance;
        for (e, scene) in [2, 3].into_iter().flat_map(|e| [(e, &result.scene), (e, &full.scene)]) {
            let port = group_portal(scene, 1);
            let x = group_portal(scene, e).position.x;
            assert!(x - port.position.x >= 2.0 * c - 1e-6, "alignment {k}: edge {e} at {x}");
        }
    }
}

/// Border ports move onto their inner docks' lines, in order, a separation
/// from their neighbours or within a pixel of it (`attach::onto_docks`).
#[test]
fn border_ports_move_onto_their_inner_docks_where_they_fit() {
    use crate::attach::onto_docks;
    let id = |f: f64| f;
    let places = [(Some(0.3), 0.3), (None, 0.0), (Some(0.5), 0.5), (Some(0.7), 0.7)];
    // The first moves freely; the second would stand 0.05 from the first
    // (0.1 needed): 5 px off on a 100 px axis, it stays; the third moves
    // to 0.6, half a pixel short of its dock.
    let docks = [Some(0.35), None, Some(0.4), Some(0.595)];
    let out = onto_docks(&places, &docks, 0.1, 100.0, id, id);
    let want = [Some(0.35), None, Some(0.5), Some(0.6)];
    assert!(
        out.iter()
            .zip(want)
            .all(|(p, w)| p.0.zip(w).is_none_or(|(a, b)| (a - b).abs() < 1e-9) && p.0.is_some() == w.is_some()),
        "{out:?}"
    );
    // Off the side, or a port without a dock: nothing moves.
    let out = onto_docks(&places, &[Some(-0.1), None, None, None], 0.1, 100.0, id, id);
    assert_eq!(out, places);
    // A dock under a top title (the axis skips [40, 60] of 100 px): the
    // port beside the title stays rather than move to the title's edge.
    let axis = crate::docks::PortAxis::new(100.0, Some((40.0, 60.0)));
    let places = [(Some(0.7), axis.to_virtual(0.7))];
    let out = onto_docks(
        &places,
        &[Some(0.5)],
        0.1,
        axis.virtual_length(),
        |f| axis.to_virtual(f),
        |f| axis.to_real(f),
    );
    assert_eq!(out, places);
}

/// A border port exactly a margin beside a top title (where
/// `position::floated_title` may float the title) lies beside the axis's
/// hole on either side: its place maps back to itself, so the side keeps its
/// border ports rather than realigning every one.
#[test]
fn border_ports_a_margin_beside_the_title_keep_their_places() {
    use crate::attach::keep_border_places;
    let title = Rect::new(40.0, 0.0, 20.0, 10.0);
    let axis = crate::docks::PortAxis::top(100.0, Some(title), 0.0, 5.0);
    // The hole's two edges meet on the virtual axis, but the ports beside
    // them lie the title apart on the side: each alone, and both at once.
    for edges in [&[0.35][..], &[0.65], &[0.35, 0.65]] {
        let places: Vec<_> = [&[0.1][..], edges, &[0.9]]
            .concat()
            .into_iter()
            .map(|f| (Some(f), axis.to_virtual(f)))
            .collect();
        let kept = keep_border_places(&places, 0.05, 0.05, 100.0 / axis.virtual_length(), |f| axis.to_real(f)).expect("kept");
        for (&(real, _), &at) in places.iter().zip(&kept) {
            assert!((axis.to_real(at) - real.unwrap()).abs() < 1e-9, "{kept:?}");
        }
    }
    // Inside the margin, the port lies in the hole: the side realigns.
    let inside = [(Some(0.64), axis.to_virtual(0.64))];
    assert_eq!(
        keep_border_places(&inside, 0.05, 0.05, 100.0 / axis.virtual_length(), |f| axis.to_real(f)),
        None
    );
}

/// Where the places do not fit as they are, the peers move the least to
/// lie `spacing` apart: a crowded run pushes its neighbours aside, and the
/// places far from it stay (`attach::nearest_border_places`).
#[test]
fn a_crowded_run_moves_only_its_neighbours() {
    use crate::attach::{keep_border_places, nearest_border_places};
    let crowded = [
        (Some(0.1), 0.1),
        (Some(0.4), 0.4),
        (None, 0.0),
        (None, 0.0),
        (Some(0.5), 0.5),
        (Some(0.9), 0.9),
    ];
    assert_eq!(keep_border_places(&crowded, 0.1, 0.1, 1.0, |f| f), None);
    let out = nearest_border_places(&crowded, 0.1).expect("placed");
    let expected = [0.1, 0.3, 0.4, 0.5, 0.6, 0.9];
    assert!(out.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-9), "{out:?}");
}

/// The rule itself: kept places stay, each free run is shared evenly by
/// the peers without a place in it, and a run too short (or a kept place
/// off the side, or two kept places too close) keeps nothing.
#[test]
fn peers_without_a_place_share_the_free_runs_evenly() {
    use crate::attach::keep_border_places;
    let id = |f: f64| f;
    let close = |a: Option<Vec<f64>>, b: &[f64]| {
        let a = a.expect("kept");
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    };
    let kept = [(Some(0.4), 0.4), (None, 0.0), (Some(0.6), 0.6), (None, 0.0)];
    let out = keep_border_places(&kept, 0.1, 0.1, 1.0, id);
    assert!(close(out, &[0.4, 0.5, 0.6, 0.8]));
    let leading = [(None, 0.0), (None, 0.0), (Some(0.9), 0.9)];
    assert!(close(keep_border_places(&leading, 0.1, 0.2, 1.0, id), &[0.3, 0.6, 0.9]));
    // Two peers between kept places 0.1 apart: no room.
    let crowded = [(Some(0.4), 0.4), (None, 0.0), (None, 0.0), (Some(0.5), 0.5)];
    assert_eq!(keep_border_places(&crowded, 0.1, 0.1, 1.0, id), None);
    assert_eq!(keep_border_places(&[(Some(0.4), 0.4), (Some(0.45), 0.45)], 0.1, 0.1, 1.0, id), None);
    assert_eq!(keep_border_places(&[(Some(1.2), 1.2)], 0.1, 0.1, 1.0, id), None);
    // Kept places need only `separation`, free slots `spacing`.
    let near = [(Some(0.5), 0.5), (Some(0.55), 0.55)];
    assert!(close(keep_border_places(&near, 0.05, 0.1, 1.0, id), &[0.5, 0.55]));
    // A step of 0.075, between the two: no room for the free slot.
    let between = [(Some(0.5), 0.5), (None, 0.0), (Some(0.65), 0.65)];
    assert_eq!(keep_border_places(&between, 0.05, 0.1, 1.0, id), None);
    assert!(close(keep_border_places(&between, 0.05, 0.07, 1.0, id), &[0.5, 0.575, 0.65]));
    // The kept places are checked through `to_real` (the virtual axis
    // beside a top title): a real place must be where its virtual one maps.
    let half = |f: f64| f / 2.0;
    let virtual_places = [(Some(0.2), 0.4), (None, 0.0)];
    assert!(close(keep_border_places(&virtual_places, 0.1, 0.1, 2.0, half), &[0.4, 0.7]));
    assert_eq!(keep_border_places(&[(Some(0.4), 0.4)], 0.1, 0.1, 2.0, half), None);
}

/// A closed group's portal toward an open group (the portal rule):
/// `X --> Y` with Y open and its first member on X's
/// rank. The arc to Y's anchor ranks Y after X, so the portal faces by the
/// ranks (`spacing::PortalFace::Side`), also with a feedback edge back
/// into X; a portal beside its group (`PortalFace::Beside`) arises only
/// where the faces are empty (`scope::model_crossings`,
/// `scope::portal_faces`), and there `ordering::port_offsets` files it by
/// the open group's place in the layer, as docking keeps it. Nested and in
/// a lane it lays out and validates (`attach::assign_portals` asserts the sides).
#[test]
fn a_portal_toward_an_open_group_on_its_rank_faces_by_the_ranks() {
    let (n, g) = (|i| Endpoint::Node(NodeId(i)), |i| Endpoint::Group(GroupId(i)));
    // X (100, closed: a declared direction, linked by its border only)
    // holds 1; Y (101, open: `0 --> 2` crosses its border) holds 2 and 3,
    // 2 on X's rank. `X --> Y` joins them on that rank.
    let small = Small::new()
        .group(100, None, Some(Direction::Right))
        .group(101, None, None)
        .node(0, None)
        .node(1, Some(100))
        .node(2, Some(101))
        .node(3, Some(101))
        .edge(n(0), g(100), false)
        .edge(n(0), n(2), false)
        .edge(n(2), n(3), false)
        .edge(g(100), g(101), false)
        .edge(n(3), g(100), false);
    for (graph, options) in &in_modes(&small.graph) {
        let request = LayoutRequest::new(graph, options);
        let h = Hierarchy::build(graph, options).unwrap();
        let cx = Component {
            request: &request,
            orders: &crate::scope::Orders::default(),
            h: &h,
            validation: crate::components::Validation::Each,
            scratch: Default::default(),
        };
        let placed = solve::place(&cx, &Repairs::default(), None, CandidateSpec::initial(0), None).unwrap();
        let portal = (h.portals.iter()).find(|p| p.group == GroupId(100) && p.edge == EdgeId(3)).unwrap();
        let face = crate::spacing::portal_face(&h, &Repairs::default(), &placed.faces, portal);
        assert_eq!(face, crate::spacing::PortalFace::Side(Side::Bottom), "lanes {}", options.lanes);
        let result = crate::layout(LayoutRequest::new(graph, options)).unwrap();
        validate::scene(graph, options, &result.scene).unwrap();
    }
}

/// An invisible edge from an open group to the outside of its open parent
/// (fuzz seed 77, shrunk): in shared layers (a lane) its segment still
/// anchors on the open group (`layering::anchor_open_ends`; only border
/// ports skip invisible edges), so the scene covers the scope plan's portals,
/// nested and in a lane.
#[test]
fn an_invisible_edge_from_an_open_group_keeps_its_portal() {
    let (n, g) = (|i| Endpoint::Node(NodeId(i)), |i| Endpoint::Group(GroupId(i)));
    // X (101) holds 1 and Y (102) with 2; `0 --> 2` enters both,
    // `Y ~~~ 3` leaves both, `1 --> X` ends on X itself.
    let mut small = Small::new()
        .group(101, None, None)
        .group(102, Some(101), None)
        .node(0, None)
        .node(1, Some(101))
        .node(2, Some(102))
        .node(3, None)
        .edge(n(0), n(2), false)
        .edge(g(102), n(3), false)
        .edge(n(1), g(101), false);
    small.graph.semantic.edges[1].visible = false;
    for (graph, options) in &in_modes(&small.graph) {
        let result = crate::layout(LayoutRequest::new(graph, options)).unwrap_or_else(|e| panic!("lanes {}: {e:?}", options.lanes));
        validate::scene(graph, options, &result.scene).unwrap();
    }
}

/// The placements of `graph`'s single component in alignment 0 with the
/// candidate routed from them: the placed geometries and the scene.
fn placed_and_routed(graph: &MeasuredGraph, options: &LayoutOptions) -> (solve::Placed, BTreeMap<ScopeId, crate::scope::ScopeGeometry>, LayoutScene) {
    let request = LayoutRequest::new(graph, options);
    let h = Hierarchy::build(graph, options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec::initial(0);
    let placed = solve::place(&cx, &Repairs::default(), None, spec, None).unwrap();
    let geometries = placed.geometries.clone();
    let mut router = Router::new(request.budget, 8.0);
    let routed = solve::route(&cx, &Repairs::default(), &placed, &mut router).unwrap();
    (placed, geometries, routed.get().scene.clone())
}

/// One order for a closed group's own portals (`scope::portal_side_key`):
/// the parent's docks align to the order portal assignment docks in, also
/// where a group's inner order opposes its outer one. Top-down, X1 (1) and
/// X2 (2) above two closed groups whose inner ends cross over: X1 -> w (4)
/// and X2 -> u (3) in G (100), X1 -> u' (5) and X2 -> w' (6) in H (101).
/// Whatever order X1 and X2 take, one group's members (kept in order by
/// constraints) oppose the order of the outer ends. Both groups dock in
/// the outer order (the parent's, the hierarchy sweep), so in exactly one
/// the links cross inside: its docked order opposes its members'. Docked
/// in the members' order instead, none would.
#[test]
fn a_closed_groups_portals_dock_in_the_order_its_parent_aligned() {
    let graph = &crossed_over_groups();
    let options = LayoutOptions::default();
    let h = Hierarchy::build(graph, &options).unwrap();
    let (_, geometries, scene) = placed_and_routed(graph, &options);
    let center = |item| {
        let Endpoint::Node(id) = item else { panic!() };
        scene.nodes.iter().find(|p| p.id == id).unwrap().bounds.center().x
    };
    let mut crossed_inside = 0;
    for group in [100, 101] {
        let group = GroupId(group);
        let geometry = &geometries[&h.scope(Some(group))];
        let mut portals: Vec<_> = (scene.portals.iter()).filter(|p| p.group == group && p.side == Side::Top).collect();
        assert_eq!(portals.len(), 2, "{group:?}: {:?}", scene.portals);
        portals.sort_by(|a, b| a.position.x.total_cmp(&b.position.x));
        let docked: Vec<_> = portals.iter().map(|p| p.edge).collect();
        let aligned: Vec<_> = geometries[&h.scope(None)].port_order[&(Endpoint::Group(group), Side::Top)]
            .iter()
            .map(|&(edge, _)| edge)
            .collect();
        assert_eq!(docked, aligned, "{group:?}");
        // The inner places give that order.
        let inner: Vec<_> = portals.iter().map(|p| geometry.ports[&p.id].x).collect();
        assert!(inner[0] < inner[1], "{group:?}: {inner:?}");
        // The docked order (left to right) against the members' order.
        let member = |p: &&PortalPlacement| {
            let e = graph.semantic_edge(p.edge).unwrap();
            center(e.target)
        };
        let members: Vec<_> = portals.iter().map(member).collect();
        crossed_inside += usize::from(members[0] > members[1]);
    }
    assert_eq!(crossed_inside, 1);
}

/// The crossed-over groups of
/// `a_closed_groups_portals_dock_in_the_order_its_parent_aligned`. Order
/// constraints keep the inner orders (3 before 4, 5 before 6): with nested
/// groups the children's border ports would otherwise follow the outer
/// order (`scope::layering::border_ports`, the hierarchy sweep).
fn crossed_over_groups() -> MeasuredGraph {
    let n = |i| Endpoint::Node(NodeId(i));
    let mut graph = Small::new()
        .group(100, None, None)
        .group(101, None, None)
        .node(1, None)
        .node(2, None)
        .node(3, Some(100))
        .node(4, Some(100))
        .node(5, Some(101))
        .node(6, Some(101))
        .edge(n(1), n(4), false)
        .edge(n(2), n(3), false)
        .edge(n(1), n(5), false)
        .edge(n(2), n(6), false)
        .graph;
    for (before, after) in [(3, 4), (5, 6)] {
        graph.semantic.order_constraints.push(OrderConstraint {
            before: n(before),
            after: n(after),
            provenance: None,
        });
    }
    graph
}

/// Two edges to a closed group itself (101) that leave the same closed
/// sibling (100: 1 kept before 2 by a constraint) tie at the sibling's
/// centre in portal assignment's key (FalconSignals__1): they dock in the
/// parent's order of the side (`ScopeGeometry::port_order`, by the
/// sibling's ports), not in declaration order, whichever edge is declared
/// first.
#[test]
fn edges_to_a_group_from_one_sibling_dock_in_the_parents_order() {
    let n = |i| Endpoint::Node(NodeId(i));
    let target = Endpoint::Group(GroupId(101));
    let options = LayoutOptions::default();
    for right_first in [false, true] {
        let small = Small::new()
            .group(100, None, None)
            .group(101, None, None)
            .node(1, Some(100))
            .node(2, Some(100))
            .node(3, Some(101));
        let mut graph = if right_first {
            small.edge(n(2), target, false).edge(n(1), target, false)
        } else {
            small.edge(n(1), target, false).edge(n(2), target, false)
        }
        .graph;
        graph.semantic.order_constraints.push(OrderConstraint {
            before: n(1),
            after: n(2),
            provenance: None,
        });
        let graph = &graph;
        let h = Hierarchy::build(graph, &options).unwrap();
        let (_, geometries, scene) = placed_and_routed(graph, &options);
        let mut portals: Vec<_> = (scene.portals.iter())
            .filter(|p| p.group == GroupId(101) && p.side == Side::Top)
            .collect();
        assert_eq!(portals.len(), 2, "right first {right_first}: {:?}", scene.portals);
        portals.sort_by(|a, b| a.position.x.total_cmp(&b.position.x));
        let docked: Vec<_> = portals.iter().map(|p| p.edge).collect();
        let aligned: Vec<_> = geometries[&h.scope(None)].port_order[&(Endpoint::Group(GroupId(101)), Side::Top)]
            .iter()
            .map(|&(edge, _)| edge)
            .collect();
        assert_eq!(docked, aligned, "right first {right_first}");
        let result = crate::layout(LayoutRequest::new(graph, &options)).unwrap();
        crate::validate::scene(graph, &options, &result.scene).unwrap();
        assert_eq!(result.metrics.crossings, 0, "right first {right_first}");
    }
}

/// In a lane (shared layers) a group whose only edges end on it stays closed
/// (fuzz seed 36): two edges from node 1 to group 100 tie at node 1's centre
/// in portal assignment's key. The long one (four ranks) and the labelled
/// one reach the side through different vertices, which the parent's
/// order of the side follows: they dock in that order, whichever edge is
/// declared first.
#[test]
fn edges_to_a_group_from_one_node_dock_in_the_parents_order_in_a_lane() {
    let n = Endpoint::Node(NodeId(1));
    let target = Endpoint::Group(GroupId(100));
    let options = LayoutOptions {
        lanes: true,
        ..LayoutOptions::default()
    };
    for long_first in [false, true] {
        let small = Small::new().group(100, None, None).node(1, None).node(2, Some(100));
        let mut graph = if long_first {
            small.edge(n, target, false).edge(n, target, true)
        } else {
            small.edge(n, target, true).edge(n, target, false)
        }
        .graph;
        let long = usize::from(!long_first);
        graph.semantic.edges[long].min_span = 4;
        let graph = &in_lane(&graph);
        let h = Hierarchy::build(graph, &options).unwrap();
        let (_, geometries, scene) = placed_and_routed(graph, &options);
        let mut portals: Vec<_> = (scene.portals.iter())
            .filter(|p| p.group == GroupId(100) && p.side == Side::Top)
            .collect();
        assert_eq!(portals.len(), 2, "long first {long_first}: {:?}", scene.portals);
        portals.sort_by(|a, b| a.position.x.total_cmp(&b.position.x));
        let docked: Vec<_> = portals.iter().map(|p| p.edge).collect();
        let aligned: Vec<_> = geometries[&h.scope(None)].port_order[&(Endpoint::Group(GroupId(100)), Side::Top)]
            .iter()
            .map(|&(edge, _)| edge)
            .collect();
        assert_eq!(docked, aligned, "long first {long_first}");
        let result = crate::layout(LayoutRequest::new(graph, &options)).unwrap();
        crate::validate::scene(graph, &options, &result.scene).unwrap();
        assert_eq!(result.metrics.crossings, 0, "long first {long_first}");
    }
}

/// Mermaid's styled-subgraphs case as the flowchart renderer measures it,
/// top-down: bar (0: E 6, F 7) and foo (1: C 4, D 5) titled, beside A (2),
/// B (3) and G (8), linked across both borders and in cycles. Entering bar,
/// its top ports (to A, from D, to D) take their outer ends' order, and E
/// (linked to the first and the last) ties with the long connector from the
/// middle one; kept in its order, the sweep would run in a 2-cycle that
/// leaves one crossing in every start. Broken by the outer ends' coordinates
/// (`order::hierarchy::entry_ties`), nothing crosses.
#[test]
fn a_childs_entry_ties_break_by_the_outer_ends() {
    let mut graph = MeasuredGraph::default();
    for (id, title) in [(0, 89.5), (1, 91.8)] {
        let mut m = GroupMeasurement::new(id);
        m.title = Some(Size::new(title, 21.0));
        m.padding = Insets {
            top: 8.0,
            right: 24.0,
            bottom: 24.0,
            left: 24.0,
        };
        graph.add_group(Group::new(id), m);
    }
    for (id, parent) in [(2, None), (3, None), (4, Some(1)), (5, Some(1)), (6, Some(0)), (7, Some(0)), (8, None)] {
        let mut node = Node::new(id);
        node.parent = parent.map(GroupId);
        graph.add_node(node, NodeMeasurement::new(id, 152.0, 45.0));
    }
    let n = |i| Endpoint::Node(NodeId(i));
    let edges = [(2, 3), (3, 4), (4, 5), (3, 5), (5, 6), (6, 2), (6, 7), (7, 5), (7, 8), (3, 8), (8, 5)];
    for (i, (s, t)) in edges.into_iter().enumerate() {
        let i = i as u32;
        graph.add_edge(Edge::new(i, n(s), n(t)), EdgeMeasurement::new(i));
    }
    let options = LayoutOptions::default();
    let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    crate::validate::scene(&graph, &options, &result.scene).unwrap();
    assert_eq!(result.metrics.crossings, 0);
}

/// A replay of a candidate's layer orders in another alignment than the
/// first rebuilds its ports (`ScopeGeometry::ports`, `Link::source_port`)
/// with its geometry.
#[test]
fn a_replay_rebuilds_its_ports() {
    let graph = crossed_over_groups();
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec::initial(2);
    let place = |replay| solve::place(&cx, &Repairs::default(), None, spec, replay);
    let first = place(None).unwrap();
    let ports = |p: &solve::Placed| {
        let links: Vec<_> = (p.traces.values())
            .flat_map(|t| t.graph.as_ref().unwrap().links.iter())
            .map(|l| (l.edge, l.source_port, l.target_port))
            .collect();
        let points: Vec<_> = p.geometries.values().map(|g| g.ports.clone()).collect();
        (links, points)
    };
    let (links, points) = ports(&first);
    assert!(links.iter().any(|l| l.1.is_some() || l.2.is_some()));
    assert!(points.iter().any(|p| !p.is_empty()));
    let replayed = place(Some(&first.traces)).unwrap();
    assert_eq!(ports(&replayed), (links, points));
    assert_eq!(replayed.geometries, first.geometries);
}

/// A linked subgroup in a lane is open (lane mode keeps shared layers,
/// `LayoutOptions::nested`): the lanes' ordering gets no ports.
#[test]
fn lanes_order_without_border_ports() {
    let n = |i| Endpoint::Node(NodeId(i));
    let graph = Small::new()
        .group(100, None, None)
        .group(101, None, None)
        .group(102, Some(100), None)
        .node(1, Some(100))
        .node(2, Some(101))
        .node(3, Some(102))
        .node(4, Some(102))
        .edge(n(2), n(4), false)
        .edge(n(1), n(3), false)
        .edge(n(3), n(4), false)
        .graph;
    let options = LayoutOptions {
        lanes: true,
        ..LayoutOptions::default()
    };
    let (placed, _, _) = placed_and_routed(&graph, &options);
    for trace in placed.traces.values() {
        let links = &trace.graph.as_ref().unwrap().links;
        assert!(links.iter().all(|l| l.source_port.is_none() && l.target_port.is_none()));
    }
    let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    validate::scene(&graph, &options, &result.scene).unwrap();
}

/// A closed group's border counts only visible portals (`scope::finish`),
/// and invisible portals spread among themselves (`attach::assign_portals`):
/// beside invisible edges into a narrow group (`A ~~~ B`), the visible
/// portal on that side docks and the group sizes as without it.
#[test]
fn an_invisible_portal_takes_no_room_from_a_visible_one() {
    let n = |i| Endpoint::Node(NodeId(i));
    // Four more edges into the group, invisible, absent, or visible.
    let graph = |second: Option<bool>| {
        let mut g = MeasuredGraph::default();
        g.add_group(Group::new(100), GroupMeasurement::new(100));
        let mut inner = Node::new(1);
        inner.parent = Some(GroupId(100));
        g.add_node(inner, NodeMeasurement::new(1, 4.0, 30.0));
        for id in 2..7 {
            g.add_node(Node::new(id), NodeMeasurement::new(id, 60.0, 30.0));
        }
        let marker = Marker {
            length: 10.0,
            width: 10.0,
            stacks: false,
        };
        let mut m = EdgeMeasurement::new(0);
        m.target_marker = marker;
        g.add_edge(Edge::new(0, n(2), n(1)), m);
        for id in (3..7).filter(|_| second.is_some()) {
            let mut edge = Edge::new(id - 2, n(id), n(1));
            edge.visible = second == Some(true);
            let mut m = EdgeMeasurement::new(id - 2);
            m.target_marker = marker;
            g.add_edge(edge, m);
        }
        g
    };
    let options = LayoutOptions::default();
    // The visible portal's place in its group's box, and the box's size.
    let docked = |g: &MeasuredGraph, edges: usize| {
        let result = crate::layout(LayoutRequest::new(g, &options)).unwrap();
        validate::scene(g, &options, &result.scene).unwrap();
        let group = result.scene.groups.iter().find(|x| x.id == GroupId(100)).unwrap();
        let b = group.bounds;
        let portals: Vec<_> = (result.scene.portals.iter())
            .filter(|p| p.group == GroupId(100) && p.side == Side::Top)
            .collect();
        assert_eq!(portals.len(), edges, "{:?}", result.scene.portals);
        let visible = portals.iter().find(|p| p.edge == EdgeId(0)).unwrap();
        (visible.position.x - b.x, b.width, b.height)
    };
    let beside = docked(&graph(Some(false)), 5);
    let alone = docked(&graph(None), 1);
    let both = docked(&graph(Some(true)), 5);
    // Alone among the visible portals: the middle of the top, in a box
    // sized as without the invisible edge (up to rounding: the two
    // layouts place their boxes by different sums).
    assert!((beside.0 - beside.1 / 2.0).abs() < 1e-9, "{beside:?}");
    assert!(
        (beside.1 - alone.1).abs() < 1e-9 && (beside.2 - alone.2).abs() < 1e-9,
        "{beside:?} {alone:?}"
    );
    // Five visible ports need more room on the narrow group.
    assert!(alone.1 < both.1, "{alone:?} {both:?}");
}

/// Nested, the hierarchy sweep gives a child the order its parent asks of
/// its border ports, and the placement's traces carry it: a replay of them
/// (as the finish replays the chosen order in its other alignments) places the
/// same ports in the same order, without a sweep of its own.
#[test]
fn border_port_orders_replay_with_the_hierarchy_sweep() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ports");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/two-subgraphs.{ext}.json")).unwrap();
    let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec::initial(0);
    let placed = solve::place(&cx, &Repairs::default(), None, spec, None).unwrap();
    assert!(
        placed.geometries.values().any(|g| !g.border_ports.is_empty()),
        "the fixture has border ports"
    );
    let replayed = solve::place(&cx, &Repairs::default(), None, spec, Some(&placed.traces)).unwrap();
    for (id, g) in &placed.geometries {
        let r = &replayed.geometries[id];
        assert_eq!(g.ports, r.ports, "{id:?}");
        assert_eq!(g.size, r.size, "{id:?}");
    }
    assert_eq!(placed.order_crossings, replayed.order_crossings);
}

/// A closed group 10 holding nodes 0 and 1 (inside a closed group 20 when
/// `deep`), linked to nodes 2 and 3 below it crosswise (0 -> 3, 1 -> 2),
/// while an order constraint puts 2 before 3: the parent orders the
/// group's ends against the ports the child placed in declaration order.
fn inverted_ports(deep: bool) -> MeasuredGraph {
    let mut graph = MeasuredGraph::default();
    for (id, parent) in [(10, None), (20, Some(GroupId(10)))] {
        if id == 20 && !deep {
            continue;
        }
        let mut group = Group::new(id);
        group.parent = parent;
        graph.add_group(group, GroupMeasurement::new(id));
    }
    for n in 0..4 {
        let mut node = Node::new(n);
        if n < 2 {
            node.parent = Some(GroupId(if deep { 20 } else { 10 }));
        }
        graph.add_node(node, NodeMeasurement::new(n, 60.0, 30.0));
    }
    let node = |n| Endpoint::Node(NodeId(n));
    for (i, (s, t)) in [(0, 3), (1, 2)].into_iter().enumerate() {
        graph.add_edge(Edge::new(i as u32, node(s), node(t)), EdgeMeasurement::new(i as u32));
    }
    graph.semantic.order_constraints.push(OrderConstraint {
        before: node(2),
        after: node(3),
        provenance: None,
    });
    graph
}

/// A closed group's border ports from left to right, by edge (these groups
/// have them on one side).
fn port_edges(h: &Hierarchy, g: &ScopeGeometry, group: u32) -> Vec<EdgeId> {
    let mut ports: Vec<(f64, EdgeId)> = (g.border_ports.iter()).map(|(p, at)| (at.x, h.portals[p.0 as usize].edge)).collect();
    assert!(
        (h.portals.iter()).all(|p| p.group != GroupId(group) || g.border_ports.contains_key(&p.id)),
        "every portal of group {group} is a border port"
    );
    ports.sort_by(|a, b| a.0.total_cmp(&b.0));
    ports.into_iter().map(|(_, e)| e).collect()
}

/// Nested, the hierarchy sweep gives a child the order its parent asks of
/// its border ports (one level, and through a nested child's portals two):
/// the child swaps its members, nothing crosses, and the placement's traces
/// carry it: a replay in every alignment places the ports in that order
/// without a sweep of its own.
#[test]
fn the_hierarchy_sweep_gives_a_child_its_parents_port_order() {
    for deep in [false, true] {
        let graph = inverted_ports(deep);
        let options = LayoutOptions::default();
        let request = LayoutRequest::new(&graph, &options);
        let h = Hierarchy::build(&graph, &options).unwrap();
        let cx = Component {
            request: &request,
            orders: &crate::scope::Orders::default(),
            h: &h,
            validation: crate::components::Validation::Each,
            scratch: Default::default(),
        };
        let groups: &[u32] = if deep { &[10, 20] } else { &[10] };
        let wanted = vec![EdgeId(1), EdgeId(0)];
        let spec = CandidateSpec::initial(0);
        let placed = solve::place(&cx, &Repairs::default(), None, spec, None).unwrap();
        for &group in groups {
            let g = &placed.geometries[&h.scope(Some(GroupId(group)))];
            assert_eq!(port_edges(&h, g, group), wanted, "deep {deep}, group {group}");
        }
        assert_eq!(placed.order_crossings, 0, "deep {deep}");
        for k in 0..4 {
            let spec = CandidateSpec::initial(k);
            let replayed = solve::place(&cx, &Repairs::default(), None, spec, Some(&placed.traces)).unwrap();
            for &group in groups {
                let g = &replayed.geometries[&h.scope(Some(GroupId(group)))];
                assert_eq!(port_edges(&h, g, group), wanted, "deep {deep}, alignment {k}");
            }
            assert_eq!(replayed.order_crossings, 0, "deep {deep}, alignment {k}");
        }
        let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
        crate::validate::scene(&graph, &options, &result.scene).unwrap();
        assert_eq!(result.metrics.crossings, 0, "deep {deep}");
    }
}

/// Two linked sibling groups: 10 holds nodes 0 and 1, 20 below it holds 2
/// and 3, linked 0 -> 2 and 1 -> 3 (with labels when `labelled`). An order
/// constraint turns the members of the group `turned` around (10: 1 before
/// 0; 20: 3 before 2), so the two groups' ports stand in opposite orders
/// and the links cross once.
fn sibling_pair(turned: u32, labelled: bool) -> MeasuredGraph {
    let mut graph = MeasuredGraph::default();
    for id in [10, 20] {
        graph.add_group(Group::new(id), GroupMeasurement::new(id));
    }
    for n in 0..4 {
        let mut node = Node::new(n);
        node.parent = Some(GroupId(if n < 2 { 10 } else { 20 }));
        graph.add_node(node, NodeMeasurement::new(n, 60.0, 30.0));
    }
    let node = |n| Endpoint::Node(NodeId(n));
    for (i, (s, t)) in [(0, 2), (1, 3)].into_iter().enumerate() {
        let mut edge = Edge::new(i as u32, node(s), node(t));
        let mut m = EdgeMeasurement::new(i as u32);
        if labelled {
            edge.label = Some("label".into());
            m.label = Some(Size::new(40.0, 16.0));
        }
        graph.add_edge(edge, m);
    }
    let (before, after) = if turned == 10 { (1, 0) } else { (3, 2) };
    graph.semantic.order_constraints.push(OrderConstraint {
        before: node(before),
        after: node(after),
        provenance: None,
    });
    graph
}

/// `graph` placed with nested groups.
fn placed_nested(graph: &MeasuredGraph) -> solve::Placed {
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(graph, &options);
    let h = Hierarchy::build(graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec::initial(0);
    solve::place(&cx, &Repairs::default(), None, spec, None).unwrap()
}

#[test]
fn a_shortcut_to_a_shared_node_respects_later_lanes_from_the_same_group() {
    let nodes: Vec<_> = (0..=10)
        .map(|n| {
            (
                n,
                match n {
                    0..=4 => Some(20),
                    5 => Some(10),
                    _ => None,
                },
            )
        })
        .collect();
    // Three members of group 20 connect straight to node 10. Other links
    // reach that node through intermediate ranks.
    let links = [(0, 6), (0, 7), (1, 8), (5, 10), (6, 10), (7, 10), (9, 10), (2, 10), (3, 10), (4, 10)];
    let graph = linked_groups(&nodes, &links, &[]);
    let scene = crate::layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    assert_eq!(scene.metrics.crossings, 0);
}

#[test]
fn a_return_to_the_same_node_preserves_lanes_inside_the_group_border() {
    let nodes = [(0, None), (1, Some(1)), (2, Some(1)), (3, Some(1)), (4, Some(0)), (5, Some(0))];
    let links = [(0, 1), (1, 2), (2, 1), (4, 1), (1, 3), (1, 0), (0, 1), (1, 5), (5, 1)];
    let mut graph = linked_groups(&nodes, &links, &[]);
    for edge in [0, 1, 2, 4] {
        graph.semantic.edges[edge].label = Some("label".into());
        graph.edges[edge].label = Some(Size::new(40.0, 16.0));
    }
    graph.nodes[3].size = Size::new(120.0, 90.0);
    graph.groups[1].title = Some(Size::new(110.0, 20.0));
    graph.groups[1].padding = Insets::uniform(24.0);
    let options = LayoutOptions {
        direction: Direction::Right,
        ..LayoutOptions::default()
    };
    let scene = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    assert_eq!(scene.metrics.crossings, 0);
}

#[test]
fn a_link_between_sibling_boxes_docks_beside_their_member_link_at_both_ends() {
    let mut graph = linked_groups(&[(0, Some(20)), (1, Some(10))], &[(0, 1)], &[]);
    for (group, width) in graph.groups.iter_mut().zip([100.0, 80.0]) {
        group.title = Some(Size::new(width, 20.0));
    }
    let group = |id| Endpoint::Group(GroupId(id));
    graph.add_edge(Edge::new(1, group(20), group(10)), EdgeMeasurement::new(1));
    let result = crate::layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    assert_eq!(result.metrics.crossings, 0);
    for id in [10, 20] {
        let x = |edge| {
            result
                .scene
                .portals
                .iter()
                .find(|p| p.group == GroupId(id) && p.edge == EdgeId(edge))
                .unwrap()
                .position
                .x
        };
        assert!(x(0) < x(1));
    }
}

#[test]
fn parallel_labels_follow_the_sibling_with_constrained_members() {
    for turned in [10, 20] {
        let graph = sibling_pair(turned, true);
        let placed = placed_nested(&graph);
        assert_eq!(placed.order_crossings, 0, "fixed group {turned}");
        let scene = crate::layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
        assert_eq!(scene.metrics.crossings, 0);
    }
}

#[test]
fn nested_fan_labels_follow_their_targets_with_another_external_link() {
    let n = |id| Endpoint::Node(NodeId(id));
    let mut graph = Small::new()
        .group(10, None, None)
        .group(20, Some(21), None)
        .group(21, None, None)
        .node(0, Some(10))
        .node(1, Some(10))
        .node(2, Some(20))
        .node(3, Some(20))
        .node(4, None)
        .node(6, Some(10))
        .edge(n(0), n(2), true)
        .edge(n(0), n(3), true)
        .edge(n(1), n(4), false)
        .graph;
    graph.semantic.order_constraints.push(OrderConstraint {
        before: n(3),
        after: n(2),
        provenance: None,
    });
    let options = LayoutOptions {
        node_spacing: 50.0,
        rank_spacing: 50.0,
        wrap_isolated: true,
        ..LayoutOptions::default()
    };
    let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    assert_eq!(result.metrics.crossings, 0);
}

/// Closed groups with the nodes given in them (`nodes`: node, group), the
/// links in declaration order and the order constraints (before, after).
fn linked_groups(nodes: &[(u32, Option<u32>)], links: &[(u32, u32)], constraints: &[(Endpoint, Endpoint)]) -> MeasuredGraph {
    let mut graph = MeasuredGraph::default();
    let groups: std::collections::BTreeSet<u32> = nodes.iter().filter_map(|n| n.1).collect();
    for id in groups {
        graph.add_group(Group::new(id), GroupMeasurement::new(id));
    }
    for &(n, parent) in nodes {
        let mut node = Node::new(n);
        node.parent = parent.map(GroupId);
        graph.add_node(node, NodeMeasurement::new(n, 60.0, 30.0));
    }
    for (i, &(s, t)) in links.iter().enumerate() {
        graph.add_edge(
            Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
            EdgeMeasurement::new(i as u32),
        );
    }
    for &(before, after) in constraints {
        graph.semantic.order_constraints.push(OrderConstraint {
            before,
            after,
            provenance: None,
        });
    }
    graph
}

/// The pod row of Viet-ERP, reduced: root nodes 0 and 1 above two sibling
/// groups, 10 holding 2 and 3 and 20 below it holding 4 and 5, linked
/// crosswise at every level (0 -> 3, 1 -> 2, 2 -> 5, 3 -> 4).
fn crossed_siblings() -> MeasuredGraph {
    let mut graph = MeasuredGraph::default();
    for id in [10, 20] {
        graph.add_group(Group::new(id), GroupMeasurement::new(id));
    }
    for n in 0..6 {
        let mut node = Node::new(n);
        node.parent = match n {
            2 | 3 => Some(GroupId(10)),
            4 | 5 => Some(GroupId(20)),
            _ => None,
        };
        graph.add_node(node, NodeMeasurement::new(n, 60.0, 30.0));
    }
    let node = |n| Endpoint::Node(NodeId(n));
    for (i, (s, t)) in [(0, 3), (1, 2), (2, 5), (3, 4)].into_iter().enumerate() {
        graph.add_edge(Edge::new(i as u32, node(s), node(t)), EdgeMeasurement::new(i as u32));
    }
    graph
}

/// Two sibling groups with crossed border links: the hierarchy sweep orders
/// both groups' members with the root, so nothing crosses inside either
/// group (nor anywhere else), in the ordering and once routed.
#[test]
fn crossed_sibling_groups_cross_nowhere_inside() {
    let graph = crossed_siblings();
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec::initial(0);
    let placed = solve::place(&cx, &Repairs::default(), None, spec, None).unwrap();
    for group in [10, 20] {
        let id = h.scope(Some(GroupId(group)));
        assert!(placed.traces[&id].swept_root.is_some(), "group {group}");
        assert_eq!(placed.geometries[&id].order_crossings, 0, "group {group}");
    }
    assert_eq!(placed.order_crossings, 0);
    let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    crate::validate::scene(&graph, &options, &result.scene).unwrap();
    assert_eq!(result.metrics.crossings, 0);
}

/// On two levels of nesting, each closed group's border ports stand in its
/// parent's order of their outer ends (no reversal), in every alignment of
/// the swept order.
#[test]
fn a_childs_border_ports_follow_its_parents_order_of_their_outer_ends() {
    let graph = inverted_ports(true);
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let swept = solve::place(&cx, &Repairs::default(), None, CandidateSpec::initial(0), None).unwrap();
    for k in 0..4 {
        let spec = CandidateSpec::initial(k);
        let placed = solve::place(&cx, &Repairs::default(), None, spec, Some(&swept.traces)).unwrap();
        for group in [10, 20] {
            let parent = &placed.geometries[&h.outer(GroupId(group))];
            let side = h[h.outer(GroupId(group))].direction.outgoing();
            let outer: Vec<EdgeId> = parent.outer_order[&(Endpoint::Group(GroupId(group)), side)]
                .iter()
                .map(|end| end.edge)
                .collect();
            let child = &placed.geometries[&h.scope(Some(GroupId(group)))];
            assert_eq!(port_edges(&h, child, group), outer, "alignment {k}, group {group}");
        }
        assert_eq!(placed.order_crossings, 0, "alignment {k}");
    }
}

/// A node's ports lie on its outline, which a one-sided margin moves off
/// its bounds' center: placement offsets each link from the vertex center
/// by its fraction along the outline plus half the margins' difference
/// (`scope::ordering::port_offsets`), so three sources line up above (or
/// beside) the ports they feed and every route runs straight.
#[test]
fn links_to_a_node_with_a_one_sided_margin_run_straight() {
    for direction in [Direction::Down, Direction::Right] {
        let mut graph = MeasuredGraph::default();
        for n in 0..3 {
            graph.add_node(Node::new(n), NodeMeasurement::new(n, 20.0, 20.0));
        }
        let mut target = if direction == Direction::Down {
            NodeMeasurement::new(3, 160.0, 30.0)
        } else {
            NodeMeasurement::new(3, 30.0, 160.0)
        };
        if direction == Direction::Down {
            target.margins.left = 50.0;
        } else {
            target.margins.top = 50.0;
        }
        graph.add_node(Node::new(3), target);
        for i in 0..3 {
            graph.add_edge(
                Edge::new(i, Endpoint::Node(NodeId(i)), Endpoint::Node(NodeId(3))),
                EdgeMeasurement::new(i),
            );
        }
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let r = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
        validate::scene(&graph, &options, &r.scene).unwrap();
        for e in &r.scene.edges {
            assert_eq!(e.points.len(), 2, "{direction:?} {:?}: {:?}", e.id, e.points);
        }
    }
}

/// A repair that turns a linked child's transit portal off its side takes
/// the child's whole hierarchy out of the sweep (`hierarchy_traces`, the
/// `loose` children): the sweep would count the transit at the child's
/// center, not knowing its place before the child is placed. Group 10's
/// portal of edge 0 turned once: neither sibling group is swept, while
/// both are without the repair.
#[test]
fn a_turned_portal_takes_its_hierarchy_out_of_the_sweep() {
    let graph = crossed_siblings();
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let swept = |repairs: &Repairs| {
        let placed = solve::place(&cx, repairs, None, CandidateSpec::initial(0), None).unwrap();
        [10, 20].map(|g| placed.traces[&h.scope(Some(GroupId(g)))].swept_root.is_some())
    };
    assert_eq!(swept(&Repairs::default()), [true, true]);
    let portal = (h.portals.iter()).find(|p| p.edge == EdgeId(0) && p.group == GroupId(10)).unwrap();
    assert_eq!(portal.kind, PortalKind::Transit);
    let mut turned = Repairs::default();
    turned.rotate_portal(portal.id, 1);
    assert_eq!(swept(&turned), [false, false]);
    // Its scopes then order against their children's placed ports, which
    // the finishing spec changes: the ordering option keeps the spanning
    // floor (and the finish replays the chosen order).
    let floor = |repairs: &Repairs| ordering::option(&graph, &options, &h, repairs).track_floor;
    assert_eq!(floor(&Repairs::default()), crate::select::TrackFloor::Bending);
    assert_eq!(floor(&turned), crate::select::TrackFloor::Spanning);
}

/// With shared layers (in a lane) no hierarchy is swept: a scope orders
/// itself when placed, against its closed children's placed ports, so a
/// child group with a portal keeps the ordering option's spanning floor
/// (`ordering::reads_children`); an unlinked child without one does not.
#[test]
fn shared_layers_replay_only_beside_a_child_with_a_portal() {
    let options = LayoutOptions {
        lanes: true,
        ..LayoutOptions::default()
    };
    let reads = |linked: bool| {
        let mut graph = MeasuredGraph::default();
        graph.add_group(Group::new(100), GroupMeasurement::new(100));
        graph.add_node(Node::new(1), NodeMeasurement::new(1, 60.0, 30.0));
        let mut inner = Node::new(2);
        inner.parent = Some(GroupId(100));
        graph.add_node(inner, NodeMeasurement::new(2, 60.0, 30.0));
        if linked {
            // Named by a rank constraint, the linked group stays closed.
            graph.semantic.rank_constraints.push(RankConstraint {
                source: Endpoint::Node(NodeId(1)),
                target: Endpoint::Group(GroupId(100)),
                min_span: 1,
                provenance: None,
            });
            graph.add_edge(
                Edge::new(0, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(2))),
                EdgeMeasurement::new(0),
            );
        }
        let graph = in_lane(&graph);
        let h = Hierarchy::build(&graph, &options).unwrap();
        assert!(!h.is_open(GroupId(100)));
        let ported = h.portals.iter().any(|p| p.group == GroupId(100));
        assert_eq!(ported, linked);
        ordering::reads_children(&options, &h, &Repairs::default())
    };
    assert!(reads(true));
    assert!(!reads(false));
}

/// Ordering options whose layerings come out alike in every closed scope
/// sweep the hierarchy once (`Orders::find_swept`), with the same orders.
#[test]
fn alike_options_sweep_the_hierarchy_once() {
    let graph = crossed_siblings();
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let orders = crate::scope::Orders::default();
    let cx = Component {
        request: &request,
        orders: &orders,
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec::initial(1);
    let labels = CandidateSpec {
        variant: Variant {
            label_ranks: !spec.variant.label_ranks,
        },
        ..spec
    };
    let first = solve::place(&cx, &Repairs::default(), None, spec, None).unwrap();
    assert_eq!(orders.sweeps(), 1);
    let again = solve::place(&cx, &Repairs::default(), None, labels, None).unwrap();
    assert_eq!(orders.sweeps(), 1);
    let layers = |p: &solve::Placed| (p.traces.iter()).map(|(id, t)| (*id, t.layers.clone())).collect::<Vec<_>>();
    assert_eq!(layers(&first), layers(&again));
}

/// Two hierarchies (group 10 with its linked child 11, group 20 with 21):
/// a repair round that touches 11 sweeps and places the whole first
/// hierarchy again and reuses both scopes of the second from the repair
/// cache, without layering or sweeping them.
#[test]
fn a_repair_round_reuses_the_hierarchies_it_did_not_touch() {
    let mut graph = MeasuredGraph::default();
    for (id, parent) in [(10, None), (11, Some(10)), (20, None), (21, Some(20))] {
        let mut group = Group::new(id);
        group.parent = parent.map(GroupId);
        graph.add_group(group, GroupMeasurement::new(id));
    }
    for (n, parent) in [(0, 10), (1, 11), (2, 20), (3, 21)] {
        let mut node = Node::new(n);
        node.parent = Some(GroupId(parent));
        graph.add_node(node, NodeMeasurement::new(n, 60.0, 30.0));
    }
    for (i, (s, t)) in [(0, 1), (2, 3)].into_iter().enumerate() {
        graph.add_edge(
            Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
            EdgeMeasurement::new(i as u32),
        );
    }
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec::initial(0);
    let mut repairs = Repairs::default();
    let mut cache = BTreeMap::new();
    let first = solve::place(&cx, &repairs, Some(&mut cache), spec, None).unwrap();
    let scope = |g: u32| h.scope(Some(GroupId(g)));
    for g in [10, 11, 20, 21] {
        assert!(first.traces[&scope(g)].swept_root.is_some(), "group {g}");
    }
    repairs.apply(
        &h,
        &LayoutFeedback::NeedSpace(SpaceDemand {
            scope: scope(11),
            additional: 80.0,
            target: SpaceTarget::Scope,
            reason: "test space demand".into(),
        }),
    );
    let before = cache.clone();
    // Fresh reductions: only the dirty hierarchy sweeps.
    let orders = crate::scope::Orders::default();
    let cx = Component { orders: &orders, ..cx };
    let again = solve::place(&cx, &repairs, Some(&mut cache), spec, None).unwrap();
    assert_eq!(orders.sweeps(), 1);
    assert_eq!(again.metrics.reused_repair_scopes, 2);
    for g in [20, 21] {
        assert_eq!(again.geometries[&scope(g)], before[&scope(g)], "group {g}");
    }
    assert_ne!(again.geometries[&scope(11)].size, before[&scope(11)].size);
}

/// A wrapping group with a closed child (six parallel links, whose rank gap
/// the finishing track floor narrows) and four isolated nodes: the rows are
/// the ordering placement's (`ordering::options`), so the nodes keep one
/// row.
#[test]
fn wrapped_rows_read_the_ordering_placements_child_sizes() {
    let mut graph = MeasuredGraph::default();
    let mut outer = Group::new(100);
    outer.direction = Some(Direction::Down);
    graph.add_group(outer, GroupMeasurement::new(100));
    let mut child = Group::new(101);
    child.parent = Some(GroupId(100));
    child.direction = Some(Direction::Down);
    graph.add_group(child, GroupMeasurement::new(101));
    for id in 0..16 {
        let mut node = Node::new(id);
        node.parent = Some(GroupId(if id < 12 { 101 } else { 100 }));
        let (width, height) = if id < 12 { (20.0, 20.0) } else { (84.0, 30.0) };
        graph.add_node(node, NodeMeasurement::new(id, width, height));
    }
    for i in 0..6 {
        graph.add_edge(
            Edge::new(i, Endpoint::Node(NodeId(2 * i)), Endpoint::Node(NodeId(2 * i + 1))),
            EdgeMeasurement::new(i),
        );
    }
    let options = LayoutOptions {
        wrap_isolated: true,
        ..LayoutOptions::default()
    };
    let result = crate::layout(LayoutRequest::new(&graph, &options)).unwrap();
    let rows: std::collections::BTreeSet<u64> = (result.scene.nodes.iter())
        .filter(|n| n.id.0 >= 12)
        .map(|n| n.bounds.y.to_bits())
        .collect();
    assert_eq!(rows.len(), 1);
}

/// `FUZZ_DERIVED` `FUZZ_SIDES` seed 18116 shrunk (jdi #599): a derived
/// grid's first round puts a label on the root's shelf below a 12-px
/// trapezoid, whose 12-px wide arrowhead on its left side docks as low as
/// the side's docks may lie and reaches past the bottom corner. The shelf
/// started three clearances below the node, inside that reach
/// (`marker-label`); it starts below it.
#[test]
fn a_grid_shelf_starts_below_arrowheads_past_a_corner() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/labels");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/shelf-below-corner-arrowhead.{ext}.json")).unwrap();
    let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let request = LayoutRequest::new(&graph, &options);
    let h = Hierarchy::build(&graph, &options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        validation: crate::components::Validation::Each,
        scratch: Default::default(),
    };
    let spec = CandidateSpec {
        align_attachments: true,
        ..CandidateSpec::initial(0)
    };
    let repairs = Repairs::new(Placement::Grid);
    let mut router = Router::new(request.budget, options.edge_clearance);
    let candidate = solve(&cx, &repairs, &mut BTreeMap::new(), spec, None, &mut router).unwrap();
    let label = candidate.scene.labels.iter().find(|l| l.edge == EdgeId(12)).unwrap();
    let node = candidate.scene.nodes.iter().find(|n| n.id == NodeId(3)).unwrap();
    // The label is on the shelf, below the node.
    assert!(label.bounds.y > node.outline.bottom(), "{label:?} {node:?}");
}

/// The documented-loops pass turns the grid borders that topology repairs
/// name (`Repairs::apply`), but not one on a face the input requests
/// (`Portal::requested`, jdi #553): docking would put the border on the
/// turned face, which the validator rejects as `requested-side`, so the
/// pass's candidate failed whatever else it repaired.
#[test]
fn the_documented_loops_pass_keeps_a_requested_grid_face() {
    for placement in [Placement::Grid, Placement::Cells] {
        let mut graph = MeasuredGraph::default();
        graph.add_group(Group::new(100), GroupMeasurement::new(100));
        let mut inner = Node::new(1);
        inner.parent = Some(GroupId(100));
        graph.add_node(inner, NodeMeasurement::new(1, 60.0, 30.0));
        graph.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
        let mut edge = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Group(GroupId(100)));
        edge.source_side = Some(Side::Right);
        edge.target_side = Some(Side::Left);
        graph.add_edge(edge, EdgeMeasurement::new(0));
        if placement == Placement::Cells {
            for item in [Endpoint::Node(NodeId(0)), Endpoint::Group(GroupId(100)), Endpoint::Node(NodeId(1))] {
                graph.semantic.cells.push(CellPlacement::new(item));
            }
        }
        let options = LayoutOptions {
            placement,
            ..LayoutOptions::default()
        };
        let request = LayoutRequest::new(&graph, &options);
        let h = Hierarchy::build(&graph, &options).unwrap();
        let cx = Component {
            request: &request,
            orders: &crate::scope::Orders::default(),
            h: &h,
            validation: crate::components::Validation::Each,
            scratch: Default::default(),
        };
        let portal = h.portals.iter().find(|p| p.edge == EdgeId(0)).unwrap();
        assert_eq!(portal.kind, PortalKind::GroupEndpoint);
        let mut repairs = Repairs::new(placement);
        repairs.documented_loops = true;
        repairs.apply(
            &h,
            &LayoutFeedback::NeedTopologyRevision(TopologyDemand {
                scope: ScopeId(0),
                edge: Some(EdgeId(0)),
                reason: String::new(),
            }),
        );
        let spec = CandidateSpec {
            align_attachments: true,
            ..CandidateSpec::initial(0)
        };
        let solved = solve(&cx, &repairs, &mut BTreeMap::new(), spec, None, &mut Router::new(request.budget, 8.0));
        let candidate = solved.unwrap_or_else(|e| panic!("{placement:?}: {e:?}"));
        let docked = candidate.scene.portals.iter().find(|p| p.id == portal.id).unwrap();
        assert_eq!(docked.side, Side::Left, "{placement:?}");
        assert!(!repairs.turned(portal.id), "{placement:?}");
    }
}

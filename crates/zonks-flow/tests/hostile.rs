//! Hostile inputs (extreme sizes, spans, spacings, budgets and nesting):
//! each lays out or fails with an allowed error (`outcome`), never with a
//! panic, an engine invariant failure or a scene its own validator rejects.
use zonks_flow::*;

fn graph(n: u32) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for id in 0..n {
        g.add_node(Node::new(id), NodeMeasurement::new(id, 60.0, 30.0));
    }
    g
}
fn link(g: &mut MeasuredGraph, a: Endpoint, b: Endpoint) -> u32 {
    let id = g.semantic.edges.len() as u32;
    g.add_edge(Edge::new(id, a, b), EdgeMeasurement::new(id));
    id
}
fn n(id: u32) -> Endpoint {
    Endpoint::Node(NodeId(id))
}
fn run(g: &MeasuredGraph, o: &LayoutOptions) -> Result<LayoutResult, LayoutError> {
    layout(LayoutRequest::new(g, o))
}
fn show(r: &Result<LayoutResult, LayoutError>) {
    match r {
        Ok(r) => eprintln!("ok bounds {:?}", r.scene.bounds),
        Err(e) => eprintln!("err {e}"),
    }
}
/// What a layout of `g` ended in: `ok` (its scene passes `validate::scene`)
/// or an allowed failure. An engine invariant failure or an invalid scene
/// fails the test.
fn outcome(g: &MeasuredGraph, o: &LayoutOptions, r: &Result<LayoutResult, LayoutError>) -> &'static str {
    show(r);
    match r {
        Ok(r) => {
            if let Err(e) = validate::scene(g, o, &r.scene) {
                panic!("the layout's scene is invalid: {e}");
            }
            "ok"
        }
        Err(LayoutError::InvalidInput(_)) => "invalid-input",
        Err(LayoutError::ConstraintConflict(_)) => "constraint-conflict",
        Err(LayoutError::SearchExhausted(_)) => "search-exhausted",
        Err(LayoutError::BudgetExhausted(_)) => "budget-exhausted",
        Err(e) => panic!("not an allowed failure: {e}"),
    }
}
/// The outcome of laying out `g` with `o`.
fn try_layout(g: &MeasuredGraph, o: &LayoutOptions) -> &'static str {
    outcome(g, o, &run(g, o))
}

#[test]
fn huge_min_span_large_layout() {
    let mut g = graph(2);
    let id = link(&mut g, n(0), n(1));
    g.semantic.edges[id as usize].min_span = u32::MAX;
    let o = LayoutOptions {
        large_layout_connectors: 0,
        ..Default::default()
    };
    assert_eq!(try_layout(&g, &o), "invalid-input");
}

#[test]
fn huge_min_span_sparse() {
    let mut g = graph(2);
    let id = link(&mut g, n(0), n(1));
    g.semantic.edges[id as usize].min_span = u32::MAX;
    assert_eq!(try_layout(&g, &LayoutOptions::default()), "invalid-input");
}

#[test]
fn huge_rank_constraint() {
    let mut g = graph(2);
    g.semantic.rank_constraints.push(RankConstraint {
        source: n(0),
        target: n(1),
        min_span: u32::MAX,
        provenance: None,
    });
    assert_eq!(try_layout(&g, &LayoutOptions::default()), "invalid-input");
}

#[test]
fn moderate_min_span_large_layout() {
    let mut g = graph(3);
    let id = link(&mut g, n(0), n(1));
    link(&mut g, n(0), n(2));
    g.semantic.edges[id as usize].min_span = 100_000;
    let o = LayoutOptions {
        large_layout_connectors: 0,
        ..Default::default()
    };
    assert_eq!(try_layout(&g, &o), "ok");
}

/// Finite but huge measurements fail explicitly and never panic (a route
/// collapsed by rounding is not indexed past its end).
#[test]
fn huge_sizes() {
    for size in [Size::new(60.0, 1e18), Size::new(1e308, 1e308)] {
        let mut g = graph(3);
        g.nodes[0].size = size;
        link(&mut g, n(0), n(1));
        link(&mut g, n(1), n(2));
        let r = run(&g, &LayoutOptions::default());
        show(&r);
        assert!(r.is_err());
    }
}

#[test]
fn huge_spacing() {
    let mut g = graph(3);
    link(&mut g, n(0), n(1));
    link(&mut g, n(1), n(2));
    let outcomes: Vec<_> = [
        LayoutOptions {
            node_spacing: 1e308,
            ..Default::default()
        },
        LayoutOptions {
            rank_spacing: 1e308,
            ..Default::default()
        },
        LayoutOptions {
            edge_clearance: 1e308,
            ..Default::default()
        },
        LayoutOptions {
            component_spacing: 1e308,
            ..Default::default()
        },
        LayoutOptions {
            edge_clearance: 1e-300,
            ..Default::default()
        },
    ]
    .iter()
    .map(|o| try_layout(&g, o))
    .collect();
    assert!(outcomes.iter().all(|o| *o == "invalid-input"));
}

#[test]
fn huge_label_and_marker() {
    let mut g = graph(3);
    let a = link(&mut g, n(0), n(1));
    let b = link(&mut g, n(1), n(2));
    g.edges[a as usize].label = Some(Size::new(1e300, 1e300));
    g.edges[b as usize].target_marker = Marker {
        length: 1e300,
        width: 1e300,
        stacks: false,
    };
    g.semantic.edges[a as usize].label = Some("x".into());
    assert_eq!(try_layout(&g, &LayoutOptions::default()), "invalid-input");
}

fn cyclic() -> MeasuredGraph {
    let mut g = graph(6);
    for (a, b) in [(0, 1), (1, 2), (2, 0), (2, 3), (3, 4), (4, 5), (5, 3), (3, 3)] {
        link(&mut g, n(a), n(b));
    }
    g
}
/// The cyclic graph and one with crossings (which the exploration after
/// the ordering options and the refinement work on) lay out with `budget`.
fn with_budget(budget: WorkBudget) {
    let o = LayoutOptions::default();
    for g in [cyclic(), crossed()] {
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request);
        if let Ok(r) = &r {
            eprintln!(
                "pivots {} candidates {} rounds {} expansions {}",
                r.metrics.rank_pivots, r.metrics.candidates, r.metrics.refinement_rounds, r.metrics.search_expansions
            );
        }
        assert_eq!(outcome(&g, &o, &r), "ok");
    }
}
/// Two layers of four nodes linked so that every order crosses.
fn crossed() -> MeasuredGraph {
    let mut g = graph(8);
    for (a, b) in [(0, 4), (0, 5), (1, 4), (1, 6), (2, 5), (2, 7), (3, 4), (3, 7), (0, 7), (3, 5)] {
        link(&mut g, n(a), n(b));
    }
    g
}
#[test]
fn max_sweeps() {
    with_budget(WorkBudget {
        ordering_sweeps: u32::MAX,
        ..Default::default()
    });
}
#[test]
fn max_pivots() {
    with_budget(WorkBudget {
        rank_pivots: u32::MAX,
        ..Default::default()
    });
}
#[test]
fn max_rounds() {
    with_budget(WorkBudget {
        refinement_rounds: u32::MAX,
        ..Default::default()
    });
}
#[test]
fn max_candidates() {
    with_budget(WorkBudget {
        candidates: u32::MAX,
        ..Default::default()
    });
}
#[test]
fn max_expansions() {
    with_budget(WorkBudget {
        search_expansions: usize::MAX,
        search_expansions_per_edge: usize::MAX,
        grid_vertices: usize::MAX,
        ..Default::default()
    });
}

/// 200 nested groups, one node in each, all closed.
#[test]
fn deep_nesting() {
    nested(200, false);
}
/// 40 nested groups, one node in each, consecutive nodes linked:
/// with shared layers every group is open (its layout scope's layering
/// places it); nested, every group is closed.
#[test]
fn deep_open_nesting() {
    nested(40, true);
}
/// 300 nested linked groups on a 256 KiB stack: the hierarchy sweep enters
/// each closed child without recursing (a recursive one overflowed here).
#[test]
fn deep_linked_nesting_is_stack_safe() {
    std::thread::Builder::new()
        .stack_size(256 << 10)
        .spawn(|| nested_in(300, true, &LayoutOptions::default()))
        .unwrap()
        .join()
        .unwrap();
}
fn nested(depth: u32, linked: bool) {
    let shared = LayoutOptions {
        nested_groups: false,
        ..Default::default()
    };
    let modes = if linked {
        vec![shared, LayoutOptions::default()]
    } else {
        vec![LayoutOptions::default()]
    };
    for o in modes {
        nested_in(depth, linked, &o);
    }
}
fn nested_in(depth: u32, linked: bool, o: &LayoutOptions) {
    let mut g = MeasuredGraph::default();
    for i in 0..depth {
        let mut group = Group::new(i);
        group.parent = i.checked_sub(1).map(GroupId);
        g.add_group(group, GroupMeasurement::new(i));
        let mut node = Node::new(i);
        node.parent = Some(GroupId(i));
        g.add_node(node, NodeMeasurement::new(i, 60.0, 30.0));
    }
    if linked {
        for i in 1..depth {
            link(&mut g, n(i - 1), n(i));
        }
    }
    validate::input(&g, o).unwrap();
    assert_eq!(try_layout(&g, o), "ok");
}

/// A long chain of order constraints is valid.
#[test]
fn many_order_constraints() {
    let count = 1000;
    let mut g = graph(count + 1);
    for i in 0..count {
        g.semantic.order_constraints.push(OrderConstraint {
            before: n(i),
            after: n(i + 1),
            provenance: None,
        });
    }
    validate::input(&g, &LayoutOptions::default()).unwrap();
}

fn nest(g: &mut MeasuredGraph, id: u32, parent: Option<u32>) {
    let mut group = Group::new(id);
    group.parent = parent.map(GroupId);
    g.add_group(group, GroupMeasurement::new(id));
}
fn labeled(g: &mut MeasuredGraph, a: Endpoint, b: Endpoint, size: Size) {
    let id = link(g, a, b);
    g.semantic.edges[id as usize].label = Some("label".into());
    g.edges[id as usize].label = Some(size);
}
/// Valid small inputs whose layout once failed its own validation (fuzz
/// seeds 69, 599, 126, shrunk): they lay out.
#[test]
fn former_invalid_geometry_inputs_lay_out() {
    let mut failures = vec![];
    for size in [Size::new(57.708515, 7.05331), Size::new(60.0, 20.0)] {
        // 69: a labeled edge from a group to a node in its child group.
        let mut g = graph(1);
        nest(&mut g, 100, None);
        nest(&mut g, 101, Some(100));
        g.semantic.nodes[0].parent = Some(GroupId(101));
        labeled(&mut g, Endpoint::Group(GroupId(100)), n(0), size);
        let r = run(&g, &LayoutOptions::default());
        failures.push(("group-to-descendant label", g, r));

        // 599: a labeled self-loop in a nested group linked to the outside.
        let mut g = graph(2);
        nest(&mut g, 100, None);
        nest(&mut g, 101, Some(100));
        g.semantic.nodes[0].parent = Some(GroupId(101));
        link(&mut g, n(0), n(1));
        labeled(&mut g, n(0), n(0), size);
        let r = run(&g, &LayoutOptions::default());
        failures.push(("nested labeled self-loop", g, r));
    }
    // 126: an order constraint naming a group whose child is linked outside.
    let mut g = graph(1);
    nest(&mut g, 100, None);
    nest(&mut g, 101, Some(100));
    nest(&mut g, 102, None);
    link(&mut g, Endpoint::Group(GroupId(101)), Endpoint::Group(GroupId(102)));
    g.semantic.order_constraints.push(OrderConstraint {
        before: n(0),
        after: Endpoint::Group(GroupId(100)),
        provenance: None,
    });
    let r = run(&g, &LayoutOptions::default());
    failures.push(("order constraint on group", g, r));
    // The same two with titled groups (as Mermaid subgraphs have).
    let titled = |g: &mut MeasuredGraph| {
        for m in &mut g.groups {
            m.title = Some(Size::new(20.0, 24.0));
        }
    };
    let mut g = graph(1);
    nest(&mut g, 100, None);
    nest(&mut g, 101, Some(100));
    titled(&mut g);
    g.semantic.nodes[0].parent = Some(GroupId(101));
    labeled(&mut g, Endpoint::Group(GroupId(100)), n(0), Size::new(60.0, 20.0));
    let r = run(&g, &LayoutOptions::default());
    failures.push(("titled group-to-descendant label", g, r));
    let mut g = graph(2);
    nest(&mut g, 100, None);
    nest(&mut g, 101, Some(100));
    titled(&mut g);
    g.semantic.nodes[0].parent = Some(GroupId(101));
    link(&mut g, n(0), n(1));
    labeled(&mut g, n(0), n(0), Size::new(60.0, 20.0));
    let r = run(&g, &LayoutOptions::default());
    failures.push(("titled nested labeled self-loop", g, r));
    for (name, g, r) in &failures {
        eprint!("{name}: ");
        assert_eq!(outcome(g, &LayoutOptions::default(), r), "ok", "{name}");
    }
}

/// The validator accepts the layout of a 200-node DAG.
#[test]
fn validates_random_dag_scene() {
    let count = 200;
    let mut g = graph(count);
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = |bound: u32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound as u64) as u32
    };
    for i in 1..count {
        let a = next(i);
        link(&mut g, n(a), n(i));
        if i % 3 == 0 {
            let b = next(i);
            link(&mut g, n(b), n(i));
        }
    }
    let o = LayoutOptions::default();
    let r = run(&g, &o).unwrap();
    zonks_flow::validate::scene(&g, &o, &r.scene).unwrap();
}

/// `WorkBudget` bounds the complete solves (`metrics.candidates` counts
/// attempts) on a graph with crossings: per round up to the winner's, one
/// candidate (`candidates: 1`) or the attempt's order in its first
/// alignment, the second where the first misjudged it, and every one of the
/// first `candidates` (at most four) only where none so far is valid, then,
/// if the chosen order failed, the other order alike.
#[test]
fn candidate_budget_bound() {
    let mut g = graph(8);
    for (a, b) in [(0, 4), (0, 5), (1, 4), (1, 6), (2, 5), (2, 7), (3, 4), (3, 7), (0, 7), (3, 5)] {
        link(&mut g, n(a), n(b));
    }
    let o = LayoutOptions::default();
    for candidates in [1, 2, 4] {
        let mut request = LayoutRequest::new(&g, &o);
        request.budget.candidates = candidates;
        let r = layout(request).unwrap();
        let m = &r.metrics;
        eprintln!(
            "candidates {candidates}: attempts {} crossings {} search {} exploration {}",
            m.candidates, m.crossings, m.search_expansions, m.exploration_expansions
        );
        let rounds = m.refinement_rounds + 1;
        let per_order = (candidates as usize).min(4);
        assert!(m.candidates >= rounds);
        assert!(m.candidates <= 2 * per_order * rounds, "{}", m.candidates);
        if candidates == 1 {
            assert_eq!(m.candidates, rounds);
            assert_eq!(m.exploration_expansions, 0);
        }
    }
}

/// Tiny positive clearances: 1e-300 must not overflow `docks::allocate`'s
/// port capacity (a debug-build panic).
#[test]
fn tiny_clearance() {
    let mut g = graph(4);
    for (a, b) in [(0, 1), (0, 2), (0, 3), (1, 3)] {
        link(&mut g, n(a), n(b));
    }
    for clearance in [1e-3, 1e-6, 1e-9, 1e-300] {
        let o = LayoutOptions {
            edge_clearance: clearance,
            ..Default::default()
        };
        eprint!("clearance {clearance:e}: ");
        let r = std::panic::catch_unwind(|| run(&g, &o));
        match r {
            Ok(r) => show(&r),
            Err(_) => panic!("clearance {clearance:e} panicked"),
        }
    }
}

#[test]
fn size_sweep() {
    for exp in [6, 8, 10, 12, 14, 15, 16, 17, 18, 20, 30, 100, 200, 300] {
        for shape in 0..2 {
            let mut g = graph(3);
            let s = libm::pow(10.0, f64::from(exp));
            if shape == 0 {
                g.nodes[0].size = Size::new(s, 30.0);
            } else {
                g.nodes[0].size = Size::new(60.0, s);
            }
            link(&mut g, n(0), n(1));
            link(&mut g, n(1), n(2));
            eprint!("1e{exp} shape{shape}: ");
            // Beyond the supported extent (1e7) the input is refused.
            let expected = if exp < 7 { "ok" } else { "invalid-input" };
            assert_eq!(try_layout(&g, &LayoutOptions::default()), expected);
        }
    }
}

#[test]
fn zero_budgets() {
    let mut g = graph(6);
    for (a, b) in [(0, 1), (1, 2), (2, 0), (2, 3), (3, 4), (4, 5), (5, 3), (3, 3)] {
        link(&mut g, n(a), n(b));
    }
    let o = LayoutOptions::default();
    let outcomes: Vec<_> = [
        WorkBudget {
            ordering_sweeps: 0,
            rank_pivots: 0,
            search_expansions: 0,
            search_expansions_per_edge: 0,
            grid_vertices: 0,
            refinement_rounds: 0,
            candidates: 0,
            terminal_label_checks: 0,
            retry_relaxed: false,
        },
        WorkBudget {
            candidates: 0,
            ..Default::default()
        },
        WorkBudget {
            grid_vertices: 0,
            ..Default::default()
        },
        WorkBudget {
            ordering_sweeps: u32::MAX,
            rank_pivots: u32::MAX,
            refinement_rounds: u32::MAX,
            candidates: u32::MAX,
            search_expansions: usize::MAX,
            search_expansions_per_edge: usize::MAX,
            grid_vertices: usize::MAX,
            terminal_label_checks: usize::MAX,
            retry_relaxed: true,
        },
    ]
    .into_iter()
    .map(|budget| {
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        outcome(&g, &o, &layout(request))
    })
    .collect();
    // Without a candidate and without the relaxed retry (which grants one)
    // the budget is exhausted; every other budget lays out.
    assert_eq!(outcomes, ["budget-exhausted", "ok", "ok", "ok"]);
}

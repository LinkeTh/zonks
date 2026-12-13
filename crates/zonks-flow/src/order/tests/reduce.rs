//! Seeded starts, the barycenter sweeps and greedy switching.
use super::*;

/// The scorer's total of `g`'s current orders.
fn total(g: &Layered) -> f64 {
    let scorer = Scorer::new(g).unwrap();
    scorer.total(g, &g.positions())
}

#[test]
fn seeded_starts_keep_clusters_and_the_reduction_keeps_its_best_start() {
    let budget = WorkBudget::default();
    for seed in 0..100 {
        for start_seed in 0..32 {
            let mut start = random(seed);
            seed_order(&mut start, start_seed).unwrap();
            assert!(start.layers.iter().all(|l| start.contiguous(l)), "{seed}");
            assert!(consistent(&start), "{seed}/{start_seed}: {:?}", start.layers);
        }
        let g = random(seed);
        let mut reduced = g.clone();
        reduce(&mut reduced, budget).unwrap();
        assert!(reduced.layers.iter().all(|l| reduced.contiguous(l)), "{seed}");
        assert!(consistent(&reduced), "{seed}: {:?}", reduced.layers);
        // The expected result: every start's sweeps (up to the first
        // without crossings), the best-scored one (the first on ties),
        // then the end of the reduction.
        let scorer = Scorer::new(&g).unwrap();
        let mut best: Option<(f64, Layered)> = None;
        for (k, start) in seeds(g.nodes.len()).into_iter().enumerate() {
            let mut h = g.clone();
            if let Some(s) = start {
                seed_order(&mut h, s).unwrap();
            }
            respect_precedence(&mut h);
            sweep(&mut h, &scorer, budget, start_ranks(k, start), start).unwrap();
            let score = scorer.total(&h, &h.positions());
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, h));
            }
            if score == 0.0 {
                break;
            }
        }
        let mut expected = best.unwrap().1;
        finish(&mut expected, &scorer, budget).unwrap();
        assert_eq!(reduced.layers, expected.layers, "{seed}");
    }
}

/// A start may take more sweeps in a larger layering: the budget's, and as
/// many again per doubling of the vertices from twice `SWEEP_VERTICES` on; the
/// reduction takes one more restart per doubling.
#[test]
fn larger_layerings_may_sweep_longer() {
    let budget = |ordering_sweeps| WorkBudget {
        ordering_sweeps,
        ..WorkBudget::default()
    };
    for (vertices, limit) in [(0, 8), (255, 8), (256, 16), (511, 16), (512, 24), (5007, 48)] {
        assert_eq!(sweep_limit(budget(8), vertices), limit, "{vertices}");
    }
    assert_eq!(sweep_limit(budget(0), 5007), 0);
    // And more restarts: one per doubling; a small layering takes more.
    for (vertices, starts) in [(0, 13), (127, 13), (128, 5), (255, 5), (256, 6), (512, 7), (5007, 10)] {
        assert_eq!(seeds(vertices).len(), starts, "{vertices}");
    }
    // A layering keeps another one's starts and adds to them.
    assert!(seeds(5007).starts_with(&seeds(128)));
    assert!(seeds(0).starts_with(&seeds(5007)));
    // A hierarchy sweep takes `HIERARCHY_RESTARTS` restarts, `LARGE_HIERARCHY_RESTARTS` from
    // `LARGE_HIERARCHY` vertices on, from the same seeds.
    assert_eq!(hierarchy_seeds(0).len(), 7);
    assert!(hierarchy_seeds(0).starts_with(&seeds(128)));
    assert_eq!(hierarchy_seeds(1023).len(), 7);
    assert_eq!(hierarchy_seeds(1024).len(), 4);
    assert!(hierarchy_seeds(0).starts_with(&hierarchy_seeds(1024)));
    assert_eq!(sweep_limit(budget(u32::MAX), 5007), u32::MAX);
}

/// A layering of `per_layer` vertices in each of three layers, every
/// vertex below the first linked to two pseudo-random vertices of the
/// layer above: a start that keeps improving for several sweeps.
fn tangled(per_layer: usize) -> Layered {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let mut g = Layered::default();
    for li in 0..3 {
        let layer: Vec<VertexIx> = (0..per_layer)
            .map(|_| {
                g.nodes.push(WorkNode {
                    size: Size::new(10.0, 10.0),
                    rank: li as i64 * 2,
                    original: None,
                });
                g.cluster.push(None);
                g.border.push(None);
                VertexIx::new(g.nodes.len() - 1)
            })
            .collect();
        g.layers.push(layer);
    }
    for li in 1..3 {
        for i in 0..per_layer {
            for _ in 0..2 {
                let source = g.layers[l(li - 1)][next(per_layer)];
                g.links.push(Link {
                    source,
                    target: g.layers[l(li)][i],
                    edge: EdgeId(g.links.len() as u32),
                    source_offset: 0.0,
                    target_offset: 0.0,
                    source_port: None,
                    target_port: None,
                });
            }
        }
    }
    g
}

/// The meter units `f` charges.
fn units_of(f: impl FnOnce()) -> u64 {
    let meter = std::sync::Arc::new(crate::meter::Meter::new(None));
    crate::meter::scope(Some(meter.clone()), f);
    meter.spent()
}

/// A start over 300 vertices takes twice the budget's sweeps and greedy
/// passes (`sweep_limit`), and the hierarchy sweep over a nest of them
/// too: with `ordering_sweeps` 2, each runs more than two.
#[test]
fn larger_layerings_take_their_longer_sweep_limit() {
    let budget = WorkBudget {
        ordering_sweeps: 2,
        ..WorkBudget::default()
    };
    let g = tangled(100);
    assert_eq!(sweep_limit(budget, g.nodes.len()), 4);
    // One unit per vertex and link a sweep (or pass) visits.
    let per_sweep = (g.nodes.len() + g.links.len()) as u64;
    let scorer = Scorer::new(&g).unwrap();
    let mut swept = g.clone();
    let sweeps = units_of(|| {
        sweep(&mut swept, &scorer, budget, Ranks::Plain, None).unwrap();
    }) / per_sweep;
    assert!(sweeps > 2, "{sweeps} sweeps");
    let mut switched = g.clone();
    let passes = units_of(|| finish(&mut switched, &scorer, budget).unwrap()) / per_sweep;
    assert!(passes > 2, "{passes} greedy passes");
    // The hierarchy sweep of a nest with a linked child (of no ports):
    // with two sweeps per start, its starts and the nests' greedy passes
    // charge at most `bound`; it takes more.
    let mut nests = vec![
        Nest {
            g: g.clone(),
            parent: None,
            children: vec![(1, g.layers[l(0)][0])],
            outer: vec![],
        },
        Nest {
            g: layered(1, &[false], &[(0, 0)]),
            parent: Some(0),
            children: vec![],
            outer: vec![],
        },
    ];
    let members = (nests.iter()).map(|n| (n.g.nodes.len() + n.g.links.len()) as u64).sum::<u64>();
    let limit = u64::from(sweep_limit(budget, g.nodes.len() + 2));
    // Only the sweeps and the members' `finish` passes charge `Stage::Ordering` here.
    let bound = seeds(g.nodes.len() + 2).len() as u64 * 2 * members + limit * members;
    let spent = units_of(|| {
        hierarchy(&mut nests, budget).unwrap();
    });
    assert!(spent > bound, "{spent} <= {bound}");
}

/// The end of a reduction (greedy switching, the unlinked vertices
/// gathered) never scores worse than the swept order it starts from, and
/// keeps every cluster contiguous and sibling clusters in one order.
#[test]
fn greedy_switching_never_raises_the_score() {
    let budget = WorkBudget::default();
    let mut lowered = 0;
    for seed in 0..200 {
        let mut g = random(seed);
        respect_precedence(&mut g);
        let scorer = Scorer::new(&g).unwrap();
        sweep(&mut g, &scorer, budget, Ranks::Plain, None).unwrap();
        let before = total(&g);
        finish(&mut g, &scorer, budget).unwrap();
        let after = total(&g);
        assert!(after <= before, "{seed}: {before} -> {after}");
        lowered += usize::from(after < before);
        assert!(g.layers.iter().all(|l| g.contiguous(l)), "{seed}");
        assert!(consistent(&g), "{seed}: {:?}", g.layers);
    }
    assert!(lowered > 0);
}

#[test]
fn pairs_count_both_orders() {
    use super::super::reduce::pairs;
    // Left ends 0.1 and 0.5, right ends 0.3, 0.5 and 0.9: as they are,
    // 0.5 > 0.3 crosses; exchanged, 0.1 < each of three and 0.5 < 0.9.
    assert_eq!(pairs(&[0.1, 0.5], &[0.3, 0.5, 0.9]), (1, 4));
    assert_eq!(pairs(&[], &[0.3]), (0, 0));
}

#[test]
fn sweeps_stop_once_their_orders_repeat() {
    // Unbounded sweeps finish, with the orders a long bounded run gives.
    for seed in 0..50 {
        let run = |sweeps: u32| {
            let mut g = random(seed);
            let budget = WorkBudget {
                ordering_sweeps: sweeps,
                ..Default::default()
            };
            reduce(&mut g, budget).unwrap();
            g.layers
        };
        assert_eq!(run(u32::MAX), run(64), "{seed}");
    }
}

/// Lane mode: lanes keep their declared order through seeding, every
/// sweep and the whole reduction (each arrangement keeps it, so no order
/// the reduction scores breaks it); the declared order here is the reverse
/// of the clusters' model order.
#[test]
fn lanes_keep_their_declared_order_in_every_start_and_sweep() {
    for seed in 0..60 {
        let lanes = |mut g: Layered| {
            g.lanes = vec![Some(1), Some(0)].into();
            g
        };
        for start_seed in 0..16 {
            let mut start = lanes(random(seed));
            seed_order(&mut start, start_seed).unwrap();
            assert!(lanes_in_order(&start), "{seed}/{start_seed}");
            let scorer = Scorer::new(&start).unwrap();
            let ranks = start_ranks(start_seed as usize, Some(start_seed));
            sweep(&mut start, &scorer, WorkBudget::default(), ranks, Some(start_seed)).unwrap();
            assert!(lanes_in_order(&start), "{seed}/{start_seed}");
        }
        let mut g = lanes(random(seed));
        reduce(&mut g, WorkBudget::default()).unwrap();
        assert!(lanes_in_order(&g) && consistent(&g), "{seed}");
    }
}

/// ELK's port ranks: the fixed vertex `a` has links to both free vertices
/// (ordered by their places), `b` one to the second. Layer-total gives each
/// link a slot of its own, node-relative shares each vertex's slot.
#[test]
fn port_ranks_follow_both_distributions() {
    let g = layered(2, &[false, false], &[(0, 1), (0, 0), (1, 1)]);
    let scorer = Scorer::new(&g).unwrap();
    let pos = g.positions();
    let (mut links, mut rank) = (Vec::new(), Vec::new());
    for (ranks, expected, slot) in [
        (Ranks::LayerTotal, [2.0 / 4.0, 1.0 / 4.0, 3.0 / 4.0], 1.0 / 4.0),
        (Ranks::NodeRelative, [2.0 / 6.0, 1.0 / 6.0, 3.0 / 4.0], 1.0 / 2.0),
    ] {
        let width = port_ranks(&g, &scorer, &pos, l(0), l(1), true, ranks, &mut links, &mut rank);
        assert_eq!(width, slot);
        for (got, want) in rank.iter().zip(expected) {
            assert!((got - want).abs() < 1e-12, "{rank:?}");
        }
        // Upwards, the free layer's links take the ranks of the lower layer.
        port_ranks(&g, &scorer, &pos, l(1), l(0), false, ranks, &mut links, &mut rank);
        assert!(rank.iter().all(|r| r.is_finite()), "{rank:?}");
    }
}

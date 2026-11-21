#[test]
fn recompaction_matches_a_full_alignment() {
    // Random linked layerings widened by separations: whenever
    // `recompact` keeps the merge decisions, a full pass gives the same.
    // (Separations along the layer order practically never change a
    // decision: alignments do not cross, so blocks seldom wrap.)
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let (mut kept, mut redone) = (0, 0);
    for _ in 0..400 {
        let mut g = Layered {
            layers: IxVec::filled(2 + next(4), vec![]),
            ..Default::default()
        };
        for (li, layer) in g.layers.as_raw_mut().iter_mut().enumerate() {
            for _ in 0..1 + next(4) {
                layer.push(g.nodes.next_index());
                g.nodes.push(WorkNode {
                    size: Size::new(5.0 + next(3) as f64 * 5.0, 10.0),
                    rank: li as i64 * 2,
                    original: None,
                });
                g.cross_clearance.push((0.0, 0.0));
                g.cluster.push(None);
                g.border.push(None);
            }
        }
        for li in 1..g.layers.len() {
            for _ in 0..1 + next(5) {
                let (above, below) = (&g.layers[l(li - 1)], &g.layers[l(li)]);
                let (s, t) = (above[next(above.len())], below[next(below.len())]);
                g.links.push(Link {
                    source: s,
                    target: t,
                    edge: EdgeId(g.links.len() as u32),
                    source_offset: [0.0, 2.5, -15.0, 30.0][next(4)],
                    target_offset: 0.0,
                    source_port: None,
                    target_port: None,
                });
            }
        }
        for k in 0..4 {
            let Some((x, merges)) = alignment(&g, 10.0, k) else {
                continue;
            };
            let mut wide = g.clone();
            for _ in 0..1 + next(2) {
                let layer = &wide.layers[l(next(wide.layers.len()))];
                if layer.len() < 2 {
                    continue;
                }
                let i = next(layer.len() - 1);
                let (a, b) = (layer[i], layer[i + 1 + next(layer.len() - i - 1)]);
                let room = (x[b] - x[a]).abs() + [0.0, 1.0, 7.5, 40.0, 120.0][next(5)];
                // Now and then against the layer's order: no blocks fit.
                if next(8) == 0 {
                    wide.separation.push(separation(b, a, 1.0));
                } else {
                    wide.separation.push(separation(a, b, room));
                }
            }
            let full = alignment(&wide, 10.0, k).map(|r| r.0);
            match recompact(&wide, 10.0, k, &merges) {
                Some(short) => {
                    assert_eq!(Some(short), full, "{wide:?} {k}");
                    kept += 1;
                }
                None => redone += 1,
            }
        }
    }
    assert!(kept > 200 && redone > 20, "{kept} {redone}");
}
#[test]
fn local_merge_decisions_match_full_compaction() {
    // Random layerings with separations down to EPSILON's scale: every
    // merge decision of `Blocks` equals cloning and compacting.
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n) as usize
    };
    let (mut accepted, mut rejected) = (0, 0);
    for _ in 0..300 {
        let layers = 2 + next(3);
        let mut g = Layered {
            nodes: IxVec::new(),
            links: vec![],
            layers: IxVec::filled(layers, vec![]),
            precedence: vec![],
            semantic_count: 0,
            cross_clearance: IxVec::new(),
            clusters: IxVec::new(),
            cluster: IxVec::new(),
            border: IxVec::new(),
            separation: vec![],
            transits: IxVec::new(),
            transit_gaps: None,
            line_room: IxVec::new(),
            ports: IxVec::new(),
            large: false,
            lanes: IxVec::new(),
        };
        for (li, layer) in g.layers.as_raw_mut().iter_mut().enumerate() {
            for _ in 0..1 + next(4) {
                layer.push(g.nodes.next_index());
                g.nodes.push(WorkNode {
                    size: Size::new(next(3) as f64 * 5.0, 10.0),
                    rank: li as i64 * 2,
                    original: None,
                });
                g.cross_clearance.push((0.0, 0.0));
                g.cluster.push(None);
                g.border.push(None);
            }
        }
        let n = g.nodes.len();
        for _ in 0..next(4) {
            let (a, b) = (next(n as u64), next(n as u64));
            if a != b {
                let tiny = [0.0, 0.5, 0.75, 1.0, 1.5][next(5)] * EPSILON;
                g.separation
                    .push(separation(v(a), v(b), if next(2) == 0 { tiny } else { next(40) as f64 }));
            }
        }
        for right in [false, true] {
            let mut root: IxVec<VertexIx, VertexIx> = g.nodes.indices().collect();
            let mut shift = IxVec::filled(n, 0.0);
            let mut blocks = Blocks::new(&g, &root, &IxVec::filled(root.len(), 0.0), 10.0, right);
            for _ in 0..3 * n {
                let (a, b) = (next(n as u64), next(n as u64));
                let (from, to) = (root[v(a)], root[v(b)]);
                if from == to {
                    continue;
                }
                let offset = [0.0, 0.75 * EPSILON, 5.0, -5.0, 12.5][next(5)];
                let (mut r2, mut s2) = (root.clone(), shift.clone());
                for i in g.nodes.indices() {
                    if r2[i] == from {
                        r2[i] = to;
                        s2[i] += offset;
                    }
                }
                let expected = compact(&g, &r2, &s2, 10.0, right).is_some();
                let before = (root.clone(), shift.clone());
                let got = blocks.merge(&mut root, &mut shift, from, to, offset);
                assert_eq!(got, expected, "{g:?} {right} {from}->{to} {offset}");
                if got {
                    assert_eq!((root.clone(), shift.clone()), (r2, s2));
                    accepted += 1;
                } else {
                    // Bit-identical: a rollback by subtraction would drift.
                    assert_eq!((root.clone(), shift.clone()), before);
                    rejected += 1;
                }
            }
        }
    }
    assert!(accepted > 100 && rejected > 100, "{accepted} {rejected}");
}
/// Singleton layers (one vertex each) with the given separations.
fn singletons(n: usize, separation: Vec<(usize, usize, f64)>) -> Layered {
    Layered {
        nodes: (0..n)
            .map(|i| WorkNode {
                size: Size::default(),
                rank: 2 * i as i64,
                original: None,
            })
            .collect(),
        links: vec![],
        layers: (0..n).map(|i| vec![v(i)]).collect(),
        precedence: vec![],
        semantic_count: 0,
        cross_clearance: IxVec::filled(n, (0.0, 0.0)),
        clusters: IxVec::new(),
        cluster: IxVec::filled(n, None),
        border: IxVec::filled(n, None),
        separation: separation.into_iter().map(|(a, b, d)| self::separation(v(a), v(b), d)).collect(),
        transits: IxVec::new(),
        transit_gaps: None,
        line_room: IxVec::new(),
        ports: IxVec::new(),
        large: false,
        lanes: IxVec::new(),
    }
}
/// One merge through `Blocks` against clone-and-compact.
fn check_merge(g: &Layered, from: usize, to: usize, offset: f64) {
    let n = g.nodes.len();
    let (from, to) = (v(from), v(to));
    let (mut root, mut shift): (IxVec<VertexIx, VertexIx>, IxVec<VertexIx, f64>) = (g.nodes.indices().collect(), IxVec::filled(n, 0.0));
    let mut blocks = Blocks::new(g, &root, &IxVec::filled(root.len(), 0.0), 10.0, false);
    let (mut r2, mut s2) = (root.clone(), shift.clone());
    for i in g.nodes.indices() {
        if r2[i] == from {
            r2[i] = to;
            s2[i] += offset;
        }
    }
    let expected = compact(g, &r2, &s2, 10.0, false).is_some();
    assert_eq!(blocks.merge(&mut root, &mut shift, from, to, offset), expected);
}
/// A sequence of merges through `Blocks` against clone-and-compact.
fn check_merges(g: &Layered, merges: &[(usize, usize, f64)]) {
    let n = g.nodes.len();
    let (mut root, mut shift): (IxVec<VertexIx, VertexIx>, IxVec<VertexIx, f64>) = (g.nodes.indices().collect(), IxVec::filled(n, 0.0));
    let mut blocks = Blocks::new(g, &root, &IxVec::filled(root.len(), 0.0), 10.0, false);
    for &(a, b, offset) in merges {
        let (from, to) = (root[v(a)], root[v(b)]);
        let (mut r2, mut s2) = (root.clone(), shift.clone());
        for i in g.nodes.indices() {
            if r2[i] == from {
                r2[i] = to;
                s2[i] += offset;
            }
        }
        let expected = compact(g, &r2, &s2, 10.0, false).is_some();
        assert_eq!(blocks.merge(&mut root, &mut shift, from, to, offset), expected, "{a}->{b} {offset}");
    }
}
#[test]
fn merges_at_rounding_limits_match_full_compaction() {
    // An internal distance just below EPSILON that a later shift moves
    // past it.
    let g = singletons(3, vec![(0, 1, 1.0000000999999998)]);
    check_merges(&g, &[(1, 0, 1.0), (0, 2, 16.0)]);
    // Incoming requirements that round up past the seeded position.
    let k = (1u64 << 42) as f64;
    let g = singletons(4, vec![(0, 1, 0.1 * k), (1, 2, 0.4 * k)]);
    check_merges(&g, &[(2, 3, 0.2 * k), (3, 0, (0.3 * k).next_up())]);
    // A positive cycle hidden by absorption into huge positions.
    let (h, d) = (1e12, 6e-5);
    let g = singletons(4, vec![(3, 0, h), (0, 1, d), (1, 0, d)]);
    check_merges(&g, &[(3, 2, -h)]);
    let g = singletons(4, vec![(3, 2, h), (0, 1, d), (1, 2, d)]);
    check_merges(&g, &[(2, 0, 0.0)]);
    // A positive cycle of sub-ulp weights held up by a large position.
    let mut edges = vec![(0, 1, 9e6)];
    edges.extend((1..=256).map(|i| (i, i + 1, 1.0 + 1.0 / (1u64 << 31) as f64)));
    check_merges(&singletons(259, edges), &[(257, 1, 256.0), (0, 258, -9e6)]);
}
#[test]
fn merges_around_tolerated_cycles_match_full_compaction() {
    // A tiny 2-cycle Bellman-Ford tolerates, then a clear merge.
    let g = singletons(3, vec![(0, 1, 0.75 * EPSILON), (1, 0, 0.75 * EPSILON)]);
    check_merge(&g, 0, 2, -5.0);
    // A long chain of edges each below EPSILON closed into a cycle: the
    // path is long, yet Bellman-Ford accepts.
    let n = 1335;
    let g = singletons(n, (0..n - 1).map(|i| (i, i + 1, 0.75 * EPSILON)).collect());
    check_merge(&g, n - 1, 0, 0.0);
}
#[test]
fn transits_of_the_large_structure_use_their_own_gaps() {
    // Vertices 0 and 1 are transits, 2 a node; anchors and other
    // zero-size vertices are no transits.
    let mut g = Layered {
        nodes: vec![
            WorkNode {
                size: Size::default(),
                rank: 0,
                original: None,
            };
            4
        ]
        .into(),
        links: vec![],
        layers: vec![vec![v(0), v(1), v(2), v(3)]].into(),
        precedence: vec![],
        semantic_count: 0,
        cross_clearance: IxVec::filled(4, (0.0, 0.0)),
        clusters: IxVec::new(),
        cluster: IxVec::filled(4, None),
        border: IxVec::filled(4, None),
        separation: vec![],
        transits: vec![true, true].into(),
        transit_gaps: None,
        line_room: IxVec::new(),
        ports: IxVec::new(),
        large: false,
        lanes: IxVec::new(),
    };
    assert_eq!(pair_gap(&g, v(0), v(1), 50.0), 50.0);
    g.transit_gaps = Some((20.0, 30.0));
    assert_eq!(pair_gap(&g, v(0), v(1), 50.0), 20.0);
    assert_eq!(pair_gap(&g, v(1), v(2), 50.0), 30.0);
    assert_eq!(pair_gap(&g, v(2), v(3), 50.0), 50.0);
}
use super::*;

/// Vertex `i` of a test graph.
fn v(i: usize) -> VertexIx {
    VertexIx::new(i)
}
/// Layer `i` of a test graph.
fn l(i: usize) -> LayerIx {
    LayerIx::new(i)
}
fn separation(before: VertexIx, after: VertexIx, distance: f64) -> Separation {
    Separation { before, after, distance }
}
#[test]
fn all_candidates_respect_width_and_port_constraints() {
    let g = Layered {
        nodes: vec![
            WorkNode {
                size: Size::new(90.0, 30.0),
                rank: 0,
                original: Some(0),
            },
            WorkNode {
                size: Size::new(20.0, 30.0),
                rank: 0,
                original: Some(1),
            },
            WorkNode {
                size: Size::new(160.0, 30.0),
                rank: 1,
                original: Some(2),
            },
            WorkNode {
                size: Size::new(35.0, 30.0),
                rank: 1,
                original: Some(3),
            },
        ]
        .into(),
        links: vec![
            Link {
                source: v(0),
                target: v(2),
                edge: EdgeId(0),
                source_offset: 12.0,
                target_offset: -10.0,
                source_port: None,
                target_port: None,
            },
            Link {
                source: v(1),
                target: v(3),
                edge: EdgeId(1),
                source_offset: 0.0,
                target_offset: 0.0,
                source_port: None,
                target_port: None,
            },
        ],
        layers: vec![vec![v(0), v(1)], vec![v(2), v(3)]].into(),
        precedence: vec![],
        semantic_count: 4,
        cross_clearance: IxVec::filled(4, (0.0, 0.0)),
        cluster: IxVec::filled(4, None),
        border: IxVec::filled(4, None),
        ..Default::default()
    };
    for x in candidates(&g, 20.0, None).unwrap() {
        assert!(x[v(1)] - x[v(0)] >= 75.0 - EPSILON);
        assert!(x[v(3)] - x[v(2)] >= 117.5 - EPSILON);
        assert!((x[v(0)] + 12.0 - x[v(2)] + 10.0).abs() < EPSILON);
    }
}

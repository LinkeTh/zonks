//! The scorer and its cache: window counts, shifts and detours.
use super::*;

#[test]
fn small_and_large_windows_agree_on_crossings_at_tied_ports() {
    for count in [63, 64, 65] {
        // Every pair crosses, except the three links sharing a lower port.
        // The last upper position crosses every earlier one (including bit
        // 63 in the 64-link path). Binary layer coordinates make exact ties.
        let links: Vec<_> = (0..count).map(|i| (i, count - 1 - i.max(2))).collect();
        let mut g = layered(128, &[false; 128], &links);
        g.links[0].target_port = Some(0.5); // Force the port-aware count.
        for near in [false, true] {
            if near {
                g.links[1].target_port = Some(0.5 + EPSILON * 128.0 / PORT_SPREAD / 4.0);
            }
            let scorer = Scorer::new(&g).unwrap();
            let expected = count * (count - 1) / 2 - 3;
            let counted = scorer.window(&g.positions(), 0);
            assert_eq!(counted, expected);

            // Pad with rightmost links crossing nothing to get the Fenwick
            // count of the very same inversions and port coordinates.
            let mut padded = g.clone();
            let mut right = padded.links[0].clone();
            right.source = g.layers[l(0)][127];
            right.target = g.layers[l(1)][127];
            right.target_port = None;
            padded.links.resize(65, right);
            let reference = Scorer::new(&padded).unwrap();
            assert_eq!(counted, reference.window(&padded.positions(), 0));
        }
    }
}

#[test]
fn links_passing_a_cluster_side_count_as_detours() {
    // Cluster 0 spans two layers with member m0 -> m1 (edge 0). Edge 1
    // runs from a above the box in layer 0 to b below it in layer 1: it
    // crosses m0 -> m1 and both box sides. Ending on m1 instead, it
    // enters the cluster (its side crossing is legal) and shares m1 with
    // m0 -> m1.
    for (target_inside, expected) in [(false, 3), (true, 0)] {
        let mut g = Layered::default();
        let node = |g: &mut Layered, rank, original, cluster, border| {
            g.nodes.push(WorkNode {
                size: Size::new(10.0, 10.0),
                rank,
                original,
            });
            g.cluster.push(cluster_ix(cluster));
            g.border.push(border_of(border));
            VertexIx::new(g.nodes.len() - 1)
        };
        g.clusters.push(Cluster { parent: None });
        let a = node(&mut g, 0, Some(0), None, None);
        let s0 = node(&mut g, 0, None, Some(0), Some((0, true)));
        let m0 = node(&mut g, 0, Some(1), Some(0), None);
        let e0 = node(&mut g, 0, None, Some(0), Some((0, false)));
        let s1 = node(&mut g, 2, None, Some(0), Some((0, true)));
        let m1 = node(&mut g, 2, Some(2), Some(0), None);
        let e1 = node(&mut g, 2, None, Some(0), Some((0, false)));
        let b = node(&mut g, 2, Some(3), None, None);
        g.layers = vec![vec![a, s0, m0, e0], vec![s1, m1, e1, b]].into();
        g.semantic_count = 4;
        for (edge, source, target) in [(0, m0, m1), (1, a, if target_inside { m1 } else { b })] {
            g.links.push(Link {
                source,
                target,
                edge: EdgeId(edge),
                source_offset: 0.0,
                target_offset: 0.0,
                source_port: None,
                target_port: None,
            });
        }
        let scorer = Scorer::new(&g).unwrap();
        assert_eq!(scorer.window(&g.positions(), 0), expected, "{target_inside}");
    }
}

#[test]
fn moving_a_border_rescores_both_neighbouring_windows() {
    // Cluster 0 spans layers 1 to 3; no link touches layer 1, where its
    // member m1 sits. A long link a -> b passes the cluster's layers.
    // Moving x past the block in layer 1 changes the detours of window
    // 1, which only the border makes layer 1 affect.
    let mut g = Layered {
        clusters: vec![Cluster { parent: None }].into(),
        ..Default::default()
    };
    let node = |g: &mut Layered, rank, original, cluster, border| {
        g.nodes.push(WorkNode {
            size: Size::new(10.0, 10.0),
            rank,
            original,
        });
        g.cluster.push(cluster_ix(cluster));
        g.border.push(border_of(border));
        VertexIx::new(g.nodes.len() - 1)
    };
    let a = node(&mut g, 0, Some(0), None, None);
    let a2 = node(&mut g, 0, Some(6), None, None);
    let mut layers = vec![vec![a, a2]];
    let mut members = vec![];
    for rank in [2, 4, 6] {
        let s = node(&mut g, rank, None, Some(0), Some((0, true)));
        let m = node(&mut g, rank, Some(members.len() + 1), Some(0), None);
        let e = node(&mut g, rank, None, Some(0), Some((0, false)));
        layers.push(vec![s, m, e]);
        members.push(m);
    }
    let x = node(&mut g, 2, Some(4), None, None);
    layers[1].push(x);
    let b = node(&mut g, 6, Some(5), None, None);
    let y = node(&mut g, 6, Some(7), None, None);
    layers[3].splice(0..0, [y, b]);
    g.layers = IxVec::from_raw(layers);
    g.semantic_count = 8;
    for (edge, source, target) in [(0, a, b), (1, members[1], members[2])] {
        g.links.push(Link {
            source,
            target,
            edge: EdgeId(edge),
            source_offset: 0.0,
            target_offset: 0.0,
            source_port: None,
            target_port: None,
        });
    }
    let scorer = Scorer::new(&g).unwrap();
    let mut pos = g.positions();
    let mut cache = ScoreCache::new(&scorer, &g);
    let t0 = cache.total(&scorer, &g, &pos);
    assert_eq!(t0, scorer.total(&g, &pos));
    // x moves from below the block to above it: the link (about 0.27
    // of layer 1's width) now enters the box between layers 1 and 2.
    g.layers[l(1)].rotate_right(1);
    sync(&g, &mut pos, l(1));
    // The layer's change rescores the windows it affects, both of them.
    cache.invalidate(&scorer, l(1));
    let t1 = cache.total(&scorer, &g, &pos);
    assert_ne!(t0, t1);
    assert_eq!(t1, scorer.total(&g, &pos));
}

#[test]
fn a_cluster_without_one_of_its_borders_fails_scoring() {
    let g = layered(2, &[true, true], &[(0, 1), (1, 0)]);
    let mut broken = g.clone();
    let end = broken.layers[l(1)].remove(2);
    assert_eq!(g.border[end], border_of(Some((0, false))));
    let failed = |e: &LayoutError| matches!(e, LayoutError::Internal(d) if d.code == "cluster-border");
    let Err(error) = Scorer::new(&broken) else {
        panic!("scored a cluster without its end border");
    };
    assert!(failed(&error), "{error:?}");
    // Nor without its start border.
    let mut headless = g.clone();
    let start = headless.layers[l(1)].remove(0);
    assert_eq!(g.border[start], border_of(Some((0, true))));
    let Err(error) = Scorer::new(&headless) else {
        panic!("scored a cluster without its start border");
    };
    assert!(failed(&error), "{error:?}");
    // The reduction scores first and passes the error on.
    let error = reduce(&mut broken, WorkBudget::default()).unwrap_err();
    assert!(failed(&error), "{error:?}");
}

/// A chain with a lower port and a link from every layer to the last.
fn fan_in(n: usize) -> Layered {
    let mut g = Layered::default();
    for i in 0..n {
        let mut layer = Vec::new();
        for j in 0..2 {
            let id = g.nodes.push(WorkNode {
                size: Size::new(10.0, 10.0),
                rank: (i * i + i) as i64,
                original: Some(2 * i + j),
            });
            g.cluster.push(None);
            g.border.push(None);
            layer.push(id);
        }
        g.layers.push(layer);
    }
    g.semantic_count = n * 2;
    for i in 0..n - 1 {
        for (source, target) in [(g.layers[l(i)][0], g.layers[l(i + 1)][1]), (g.layers[l(i)][1], g.layers[l(n - 1)][0])] {
            g.links.push(Link {
                source,
                target,
                edge: EdgeId(g.links.len() as u32),
                source_offset: 0.0,
                target_offset: 0.0,
                source_port: None,
                target_port: Some(0.6),
            });
        }
    }
    g
}

#[test]
fn each_link_has_one_scoring_record_across_growing_rank_spans() {
    // A chain with a lower port and a link from every layer to the final
    // layer. Numerical ranks are deliberately uneven.
    for n in [16, 80, 160] {
        let mut g = fan_in(n);
        let mut scorer = Scorer::new(&g).unwrap();
        assert_eq!(scorer.stored_pieces(), g.links.len());
        let pos = g.positions();
        for port in [0.6, 0.9] {
            for link in &mut g.links {
                link.target_port = Some(port);
            }
            scorer.reshift(&g);
            // The chain link crosses each currently active fan-in link, once
            // in this window. Fan-in links approach the same port in order.
            for w in (0..n - 1).rev() {
                assert_eq!(scorer.window(&pos, w), w + 1, "size {n}, window {w}, port {port}");
            }
        }
        // Moving the destination port left puts some fan-in links beyond
        // the chain before the last window.
        for link in &mut g.links {
            link.target_port = Some(0.0);
        }
        scorer.reshift(&g);
        assert!(scorer.window(&pos, n - 2) < n - 1);
    }
}

#[test]
fn overlapping_intervals_agree_with_pairwise_crossings() {
    for sparse_tail in [false, true] {
        let mut g = fan_in(16);
        for (i, pair) in g.links.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            // Mixed endings: dense interleaved intervals, or one long link
            // beside many short links expiring before it.
            let end = if sparse_tail && i > 0 {
                (i + 2).min(15)
            } else if !sparse_tail && i % 2 == 0 {
                i + ((15 - i) / 2).max(1)
            } else {
                15
            };
            pair[1].target = g.layers[l(end)][0];
            pair[1].target_port = Some(0.23 + 0.03 * i as f64);
        }
        let scorer = Scorer::new(&g).unwrap();
        let pos = g.positions();
        for w in (0..15).rev() {
            let low = g.nodes[g.layers[l(w)][0]].rank;
            let high = g.nodes[g.layers[l(w + 1)][0]].rank;
            let mut segments = Vec::new();
            for (i, link) in g.links.iter().enumerate() {
                let start = g.nodes[link.source].rank;
                let end = g.nodes[link.target].rank;
                if start <= low && high <= end {
                    let x = scorer.end_coordinate(&g, &pos, i, true);
                    let y = scorer.end_coordinate(&g, &pos, i, false);
                    let at = |rank| x + (y - x) * (rank - start) as f64 / (end - start) as f64;
                    segments.push((at(low), at(high)));
                }
            }
            let mut expected = 0;
            for (i, &(x, y)) in segments.iter().enumerate() {
                expected += segments[..i]
                    .iter()
                    .filter(|&&(a, b)| (x < a && y > b + EPSILON) || (a < x && b > y + EPSILON))
                    .count();
            }
            assert_eq!(scorer.window(&pos, w), expected, "window {w}");
        }
    }
}

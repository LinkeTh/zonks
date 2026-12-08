use super::reduce::{Ranks, finish, hierarchy_seeds, port_ranks, seed_order, seeds, start_ranks, sweep, sweep_limit};
use super::*;

/// Vertex `i` of a test graph.
fn v(i: usize) -> VertexIx {
    VertexIx::new(i)
}
/// Layer `i` of a test graph.
fn l(i: usize) -> LayerIx {
    LayerIx::new(i)
}
/// A test graph's cluster of a vertex, from its index.
fn cluster_ix(c: Option<usize>) -> Option<ClusterIx> {
    c.map(ClusterIx::new)
}
/// A test graph's border of a vertex, from `(cluster, start)`.
fn border_of(b: Option<(usize, bool)>) -> Option<Border> {
    b.map(|(c, start)| Border {
        cluster: ClusterIx::new(c),
        start,
    })
}

mod exchange;
mod hierarchy;
mod reduce;
mod scoring;
mod trace;

/// Two layers: `top` vertices, then `bottom` given as units (a vertex, or
/// a cluster holding one vertex), with links by index into the result.
fn layered(top: usize, bottom: &[bool], links: &[(usize, usize)]) -> Layered {
    let mut g = Layered::default();
    let node = |g: &mut Layered, rank: i64, cluster: Option<usize>, border| {
        g.nodes.push(WorkNode {
            size: Size::new(10.0, 10.0),
            rank,
            original: None,
        });
        g.cluster.push(cluster_ix(cluster));
        g.border.push(border_of(border));
        VertexIx::new(g.nodes.len() - 1)
    };
    let first: Vec<VertexIx> = (0..top).map(|_| node(&mut g, 0, None, None)).collect();
    g.layers.push(first);
    let mut layer = Vec::new();
    let mut members = Vec::new();
    for &clustered in bottom {
        if clustered {
            let c = g.clusters.len();
            g.clusters.push(Cluster { parent: None });
            layer.push(node(&mut g, 2, Some(c), Some((c, true))));
            let v = node(&mut g, 2, Some(c), None);
            layer.push(v);
            members.push(v);
            layer.push(node(&mut g, 2, Some(c), Some((c, false))));
        } else {
            let v = node(&mut g, 2, None, None);
            layer.push(v);
            members.push(v);
        }
    }
    g.layers.push(layer);
    for &(s, t) in links {
        g.links.push(Link {
            source: v(s),
            target: members[t],
            edge: EdgeId(0),
            source_offset: 0.0,
            target_offset: 0.0,
            source_port: None,
            target_port: None,
        });
    }
    g
}

/// A deterministic pseudo-random layering: three layers, two sibling
/// clusters spanning the last two, free vertices, links between
/// adjacent layers.
fn random(seed: u64) -> Layered {
    let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut next = |n: u64| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 33) % n) as usize
    };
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
    g.clusters = vec![Cluster { parent: None }, Cluster { parent: None }].into();
    let mut members = vec![Vec::new(); 3];
    let mut semantic = 0;
    let mut layers = vec![Vec::new(); 3];
    for v in 0..3 {
        let u = node(&mut g, 0, Some(semantic), None, None);
        semantic += 1;
        layers[0].push(u);
        members[0].push(u);
        let _ = v;
    }
    for li in 1..3 {
        let mut units: Vec<Vec<VertexIx>> = Vec::new();
        for c in 0..2 {
            let mut block = vec![node(&mut g, li as i64 * 2, None, Some(c), Some((c, true)))];
            for _ in 0..1 + next(2) {
                let v = node(&mut g, li as i64 * 2, Some(semantic), Some(c), None);
                semantic += 1;
                block.push(v);
                members[li].push(v);
            }
            block.push(node(&mut g, li as i64 * 2, None, Some(c), Some((c, false))));
            units.push(block);
        }
        for _ in 0..1 + next(2) {
            let v = node(&mut g, li as i64 * 2, Some(semantic), None, None);
            semantic += 1;
            units.insert(next(units.len() as u64 + 1), vec![v]);
            members[li].push(v);
        }
        layers[li] = units.concat();
    }
    g.layers = IxVec::from_raw(layers);
    g.semantic_count = semantic;
    for li in 0..2 {
        for _ in 0..4 {
            let s = members[li][next(members[li].len() as u64)];
            let t = members[li + 1][next(members[li + 1].len() as u64)];
            g.links.push(Link {
                source: s,
                target: t,
                edge: EdgeId(g.links.len() as u32),
                source_offset: 0.0,
                target_offset: 0.0,
                source_port: None,
                target_port: None,
            });
        }
    }
    g
}

/// Sibling clusters in one order in every layer.
fn consistent(g: &Layered) -> bool {
    sibling_orders_agree(g)
}

#[test]
fn an_anchor_lies_inside_its_groups_ancestors_only() {
    // Parent cluster 0 holds cluster 1; an edge from outside ends on
    // cluster 1 itself (its anchor): it enters 0, not 1.
    let mut g = Layered {
        clusters: vec![
            Cluster { parent: None },
            Cluster {
                parent: Some(ClusterIx::new(0)),
            },
        ]
        .into(),
        ..Default::default()
    };
    let node = |g: &mut Layered, original, cluster| {
        g.nodes.push(WorkNode {
            size: Size::new(10.0, 10.0),
            rank: 0,
            original,
        });
        g.cluster.push(cluster_ix(cluster));
        g.border.push(None);
        VertexIx::new(g.nodes.len() - 1)
    };
    let outside = node(&mut g, Some(0), None);
    let anchor = node(&mut g, None, Some(1));
    g.layers = IxVec::from_raw(vec![vec![outside], vec![anchor]]);
    g.nodes[anchor].rank = 2;
    g.links.push(Link {
        source: outside,
        target: anchor,
        edge: EdgeId(7),
        source_offset: 0.0,
        target_offset: 0.0,
        source_port: None,
        target_port: None,
    });
    let scorer = Scorer::new(&g).unwrap();
    assert!(scorer.entering.contains(&(EdgeId(7), ClusterIx::new(0))));
    assert!(!scorer.entering.contains(&(EdgeId(7), ClusterIx::new(1))));
}

#[test]
fn a_layer_without_its_borders_fails_and_leaves_the_scratch_clean() {
    let g = layered(2, &[true, true], &[(0, 1), (1, 0)]);
    let reverse = &mut |_: Option<ClusterIx>, units: &mut Vec<Unit>| units.reverse();
    let expected = g.arrange(&g.layers[l(1)], reverse).unwrap();
    // The first cluster's end border is missing.
    let mut broken = g.clone();
    let end = broken.layers[l(1)].remove(2);
    assert_eq!(g.border[end], border_of(Some((0, false))));
    let arranged = |e: &LayoutError| matches!(e, LayoutError::Internal(d) if d.code == "arrange-layer");
    let error = broken.arrange(&broken.layers[l(1)], reverse).unwrap_err();
    assert!(arranged(&error), "{error:?}");
    // A panicking `order` leaves the scratch clean too.
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| g.arrange(&g.layers[l(1)], &mut |_, _| panic!("order"))));
    assert!(panicked.is_err());
    assert_eq!(g.arrange(&g.layers[l(1)], reverse).unwrap(), expected);
    // A seeded start and the reduction (whose sweeps arrange clustered
    // layers) pass the error on: without both its borders the cluster is
    // scored (outside its layers), but its member is not arranged.
    let mut headless = g.clone();
    headless.layers[l(1)].retain(|&v| g.border[v].is_none_or(|b| b.cluster != ClusterIx::new(0)));
    assert_eq!(headless.layers[l(1)].len(), g.layers[l(1)].len() - 2);
    let error = seed_order(&mut headless.clone(), 1).unwrap_err();
    assert!(arranged(&error), "{error:?}");
    let error = reduce(&mut headless, WorkBudget::default()).unwrap_err();
    assert!(arranged(&error), "{error:?}");
    assert_eq!(g.arrange(&g.layers[l(1)], reverse).unwrap(), expected);
}

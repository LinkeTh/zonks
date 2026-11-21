//! Replayed and patched orders.
use super::*;

#[test]
fn replay_keeps_hard_order_rules() {
    // Two sibling clusters (start border, member, end border) in each of
    // two layers.
    let mut g = Layered {
        clusters: vec![Cluster { parent: None }, Cluster { parent: None }].into(),
        ..Default::default()
    };
    for rank in [0, 2] {
        let mut layer = vec![];
        for c in 0..2 {
            for border in [Some((c, true)), None, Some((c, false))] {
                g.nodes.push(WorkNode {
                    size: Size::new(10.0, 10.0),
                    rank,
                    original: None,
                });
                g.cluster.push(cluster_ix(Some(c)));
                g.border.push(border_of(border));
                layer.push(v(g.nodes.len() - 1));
            }
        }
        g.layers.push(layer);
    }
    let flipped = |layer: &[VertexIx]| [&layer[3..], &layer[..3]].concat();
    let trace = |layers: IxVec<LayerIx, Vec<VertexIx>>| OrderTrace {
        layers,
        graph: None,
        swept_root: None,
    };
    let original = g.layers.clone();
    // Both layers flipped: valid.
    let both = trace(original.iter().map(|l| flipped(l)).collect());
    assert!(g.replay(&both));
    assert_eq!(g.layers, both.layers);
    g.layers = original.clone();
    // Sibling clusters in different orders in two layers.
    assert!(!g.replay(&trace(IxVec::from_raw(vec![flipped(&original[l(0)]), original[l(1)].clone()]))));
    assert_eq!(g.layers, original);
    // A member outside its cluster's borders.
    let mut split = original.clone();
    split[l(0)].swap(1, 4);
    assert!(!g.replay(&trace(split)));
    assert_eq!(g.layers, original);
    // A hard precedence within a layer.
    g.precedence = vec![(original[l(1)][0], original[l(1)][3])];
    assert!(!g.replay(&both));
    assert_eq!(g.layers, original);
    // Another layering's vertices.
    let mut other = original.clone();
    other[l(0)].push(v(99));
    assert!(!g.replay(&trace(other)));
    assert_eq!(g.layers, original);
}

//! Order rules: hard precedence within each layer, and one relative order of
//! sibling clusters in every layer they share.
use super::*;

/// Whether every pair of sibling clusters has one relative order in all
/// layers where both appear (placement requires it).
pub(super) fn sibling_orders_agree(g: &Layered) -> bool {
    let mut seen = std::collections::BTreeMap::<(ClusterIx, ClusterIx), bool>::new();
    for layer in &g.layers {
        let starts: Vec<ClusterIx> = layer.iter().filter_map(|&v| g.opens(v)).collect();
        for (i, &a) in starts.iter().enumerate() {
            for &b in &starts[i + 1..] {
                if g.parent(a) != g.parent(b) {
                    continue;
                }
                let key = (a.min(b), a.max(b));
                if *seen.entry(key).or_insert(a < b) != (a < b) {
                    return false;
                }
            }
        }
    }
    true
}

/// Reorder one layer to respect hard precedence, keeping the current order
/// wherever the constraints allow.
pub(super) fn respect_layer(g: &mut Layered, li: LayerIx, positions: &IxVec<VertexIx, usize>) {
    // Each step takes the earliest vertex (by `positions`, distinct within
    // the layer) whose predecessors in the layer are all placed.
    let layer = &g.layers[li];
    let mut slot = std::collections::BTreeMap::new();
    for (i, &v) in layer.iter().enumerate() {
        slot.insert(v, i);
    }
    let mut pending = vec![0usize; layer.len()];
    let mut after = vec![Vec::new(); layer.len()];
    for &(a, b) in &g.precedence {
        if let (Some(&i), Some(&j)) = (slot.get(&a), slot.get(&b)) {
            pending[j] += 1;
            after[i].push(j);
        }
    }
    if pending.iter().all(|&p| p == 0) {
        // No constraint inside the layer: the order by `positions`.
        let mut ordered = layer.clone();
        ordered.sort_by_key(|&v| positions[v]);
        g.layers[li] = ordered;
        return;
    }
    let mut ready: std::collections::BinaryHeap<_> = (0..layer.len())
        .filter(|&i| pending[i] == 0)
        .map(|i| std::cmp::Reverse((positions[layer[i]], i)))
        .collect();
    let mut ordered = Vec::with_capacity(layer.len());
    while let Some(std::cmp::Reverse((_, i))) = ready.pop() {
        ordered.push(layer[i]);
        for &j in &after[i] {
            pending[j] -= 1;
            if pending[j] == 0 {
                ready.push(std::cmp::Reverse((positions[layer[j]], j)));
            }
        }
    }
    assert_eq!(ordered.len(), layer.len(), "validated order constraints are acyclic");
    g.layers[li] = ordered;
}

/// Give sibling clusters one order in every layer, by their mean position
/// over the layers they span: each layer permutes its sibling clusters among
/// the slots they occupy, other units keep their slots.
pub(super) fn harmonize(g: &mut Layered, scorer: &Scorer, pos: &mut IxVec<VertexIx, usize>) -> Result<(), LayoutError> {
    let mut mean = vec![(0.0, 0usize); g.clusters.len()];
    for v in g.nodes.indices() {
        if let Some(c) = g.opens(v) {
            mean[c.index()].0 += scorer.coordinate(pos, v);
            mean[c.index()].1 += 1;
        }
    }
    // Lanes keep their declared order: `Layered::arrange`.
    let key = |c: ClusterIx| mean[c.index()].0 / mean[c.index()].1.max(1) as f64;
    for li in g.layers.indices() {
        let arranged = g.arrange(&g.layers[li], &mut |_, units| {
            let slots: Vec<usize> = (0..units.len()).filter(|&i| matches!(units[i], Unit::Cluster(_))).collect();
            let mut clusters: Vec<Unit> = slots.iter().map(|&i| units[i]).collect();
            clusters.sort_by(|a, b| match (a, b) {
                (Unit::Cluster(x), Unit::Cluster(y)) => key(*x).total_cmp(&key(*y)).then(x.cmp(y)),
                _ => unreachable!(),
            });
            for (slot, unit) in slots.into_iter().zip(clusters) {
                units[slot] = unit;
            }
        })?;
        g.layers[li] = arranged;
        sync(g, pos, li);
    }
    Ok(())
}
/// Whether every layer holds the lanes in their declared order (lane mode;
/// every arrangement keeps it: `Layered::arrange`).
pub(crate) fn lanes_in_order(g: &Layered) -> bool {
    g.layers.iter().all(|layer| {
        let lanes: Vec<usize> = layer.iter().filter_map(|&v| g.opens(v).and_then(|c| g.lane(c))).collect();
        lanes.windows(2).all(|w| w[0] < w[1])
    })
}
pub(super) fn respect_precedence(g: &mut Layered) {
    let positions = g.positions();
    for li in g.layers.indices() {
        respect_layer(g, li, &positions);
    }
}

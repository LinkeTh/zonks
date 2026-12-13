//! Sifting (Matuszewski et al.): each vertex moves to the place of its
//! layer where its links cross fewest, layer by layer until a pass moves
//! none. Greedy switching only exchanges neighbours and stops where no
//! single exchange helps; a vertex may still have a better place further
//! away. A layer of dummies with one link in and one out each (label
//! vertices, long-edge transits) outside groups holds no order of its own:
//! sorted by its chains' ends, it crosses exactly as the chains would
//! between the layers on either side, but a vertex moved away from its
//! dummies crosses them first. Such transparent layers are not sifted:
//! links are followed through them to their next vertex, and they then
//! follow their chains' ends.
use super::reduce::{pairs, sweep_limit};
use super::*;

/// Whether `v` lets its one chain pass: a dummy with one link in and one
/// out, outside any group, no border and no border port.
fn passes(g: &Layered, scorer: &Scorer, v: VertexIx) -> bool {
    g.nodes[v].original.is_none()
        && g.border[v].is_none()
        && g.cluster[v].is_none()
        && !g.ports.get(v).copied().unwrap_or(false)
        && scorer.incoming[v].len() == 1
        && scorer.outgoing[v].len() == 1
}

/// Sifts `g`'s layers, across its transparent layers (see the module);
/// false where there was nothing to sift. Layers with groups, borders,
/// border ports or hard precedence are not sifted.
pub(super) fn sift(g: &mut Layered, scorer: &Scorer, budget: WorkBudget) -> Result<bool, LayoutError> {
    let transparent: IxVec<LayerIx, bool> = (g.layers.indices())
        .map(|li| !g.layers[li].is_empty() && g.layers[li].iter().all(|&v| passes(g, scorer, v)))
        .collect();
    let mut layer_of: IxVec<VertexIx, LayerIx> = g.nodes.indices().map(|_| LayerIx::new(0)).collect();
    for li in g.layers.indices() {
        for &v in &g.layers[li] {
            layer_of[v] = li;
        }
    }
    // The link a chain reaches its next vertex by: from link `l`, upwards
    // (towards sources) or downwards, through transparent vertices.
    let far = |g: &Layered, mut l: usize, up: bool| loop {
        let v = if up { g.links[l].source } else { g.links[l].target };
        if !transparent[layer_of[v]] {
            break l;
        }
        l = if up { scorer.incoming[v][0] } else { scorer.outgoing[v][0] };
    };
    let sifted: Vec<LayerIx> = (g.layers.indices())
        .filter(|&li| {
            !transparent[li]
                && g.layers[li].len() > 2
                && scorer.precedence[li].is_empty()
                && g.layers[li]
                    .iter()
                    .all(|&v| g.border[v].is_none() && g.cluster[v].is_none() && !g.ports.get(v).copied().unwrap_or(false))
        })
        .collect();
    if sifted.is_empty() && !transparent.iter().any(|&t| t) {
        return Ok(false);
    }
    let mut pos = g.positions();
    let mut ends: Vec<[Vec<f64>; 2]> = Vec::new();
    let mut cost: Vec<(usize, usize)> = Vec::new();
    let mut row: Vec<usize> = Vec::new();
    let mut single: Vec<Option<[f64; 2]>> = Vec::new();
    // The sifted layers reading each layer's order (their links' far
    // ends): a layer is weighed again only after it or one it reads moved,
    // since otherwise it would move nothing again.
    let mut readers: IxVec<LayerIx, Vec<usize>> = g.layers.indices().map(|_| Vec::new()).collect();
    for (s, &li) in sifted.iter().enumerate() {
        for &v in &g.layers[li] {
            for (links, up) in [(&scorer.incoming[v], true), (&scorer.outgoing[v], false)] {
                for &l in links {
                    let end = &g.links[far(g, l, up)];
                    let read = &mut readers[layer_of[if up { end.source } else { end.target }]];
                    if read.last() != Some(&s) {
                        read.push(s);
                    }
                }
            }
        }
    }
    let mut stale = vec![true; sifted.len()];
    for _ in 0..sweep_limit(budget, g.nodes.len()).max(1) {
        let mut changed = false;
        for (s, &li) in sifted.iter().enumerate() {
            if !std::mem::take(&mut stale[s]) {
                continue;
            }
            let layer = g.layers[li].clone();
            let k = layer.len();
            // One unit per pair of the layer's vertices weighed, and per
            // link end each vertex's pairs compare (`pairs`).
            let links: usize = (layer.iter()).map(|&v| scorer.incoming[v].len() + scorer.outgoing[v].len()).sum();
            crate::meter::charge(crate::meter::count_units([k * k, k * links]), crate::meter::Stage::Ordering)?;
            // Each vertex's ends past the transparent layers, per side, sorted.
            ends.clear();
            ends.extend(layer.iter().map(|&v| {
                let side = |links: &[usize], up: bool| {
                    let mut at: Vec<f64> = (links.iter()).map(|&l| scorer.end_coordinate(g, &pos, far(g, l, up), up)).collect();
                    at.sort_by(f64::total_cmp);
                    at
                };
                [side(&scorer.incoming[v], true), side(&scorer.outgoing[v], false)]
            }));
            // The ends of vertices with one link on each side, inline.
            single.clear();
            single.extend(ends.iter().map(|[up, down]| match (up.as_slice(), down.as_slice()) {
                ([x], [y]) => Some([*x, *y]),
                _ => None,
            }));
            // `cost[a * k + b]`: the crossings of `a`'s and `b`'s links with
            // `a` before `b`, and with `b` before `a` (row `a` holds both
            // costs of each pair with `a`); `row[a]`: the sum of the first
            // over row `a`, `a` before all others.
            cost.clear();
            cost.resize(k * k, (0, 0));
            row.clear();
            row.resize(k, 0);
            for a in 0..k {
                for b in a + 1..k {
                    let (mut ab, mut ba) = (0, 0);
                    if let (Some(x), Some(y)) = (&single[a], &single[b]) {
                        for side in 0..2 {
                            let (keep, swap) = pairs(&x[side..=side], &y[side..=side]);
                            ab += keep;
                            ba += swap;
                        }
                    } else {
                        for (x, y) in ends[a].iter().zip(&ends[b]) {
                            let (keep, swap) = pairs(x, y);
                            ab += keep;
                            ba += swap;
                        }
                    }
                    cost[a * k + b] = (ab, ba);
                    cost[b * k + a] = (ba, ab);
                    row[a] += ab;
                    row[b] += ba;
                }
            }
            // Each vertex to its cheapest place among the others (the
            // first on ties, its own place unless another is cheaper).
            // Its cost at place `p` among the others in `order`: its
            // crossings with those before it as the later one and with
            // those after it as the earlier one; at place 0 its row sum,
            // and each step past a vertex `w` trades `u`-before-`w` for
            // `w`-before-`u`.
            let mut order: Vec<usize> = (0..k).collect();
            let mut moved = false;
            for u in 0..k {
                let i = order.iter().position(|&x| x == u).unwrap_or(0);
                order.remove(i);
                let costs = &cost[u * k..(u + 1) * k];
                let mut at = row[u] as i64;
                // The cost at `i`, then the first place of the least cost
                // below it (`i` itself where none is).
                let mut at_i = 0;
                let mut least = (i64::MAX, 0);
                for p in 0..k {
                    if p == i {
                        at_i = at;
                    }
                    if at < least.0 {
                        least = (at, p);
                    }
                    if let Some(&w) = order.get(p) {
                        let (before, after) = costs[w];
                        at += after as i64 - before as i64;
                    }
                }
                let best = if at_i <= least.0 { i } else { least.1 };
                moved |= best != i;
                order.insert(best, u);
            }
            if moved {
                changed = true;
                stale[s] = true;
                for &r in &readers[li] {
                    stale[r] = true;
                }
            }
            g.layers[li] = order.iter().map(|&j| layer[j]).collect();
            for (i, &v) in g.layers[li].iter().enumerate() {
                pos[v] = i;
            }
        }
        if !changed {
            break;
        }
    }
    // Each transparent layer by its chains' upper ends, then their lower.
    for li in g.layers.indices() {
        if !transparent[li] {
            continue;
        }
        let key = |v: VertexIx| {
            let up = far(g, scorer.incoming[v][0], true);
            let down = far(g, scorer.outgoing[v][0], false);
            (scorer.end_coordinate(g, &pos, up, true), scorer.end_coordinate(g, &pos, down, false))
        };
        let mut keyed: Vec<_> = g.layers[li].iter().map(|&v| (key(v), v)).collect();
        keyed.sort_by(|(a, _), (b, _)| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        g.layers[li] = keyed.into_iter().map(|(_, v)| v).collect();
        for (i, &v) in g.layers[li].iter().enumerate() {
            pos[v] = i;
        }
    }
    Ok(true)
}

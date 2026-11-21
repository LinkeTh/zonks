//! Crossing reduction (ELK's layer sweep crossing minimizer; the algorithm
//! only, no code): barycenter sweeps from the model order and from
//! seeded starts (`seeds`), each until a pair of sweeps improves nothing,
//! the start of fewest crossings kept (the first on ties), then two-sided
//! greedy switching of adjacent vertices. Declaration order only breaks
//! ties: the sorts are stable from the model order, and a switch of equal
//! crossings is taken where it restores declaration order.
use super::*;

/// Seeded restarts after the model start in a layering of fewer than twice
/// `SWEEP_VERTICES` vertices (in the large layout structure too: a settled
/// start costs little beside routing, and its restarts find most of what
/// its model start leaves).
const RESTARTS: u64 = 4;
/// The first restart's seed, apart from any other seeded order.
const FIRST_SEED: u64 = 100;

/// A layering of fewer than twice this many vertices takes the budget's
/// `ordering_sweeps` per start and `RESTARTS` restarts as they are; each
/// doubling from twice this many on (256, 512, ...) adds to both.
pub(super) const SWEEP_VERTICES: usize = 128;

/// The doublings of `vertices` from twice `SWEEP_VERTICES` on: none below
/// 256 vertices, one from 256, two from 512.
fn doublings(vertices: usize) -> u32 {
    (vertices / SWEEP_VERTICES).max(1).ilog2()
}

/// The barycenter sweeps (and greedy-switch passes) a start over `vertices`
/// may take: `ordering_sweeps`, and as many again for every doubling of the
/// vertices from twice `SWEEP_VERTICES` on (`doublings`; a larger layering
/// takes more sweeps to settle; they still end once a pair of sweeps
/// improves nothing).
pub(super) fn sweep_limit(budget: WorkBudget, vertices: usize) -> u32 {
    budget.ordering_sweeps.saturating_mul(doublings(vertices) + 1)
}

/// The starts of a reduction over `vertices`: the model order (`None`),
/// then the restarts' seeds, `RESTARTS` and one more for every doubling of
/// the vertices from twice `SWEEP_VERTICES` on (`doublings`; a larger
/// layering's settled starts differ more, and a start costs little beside
/// its routing).
pub(super) fn seeds(vertices: usize) -> Vec<Option<u64>> {
    let restarts = RESTARTS + u64::from(doublings(vertices));
    std::iter::once(None).chain((1..=restarts).map(|k| Some(FIRST_SEED + k))).collect()
}

/// Crossing reduction of `g`: every start (`seeds`) swept, the one the
/// scorer counts fewest crossings for kept (the first on ties), then
/// greedy switching and the unlinked vertices gathered (`finish`). Returns
/// the result's `scored` crossings and detours.
pub(crate) fn reduce(g: &mut Layered, budget: WorkBudget) -> Result<(usize, usize), LayoutError> {
    // The scorer depends on the layers' members only: one serves every start.
    let scorer = Scorer::new(g)?;
    let original = g.layers.clone();
    let mut best: Option<(f64, IxVec<LayerIx, Vec<VertexIx>>)> = None;
    for seed in seeds(g.nodes.len()) {
        g.layers.clone_from(&original);
        if let Some(seed) = seed {
            seed_order(g, seed)?;
        }
        respect_precedence(g);
        sweep(g, &scorer, budget)?;
        let score = scored_total(&scorer, g);
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, g.layers.clone()));
        }
        if score == 0.0 {
            break;
        }
    }
    if let Some((_, layers)) = best {
        g.layers = layers;
    }
    finish(g, &scorer, budget)?;
    let mut flat = [super::hierarchy::Nest {
        g: std::mem::take(g),
        parent: None,
        children: Vec::new(),
        outer: Vec::new(),
    }];
    let exchanged = super::exchange::exchange(&mut flat, &[0], budget);
    *g = std::mem::take(&mut flat[0].g);
    exchanged?;
    Ok(scorer.scored(g))
}

/// The scorer's total for `g`'s current orders.
fn scored_total(scorer: &Scorer, g: &Layered) -> f64 {
    ScoreCache::new(scorer, g).total(scorer, g, &g.positions())
}

/// Reorders every layer's units by keys drawn from `seed` (xorshift), one
/// per vertex and per cluster, so sibling clusters keep one order in every
/// layer.
pub(super) fn seed_order(g: &mut Layered, seed: u64) -> Result<(), LayoutError> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let vertex: IxVec<VertexIx, f64> = g.nodes.indices().map(|_| next()).collect();
    let cluster: Vec<f64> = (0..g.clusters.len()).map(|_| next()).collect();
    for li in g.layers.indices() {
        g.layers[li] = g.arrange(&g.layers[li], &mut |_, units| {
            units.sort_by(|a, b| {
                let key = |u: &Unit| match *u {
                    Unit::Vertex(v) => vertex[v],
                    Unit::Cluster(c) => cluster[c.index()],
                };
                key(a).total_cmp(&key(b))
            });
        })?;
    }
    Ok(())
}

/// The barycenter sweeps of a reduction, alternating down and up, keeping
/// the best-scored order: they stop once a pair of sweeps (down and up)
/// improves on none before it, or the orders at a pair's start repeat (a
/// pair is a function of those orders alone). The scorer depends on the
/// layers' members, not on their order.
pub(super) fn sweep(g: &mut Layered, scorer: &Scorer, budget: WorkBudget) -> Result<(), LayoutError> {
    let mut st = SweepState::new(scorer, g);
    let mut best = g.layers.clone();
    let mut best_score = st.cache.total(scorer, g, &st.pos);
    let mut pair_start = best_score;
    let clustered = !g.clusters.is_empty();
    let mut starts: Vec<IxVec<LayerIx, Vec<VertexIx>>> = Vec::new();
    for sweep in 0..sweep_limit(budget, g.nodes.len()) {
        // One unit per vertex and link a sweep visits.
        crate::meter::charge(crate::meter::count_units([g.nodes.len(), g.links.len()]), crate::meter::Stage::Ordering)?;
        let downward = sweep % 2 == 0;
        if downward {
            if sweep > 0 {
                if best_score >= pair_start || best_score == 0.0 {
                    break;
                }
                pair_start = best_score;
            }
            if starts.contains(&g.layers) {
                break;
            }
            starts.push(g.layers.clone());
        }
        for layer in sweep_indices(g, downward) {
            sweep_layer(g, scorer, &mut st, layer, downward, false, None)?;
        }
        if clustered {
            harmonize(g, scorer, &mut st.pos)?;
            st.cache = ScoreCache::new(scorer, g);
        }
        let score = st.cache.total(scorer, g, &st.pos);
        if score < best_score {
            best_score = score;
            best = g.layers.clone();
        }
    }
    g.layers = best;
    Ok(())
}
/// The layers one sweep visits, in its direction: every layer with open
/// groups (a cluster moves as one block at its members' mean barycenter;
/// the sweep's end gives sibling clusters one order in every layer), else
/// all but the first one it leaves.
pub(super) fn sweep_indices(g: &Layered, downward: bool) -> Vec<LayerIx> {
    if !g.clusters.is_empty() {
        if downward {
            g.layers.indices().collect()
        } else {
            g.layers.indices().rev().collect()
        }
    } else if downward {
        (1..g.layers.len()).map(LayerIx::new).collect()
    } else {
        (0..g.layers.len().saturating_sub(1)).rev().map(LayerIx::new).collect()
    }
}
/// A sweep's working state over one layering (`sweep_layer`).
pub(super) struct SweepState {
    pub(super) pos: IxVec<VertexIx, usize>,
    pub(super) cache: ScoreCache,
    barycenters: IxVec<VertexIx, f64>,
    // Reused buffers: a layer's order before its sort.
    previous: Vec<VertexIx>,
}
impl SweepState {
    pub(super) fn new(scorer: &Scorer, g: &Layered) -> Self {
        Self {
            pos: g.positions(),
            cache: ScoreCache::new(scorer, g),
            barycenters: IxVec::filled(g.nodes.len(), 0.0),
            previous: Vec::new(),
        }
    }
}
/// One layer of a sweep: sorted by the barycenters of its vertices'
/// neighbours in the sweep's direction (with `ported`, a link at a closed
/// child's port counts at the port's place, `Scorer::end_coordinate`; a
/// vertex without neighbours keeps its own coordinate), equal barycenters
/// by `ties` where given (ignored in a layering with open groups), then by
/// their current order; the layer's hard precedence is restored after.
pub(super) fn sweep_layer(
    g: &mut Layered,
    scorer: &Scorer,
    st: &mut SweepState,
    layer: LayerIx,
    downward: bool,
    ported: bool,
    ties: Option<&IxVec<VertexIx, f64>>,
) -> Result<(), LayoutError> {
    let SweepState {
        pos,
        cache,
        barycenters,
        previous,
    } = st;
    let clustered = !g.clusters.is_empty();
    if g.layers[layer].len() < 2 {
        return Ok(());
    }
    previous.clone_from(&g.layers[layer]);
    // Neighbors across a long link live in other layers: compare
    // normalized layer coordinates, as the crossing count does.
    for &v in &g.layers[layer] {
        let links = if downward { &scorer.incoming[v] } else { &scorer.outgoing[v] };
        let (mut sum, mut n) = (0.0, 0usize);
        for &l in links {
            sum += match (ported, downward) {
                (true, _) => scorer.end_coordinate(g, pos, l, downward),
                (false, true) => scorer.coordinate(pos, g.links[l].source),
                (false, false) => scorer.coordinate(pos, g.links[l].target),
            };
            n += 1;
        }
        tally(|c| {
            c.sort_neighbors.0 += 1;
            c.sort_neighbors.1 += n as u64;
        });
        barycenters[v] = if n == 0 { scorer.coordinate(pos, v) } else { sum / n as f64 };
    }
    if clustered {
        let neighbors = |v: VertexIx| {
            if downward {
                !scorer.incoming[v].is_empty()
            } else {
                !scorer.outgoing[v].is_empty()
            }
        };
        // Each cluster's members' barycenters and, needed only without
        // any, their coordinates, both summed in layer order.
        let mut evidence = vec![(0.0, 0usize, 0.0, 0usize); g.clusters.len()];
        // Each cluster's first start border in the layer.
        let mut start_of = vec![usize::MAX; g.clusters.len()];
        for (i, &v) in g.layers[layer].iter().enumerate() {
            if let Some(c) = g.opens(v)
                && start_of[c.index()] == usize::MAX
            {
                start_of[c.index()] = i;
            }
            if g.border[v].is_some() || !neighbors(v) {
                continue;
            }
            let mut current = g.cluster[v];
            while let Some(c) = current {
                evidence[c.index()].0 += barycenters[v];
                evidence[c.index()].1 += 1;
                current = g.parent(c);
            }
        }
        let present = |c: usize| start_of[c] != usize::MAX;
        if (0..g.clusters.len()).any(|c| present(c) && evidence[c].1 == 0) {
            for &v in &g.layers[layer] {
                let mut current = g.cluster[v];
                while let Some(c) = current {
                    let e = &mut evidence[c.index()];
                    if e.1 == 0 {
                        e.2 += scorer.coordinate(pos, v);
                        e.3 += 1;
                    }
                    current = g.parent(c);
                }
            }
        }
        let key = |c: ClusterIx| {
            let e = evidence[c.index()];
            if e.1 > 0 { e.0 / e.1 as f64 } else { e.2 / e.3.max(1) as f64 }
        };
        let start = |u: &Unit| match *u {
            Unit::Vertex(v) => pos[v],
            Unit::Cluster(c) => start_of[c.index()],
        };
        let value = |u: &Unit| match *u {
            Unit::Vertex(v) => barycenters[v],
            Unit::Cluster(c) => key(c),
        };
        g.layers[layer] = g.arrange(&g.layers[layer], &mut |_, units| {
            units.sort_by(|a, b| value(a).total_cmp(&value(b)).then_with(|| start(a).cmp(&start(b))))
        })?;
    } else {
        g.layers[layer].sort_by(|a, b| {
            barycenters[*a]
                .total_cmp(&barycenters[*b])
                .then_with(|| ties.map_or(std::cmp::Ordering::Equal, |t| t[*a].total_cmp(&t[*b])))
                .then_with(|| pos[*a].cmp(&pos[*b]))
        });
    }
    sync(g, pos, layer);
    // The sort leaves the layer in `pos` order: only its hard
    // precedence can reorder it again.
    if !scorer.precedence[layer].is_empty() {
        respect_layer(g, layer, pos);
        sync(g, pos, layer);
    }
    // A layer the sort left as it was keeps its cached entries.
    if g.layers[layer] != *previous {
        cache.invalidate(scorer, layer);
    }
    Ok(())
}

/// The end of a reduction: greedy switching (`greedy_switch`), kept only
/// where the scorer's count does not grow, sifting (`sift`, across
/// transparent layers), kept only where it drops, and the unlinked vertices
/// gathered (`gather_unlinked`).
pub(super) fn finish(g: &mut Layered, scorer: &Scorer, budget: WorkBudget) -> Result<(), LayoutError> {
    let mut before = scored_total(scorer, g);
    if before > 0.0 {
        let kept = g.layers.clone();
        greedy_switch(g, scorer, budget)?;
        let after = scored_total(scorer, g);
        if after > before {
            g.layers = kept;
        } else {
            before = after;
        }
    }
    if before > 0.0 {
        let kept = g.layers.clone();
        if super::sift::sift(g, scorer, budget)? && scored_total(scorer, g) >= before {
            g.layers = kept;
        }
    }
    gather_unlinked(g, scorer)
}

/// Two-sided greedy switching: neighbours of one context exchanged where
/// the crossings of their own links (both sides, at their other ends'
/// coordinates) drop, or tie and the exchange restores declaration order;
/// passes over all layers until one changes nothing (at most
/// `sweep_limit`). Border vertices and hard precedence stay.
fn greedy_switch(g: &mut Layered, scorer: &Scorer, budget: WorkBudget) -> Result<(), LayoutError> {
    let mut pos = g.positions();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for _ in 0..sweep_limit(budget, g.nodes.len()).max(1) {
        // One unit per vertex and link a pass visits.
        crate::meter::charge(crate::meter::count_units([g.nodes.len(), g.links.len()]), crate::meter::Stage::Ordering)?;
        let mut changed = false;
        for li in g.layers.indices() {
            for i in 1..g.layers[li].len() {
                let (u, v) = (g.layers[li][i - 1], g.layers[li][i]);
                if g.border[u].is_some() || g.border[v].is_some() || g.cluster[u] != g.cluster[v] || scorer.precedence[li].contains(&(u, v)) {
                    continue;
                }
                let (mut keep, mut swap) = (0usize, 0usize);
                for incoming in [true, false] {
                    ends(g, scorer, &pos, u, v, incoming, &mut a);
                    ends(g, scorer, &pos, v, u, incoming, &mut b);
                    let (k, s) = pairs(&a, &b);
                    keep += k;
                    swap += s;
                }
                let tie = swap == keep && (scorer.declared(u)).zip(scorer.declared(v)).is_some_and(|(du, dv)| du > dv);
                if swap < keep || tie {
                    g.layers[li].swap(i - 1, i);
                    pos.swap(u, v);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

/// `v`'s links' other-end coordinates on one side, sorted (links to
/// `other` left out: their ends move with the exchange).
fn ends(g: &Layered, scorer: &Scorer, pos: &IxVec<VertexIx, usize>, v: VertexIx, other: VertexIx, incoming: bool, out: &mut Vec<f64>) {
    out.clear();
    if incoming {
        out.extend(
            (scorer.incoming[v].iter())
                .filter(|&&l| g.links[l].source != other)
                .map(|&l| scorer.end_coordinate(g, pos, l, true)),
        );
    } else {
        out.extend(
            (scorer.outgoing[v].iter())
                .filter(|&&l| g.links[l].target != other)
                .map(|&l| scorer.end_coordinate(g, pos, l, false)),
        );
    }
    out.sort_by(f64::total_cmp);
}

/// For sorted `a` (the left vertex's ends) and `b` (the right one's): the
/// crossings as they are (pairs with a > b) and exchanged (a < b).
pub(super) fn pairs(a: &[f64], b: &[f64]) -> (usize, usize) {
    let (mut keep, mut swap) = (0, 0);
    // For each x in a: how many b lie below it and how many above.
    let (mut lo, mut hi) = (0, 0);
    for &x in a {
        while lo < b.len() && b[lo] < x {
            lo += 1;
        }
        while hi < b.len() && b[hi] <= x {
            hi += 1;
        }
        keep += lo;
        swap += b.len() - hi;
    }
    (keep, swap)
}

/// Vertices without links (an isolated node inside a group) cannot change a
/// crossing, but where they land decides the boxes' extents: they follow the
/// linked units of their context, so such nodes of neighbouring groups end
/// up on the same side and the boxes stay short.
fn gather_unlinked(g: &mut Layered, scorer: &Scorer) -> Result<(), LayoutError> {
    let unlinked = |v: VertexIx| g.nodes[v].original.is_some() && scorer.incoming[v].is_empty() && scorer.outgoing[v].is_empty();
    for li in g.layers.indices() {
        let arranged = g.arrange(&g.layers[li], &mut |_, units| {
            units.sort_by_key(|u| matches!(u, Unit::Vertex(v) if unlinked(*v)));
        })?;
        // A hard precedence keeps its order: a layer where gathering would
        // move an unlinked vertex behind its successor stays as it was.
        let at = |v: VertexIx| arranged.iter().position(|&w| w == v);
        if scorer.precedence[li].iter().any(|&(a, b)| at(a).zip(at(b)).is_some_and(|(a, b)| a >= b)) {
            continue;
        }
        g.layers[li] = arranged;
    }
    Ok(())
}

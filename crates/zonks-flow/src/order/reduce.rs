//! Crossing reduction (ELK's layer sweep crossing minimizer; the algorithm
//! only, no code): barycenter sweeps from the model order and from
//! seeded starts (`seeds`), each until a pair of sweeps improves nothing,
//! the start of fewest crossings kept (the first on ties), then two-sided
//! greedy switching of adjacent vertices. As ELK varies its runs, the
//! seeded starts weigh a link at its port's rank in its fixed end's slot
//! (`Ranks`) and perturb the barycenters a little; the model start sweeps
//! plain. Declaration order only breaks
//! ties: the sorts are stable from the model order, and a switch of equal
//! crossings is taken where it restores declaration order.
use super::score::order_key;
use super::*;

/// Seeded restarts after the model start in a layering of `SWEEP_VERTICES`
/// to twice as many vertices (a settled start costs little beside routing,
/// and its restarts find most of what its model start leaves).
const RESTARTS: u64 = 4;
/// Seeded restarts in a layering of fewer than `SWEEP_VERTICES` vertices:
/// its starts cost little, and more of them still find fewer crossings
/// (measured on the 392 captured flowcharts in the base layout: crossings
/// 1,779 -> 1,762 in the graphs of 10-29 nodes, 10,997 -> 10,908 in those
/// of 30-99, 1 % more layout time).
const SMALL_RESTARTS: u64 = 12;
/// The seeded restarts of a hierarchy sweep (ELK runs seven): its
/// settled starts differ more than a flat layering's, and the model start
/// rarely wins. Since its starts vary as a scope's own do
/// (`hierarchy::starts`), six find what eight found before in the same
/// time (measured on the 392 captured flowcharts in the base layout, from
/// eight plain starts: crossings 1,748 -> 1,699 in the graphs of 10-29
/// nodes, 10,823 -> 10,682 in those of 30-99, no time; eight varied starts
/// reach 1,687 and 10,498 in 4 % more time).
const HIERARCHY_RESTARTS: u64 = 6;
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
/// then the restarts' seeds, `SMALL_RESTARTS` below `SWEEP_VERTICES`
/// vertices, else `RESTARTS` and one more for every doubling of the
/// vertices from twice `SWEEP_VERTICES` on (`doublings`; a larger
/// layering's settled starts differ more, and a start costs little beside
/// its routing).
pub(super) fn seeds(vertices: usize) -> Vec<Option<u64>> {
    if vertices < SWEEP_VERTICES {
        return starts(SMALL_RESTARTS);
    }
    starts(RESTARTS + u64::from(doublings(vertices)))
}

/// The starts of a hierarchy sweep (`hierarchy::hierarchy`): the model
/// order and `HIERARCHY_RESTARTS` seeds, `LARGE_HIERARCHY_RESTARTS` from
/// `LARGE_HIERARCHY` vertices on. A larger hierarchy's starts cost more,
/// and no more of them win: the three of at least 1,024 vertices among the
/// captured flowcharts, which took one more start per doubling as `seeds`
/// adds, kept a start among their first four, and without the extra ones
/// render the same in less time (base layout:
/// dev-performance-flowcharts-medium3 53.7 -> 50.4 ms, huge2 252.6 -> 230.7 ms;
/// four starts instead of seven: the suite's route metrics unchanged in
/// every bracket, medium3 -11 % instructions, huge2 -7 % time).
pub(super) fn hierarchy_seeds(vertices: usize) -> Vec<Option<u64>> {
    if vertices >= LARGE_HIERARCHY {
        return starts(LARGE_HIERARCHY_RESTARTS);
    }
    starts(HIERARCHY_RESTARTS)
}
/// The vertices from which a hierarchy sweep takes
/// `LARGE_HIERARCHY_RESTARTS` (`hierarchy_seeds`).
const LARGE_HIERARCHY: usize = 8 * SWEEP_VERTICES;
/// The seeded restarts of a hierarchy of `LARGE_HIERARCHY` vertices or
/// more: each of its starts takes tens of sweeps over all its scopes.
const LARGE_HIERARCHY_RESTARTS: u64 = 3;

/// The model order, then `restarts` seeds.
fn starts(restarts: u64) -> Vec<Option<u64>> {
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
    for (k, seed) in seeds(g.nodes.len()).into_iter().enumerate() {
        g.layers.clone_from(&original);
        if let Some(seed) = seed {
            seed_order(g, seed)?;
        }
        respect_precedence(g);
        let score = sweep(g, &scorer, budget, start_ranks(k, seed), seed)?;
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, g.layers.clone()));
        }
        if score == 0.0 {
            break;
        }
    }
    match best {
        Some((score, layers)) => {
            g.layers = layers;
            finish_scored(g, &scorer, budget, score)?;
        }
        None => finish(g, &scorer, budget)?,
    }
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
    if g.clusters.is_empty() {
        // Every layer one context of vertices: `arrange` would sort it as is.
        for layer in &mut g.layers {
            layer.sort_by(|&a, &b| vertex[a].total_cmp(&vertex[b]));
        }
        return Ok(());
    }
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

/// How a sweep weighs a vertex's links to the fixed layer (ELK's port
/// distributors): at their other ends' coordinates (`Plain`), or at their
/// ports' ranks, a fixed vertex's links ordered by their free ends' current
/// places, each link a slot of its own (`LayerTotal`) or the vertex's slot
/// shared among them (`NodeRelative`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ranks {
    Plain,
    LayerTotal,
    NodeRelative,
}

/// How start `k` (of `seeds`) weighs links: plain from the model order;
/// settled plain starts mostly meet in one order, so the seeded ones
/// alternate ELK's two port distributions (measured on the 392 captured
/// graphs: 191 -> 184 graphs above ELK's crossings in the base layout, 171
/// -> 155 by default, no time).
pub(super) fn start_ranks(k: usize, seed: Option<u64>) -> Ranks {
    match (seed, k % 2) {
        (None, _) => Ranks::Plain,
        (Some(_), 1) => Ranks::LayerTotal,
        (Some(_), _) => Ranks::NodeRelative,
    }
}

/// The barycenter sweeps of a reduction, alternating down and up, keeping
/// the best-scored order: they stop once a pair of sweeps (down and up)
/// improves on none before it, or the orders at a pair's start repeat (a
/// pair is a function of those orders alone). The scorer depends on the
/// layers' members, not on their order. With `noise`, the barycenters are
/// perturbed from that seed as ELK's are (`sweep_layer`). Returns the
/// kept order's score (`scored_total`).
pub(super) fn sweep(g: &mut Layered, scorer: &Scorer, budget: WorkBudget, ranks: Ranks, noise: Option<u64>) -> Result<f64, LayoutError> {
    let mut st = SweepState::new(scorer, g);
    st.vary(ranks, noise);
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
    debug_assert_eq!(best_score.to_bits(), scored_total(scorer, g).to_bits(), "the kept order's score");
    Ok(best_score)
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
    // Reused buffers: a layer's order before its sort, a fixed vertex's
    // links, each link's port rank (`port_ranks`).
    previous: Vec<VertexIx>,
    links: Vec<usize>,
    rank: Vec<f64>,
    /// A layer's sort keys (`sweep_layer`).
    keyed: Vec<(i64, i64, u64)>,
    ranks: Ranks,
    /// The perturbation's xorshift state, if any.
    noise: Option<u64>,
}
impl SweepState {
    pub(super) fn new(scorer: &Scorer, g: &Layered) -> Self {
        Self {
            pos: g.positions(),
            cache: ScoreCache::new(scorer, g),
            barycenters: IxVec::filled(g.nodes.len(), 0.0),
            previous: Vec::new(),
            links: Vec::new(),
            rank: Vec::new(),
            keyed: Vec::new(),
            ranks: Ranks::Plain,
            noise: None,
        }
    }
    /// A start's variation: links weighed by `ranks`, the barycenters
    /// perturbed from seed `noise` (none without one).
    pub(super) fn vary(&mut self, ranks: Ranks, noise: Option<u64>) {
        self.ranks = ranks;
        self.noise = noise.map(|seed| seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    }
}
/// One layer of a sweep: sorted by the barycenters of its vertices'
/// neighbours in the sweep's direction (a link to the fixed layer at its
/// port's rank where the start weighs ranks, `Ranks`; else with `ported`, a
/// link at a closed child's port counts at the port's place,
/// `Scorer::end_coordinate`; a vertex without neighbours keeps its own
/// coordinate), equal barycenters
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
        links: buffer,
        rank,
        ranks,
        noise,
        keyed,
    } = st;
    let clustered = !g.clusters.is_empty();
    if g.layers[layer].len() < 2 {
        return Ok(());
    }
    previous.clone_from(&g.layers[layer]);
    let fixed = if downward {
        layer.index().checked_sub(1)
    } else {
        Some(layer.index() + 1).filter(|&f| f < g.layers.len())
    };
    // The width of one port rank, `None` where links count at coordinates.
    let slot = match fixed {
        Some(fixed) if *ranks != Ranks::Plain => Some(port_ranks(g, scorer, pos, LayerIx::new(fixed), layer, downward, *ranks, buffer, rank)),
        _ => None,
    };
    // Neighbors across a long link live in other layers: compare
    // normalized layer coordinates, as the crossing count does.
    for &v in &g.layers[layer] {
        let links = if downward { &scorer.incoming[v] } else { &scorer.outgoing[v] };
        let (mut sum, mut n) = (0.0, 0usize);
        for &l in links {
            sum += match (ported, downward) {
                // Only links to the fixed layer have port ranks.
                _ if slot.is_some() && !rank[l].is_nan() => rank[l],
                (true, _) => scorer.end_coordinate(g, pos, l, downward),
                (false, true) => scorer.coordinate(pos, g.links[l].source),
                (false, false) => scorer.coordinate(pos, g.links[l].target),
            };
            n += 1;
        }
        if n > 0
            && let Some(state) = noise
        {
            // ELK's perturbation: up to 0.035 of a port rank on the summed weight.
            *state ^= *state << 13;
            *state ^= *state >> 7;
            *state ^= *state << 17;
            let r = (*state >> 11) as f64 / (1u64 << 53) as f64;
            sum += (r - 0.5) * 0.07 * slot.unwrap_or(1.0 / g.layers[layer].len() as f64);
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
        // Sorted by integer keys that order as the barycenters' and ties'
        // `total_cmp`, then by position, then by current index: all keys
        // differ, so the unstable sort orders as a stable sort by the
        // first three would.
        // Position and index share one word (both below 2^32); the vertex
        // is the one at that index in `previous`.
        keyed.clear();
        keyed.extend(g.layers[layer].iter().enumerate().map(|(i, &v)| {
            let tie = ties.map_or(0, |t| order_key(t[v]));
            (order_key(barycenters[v]), tie, ((pos[v] as u64) << 32) | i as u64)
        }));
        keyed.sort_unstable();
        for (slot, k) in g.layers[layer].iter_mut().zip(keyed.iter()) {
            *slot = previous[(k.2 & u64::from(u32::MAX)) as usize];
        }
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

/// Each link between `fixed` and `free` gets its port's rank in `rank`
/// (indexed by link, normalized to the fixed layer's extent; other links
/// keep NaN or a rank of their own pair of layers, which only reads its
/// own): a fixed vertex's links ordered by their ports' places at it (a
/// closed child's border ports, whose order its own sweep sets; links
/// without one first), then by their free ends' current places (ELK sorts
/// its ports so), then by link. Returns the width of one rank.
#[expect(clippy::too_many_arguments)]
pub(super) fn port_ranks(
    g: &Layered,
    scorer: &Scorer,
    pos: &IxVec<VertexIx, usize>,
    fixed: LayerIx,
    free: LayerIx,
    downward: bool,
    ranks: Ranks,
    links: &mut Vec<usize>,
    rank: &mut Vec<f64>,
) -> f64 {
    rank.resize(g.links.len(), f64::NAN);
    debug_assert!(
        g.layers[free].iter().all(|&v| g.nodes[v].rank == g.nodes[g.layers[free][0]].rank),
        "a layer of one rank"
    );
    let far = |l: usize| if downward { g.links[l].target } else { g.links[l].source };
    // Each link's rank before normalization (one pass; the extent of
    // `LayerTotal` is known only after it), then normalized. The links
    // from the fixed layer to the free one are its vertices' steps in the
    // sweep's direction (`Scorer::steps`).
    debug_assert_eq!(fixed.index() + 1 == free.index(), downward, "adjacent layers");
    links.clear();
    for (i, &u) in g.layers[fixed].iter().enumerate() {
        let start = links.len();
        links.extend_from_slice(scorer.steps(u, downward));
        let own = &mut links[start..];
        if own.len() > 1 {
            let port = |l: usize| if downward { g.links[l].source_port } else { g.links[l].target_port };
            // Links without a port first (as `Option`'s order), then by
            // place (as `total_cmp`), by their free ends' places, by link.
            let key = |l: usize| {
                let place = port(l).map_or((false, 0), |p| (true, order_key(p)));
                (place, pos[far(l)], l)
            };
            // Keys differ (by link), so every sort orders alike: a few
            // links by insertion, more by their keys computed once.
            if own.len() > 4 {
                own.sort_by_cached_key(|&l| key(l));
            } else {
                for j in 1..own.len() {
                    let (l, k) = (own[j], key(own[j]));
                    let mut at = j;
                    while at > 0 && k < key(own[at - 1]) {
                        own[at] = own[at - 1];
                        at -= 1;
                    }
                    own[at] = l;
                }
            }
        }
        let k = own.len();
        for (j, &l) in own.iter().enumerate() {
            rank[l] = match ranks {
                Ranks::NodeRelative => i as f64 + (j + 1) as f64 / (k + 1) as f64,
                _ => (start + j + 1) as f64,
            };
        }
    }
    let extent = match ranks {
        Ranks::NodeRelative => g.layers[fixed].len() as f64,
        _ => (links.len() + 1) as f64,
    };
    for &l in links.iter() {
        rank[l] /= extent;
    }
    1.0 / extent
}

/// The end of a reduction: greedy switching (`greedy_switch`), kept only
/// where the scorer's count does not grow, sifting (`sift`, across
/// transparent layers), kept only where it drops, and the unlinked vertices
/// gathered (`gather_unlinked`).
pub(super) fn finish(g: &mut Layered, scorer: &Scorer, budget: WorkBudget) -> Result<(), LayoutError> {
    finish_scored(g, scorer, budget, scored_total(scorer, g))
}

/// `finish` of orders whose `scored_total` is `before`.
fn finish_scored(g: &mut Layered, scorer: &Scorer, budget: WorkBudget, mut before: f64) -> Result<(), LayoutError> {
    debug_assert_eq!(before.to_bits(), scored_total(scorer, g).to_bits(), "the orders' score");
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
    // The common case: one end each (`y` above `x` as the loop counts it:
    // not at or below it).
    if let ([x], [y]) = (a, b) {
        let above = matches!(y.partial_cmp(x), Some(std::cmp::Ordering::Greater) | None);
        return (usize::from(y < x), usize::from(above));
    }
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

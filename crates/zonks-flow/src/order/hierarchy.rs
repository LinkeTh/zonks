//! The hierarchy sweep: the barycenter sweeps of every closed scope of a
//! nested layout in one sweep over the hierarchy (ELK's hierarchical layer
//! sweep; the algorithm only, no code). A closed child is one vertex in its
//! parent's layer; where the parent's sweep passes it, the sweep enters the
//! child: the child's border-port layer on the side the sweep comes from
//! takes the parent's order of those ports' outer ends, the child sweeps its
//! own layers (entering its children alike), and its border-port layer on
//! the other side gives the parent the ports' places for the next layer
//! (`Link::source_port`, `target_port`). The best hierarchy order over the
//! passes and starts (fewest summed score) is kept. Then each child of at
//! least twice `SWEEP_VERTICES` vertices of its own (largest first) is
//! tried as a fixed block, as ELK's hierarchical sweepiness decides per
//! graph: its subtree ordered on its own from the same starts (its border
//! ports free), the rest swept from one start around it without entering it; the
//! trial stays where it lowers the summed score. Each scope then ends its
//! reduction (`reduce::finish`) with its border ports held in their order.
use super::reduce::{SWEEP_VERTICES, SweepState, finish, hierarchy_seeds, seed_order, start_ranks, sweep_indices, sweep_layer, sweep_limit};
use super::*;

/// One closed scope's layering in the hierarchy sweep.
#[derive(Clone)]
pub(crate) struct Nest {
    pub g: Layered,
    /// The nest of the closed scope this one is linked into (it has border
    /// ports there, `outer`).
    pub parent: Option<usize>,
    /// Its linked closed children: their nests and their vertices in `g`.
    pub children: Vec<(usize, VertexIx)>,
    /// Each of its border ports (a vertex in `g`) with its parent's link
    /// at the port, and whether that link's source end is at this scope's
    /// vertex.
    pub outer: Vec<(VertexIx, usize, bool)>,
}

/// A nest's scorer and sweep state.
struct State {
    scorer: Scorer,
    st: SweepState,
    /// Each vertex's layer.
    layer_of: IxVec<VertexIx, LayerIx>,
    /// The nest's linked children by layer, in `Nest::children` order: a child
    /// stays in its layer as the sweep permutes the layer.
    children_at: IxVec<LayerIx, Vec<(usize, VertexIx)>>,
    /// Each border port's first entry in `Nest::outer` (its parent's link
    /// and whether that link's source end is at this scope's vertex).
    outer_of: IxVec<VertexIx, Option<(usize, bool)>>,
}

/// One nest's layer orders.
type Layers = IxVec<LayerIx, Vec<VertexIx>>;

/// Every linked nest's layer orders by one sweep over its hierarchy from
/// each start of a hierarchy sweep (`reduce::hierarchy_seeds`; the best kept), each large
/// child tried as a fixed block (`fix_children`), then the end of the
/// reduction (`reduce::finish`) with its border ports in their swept order
/// (hard precedence); the nests fixed as blocks. A hierarchy is a nest
/// without a parent and the children linked to it, recursively; a nest in
/// none (no linked child, no parent) is left as it is.
pub(crate) fn hierarchy(nests: &mut [Nest], budget: WorkBudget) -> Result<Vec<usize>, LayoutError> {
    // Every link at a port gets its place before the scorers are built: the
    // scorer tells ported links from others once (`Scorer::reshift`).
    set_ports(nests);
    let mut states: Vec<State> = Vec::with_capacity(nests.len());
    for nest in nests.iter() {
        let scorer = Scorer::new(&nest.g)?;
        let st = SweepState::new(&scorer, &nest.g);
        let layer_of = nest.g.layer_index();
        let mut children_at = IxVec::default();
        if !nest.children.is_empty() {
            children_at = IxVec::filled(nest.g.layers.len(), Vec::new());
            for &(child, vertex) in &nest.children {
                children_at[layer_of[vertex]].push((child, vertex));
            }
        }
        let mut outer_of = IxVec::filled(nest.g.nodes.len(), None);
        for &(v, link, at_source) in &nest.outer {
            outer_of[v].get_or_insert((link, at_source));
        }
        states.push(State {
            scorer,
            st,
            layer_of,
            children_at,
            outer_of,
        });
    }
    let original: Vec<Layers> = nests.iter().map(|n| n.g.layers.clone()).collect();
    let roots: Vec<usize> = (0..nests.len())
        .filter(|&i| nests[i].parent.is_none() && !nests[i].children.is_empty())
        .collect();
    let mut fixed = vec![false; nests.len()];
    for root in roots {
        let members = subtree(nests, root);
        let best = starts(nests, &mut states, root, &members, &original, &fixed, budget)?;
        if let Some((_, layers)) = best {
            restore(nests, &members, layers);
        }
        fix_children(nests, &mut states, &members, &original, &mut fixed, budget)?;
        set_ports(nests);
        let unheld: Vec<usize> = members.iter().map(|&i| nests[i].g.precedence.len()).collect();
        for &i in &members {
            let g = &mut nests[i].g;
            hold_ports(g);
            let scorer = Scorer::new(g)?;
            finish(g, &scorer, budget)?;
        }
        // Chain exchange last: the scopes' own passes above may cross a
        // pair twice again. It moves border ports, so they are released
        // for it and held again after.
        for (&i, &n) in members.iter().zip(&unheld) {
            nests[i].g.precedence.truncate(n);
        }
        super::exchange::exchange(nests, &members, budget)?;
        for &i in &members {
            hold_ports(&mut nests[i].g);
        }
    }
    Ok((0..nests.len()).filter(|&i| fixed[i]).collect())
}

/// Nest `root` and its linked children, recursively (breadth first).
pub(crate) fn subtree(nests: &[Nest], root: usize) -> Vec<usize> {
    let mut members = vec![root];
    let mut k = 0;
    while k < members.len() {
        members.extend(nests[members[k]].children.iter().map(|c| c.0));
        k += 1;
    }
    members
}

/// The `members`' layers set to `layers` (in the members' order).
fn restore(nests: &mut [Nest], members: &[usize], layers: Vec<Layers>) {
    for (&i, layers) in members.iter().zip(layers) {
        nests[i].g.layers = layers;
    }
}

/// Whether nest `i` keeps its orders in a sweep: it, or a nest it is
/// linked into, is `fixed`.
fn frozen(nests: &[Nest], fixed: &[bool], mut i: usize) -> bool {
    loop {
        if fixed[i] {
            return true;
        }
        match nests[i].parent {
            Some(p) => i = p,
            None => return false,
        }
    }
}

/// The ports placed by the current orders and every member's scorer and
/// sweep state rebuilt from them.
fn reset(nests: &mut [Nest], states: &mut [State], members: &[usize]) {
    set_ports(nests);
    rebuild(nests, states, members);
}

/// Every member's scorer and sweep state rebuilt from the current orders
/// and ports.
fn rebuild(nests: &[Nest], states: &mut [State], members: &[usize]) {
    for &i in members {
        let State { scorer, st, .. } = &mut states[i];
        scorer.reshift(&nests[i].g);
        *st = SweepState::new(scorer, &nests[i].g);
    }
}

/// The members' summed score from their sweep states.
fn summed(nests: &[Nest], states: &mut [State], members: &[usize]) -> f64 {
    (members.iter())
        .map(|&i| {
            let s = &mut states[i];
            s.st.cache.total(&s.scorer, &nests[i].g, &s.st.pos)
        })
        .sum()
}

/// The best order of the hierarchy of `root` (its `members`) over the
/// starts of a hierarchy sweep (`reduce::hierarchy_seeds`), each from the `original`
/// orders (the `frozen` nests keep theirs) and varied as a scope's own
/// reduction varies it (`reduce::start_ranks` and the perturbation, see
/// `reduce::HIERARCHY_RESTARTS`), and its summed score.
fn starts(
    nests: &mut [Nest],
    states: &mut [State],
    root: usize,
    members: &[usize],
    original: &[Layers],
    fixed: &[bool],
    budget: WorkBudget,
) -> Result<Option<(f64, Vec<Layers>)>, LayoutError> {
    let mut best: Option<(f64, Vec<Layers>)> = None;
    let vertices = members.iter().map(|&i| nests[i].g.nodes.len()).sum();
    for (k, seed) in hierarchy_seeds(vertices).into_iter().enumerate() {
        for &i in members {
            if frozen(nests, fixed, i) {
                continue;
            }
            let g = &mut nests[i].g;
            g.layers.clone_from(&original[i]);
            // Every scope from the same seed, as each scope's own
            // reduction draws it (`reduce::reduce`).
            if let Some(seed) = seed {
                seed_order(g, seed)?;
            }
            respect_precedence(g);
        }
        reset(nests, states, members);
        // Each start varies as a scope's own reduction does
        // (`reduce::start_ranks`, the perturbation from its seed).
        for &i in members {
            states[i].st.vary(start_ranks(k, seed), seed);
        }
        let (score, layers) = sweeps(nests, states, root, members, vertices, fixed, budget)?;
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, layers));
        }
        if score == 0.0 {
            break;
        }
    }
    Ok(best)
}

/// Each child among `members` (a hierarchy, its root first) of at least
/// twice `SWEEP_VERTICES` vertices of its own, largest first (ties in
/// `members` order), tried as a fixed block: its subtree ordered on its
/// own (`starts`, its parent link detached, so its border ports are free),
/// then the hierarchy swept from the current orders as one start, without
/// entering it. The trial stays, `fixed` for the next ones, where the
/// summed score drops; else the orders are restored. A child inside a
/// fixed block keeps its orders and is not tried.
fn fix_children(
    nests: &mut [Nest],
    states: &mut [State],
    members: &[usize],
    original: &[Layers],
    fixed: &mut [bool],
    budget: WorkBudget,
) -> Result<(), LayoutError> {
    let mut candidates: Vec<usize> = (members.iter().skip(1))
        .copied()
        .filter(|&c| nests[c].g.nodes.len() >= 2 * SWEEP_VERTICES)
        .collect();
    if candidates.is_empty() {
        return Ok(());
    }
    candidates.sort_by_key(|&c| std::cmp::Reverse(nests[c].g.nodes.len()));
    let vertices = members.iter().map(|&i| nests[i].g.nodes.len()).sum();
    let snapshot = |nests: &[Nest]| -> Vec<Layers> { members.iter().map(|&i| nests[i].g.layers.clone()).collect() };
    // The nests a trial may change: the frozen ones (inside an accepted
    // block) keep their orders and so their children's ports, and their
    // states stay valid; only the others are reset (their ports too: no
    // nest outside the hierarchy moves here), charged as a sweep visits
    // them.
    let mut settled = vec![false; nests.len()];
    for &i in members {
        settled[i] = frozen(nests, fixed, i);
    }
    let open = |settled: &[bool]| -> Vec<usize> { members.iter().copied().filter(|&i| !settled[i]).collect() };
    let charged_reset = |nests: &mut [Nest], states: &mut [State], open: &[usize]| -> Result<(), LayoutError> {
        let units = crate::meter::count_units(open.iter().flat_map(|&i| [nests[i].g.nodes.len(), nests[i].g.links.len()]));
        crate::meter::charge(units, crate::meter::Stage::Ordering)?;
        set_ports_of(nests, open.iter().copied());
        rebuild(nests, states, open);
        Ok(())
    };
    charged_reset(nests, states, &open(&settled))?;
    let mut current = summed(nests, states, members);
    for c in candidates {
        if frozen(nests, fixed, c) {
            continue;
        }
        let open = open(&settled);
        let kept = snapshot(nests);
        let parent = nests[c].parent.take();
        let sub = subtree(nests, c);
        let alone = starts(nests, states, c, &sub, original, fixed, budget);
        nests[c].parent = parent;
        if let Some((_, layers)) = alone? {
            restore(nests, &sub, layers);
        }
        fixed[c] = true;
        charged_reset(nests, states, &open)?;
        let (_, layers) = sweeps(nests, states, members[0], members, vertices, fixed, budget)?;
        restore(nests, members, layers);
        charged_reset(nests, states, &open)?;
        let score = summed(nests, states, members);
        if score < current {
            current = score;
            for &i in &sub {
                settled[i] = true;
            }
        } else {
            fixed[c] = false;
            restore(nests, members, kept);
        }
    }
    Ok(())
}

/// Every layer's border ports in their current order as hard precedence.
pub(crate) fn hold_ports(g: &mut Layered) {
    for layer in &g.layers {
        let ports: Vec<VertexIx> = (layer.iter()).copied().filter(|&v| g.ports.get(v).copied().unwrap_or(false)).collect();
        g.precedence.extend(ports.windows(2).map(|w| (w[0], w[1])));
    }
}

/// The barycenter sweeps over the hierarchy of `root` (its `members`) from
/// the nests' current orders, as `reduce::sweep` runs them in one scope:
/// alternating down and up, ended once a pair of sweeps improves on none
/// before it or starts from orders seen before; the best-scored orders
/// (summed over the members) and their score. `vertices`: the members'
/// vertices (`reduce::sweep_limit`). The `frozen` nests keep their orders.
fn sweeps(
    nests: &mut [Nest],
    states: &mut [State],
    root: usize,
    members: &[usize],
    vertices: usize,
    fixed: &[bool],
    budget: WorkBudget,
) -> Result<(f64, Vec<Layers>), LayoutError> {
    let total = |nests: &[Nest], states: &mut [State]| summed(nests, states, members);
    let snapshot = |nests: &[Nest]| -> Vec<Layers> { (members.iter()).map(|&i| nests[i].g.layers.clone()).collect() };
    let mut best = (total(nests, states), snapshot(nests));
    let mut pair_start = best.0;
    let mut starts: Vec<Vec<VertexIx>> = vec![];
    let units: Vec<usize> = (members.iter())
        .filter(|&&i| !frozen(nests, fixed, i))
        .flat_map(|&i| [nests[i].g.nodes.len(), nests[i].g.links.len()])
        .collect();
    for sweep in 0..sweep_limit(budget, vertices) {
        // One unit per vertex and link a sweep visits.
        crate::meter::charge(crate::meter::count_units(units.iter().copied()), crate::meter::Stage::Ordering)?;
        let downward = sweep % 2 == 0;
        if downward {
            if sweep > 0 {
                if best.0 >= pair_start || best.0 == 0.0 {
                    break;
                }
                pair_start = best.0;
            }
            // Membership and layer widths are fixed for these sweeps.
            let mut now = Vec::with_capacity(vertices);
            for &i in members {
                for layer in &nests[i].g.layers {
                    now.extend_from_slice(layer);
                }
            }
            if starts.contains(&now) {
                break;
            }
            starts.push(now);
        }
        pass(nests, states, root, downward, fixed)?;
        let score = total(nests, states);
        if score < best.0 {
            best.0 = score;
            for (&i, saved) in members.iter().zip(&mut best.1) {
                for (layer, current) in saved.into_iter().zip(&nests[i].g.layers) {
                    layer.clone_from(current);
                }
            }
        }
    }
    Ok(best)
}

/// The layer, at the side a sweep in `downward` comes from, holding only
/// nest `i`'s border ports (its first or last), for a nest with a parent.
fn entry_layer(nests: &[Nest], i: usize, downward: bool) -> Option<LayerIx> {
    let g = &nests[i].g;
    nests[i].parent?;
    let li = if downward {
        LayerIx::new(0)
    } else {
        LayerIx::new(g.layers.len().checked_sub(1)?)
    };
    let layer = g.layers.get(li)?;
    (!layer.is_empty() && layer.iter().all(|&v| g.ports.get(v).copied().unwrap_or(false))).then_some(li)
}

/// A nest's sweep in progress (`pass`).
struct Frame {
    i: usize,
    /// Its layers in the sweep's direction, and which of them it sorts.
    all: Vec<LayerIx>,
    swept: IxVec<LayerIx, bool>,
    /// The next layer of `all`.
    at: usize,
    /// The linked children in layer `all[at]` (once it is sorted) and the
    /// next one to enter.
    kids: Vec<(usize, VertexIx)>,
    kid: usize,
}
impl Frame {
    fn new(nests: &[Nest], i: usize, downward: bool) -> Self {
        let entry = entry_layer(nests, i, downward);
        let mut swept = IxVec::filled(nests[i].g.layers.len(), false);
        for li in sweep_indices(&nests[i].g, downward) {
            swept[li] = Some(li) != entry;
        }
        let all: Vec<LayerIx> = if downward {
            nests[i].g.layers.indices().collect()
        } else {
            nests[i].g.layers.indices().rev().collect()
        };
        Self {
            i,
            all,
            swept,
            at: 0,
            kids: vec![],
            kid: 0,
        }
    }
}

/// One barycenter sweep of nest `root` in `downward`, entering each linked
/// child but the `fixed` ones once its layer is ordered. An explicit stack,
/// not recursion: a hierarchy is as deep as the groups nest.
fn pass(nests: &mut [Nest], states: &mut [State], root: usize, downward: bool, fixed: &[bool]) -> Result<(), LayoutError> {
    let mut stack = vec![Frame::new(nests, root, downward)];
    let mut moved = Vec::new();
    while let Some(f) = stack.last_mut() {
        let i = f.i;
        if let Some(&(c, _)) = f.kids.get(f.kid) {
            f.kid += 1;
            if !fixed[c] {
                enter(nests, states, c, downward);
                stack.push(Frame::new(nests, c, downward));
            }
            continue;
        }
        if !f.kids.is_empty() {
            // The layer's children are swept.
            let li = f.all[f.at];
            moved.clear();
            child_ports(nests, states, i, &f.kids, &mut moved);
            if !moved.is_empty() {
                let State { scorer, st, .. } = &mut states[i];
                scorer.reshift_links(&nests[i].g, &moved);
                // The moved ports lie on links at this layer's children:
                // only the windows the layer affects change.
                st.cache.invalidate(scorer, li);
            }
            f.kids.clear();
            f.kid = 0;
            f.at += 1;
            continue;
        }
        if let Some(&li) = f.all.get(f.at) {
            if f.swept[li] {
                let ties = entry_ties(nests, states, i, li, downward);
                let State { scorer, st, .. } = &mut states[i];
                sweep_layer(&mut nests[i].g, scorer, st, li, downward, true, ties.as_ref())?;
            }
            if let Some(children) = states[i].children_at.get(li) {
                f.kids.extend_from_slice(children);
                f.kids.sort_by_key(|&(_, v)| states[i].st.pos[v]);
            }
            if f.kids.is_empty() {
                f.at += 1;
            }
            continue;
        }
        stack.pop();
        if !nests[i].g.clusters.is_empty() {
            let State { scorer, st, .. } = &mut states[i];
            harmonize(&mut nests[i].g, scorer, &mut st.pos)?;
            st.cache = ScoreCache::new(scorer, &nests[i].g);
        }
    }
    Ok(())
}

/// The coordinate in nest `c`'s parent of border port `v`'s outer end, for
/// a port of `c` (`Nest::outer`).
fn outer_key(nests: &[Nest], states: &[State], c: usize, v: VertexIx) -> Option<f64> {
    let p = nests[c].parent?;
    let (link, at_source) = states[c].outer_of[v]?;
    let parent = &states[p];
    Some(parent.scorer.end_coordinate(&nests[p].g, &parent.st.pos, link, !at_source))
}

/// The tie-break of nest `i`'s layer `li` where it is the one next to the
/// border-port layer a sweep in `downward` enters from: each vertex's
/// median of its neighbours there taken at their outer ends' coordinates
/// in the parent (`outer_key`; a neighbour without one, or a vertex without
/// neighbours, at its own coordinate). The ports keep only their order in
/// the child, so medians from them tie where the outer ends do not
/// (styled-subgraphs: a member linked to the first and the last of three
/// ports against a long connector from the middle one). None for a nest
/// with open groups, whose layers sort by units (`sweep_layer`).
fn entry_ties(nests: &[Nest], states: &[State], i: usize, li: LayerIx, downward: bool) -> Option<IxVec<VertexIx, f64>> {
    let entry = entry_layer(nests, i, downward)?;
    let next = if downward { entry.index() + 1 } else { entry.index().checked_sub(1)? };
    if li.index() != next || !nests[i].g.clusters.is_empty() {
        return None;
    }
    let g = &nests[i].g;
    let State { scorer, st, .. } = &states[i];
    let mut ties = IxVec::filled(g.nodes.len(), 0.0);
    let mut values = vec![];
    for &v in &g.layers[li] {
        let links = if downward { &scorer.incoming[v] } else { &scorer.outgoing[v] };
        values.clear();
        values.extend(links.iter().map(|&l| {
            let w = if downward { g.links[l].source } else { g.links[l].target };
            outer_key(nests, states, i, w).unwrap_or_else(|| scorer.end_coordinate(g, &st.pos, l, downward))
        }));
        values.sort_by(f64::total_cmp);
        ties[v] = match values.len() {
            0 => scorer.coordinate(&st.pos, v),
            n => (values[(n - 1) / 2] + values[n / 2]) / 2.0,
        };
    }
    Some(ties)
}

/// Nest `c`'s border ports on the side a sweep in `downward` enters from,
/// in its parent's order of their outer ends (ties keep their order).
fn enter(nests: &mut [Nest], states: &mut [State], c: usize, downward: bool) {
    let Some(li) = entry_layer(nests, c, downward) else {
        return;
    };
    let key = |v: VertexIx| -> f64 { outer_key(nests, states, c, v).unwrap_or_else(|| states[c].scorer.coordinate(&states[c].st.pos, v)) };
    let mut keyed: Vec<(f64, usize, VertexIx)> = (nests[c].g.layers[li].iter()).map(|&v| (key(v), states[c].st.pos[v], v)).collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let order: Vec<VertexIx> = keyed.into_iter().map(|(_, _, v)| v).collect();
    if order == nests[c].g.layers[li] {
        return;
    }
    nests[c].g.layers[li] = order;
    let State { scorer, st, .. } = &mut states[c];
    sync(&nests[c].g, &mut st.pos, li);
    st.cache.invalidate(scorer, li);
}

/// A border port's fraction of its closed child's extent: the centre of
/// position `pos` in a layer of `width`.
pub(super) fn port_fraction(pos: usize, width: usize) -> f64 {
    (pos as f64 + 0.5) / width as f64
}

/// Nest `i`'s links at the border ports of `children` (its linked children
/// in one layer) placed by the children's current port orders; the links
/// whose ports moved pushed to `moved`.
fn child_ports(nests: &mut [Nest], states: &[State], i: usize, children: &[(usize, VertexIx)], moved: &mut Vec<usize>) {
    for &(c, _) in children {
        for o in 0..nests[c].outer.len() {
            let (v, link, at_source) = nests[c].outer[o];
            let s = &states[c];
            let width = nests[c].g.layers[s.layer_of[v]].len();
            let at = Some(port_fraction(s.st.pos[v], width));
            let l = &mut nests[i].g.links[link];
            let port = if at_source { &mut l.source_port } else { &mut l.target_port };
            if *port != at {
                *port = at;
                moved.push(link);
            }
        }
    }
}

/// Every link at a closed child's border port placed by the child's
/// current order.
fn set_ports(nests: &mut [Nest]) {
    set_ports_of(nests, 0..nests.len());
}

/// `set_ports` for the links at the ports of the nests `of`.
fn set_ports_of(nests: &mut [Nest], of: impl IntoIterator<Item = usize>) {
    for c in of {
        let Some(p) = nests[c].parent else {
            continue;
        };
        let pos = nests[c].g.positions();
        let width = nests[c].g.widths();
        for o in 0..nests[c].outer.len() {
            let (v, link, at_source) = nests[c].outer[o];
            let at = Some(port_fraction(pos[v], width[v]));
            let l = &mut nests[p].g.links[link];
            if at_source {
                l.source_port = at;
            } else {
                l.target_port = at;
            }
        }
    }
}

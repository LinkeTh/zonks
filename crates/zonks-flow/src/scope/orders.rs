//! The crossing reductions of one layout, shared by its candidates
//! (`Orders`), keyed by their whole input (`OrderInput`), and its scopes'
//! rankings (`Orders::ranks`).
use super::*;
use std::hash::{Hash, Hasher};

/// A reduction's layer orders.
type Layers = IxVec<LayerIx, Vec<VertexIx>>;

/// Crossing reductions of one layout by their whole input: candidates
/// that differ only after the ordering (alignments; layerings whose
/// median sweeps see the same input) reduce each input once. One entry per
/// distinct reduction, dropped with the layout (`engine::component`).
/// Entries are found by the input's hash in a map; only an entry under the
/// same hash compares the whole input. A hit charges no work
/// ([`crate::meter`]): the reduction was charged once, when it ran. Beside
/// them, the scopes' rankings (`Ranks`), which keep their units: a ranking
/// is charged at every use (`ranking::ranked`), since the one that made it
/// may have run ahead, uncharged.
#[derive(Default)]
pub(crate) struct Orders {
    reduced: std::cell::RefCell<rustc_hash::FxHashMap<u64, Vec<OrderEntry>>>,
    /// The hierarchy sweeps (`hierarchy::hierarchy_traces`) alike, by
    /// every nest's input: candidates whose layerings come out alike
    /// in every closed scope (often the dense and the plain one) sweep once.
    swept: std::cell::RefCell<rustc_hash::FxHashMap<u64, Vec<SweptEntry>>>,
    /// The scopes' rankings (`ranking::ranked`, and `ranking::ranks_ahead`
    /// before the closed children are placed).
    pub(super) ranks: Ranks,
}
struct OrderEntry {
    input: OwnedInput,
    layers: Layers,
    /// The reduced orders' `order::scored` crossings and detours.
    scored: (usize, usize),
}
/// A hierarchy sweep's input and result: per nest its layering (as an
/// `OwnedInput`), parent, children and border ports (`order::Nest`), then
/// every nest's swept orders.
struct SweptEntry {
    nests: Vec<(OwnedInput, NestLinks)>,
    layers: Vec<Layers>,
}
/// A nest's links in its hierarchy: `order::Nest`'s parent, children and
/// border ports.
type NestLinks = (Option<usize>, Vec<(usize, VertexIx)>, Vec<(VertexIx, usize, bool)>);
impl Orders {
    /// The hash of the hierarchy sweep's input (`nests` reduced with
    /// `budget`) and its swept orders, if known.
    pub(super) fn find_swept(&self, nests: &[crate::order::Nest], budget: WorkBudget) -> (u64, Option<Vec<Layers>>) {
        fn input(n: &crate::order::Nest, budget: WorkBudget) -> OrderInput<'_> {
            OrderInput { layered: &n.g, budget }
        }
        let input = |n| input(n, budget);
        let mut hasher = rustc_hash::FxHasher::default();
        hasher.write_usize(nests.len());
        for n in nests {
            input(n).hash(&mut hasher);
            (n.parent, &n.children, &n.outer).hash(&mut hasher);
        }
        let hash = hasher.finish();
        let found = self.swept.borrow().get(&hash).and_then(|entries| {
            (entries.iter())
                .find(|e| {
                    e.nests.len() == nests.len()
                        && e.nests
                            .iter()
                            .zip(nests)
                            .all(|((owned, links), n)| owned.view() == input(n) && links.0 == n.parent && links.1 == n.children && links.2 == n.outer)
                })
                .map(|e| e.layers.clone())
        });
        (hash, found)
    }
    /// Records the hierarchy sweep of `nests` (their inputs as
    /// `find_swept` hashed them, under `hash`) with its orders.
    pub(super) fn insert_swept(&self, hash: u64, nests: Vec<crate::order::Nest>, budget: WorkBudget, layers: Vec<Layers>) {
        let nests = nests
            .into_iter()
            .map(|n| (OwnedInput { layered: n.g, budget }, (n.parent, n.children, n.outer)))
            .collect();
        let entry = SweptEntry { nests, layers };
        self.swept.borrow_mut().entry(hash).or_default().push(entry);
    }
    /// The hash of `input` and the layers reduced from it with their
    /// `order::scored` counts, if known.
    #[expect(clippy::type_complexity)]
    pub(super) fn find(&self, input: &OrderInput<'_>) -> (u64, Option<(Layers, (usize, usize))>) {
        let mut hasher = rustc_hash::FxHasher::default();
        input.hash(&mut hasher);
        let hash = hasher.finish();
        let found = self
            .reduced
            .borrow()
            .get(&hash)
            .and_then(|entries| entries.iter().find(|e| e.input.view() == *input).map(|e| (e.layers.clone(), e.scored)));
        (hash, found)
    }
    /// Records the layers reduced from `input` (with its hash from `find`;
    /// the input as `OrderInput::owned` took it before the reduction) and their
    /// `order::scored` counts.
    pub(super) fn insert(&self, hash: u64, input: OwnedInput, layers: Layers, scored: (usize, usize)) {
        self.reduced
            .borrow_mut()
            .entry(hash)
            .or_default()
            .push(OrderEntry { input, layers, scored });
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.reduced.borrow().values().map(Vec::len).sum()
    }
    /// The hierarchy sweeps kept.
    #[cfg(test)]
    pub fn sweeps(&self) -> usize {
        self.swept.borrow().values().map(Vec::len).sum()
    }
    /// The rankings kept.
    #[cfg(test)]
    pub fn rankings(&self) -> usize {
        self.ranks.len()
    }
}

/// The rankings of one layout's scopes (`ranking::ranked`), by what of a
/// candidate's spec a ranking reads. Each entry keeps the work units, metrics
/// and diagnostics its ranking produced: a hit charges and adds them again,
/// so they do not depend on which candidate ranked first.
#[derive(Default)]
pub(super) struct Ranks(std::cell::RefCell<rustc_hash::FxHashMap<RankKey, RankEntry>>);
/// What of a candidate's spec a scope's ranking reads: `Variant::label_ranks` (where the scope owns a labeled
/// connector; elsewhere it changes nothing); and whether it wraps isolated
/// items into rows (`rows`; false only for a wrapping scope's ranking ahead
/// of placement, `ranking::ranks_ahead`: the rows read the children's
/// sizes, so a wrapping scope's own ranking is never kept).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct RankKey {
    pub scope: ScopeId,
    pub label_ranks: bool,
    pub rows: bool,
}
/// A ranking with the units it charged, the metrics it counted (feedback
/// arcs, pivots) and its diagnostics.
#[derive(Clone)]
pub(super) struct RankEntry {
    pub ranked: Ranked,
    pub units: u64,
    pub feedback_arcs: usize,
    pub rank_pivots: usize,
    pub diagnostics: Vec<Diagnostic>,
}
impl Ranks {
    pub(super) fn find(&self, key: RankKey) -> Option<RankEntry> {
        self.0.borrow().get(&key).cloned()
    }
    /// `f` of the entry under `key`, if known, without copying it.
    pub(super) fn read<R>(&self, key: RankKey, f: impl FnOnce(&RankEntry) -> R) -> Option<R> {
        self.0.borrow().get(&key).map(f)
    }
    pub(super) fn insert(&self, key: RankKey, entry: RankEntry) {
        self.0.borrow_mut().entry(key).or_insert(entry);
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.borrow().len()
    }
}

/// Everything `order::reduce` reads: the layering (without the
/// vertices' sizes: `node`) and the budget; a candidate's `Variant` only shapes the
/// layering. Inputs are equal when every value is identical (an `f64` by
/// its bits), so equal inputs reduce alike.
#[derive(Clone, Copy)]
pub(super) struct OrderInput<'a> {
    pub layered: &'a Layered,
    pub budget: WorkBudget,
}
/// An entry's copy of its input.
pub(super) struct OwnedInput {
    layered: Layered,
    budget: WorkBudget,
}
impl OrderInput<'_> {
    pub(super) fn owned(self) -> OwnedInput {
        OwnedInput {
            layered: self.layered.clone(),
            budget: self.budget,
        }
    }
}
impl OwnedInput {
    fn view(&self) -> OrderInput<'_> {
        OrderInput {
            layered: &self.layered,
            budget: self.budget,
        }
    }
}

/// Exact (bit) views of the input's parts. A vertex's size is left out:
/// the crossing reduction and the hierarchy sweep read no size (a closed
/// child's is unknown where its parent is ordered before it is placed:
/// `hierarchy::hierarchy_traces`).
fn node(n: &WorkNode) -> (i64, Option<usize>) {
    let WorkNode { size: _, rank, original } = *n;
    (rank, original)
}
fn link(l: &Link) -> (VertexIx, VertexIx, EdgeId, u64, u64, Option<u64>, Option<u64>) {
    let Link {
        source,
        target,
        edge,
        source_offset,
        target_offset,
        source_port,
        target_port,
    } = *l;
    (
        source,
        target,
        edge,
        source_offset.to_bits(),
        target_offset.to_bits(),
        source_port.map(f64::to_bits),
        target_port.map(f64::to_bits),
    )
}
fn pair(&(a, b): &(f64, f64)) -> (u64, u64) {
    (a.to_bits(), b.to_bits())
}
fn separation(s: &Separation) -> (VertexIx, VertexIx, u64) {
    (s.before, s.after, s.distance.to_bits())
}
/// Hashes a sequence as `Hash` hashes a slice: its length, then its items.
fn hash_all<H: Hasher, T: Hash>(state: &mut H, items: impl ExactSizeIterator<Item = T>) {
    state.write_usize(items.len());
    for item in items {
        item.hash(state);
    }
}
impl Hash for OrderInput<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let Layered {
            nodes,
            links,
            layers,
            precedence,
            semantic_count,
            cross_clearance,
            clusters,
            cluster,
            border,
            separation: separations,
            transits,
            line_room,
            ports,
            held_ports: _,
            port_fan: _,
            lanes,
        } = self.layered;
        hash_all(state, nodes.iter().map(node));
        hash_all(state, links.iter().map(link));
        layers.hash(state);
        precedence.hash(state);
        semantic_count.hash(state);
        hash_all(state, cross_clearance.iter().map(pair));
        clusters.hash(state);
        cluster.hash(state);
        border.hash(state);
        hash_all(state, separations.iter().map(separation));
        transits.hash(state);
        hash_all(state, line_room.iter().map(|x| x.to_bits()));
        // Only a layering with border ports hashes them (their length
        // first), so layerings without keep the hash stream they had.
        if !ports.is_empty() {
            ports.hash(state);
        }
        lanes.hash(state);
        self.budget.hash(state);
    }
}
impl PartialEq for OrderInput<'_> {
    fn eq(&self, other: &Self) -> bool {
        let Layered {
            nodes,
            links,
            layers,
            precedence,
            semantic_count,
            cross_clearance,
            clusters,
            cluster,
            border,
            separation: separations,
            transits,
            line_room,
            ports,
            held_ports: _,
            port_fan: _,
            lanes,
        } = self.layered;
        let o = other.layered;
        nodes.iter().map(node).eq(o.nodes.iter().map(node))
            && links.iter().map(link).eq(o.links.iter().map(link))
            && *layers == o.layers
            && *precedence == o.precedence
            && *semantic_count == o.semantic_count
            && cross_clearance.iter().map(pair).eq(o.cross_clearance.iter().map(pair))
            && *clusters == o.clusters
            && *cluster == o.cluster
            && *border == o.border
            && separations.iter().map(separation).eq(o.separation.iter().map(separation))
            && *transits == o.transits
            && line_room.iter().map(|x| x.to_bits()).eq(o.line_room.iter().map(|x| x.to_bits()))
            && *ports == o.ports
            && *lanes == o.lanes
            && self.budget == other.budget
    }
}
impl Eq for OrderInput<'_> {}

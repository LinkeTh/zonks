//! Open groups inside a layout scope's layering ("clusters").
//!
//! An open group has no layout of its own: its members are ranked and ordered
//! with the rest of its layout scope, kept contiguous between a start and an
//! end border vertex on every layer the group spans, and its box is derived
//! from those border vertices after coordinate assignment.
use crate::{diagnostics::*, geometry::*, hierarchy::*, model::*, rank};
use std::collections::BTreeMap;

crate::ix::index_type!(
    /// An open group laid out in a layout scope's layering, by its position in
    /// `Clusters` (and `order::Layered::clusters`): parents before children, so
    /// the position order is a topological order.
    ClusterIx
);
impl ClusterIx {
    /// The rank node of the cluster's start among `n` item rank nodes
    /// (`n + 2c`; its end is the next one).
    pub(crate) fn start_node(self, n: usize) -> usize {
        n + 2 * self.index()
    }
    /// The rank node of the cluster's end (`n + 2c + 1`).
    pub(crate) fn end_node(self, n: usize) -> usize {
        self.start_node(n) + 1
    }
    /// The cluster a rank node `v >= n` past the `n` items stands for.
    pub(crate) fn of_node(v: usize, n: usize) -> Self {
        Self::new((v - n) / 2)
    }
}

#[derive(Clone)]
pub(crate) struct Clusters {
    /// The open scope of each cluster, parents before children.
    pub scopes: Vec<ScopeId>,
    pub parent: Vec<Option<ClusterIx>>,
    /// Innermost cluster of each item (by term index).
    pub items: Vec<Option<ClusterIx>>,
    /// First and last (doubled) rank of each cluster's items; a lane spans
    /// every rank of the layout.
    pub spans: Vec<(i64, i64)>,
    /// Each cluster's lane index (lane mode: the lanes, in declaration
    /// order).
    pub lanes: Vec<Option<usize>>,
    index: BTreeMap<ScopeId, ClusterIx>,
}
impl Clusters {
    pub fn new(h: &Hierarchy, id: ScopeId, terms: &[Terminal]) -> Self {
        // Reverse postorder lists parents before children. An open scope laid
        // out here is reached from `id` through open scopes only, so the walk
        // skips closed subtrees (the order among the rest is the full one's).
        let mut order = Vec::new();
        let mut stack = vec![(id, false)];
        while let Some((s, done)) = stack.pop() {
            if done {
                order.push(s);
                continue;
            }
            stack.push((s, true));
            for c in h[s].children.iter().rev() {
                if let Endpoint::Group(g) = c {
                    let child = h.scope(Some(*g));
                    if h[child].open {
                        stack.push((child, false));
                    }
                }
            }
        }
        let scopes: Vec<ScopeId> = order
            .iter()
            .rev()
            .copied()
            .filter(|s| {
                let scope = &h[*s];
                scope.open && scope.layout == id
            })
            .collect();
        // The scope holding each node child of the scopes walked (a node has
        // one); the items placed here are among them.
        let mut holder = BTreeMap::new();
        for &s in &order {
            for c in &h[s].children {
                if let Endpoint::Node(n) = c {
                    holder.entry(*n).or_insert(s);
                }
            }
        }
        let index: BTreeMap<ScopeId, ClusterIx> = scopes.iter().enumerate().map(|(i, &s)| (s, ClusterIx::new(i))).collect();
        let parent = scopes.iter().map(|s| h[*s].parent.and_then(|p| index.get(&p).copied())).collect();
        let containing = |item: Endpoint| -> ScopeId {
            match item {
                Endpoint::Node(n) => match holder.get(&n) {
                    Some(&s) => s,
                    None => h.scopes.iter().find(|s| s.children.contains(&Endpoint::Node(n))).unwrap().id,
                },
                Endpoint::Group(g) => h[h.scope(Some(g))].parent.unwrap(),
            }
        };
        let items: Vec<Option<ClusterIx>> = terms
            .iter()
            .map(|t| match t {
                Terminal::Item(item) => index.get(&containing(*item)).copied(),
                Terminal::Boundary(_) => None,
            })
            .collect();
        let lanes = scopes.iter().map(|s| h[*s].group.and_then(|g| h.lane(g))).collect();
        Self {
            scopes,
            parent,
            items,
            spans: vec![],
            lanes,
            index,
        }
    }
    /// Record each cluster's rank span from its items' ranks.
    pub fn rank(&mut self, ranks: &[i64]) -> Result<(), LayoutError> {
        let mut spans: Vec<Option<(i64, i64)>> = vec![None; self.scopes.len()];
        // A lane spans the whole layout, members or not.
        let whole = ranks
            .iter()
            .fold(None, |span: Option<(i64, i64)>, &r| {
                Some(span.map_or((r, r), |(a, b)| (a.min(r), b.max(r))))
            })
            .unwrap_or((0, 0));
        for (span, lane) in spans.iter_mut().zip(&self.lanes) {
            if lane.is_some() {
                *span = Some(whole);
            }
        }
        for (i, &c) in self.items.iter().enumerate() {
            for k in self.chain(c) {
                let span = spans[k.index()].get_or_insert((ranks[i], ranks[i]));
                span.0 = span.0.min(ranks[i]);
                span.1 = span.1.max(ranks[i]);
            }
        }
        self.spans = spans
            .into_iter()
            .enumerate()
            .map(|(k, span)| {
                span.ok_or_else(|| {
                    let mut d = Diagnostic::new("empty-open-group", "An open group has no members in its layout scope");
                    d.scope = Some(self.scopes[k]);
                    LayoutError::ConstraintConflict(d)
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(())
    }
    /// Feedback selection level by level: arcs between different units of
    /// the top level (items, or open groups as one unit) are oriented first,
    /// then each group's arcs between its own units, recursively. Groups keep
    /// the decisions a separate layout would make between them, while their
    /// members still rank with the rest of the graph. An arc end `n + 2c` or
    /// `n + 2c + 1` (past the items) stands for open group `c` itself.
    pub fn acyclic(&self, arcs: &mut [rank::Arc], priority: &[usize]) -> Result<usize, LayoutError> {
        let n = self.items.len();
        if self.is_empty() {
            return Ok(rank::feedback(n, arcs, priority));
        }
        // Each rank node's clusters, innermost first. Lanes are no units:
        // the arcs between lanes are oriented as if they were not there.
        let chain_of = |v: usize| {
            let mut chain = self.chain(if v < n { self.items[v] } else { Some(ClusterIx::of_node(v, n)) });
            chain.retain(|&c| self.lanes[c.index()].is_none());
            chain
        };
        let nodes = arcs.iter().map(|a| a.source.max(a.target) + 1).chain([priority.len()]).max().unwrap_or(0);
        let chains: Vec<Vec<ClusterIx>> = (0..nodes).map(chain_of).collect();
        let mut depth = vec![0; self.scopes.len()];
        for c in 0..self.scopes.len() {
            depth[c] = self.parent[c]
                .filter(|&p| self.lanes[p.index()].is_none())
                .map_or(0, |p| depth[p.index()] + 1);
        }
        // The arcs (in order) and rank nodes inside each context: slot 0 is
        // the top level, slot `c + 1` cluster `c`. A reversed arc keeps its
        // ends, so the lists hold for every context.
        let mut arcs_in = vec![Vec::new(); self.scopes.len() + 1];
        let mut nodes_in = vec![Vec::new(); self.scopes.len() + 1];
        for (k, a) in arcs.iter().enumerate() {
            arcs_in[0].push(k);
            let (s, t) = (&chains[a.source], &chains[a.target]);
            for (x, y) in s.iter().rev().zip(t.iter().rev()) {
                if x != y {
                    break;
                }
                arcs_in[x.index() + 1].push(k);
            }
        }
        for (v, chain) in chains.iter().enumerate().take(priority.len()) {
            nodes_in[0].push(v);
            for &c in chain {
                nodes_in[c.index() + 1].push(v);
            }
        }
        let mut count = 0;
        let units = (0..self.scopes.len()).map(ClusterIx::new).filter(|&c| self.lanes[c.index()].is_none());
        for context in std::iter::once(None).chain(units.map(Some)) {
            // The unit of rank node `v` directly inside `context` (which
            // holds it: `context` lies `depth` steps below the top of its
            // chain). Rank nodes past the items stand for an open group
            // itself.
            let unit = |v: usize| -> Result<usize, LayoutError> {
                let chain = &chains[v];
                let below = match context {
                    None => chain.last().copied(),
                    Some(c) => {
                        let at = (chain.len().checked_sub(1 + depth[c.index()]))
                            .filter(|&at| chain[at] == c)
                            .ok_or_else(|| {
                                LayoutError::Internal(Diagnostic::new("cluster-chain", "A rank node's clusters do not hold its context"))
                            })?;
                        at.checked_sub(1).map(|i| chain[i])
                    }
                };
                Ok(below.map_or(v, |k| n + k.index()))
            };
            let slot = context.map_or(0, |c| c.index() + 1);
            let mut index = BTreeMap::new();
            let mut sub = Vec::new();
            let mut original = Vec::new();
            for &k in &arcs_in[slot] {
                let a = &arcs[k];
                let (u, w) = (unit(a.source)?, unit(a.target)?);
                if u == w {
                    continue;
                }
                let next = index.len();
                let u = *index.entry(u).or_insert(next);
                let next = index.len();
                let w = *index.entry(w).or_insert(next);
                sub.push(rank::Arc {
                    source: u,
                    target: w,
                    ..a.clone()
                });
                original.push(k);
            }
            if sub.is_empty() {
                continue;
            }
            let mut order = vec![usize::MAX; index.len()];
            for &v in &nodes_in[slot] {
                if let Some(&i) = index.get(&unit(v)?) {
                    order[i] = order[i].min(priority[v]);
                }
            }
            count += rank::feedback(index.len(), &mut sub, &order);
            for (a, &k) in sub.iter().zip(&original) {
                if a.reversed {
                    let arc = &mut arcs[k];
                    std::mem::swap(&mut arc.source, &mut arc.target);
                    arc.reversed = true;
                }
            }
        }
        Ok(count)
    }
    pub fn is_empty(&self) -> bool {
        self.scopes.is_empty()
    }
    pub fn of_scope(&self, scope: ScopeId) -> Option<ClusterIx> {
        self.index.get(&scope).copied()
    }
    /// The clusters containing `c`, innermost first (empty at the top level).
    pub fn chain(&self, mut c: Option<ClusterIx>) -> Vec<ClusterIx> {
        let mut result = Vec::new();
        while let Some(k) = c {
            result.push(k);
            c = self.parent[k.index()];
        }
        result
    }
    /// The odd rank of a label between a vertex at `low` in cluster `a` and
    /// one at `high` in cluster `b`: nearest the middle, preferring ranks
    /// outside the clusters that hold only one of the two ends, so the label
    /// sits where its connector runs between them. With `items`, the item
    /// rank after it where that still lies between the ends (and the
    /// preferred ranks): the label shares a layer with nodes, as ELK's label
    /// dummy does, instead of adding a layer of its own.
    pub fn label_rank(&self, a: Option<ClusterIx>, b: Option<ClusterIx>, low: i64, high: i64, items: bool) -> i64 {
        let odd_below = |r: i64| if r.rem_euclid(2) == 1 { r } else { r - 1 };
        let middle = low + (high - low) / 2;
        let (ca, cb) = (self.chain(a), self.chain(b));
        let after = ca
            .iter()
            .filter(|k| !cb.contains(k))
            .map(|&k| self.spans[k.index()].1)
            .fold(low, i64::max);
        let before = cb
            .iter()
            .filter(|k| !ca.contains(k))
            .map(|&k| self.spans[k.index()].0)
            .fold(high, i64::min);
        let rank = if before - after >= 2 {
            odd_below(middle.clamp(after + 1, before - 1)).max(after + 1).min(before - 1)
        } else {
            odd_below(middle)
        };
        // `before` is at most `high`: never into the target's cluster.
        if items && rank + 1 < before { rank + 1 } else { rank }
    }
    /// The cluster of a long-edge dummy at `rank` between a vertex in cluster
    /// `a` and a later one in cluster `b` (dagre's parent dummy chains): it
    /// stays in `a`'s clusters while they span the rank, then enters `b`'s
    /// clusters as soon as they do.
    pub fn dummy(&self, a: Option<ClusterIx>, b: Option<ClusterIx>, rank: i64) -> Option<ClusterIx> {
        let (ca, cb) = (self.chain(a), self.chain(b));
        if let Some(&k) = ca.iter().filter(|k| !cb.contains(k)).find(|&&k| self.spans[k.index()].1 >= rank) {
            return Some(k);
        }
        let lca = ca.iter().copied().find(|k| cb.contains(k));
        cb.iter()
            .rev()
            .filter(|k| !ca.contains(k))
            .take_while(|&&k| self.spans[k.index()].0 <= rank)
            .last()
            .copied()
            .or(lca)
    }
}

/// An open group's title in its box: centered at the top, or (`left`: a
/// horizontal flow's lane) at the left, centered.
pub(crate) fn title_rect(bounds: Rect, measured: &GroupMeasurement, left: bool) -> Option<Rect> {
    measured.title.map(|t| {
        if left {
            Rect::new(bounds.x + measured.padding.left, bounds.center().y - t.height / 2.0, t.width, t.height)
        } else {
            Rect::new(bounds.center().x - t.width / 2.0, bounds.y + measured.padding.top, t.width, t.height)
        }
    })
}
/// Along-flow padding of a group before its first and after its last layer;
/// a vertical flow reserves the title band on the physical top.
pub(crate) fn along_pads(direction: Direction, pad: Insets, title: f64) -> (f64, f64) {
    match direction {
        Direction::Down => (pad.top + title, pad.bottom),
        Direction::Up => (pad.bottom, pad.top + title),
        Direction::Right => (pad.left, pad.right),
        Direction::Left => (pad.right, pad.left),
    }
}
/// Cross-axis padding of a group: the sizes of its start and end border
/// vertices. A horizontal flow reserves the title band on the start side.
pub(crate) fn cross_pads(direction: Direction, pad: Insets, title: f64) -> (f64, f64) {
    if direction.horizontal() {
        (pad.top + title, pad.bottom)
    } else {
        (pad.left, pad.right)
    }
}
/// A physical rectangle from cross and along intervals of a flow frame.
pub(crate) fn physical_span(cross: (f64, f64), along: (f64, f64), direction: Direction, total: f64) -> Rect {
    let size = if direction.horizontal() {
        Size::new(along.1 - along.0, cross.1 - cross.0)
    } else {
        Size::new(cross.1 - cross.0, along.1 - along.0)
    };
    crate::place::physical((cross.0 + cross.1) / 2.0, (along.0 + along.1) / 2.0, size, direction, total)
}

#[cfg(test)]
mod tests;

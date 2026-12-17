//! Crossing reduction: barycenter sweeps with restarts, greedy switching and
//! inversion crossing counts (`reduce`).
use crate::attribution::{bucket, order as tally};
use crate::ix::{IxVec, LayerIx, VertexIx};
use crate::{diagnostics::*, geometry::*, model::*};

mod cache;
mod exchange;
mod hierarchy;
pub(crate) use hierarchy::{Nest, hierarchy, subtree};
mod reduce;
mod rules;
mod score;
mod sift;
pub(crate) use score::{PORT_SPREAD, port_shift};
mod trace;

use cache::ScoreCache;
pub(crate) use reduce::reduce;
pub(crate) use rules::lanes_in_order;
use rules::{harmonize, respect_layer, respect_precedence, sibling_orders_agree};
use score::Scorer;
pub(crate) use score::scored;
pub(crate) use trace::OrderTrace;
use trace::sync;

#[derive(Clone, Debug)]
pub(crate) struct WorkNode {
    pub size: Size,
    pub rank: i64,
    pub original: Option<usize>,
}
#[derive(Clone, Debug)]
pub(crate) struct Link {
    pub source: VertexIx,
    pub target: VertexIx,
    pub edge: EdgeId,
    pub source_offset: f64,
    pub target_offset: f64,
    /// Where the link leaves or enters a closed group child through its
    /// port: the port's place along the group's side, as a fraction of the
    /// group's extent across the flow (`ScopeGeometry::ports`). The scorer
    /// counts the link at that place inside the group's slot instead of at
    /// its centre; `None` for a node's end or an unknown port.
    pub source_port: Option<f64>,
    pub target_port: Option<f64>,
}
pub(crate) use crate::clusters::ClusterIx;
/// An open group laid out in this layering: its members stay between its
/// start and end border vertices in every layer it spans.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Cluster {
    pub parent: Option<ClusterIx>,
}
/// A border vertex: the cluster it bounds and whether it is the start
/// (first) border of that cluster in its layer. Ordered by cluster, then
/// end before start (as the `(cluster, start)` pair it replaces).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Border {
    pub cluster: ClusterIx,
    pub start: bool,
}
/// An extra minimum center distance between two vertices of one layer,
/// `before` left of `after`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Separation {
    pub before: VertexIx,
    pub after: VertexIx,
    pub distance: f64,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Layered {
    pub nodes: IxVec<VertexIx, WorkNode>,
    pub links: Vec<Link>,
    /// Each layer's vertices in order (a vertex's position is its place in
    /// its layer).
    pub layers: IxVec<LayerIx, Vec<VertexIx>>,
    pub precedence: Vec<(VertexIx, VertexIx)>,
    pub semantic_count: usize,
    pub cross_clearance: IxVec<VertexIx, (f64, f64)>,
    /// Open groups, parents before children.
    pub clusters: IxVec<ClusterIx, Cluster>,
    /// Innermost cluster of each vertex; a border vertex's own cluster.
    pub cluster: IxVec<VertexIx, Option<ClusterIx>>,
    /// Border vertices: their cluster and whether they are its start border.
    pub border: IxVec<VertexIx, Option<Border>>,
    /// Extra minimum center distances within a layer.
    pub separation: Vec<Separation>,
    /// Long-edge transit vertices (indexed like `nodes`; vertices beyond the
    /// end are no transits).
    pub transits: IxVec<VertexIx, bool>,
    /// Half the free room the line docking at a zero-size vertex needs on
    /// each side (an open group's anchor: half its arrowhead and half a
    /// clearance); neighbours keep at least the sum apart. Indexed like
    /// `nodes`; vertices beyond the end need none.
    pub line_room: IxVec<VertexIx, f64>,
    /// Border ports: the vertices of a closed group's own transit portals
    /// in a layer before its first or after its last (`scope::layering`,
    /// `BorderPort`), indexed like `nodes` (vertices beyond the end are
    /// none). Neighbouring ports keep only their `line_room` apart.
    pub ports: IxVec<VertexIx, bool>,
    /// Border ports on a side that also takes edges to the group itself
    /// (indexed like `ports`): the parent slots those edges between the
    /// ports (`attach::keep_border_places`), in room the child cannot see,
    /// so placement leaves these ports where compaction put them; so too
    /// the ports of an edge to a group itself (its end takes such a slot)
    /// and those whose inner end is a closed child where its offset is an
    /// even slot's estimate (a side whose peers all have border-port
    /// places and border ports here follows those places and releases its
    /// ports, `scope::ordering::port_offsets`). Ordering ignores it.
    pub held_ports: IxVec<VertexIx, bool>,
    /// Border ports of a fan (indexed like `ports`): the inner end, alone
    /// on its rank, and the room each side of the port's line beside a
    /// port of the same end (a clearance). Such neighbours keep no markers
    /// apart: a transit draws none at its portal, and the fan alone spans
    /// the box across the flow there (`place::pair_gap`). Held ports are
    /// none. Ordering ignores it, as it does `held_ports`.
    pub port_fan: IxVec<VertexIx, Option<(VertexIx, f64)>>,
    /// Each cluster's lane index (lane mode; a shorter list: no lanes).
    /// Lanes keep their declared order in every layer, and neighbouring
    /// lanes share one border block.
    pub lanes: IxVec<ClusterIx, Option<usize>>,
}
/// An unset border in `ArrangeScratch::borders`.
const UNSET: VertexIx = VertexIx::new(usize::MAX);
/// Reused buffers of `Layered::arrange`.
#[derive(Default)]
struct ArrangeScratch {
    /// Each context's units (by slot) and the slots holding any.
    units: Vec<Vec<Unit>>,
    used: Vec<usize>,
    /// Each cluster's start and end border in the layer.
    borders: Vec<(VertexIx, VertexIx)>,
    stack: Vec<(Option<ClusterIx>, usize)>,
    /// The vertices emitted, each once in a valid result.
    emitted: IxVec<VertexIx, bool>,
}
/// Leaves `ArrangeScratch` empty when an arrangement ends, also on an error
/// or a panic in its `order`: no units, all borders unset, nothing emitted.
struct CleanScratch<'s> {
    scratch: &'s mut ArrangeScratch,
    layer: &'s [VertexIx],
    border: &'s IxVec<VertexIx, Option<Border>>,
}
impl Drop for CleanScratch<'_> {
    fn drop(&mut self) {
        let ArrangeScratch {
            units,
            used,
            borders,
            emitted,
            ..
        } = &mut *self.scratch;
        for &i in used.iter() {
            units[i].clear();
        }
        used.clear();
        for &v in self.layer {
            if let Some(b) = self.border[v]
                && let Some(b) = borders.get_mut(b.cluster.index())
            {
                *b = (UNSET, UNSET);
            }
            if let Some(e) = emitted.get_mut(v) {
                *e = false;
            }
        }
    }
}
/// Clusters as preorder intervals `[first, end)` of their subtrees.
pub(crate) struct Nesting {
    span: IxVec<ClusterIx, (usize, usize)>,
}
impl Nesting {
    /// `Layered::within`: whether vertex `v` lies inside cluster `c`.
    pub fn within(&self, g: &Layered, v: VertexIx, c: ClusterIx) -> bool {
        g.cluster[v].is_some_and(|k| {
            let (first, end) = self.span[c];
            (first..end).contains(&self.span[k].0)
        })
    }
}
/// A layer's ordering unit inside one cluster (or at the top level).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Unit {
    Vertex(VertexIx),
    Cluster(ClusterIx),
}
impl Layered {
    /// The cluster whose start border vertex `v` is.
    pub fn opens(&self, v: VertexIx) -> Option<ClusterIx> {
        self.border[v].filter(|b| b.start).map(|b| b.cluster)
    }
    /// The cluster whose end border vertex `v` is.
    pub fn closes(&self, v: VertexIx) -> Option<ClusterIx> {
        self.border[v].filter(|b| !b.start).map(|b| b.cluster)
    }
    /// The parent of cluster `c`.
    pub fn parent(&self, c: ClusterIx) -> Option<ClusterIx> {
        self.clusters[c].parent
    }
    /// Cluster `c`'s lane index (lane mode).
    pub fn lane(&self, c: ClusterIx) -> Option<usize> {
        self.lanes.get(c).copied().flatten()
    }
    /// Puts the lanes among `units` (one context's) in their declared order
    /// in the slots they hold; only lanes are their siblings.
    fn keep_lane_order(&self, units: &mut [Unit]) {
        let lane = |u: &Unit| match *u {
            Unit::Cluster(c) => self.lane(c),
            Unit::Vertex(_) => None,
        };
        let slots: Vec<usize> = (0..units.len()).filter(|&i| lane(&units[i]).is_some()).collect();
        let mut ordered: Vec<Unit> = slots.iter().map(|&i| units[i]).collect();
        ordered.sort_by_key(|u| lane(u));
        for (slot, unit) in slots.into_iter().zip(ordered) {
            units[slot] = unit;
        }
    }
    /// Whether vertex `v` lies inside cluster `c` (at any depth).
    pub fn within(&self, v: VertexIx, c: ClusterIx) -> bool {
        let mut current = self.cluster[v];
        while let Some(k) = current {
            if k == c {
                return true;
            }
            current = self.parent(k);
        }
        false
    }
    /// The clusters' nesting as preorder intervals, for `within` checks
    /// in constant time.
    pub fn nesting(&self) -> Nesting {
        let mut children: IxVec<ClusterIx, Vec<ClusterIx>> = IxVec::filled(self.clusters.len(), Vec::new());
        let mut roots = Vec::new();
        for (c, cluster) in self.clusters.iter_enumerated() {
            match cluster.parent {
                Some(p) => children[p].push(c),
                None => roots.push(c),
            }
        }
        let mut span = IxVec::filled(self.clusters.len(), (0, 0));
        let mut next = 0;
        let mut stack: Vec<(ClusterIx, bool)> = roots.into_iter().rev().map(|c| (c, false)).collect();
        while let Some((c, done)) = stack.pop() {
            if done {
                span[c].1 = next;
                continue;
            }
            span[c].0 = next;
            next += 1;
            stack.push((c, true));
            stack.extend(children[c].iter().rev().map(|&k| (k, false)));
        }
        Nesting { span }
    }
    /// Every cluster's border vertices enclose exactly its members.
    pub fn contiguous(&self, layer: &[VertexIx]) -> bool {
        // The innermost open cluster: a cluster opens only inside its
        // parent, so the open ones are always its ancestors.
        let mut open: Option<ClusterIx> = None;
        for &v in layer {
            match self.border[v] {
                Some(Border { cluster: c, start: true }) => {
                    if open != self.parent(c) {
                        return false;
                    }
                    open = Some(c);
                }
                Some(Border { cluster: c, start: false }) => {
                    if open != Some(c) {
                        return false;
                    }
                    open = self.parent(c);
                }
                None => {
                    if open != self.cluster[v] {
                        return false;
                    }
                }
            }
        }
        open.is_none()
    }
    /// Rebuild a layer cluster by cluster: `order` arranges the units of one
    /// context (listed in their current order), then each cluster is emitted
    /// between its borders. Members of a cluster stay contiguous. A layer
    /// whose clusters lack a border (or their parent's) cannot be rebuilt:
    /// an internal error.
    pub fn arrange(&self, layer: &[VertexIx], order: &mut dyn FnMut(Option<ClusterIx>, &mut Vec<Unit>)) -> Result<Vec<VertexIx>, LayoutError> {
        thread_local! {
            static SCRATCH: std::cell::RefCell<ArrangeScratch> = Default::default();
        }
        SCRATCH.with(|cell| match cell.try_borrow_mut() {
            Ok(mut scratch) => self.arrange_with(layer, order, &mut scratch),
            // An `order` that arranges another layer itself.
            Err(_) => self.arrange_with(layer, order, &mut ArrangeScratch::default()),
        })
    }
    fn arrange_with(
        &self,
        layer: &[VertexIx],
        order: &mut dyn FnMut(Option<ClusterIx>, &mut Vec<Unit>),
        scratch: &mut ArrangeScratch,
    ) -> Result<Vec<VertexIx>, LayoutError> {
        // Context `None` is slot 0, cluster `c` slot `c + 1`: slots in index
        // order are the contexts in their (`Option`) order. Only the slots
        // in `used` hold units; all are left empty, all borders unset.
        let slot = |context: Option<ClusterIx>| context.map_or(0, |c| c.index() + 1);
        let clean = CleanScratch {
            scratch,
            layer,
            border: &self.border,
        };
        let ArrangeScratch {
            units,
            used,
            borders,
            stack,
            emitted,
        } = &mut *clean.scratch;
        if units.len() <= self.clusters.len() {
            units.resize_with(self.clusters.len() + 1, Vec::new);
        }
        if borders.len() < self.clusters.len() {
            borders.resize(self.clusters.len(), (UNSET, UNSET));
        }
        if emitted.len() < self.nodes.len() {
            emitted.resize(self.nodes.len(), false);
        }
        used.clear();
        let mut push = |i: usize, unit: Unit| {
            if units[i].is_empty() {
                used.push(i);
            }
            units[i].push(unit);
        };
        for &v in layer {
            match self.border[v] {
                Some(Border { cluster: c, start: true }) => {
                    let b = &mut borders[c.index()];
                    b.0 = v;
                    if b.1 == UNSET {
                        b.1 = v;
                    }
                    push(slot(self.parent(c)), Unit::Cluster(c));
                }
                Some(Border { cluster: c, start: false }) => {
                    let b = &mut borders[c.index()];
                    b.1 = v;
                    if b.0 == UNSET {
                        b.0 = v;
                    }
                }
                None => push(slot(self.cluster[v]), Unit::Vertex(v)),
            }
        }
        used.sort_unstable();
        let lanes = self.lanes.iter().any(Option::is_some);
        for &i in used.iter() {
            order(i.checked_sub(1).map(ClusterIx::new), &mut units[i]);
            // Lanes stand in their declared order in every arrangement (so
            // every order scored, screened or cached keeps it).
            if lanes {
                self.keep_lane_order(&mut units[i]);
            }
        }
        let mut result = Vec::with_capacity(layer.len());
        stack.clear();
        stack.push((None, 0usize));
        while let Some((context, i)) = stack.pop() {
            let list = units[slot(context)].as_slice();
            if i == 0
                && let Some(c) = context
            {
                result.push(borders[c.index()].0);
            }
            match list.get(i) {
                Some(&Unit::Vertex(v)) => {
                    result.push(v);
                    stack.push((context, i + 1));
                }
                Some(&Unit::Cluster(c)) => {
                    stack.push((context, i + 1));
                    stack.push((Some(c), 0));
                }
                None => {
                    if let Some(c) = context {
                        result.push(borders[c.index()].1);
                    }
                }
            }
        }
        // Each of the layer's vertices once: a cluster without its borders
        // (or inside a cluster without them) loses or repeats some.
        let complete = result.len() == layer.len() && result.iter().all(|&v| !std::mem::replace(&mut emitted[v], true));
        for &v in &result {
            emitted[v] = false;
        }
        drop(clean);
        if !complete {
            return Err(LayoutError::Internal(Diagnostic::new(
                "arrange-layer",
                "A layer's open groups lack their borders",
            )));
        }
        Ok(result)
    }
    /// Each vertex's layer (`LayerIx::new(usize::MAX)` for a vertex in
    /// none).
    pub fn layer_index(&self) -> IxVec<VertexIx, LayerIx> {
        let mut layer_of = IxVec::filled(self.nodes.len(), LayerIx::new(usize::MAX));
        for (li, layer) in self.layers.iter_enumerated() {
            for &v in layer {
                layer_of[v] = li;
            }
        }
        layer_of
    }
    /// The width of each vertex's layer (1 for a vertex in none).
    pub fn widths(&self) -> IxVec<VertexIx, usize> {
        let mut width = IxVec::filled(self.nodes.len(), 1);
        for layer in &self.layers {
            for &v in layer {
                width[v] = layer.len();
            }
        }
        width
    }
    /// Each vertex's position in its layer.
    pub fn positions(&self) -> IxVec<VertexIx, usize> {
        let mut p = IxVec::filled(self.nodes.len(), 0);
        for layer in &self.layers {
            for (i, &v) in layer.iter().enumerate() {
                p[v] = i;
            }
        }
        p
    }
    pub fn semantic_positions(&self) -> IxVec<VertexIx, Option<usize>> {
        let mut positions = IxVec::filled(self.nodes.len(), None);
        for layer in &self.layers {
            for (position, &node) in layer
                .iter()
                .filter(|&&v| self.nodes[v].original.is_some_and(|i| i < self.semantic_count))
                .enumerate()
            {
                positions[node] = Some(position);
            }
        }
        positions
    }
    pub fn declaration_positions(&self) -> IxVec<VertexIx, Option<usize>> {
        let mut positions = IxVec::filled(self.nodes.len(), None);
        for li in self.layers.indices() {
            self.declare_layer(li, &mut positions);
        }
        positions
    }
    /// `declaration_positions` of layer `li`'s vertices.
    fn declare_layer(&self, li: LayerIx, positions: &mut IxVec<VertexIx, Option<usize>>) {
        let mut semantic: Vec<_> = self.layers[li]
            .iter()
            .copied()
            .filter(|&v| self.nodes[v].original.is_some_and(|i| i < self.semantic_count))
            .collect();
        semantic.sort_by_key(|&v| self.nodes[v].original);
        for (position, node) in semantic.into_iter().enumerate() {
            positions[node] = Some(position);
        }
    }
    pub fn declaration_displacement(&self) -> usize {
        self.semantic_positions()
            .iter()
            .zip(self.declaration_positions())
            .filter_map(|(a, b)| a.zip(b).map(|(a, b)| a.abs_diff(b)))
            .sum()
    }
}

#[cfg(test)]
mod tests;

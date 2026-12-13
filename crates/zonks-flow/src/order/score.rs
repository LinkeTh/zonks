//! The ordering scorer: window crossings, cluster-side detours and hard precedences.
use super::*;
mod intervals;
use intervals::{Coverage, Interval};
mod sides;
use sides::{ClusterSide, cluster_sides, side_crossings};

/// Scoring structure for one ordering request. A swap inside a layer only
/// changes the crossings of the windows its links span and that layer's
/// precedence term, so sweeps evaluate exactly those parts.
pub(super) struct Scorer {
    /// Links running directly between the two layers of each window.
    adjacent: Vec<Vec<usize>>,
    /// The same links' pieces in each window.
    pieces: Vec<Vec<Piece>>,
    /// Multi-window links, each stored once in an interval index.
    intervals: Vec<Interval>,
    /// Each window's covering intervals, or slice of candidates.
    coverage: Coverage,
    /// Occupied ranks for interpolating intervals, empty without intervals.
    ranks: Vec<i64>,
    /// Windows whose crossings depend on a layer's order (window `w` lies
    /// between layers `w` and `w + 1`).
    pub(super) affected: IxVec<LayerIx, std::ops::Range<usize>>,
    /// Where each link's piece is stored (`reshift_links`).
    stored: Vec<Stored>,
    /// Hard precedence pairs within each layer.
    pub(super) precedence: IxVec<LayerIx, Vec<(VertexIx, VertexIx)>>,
    pub(super) incoming: IxVec<VertexIx, Vec<usize>>,
    pub(super) outgoing: IxVec<VertexIx, Vec<usize>>,
    /// Each vertex's links to the next layer (`outgoing` whose targets have
    /// that layer's rank), then those from the previous layer (`incoming`
    /// whose sources have its rank), each in their list's order: vertex
    /// `v`'s lie at `steps[step_at[v].0..step_at[v].1]` and
    /// `steps[step_at[v].1..step_at[v].2]` (`reduce::port_ranks`).
    steps: Vec<usize>,
    step_at: IxVec<VertexIx, (u32, u32, u32)>,
    /// Number of vertices in each vertex's layer.
    width: IxVec<VertexIx, usize>,
    /// Every layer's coordinates by position, layer after layer.
    grid: Vec<f64>,
    /// Each semantic vertex's place among its layer's semantic vertices in
    /// declaration order (`Layered::declaration_positions`).
    declared: IxVec<VertexIx, Option<u32>>,
    /// Windows holding only links between their two layers and no cluster
    /// sides, both layers narrower than `UNIT_WIDTH`: their counts are
    /// integer inversions (`count_unit`).
    unit: Vec<bool>,
    /// Each window's clusters present on both of its layers: their side
    /// vertices `[start above, start below, end above, end below]` and the
    /// indices (into `adjacent`) of the links whose edges neither enter nor
    /// leave them, the only ones that detour around a side.
    sides: Vec<Vec<ClusterSide>>,
    /// Edges with exactly one end (a semantic vertex) inside a cluster: the
    /// only links that may cross its sides.
    pub(super) entering: std::collections::BTreeSet<(EdgeId, ClusterIx)>,
}
/// Where a link's piece lives in a `Scorer`: none (a link within one
/// layer, or upward), a window's `pieces`, or `intervals`.
#[derive(Clone, Copy)]
enum Stored {
    None,
    Adjacent(u32, u32),
    Interval(usize),
}
/// No vertex (an unpaired border's missing end).
const NO_VERTEX: VertexIx = VertexIx::new(usize::MAX);
impl Scorer {
    /// The scorer of `g`'s layers, or an internal error when a layer holds
    /// one of a cluster's borders without the other.
    pub(super) fn new(g: &Layered) -> Result<Self, LayoutError> {
        let n = g.nodes.len();
        // Each vertex's layer number (window arithmetic: window `w` lies
        // between layers `w` and `w + 1`).
        let mut layer_of = IxVec::filled(n, usize::MAX);
        for (li, layer) in g.layers.iter_enumerated() {
            for &v in layer {
                layer_of[v] = li.index();
            }
        }
        let width = g.widths();
        let windows = g.layers.len().saturating_sub(1);
        let mut adjacent = vec![Vec::new(); windows];
        let mut long = Vec::new();
        let mut affected: IxVec<LayerIx, std::ops::Range<usize>> = IxVec::filled(g.layers.len(), 0..0);
        let mut incoming = IxVec::filled(n, Vec::new());
        let mut outgoing = IxVec::filled(n, Vec::new());
        for (i, link) in g.links.iter().enumerate() {
            incoming[link.target].push(i);
            outgoing[link.source].push(i);
            let (a, b) = (layer_of[link.source], layer_of[link.target]);
            if a >= b {
                continue;
            }
            if b == a + 1 {
                adjacent[a].push(i);
            } else {
                long.push((a, b, i));
            }
            for l in [a, b] {
                let r = &mut affected[LayerIx::new(l)];
                *r = if r.start == r.end { a..b } else { r.start.min(a)..r.end.max(b) };
            }
        }
        // A layer's rank is its first vertex's (`reduce::port_ranks`).
        let layer_rank = |l: usize| g.layers.get(LayerIx::new(l)).and_then(|layer| layer.first()).map(|&v| g.nodes[v].rank);
        let mut steps = Vec::new();
        let mut step_at = IxVec::filled(n, (0, 0, 0));
        for v in g.nodes.indices() {
            let l = layer_of[v];
            let start = steps.len() as u32;
            if l != usize::MAX {
                let next = layer_rank(l + 1);
                steps.extend(outgoing[v].iter().copied().filter(|&i| Some(g.nodes[g.links[i].target].rank) == next));
            }
            let mid = steps.len() as u32;
            if let Some(previous) = l.checked_sub(1).filter(|_| l != usize::MAX).and_then(layer_rank) {
                steps.extend(incoming[v].iter().copied().filter(|&i| g.nodes[g.links[i].source].rank == previous));
            }
            step_at[v] = (start, mid, steps.len() as u32);
        }
        let mut entering = std::collections::BTreeSet::new();
        let mut sides = Vec::new();
        if !g.clusters.is_empty() {
            // A border vertex's position changes the detours of the windows on
            // both sides of its layer.
            for (li, layer) in g.layers.iter_enumerated() {
                if windows == 0 || !layer.iter().any(|&v| g.border[v].is_some()) {
                    continue;
                }
                let li = li.index();
                let span = li.saturating_sub(1)..(li + 1).min(windows);
                let r = &mut affected[LayerIx::new(li)];
                *r = if r.start == r.end {
                    span
                } else {
                    r.start.min(span.start)..r.end.max(span.end)
                };
            }
            sides.resize_with(windows, Vec::new);
            cluster_sides(g, &adjacent, &mut sides, &mut entering)?;
        }
        let mut precedence = IxVec::filled(g.layers.len(), Vec::new());
        for &(a, b) in &g.precedence {
            if layer_of[a] == layer_of[b] && layer_of[a] != usize::MAX {
                precedence[LayerIx::new(layer_of[a])].push((a, b));
            }
        }
        // Each layer's normalized coordinates (`coordinate`) by position.
        let mut grid = Vec::new();
        let mut row = IxVec::filled(n, 0u32);
        for layer in &g.layers {
            for &v in layer {
                row[v] = grid.len() as u32;
            }
            let len = layer.len() as f64;
            grid.extend((0..layer.len()).map(|i| (i as f64 + 0.5) / len));
        }
        let piece = |i: usize| {
            let a = &g.links[i];
            let length = (g.nodes[a.target].rank - g.nodes[a.source].rank) as f64;
            Piece {
                source: a.source,
                target: a.target,
                length,
                rows: (row[a.source], row[a.target]),
                shift: (port_shift(a.source_port, width[a.source]), port_shift(a.target_port, width[a.target])),
            }
        };
        let pieces = adjacent.iter().map(|list| list.iter().map(|&i| piece(i)).collect()).collect();
        let ranks = if long.is_empty() {
            Vec::new()
        } else {
            g.layers.iter().map(|layer| g.nodes[layer[0]].rank).collect()
        };
        long.sort_unstable_by_key(|&(start, end, _)| (start, end));
        let mut intervals: Vec<_> = long
            .into_iter()
            .map(|(start, end, link)| {
                let a = &g.links[link];
                Interval::new(start, end, link, a.edge, g.nodes[a.source].rank, piece(link))
            })
            .collect();
        let coverage = Coverage::new(&mut intervals, windows);
        let mut stored = vec![Stored::None; g.links.len()];
        for (w, list) in adjacent.iter().enumerate() {
            for (k, &i) in list.iter().enumerate() {
                stored[i] = Stored::Adjacent(w as u32, k as u32);
            }
        }
        for (k, link) in intervals.iter().enumerate() {
            stored[link.link] = Stored::Interval(k);
        }
        let mut positions = IxVec::filled(n, None);
        for li in g.layers.indices() {
            g.declare_layer(li, &mut positions);
        }
        let declared = positions.into_iter().map(|p| p.map(|p| p as u32)).collect();
        // A link at a port does not end at its vertex's position: such a
        // window counts in general (`count_general`).
        let ported = |l: usize| g.links[l].source_port.is_some() || g.links[l].target_port.is_some();
        let unit = (0..windows)
            .map(|w| {
                coverage.is_empty(w)
                    && sides.get(w).is_none_or(Vec::is_empty)
                    && adjacent[w].iter().all(|&l| !ported(l))
                    && [w, w + 1].iter().all(|&l| g.layers[LayerIx::new(l)].len() < UNIT_WIDTH)
            })
            .collect();
        Ok(Self {
            stored,
            unit,
            grid,
            declared,
            adjacent,
            intervals,
            coverage,
            ranks,
            pieces,
            affected,
            precedence,
            incoming,
            outgoing,
            steps,
            step_at,
            width,
            sides,
            entering,
        })
    }
    /// Vertex `v`'s links to the next layer (`downward`) or from the
    /// previous one.
    pub(super) fn steps(&self, v: VertexIx, downward: bool) -> &[usize] {
        let (start, mid, end) = self.step_at[v];
        let range = if downward { start..mid } else { mid..end };
        &self.steps[range.start as usize..range.end as usize]
    }
    fn sides(&self, w: usize) -> &[ClusterSide] {
        self.sides.get(w).map_or(&[], Vec::as_slice)
    }
    pub(super) fn windows(&self) -> usize {
        self.pieces.len()
    }
    /// Whether layer `li`'s order keeps its hard precedences and (with
    /// clusters) its clusters contiguous.
    fn feasible(&self, g: &Layered, pos: &IxVec<VertexIx, usize>, li: LayerIx) -> bool {
        !self.precedence[li].iter().any(|&(a, b)| pos[a] >= pos[b]) && (g.clusters.is_empty() || g.contiguous(&g.layers[li]))
    }
    /// A vertex's place among its layer's declared vertices in declaration
    /// order, if it is one.
    pub(super) fn declared(&self, v: VertexIx) -> Option<usize> {
        self.declared[v].map(|d| d as usize)
    }
    /// Position within the layer, normalized to (0, 1) so that layers of
    /// different widths are comparable.
    pub(super) fn coordinate(&self, pos: &IxVec<VertexIx, usize>, v: VertexIx) -> f64 {
        (pos[v] as f64 + 0.5) / self.width[v] as f64
    }
    /// Link `l`'s source (or target) end's coordinate: its vertex's, moved
    /// to its port's place in a closed child's slot (`port_shift`).
    pub(super) fn end_coordinate(&self, g: &Layered, pos: &IxVec<VertexIx, usize>, l: usize, source: bool) -> f64 {
        let link = &g.links[l];
        let (v, port) = if source {
            (link.source, link.source_port)
        } else {
            (link.target, link.target_port)
        };
        shifted(self.coordinate(pos, v), port_shift(port, self.width[v]))
    }
    /// The pieces' port shifts again from `g`'s links (the hierarchy sweep
    /// moves a closed child's ports): only their places, not which links
    /// have ports, may have changed.
    pub(super) fn reshift(&mut self, g: &Layered) {
        let shift = |i: usize| {
            let a = &g.links[i];
            (
                port_shift(a.source_port, self.width[a.source]),
                port_shift(a.target_port, self.width[a.target]),
            )
        };
        for (links, pieces) in self.adjacent.iter().zip(&mut self.pieces) {
            for (&i, piece) in links.iter().zip(pieces) {
                piece.shift = shift(i);
            }
        }
        for link in &mut self.intervals {
            link.piece.shift = shift(link.link);
        }
    }
    /// `reshift` of `links` only: the links whose ports moved.
    pub(super) fn reshift_links(&mut self, g: &Layered, links: &[usize]) {
        for &i in links {
            let a = &g.links[i];
            let shift = (
                port_shift(a.source_port, self.width[a.source]),
                port_shift(a.target_port, self.width[a.target]),
            );
            match self.stored[i] {
                Stored::None => {}
                Stored::Adjacent(w, k) => self.pieces[w as usize][k as usize].shift = shift,
                Stored::Interval(k) => self.intervals[k].piece.shift = shift,
            }
        }
    }
    /// Crossings between layers `w` and `w + 1`, interpolating long links.
    pub(super) fn window(&self, pos: &IxVec<VertexIx, usize>, w: usize) -> usize {
        SCRATCH.with_borrow_mut(|scratch| {
            let (crossings, detours) = self.count_window(pos, w, scratch);
            crossings + detours
        })
    }
    /// A link's segment between rank offsets `below` and `above` from
    /// its source. Keep the interpolation in the order used for scoring.
    #[inline]
    fn piece_at(&self, piece: &Piece, pos: &IxVec<VertexIx, usize>, below: f64, above: f64) -> (f64, f64) {
        let x = shifted(self.grid[piece.rows.0 as usize + pos[piece.source]], piece.shift.0);
        let y = shifted(self.grid[piece.rows.1 as usize + pos[piece.target]], piece.shift.1);
        let dx = y - x;
        if piece.length == 1.0 {
            return (x, x + dx);
        }
        (x + dx * below / piece.length, x + dx * above / piece.length)
    }
    /// `count_window` of a `unit` window, exactly: every piece runs from
    /// its source's coordinate in the upper layer to (up to rounding) its
    /// target's in the lower one, and coordinates of one layer lie further
    /// than `EPSILON` apart (`UNIT_WIDTH`), so the float count's groups are
    /// the target positions and its sort order the positions' (equal pieces
    /// aside): the crossings are the pairs whose positions invert.
    fn count_unit(&self, pos: &IxVec<VertexIx, usize>, w: usize, scratch: &mut WindowScratch) -> usize {
        debug_assert!(self.unit[w], "a unit window");
        let WindowScratch {
            unit_bit,
            pairs,
            starts,
            targets_by_source,
            ..
        } = scratch;
        pairs.clear();
        pairs.extend((self.pieces[w].iter()).map(|p| (pos[p.source] as u32, pos[p.target] as u32)));
        tally(|c| {
            c.count_unit += 1;
            c.sort_unit_pairs.0 += 1;
            c.sort_unit_pairs.1 += pairs.len() as u64;
        });
        if pairs.len() <= SMALL_UNIT {
            return opposed(pairs);
        }
        // All pieces run from layer `w` to layer `w + 1`.
        let upper = self.width[self.pieces[w][0].source];
        let lower = self.width[self.pieces[w][0].target];
        grouped_inversions(unit_bit, starts, targets_by_source, pairs, upper, lower)
    }
    fn count_window(&self, pos: &IxVec<VertexIx, usize>, w: usize, scratch: &mut WindowScratch) -> (usize, usize) {
        if self.unit[w] {
            let counted = self.count_unit(pos, w, scratch);
            debug_assert_eq!((counted, 0), self.count_general(pos, w, scratch), "unit count");
            return (counted, 0);
        }
        self.count_general(pos, w, scratch)
    }
    /// `count_window` of any window: the segments sorted by their ends,
    /// ends grouped within `EPSILON`, inversions counted.
    fn count_general(&self, pos: &IxVec<VertexIx, usize>, w: usize, scratch: &mut WindowScratch) -> (usize, usize) {
        let WindowScratch {
            borders,
            targets,
            bit,
            group,
            keys,
            keyed_ends,
            ..
        } = scratch;
        keys.clear();
        for piece in &self.pieces[w] {
            let (a, b) = self.piece_at(piece, pos, 0.0, piece.length);
            keys.push((order_key(a), order_key(b)));
        }
        // A link that passes a cluster's side must detour around the box
        // unless its edge enters or leaves that cluster. Evaluate the four
        // border positions just once for the window.
        borders.clear();
        let mut detours = 0;
        for side in self.sides(w) {
            let coords = side.coordinates(self, pos);
            borders.push((side.cluster, coords));
            for &k in &side.passing {
                let (a, b) = keys[k];
                detours += side_crossings((from_order_key(a), from_order_key(b)), coords);
            }
        }
        if !self.intervals.is_empty() {
            let (low, high) = (self.ranks[w], self.ranks[w + 1]);
            let interpolate = |link: &Interval| self.piece_at(&link.piece, pos, (low - link.rank) as f64, (high - link.rank) as f64);
            if borders.is_empty() {
                self.coverage.visit(&self.intervals, w, &mut |link| {
                    let (a, b) = interpolate(link);
                    keys.push((order_key(a), order_key(b)));
                });
            } else {
                self.coverage.visit(&self.intervals, w, &mut |link| {
                    let (a, b) = interpolate(link);
                    keys.push((order_key(a), order_key(b)));
                    for &(cluster, coords) in borders.iter() {
                        if !self.entering.contains(&(link.edge, cluster)) {
                            detours += side_crossings((a, b), coords);
                        }
                    }
                });
            }
        }
        // Segments and ends sort as integers in total_cmp order. Equal keys
        // are bitwise equal values, so an unstable sort counts the same.
        tally(|c| {
            c.count_general += 1;
            bucket(&mut c.count_general_pieces, keys.len());
            c.sort_count_keys.0 += 1;
            c.sort_count_keys.1 += keys.len() as u64;
        });
        keys.sort_unstable();
        // In upper-end order, nondecreasing lower ends have no inversions.
        if keys.windows(2).all(|p| p[0].1 <= p[1].1) {
            return (0, detours);
        }
        tally(|c| {
            c.sort_count_keys.0 += 1;
            c.sort_count_keys.1 += keys.len() as u64;
        });
        keyed_ends.clear();
        keyed_ends.extend(keys.iter().enumerate().map(|(k, p)| (p.1, k)));
        keyed_ends.sort_unstable_by_key(|&(end, _)| end);
        targets.clear();
        // Walk the lower ends in order, grouping them within EPSILON of
        // the first in each group. A crossing has its upper ends reversed.
        let small = keys.len() <= u64::BITS as usize;
        if !small {
            group.clear();
            group.resize(keys.len(), 0);
        }
        let mut earlier = 0u64;
        let mut through = 0u64;
        let mut total = 0;
        let mut at = 0;
        for &(key, k) in keyed_ends.iter() {
            let end = from_order_key(key);
            if targets.last().is_none_or(|t| (end - *t).abs() >= EPSILON) {
                targets.push(end);
            }
            let start = at;
            while at < targets.len() && targets[at] < end - EPSILON {
                at += 1;
            }
            if small {
                // Bit k is the segment at position k in the upper order.
                // Equal lower ends cannot cross, so publish the group's
                // bits together when the next group starts.
                if at != start {
                    earlier = through;
                }
                total += (earlier >> k).count_ones() as usize;
                through |= 1u64 << k;
            } else {
                group[k] = at;
            }
        }
        if small {
            return (total, detours);
        }
        (inversions(bit, targets.len(), group.iter().copied()), detours)
    }
    /// One layer's term: infinity when its order violates a hard
    /// precedence or splits a cluster (`feasible`), else nothing.
    pub(super) fn layer(&self, g: &Layered, pos: &IxVec<VertexIx, usize>, li: LayerIx) -> f64 {
        if self.feasible(g, pos, li) { 0.0 } else { f64::INFINITY }
    }
    #[cfg(test)]
    pub(super) fn stored_pieces(&self) -> usize {
        self.pieces.iter().map(Vec::len).sum::<usize>() + self.intervals.len()
    }
    #[cfg(test)]
    pub(super) fn total(&self, g: &Layered, pos: &IxVec<VertexIx, usize>) -> f64 {
        let crossings: usize = (0..self.pieces.len()).map(|w| self.window(pos, w)).sum();
        crossings as f64 + g.layers.indices().map(|li| self.layer(g, pos, li)).sum::<f64>()
    }
}
/// The pairs of `pairs` whose sources and targets lie in opposite orders,
/// counted pair by pair: the inversions of their targets sorted by
/// (source, target), where equal sources sort by target and equal targets
/// never count.
fn opposed(pairs: &[(u32, u32)]) -> usize {
    let mut total = 0;
    for (i, &(s, t)) in pairs.iter().enumerate() {
        // Positions in a unit window stay below `UNIT_WIDTH`: no overflow.
        let (s, t) = (i64::from(s), i64::from(t));
        total += (pairs[i + 1..].iter())
            .filter(|&&(u, v)| (s - i64::from(u)) * (t - i64::from(v)) < 0)
            .count();
    }
    total
}
/// The pairs of `pairs` whose sources and targets lie in opposite orders
/// (sources below `upper`, targets below `lower`), as `opposed` counts
/// them: the pieces bucketed by source (a counting sort), and for each
/// source, before its own pieces enter the Fenwick tree `bit`, the pieces
/// of smaller sources with larger targets counted. This is the inversion
/// count of the targets sorted by (source, target) without the sort.
fn grouped_inversions(
    bit: &mut Vec<u32>,
    starts: &mut Vec<u32>,
    by_source: &mut Vec<u32>,
    pairs: &[(u32, u32)],
    upper: usize,
    lower: usize,
) -> usize {
    starts.clear();
    starts.resize(upper + 1, 0);
    for &(s, _) in pairs {
        starts[s as usize + 1] += 1;
    }
    for i in 1..starts.len() {
        starts[i] += starts[i - 1];
    }
    by_source.clear();
    by_source.resize(pairs.len(), 0);
    // `starts[s]` advances to the end of bucket `s`; bucket `s` then spans
    // `starts[s - 1]..starts[s]` (from 0 for the first).
    for &(s, t) in pairs {
        let at = &mut starts[s as usize];
        by_source[*at as usize] = t;
        *at += 1;
    }
    bit.clear();
    bit.resize(lower + 1, 0);
    let mut total = 0usize;
    let mut seen = 0usize;
    let mut begin = 0usize;
    for &end in &starts[..upper] {
        let end = end as usize;
        if end == begin {
            continue;
        }
        let group = &by_source[begin..end];
        for &t in group {
            let mut prefix = 0usize;
            let mut i = t as usize + 1;
            while i > 0 {
                prefix += bit[i] as usize;
                i &= i - 1;
            }
            total += seen - prefix;
        }
        for &t in group {
            let mut i = t as usize + 1;
            while i < bit.len() {
                bit[i] += 1;
                i += i & (!i + 1);
            }
        }
        seen += group.len();
        begin = end;
    }
    total
}
/// The inversions of `targets` (each below `bound`): pairs whose later
/// element is smaller, counted with the Fenwick tree `bit`.
fn inversions(bit: &mut Vec<usize>, bound: usize, targets: impl Iterator<Item = usize>) -> usize {
    bit.clear();
    bit.resize(bound + 1, 0);
    let mut total = 0;
    for (seen, target) in targets.enumerate() {
        let mut prefix = 0;
        let mut i = target + 1;
        while i > 0 {
            prefix += bit[i];
            i &= i - 1;
        }
        total += seen - prefix;
        let mut i = target + 1;
        while i < bit.len() {
            bit[i] += 1;
            i += i & (!i + 1);
        }
    }
    total
}
/// A scoring link's endpoint vertices, normalized coordinate rows, port
/// shifts and rank length. Its window supplies the rank offsets to interpolate.
struct Piece {
    source: VertexIx,
    target: VertexIx,
    length: f64,
    /// Its ends' layers' places in `Scorer::grid`.
    rows: (u32, u32),
    /// Its ends' offsets from their vertices' coordinates: a port's place
    /// in its group's slot (`port_shift`), 0 elsewhere.
    shift: (f64, f64),
}
/// The share of a vertex's slot in its layer (one position) that the
/// ports along a closed group's side spread over.
pub(crate) const PORT_SPREAD: f64 = 0.8;
/// A link end's offset from its vertex's normalized coordinate in a layer
/// of `width` vertices: a port at `port` (a fraction of the group's
/// extent) lies that far along the group's slot, which spans one position.
pub(crate) fn port_shift(port: Option<f64>, width: usize) -> f64 {
    port.map_or(0.0, |p| (p.clamp(0.0, 1.0) - 0.5) * PORT_SPREAD / width as f64)
}
/// `x` moved by `shift`, exactly `x` without one (adding zero would turn a
/// -0.0 into 0.0).
fn shifted(x: f64, shift: f64) -> f64 {
    if shift == 0.0 { x } else { x + shift }
}
thread_local! {
    static SCRATCH: std::cell::RefCell<WindowScratch> = Default::default();
}
/// Reused buffers of `Scorer::window`.
#[derive(Default)]
pub(super) struct WindowScratch {
    borders: Vec<(ClusterIx, [f64; 4])>,
    targets: Vec<f64>,
    bit: Vec<usize>,
    /// `count_window`: each segment's lower end group for large windows.
    group: Vec<usize>,
    /// `count_window`: the segments' and ends' sort keys (`order_key`).
    keys: Vec<(i64, i64)>,
    keyed_ends: Vec<(i64, usize)>,
    /// `count_unit`: the pieces' (source, target) positions.
    pairs: Vec<(u32, u32)>,
    /// `grouped_inversions`: the Fenwick tree, each source's bucket end and
    /// the targets bucketed by source.
    unit_bit: Vec<u32>,
    starts: Vec<u32>,
    targets_by_source: Vec<u32>,
}
/// Unit windows of at most this many pieces count their crossings pair by
/// pair (`opposed`), cheaper than sorting at that size.
const SMALL_UNIT: usize = 64;
/// Layers narrower than this have coordinates (`Scorer::coordinate`) more
/// than `EPSILON` apart (`Scorer::count_unit`).
const UNIT_WIDTH: usize = 1 << 20;
/// An integer ordered as `f64::total_cmp` orders `x` (its own transform).
pub(super) fn order_key(x: f64) -> i64 {
    let bits = x.to_bits() as i64;
    bits ^ ((((bits >> 63) as u64) >> 1) as i64)
}
/// The value of an `order_key` (the transform is its own inverse).
fn from_order_key(key: i64) -> f64 {
    f64::from_bits((key ^ ((((key >> 63) as u64) >> 1) as i64)) as u64)
}
#[cfg(test)]
#[test]
fn opposed_pairs_are_the_sorted_inversions() {
    let mut seed = 7u64;
    let mut next = |m: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % m) as u32
    };
    let mut bit = vec![];
    for len in 0..80 {
        let mut pairs: Vec<(u32, u32)> = (0..len).map(|_| (next(12), next(12))).collect();
        let direct = opposed(&pairs);
        let (mut bit32, mut starts, mut by_source) = (vec![], vec![], vec![]);
        assert_eq!(
            direct,
            grouped_inversions(&mut bit32, &mut starts, &mut by_source, &pairs, 12, 12),
            "{len}"
        );
        pairs.sort_unstable();
        let below = pairs.iter().map(|&(_, t)| t as usize + 1).max().unwrap_or(0);
        assert_eq!(direct, inversions(&mut bit, below, pairs.iter().map(|&(_, t)| t as usize)), "{len}");
    }
}
#[cfg(test)]
#[test]
fn order_keys_sort_as_total_cmp_and_round_trip() {
    let values = [
        f64::NEG_INFINITY,
        -1e300,
        -1.5,
        -f64::MIN_POSITIVE,
        -0.0,
        0.0,
        f64::MIN_POSITIVE,
        0.1 + 0.2,
        0.3,
        2.0,
        f64::INFINITY,
        f64::NAN,
        -f64::NAN,
    ];
    for a in values {
        assert_eq!(from_order_key(order_key(a)).to_bits(), a.to_bits());
        for b in values {
            assert_eq!(order_key(a).cmp(&order_key(b)), a.total_cmp(&b), "{a} {b}");
        }
    }
}

/// The ordering scorer's crossings and cluster-side detours over `g`'s
/// current orders (crossing attribution; the crossings screen solves:
/// `ScopeGeometry::order_crossings`).
pub(crate) fn scored(g: &Layered) -> Result<(usize, usize), LayoutError> {
    Ok(Scorer::new(g)?.scored(g))
}
impl Scorer {
    /// `scored` with this scorer of `g`'s layers' members.
    pub(super) fn scored(&self, g: &Layered) -> (usize, usize) {
        let pos = g.positions();
        let windows = g.layers.len().saturating_sub(1);
        SCRATCH.with_borrow_mut(|scratch| {
            (0..windows)
                .map(|w| self.count_window(&pos, w, scratch))
                .fold((0, 0), |(a, b), (crossings, detours)| (a + crossings, b + detours))
        })
    }
}

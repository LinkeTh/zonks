//! Four size/port-aware Brandes–Köpf alignment candidates.
//!
//! Compaction solves all block separation inequalities together. This avoids the
//! original class-shift bookkeeping (and both errors in its 2020 erratum): offsets
//! are applied once and constraints across *all* alignment classes participate.
use crate::ix::{IxVec, LayerIx, VertexIx};
use crate::{geometry::*, model::*, order::*};
use std::collections::BTreeSet;

mod blocks;

use blocks::Blocks;

/// `None` when the forced cluster border blocks cannot be separated, which
/// happens only if sibling clusters disagree in order between layers.
/// The four alignment variants (down/up × left/right); with `only`, just
/// that variant is computed and the others are left empty.
#[cfg(test)]
pub(crate) fn candidates(g: &Layered, gap: f64, only: Option<usize>) -> Option<Vec<IxVec<VertexIx, f64>>> {
    Some(passes(g, gap, only)?.into_iter().map(|(x, _)| x).collect())
}
/// Alignment variant `k` with its merge decisions (for `recompact`).
pub(crate) fn alignment(g: &Layered, gap: f64, k: usize) -> Option<(IxVec<VertexIx, f64>, Merges)> {
    passes(g, gap, Some(k)).map(|mut list| list.swap_remove(k))
}
/// The variant of the four (of `parity` only, where given) whose links run
/// straight most often (each bent link costs its connector two bends), the
/// first on ties, with its index and merge decisions: what routing a second
/// alignment found before, chosen from coordinates alone.
pub(crate) fn straightest(g: &Layered, gap: f64, parity: Option<usize>) -> Option<(usize, IxVec<VertexIx, f64>, Merges)> {
    let bent = |x: &IxVec<VertexIx, f64>| {
        (g.links.iter())
            .filter(|e| (x[e.source] + e.source_offset - x[e.target] - e.target_offset).abs() > EPSILON)
            .count()
    };
    let all = passes(g, gap, None)?;
    let best = (0..all.len())
        .filter(|k| parity.is_none_or(|p| k % 2 == p))
        .min_by_key(|&k| bent(&all[k].0))?;
    let (x, merges) = all.into_iter().nth(best)?;
    Some((best, x, merges))
}
/// An alignment pass's merge decisions: the blocks and shifts it ended
/// with, and whether it refused every merge it refused clearly (locally,
/// by a constraint inside the merged block or a path longer than the
/// merge allows by more than any tolerance), not by a full compaction.
#[derive(Clone, Debug, Default)]
pub(crate) struct Merges {
    root: IxVec<VertexIx, VertexIx>,
    shift: IxVec<VertexIx, f64>,
    clear: bool,
}
/// Variant `k` of `alignment` after separations were added to `g` (nothing
/// else changed), without repeating its merge decisions, or `None` when
/// they may not hold. A pass with the added separations would decide every
/// merge alike: a merge it accepted before stays feasible when its final
/// blocks still compact with every separation between blocks satisfied
/// exactly (then so do the blocks of every step before), and a merge it
/// refused clearly stays refused (more separations only lengthen paths).
pub(crate) fn recompact(g: &Layered, gap: f64, k: usize, merges: &Merges) -> Option<IxVec<VertexIx, f64>> {
    if !merges.clear || g.nodes.is_empty() {
        return None;
    }
    let right = k % 2 == 1;
    let (root, shift) = (&merges.root, &merges.shift);
    let x = compact_blocks(g, root, shift, gap, right)?;
    let exact = separations(g, gap, right).into_iter().all(|(a, b, base)| {
        let w = base + shift[a] - shift[b];
        root[a] == root[b] || x[root[b]] >= x[root[a]] + w
    });
    exact.then(|| finish(g, root, shift, &x, gap, right))
}
/// Every pass of `candidates` with its merge decisions.
fn passes(g: &Layered, gap: f64, only: Option<usize>) -> Option<Vec<(IxVec<VertexIx, f64>, Merges)>> {
    let n = g.nodes.len();
    if n == 0 {
        return Some(vec![Default::default(); 4]);
    }
    let mut result = Vec::new();
    let positions = g.positions();
    // Long links join non-adjacent layers: order and conflicts are judged on
    // normalized layer coordinates, interpolated along links where needed.
    let width = g.widths();
    let coordinate = |v: VertexIx| (positions[v] as f64 + 0.5) / width[v] as f64;
    let along = |e: &Link, rank: i64| {
        let (rs, rt) = (g.nodes[e.source].rank, g.nodes[e.target].rank);
        let (a, b) = (coordinate(e.source), coordinate(e.target));
        if rt == rs {
            a
        } else {
            a + (b - a) * (rank - rs) as f64 / (rt - rs) as f64
        }
    };
    let inner = |e: &Link| g.nodes[e.source].original.is_none() && g.nodes[e.target].original.is_none();
    let inner_links: Vec<&Link> = g.links.iter().filter(|e| inner(e)).collect();
    // Each vertex's neighbours across its incoming and outgoing links.
    let mut upper: IxVec<VertexIx, Vec<(VertexIx, f64)>> = IxVec::filled(n, Vec::new());
    let mut lower: IxVec<VertexIx, Vec<(VertexIx, f64)>> = IxVec::filled(n, Vec::new());
    for e in &g.links {
        upper[e.target].push((e.source, e.source_offset - e.target_offset));
        lower[e.source].push((e.target, e.target_offset - e.source_offset));
    }
    for (k, (down, right)) in [(true, false), (true, true), (false, false), (false, true)].into_iter().enumerate() {
        {
            if only.is_some_and(|o| o != k) {
                result.push(Default::default());
                continue;
            }
            let sign = if right { -1.0 } else { 1.0 };
            // A cluster's start borders form one block, as do its end
            // borders: its box is a rectangle across all its layers.
            let (mut root, mut shift) = border_blocks(g, sign);
            let mut blocks = Blocks::new(g, &root, &shift, gap, right);
            let mut used = BTreeSet::new();
            // Inner links the conflict checks visited, charged per vertex.
            let checked = std::cell::Cell::new(0u64);
            let layer_order: Vec<_> = if down {
                g.layers.indices().collect()
            } else {
                g.layers.indices().rev().collect()
            };
            for li in layer_order {
                let mut last = None;
                let mut layer = g.layers[li].clone();
                if right {
                    layer.reverse();
                }
                for v in layer {
                    let mut neighbors = if down { upper[v].clone() } else { lower[v].clone() };
                    neighbors.sort_by(|(a, _), (b, _)| coordinate(*a).total_cmp(&coordinate(*b)));
                    if right {
                        neighbors.reverse();
                    }
                    if neighbors.is_empty() {
                        continue;
                    }
                    // The neighbours, the inner links the conflict checks
                    // visited and the merges' work since the last vertex; a
                    // spent budget ends the pass (the layout fails on the
                    // meter).
                    let units = crate::meter::count_units([neighbors.len()])
                        .saturating_add(checked.take() / crate::meter::CHECKS_PER_UNIT)
                        .saturating_add(blocks.take_work() / crate::meter::BLOCK_WORK_PER_UNIT);
                    crate::meter::charge(units, crate::meter::Stage::Placement).ok()?;
                    let mids = [(neighbors.len() - 1) / 2, neighbors.len() / 2];
                    for mid in mids {
                        let (w, delta) = neighbors[mid];
                        let p = coordinate(w);
                        if last.is_some_and(|old: f64| if right { p >= old } else { p <= old }) || used.contains(&w) || root[v] == root[w] {
                            continue;
                        }
                        // An inner long-edge segment wins a type-1 conflict:
                        // a non-inner alignment may not cross one.
                        let (upper, lower) = if down { (w, v) } else { (v, w) };
                        let (top, bottom) = (g.nodes[upper].rank, g.nodes[lower].rank);
                        let candidate_inner = g.nodes[upper].original.is_none() && g.nodes[lower].original.is_none();
                        let conflict = !candidate_inner
                            && inner_links.iter().any(|e| {
                                checked.set(checked.get() + 1);
                                g.nodes[e.source].rank <= top
                                    && g.nodes[e.target].rank >= bottom
                                    && (along(e, top) - coordinate(upper)) * (along(e, bottom) - coordinate(lower)) < 0.0
                            });
                        if conflict {
                            continue;
                        }
                        let from = root[v];
                        let to = root[w];
                        let offset = shift[w] + sign * delta - shift[v];
                        if blocks.merge(&mut root, &mut shift, from, to, offset) {
                            used.insert(w);
                            last = Some(p);
                            break;
                        }
                    }
                }
            }
            crate::meter::charge(
                (checked.take() / crate::meter::CHECKS_PER_UNIT).saturating_add(blocks.take_work() / crate::meter::BLOCK_WORK_PER_UNIT),
                crate::meter::Stage::Placement,
            )
            .ok()?;
            let x = compact_blocks(g, &root, &shift, gap, right)?;
            let x = finish(g, &root, &shift, &x, gap, right);
            let clear = blocks.clear;
            result.push((x, Merges { root, shift, clear }));
        }
    }
    Some(result)
}
/// The border blocks: a cluster's start borders form one block, as do its
/// end borders. Neighbouring lanes share their border: a lane's start
/// borders join the previous lane's end block, offset by the two borders'
/// half sizes (no gap between them), so lanes touch in every candidate.
fn border_blocks(g: &Layered, sign: f64) -> (IxVec<VertexIx, VertexIx>, IxVec<VertexIx, f64>) {
    let n = g.nodes.len();
    let mut lane_cluster = std::collections::BTreeMap::new();
    for c in g.clusters.indices() {
        if let Some(lane) = g.lane(c) {
            lane_cluster.insert(lane, c);
        }
    }
    // A start border of lane `k > 0` keys the end block of lane `k - 1`.
    let key = |b: Border| match g.lane(b.cluster) {
        Some(lane) if b.start && lane > 0 => lane_cluster.get(&(lane - 1)).map_or(b, |&previous| Border {
            cluster: previous,
            start: false,
        }),
        _ => b,
    };
    let mut width = std::collections::BTreeMap::new();
    for (v, border) in g.border.iter_enumerated() {
        if let Some(b) = *border {
            width.entry(b).or_insert(g.nodes[v].size.width);
        }
    }
    let mut root: IxVec<VertexIx, VertexIx> = g.nodes.indices().collect();
    let mut shift = IxVec::filled(n, 0.0);
    // Roots are end borders where blocks are shared, so pick them first.
    let mut first = std::collections::BTreeMap::new();
    for pass in [false, true] {
        for (v, border) in g.border.iter_enumerated() {
            let Some(b) = *border else { continue };
            let k = key(b);
            if (k != b) != pass {
                continue;
            }
            root[v] = *first.entry(k).or_insert(v);
            if k != b {
                shift[v] = sign * (width[&k] + width[&b]) / 2.0;
            }
        }
    }
    (root, shift)
}
/// Coordinates from compacted block positions: shifted into the blocks,
/// mirrored for a right alignment, tightened and moved to start at zero.
fn finish(
    g: &Layered,
    root: &IxVec<VertexIx, VertexIx>,
    shift: &IxVec<VertexIx, f64>,
    x: &IxVec<VertexIx, f64>,
    gap: f64,
    right: bool,
) -> IxVec<VertexIx, f64> {
    let sign = if right { -1.0 } else { 1.0 };
    let mut x: IxVec<VertexIx, f64> = g.nodes.indices().map(|v| sign * (x[root[v]] + shift[v])).collect();
    tighten(g, root, &mut x, gap);
    let min = x
        .iter_enumerated()
        // Space reserved before the first vertex (a marker or a loop
        // label on the cross-start side) stays inside the scope.
        .map(|(i, v)| v - g.nodes[i].size.width / 2.0 - g.cross_clearance[i].0)
        .fold(f64::INFINITY, f64::min);
    for v in &mut x {
        *v -= min;
    }
    x
}
/// The separation constraints `(a, b, base)` of one direction:
/// `x(b) >= x(a) + base` between neighbours in a layer and for every extra
/// separation, as `compact` builds them.
fn separations(g: &Layered, gap: f64, right: bool) -> Vec<(VertexIx, VertexIx, f64)> {
    let mut constraints = Vec::new();
    for layer in &g.layers {
        for pair in layer.windows(2) {
            let gap = pair_gap(g, pair[0], pair[1], gap);
            let (a, b) = if right { (pair[1], pair[0]) } else { (pair[0], pair[1]) };
            let local_gap = if right {
                g.cross_clearance[a].0 + g.cross_clearance[b].1
            } else {
                g.cross_clearance[a].1 + g.cross_clearance[b].0
            };
            let base = (g.nodes[a].size.width + g.nodes[b].size.width) / 2.0 + gap + local_gap;
            constraints.push((a, b, base));
        }
    }
    for &Separation { before, after, distance } in &g.separation {
        let (a, b) = if right { (after, before) } else { (before, after) };
        constraints.push((a, b, distance));
    }
    constraints
}
/// Pull unlinked vertices to their predecessors, border ports aligned with
/// nothing toward their links (`slide_ports`), then every cluster's border blocks onto its contents:
/// compaction leaves a border block without outside neighbours at its
/// extreme, which would stretch the box. Inner clusters first, so outer
/// borders follow them.
fn tighten(g: &Layered, root: &IxVec<VertexIx, VertexIx>, x: &mut IxVec<VertexIx, f64>, gap: f64) {
    let distance = |a: VertexIx, b: VertexIx| {
        (g.nodes[a].size.width + g.nodes[b].size.width) / 2.0 + pair_gap(g, a, b, gap) + g.cross_clearance[a].1 + g.cross_clearance[b].0
    };
    // A vertex without links has nothing to align with: compaction away
    // from its predecessor leaves it at the far end of its range. Pull it
    // back next to its predecessor (borders then follow it).
    let mut linked = IxVec::filled(g.nodes.len(), false);
    for link in &g.links {
        linked[link.source] = true;
        linked[link.target] = true;
    }
    for layer in &g.layers {
        for i in 1..layer.len() {
            let (prev, v) = (layer[i - 1], layer[i]);
            if linked[v] || g.border[v].is_some() || g.nodes[v].original.is_none() {
                continue;
            }
            let mut least = x[prev] + distance(prev, v);
            for &Separation { before, after, distance: d } in &g.separation {
                if after == v {
                    least = least.max(x[before] + d);
                }
            }
            x[v] = x[v].min(least);
        }
    }
    slide_ports(g, root, x, distance);
    // Each cluster's first start and end border in each layer (layer and
    // place, layers in order).
    let mut sides: IxVec<ClusterIx, [Vec<(LayerIx, usize)>; 2]> = IxVec::filled(g.clusters.len(), [Vec::new(), Vec::new()]);
    for (li, layer) in g.layers.iter_enumerated() {
        for (i, &v) in layer.iter().enumerate() {
            if let Some(Border { cluster: c, start }) = g.border[v] {
                let list = &mut sides[c][usize::from(start)];
                if list.last().is_none_or(|&(l, _)| l != li) {
                    list.push((li, i));
                }
            }
        }
    }
    // Borders lanes share (`border_blocks`) stay where compaction put them.
    let last_lane = g.clusters.indices().filter_map(|c| g.lane(c)).max();
    let shared = |c: ClusterIx, start: bool| g.lane(c).is_some_and(|lane| if start { lane > 0 } else { Some(lane) != last_lane });
    let mut member = IxVec::filled(g.nodes.len(), false);
    for c in g.clusters.indices().rev() {
        for start in [true, false] {
            if shared(c, start) {
                continue;
            }
            let mut limit = if start { f64::INFINITY } else { f64::NEG_INFINITY };
            let mut members = Vec::new();
            for &(li, i) in &sides[c][usize::from(start)] {
                let layer = &g.layers[li];
                members.push(layer[i]);
                member[layer[i]] = true;
                if start && let Some(&next) = layer.get(i + 1) {
                    limit = limit.min(x[next] - distance(layer[i], next));
                }
                if !start && let Some(&prev) = i.checked_sub(1).map(|k| &layer[k]) {
                    limit = limit.max(x[prev] + distance(prev, layer[i]));
                }
            }
            for &Separation { before, after, distance: d } in &g.separation {
                if start && member[before] {
                    limit = limit.min(x[after] - d);
                }
                if !start && member[after] {
                    limit = limit.max(x[before] + d);
                }
            }
            for &v in &members {
                member[v] = false;
            }
            if !limit.is_finite() {
                continue;
            }
            for v in members {
                x[v] = if start { x[v].max(limit) } else { x[v].min(limit) };
            }
        }
    }
}
/// A border port's block (the port and the dummies of its connector, no
/// node) that aligned with nothing else sits where compaction packed it, at
/// its range's far end, and its connector overshoots on both sides of the
/// border: slide the block toward its outside links' median within its
/// neighbours' room (rightward moves from the right, so a run of ports can
/// follow). Held ports (`Layered::held_ports`) stay.
fn slide_ports(g: &Layered, root: &IxVec<VertexIx, VertexIx>, x: &mut IxVec<VertexIx, f64>, distance: impl Fn(VertexIx, VertexIx) -> f64) {
    if !g.ports.iter().any(|&p| p) {
        return;
    }
    let mut place = IxVec::filled(g.nodes.len(), (LayerIx::new(0), 0usize));
    for (li, layer) in g.layers.iter_enumerated() {
        for (i, &v) in layer.iter().enumerate() {
            place[v] = (li, i);
        }
    }
    let mut blocks: std::collections::BTreeMap<VertexIx, Vec<VertexIx>> = std::collections::BTreeMap::new();
    for v in g.nodes.indices() {
        blocks.entry(root[v]).or_default().push(v);
    }
    blocks.retain(|_, members| {
        members.iter().any(|&v| g.ports.get(v).copied().unwrap_or(false))
            && !members.iter().any(|&v| g.held_ports.get(v).copied().unwrap_or(false))
            && members.iter().all(|&v| g.nodes[v].original.is_none() && g.border[v].is_none())
    });
    // Each such block's links to other blocks: (own end, other end, offset).
    let mut ends: std::collections::BTreeMap<VertexIx, Vec<(VertexIx, VertexIx, f64)>> = std::collections::BTreeMap::new();
    for e in &g.links {
        if root[e.source] == root[e.target] {
            continue;
        }
        if blocks.contains_key(&root[e.source]) {
            ends.entry(root[e.source])
                .or_default()
                .push((e.source, e.target, e.target_offset - e.source_offset));
        }
        if blocks.contains_key(&root[e.target]) {
            ends.entry(root[e.target])
                .or_default()
                .push((e.target, e.source, e.source_offset - e.target_offset));
        }
    }
    let mut separated: IxVec<VertexIx, Vec<usize>> = IxVec::filled(g.nodes.len(), Vec::new());
    for (k, sep) in g.separation.iter().enumerate() {
        separated[sep.before].push(k);
        separated[sep.after].push(k);
    }
    let mut order: Vec<VertexIx> = ends.keys().copied().collect();
    for rightward in [false, true] {
        order.sort_by(|&a, &b| if rightward { x[b].total_cmp(&x[a]) } else { x[a].total_cmp(&x[b]) });
        for &r in &order {
            let mut wanted: Vec<f64> = ends[&r].iter().map(|&(own, other, offset)| x[other] + offset - (x[own] - x[r])).collect();
            wanted.sort_by(f64::total_cmp);
            // Anywhere between the two medians is as short: stay there.
            let (low, high) = (wanted[(wanted.len() - 1) / 2], wanted[wanted.len() / 2]);
            let members = &blocks[&r];
            let (mut least, mut most) = (f64::NEG_INFINITY, f64::INFINITY);
            for &v in members {
                let ((li, i), at) = (place[v], x[v] - x[r]);
                let layer = &g.layers[li];
                if let Some(&next) = layer.get(i + 1) {
                    most = most.min(x[next] - distance(v, next) - at);
                }
                if let Some(&prev) = i.checked_sub(1).map(|k| &layer[k]) {
                    least = least.max(x[prev] + distance(prev, v) - at);
                }
                for &k in &separated[v] {
                    let Separation { before, after, distance: d } = g.separation[k];
                    if before == v {
                        most = most.min(x[after] - d - at);
                    } else {
                        least = least.max(x[before] + d - at);
                    }
                }
            }
            let to = if rightward && low > x[r] {
                low.min(most).max(x[r])
            } else if !rightward && high < x[r] {
                high.max(least).min(x[r])
            } else {
                continue;
            };
            let delta = to - x[r];
            for &v in members {
                x[v] += delta;
            }
        }
    }
}
/// The free gap between neighbours `a` then `b` of one layer: none between a
/// cluster's border and its own contents (the border's size is the padding).
fn pair_gap(g: &Layered, a: VertexIx, b: VertexIx, gap: f64) -> f64 {
    let room = |v: VertexIx| g.line_room.get(v).copied().unwrap_or(0.0);
    let lines = room(a) + room(b);
    // Border ports stand apart by their lines alone, two of one fan by
    // their clearances (`Layered::port_fan`).
    let port = |v: VertexIx| g.ports.get(v).copied().unwrap_or(false);
    if port(a) && port(b) {
        let fan = |v: VertexIx| g.port_fan.get(v).copied().flatten();
        return match (fan(a), fan(b)) {
            (Some((x, p)), Some((y, q))) if x == y => p + q,
            _ => lines,
        };
    }
    let gap = layer_gap(g, a, b, gap);
    // A cluster border next to its member keeps no gap (`layer_gap`).
    if lines > 0.0 && gap > 0.0 { gap.max(lines) } else { gap }
}
fn layer_gap(g: &Layered, a: VertexIx, b: VertexIx, gap: f64) -> f64 {
    let opens = g.opens(a).is_some_and(|c| g.within(b, c));
    let closes = g.closes(b).is_some_and(|c| g.within(a, c));
    // Neighbouring lanes touch: no gap between their borders.
    let lanes = matches!((g.closes(a), g.opens(b)),
        (Some(x), Some(y)) if g.lane(x).is_some() && g.lane(y).is_some());
    if opens || closes || lanes {
        return 0.0;
    }
    gap
}
#[cfg(test)]
fn compact(g: &Layered, root: &IxVec<VertexIx, VertexIx>, offset: &IxVec<VertexIx, f64>, gap: f64, right: bool) -> Option<IxVec<VertexIx, f64>> {
    let x = compact_blocks(g, root, offset, gap, right)?;
    Some(g.nodes.indices().map(|v| x[root[v]] + offset[v]).collect())
}
/// `compact`'s block positions (indexed by block root).
fn compact_blocks(
    g: &Layered,
    root: &IxVec<VertexIx, VertexIx>,
    offset: &IxVec<VertexIx, f64>,
    gap: f64,
    right: bool,
) -> Option<IxVec<VertexIx, f64>> {
    let n = g.nodes.len();
    let mut constraints = Vec::new();
    for (a, b, base) in separations(g, gap, right) {
        let distance = base + offset[a] - offset[b];
        if root[a] == root[b] {
            if distance > EPSILON {
                return None;
            }
        } else {
            constraints.push((root[a], root[b], distance));
        }
    }
    // Longest path over the block separation graph in topological order;
    // only a cyclic graph (blocks wrapping around each other) needs the
    // general Bellman-Ford check for a positive cycle.
    let mut x: IxVec<VertexIx, f64> = IxVec::filled(n, 0.0);
    let mut indegree = IxVec::filled(n, 0usize);
    let mut outgoing: IxVec<VertexIx, Vec<usize>> = IxVec::filled(n, Vec::new());
    for (i, &(a, b, _)) in constraints.iter().enumerate() {
        indegree[b] += 1;
        outgoing[a].push(i);
    }
    let mut ready: Vec<_> = g.nodes.indices().filter(|&v| indegree[v] == 0).collect();
    let mut done = 0;
    while let Some(a) = ready.pop() {
        done += 1;
        for &i in &outgoing[a] {
            let (_, b, d) = constraints[i];
            x[b] = f64::max(x[b], x[a] + d);
            indegree[b] -= 1;
            if indegree[b] == 0 {
                ready.push(b);
            }
        }
    }
    if done < n {
        x.fill(0.0);
        for step in 0..n {
            let mut changed = false;
            for &(a, b, d) in &constraints {
                if x[b] + EPSILON < x[a] + d {
                    x[b] = x[a] + d;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
            if step == n - 1 {
                return None;
            }
        }
    }
    Some(x)
}
/// Convert along/cross-flow centers to physical axes without rotating node contents.
pub(crate) fn physical(cross: f64, along: f64, size: Size, direction: Direction, total: f64) -> Rect {
    match direction {
        Direction::Down => Rect::from_center(Point::new(cross, along), size),
        Direction::Up => Rect::from_center(Point::new(cross, total - along), size),
        Direction::Right => Rect::from_center(Point::new(along, cross), size),
        Direction::Left => Rect::from_center(Point::new(total - along, cross), size),
    }
}

#[cfg(test)]
mod tests;

//! Equal tracks and neighbor order inferred from the side-pair walk.
use super::*;

/// Orient two enclosing siblings along the requested opposing faces. As for
/// the group's aligned axis, a later connection supersedes an earlier one.
pub(super) fn face_groups(graph: &MeasuredGraph, h: &Hierarchy, items: &Items, base: &mut [Axis; 2]) -> Result<(), LayoutError> {
    let mut toward = BTreeMap::new();
    for (plan, edge) in h.edges.iter().zip(&graph.semantic.edges) {
        let (Some(sa), Some(sb)) = (edge.source_side, edge.target_side) else {
            continue;
        };
        if sa.opposite() != sb {
            continue;
        }
        for segment in &plan.segments {
            let (Some(a), Some(b)) = (h.project(segment.scope, segment.source), h.project(segment.scope, segment.target)) else {
                continue;
            };
            if a == b || matches!((a, b), (Endpoint::Node(_), Endpoint::Node(_))) {
                continue;
            }
            let axis = usize::from(matches!(sa, Side::Top | Side::Bottom));
            let (before, after) = if matches!(sa, Side::Right | Side::Bottom) { (a, b) } else { (b, a) };
            let (i, j) = (items.slots[&a].order, items.slots[&b].order);
            toward.insert((i.min(j), i.max(j)), (axis, before, after));
        }
    }
    for (axis, before, after) in toward.into_values() {
        base[axis].add(items.slots[&before].hi, items.slots[&after].lo, 1)?;
    }
    Ok(())
}

pub(super) fn inferred(graph: &MeasuredGraph, items: &Items, raw: &[Cell], parts: &[usize]) -> Result<Vec<(usize, usize, usize, bool)>, LayoutError> {
    let group_order = |g| items.slots[&Endpoint::Group(g)].order;
    let parent: BTreeMap<_, _> = graph
        .semantic
        .nodes
        .iter()
        .map(|n| (Endpoint::Node(n.id), n.parent.map(group_order)))
        .chain(graph.semantic.groups.iter().map(|g| (Endpoint::Group(g.id), g.parent.map(group_order))))
        .collect();
    let group_pair = |a: usize, b: usize| if a < b { (a, b) } else { (b, a) };
    let mut aligned = BTreeMap::new();
    for edge in &graph.semantic.edges {
        let (Some(a), Some(b), Some(sa), Some(sb)) = (parent[&edge.source], parent[&edge.target], edge.source_side, edge.target_side) else {
            continue;
        };
        let vertical = |side| matches!(side, Side::Top | Side::Bottom);
        if a != b && vertical(sa) == vertical(sb) {
            aligned.insert(group_pair(a, b), usize::from(!vertical(sa)));
        }
    }
    let mut out = Vec::new();
    let mut declared = [BTreeSet::new(), BTreeSet::new()];
    for hint in &graph.semantic.align_constraints {
        if hint.first != hint.second {
            declared[usize::from(hint.row)].extend([items.slots[&hint.first].anchor, items.slots[&hint.second].anchor]);
        }
    }
    for (axis, fixed) in declared.iter().enumerate() {
        // An inferred list is local to its walk component and coordinate.
        // Distinct groups participate together only on their aligned axis.
        let mut tracks: BTreeMap<_, BTreeMap<Option<usize>, Vec<usize>>> = BTreeMap::new();
        for (i, e) in items.leaves.iter().enumerate() {
            let xy = if axis == 0 { raw[i].0 } else { raw[i].1 };
            tracks.entry((parts[i], xy)).or_default().entry(parent[e]).or_default().push(i);
        }
        for groups in tracks.into_values() {
            let mut lists: Vec<_> = groups.into_iter().collect();
            while let Some((group, mut members)) = lists.pop() {
                let mut pending = vec![group];
                while let Some(g) = pending.pop() {
                    let mut i = 0;
                    while i < lists.len() {
                        charge(1)?;
                        let other = lists[i].0;
                        if g.zip(other).is_none_or(|(a, b)| aligned.get(&group_pair(a, b)) == Some(&axis)) {
                            let (next, more) = lists.swap_remove(i);
                            pending.push(next);
                            members.extend(more);
                        } else {
                            i += 1;
                        }
                    }
                }
                if !members.iter().any(|i| fixed.contains(i)) {
                    let a = members[0];
                    out.extend(members.into_iter().skip(1).map(|b| (axis, a, b, true)));
                }
            }
        }
    }
    let at: BTreeMap<_, _> = raw
        .iter()
        .copied()
        .zip(parts.iter().copied())
        .enumerate()
        .map(|(i, (xy, part))| ((part, xy), i))
        .collect();
    for (i, &(x, y)) in raw.iter().enumerate() {
        for (axis, next) in [(0, (x + 1, y)), (1, (x, y + 1))] {
            if let Some(&j) = at.get(&(parts[i], next)) {
                out.push((axis, i, j, false));
            }
        }
    }
    Ok(out)
}

/// A row of services feeding one vertical side (or the transposed case).
/// Use the actual edges here: the walk keeps just the last neighbor for
/// each repeated side pair and cannot itself identify the whole fan.
pub(super) struct Fan {
    center: usize,
    axis: usize,
    peers: Vec<usize>,
}
pub(super) fn fans(graph: &MeasuredGraph, items: &Items) -> Vec<Fan> {
    let mut ends = BTreeMap::<(usize, Side), BTreeSet<usize>>::new();
    for e in &graph.semantic.edges {
        let (Some(a), Some(b)) = (e.source_side, e.target_side) else {
            continue;
        };
        let (Some(u), Some(v)) = (items.walk_anchor(e.source), items.walk_anchor(e.target)) else {
            continue;
        };
        if a.opposite() == b && u != v {
            ends.entry((u, a)).or_default().insert(v);
            ends.entry((v, b)).or_default().insert(u);
        }
    }
    let fixed: BTreeSet<_> = graph
        .semantic
        .align_constraints
        .iter()
        .filter(|c| c.first != c.second)
        .flat_map(|c| [c.first, c.second].map(|e| (items.slots[&e].anchor, usize::from(c.row))))
        .collect();
    ends.into_iter()
        .filter_map(|((center, side), peers)| {
            let axis = usize::from(matches!(side, Side::Right | Side::Left));
            (peers.len() > 1 && !fixed.contains(&(center, axis))).then(|| Fan {
                center,
                axis,
                peers: peers.into_iter().collect(),
            })
        })
        .collect()
}
impl Fan {
    pub(super) fn center(&self, axes: &mut [Axis; 2]) -> Result<(), LayoutError> {
        let &first = self.peers.first().expect("fan peers");
        let along = &axes[1 - self.axis].position;
        if !self.peers.iter().all(|&p| along[p] == along[first]) {
            return Ok(());
        }
        let axis = &mut axes[self.axis];
        let mut peers = self.peers.clone();
        peers.sort_by_key(|&i| axis.position[i]);
        let middle = peers.len() / 2;
        if peers.len() % 2 == 1 {
            axis.equal(self.center, peers[middle])?;
        } else {
            // An even fan's center gets a track between the middle two.
            let (left, right) = (peers[middle - 1], peers[middle]);
            if axis.position[left] < axis.position[right] && axis.add(left, self.center, 1)? {
                axis.add(self.center, right, 1)?;
            }
        }
        Ok(())
    }
}

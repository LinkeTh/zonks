//! SCC-local feedback selection and feasible-tree network simplex.
//! Tree cuts are recomputed explicitly; budgets bound pivot work and preserve feasibility.
use crate::{diagnostics::*, model::*};
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

#[derive(Clone, Debug)]
pub(crate) struct Arc {
    pub edge: Option<EdgeId>,
    pub source: usize,
    pub target: usize,
    pub span: i64,
    pub weight: i64,
    pub reversed: bool,
}

/// Feedback selection: depth-first search in model order (`acyclic_dfs`),
/// which keeps the reading order as ELK's `DEPTH_FIRST` (Mermaid's default
/// preset) does, or Eades' greedy heuristic (`acyclic`: few reversed arcs)
/// when that would reverse a hard arc.
pub(crate) fn feedback(n: usize, arcs: &mut [Arc], priority: &[usize]) -> usize {
    acyclic_dfs(n, arcs, priority).unwrap_or_else(|| acyclic(n, arcs, priority))
}

/// Depth-first feedback selection in model order (ELK's `DEPTH_FIRST`):
/// sources first, then the remaining vertices, each by `priority`; arcs are
/// followed in their order and an arc into a vertex on the current path is
/// reversed. `None` when that would reverse a hard arc.
fn acyclic_dfs(n: usize, arcs: &mut [Arc], priority: &[usize]) -> Option<usize> {
    let mut out = vec![Vec::new(); n];
    let mut indegree = vec![0usize; n];
    for (k, a) in arcs.iter().enumerate() {
        out[a.source].push(k);
        indegree[a.target] += 1;
    }
    let mut roots: Vec<usize> = (0..n).collect();
    roots.sort_by_key(|&v| (indegree[v] > 0, priority[v], v));
    // 0 unvisited, 1 on the path, 2 done.
    let mut state = vec![0u8; n];
    let mut back = Vec::new();
    for root in roots {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack = vec![(root, 0usize)];
        while let Some(&mut (v, ref mut next)) = stack.last_mut() {
            if let Some(&k) = out[v].get(*next) {
                *next += 1;
                let w = arcs[k].target;
                match state[w] {
                    0 => {
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => back.push(k),
                    _ => {}
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    if back.iter().any(|&k| arcs[k].edge.is_none()) {
        return None;
    }
    for &k in &back {
        let a = &mut arcs[k];
        std::mem::swap(&mut a.source, &mut a.target);
        a.reversed = true;
    }
    Some(back.len())
}

/// Make the arcs acyclic by reversing feedback arcs inside each strongly
/// connected component (Eades' greedy heuristic). Ties follow `priority`,
/// the model order (lower first): a diagram's request is written before its
/// response, so the earlier-declared direction stays forward.
pub(crate) fn acyclic(n: usize, arcs: &mut [Arc], priority: &[usize]) -> usize {
    let out = Lists::new(n, arcs.iter().map(|a| (a.source, a.target)));
    let incoming = Lists::new(n, arcs.iter().map(|a| (a.target, a.source)));
    // Iterative Kosaraju avoids overflowing the native or WASM stack on long chains.
    let mut visited = vec![false; n];
    let mut finish = Vec::new();
    let mut stack = Vec::new();
    for root in 0..n {
        if visited[root] {
            continue;
        }
        stack.push((root, false));
        while let Some((v, done)) = stack.pop() {
            if done {
                finish.push(v);
            } else if !visited[v] {
                visited[v] = true;
                stack.push((v, true));
                for &w in out[v].iter().rev() {
                    if !visited[w] {
                        stack.push((w, false));
                    }
                }
            }
        }
    }
    let mut component = vec![usize::MAX; n];
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut stack = Vec::new();
    for &root in finish.iter().rev() {
        if component[root] != usize::MAX {
            continue;
        }
        let id = members.len();
        let mut group = Vec::new();
        stack.push(root);
        component[root] = id;
        while let Some(v) = stack.pop() {
            group.push(v);
            for &w in &incoming[v] {
                if component[w] == usize::MAX {
                    component[w] = id;
                    stack.push(w);
                }
            }
        }
        group.sort_unstable();
        members.push(group);
    }
    let mut order = vec![0; n];
    // Weighted degrees and hard in-arcs among the remaining vertices of a
    // component, kept up to date as vertices leave (Eades-Lin-Smyth with
    // the same choices as recounting every arc each step).
    let inner = || (arcs.iter().enumerate()).filter(|(_, a)| component[a.source] == component[a.target]);
    let out_arcs = Lists::new(n, inner().map(|(k, a)| (a.source, k)));
    let in_arcs = Lists::new(n, inner().map(|(k, a)| (a.target, k)));
    let mut ins = vec![0i64; n];
    let mut outs = vec![0i64; n];
    let mut hard_in = vec![0usize; n];
    for a in arcs.iter() {
        if component[a.source] == component[a.target] {
            outs[a.source] += a.weight.max(1);
            ins[a.target] += a.weight.max(1);
            if a.edge.is_none() {
                hard_in[a.target] += 1;
            }
        }
    }
    for group in members {
        // A lone vertex is its component's order (as the loop below would
        // place it, short of a hard arc to itself).
        if let [v] = group[..]
            && (outs[v] == 0 || ins[v] == 0 || hard_in[v] == 0)
        {
            order[v] = 0;
            continue;
        }
        let mut remaining: BTreeSet<_> = group.iter().copied().collect();
        let mut left = Vec::new();
        let mut right = Vec::new();
        let take = |v: usize, remaining: &mut BTreeSet<usize>, ins: &mut [i64], outs: &mut [i64], hard_in: &mut [usize]| {
            remaining.remove(&v);
            for &k in &out_arcs[v] {
                let a = &arcs[k];
                if remaining.contains(&a.target) {
                    ins[a.target] -= a.weight.max(1);
                    if a.edge.is_none() {
                        hard_in[a.target] -= 1;
                    }
                }
            }
            for &k in &in_arcs[v] {
                let a = &arcs[k];
                if remaining.contains(&a.source) {
                    outs[a.source] -= a.weight.max(1);
                }
            }
        };
        while !remaining.is_empty() {
            // Sinks are appended from the back, so the latest goes first.
            if let Some(v) = remaining.iter().copied().filter(|&v| outs[v] == 0).max_by_key(|&v| (priority[v], v)) {
                take(v, &mut remaining, &mut ins, &mut outs, &mut hard_in);
                right.push(v);
                continue;
            }
            if let Some(v) = remaining.iter().copied().filter(|&v| ins[v] == 0).min_by_key(|&v| (priority[v], v)) {
                take(v, &mut remaining, &mut ins, &mut outs, &mut hard_in);
                left.push(v);
                continue;
            }
            let v = *remaining
                .iter()
                .filter(|&&v| hard_in[v] == 0)
                .max_by_key(|&&v| (outs[v] - ins[v], std::cmp::Reverse((priority[v], v))))
                .unwrap();
            take(v, &mut remaining, &mut ins, &mut outs, &mut hard_in);
            left.push(v);
        }
        left.extend(right.into_iter().rev());
        for (i, v) in left.into_iter().enumerate() {
            order[v] = i;
        }
    }
    let mut count = 0;
    for a in arcs {
        if component[a.source] == component[a.target] && order[a.source] > order[a.target] {
            debug_assert!(a.edge.is_some(), "hard arcs must be acyclic before feedback selection");
            std::mem::swap(&mut a.source, &mut a.target);
            a.reversed = true;
            count += 1;
        }
    }
    count
}

/// Per vertex, the items listed for it, in their order: one allocation for
/// all lists instead of one per vertex.
struct Lists {
    start: Vec<usize>,
    items: Vec<usize>,
}
impl Lists {
    /// The lists of `n` vertices from (vertex, item) pairs.
    fn new(n: usize, pairs: impl Iterator<Item = (usize, usize)> + Clone) -> Self {
        let mut start = vec![0; n + 1];
        for (v, _) in pairs.clone() {
            start[v + 1] += 1;
        }
        for v in 0..n {
            start[v + 1] += start[v];
        }
        let mut items = vec![0; start[n]];
        let mut next = start[..n].to_vec();
        for (v, item) in pairs {
            items[next[v]] = item;
            next[v] += 1;
        }
        Self { start, items }
    }
}
impl std::ops::Index<usize> for Lists {
    type Output = [usize];
    fn index(&self, v: usize) -> &[usize] {
        &self.items[self.start[v]..self.start[v + 1]]
    }
}

pub(crate) fn longest_path(n: usize, arcs: &[Arc]) -> Result<Vec<i64>, LayoutError> {
    let mut rank = vec![0i64; n];
    let mut indegree = vec![0; n];
    for a in arcs {
        indegree[a.target] += 1;
    }
    let outgoing = Lists::new(n, arcs.iter().enumerate().map(|(i, a)| (a.source, i)));
    // The lowest ready vertex first.
    let mut ready: BinaryHeap<_> = (0..n).filter(|&i| indegree[i] == 0).map(Reverse).collect();
    let mut seen = 0;
    while let Some(Reverse(v)) = ready.pop() {
        seen += 1;
        for &i in &outgoing[v] {
            let a = &arcs[i];
            rank[a.target] = rank[a.target].max(
                rank[v]
                    .checked_add(a.span)
                    .ok_or_else(|| LayoutError::ConstraintConflict(Diagnostic::new("rank-overflow", "Rank sum exceeds i64")))?,
            );
            indegree[a.target] -= 1;
            if indegree[a.target] == 0 {
                ready.push(Reverse(a.target));
            }
        }
    }
    if seen != n {
        return Err(LayoutError::ConstraintConflict(Diagnostic::new(
            "rank-cycle",
            "Positive minimum spans form a cycle",
        )));
    }
    Ok(rank)
}

/// Feasible-tree network simplex (Gansner et al.). Cut values come from one
/// postorder pass over the tree per pivot, using low/lim subtree intervals,
/// so a pivot costs O(V + E). Returns ranks, pivots, and budget exhaustion.
pub(crate) fn solve(n: usize, arcs: &[Arc], budget: u32) -> Result<(Vec<i64>, usize, bool), LayoutError> {
    let mut ranks = longest_path(n, arcs)?;
    let mut tree = feasible_tree(n, arcs, &mut ranks);
    let mut incident = vec![Vec::new(); n];
    for (i, a) in arcs.iter().enumerate() {
        incident[a.source].push(i);
        incident[a.target].push(i);
    }
    let slack = |ranks: &[i64], a: &Arc| ranks[a.target] - ranks[a.source] - a.span;
    let mut pivots = 0;
    let mut exhausted = false;
    let mut cursor = 0;
    loop {
        let t = Tree::new(n, arcs, &tree, &incident);
        // Leaving edge: the next tree edge with a negative cut value,
        // searched cyclically to avoid always revisiting the same region.
        let leave = (0..arcs.len())
            .map(|k| (cursor + k) % arcs.len().max(1))
            .find(|&i| tree[i] && t.cut[i] < 0);
        let Some(leave) = leave else {
            break;
        };
        if pivots >= budget as usize {
            exhausted = true;
            break;
        }
        // A pivot costs O(V + E).
        crate::meter::charge(crate::meter::count_units([n, arcs.len()]), crate::meter::Stage::Ranking)?;
        cursor = leave + 1;
        let f = &arcs[leave];
        // The child endpoint roots the subtree cut off by the leaving edge.
        let child = if t.parent[f.source] == Some(leave) { f.source } else { f.target };
        let inside = |v: usize| t.low[child] <= t.lim[v] && t.lim[v] <= t.lim[child];
        // Entering edge: minimum slack from the head component to the tail.
        let tail_inside = child == f.source;
        let enter = arcs
            .iter()
            .enumerate()
            .filter(|(i, a)| {
                !tree[*i]
                    && if tail_inside {
                        !inside(a.source) && inside(a.target)
                    } else {
                        inside(a.source) && !inside(a.target)
                    }
            })
            .min_by_key(|(i, a)| (slack(&ranks, a), *i))
            .map(|(i, _)| i)
            .expect("negative cut has a reverse crossing");
        let delta = slack(&ranks, &arcs[enter]);
        let shift = if tail_inside { -delta } else { delta };
        if shift != 0 {
            for (v, rank) in ranks.iter_mut().enumerate() {
                if inside(v) {
                    *rank += shift;
                }
            }
        }
        tree[leave] = false;
        tree[enter] = true;
        pivots += 1;
    }
    normalize(n, arcs, &mut ranks);
    Ok((ranks, pivots, exhausted))
}
/// Grow one tight spanning tree per weak component: from each unassigned
/// root, repeatedly take the crossing arc of least slack (the lowest index
/// on a tie) and shift the tree onto it. The tree's ranks are kept as
/// offsets from a common shift, so each crossing arc's slack is its key
/// less (leaving the tree) or plus (entering it) that shift.
fn feasible_tree(n: usize, arcs: &[Arc], ranks: &mut [i64]) -> Vec<bool> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut incident = vec![Vec::new(); n];
    for (i, a) in arcs.iter().enumerate() {
        incident[a.source].push(i);
        if a.target != a.source {
            incident[a.target].push(i);
        }
    }
    let mut tree = vec![false; arcs.len()];
    let mut inside = vec![false; n];
    for root in 0..n {
        if inside[root] {
            continue;
        }
        // The tree's ranks are `ranks[v] + shift` while it grows.
        let mut shift = 0i64;
        let mut members = vec![];
        let (mut leaving, mut entering) = (BinaryHeap::new(), BinaryHeap::new());
        let mut join = |v: usize, shift: i64, ranks: &mut [i64], inside: &mut [bool], leaving: &mut BinaryHeap<_>, entering: &mut BinaryHeap<_>| {
            inside[v] = true;
            ranks[v] -= shift;
            members.push(v);
            for &i in &incident[v] {
                let a = &arcs[i];
                if a.source == v && !inside[a.target] {
                    leaving.push(Reverse((ranks[a.target] - ranks[v] - a.span, i)));
                } else if a.target == v && !inside[a.source] {
                    entering.push(Reverse((ranks[v] - ranks[a.source] - a.span, i)));
                }
            }
        };
        join(root, shift, ranks, &mut inside, &mut leaving, &mut entering);
        loop {
            let crossing = |a: &Arc| inside[a.source] != inside[a.target];
            while leaving.peek().is_some_and(|&Reverse((_, i))| !crossing(&arcs[i])) {
                leaving.pop();
            }
            while entering.peek().is_some_and(|&Reverse((_, i))| !crossing(&arcs[i])) {
                entering.pop();
            }
            let out = leaving.peek().map(|&Reverse((key, i))| (key - shift, i, true));
            let into = entering.peek().map(|&Reverse((key, i))| (key + shift, i, false));
            let Some((slack, i, source_inside)) = out.into_iter().chain(into).min_by_key(|c| (c.0, c.1)) else {
                break;
            };
            shift += if source_inside { slack } else { -slack };
            tree[i] = true;
            let v = if source_inside { arcs[i].target } else { arcs[i].source };
            join(v, shift, ranks, &mut inside, &mut leaving, &mut entering);
        }
        for v in members {
            ranks[v] += shift;
        }
    }
    tree
}
/// Rooted spanning forest with postorder low/lim intervals and cut values.
struct Tree {
    parent: Vec<Option<usize>>,
    low: Vec<usize>,
    lim: Vec<usize>,
    cut: Vec<i128>,
}
impl Tree {
    fn new(n: usize, arcs: &[Arc], tree: &[bool], incident: &[Vec<usize>]) -> Self {
        let mut adjacent = vec![Vec::new(); n];
        for (i, a) in arcs.iter().enumerate() {
            if tree[i] {
                adjacent[a.source].push(i);
                adjacent[a.target].push(i);
            }
        }
        let mut parent = vec![None; n];
        let mut low = vec![0; n];
        let mut lim = vec![0; n];
        let mut seen = vec![false; n];
        let mut postorder = Vec::with_capacity(n);
        let mut counter = 0;
        for root in 0..n {
            if seen[root] {
                continue;
            }
            seen[root] = true;
            low[root] = counter;
            let mut stack = vec![(root, 0usize)];
            while let Some((v, next)) = stack.last_mut() {
                let v = *v;
                if let Some(&e) = adjacent[v].get(*next) {
                    *next += 1;
                    let a = &arcs[e];
                    let w = if a.source == v { a.target } else { a.source };
                    if !seen[w] {
                        seen[w] = true;
                        parent[w] = Some(e);
                        low[w] = counter;
                        stack.push((w, 0));
                    }
                } else {
                    lim[v] = counter;
                    counter += 1;
                    postorder.push(v);
                    stack.pop();
                }
            }
        }
        // Gansner's local cut-value rule, children before parents.
        let mut cut = vec![0i128; arcs.len()];
        for &v in &postorder {
            let Some(f) = parent[v] else {
                continue;
            };
            let outward = arcs[f].source == v;
            let mut sum = 0i128;
            for &e in &incident[v] {
                let a = &arcs[e];
                let other = if a.source == v { a.target } else { a.source };
                let crosses = !(low[v] <= lim[other] && lim[other] <= lim[v]);
                let mut value = if crosses {
                    a.weight as i128
                } else if tree[e] {
                    cut[e] - a.weight as i128
                } else {
                    -(a.weight as i128)
                };
                let mut sign = if outward {
                    if a.target == v { 1 } else { -1 }
                } else if a.source == v {
                    1
                } else {
                    -1
                };
                if crosses {
                    sign = -sign;
                }
                if sign < 0 {
                    value = -value;
                }
                sum += value;
            }
            cut[f] = sum;
        }
        Self { parent, low, lim, cut }
    }
}
/// Normalize connected components independently, including isolated vertices.
fn normalize(n: usize, arcs: &[Arc], ranks: &mut [i64]) {
    let mut adjacent = vec![Vec::new(); n];
    for a in arcs {
        adjacent[a.source].push(a.target);
        adjacent[a.target].push(a.source);
    }
    let mut visited = vec![false; n];
    for root in 0..n {
        if visited[root] {
            continue;
        }
        let mut stack = vec![root];
        let mut nodes = vec![];
        visited[root] = true;
        while let Some(v) = stack.pop() {
            nodes.push(v);
            for &w in &adjacent[v] {
                if !visited[w] {
                    visited[w] = true;
                    stack.push(w);
                }
            }
        }
        let min = nodes.iter().map(|&v| ranks[v]).min().unwrap();
        for v in nodes {
            ranks[v] -= min;
        }
    }
}

#[cfg(test)]
mod tests;

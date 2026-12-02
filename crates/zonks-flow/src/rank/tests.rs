use super::*;
/// A reference feedback selection, recounting degrees every step.
fn acyclic_reference(n: usize, arcs: &mut [Arc], priority: &[usize]) -> usize {
    let mut out = vec![Vec::new(); n];
    let mut incoming = out.clone();
    for a in arcs.iter() {
        out[a.source].push(a.target);
        incoming[a.target].push(a.source);
    }
    // Iterative Kosaraju avoids overflowing the native or WASM stack on long chains.
    let mut visited = vec![false; n];
    let mut finish = Vec::new();
    for root in 0..n {
        if visited[root] {
            continue;
        }
        let mut stack = vec![(root, false)];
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
    for &root in finish.iter().rev() {
        if component[root] != usize::MAX {
            continue;
        }
        let id = members.len();
        let mut group = Vec::new();
        let mut stack = vec![root];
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
    for group in members {
        let mut remaining: BTreeSet<_> = group.iter().copied().collect();
        let mut left = Vec::new();
        let mut right = Vec::new();
        while !remaining.is_empty() {
            let degrees = |v: usize| {
                let mut ins = 0i64;
                let mut outs = 0i64;
                for a in arcs.iter() {
                    if remaining.contains(&a.source) && remaining.contains(&a.target) {
                        if a.source == v {
                            outs += a.weight.max(1);
                        }
                        if a.target == v {
                            ins += a.weight.max(1);
                        }
                    }
                }
                (ins, outs)
            };
            // Sinks are appended from the back, so the latest goes first.
            if let Some(v) = remaining.iter().copied().filter(|&v| degrees(v).1 == 0).max_by_key(|&v| (priority[v], v)) {
                remaining.remove(&v);
                right.push(v);
                continue;
            }
            if let Some(v) = remaining.iter().copied().filter(|&v| degrees(v).0 == 0).min_by_key(|&v| (priority[v], v)) {
                remaining.remove(&v);
                left.push(v);
                continue;
            }
            let v = *remaining
                .iter()
                .filter(|&&v| !arcs.iter().any(|a| a.edge.is_none() && a.target == v && remaining.contains(&a.source)))
                .max_by_key(|&&v| {
                    let (i, o) = degrees(v);
                    (o - i, std::cmp::Reverse((priority[v], v)))
                })
                .unwrap();
            remaining.remove(&v);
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

#[test]
fn incremental_degrees_choose_like_recounting() {
    let mut seed = 11u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for _ in 0..300 {
        let n = 2 + next(12) as usize;
        let mut arcs = Vec::new();
        for _ in 0..next(40) {
            let (source, target) = (next(n as u64) as usize, next(n as u64) as usize);
            // Hard arcs only forward, so they stay acyclic.
            let hard = next(4) == 0 && source < target;
            arcs.push(Arc {
                edge: (!hard).then_some(EdgeId(0)),
                source,
                target,
                span: 1,
                weight: next(5) as i64,
                reversed: false,
            });
        }
        let priority: Vec<usize> = (0..n).map(|_| next(5) as usize).collect();
        let mut a = arcs.clone();
        let mut b = arcs;
        assert_eq!(acyclic(n, &mut a, &priority), acyclic_reference(n, &mut b, &priority));
        let key = |v: &[Arc]| -> Vec<_> { v.iter().map(|x| (x.source, x.target, x.reversed)).collect() };
        assert_eq!(key(&a), key(&b));
    }
}
/// An explicit-cut implementation, as an oracle.
fn solve_reference(n: usize, arcs: &[Arc], budget: u32) -> Result<(Vec<i64>, usize, bool), LayoutError> {
    let mut ranks = longest_path(n, arcs)?;
    let mut tree = vec![false; arcs.len()];
    let mut assigned = vec![false; n];
    // Grow one tight spanning tree per weak component.
    for root in 0..n {
        if assigned[root] {
            continue;
        }
        let mut inside = vec![false; n];
        inside[root] = true;
        loop {
            let candidate = arcs
                .iter()
                .enumerate()
                .filter(|(_, a)| inside[a.source] != inside[a.target])
                .min_by_key(|(i, a)| (ranks[a.target] - ranks[a.source] - a.span, *i));
            let Some((i, a)) = candidate else {
                break;
            };
            let slack = ranks[a.target] - ranks[a.source] - a.span;
            let shift = if inside[a.source] { slack } else { -slack };
            for v in 0..n {
                if inside[v] {
                    ranks[v] += shift;
                }
            }
            tree[i] = true;
            inside[a.source] = true;
            inside[a.target] = true;
        }
        for v in 0..n {
            assigned[v] |= inside[v];
        }
    }
    let mut pivots = 0;
    let mut exhausted = false;
    loop {
        let mut pivot = None;
        for (leave, a) in arcs.iter().enumerate() {
            if !tree[leave] {
                continue;
            }
            let mut head = vec![false; n];
            head[a.target] = true;
            let mut stack = vec![a.target];
            while let Some(v) = stack.pop() {
                for (i, e) in arcs.iter().enumerate() {
                    if i == leave || !tree[i] {
                        continue;
                    }
                    let w = if e.source == v {
                        e.target
                    } else if e.target == v {
                        e.source
                    } else {
                        continue;
                    };
                    if !head[w] {
                        head[w] = true;
                        stack.push(w);
                    }
                }
            }
            let cut: i128 = arcs
                .iter()
                .map(|e| {
                    if !head[e.source] && head[e.target] {
                        e.weight as i128
                    } else if head[e.source] && !head[e.target] {
                        -(e.weight as i128)
                    } else {
                        0
                    }
                })
                .sum();
            if cut < 0 {
                let (enter, edge) = arcs
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| head[e.source] && !head[e.target])
                    .min_by_key(|(i, e)| (ranks[e.target] - ranks[e.source] - e.span, *i))
                    .expect("negative cut has a reverse crossing");
                pivot = Some((leave, enter, head, ranks[edge.target] - ranks[edge.source] - edge.span));
                break;
            }
        }
        let Some((leave, enter, head, delta)) = pivot else {
            break;
        };
        if pivots >= budget as usize {
            exhausted = true;
            break;
        }
        for v in 0..n {
            if head[v] {
                ranks[v] += delta;
            }
        }
        tree[leave] = false;
        tree[enter] = true;
        pivots += 1;
    }
    // Normalize connected components independently, including isolated vertices.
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
            for a in arcs {
                let w = if a.source == v {
                    a.target
                } else if a.target == v {
                    a.source
                } else {
                    continue;
                };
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
    Ok((ranks, pivots, exhausted))
}

fn arc(s: usize, t: usize, span: i64, weight: i64) -> Arc {
    Arc {
        edge: Some(EdgeId(0)),
        source: s,
        target: t,
        span,
        weight,
        reversed: false,
    }
}
#[test]
fn simplex_matches_exhaustive_small_dags() {
    for mask in 1..64 {
        let mut arcs = vec![];
        let mut bit = 0;
        for s in 0..4 {
            for t in s + 1..4 {
                if mask & (1 << bit) != 0 {
                    arcs.push(arc(s, t, 1, 1 + (bit % 3) as i64));
                }
                bit += 1;
            }
        }
        let (r, _, exhausted) = solve(4, &arcs, 100).unwrap();
        assert!(!exhausted);
        let cost = |r: &[i64]| arcs.iter().map(|a| a.weight * (r[a.target] - r[a.source])).sum::<i64>();
        let mut best = i64::MAX;
        for code in 0..625 {
            let mut c = code;
            let mut ranks = vec![];
            for _ in 0..4 {
                ranks.push(c % 5);
                c /= 5;
            }
            if arcs.iter().all(|a| ranks[a.target] - ranks[a.source] >= a.span) {
                best = best.min(cost(&ranks));
            }
        }
        assert_eq!(cost(&r), best, "mask {mask}, ranks {r:?}");
    }
}
#[test]
fn depth_first_feedback_keeps_the_reading_order() {
    // Mermaid's styled-subgraphs case: A..G = 0..6.
    let links = [(0, 1), (1, 2), (2, 3), (1, 3), (3, 4), (4, 0), (4, 5), (5, 3), (5, 6), (1, 6), (6, 3)];
    let reversed = |select: fn(usize, &mut [Arc], &[usize]) -> usize| {
        let mut arcs: Vec<_> = links.iter().map(|&(s, t)| arc(s, t, 1, 1)).collect();
        select(7, &mut arcs, &[0, 1, 2, 3, 4, 5, 6]);
        assert!(longest_path(7, &arcs).is_ok());
        arcs.iter()
            .enumerate()
            .filter(|(_, a)| a.reversed)
            .map(|(k, _)| links[k])
            .collect::<Vec<_>>()
    };
    // Greedy takes B first (largest out minus in), so A becomes a sink.
    assert_eq!(reversed(acyclic), [(0, 1), (4, 5)]);
    // Depth first from A reverses what points back along the path.
    assert_eq!(reversed(feedback), [(4, 0), (5, 3), (6, 3)]);
}
#[test]
fn depth_first_feedback_never_reverses_hard_arcs() {
    // 0 -> 1 -> 2 -> 0 where 2 -> 0 is hard: depth first from 0 would
    // reverse it, so the greedy selection decides.
    let mut arcs = vec![arc(0, 1, 1, 1), arc(1, 2, 1, 1), arc(2, 0, 1, 1)];
    arcs[2].edge = None;
    assert_eq!(feedback(3, &mut arcs, &[0, 1, 2]), 1);
    assert!(!arcs[2].reversed);
    assert!(longest_path(3, &arcs).is_ok());
}
#[test]
fn cycle_reversal_preserves_edge_identity() {
    let mut arcs = vec![arc(0, 1, 1, 3), arc(1, 2, 1, 2), arc(2, 0, 1, 1)];
    assert_eq!(acyclic(3, &mut arcs, &[0, 1, 2]), 1);
    assert!(arcs[2].reversed);
    assert!(longest_path(3, &arcs).is_ok());
}
#[test]
fn incremental_cut_values_reach_the_reference_optimum() {
    let mut state = 0x9e37_79b9_u64;
    let mut next = |bound: usize| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % bound as u64) as usize
    };
    for case in 0..60 {
        let n = 4 + next(20);
        let mut arcs = vec![];
        for _ in 0..n + next(2 * n) {
            let s = next(n - 1);
            let t = s + 1 + next(n - 1 - s);
            arcs.push(arc(s, t, 1 + next(3) as i64, 1 + next(4) as i64));
        }
        let cost = |r: &[i64]| arcs.iter().map(|a| a.weight * (r[a.target] - r[a.source])).sum::<i64>();
        let (fast, _, exhausted) = solve(n, &arcs, 10_000).unwrap();
        let (slow, _, _) = solve_reference(n, &arcs, 10_000).unwrap();
        assert!(!exhausted, "case {case}");
        assert!(arcs.iter().all(|a| fast[a.target] - fast[a.source] >= a.span));
        assert_eq!(cost(&fast), cost(&slow), "case {case}");
    }
}
#[test]
fn lists_keep_each_vertex_items_in_their_order() {
    let pairs = [(2, 7), (0, 1), (2, 3), (0, 4), (2, 5)];
    let lists = Lists::new(4, pairs.iter().copied());
    let expected: [&[usize]; 4] = [&[1, 4], &[], &[7, 3, 5], &[]];
    for (v, items) in expected.iter().enumerate() {
        assert_eq!(&lists[v], *items);
    }
}

/// The scan `feasible_tree` replaced: every crossing arc, every step.
fn feasible_tree_reference(n: usize, arcs: &[Arc], ranks: &mut [i64]) -> Vec<bool> {
    let mut tree = vec![false; arcs.len()];
    let mut assigned = vec![false; n];
    for root in 0..n {
        if assigned[root] {
            continue;
        }
        let mut inside = vec![false; n];
        inside[root] = true;
        loop {
            let candidate = arcs
                .iter()
                .enumerate()
                .filter(|(_, a)| inside[a.source] != inside[a.target])
                .min_by_key(|(i, a)| (ranks[a.target] - ranks[a.source] - a.span, *i));
            let Some((i, a)) = candidate else {
                break;
            };
            let slack = ranks[a.target] - ranks[a.source] - a.span;
            let shift = if inside[a.source] { slack } else { -slack };
            for v in 0..n {
                if inside[v] {
                    ranks[v] += shift;
                }
            }
            tree[i] = true;
            inside[a.source] = true;
            inside[a.target] = true;
        }
        for v in 0..n {
            assigned[v] |= inside[v];
        }
    }
    tree
}
#[test]
fn feasible_tree_matches_reference() {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut below = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    for _ in 0..500 {
        let n = 1 + below(12) as usize;
        let arcs: Vec<Arc> = (0..below(20))
            .map(|_| arc(below(n as u64) as usize, below(n as u64) as usize, below(3) as i64, 1))
            .collect();
        let start: Vec<i64> = (0..n).map(|_| below(9) as i64 - 4).collect();
        let (mut fast, mut slow) = (start.clone(), start);
        assert_eq!(feasible_tree(n, &arcs, &mut fast), feasible_tree_reference(n, &arcs, &mut slow));
        assert_eq!(fast, slow);
    }
}

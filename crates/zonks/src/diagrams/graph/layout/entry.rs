//! Mermaid's `elk.keepEntryNodeOnTop` (ELK glue `findCyclicEntryNodes`):
//! the entry of each recursive flow, which [`super::place`] ranks above the
//! rest of its flow, as ELK's `FIRST` layer constraint does.
//!
//! Only edges between two items of one container count (self-loops do not),
//! so a weakly connected component lies in one container. A component
//! without an item of in-degree 0 contains a cycle; its entry is the first
//! item, in declaration order, without an incoming edge once the cycles are
//! broken greedily in edge declaration order (an edge that would close a
//! directed cycle is a back edge and skipped). Acyclic components and those
//! fed from outside their cycle pin nothing.
use zonks_flow::meter::{self, Stage, WorkLimit};

/// `(entry, member)` for every other member of each cyclic component, by
/// item index; `parent` is each item's container, `ends` the edges'
/// (source, target) in declaration order. One search per edge of a
/// source-less component: the items each search visits are charged to the
/// render's meter (as ranking), which stops a runaway input explicitly.
pub(super) fn pins(parent: &[Option<usize>], ends: &[(usize, usize)]) -> Result<Vec<(usize, usize)>, WorkLimit> {
    let n = parent.len();
    meter::charge((n + ends.len()) as u64, Stage::Ranking)?;
    let internal: Vec<_> = ends.iter().copied().filter(|&(s, t)| s != t && parent[s] == parent[t]).collect();
    let mut root: Vec<usize> = (0..n).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    let mut in_degree = vec![0usize; n];
    for &(s, t) in &internal {
        in_degree[t] += 1;
        let (a, b) = (find(&mut root, s), find(&mut root, t));
        root[a] = b;
    }
    let component: Vec<usize> = (0..n).map(|i| find(&mut root, i)).collect();
    let mut sourced = vec![false; n];
    for i in (0..n).filter(|&i| in_degree[i] == 0) {
        sourced[component[i]] = true;
    }
    // Greedy cycle breaking, within the source-less components only (no
    // edge leaves a component, so the others cannot change the result).
    let mut forward = vec![vec![]; n];
    let mut residual = vec![0usize; n];
    let (mut seen, mut stamp, mut stack) = (vec![0usize; n], 0, vec![]);
    for &(s, t) in internal.iter().filter(|&&(s, _)| !sourced[component[s]]) {
        // Whether `t` already reaches `s` along the forward edges.
        stamp += 1;
        stack.clear();
        stack.push(t);
        seen[t] = stamp;
        let (mut back, mut visited) = (false, 0u64);
        while let Some(v) = stack.pop() {
            visited += 1;
            if v == s {
                back = true;
                break;
            }
            for &w in &forward[v] {
                if seen[w] != stamp {
                    seen[w] = stamp;
                    stack.push(w);
                }
            }
        }
        meter::charge(visited, Stage::Ranking)?;
        if !back {
            forward[s].push(t);
            residual[t] += 1;
        }
    }
    let mut entry = vec![None; n];
    for i in 0..n {
        let c = component[i];
        if !sourced[c] && entry[c].is_none() && residual[i] == 0 {
            entry[c] = Some(i);
        }
    }
    Ok((0..n).filter_map(|i| entry[component[i]].filter(|&e| e != i).map(|e| (e, i))).collect())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use zonks_flow::meter::{Meter, Stage, scope};

    fn pins(parent: &[Option<usize>], ends: &[(usize, usize)]) -> Vec<(usize, usize)> {
        super::pins(parent, ends).unwrap()
    }

    #[test]
    fn the_searches_are_metered() {
        // A ring of 200 declared from its end, closed by its last edge: each
        // search walks the chain declared so far, about 20,000 visits.
        let n = 200;
        let ends: Vec<_> = (0..n - 1).rev().map(|i| (i, i + 1)).chain([(n - 1, 0)]).collect();
        let run = |limit| scope(Some(Arc::new(Meter::new(Some(limit)))), || super::pins(&vec![None; n], &ends));
        let e = run(10_000).unwrap_err();
        assert_eq!(e.stage, Stage::Ranking);
        assert_eq!(run(30_000).unwrap().len(), n - 1);
    }

    #[test]
    fn a_back_edge_feeding_the_entry_does_not_hide_it() {
        // Mermaid's visual check 79: `san_francisco` is declared first, but
        // the flow starts at `stockholm`, which `end_decision` feeds.
        let parent = [None; 6];
        let ends = [(1, 2), (2, 0), (0, 3), (3, 4), (4, 5), (4, 1)];
        assert_eq!(pins(&parent, &ends), [(1, 0), (1, 2), (1, 3), (1, 4), (1, 5)]);
    }

    #[test]
    fn the_greedy_entry_need_not_be_the_first_used_item() {
        // `a -> b`, `c -> a`, `b -> c`: the last edge closes the cycle.
        assert_eq!(pins(&[None; 3], &[(0, 1), (2, 0), (1, 2)]), [(2, 0), (2, 1)]);
    }

    #[test]
    fn acyclic_and_fed_components_pin_nothing() {
        assert!(pins(&[None; 3], &[(0, 1), (1, 2), (0, 2)]).is_empty());
        // A start node feeds the cycle 1 -> 2 -> 1.
        assert!(pins(&[None; 3], &[(0, 1), (1, 2), (2, 1)]).is_empty());
    }

    #[test]
    fn self_loops_are_ignored() {
        // Without its loop, 0 is a source.
        assert!(pins(&[None; 2], &[(0, 0), (0, 1)]).is_empty());
        // A cycle whose items also loop is still cyclic.
        assert_eq!(pins(&[None; 2], &[(0, 0), (0, 1), (1, 0)]), [(0, 1)]);
    }

    #[test]
    fn each_container_is_its_own_scope() {
        // Group 0 holds the cycle 2 -> 3 -> 2, fed by 1 from outside the
        // group: the edge crossing its border does not count, so the cycle
        // is source-less; the top level (1 and the group) is acyclic.
        let parent = [None, None, Some(0), Some(0)];
        assert_eq!(pins(&parent, &[(1, 2), (2, 3), (3, 2), (1, 0)]), [(2, 3)]);
        // A cycle through the border is not detected.
        assert!(pins(&parent, &[(1, 2), (2, 1)]).is_empty());
    }

    #[test]
    fn the_first_declared_of_several_sources_is_the_entry() {
        // Both back edges leave 2: 0 and 1 are sources of the forward edges.
        assert_eq!(pins(&[None; 3], &[(0, 2), (1, 2), (2, 0), (2, 1)]), [(0, 1), (0, 2)]);
    }

    #[test]
    fn disconnected_cycles_pin_one_entry_each() {
        let ends = [(1, 0), (0, 1), (2, 3), (3, 2)];
        assert_eq!(pins(&[None; 4], &ends), [(1, 0), (2, 3)]);
    }
}

use super::*;
use std::collections::BTreeSet;

/// The split before component slots: one scan of every collection per
/// component, measurements matched by searching the component's records.
fn reference(graph: &MeasuredGraph, lanes: bool) -> Vec<MeasuredGraph> {
    let items: Vec<_> = graph
        .semantic
        .nodes
        .iter()
        .map(|n| Endpoint::Node(n.id))
        .chain(graph.semantic.groups.iter().map(|g| Endpoint::Group(g.id)))
        .collect();
    if items.is_empty() {
        return vec![graph.clone()];
    }
    let index: BTreeMap<_, _> = items.iter().enumerate().map(|(i, &e)| (e, i)).collect();
    let mut parent: Vec<_> = (0..items.len()).collect();
    fn root(parent: &[usize], mut i: usize) -> usize {
        while parent[i] != i {
            i = parent[i];
        }
        i
    }
    let mut join = |a: Endpoint, b: Endpoint| {
        let a = root(&parent, index[&a]);
        let b = root(&parent, index[&b]);
        parent[a.max(b)] = a.min(b);
    };
    for n in &graph.semantic.nodes {
        if let Some(p) = n.parent {
            join(Endpoint::Node(n.id), Endpoint::Group(p));
        }
    }
    for g in &graph.semantic.groups {
        if let Some(p) = g.parent {
            join(Endpoint::Group(g.id), Endpoint::Group(p));
        }
    }
    for e in &graph.semantic.edges {
        join(e.source, e.target);
    }
    if lanes {
        let mut top = graph.semantic.groups.iter().filter(|g| g.parent.is_none());
        if let Some(first) = top.next() {
            for g in top {
                join(Endpoint::Group(first.id), Endpoint::Group(g.id));
            }
        }
    }
    for c in &graph.semantic.rank_constraints {
        join(c.source, c.target);
    }
    for c in &graph.semantic.order_constraints {
        join(c.before, c.after);
    }
    for c in &graph.semantic.same_rank_constraints {
        join(c.first, c.second);
    }
    for c in &graph.semantic.align_constraints {
        join(c.first, c.second);
    }
    let mut sets = BTreeMap::<usize, BTreeSet<Endpoint>>::new();
    for (i, &item) in items.iter().enumerate() {
        sets.entry(root(&parent, i)).or_default().insert(item);
    }
    sets.values()
        .map(|set| {
            let nodes: Vec<_> = graph
                .semantic
                .nodes
                .iter()
                .filter(|n| set.contains(&Endpoint::Node(n.id)))
                .cloned()
                .collect();
            let groups: Vec<_> = graph
                .semantic
                .groups
                .iter()
                .filter(|g| set.contains(&Endpoint::Group(g.id)))
                .cloned()
                .collect();
            let edges: Vec<_> = graph.semantic.edges.iter().filter(|e| set.contains(&e.source)).cloned().collect();
            MeasuredGraph {
                nodes: graph.nodes.iter().filter(|n| nodes.iter().any(|s| s.id == n.id)).cloned().collect(),
                groups: graph.groups.iter().filter(|g| groups.iter().any(|s| s.id == g.id)).cloned().collect(),
                edges: graph.edges.iter().filter(|e| edges.iter().any(|s| s.id == e.id)).cloned().collect(),
                semantic: SemanticGraph {
                    cells: Vec::new(),
                    nodes,
                    groups,
                    edges,
                    rank_constraints: graph
                        .semantic
                        .rank_constraints
                        .iter()
                        .filter(|c| set.contains(&c.source))
                        .cloned()
                        .collect(),
                    order_constraints: graph
                        .semantic
                        .order_constraints
                        .iter()
                        .filter(|c| set.contains(&c.before))
                        .cloned()
                        .collect(),
                    same_rank_constraints: graph
                        .semantic
                        .same_rank_constraints
                        .iter()
                        .filter(|c| set.contains(&c.first))
                        .cloned()
                        .collect(),
                    align_constraints: graph
                        .semantic
                        .align_constraints
                        .iter()
                        .filter(|c| set.contains(&c.first))
                        .copied()
                        .collect(),
                },
            }
        })
        .collect()
}

/// A seeded random graph: nested groups, edges between nodes and groups,
/// constraints and measurements in shuffled orders (and one unknown).
fn random(seed: u64, nodes: u32, groups: u32, edges: u32, constraints: u32) -> MeasuredGraph {
    let mut state = seed;
    let mut next = |n: u32| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 33) % u64::from(n.max(1))) as u32
    };
    let mut g = MeasuredGraph::default();
    for j in 0..groups {
        let mut group = Group::new(1000 + j);
        if j > 0 && next(3) > 0 {
            group.parent = Some(GroupId(1000 + next(j)));
        }
        g.semantic.groups.push(group);
    }
    // Identities out of declaration order.
    for i in 0..nodes {
        let mut node = Node::new((i * 7919) % nodes + 1);
        if groups > 0 && next(3) == 0 {
            node.parent = Some(GroupId(1000 + next(groups)));
        }
        g.semantic.nodes.push(node);
    }
    let ids: Vec<_> = g.semantic.nodes.iter().map(|n| n.id).collect();
    let mut endpoint = || {
        let k = next(nodes + groups);
        if k < nodes {
            Endpoint::Node(ids[k as usize])
        } else {
            Endpoint::Group(GroupId(1000 + k - nodes))
        }
    };
    let sem = &mut g.semantic;
    for e in 0..edges {
        let id = 5000 + (e * 31) % edges;
        sem.edges.push(Edge::new(id, endpoint(), endpoint()));
    }
    for _ in 0..constraints {
        sem.rank_constraints.push(RankConstraint {
            source: endpoint(),
            target: endpoint(),
            min_span: 1,
            provenance: None,
        });
        sem.order_constraints.push(OrderConstraint {
            before: endpoint(),
            after: endpoint(),
            provenance: None,
        });
        sem.align_constraints.push(AlignConstraint {
            first: endpoint(),
            second: endpoint(),
            row: true,
        });
        sem.same_rank_constraints.push(SameRankConstraint {
            first: endpoint(),
            second: endpoint(),
            provenance: None,
        });
    }
    let mut shuffled = |n: usize| {
        let mut order: Vec<_> = (0..n).collect();
        for i in (1..n).rev() {
            order.swap(i, next(i as u32 + 1) as usize);
        }
        order
    };
    let (nodes, groups, edges) = (
        shuffled(g.semantic.nodes.len()),
        shuffled(g.semantic.groups.len()),
        shuffled(g.semantic.edges.len()),
    );
    let sem = &g.semantic;
    g.nodes = (nodes.iter())
        .map(|&i| NodeMeasurement::new(sem.nodes[i].id.0, 10.0, 10.0))
        .chain([NodeMeasurement::new(999_999, 1.0, 1.0)])
        .collect();
    g.groups = (groups.iter()).map(|&i| GroupMeasurement::new(sem.groups[i].id.0)).collect();
    g.edges = (edges.iter()).map(|&i| EdgeMeasurement::new(sem.edges[i].id.0)).collect();
    g
}

#[test]
fn split_matches_the_reference_on_random_graphs() {
    for seed in 0..400 {
        let k = (seed % 17) as u32;
        let graph = random(seed, 3 + k * 3, k % 6, k * 2, k % 4);
        for lanes in [false, true] {
            assert_eq!(split(&graph, component_ids(&graph.semantic, lanes)), reference(&graph, lanes), "{seed}");
        }
    }
}

#[test]
fn split_matches_the_reference_on_large_and_interleaved_graphs() {
    // Connected: a chain declared from its end (deep joins), and 6,000
    // random edges among 1,000 nodes in 20 groups.
    let mut chain = random(1, 1500, 0, 0, 0);
    let ids: Vec<_> = chain.semantic.nodes.iter().map(|n| n.id).collect();
    for (e, w) in ids.windows(2).rev().enumerate() {
        let edge = Edge::new(e as u32, Endpoint::Node(w[0]), Endpoint::Node(w[1]));
        chain.edges.insert(0, EdgeMeasurement::new(edge.id.0));
        chain.semantic.edges.push(edge);
    }
    let dense = random(2, 1000, 20, 6000, 30);
    // Interleaved: even nodes chain by edges, odd ones by constraints only;
    // two top groups join by lanes alone; measurements in reverse.
    let mut mixed = random(3, 200, 0, 0, 0);
    let ids: Vec<_> = mixed.semantic.nodes.iter().map(|n| n.id).collect();
    for i in 2..ids.len() {
        let (a, b) = (Endpoint::Node(ids[i - 2]), Endpoint::Node(ids[i]));
        let sem = &mut mixed.semantic;
        match (i % 2, i % 3) {
            (0, _) => {
                sem.edges.push(Edge::new(i as u32, a, b));
                mixed.edges.insert(0, EdgeMeasurement::new(i as u32));
            }
            (_, 0) => sem.rank_constraints.push(RankConstraint {
                source: a,
                target: b,
                min_span: 1,
                provenance: None,
            }),
            (_, 1) => sem.order_constraints.push(OrderConstraint {
                before: a,
                after: b,
                provenance: None,
            }),
            _ => sem.same_rank_constraints.push(SameRankConstraint {
                first: a,
                second: b,
                provenance: None,
            }),
        }
    }
    for id in [7000, 7001] {
        mixed.semantic.groups.push(Group::new(id));
        mixed.groups.insert(0, GroupMeasurement::new(id));
    }
    mixed.semantic.groups.push(Group::new(7002));
    mixed.groups.insert(0, GroupMeasurement::new(7002));
    mixed.nodes.reverse();
    for (graph, lanes, count) in [(&chain, false, 1), (&dense, false, 1), (&mixed, false, 5), (&mixed, true, 3)] {
        let parts = split(graph, component_ids(&graph.semantic, lanes));
        assert_eq!(parts.len(), count);
        assert_eq!(parts, reference(graph, lanes));
    }
}

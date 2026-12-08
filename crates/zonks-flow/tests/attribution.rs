//! Crossing attribution (feature `attribution`): every judged candidate's
//! routed events are its measured crossings, and its ordering events are the
//! ordering scorer's crossings.
#![cfg(feature = "attribution")]
use zonks_flow::*;

/// A seeded multigraph with labels on every fifth edge.
fn graph(seed: u64) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    append_graph(&mut g, seed, 0);
    g
}

fn append_graph(g: &mut MeasuredGraph, seed: u64, offset: u32) {
    let mut s = seed.wrapping_mul(2654435761).wrapping_add(7);
    let mut next = |n: u64| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) % n
    };
    let n = 8 + next(10);
    for i in 0..n as u32 {
        let w = 60.0 + 10.0 * f64::from(i % 3);
        g.add_node(Node::new(offset + i), NodeMeasurement::new(offset + i, w, 40.0));
    }
    for i in 0..(2 * n) as u32 {
        let (a, b) = (next(n) as u32, next(n) as u32);
        let mut m = EdgeMeasurement::new(offset + i);
        if i % 5 == 3 {
            m.label = Some(Size::new(40.0, 16.0));
        }
        g.add_edge(
            Edge::new(offset + i, Endpoint::Node(NodeId(offset + a)), Endpoint::Node(NodeId(offset + b))),
            m,
        );
    }
}

#[test]
fn events_agree_with_metrics_and_the_scorer() {
    let mut judged = 0;
    let mut mismatched = 0;
    for seed in 0..28 {
        let g = graph(seed);
        for direction in [Direction::Down, Direction::Right, Direction::Up] {
            let options = LayoutOptions {
                direction,
                ..Default::default()
            };
            let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|err| panic!("seed {seed}, direction {direction:?}: {err:?}"));
            // One winner per component; together they are the layout's
            // crossings (components never cross each other).
            let components = r.attribution.iter().map(|c| c.component).max().unwrap() + 1;
            for k in 0..components {
                let winners = r.attribution.iter().filter(|c| c.component == k && c.selected);
                assert_eq!(winners.count(), 1, "seed {seed} component {k}");
            }
            let selected: usize = r.attribution.iter().filter(|c| c.selected).map(|c| c.crossings).sum();
            assert_eq!(selected, r.metrics.crossings, "seed {seed}");
            let bends: usize = r.attribution.iter().filter(|c| c.selected).map(|c| c.bends).sum();
            assert_eq!(bends, r.metrics.bends, "seed {seed}");
            for c in r.attribution.iter().filter(|c| c.outcome == "ok") {
                judged += 1;
                let stage = |s: &str| c.stages.get(s).map_or(0, Vec::len);
                assert_eq!(stage("routed"), c.crossings, "seed {seed} trial {}", c.trial);
                assert_eq!(stage("order"), c.scorer_crossings, "seed {seed} trial {}", c.trial);
                assert!(c.edges.iter().all(|e| !e.method.is_empty() && e.docks.iter().all(Option::is_some)));
                if let Some(mismatch) = &c.first_mismatch {
                    mismatched += 1;
                    let count = |stage: &str| c.stages[stage].iter().filter(|e| [e.a, e.b] == mismatch.pair).count();
                    assert_eq!(mismatch.crossings[0], count("order"));
                    assert_eq!(mismatch.crossings[1], count("placement"));
                    assert_eq!(mismatch.crossings[2], count("channels"));
                    assert_eq!(mismatch.crossings[4], count("routed"));
                    assert!(mismatch.crossings[4] > mismatch.crossings[0]);
                    // Only the selected trial's routes move after routing.
                    assert!(c.selected || mismatch.crossings[3] == mismatch.crossings[4]);
                    // Both connectors are in the orders.
                    let modeled = |id| c.edges.iter().any(|e| e.edge == id && !e.order_segments.is_empty());
                    assert!(mismatch.pair.iter().all(|&id| modeled(id)), "seed {seed} trial {}", c.trial);
                }
                for edge in &c.edges {
                    for segment in &edge.order_segments {
                        assert!(segment.ranks[0] < segment.ranks[1]);
                        assert!(segment.positions.iter().all(|p| p.is_finite()));
                    }
                    // One segment per rank gap, top to bottom.
                    assert!(edge.order_segments.windows(2).all(|w| w[0].ranks[1] == w[1].ranks[0]));
                    if let Some(carrier) = &edge.carrier {
                        assert!(edge.labeled && carrier.start != carrier.end);
                        if let Some(rank) = carrier.rank {
                            assert!(edge.order_segments.iter().any(|s| s.ranks.contains(&rank)));
                        }
                    }
                }
            }
        }
    }
    assert!(judged > 100, "{judged} candidates judged");
    assert!(mismatched > 0, "no candidate with a mismatched pair");
}

#[test]
fn packed_components_attribute_their_own_final_routes() {
    let mut g = graph(0);
    append_graph(&mut g, 0, 100);
    let result = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap();
    let mut winners = result.attribution.iter().filter(|r| r.selected && !r.edges.is_empty());
    for component in 0..2 {
        let record = winners.next().unwrap();
        let routes: Vec<_> = result.scene.edges.iter().filter(|e| e.id.0 / 100 == component).collect();
        let expected = routes
            .iter()
            .enumerate()
            .flat_map(|(i, a)| routes[i + 1..].iter().map(move |b| geometry::route_crossings(&a.points, &b.points)))
            .sum::<usize>();
        assert_eq!(record.crossings, expected);
        assert!(
            record.stages["routed"]
                .iter()
                .all(|event| { [event.a, event.b].iter().all(|id| id.0 / 100 == component) })
        );
    }
    assert!(winners.next().is_none());
}

#[test]
fn order_events_include_crossings_at_child_ports() {
    // The child holds 0 before 1. Their links to the outside pair 2 before 3
    // cross once. Treating both child ports as the box centre loses the pair.
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(0), GroupMeasurement::new(0));
    for id in 0..4 {
        let mut node = Node::new(id);
        node.parent = (id < 2).then_some(GroupId(0));
        g.add_node(node, NodeMeasurement::new(id, 80.0, 40.0));
    }
    let node = |id| Endpoint::Node(NodeId(id));
    for (before, after) in [(0, 1), (2, 3)] {
        g.semantic.order_constraints.push(OrderConstraint {
            before: node(before),
            after: node(after),
            provenance: None,
        });
    }
    for (edge, source, target) in [(0, 0, 3), (1, 1, 2)] {
        g.add_edge(Edge::new(edge, node(source), node(target)), EdgeMeasurement::new(edge));
    }
    let r = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap();
    let winner = r.attribution.iter().find(|r| r.selected).unwrap();
    assert_eq!(winner.scorer_crossings, 1);
    let events = &winner.stages["order"];
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].a, events[0].b), (EdgeId(0), EdgeId(1)));
}

#[test]
fn a_group_end_in_the_leftmost_slot_has_no_inversion_with_its_transits() {
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(0), GroupMeasurement::new(0));
    for id in 0..5 {
        let mut node = Node::new(id);
        node.parent = (id < 2).then_some(GroupId(0));
        g.add_node(node, NodeMeasurement::new(id, if id == 2 { 320.0 } else { 80.0 }, 40.0));
    }
    let node = |id| Endpoint::Node(NodeId(id));
    for (before, after) in [(0, 1), (2, 3), (3, 4)] {
        g.semantic.order_constraints.push(OrderConstraint {
            before: node(before),
            after: node(after),
            provenance: None,
        });
    }
    for (id, source, target) in [(0, Endpoint::Group(GroupId(0)), 2), (1, node(0), 3), (2, node(1), 4)] {
        g.add_edge(Edge::new(id, source, node(target)), EdgeMeasurement::new(id));
    }
    let result = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap();
    let winner = result.attribution.iter().find(|r| r.selected).unwrap();
    assert_eq!(result.metrics.crossings, 0);
    assert!(winner.stages["order"].is_empty());
    assert_eq!(winner.scorer_crossings, 0);
}

#[test]
fn selected_routed_stage_follows_the_finished_geometry() {
    // Three parallel links leave a rightward group. Finishing the winner
    // removes both crossings between the first two of them.
    let mut g = MeasuredGraph::default();
    let mut group = Group::new(0);
    group.direction = Some(Direction::Right);
    g.add_group(group, GroupMeasurement::new(0));
    for id in 0..6 {
        let mut node = Node::new(id);
        node.parent = (id < 3).then_some(GroupId(0));
        g.add_node(node, NodeMeasurement::new(id, 80.0, 40.0));
    }
    let n = |id| Endpoint::Node(NodeId(id));
    let pairs = [
        (n(1), n(2)),
        (n(4), n(5)),
        (n(0), n(3)),
        (n(3), n(5)),
        (n(0), n(3)),
        (n(5), Endpoint::Group(GroupId(0))),
        (n(4), n(3)),
        (n(0), n(3)),
        (n(2), n(4)),
    ];
    for (id, (source, target)) in pairs.into_iter().enumerate() {
        g.add_edge(Edge::new(id as u32, source, target), EdgeMeasurement::new(id as u32));
    }
    let result = layout(LayoutRequest::new(&g, &LayoutOptions::default())).unwrap();
    let winner = result.attribution.iter().find(|r| r.selected).unwrap();
    assert_eq!(result.metrics.crossings, 0);
    assert!(winner.stages["routed"].is_empty());
    assert_eq!(winner.crossings, result.metrics.crossings);
    assert_eq!(winner.bends, result.metrics.bends);
    // The finished geometry also decides the winner's mismatch: none is left.
    assert_eq!(winner.first_mismatch, None);
    // One layering, routed in its first alignment: no other trial is
    // recorded.
    assert_eq!(result.attribution.len(), 1);
}

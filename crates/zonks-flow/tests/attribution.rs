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
    for seed in 0..14 {
        let g = graph(seed);
        for large in [usize::MAX, 1] {
            for direction in [Direction::Down, Direction::Right, Direction::Up] {
                let options = LayoutOptions {
                    direction,
                    large_layout_connectors: large,
                    ..Default::default()
                };
                let r = layout(LayoutRequest::new(&g, &options))
                    .unwrap_or_else(|err| panic!("seed {seed}, direction {direction:?}, connector threshold {large}: {err:?}"));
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
                    assert!(c.edges.iter().all(|e| !e.method.is_empty()));
                }
            }
        }
    }
    assert!(judged > 100, "{judged} candidates judged");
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
}

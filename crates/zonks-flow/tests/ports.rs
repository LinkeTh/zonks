//! Border ports: closed groups whose inner order and outer order agree at
//! their borders. Graphs captured with `FLOW_CAPTURE`, with their options,
//! under `tests/fixtures/ports/`:
//!
//! - `state-composites`: nine composite states (closed groups that are edge
//!   endpoints) in a branching, cyclic web of labelled transitions
//!   (`corpus/upstream/state/e2e-state-diagram-v2-pr-check-should-render-edge-labels-correctly-with-multiple-transitions.mmd`);
//! - `two-subgraphs`: two subgraphs linked by a fan of edges and five
//!   parallel ones, `LR`
//!   (`corpus/upstream/flowchart/e2e-flowchart-nightly-check-dagre-7213-should-render-dagre-edges-with-right-angles-not-curves.mmd`);
//! - `sides-473`: `FUZZ_SIDES` seed 473, shrunk against a base build: a
//!   lean node in a closed group whose bottom holds a requested end and
//!   two ends docked inward toward the group's bottom portal;
//! - `icons-handdrawn`: a flowchart full of icons in the hand-drawn look
//!   (`corpus/upstream/flowchart/e2e-flowchart-nightly-check-handdrawn-should-render-a-flowchart-full-of-icons.mmd`);
//! - `nested-incoming`: a node linked from a member of a closed group that
//!   holds two linked subgroups, `LR`
//!   (`corpus/upstream/flowchart/dev-layout-tests-nested-incoming.mmd`);
//! - `nested-in-and-out`: a node linked into and back out of a closed group
//!   around two subgroups, `TB`
//!   (`corpus/upstream/flowchart/e2e-flowchart-visual-check-53-handle-nested-subgraphs-with-edges-in-and-out.mmd`);
//! - `fuzz-elk-984`: two opposite edges between the same two nodes, one
//!   labelled, whose lanes pass the label against the order both ends keep
//!   (`regressions/flowchart/fuzz-elk-random-984.mmd`);
//! - `fuzz-elk-221`: `regressions/flowchart/fuzz-elk-random-221.mmd` shrunk
//!   against a base build: a labelled edge between two closed groups and
//!   an unlabelled one whose transit at the label's rank lies beyond the
//!   label;
//! - `derived-runs`: a public flowchart shrunk against a base build and
//!   anonymised: a fan of edges into one node passes a label rank, where a
//!   transit beyond the label makes the next transit beyond it keep its side
//!   too.
use zonks_flow::*;

fn fixture(name: &str) -> (MeasuredGraph, LayoutOptions) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ports");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/{name}.{ext}.json")).unwrap_or_else(|e| panic!("{name}.{ext}.json: {e}"));
    (
        serde_json::from_str(&read("graph")).unwrap(),
        serde_json::from_str(&read("options")).unwrap(),
    )
}

/// The crossings of a validated layout: `geometry::route_crossings`, as
/// the engine's metrics count them.
fn crossings(graph: &MeasuredGraph, options: &LayoutOptions) -> usize {
    let result = layout(LayoutRequest::new(graph, options)).expect("a layout");
    validate::scene(graph, options, &result.scene).unwrap();
    result.metrics.crossings
}

fn nested(options: &LayoutOptions) -> LayoutOptions {
    LayoutOptions {
        nested_groups: true,
        ..options.clone()
    }
}

/// At most 4 crossings (`geometry::route_crossings`, the engine metric), in
/// both modes (the composites are closed in both). 3 without the rule that
/// a label whose corridor cannot follow it stays in place
/// (`attach::align_labels`). The rule
/// saves crossings and route search on dense layouts; this layout pays one.
#[test]
fn state_composites_order_across_their_ports() {
    let (g, o) = fixture("state-composites");
    for o in [o.clone(), nested(&o)] {
        let crossings = crossings(&g, &o);
        assert!(crossings <= 4, "{crossings} crossings");
    }
}

/// No candidate of the state test case fails with `blocked-terminal`: a
/// successful layout hides dropped candidates, so this reads every judged
/// candidate (feature `attribution`).
#[test]
#[cfg(feature = "attribution")]
fn state_composites_drop_no_candidate_on_a_blocked_terminal() {
    let (g, o) = fixture("state-composites");
    for o in [o.clone(), nested(&o)] {
        let r = layout(LayoutRequest::new(&g, &o)).expect("a layout");
        let blocked: Vec<_> = (r.attribution.iter())
            .filter(|c| c.outcome == "blocked-terminal")
            .map(|c| (c.trial, c.alignment, c.failure.clone()))
            .collect();
        assert!(!r.attribution.is_empty());
        assert!(blocked.is_empty(), "{blocked:?}");
    }
}

/// The composites are closed groups (endpoints, not linked) in both
/// modes: the switch changes nothing.
#[test]
fn state_composites_lay_out_alike_in_both_modes() {
    let (g, o) = fixture("state-composites");
    let scene = |o: &LayoutOptions| layout(LayoutRequest::new(&g, o)).unwrap().scene;
    assert_eq!(scene(&o), scene(&nested(&o)));
}

#[test]
fn two_subgraphs_cross_nothing_with_shared_layers() {
    let (g, o) = fixture("two-subgraphs");
    assert_eq!(crossings(&g, &o), 0);
}

/// Nested groups' target: no crossing (border ports and the hierarchy
/// sweep's turns of linked siblings).
#[test]
fn two_subgraphs_cross_nothing_nested() {
    let (g, o) = fixture("two-subgraphs");
    assert_eq!(crossings(&g, &nested(&o)), 0);
}

/// Every closed group's portal docks on a side the portal rule gives
/// (`spacing::portal_face`) and on the side its parent's port order filed
/// it on (`ScopeGeometry::portal_sides`): `attach::assign_portals` asserts
/// both in debug builds, so this lays out both fixtures in both modes.
#[test]
fn closed_portals_dock_where_their_parents_ordered_them() {
    for name in ["state-composites", "two-subgraphs"] {
        let (g, o) = fixture(name);
        for o in [o.clone(), nested(&o)] {
            crossings(&g, &o);
        }
    }
}

/// `FUZZ_SIDES` seed 473 (shrunk): with inner ends docked toward their
/// group's portal, a lean node's bottom holds three ends, one requested; a
/// port past the outline's flat edge met the slant above the center, which
/// the requested side rejects. A side holding a requested end docks within
/// `Shape::facing_extent`, so it lays out.
#[test]
fn a_requested_side_on_a_lean_with_inward_ends_lays_out() {
    let (g, o) = fixture("sides-473");
    crossings(&g, &o);
}

/// An end aligned with its facing end keeps a clearance from its side's
/// corners: in the hand-drawn icons flowchart, edge 21 at 4.6 px from node
/// 6's bottom corner would end where the sketched, rounded outline leaves
/// its box (3.7 px off the node).
#[test]
fn aligned_ends_keep_a_clearance_from_their_corners() {
    let (g, o) = fixture("icons-handdrawn");
    let r = layout(LayoutRequest::new(&g, &o)).expect("a layout");
    validate::scene(&g, &o, &r.scene).unwrap();
    let node = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds;
    let edge = r.scene.edges.iter().find(|e| e.id == EdgeId(21)).unwrap();
    let (b, x) = (node(6), edge.points[0].x);
    let c = o.edge_clearance;
    assert!(x - b.x >= c - 1e-6 && b.right() - x >= c - 1e-6, "{x} on {b:?}");
}

/// The narrowest gap between parallel runs of two connectors that share no
/// end, where they overlap: the channel planner keeps its tracks at least
/// half a clearance apart (`channel::TRACK_SPACING`).
fn narrowest_parallel_gap(scene: &LayoutScene) -> f64 {
    let runs: Vec<(usize, bool, f64, f64, f64)> = (scene.edges.iter().enumerate())
        .flat_map(|(k, e)| {
            e.points.windows(2).filter_map(move |w| {
                let (a, b) = (w[0], w[1]);
                if (a.y - b.y).abs() < 1e-6 {
                    Some((k, true, a.y, a.x.min(b.x), a.x.max(b.x)))
                } else if (a.x - b.x).abs() < 1e-6 {
                    Some((k, false, a.x, a.y.min(b.y), a.y.max(b.y)))
                } else {
                    None
                }
            })
        })
        .collect();
    let ends = |k: usize| {
        let p = &scene.edges[k].points;
        (p[0], p[p.len() - 1])
    };
    let mut narrowest = f64::INFINITY;
    for (i, r) in runs.iter().enumerate() {
        for s in &runs[i + 1..] {
            let ((a0, a1), (b0, b1)) = (ends(r.0), ends(s.0));
            if r.0 == s.0 || r.1 != s.1 || a0 == b0 || a1 == b1 {
                continue;
            }
            if r.4.min(s.4) - r.3.max(s.3) > 1e-6 {
                narrowest = narrowest.min((r.2 - s.2).abs());
            }
        }
    }
    narrowest
}

/// A closed group whose one node fans out to five nodes of the closed
/// group below: the bottom border ports keep their places under that node,
/// bunched, while the parent sized the gap between the groups for the
/// ports spread evenly. The kept places would need more tracks than the gap
/// holds, so the side takes the spread, and the channel planner keeps the
/// connectors apart (the general search would route them 2 px apart).
#[test]
fn bunched_border_ports_take_the_spread_their_gap_was_sized_for() {
    let mut g = MeasuredGraph::default();
    for (i, nodes) in [(0u32, 3u32), (1, 5)] {
        let mut m = GroupMeasurement::new(i);
        m.title = Some(Size::new(250.0, 21.0));
        m.padding = Insets {
            top: 8.0,
            right: 24.0,
            bottom: 24.0,
            left: 24.0,
        };
        g.add_group(Group::new(i), m);
        for k in 0..nodes {
            let id = i * 10 + k;
            let mut n = Node::new(id);
            n.parent = Some(GroupId(i));
            g.add_node(n, NodeMeasurement::new(id, 152.0, 66.0));
        }
    }
    for k in 0..5u32 {
        let mut m = EdgeMeasurement::new(k);
        m.target_marker = Marker {
            length: 14.5,
            width: 14.0,
            stacks: false,
        };
        g.add_edge(Edge::new(k, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(10 + k))), m);
    }
    let options = LayoutOptions {
        node_spacing: 50.0,
        rank_spacing: 50.0,
        nested_groups: true,
        ..Default::default()
    };
    let result = layout(LayoutRequest::new(&g, &options)).expect("a layout");
    validate::scene(&g, &options, &result.scene).unwrap();
    let gap = narrowest_parallel_gap(&result.scene);
    assert!(gap >= options.edge_clearance / 2.0, "runs {gap} apart");
}

/// An outer end whose links on its layer side all reach one closed group
/// aligns with their border ports, where the portals dock, not with even
/// slots on the group's side: its link runs straight.
#[test]
fn a_lone_outer_end_aligns_with_its_border_port() {
    for (name, edge) in [("nested-incoming", 1), ("nested-in-and-out", 0)] {
        let (graph, options) = fixture(name);
        let result = layout(LayoutRequest::new(&graph, &options)).expect("a layout");
        validate::scene(&graph, &options, &result.scene).unwrap();
        let e = result.scene.edges.iter().find(|e| e.id == EdgeId(edge)).unwrap();
        let mut points = e.points.clone();
        geometry::simplify(&mut points);
        assert_eq!(points.len(), 2, "{name}: edge {edge} bends: {points:?}");
    }
}

/// An edge to a titled closed group itself ends on its top border, above the
/// title band, so its lone dock takes the side's centre, not a place beside
/// the title (jdi #53: `X --> C` into a composite state).
#[test]
fn an_edge_to_a_titled_group_docks_on_its_centre() {
    // Edge 0 from node 0 to group 0 around nodes 1 to 3; with `inward`, edge
    // 3 from the group to node 1 shares its top side.
    let dock = |inward: bool| {
        let mut g = MeasuredGraph::default();
        let mut m = GroupMeasurement::new(0);
        m.title = Some(Size::new(10.0, 21.0));
        m.padding = Insets::uniform(8.0);
        g.add_group(Group::new(0), m);
        for id in 0..4u32 {
            let mut n = Node::new(id);
            n.parent = (id > 0).then_some(GroupId(0));
            g.add_node(n, NodeMeasurement::new(id, 136.0, 37.0));
        }
        let mut measured = EdgeMeasurement::new(0);
        measured.target_marker = Marker {
            length: 5.5,
            width: 12.0,
            stacks: false,
        };
        g.add_edge(Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Group(GroupId(0))), measured);
        for (id, target) in [(1, 2), (2, 3)] {
            g.add_edge(
                Edge::new(id, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(target))),
                EdgeMeasurement::new(id),
            );
        }
        if inward {
            g.add_edge(
                Edge::new(3, Endpoint::Group(GroupId(0)), Endpoint::Node(NodeId(1))),
                EdgeMeasurement::new(3),
            );
        }
        let options = LayoutOptions {
            nested_groups: true,
            ..Default::default()
        };
        let result = layout(LayoutRequest::new(&g, &options)).expect("a layout");
        validate::scene(&g, &options, &result.scene).unwrap();
        let group = result.scene.groups.iter().find(|g| g.id == GroupId(0)).unwrap();
        let edge = result.scene.edges.iter().find(|e| e.id == EdgeId(0)).unwrap();
        let at = *edge.points.last().unwrap();
        assert!((at.y - group.bounds.y).abs() <= 1e-6, "docks at {at:?} off the top of {:?}", group.bounds);
        (at.x, group.bounds, group.title_band(options.edge_clearance).unwrap())
    };
    let (x, bounds, _) = dock(false);
    assert!((x - bounds.center().x).abs() <= 1e-6, "docks at {x} on {bounds:?}");
    // An edge from the group to a member crosses the title band from the
    // top border: the side keeps the title's hole.
    let (x, _, band) = dock(true);
    assert!(x <= band.x || x >= band.right(), "docks at {x} in the title band {band:?}");
}

/// The wide outside node is between the destinations of the two member
/// links. Its link to the group can take the middle slot on their common
/// face, even when the outside node's centre is beyond both inner docks.
#[test]
fn a_group_endpoint_follows_the_outside_order_between_transit_ports() {
    for direction in [Direction::Down, Direction::Right] {
        let mut graph = MeasuredGraph::default();
        let mut group = GroupMeasurement::new(0);
        group.padding = Insets::uniform(16.0);
        graph.add_group(Group::new(0), group);
        for id in 0..5 {
            let mut node = Node::new(id);
            node.parent = (id < 2).then_some(GroupId(0));
            let across = if id == 2 { 320.0 } else { 80.0 };
            let (w, h) = if direction.horizontal() { (40.0, across) } else { (across, 40.0) };
            graph.add_node(node, NodeMeasurement::new(id, w, h));
        }
        let node = |id| Endpoint::Node(NodeId(id));
        for (before, after) in [(0, 1), (3, 2), (2, 4)] {
            graph.semantic.order_constraints.push(OrderConstraint {
                before: node(before),
                after: node(after),
                provenance: None,
            });
        }
        for (id, source, target) in [(0, Endpoint::Group(GroupId(0)), 2), (1, node(0), 3), (2, node(1), 4)] {
            graph.add_edge(Edge::new(id, source, node(target)), EdgeMeasurement::new(id));
        }
        let options = LayoutOptions {
            nested_groups: true,
            direction,
            ..Default::default()
        };
        let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
        let mut ports = result.scene.portals;
        assert!(ports.iter().all(|p| p.side == direction.outgoing()));
        let across = |p: &PortalPlacement| if direction.horizontal() { p.position.y } else { p.position.x };
        ports.sort_by(|a, b| across(a).total_cmp(&across(b)));
        assert_eq!(ports.iter().map(|p| p.edge.0).collect::<Vec<_>>(), [1, 0, 2], "{direction:?}");
        assert_eq!(result.metrics.crossings, 0, "{direction:?}");
    }
}

/// Node 3 reaches the inner group through one label. Sorting its group dock
/// by the label alone makes the first half of the link cross a transit.
#[test]
fn a_group_dock_orders_a_labeled_link_by_its_outside_node() {
    let mut graph = MeasuredGraph::default();
    graph.add_group(Group::new(0), GroupMeasurement::new(0));
    let mut child = Group::new(1);
    child.parent = Some(GroupId(0));
    graph.add_group(child, GroupMeasurement::new(1));
    for id in 0..7 {
        let mut node = Node::new(id);
        node.parent = match id {
            0 | 1 => Some(GroupId(1)),
            2 | 3 => Some(GroupId(0)),
            _ => None,
        };
        graph.add_node(node, NodeMeasurement::new(id, 80.0, 40.0));
    }
    let n = |id| Endpoint::Node(NodeId(id));
    for (id, source, target, label_width) in [
        (0, 3, n(6), None),
        (1, 2, n(1), Some(140.0)),
        (2, 5, n(0), None),
        (3, 3, n(4), None),
        (4, 3, Endpoint::Group(GroupId(1)), Some(40.0)),
    ] {
        let mut measurement = EdgeMeasurement::new(id);
        measurement.label = label_width.map(|w| Size::new(w, 20.0));
        graph.add_edge(Edge::new(id, n(source), target), measurement);
    }
    assert_eq!(crossings(&graph, &LayoutOptions::default()), 0);
}

/// The unlabelled edge of the pair (17) passes the other's label on the side
/// both ends keep, rather than cross the labelled edge (20) twice: at the
/// usual crossing cost the search keeps both crossings.
#[test]
fn a_pair_crossing_twice_detours_around_the_label() {
    let (graph, options) = fixture("fuzz-elk-984");
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
    let route = |id| &result.scene.edges.iter().find(|e| e.id == EdgeId(id)).unwrap().points;
    assert_eq!(geometry::route_crossings(route(17), route(20)), 0);
}

/// An unlabelled edge whose transit at a label rank lies beyond the label
/// (ordering and placement keep it on the far side) takes that transit
/// rather than cross the labelled edge twice.
#[test]
fn a_transit_beyond_a_label_keeps_its_side() {
    no_pair_crosses_twice("fuzz-elk-221");
}

/// A transit that keeps its side beyond a label is a fixed run for the
/// transits beyond it: they keep their side as well.
#[test]
fn a_transit_beyond_a_kept_transit_keeps_its_side() {
    no_pair_crosses_twice("derived-runs");
}

fn no_pair_crosses_twice(name: &str) {
    let (graph, options) = fixture(name);
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap();
    let edges = &result.scene.edges;
    for (i, a) in edges.iter().enumerate() {
        for b in &edges[i + 1..] {
            let crossings = geometry::route_crossings(&a.points, &b.points);
            assert!(crossings < 2, "{name}: edges {:?} and {:?} cross {crossings} times", a.id, b.id);
        }
    }
}

use super::*;
#[test]
fn large_scope_counts_visible_segments_and_its_own_labels() {
    use crate::{geometry::Size, hierarchy::Hierarchy};
    let mut graph = MeasuredGraph::default();
    for id in [10, 11] {
        graph.add_group(Group::new(id), GroupMeasurement::new(id));
    }
    for (id, parent) in [(0, 10), (1, 10), (2, 11)] {
        let mut node = Node::new(id);
        node.parent = Some(GroupId(parent));
        graph.add_node(node, NodeMeasurement::new(id, 20.0, 20.0));
    }
    let label = Some(Size::new(10.0, 6.0));
    // Forty labelled edges cross the groups. Forty edges stay in group 10,
    // as does an invisible labelled edge. Use non-contiguous measurement IDs.
    for i in 0..81 {
        let crosses = i < 40;
        let to = if crosses { 2 } else { 1 };
        let id = 200 + i;
        let mut edge = Edge::new(id, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(to)));
        edge.visible = i < 80;
        let mut m = EdgeMeasurement::new(id);
        if crosses || !edge.visible {
            m.label = label;
        }
        graph.add_edge(edge, m);
    }
    let classify = |graph: &MeasuredGraph, threshold| {
        let options = LayoutOptions {
            large_layout_connectors: threshold,
            ..Default::default()
        };
        let h = Hierarchy::build(graph, &options).unwrap();
        Structure::of(&LayoutRequest::new(graph, &options), &h)
    };
    let default = LayoutOptions::default().large_layout_connectors;
    // The crossing labels are owned by the root, not by the groups they pass through.
    assert_eq!(classify(&graph, default), Structure::Sparse);
    for m in &mut graph.edges[40..60] {
        m.label = label;
    }
    graph.edges.reverse();
    assert_eq!(classify(&graph, default), Structure::LargeScope);
    // Group 10 has 80 visible segments and 20 centre labels, but the
    // component still has only 80 visible connectors for a custom threshold.
    assert_eq!(classify(&graph, default - 1), Structure::Sparse);
    assert_eq!(classify(&graph, 80), Structure::Large);
    assert_eq!(classify(&graph, 0), Structure::Large);
    assert_eq!(classify(&graph, usize::MAX), Structure::Sparse);
}

fn internal(code: &str) -> Diagnostic {
    Diagnostic::new(code, "engine invariant")
}
#[test]
fn a_round_reports_internal_failures_only_without_others() {
    let search = LayoutError::SearchExhausted(Diagnostic::new("blocked-terminal", ""));
    let mut round = RoundErrors::default();
    round.note(LayoutError::Internal(internal("open-group-order")));
    round.note(search.clone());
    round.note(LayoutError::Internal(internal("rank-feasibility")));
    assert_eq!(round.error(), Some(search));
    let mut round = RoundErrors::default();
    round.note(LayoutError::Internal(internal("open-group-order")));
    round.note(LayoutError::Internal(internal("rank-feasibility")));
    assert_eq!(round.error(), Some(LayoutError::Internal(internal("open-group-order"))));
    assert_eq!(RoundErrors::default().error(), None);
}
#[test]
fn a_failed_layout_relates_its_internal_failures() {
    let both = [internal("open-group-order"), internal("rank-feasibility")];
    let error = report(LayoutError::SearchExhausted(Diagnostic::new("blocked-terminal", "")), &both);
    assert_eq!(error.diagnostic().unwrap().code, "blocked-terminal");
    assert_eq!(error.diagnostic().unwrap().related(), &both[..]);
    // An internal error relates only the others.
    let error = report(LayoutError::Internal(both[0].clone()), &both);
    assert_eq!(error.diagnostic().unwrap().related(), &both[1..]);
}
fn m(crossings: usize, bends: usize, area: f64) -> Measures {
    Measures { crossings, bends, area }
}
#[test]
fn alternatives_trade_at_most_bends_per_crossing() {
    // Against an initial winner with 3 crossings, 20 bends, at equal area.
    let k = BENDS_PER_CROSSING;
    let w = m(3, 20, 100.0);
    let admits = |c, b| admitted(w, m(c, b, 100.0), w);
    assert!(admits(2, 20 + k));
    assert!(!admits(2, 21 + k));
    assert!(admits(0, 20 + 3 * k));
    assert!(admits(3, 19));
    // Never more crossings, never an equal trade.
    assert!(!admits(4, 0));
    assert!(!admits(3, 20));
    // Saved crossings grow the area by an area trade's step only when they
    // are more than its allowance (`area_trades_go_both_ways`); a
    // crossing-free solve admits any area; saved bends alone grow it by at
    // most the inverse of `AREA_TRADE`.
    assert!(admitted(w, m(2, 20, 100.0 / AREA_TRADE - 0.01), w));
    assert!(!admitted(w, m(2, 20, 100.0 / AREA_TRADE), w));
    assert!(admitted(w, m(0, 20, 1e9), w));
    assert!(admitted(w, m(3, 19, 100.0 / AREA_TRADE), w));
    assert!(!admitted(w, m(3, 19, 100.0 / AREA_TRADE + 0.01), w));
}
#[test]
fn equal_crossings_and_bends_admit_a_smaller_area() {
    let w = m(3, 20, 100.0);
    assert!(admitted(w, m(3, 20, 99.9), w));
    assert!(!admitted(w, m(3, 20, 100.0), w));
}
#[test]
fn area_trades_are_bounded_by_the_reference() {
    // 100 crossings: 2 % is 2 more; 50 bends: 10 % is 5 more.
    let r = m(100, 50, 1000.0);
    let admits = |c, b, a| admitted(r, m(c, b, a), r);
    assert!(admits(102, 55, 800.0));
    assert!(admits(101, 50, 800.0));
    assert!(!admits(101, 50, 800.001));
    assert!(!admits(103, 50, 800.0));
    assert!(!admits(100, 56, 800.0));
    // Rounded up: 51 bends allow 6 more; few crossings still allow one.
    let r = m(3, 51, 1000.0);
    assert!(admitted(r, m(4, 57, 800.0), r));
    assert!(!admitted(r, m(5, 51, 800.0), r));
    assert!(!admitted(r, m(3, 58, 800.0), r));
    let r = m(0, 0, 1000.0);
    assert!(admitted(r, m(1, 0, 800.0), r));
    assert!(!admitted(r, m(1, 1, 800.0), r));
}
#[test]
fn area_trades_go_both_ways() {
    // Per step of `AREA_TRADE` (0.8, 0.64, ...) of the area: 2 % more
    // crossings and 10 % more bends of the reference's (100 and 50).
    let r = m(100, 50, 1000.0);
    let admits = |c, b, a| admitted(r, m(c, b, a), r);
    assert!(admits(104, 60, 640.0));
    assert!(!admits(105, 50, 640.0));
    assert!(!admits(104, 61, 640.0));
    assert!(admits(112, 80, 100.0));
    assert!(!admits(113, 50, 100.0));
    // Growing by a step takes saving more than a step's allowance.
    assert!(admits(97, 50, 1000.0 / AREA_TRADE));
    assert!(!admits(98, 50, 1000.0 / AREA_TRADE));
    assert!(admits(98, 50, 1000.0 / AREA_TRADE - 0.01));
    assert!(admits(95, 50, 1000.0 / AREA_TRADE / AREA_TRADE));
    assert!(!admits(96, 50, 1000.0 / AREA_TRADE / AREA_TRADE));
}
#[test]
fn area_trades_never_lose_more_than_the_allowance_or_come_undone() {
    let r = m(100, 50, 1000.0);
    // A trade from an incumbent better than the reference keeps within the
    // allowance of the incumbent too.
    let improved = m(60, 50, 1000.0);
    assert!(admitted(improved, m(62, 55, 800.0), r));
    assert!(!admitted(improved, m(63, 50, 800.0), r));
    assert!(!admitted(improved, m(101, 50, 800.0), r));
    // Inside the region a trade stays within the reference's allowance.
    let traded = m(102, 55, 800.0);
    assert!(admitted(traded, m(101, 52, 790.0), r));
    assert!(!admitted(traded, m(101, 63, 790.0), r));
    // Neither the reference nor a better solve outside the region undoes it,
    // unless that solve saves more than the allowance (2 crossings and 5
    // bends: 44 in trade score).
    assert!(!admitted(traded, r, r));
    assert!(!admitted(m(101, 50, 750.0), m(99, 50, 900.0), r));
    assert!(admitted(m(101, 50, 750.0), m(98, 50, 900.0), r));
    assert!(admitted(traded, m(99, 50, 900.0), r));
    assert!(!admitted(m(100, 50, 750.0), m(98, 50, 900.0), r));
}
#[test]
fn admissions_never_cycle() {
    // Every admission lowers the trade score less the allowance inside the
    // region, or keeps it and lowers the area; check pairs and triples on
    // a grid around the reference.
    // A reference with a flat allowance of one crossing, and one whose
    // allowance grows with every step (2 crossings and 1 bend per step),
    // with areas across all steps.
    let cases = [(m(10, 10, 100.0), 8..=12, 6..=14, 1.0), (m(100, 10, 1000.0), 86..=102, 2..=12, 10.0)];
    for (r, crossings, bends, scale) in cases {
        let mut grid = vec![];
        for c in crossings.clone().step_by(2).chain([r.crossings + 1]) {
            for b in bends.clone().step_by(4) {
                for a in [20.0, 26.0, 30.0, 40.0, 60.0, 79.0, 80.0, 81.0, 100.0, 120.0] {
                    grid.push(m(c, b, a * scale));
                }
            }
        }
        for &x in &grid {
            for &y in &grid {
                if !admitted(x, y, r) {
                    continue;
                }
                assert!(!admitted(y, x, r), "{x:?} <-> {y:?}");
                for &z in &grid {
                    assert!(!(admitted(y, z, r) && admitted(z, x, r)), "{x:?} -> {y:?} -> {z:?} -> {x:?}");
                }
            }
        }
        // A cycle: out of the region, deep into it, back up
        // within it, out again.
        let (o, i1, i2) = (m(88, 4, 900.0), m(100, 10, 260.0), m(91, 10, 786.0));
        let r = m(100, 10, 1000.0);
        assert!(!(admitted(o, i1, r) && admitted(i1, i2, r) && admitted(i2, o, r)));
    }
}

#[test]
fn area_trade_steps_count_the_trades_below_the_reference() {
    assert_eq!(trade_steps_of(f64::NAN, 100.0), 0);
    assert_eq!(trade_steps_of(0.0, 0.0), 0);
    assert_eq!(trade_steps_of(80.0, 100.0), 1);
    assert_eq!(trade_steps_of(1.0, 100.0), AREA_TRADE_STEPS);
}

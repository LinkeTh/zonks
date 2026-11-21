use super::{component_budget, relaxed_budget};
use crate::model::*;
#[test]
fn a_large_component_does_not_starve_the_small_ones() {
    // Nothing left after a large component: a later one keeps its own
    // allowance; with allowance left over it takes the remainder.
    assert_eq!(component_budget(0, 20_000, 3), 60_000);
    assert_eq!(component_budget(500_000, 20_000, 3), 500_000);
    assert_eq!(component_budget(0, 0, 3), 0);
}
#[test]
fn the_relaxed_retry_keeps_its_per_connector_allowance() {
    // A component of many connectors with a small resolved share: the retry
    // gets the relaxed budget's own allowance for them (four times the
    // default per connector), not only four times the fixed default.
    let mut graph = MeasuredGraph::default();
    for id in 0..=200 {
        graph.add_node(Node::new(id), NodeMeasurement::new(id, 40.0, 20.0));
    }
    for id in 0..200 {
        graph.add_edge(
            Edge::new(id, Endpoint::Node(NodeId(id)), Endpoint::Node(NodeId(id + 1))),
            EdgeMeasurement::new(id),
        );
    }
    let request = WorkBudget {
        search_expansions: 1_000,
        search_expansions_per_edge: 0,
        ..WorkBudget::default()
    };
    // The component's share as `layout` resolves it.
    let mut component = request;
    component.search_expansions = request.expansions_for(&graph);
    let relaxed = relaxed_budget(&component, &graph);
    let promised = request.relaxed().expansions_for(&graph);
    assert_eq!(promised, 4 * 20_000 * 200);
    assert_eq!(relaxed.search_expansions, promised);
    assert_eq!(relaxed.search_expansions_per_edge, 0);
    assert!(!relaxed.retry_relaxed);
}

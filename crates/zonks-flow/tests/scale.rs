use zonks_flow::*;
#[test]
fn long_edges_use_constant_storage_across_many_occupied_ranks() {
    let mut graph = MeasuredGraph::default();
    for i in 0..160 {
        graph.add_node(Node::new(i), NodeMeasurement::new(i, 50.0, 30.0));
    }
    for (a, b) in (0..159).map(|i| (i, i + 1)).chain((0..158).map(|i| (i, 159))) {
        let id = graph.semantic.edges.len() as u32;
        let mut edge = Edge::new(id, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b)));
        edge.visible = false;
        graph.add_edge(edge, EdgeMeasurement::new(id));
    }
    let options = LayoutOptions::default();
    let mut request = LayoutRequest::new(&graph, &options);
    request.budget.grid_vertices = 800;
    request.budget.candidates = 1;
    request.budget.ordering_sweeps = 0;
    request.budget.rank_pivots = 0;
    let result = layout(request).unwrap();
    assert!(result.metrics.working_nodes <= graph.nodes.len() + 2 * graph.edges.len());
    assert!(result.metrics.working_nodes < 500);
    assert_eq!(result.scene.nodes[159].rank - result.scene.nodes[0].rank, 159);
    validate::scene(&graph, &options, &result.scene).unwrap();
}

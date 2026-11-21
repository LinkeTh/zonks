#[path = "fixtures/mod.rs"]
mod fixtures;
use zonks_flow::*;
fn scale(graph: &mut MeasuredGraph, options: &mut LayoutOptions, factor: f64) {
    let size = |s: &mut Size| {
        s.width *= factor;
        s.height *= factor;
    };
    let insets = |i: &mut Insets| {
        i.top *= factor;
        i.right *= factor;
        i.bottom *= factor;
        i.left *= factor;
    };
    for n in &mut graph.nodes {
        size(&mut n.size);
        insets(&mut n.margins);
    }
    for g in &mut graph.groups {
        if let Some(s) = &mut g.title {
            size(s);
        }
        insets(&mut g.padding);
    }
    for e in &mut graph.edges {
        if let Some(s) = &mut e.label {
            size(s);
        }
        for m in [&mut e.source_marker, &mut e.target_marker] {
            m.length *= factor;
            m.width *= factor;
        }
    }
    options.node_spacing *= factor;
    options.rank_spacing *= factor;
    options.edge_clearance *= factor;
    options.component_spacing *= factor;
}
#[test]
fn a_chain_has_no_declaration_displacement_even_with_long_edge_dummies() {
    let (_, graph) = fixtures::corpus().into_iter().find(|(name, _)| *name == "long-chain").unwrap();
    let result = layout(LayoutRequest::new(&graph, &LayoutOptions::default())).unwrap();
    assert_eq!(result.metrics.declaration_displacement, 0);
    assert!(result.scene.nodes.iter().all(|n| n.order == 0));
}
#[test]
fn uniform_scale_preserves_selected_topology_and_geometry() {
    for (name, graph) in fixtures::corpus() {
        let options = LayoutOptions::default();
        let original = layout(LayoutRequest::new(&graph, &options)).unwrap();
        for factor in [0.5, 2.0] {
            let mut scaled = graph.clone();
            let mut settings = options.clone();
            scale(&mut scaled, &mut settings, factor);
            let result = layout(LayoutRequest::new(&scaled, &settings)).unwrap();
            assert_eq!(original.metrics.crossings, result.metrics.crossings, "{name}");
            assert_eq!(original.metrics.bends, result.metrics.bends, "{name}");
            for (a, b) in original.scene.nodes.iter().zip(&result.scene.nodes) {
                assert_eq!((a.rank, a.order), (b.rank, b.order), "{name}");
                assert!((a.bounds.x * factor - b.bounds.x).abs() < 1e-6);
                assert!((a.bounds.y * factor - b.bounds.y).abs() < 1e-6);
            }
            for (a, b) in original.scene.edges.iter().zip(&result.scene.edges) {
                assert_eq!(a.points.len(), b.points.len(), "{name}");
                for (p, q) in a.points.iter().zip(&b.points) {
                    assert!(Point::new(p.x * factor, p.y * factor).distance(*q) < 1e-6, "{name}");
                }
            }
        }
    }
}

#[test]
fn large_label_and_marker_expand_only_their_channel() {
    let mut graph = MeasuredGraph::default();
    for id in 0..4 {
        graph.add_node(Node::new(id), NodeMeasurement::new(id, 100.0, 40.0));
    }
    for id in 0..3 {
        graph.add_edge(
            Edge::new(id, Endpoint::Node(NodeId(id)), Endpoint::Node(NodeId(id + 1))),
            EdgeMeasurement::new(id),
        );
    }
    let options = LayoutOptions::default();
    let before = layout(LayoutRequest::new(&graph, &options)).unwrap();
    graph.edges[0].label = Some(Size::new(80.0, 300.0));
    graph.edges[0].target_marker = Marker {
        length: 60.0,
        width: 12.0,
        stacks: false,
    };
    let after = layout(LayoutRequest::new(&graph, &options)).unwrap();
    let gap = |s: &LayoutScene, a: usize, b: usize| s.nodes[b].bounds.y - s.nodes[a].bounds.bottom();
    assert!(gap(&after.scene, 0, 1) > gap(&before.scene, 0, 1) + 300.0);
    assert!((gap(&after.scene, 2, 3) - gap(&before.scene, 2, 3)).abs() < 1e-6);
    assert_eq!(after.metrics.declaration_displacement, 0);
}
#[test]
fn compactness_regression_on_labeled_cycles_and_nested_groups() {
    let cases = fixtures::corpus();
    let options = LayoutOptions::default();
    for (name, area_limit) in [("cycles-loops-parallel-labels", 800_000.0), ("nested-mixed-directions", 2_500_000.0)] {
        let graph = &cases.iter().find(|(n, _)| *n == name).unwrap().1;
        let result = layout(LayoutRequest::new(graph, &options)).unwrap();
        assert!(result.metrics.area < area_limit, "{name}: {}", result.metrics.area);
    }
}

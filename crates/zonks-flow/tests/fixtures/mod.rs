use zonks_flow::*;

pub fn corpus() -> Vec<(&'static str, MeasuredGraph)> {
    let mut cases = Vec::new();
    let mut branches = nodes(8);
    for (a, b) in [(0, 1), (0, 2), (0, 3), (1, 4), (2, 4), (3, 5), (4, 6), (5, 6), (6, 7)] {
        edge(&mut branches, a, b, false);
    }
    cases.push(("branches-and-joins", branches));
    let mut cycles = nodes(6);
    for (a, b) in [(0, 1), (1, 2), (2, 0), (2, 3), (3, 4), (4, 5), (5, 3), (3, 3), (0, 1)] {
        edge(&mut cycles, a, b, true);
    }
    cases.push(("cycles-loops-parallel-labels", cycles));
    let mut nested = nodes(6);
    for (id, parent, direction) in [
        (10, None, Direction::Right),
        (20, Some(GroupId(10)), Direction::Up),
        (30, None, Direction::Left),
    ] {
        let mut g = Group::new(id);
        g.parent = parent;
        g.label = format!("Scope {id}");
        g.direction = Some(direction);
        let mut m = GroupMeasurement::new(id);
        m.title = Some(Size::new(100.0, 24.0));
        nested.add_group(g, m);
    }
    for n in &mut nested.semantic.nodes {
        n.parent = match n.id.0 {
            0 | 1 => Some(GroupId(20)),
            2 => Some(GroupId(10)),
            3 | 4 => Some(GroupId(30)),
            _ => None,
        };
    }
    for (a, b) in [(0, 1), (1, 2), (2, 0), (1, 3), (3, 4), (4, 5), (5, 0)] {
        edge(&mut nested, a, b, a == 1);
    }
    let id = nested.semantic.edges.len() as u32;
    let mut marker = EdgeMeasurement::new(id);
    marker.source_marker = Marker {
        length: 14.0,
        width: 10.0,
        stacks: false,
    };
    marker.target_marker = marker.source_marker;
    nested.add_edge(Edge::new(id, Endpoint::Group(GroupId(20)), Endpoint::Node(NodeId(0))), marker);
    cases.push(("nested-mixed-directions", nested));
    let mut chain = nodes(32);
    for i in 0..31 {
        edge(&mut chain, i, i + 1, i % 9 == 0);
    }
    edge(&mut chain, 0, 31, false);
    cases.push(("long-chain", chain));
    let mut dense = nodes(12);
    for i in 0..12 {
        for j in i + 1..12 {
            if (i * 3 + j) % 3 == 0 {
                edge(&mut dense, i, j, false);
            }
        }
    }
    cases.push(("dense-dag", dense));
    let mut isolated = nodes(9);
    for (a, b) in [(0, 1), (1, 0), (2, 3), (3, 4), (5, 6), (6, 5)] {
        edge(&mut isolated, a, b, true);
    }
    cases.push(("disconnected-label-extents", isolated));
    cases
}
fn nodes(count: u32) -> MeasuredGraph {
    let mut graph = MeasuredGraph::default();
    for id in 0..count {
        let mut node = Node::new(id);
        node.label = format!("Node {id}");
        let mut measurement = NodeMeasurement::new(id, 65.0 + (id % 4) as f64 * 23.0, 36.0 + (id % 3) as f64 * 13.0);
        measurement.shape = match id % 3 {
            0 => Shape::Rectangle,
            1 => Shape::Diamond,
            _ => Shape::Ellipse,
        };
        graph.add_node(node, measurement);
    }
    graph
}
fn edge(graph: &mut MeasuredGraph, a: u32, b: u32, label: bool) {
    let id = graph.semantic.edges.len() as u32;
    let mut edge = Edge::new(id, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b)));
    let mut measurement = EdgeMeasurement::new(id);
    if label {
        edge.label = Some(format!("Connection {id}"));
        measurement.label = Some(Size::new(115.0 + (id % 3) as f64 * 25.0, 24.0));
    }
    graph.add_edge(edge, measurement);
}

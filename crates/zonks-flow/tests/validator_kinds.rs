//! Valid inputs whose scenes fail geometry checks that are limits of the
//! input, not engine invariants (`validate::check_kind`): they lay out, or
//! fail explicitly, and never as an engine invariant failure.
use zonks_flow::*;

/// Two sibling groups without padding, each with a 40x40 node; a loop on
/// the first node with a 20 wide label and an edge to the second node: with
/// shared layers the first group would grow around the label over its
/// sibling (`node-overlap`), so the label goes to the shelf. Here with a
/// `label`-high loop label and `padding`.
fn crowded_siblings_with(label: f64, padding: f64) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        let mut m = GroupMeasurement::new(100 + i);
        m.padding = Insets::uniform(padding);
        g.add_group(Group::new(100 + i), m);
        let mut node = Node::new(i);
        node.parent = Some(GroupId(100 + i));
        g.add_node(node, NodeMeasurement::new(i, 40.0, 40.0));
    }
    let mut looped = EdgeMeasurement::new(0);
    looped.label = Some(Size::new(20.0, label));
    g.add_edge(Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(0))), looped);
    g.add_edge(
        Edge::new(1, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
        EdgeMeasurement::new(1),
    );
    g
}

/// Two 40x40 nodes, one edge with a label 1e-8 wide (`label-carrier`).
fn hair_thin_label() -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        g.add_node(Node::new(i), NodeMeasurement::new(i, 40.0, 40.0));
    }
    let mut m = EdgeMeasurement::new(0);
    m.label = Some(Size::new(1e-8, 20.0));
    g.add_edge(Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), m);
    g
}

#[test]
fn independent_validation_requires_exactly_one_hidden_label() {
    let mut graph = hair_thin_label();
    graph.semantic.edges[0].visible = false;
    graph.edges[0].label = Some(Size::new(32.0, 12.0));
    let options = LayoutOptions::default();
    let mut scene = layout(LayoutRequest::new(&graph, &options)).unwrap().scene;
    let label = scene.labels.pop().expect("a placed hidden label");
    for count in [0, 2] {
        scene.labels = vec![label.clone(); count];
        assert!(matches!(validate::scene(&graph, &options, &scene),
            Err(LayoutError::InvalidGeometry(ds)) if ds.iter().any(|d| d.code == "label-coverage")));
    }
}

/// Two 1e-10 x 1e-10 nodes and one unmarked edge (`docking`).
fn dust_nodes() -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        g.add_node(Node::new(i), NodeMeasurement::new(i, 1e-10, 1e-10));
    }
    let mut m = EdgeMeasurement::new(0);
    m.target_marker = Marker {
        length: 0.0,
        width: 0.0,
        stacks: false,
    };
    g.add_edge(Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), m);
    g
}

/// The outcome, nested or [`in_lane`] (shared layers), at the spacing these
/// limits were found at (the defaults before 2026-12-07; the tighter
/// defaults place the crowded siblings apart).
fn outcome(g: &MeasuredGraph, lanes: bool) -> String {
    let g = &if lanes { in_lane(g) } else { g.clone() };
    let options = LayoutOptions {
        lanes,
        node_spacing: 32.0,
        rank_spacing: 48.0,
        component_spacing: 48.0,
        ..Default::default()
    };
    // A release build returns the assembled scene unchecked: check it here.
    match layout(LayoutRequest::new(g, &options)).and_then(|r| validate::scene(g, &options, &r.scene).map(|()| r)) {
        Ok(r) => {
            let relaxed = r.diagnostics.iter().any(|d| d.code == "budget-relaxed");
            format!("ok{}", if relaxed { "(relaxed)" } else { "" })
        }
        Err(e) => match &e {
            LayoutError::InvalidInput(ds) | LayoutError::InvalidGeometry(ds) => {
                format!("{}/{}", kind(&e), ds[0].code)
            }
            LayoutError::ConstraintConflict(d)
            | LayoutError::SearchExhausted(d)
            | LayoutError::BudgetExhausted(d)
            | LayoutError::Internal(d)
            | LayoutError::WorkLimit(d) => format!("{}/{}", kind(&e), d.code),
        },
    }
}

fn kind(e: &LayoutError) -> &'static str {
    match e {
        LayoutError::InvalidInput(_) => "InvalidInput",
        LayoutError::ConstraintConflict(_) => "ConstraintConflict",
        LayoutError::SearchExhausted(_) => "SearchExhausted",
        LayoutError::BudgetExhausted(_) => "BudgetExhausted",
        LayoutError::InvalidGeometry(_) => "InvalidGeometry",
        LayoutError::Internal(_) => "Internal",
        LayoutError::WorkLimit(_) => "WorkLimit",
    }
}

/// The scenes' first failures nested and in a lane, as explicit geometry failures
/// (also in debug builds, without an engine invariant panic).
#[test]
fn valid_inputs_fail_as_input_limits() {
    for (name, g, shared, nested) in [
        (
            "hair_thin_label",
            hair_thin_label(),
            "InvalidGeometry/label-carrier",
            "InvalidGeometry/label-carrier",
        ),
        ("dust_nodes", dust_nodes(), "InvalidGeometry/docking", "InvalidGeometry/docking"),
    ] {
        assert_eq!(outcome(&g, true), shared, "{name} in a lane");
        assert_eq!(outcome(&g, false), nested, "{name} nested");
    }
}

/// The crowded siblings, once an input limit with shared layers, lay out
/// nested and in a lane (a 228 high loop label once also landed a transit portal
/// on a group end, `transit-endpoint`).
#[test]
fn crowded_siblings_lay_out() {
    for label in [200.0, 228.0] {
        let g = crowded_siblings_with(label, 0.0);
        assert_eq!(outcome(&g, true), "ok", "{label} in a lane");
        assert_eq!(outcome(&g, false), "ok", "{label} nested");
    }
}

/// `g` with its top-level nodes and groups in one lane, group 999 (lane mode
/// keeps shared layers: linked groups are open).
fn in_lane(g: &MeasuredGraph) -> MeasuredGraph {
    let mut g = g.clone();
    for n in g.semantic.nodes.iter_mut().filter(|n| n.parent.is_none()) {
        n.parent = Some(GroupId(999));
    }
    for x in g.semantic.groups.iter_mut().filter(|x| x.parent.is_none()) {
        x.parent = Some(GroupId(999));
    }
    g.add_group(Group::new(999), GroupMeasurement::new(999));
    g
}

use crate::config::zonks_defaults::graph_wrap_cap;
use crate::engine::EngineSession;
use serde_json::{Value, json};

/// The number of drawn text lines (`tspan`s with their own `x`).
fn lines(config: Value, source: &str) -> usize {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&config));
    let svg = s.render_svg(source, "w").unwrap();
    assert!(s.warnings().is_empty(), "{:?}", s.warnings());
    svg.matches("<tspan x=").count()
}

/// A node label wider than Mermaid's 120 px but within zonks' cap stays on
/// one line unless the user set the family's key, which keeps Mermaid's
/// wrapping (also when set to Mermaid's default value).
#[test]
fn node_labels_grow_unless_the_key_is_set() {
    let label = "Check the address now";
    for (key, source) in [
        ("flowchart", format!("flowchart LR\n  A[\"{label}\"]\n")),
        ("agentflow", format!("agentflow-beta TB\n  A[\"{label}\"]@{{ shape: task }}\n")),
        ("state", format!("stateDiagram-v2\n  A: {label}\n")),
        ("usecase", format!("usecase-beta\n  U(\"{label}\")\n")),
    ] {
        assert_eq!(lines(json!({}), &source), 1, "{key}");
        let set = json!({ key: {"wrappingWidth": 120} });
        assert_eq!(lines(set.clone(), &source), 2, "{key}");
        // A directive sets it as well.
        let directive = format!("%%{{init: {set}}}%%\n{source}");
        assert_eq!(lines(json!({}), &directive), 2, "{key}");
    }
}

/// Labels longer than the cap still wrap.
#[test]
fn node_labels_wrap_beyond_the_cap() {
    let source = "flowchart LR\n  A[\"Check the address of the customer before shipping\"]\n";
    assert!(lines(json!({}), source) >= 2);
}

/// Mindmap nodes grow past `maxNodeWidth` 200 unless it is set.
#[test]
fn mindmap_nodes_grow_unless_max_node_width_is_set() {
    let source = "mindmap\n  root\n    Look for a clear southern horizon\n";
    let root = lines(json!({}), "mindmap\n  root\n");
    assert_eq!(lines(json!({}), source), root + 1);
    assert_eq!(lines(json!({"mindmap": {"maxNodeWidth": 200}}), source), root + 2);
}

/// Edge labels (no key) wrap at the cap of `createText`'s 200.
#[test]
fn edge_labels_grow_past_200() {
    let nodes = lines(json!({}), "flowchart LR\n  A --> B\n");
    assert_eq!(
        lines(json!({}), "flowchart LR\n  A -->|an edge label longer than two hundred| B\n"),
        nodes + 1
    );
}

/// The cap scales with the font size and never falls below Mermaid's width.
#[test]
fn the_cap_is_an_em_measure() {
    assert_eq!(graph_wrap_cap(120.0, 16.0), 180.0);
    assert_eq!(graph_wrap_cap(200.0, 32.0), 600.0);
    assert_eq!(graph_wrap_cap(120.0, 8.0), 120.0);
}

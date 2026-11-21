use super::{ConfigState, Resolved};
use serde_json::{Value, json};

fn layout(initialize: Value, source: &str) -> Option<String> {
    let mut state = ConfigState::new();
    state.initialize(&initialize).unwrap();
    let resolved = Resolved::render(&state, source).unwrap();
    resolved.config["layout"].as_str().map(str::to_owned)
}

#[test]
fn a_diagram_section_layout_is_honoured() {
    let mindmap = "mindmap\n  root\n";
    // The family default without a user layout.
    assert_eq!(layout(json!({}), mindmap).as_deref(), Some("tidy-tree"));
    // A section layout in the frontmatter or in `initialize`.
    let front = "---\nconfig:\n  mindmap:\n    layout: cose-bilkent\n---\nmindmap\n  root\n";
    assert_eq!(layout(json!({}), front).as_deref(), Some("cose-bilkent"));
    assert_eq!(
        layout(json!({"mindmap": {"layout": "cose-bilkent"}}), mindmap).as_deref(),
        Some("cose-bilkent")
    );
    // Within one source the section wins over the top-level key.
    assert_eq!(
        layout(json!({"layout": "dagre", "mindmap": {"layout": "cose-bilkent"}}), mindmap).as_deref(),
        Some("cose-bilkent")
    );
    // A later source (the frontmatter) wins over `initialize`, either key.
    let top = "---\nconfig:\n  layout: dagre\n---\nmindmap\n  root\n";
    assert_eq!(layout(json!({"mindmap": {"layout": "cose-bilkent"}}), top).as_deref(), Some("dagre"));
    assert_eq!(layout(json!({"layout": "dagre"}), front).as_deref(), Some("cose-bilkent"));
    // Another diagram's section does not apply.
    assert_eq!(layout(json!({"flowchart": {"layout": "elk"}}), mindmap).as_deref(), Some("tidy-tree"));
}

#[test]
fn flow_families_default_to_zonks_flow() {
    for source in [
        "flowchart TD\n  A --> B\n",
        "graph LR\n  A --> B\n",
        "erDiagram\n  A ||--o{ B : has\n",
        "requirementDiagram\n  element e {\n  type: x\n  }\n",
        "stateDiagram-v2\n  a --> b\n",
        "stateDiagram\n  a --> b\n",
    ] {
        assert_eq!(layout(json!({}), source).as_deref(), Some("zonks-flow"), "{source}");
        // A layout the user names stays in place.
        assert_eq!(layout(json!({"layout": "elk"}), source).as_deref(), Some("elk"));
        assert_eq!(layout(json!({"layout": "dagre"}), source).as_deref(), Some("dagre"));
    }
}

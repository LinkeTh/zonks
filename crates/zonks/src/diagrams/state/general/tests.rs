use crate::engine::EngineSession;
use serde_json::json;

fn render(config: serde_json::Value, source: &str) -> anyhow::Result<String> {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&config));
    s.render_svg(source, "m").map_err(|e| anyhow::anyhow!("{e:?}"))
}

#[test]
fn click_links_wrap_their_state() {
    let source = "stateDiagram-v2\nA --> B\nclick A \"https://a.test\" \"tip\"\nclick C \"https://c.test\" \"\"\n";
    // The final DOMPurify pass drops the target.
    let svg = render(json!({}), source).unwrap();
    assert!(svg.contains(r#"<a xlink:href="https://a.test""#), "{svg}");
    assert!(svg.contains(r#"title="tip""#), "{svg}");
    assert!(!svg.contains("c.test"), "{svg}");
    assert!(!svg.contains("_blank"), "{svg}");
}

#[test]
fn links_on_composite_states_fail() {
    let source = "stateDiagram-v2\nstate A {\n  B\n}\nclick A \"https://a.test\" \"\"\n";
    let e = render(json!({}), source).unwrap_err();
    assert!(format!("{e:#}").contains("composite states"), "{e:#}");
}

use super::{ConfigState, Resolved};
use serde_json::Value;

/// The compiled `<style>` text (`createUserStyles`) for the first render of
/// `source` as `svg_id` after `initialize(initialize)`.
fn resolve_styles(initialize: &Value, source: &str, svg_id: &str) -> Result<String, String> {
    let mut state = ConfigState::new();
    state.initialize(initialize).unwrap();
    let resolved = Resolved::render(&state, source)?;
    resolved.stylesheet_with(svg_id, &[]).map_err(|e| format!("{e:#}"))
}

/// Flowchart and agentflow class rules come from their database's `getClasses`.
#[test]
fn class_rules_come_from_the_database() {
    let mut session = crate::engine::EngineSession::new(crate::fonts::default());
    session.initialize(None);
    for source in [
        "flowchart LR\nA:::a --> B; classDef a fill:red,color:blue\n",
        "agentflow-beta TB\n  a[\"A\"]\n  classDef a fill:red,color:blue\n  class a a\n",
    ] {
        let svg = session.render_svg(source, "x").unwrap();
        // The class rules `.a > *{fill:red!important}` and
        // `.a tspan{fill:blue!important}` paint the node's shape and its text.
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let node = doc
            .descendants()
            .find(|n| {
                n.attribute("class")
                    .is_some_and(|c| c.starts_with("node ") && c.split(' ').any(|c| c == "a"))
            })
            .unwrap_or_else(|| panic!("{source:?}"));
        let fill = |class: &str| {
            let has = |n: &roxmltree::Node| n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == class));
            let drawn = node.descendants().find(has).unwrap_or_else(|| panic!("{class} {source:?}"));
            crate::tests::effective(drawn, "fill")
        };
        assert_eq!((fill("label-container"), fill("nodeLabel")), (Some("red"), Some("blue")), "{source:?}");
    }
}

#[test]
fn stylesheets_do_not_depend_on_line_endings() {
    let init = serde_json::json!({});
    let lf = resolve_styles(&init, "%% c\npacket\n0: \"a\"\n", "x").unwrap();
    for source in ["%% c\rpacket\r0: \"a\"\r", "%% c\r\npacket\r\n0: \"a\"\r\n"] {
        assert_eq!(resolve_styles(&init, source, "x").unwrap(), lf);
    }
}

#[test]
fn render_ids_are_checked_and_escaped_in_selectors() {
    let init = serde_json::json!({});
    let source = "flowchart LR\nA";
    let css = resolve_styles(&init, source, "a.b:c").unwrap();
    assert!(css.starts_with(r"#a\.b\:c{"), "{css}");
    // Only fragment URLs keep the ID as written.
    assert_eq!(css.matches("#a.b").count(), css.matches("url(#a.b:c-").count(), "{css}");
    for id in ["", "1a", "a b", "a{b", "a,b"] {
        assert!(resolve_styles(&init, source, id).is_err(), "{id:?}");
    }
}

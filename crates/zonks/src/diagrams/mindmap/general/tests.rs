use super::*;
use crate::config::ConfigState;
use serde_json::Value;

fn render_with(init: Value, source: &str) -> Result<String> {
    let mut state = ConfigState::new();
    state.initialize(&init).unwrap();
    let resolved = crate::config::Resolved::render(&state, source).unwrap();
    let config = RenderConfig { user: init, resolved };
    render(
        source,
        "id",
        &config,
        &crate::fonts::RenderFonts::new(&crate::fonts::default(), None),
        &crate::engine::NO_ICON_PACKS,
    )
    .map(crate::output::Rendered::into_string)
}

#[test]
fn label_text_anchors_from_user_styles_fail_explicitly() {
    let svg = serde_json::json!({"fontFamily": "courier"});
    let source = "mindmap\n  root((Cell))\n    a[Square]";
    assert!(render_with(svg.clone(), source).is_ok());
    // The measurement takes the anchor from the family stylesheet; a
    // user rule changing it is rejected, not ignored.
    let mut themed = svg.clone();
    themed["themeCSS"] = Value::from(".node .label text { text-anchor: middle; }");
    let e = render_with(themed, source).unwrap_err();
    assert!(format!("{e:#}").contains("themeCSS"), "{e:#}");
}

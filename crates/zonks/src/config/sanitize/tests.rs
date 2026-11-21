use super::*;
use serde_json::json;

#[test]
fn sanitize_removes_secure_prototype_and_markup_values() {
    let mut options = json!({"secure": [], "securityLevel": "loose", "__proto__": 1,
            "a": "<script>", "b": {"securityLevel": 1, "c": "url(data:x)", "d": "ok"}});
    sanitize(&mut options, &["securityLevel".into()]);
    assert_eq!(options, json!({"b": {"d": "ok"}}));
}

#[test]
fn sanitize_directive_keeps_known_keys_and_balanced_css() {
    let known = |key: &str| ["theme", "themeCSS", "themeVariables", "primaryColor", "sankey", "nodeColors"].contains(&key);
    let mut args = json!({"theme": "dark", "unknown": 1, "themeCSS": "a { b", "constructor": 1,
            "themeVariables": {"primaryColor": "red!"}, "sankey": {"nodeColors": {"a": "#fff", "b": "x y"}}});
    sanitize_directive(&mut args, &known);
    assert_eq!(
        args,
        json!({"theme": "dark", "themeCSS": "{ /* ERROR: Unbalanced CSS */ }",
            "themeVariables": {"primaryColor": ""}, "sankey": {"nodeColors": {"a": "#fff"}}})
    );
}

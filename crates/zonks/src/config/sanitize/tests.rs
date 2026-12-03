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

#[test]
fn sanitize_directive_keeps_grid_placements_by_node_id() {
    let known = |key: &str| ["grid", "placements", "rowGap"].contains(&key);
    let mut args = json!({"grid": {"rowGap": 9, "unknown": 1, "placements": {
        "A": {"row": 1, "column": "x", "horizontalAlign": "right", "verticalAlign": "middle", "extra": 1},
        "service": [{"row": 1}, {"column": 2}],
        "bad": [{"row": 1}, 2], "empty": [], "none": null, "__proto__": {"row": 1}, "constructor": {"row": 1},
        "constructorX": {"row": 3}}}});
    sanitize_directive(&mut args, &known);
    assert_eq!(
        args,
        json!({"grid": {"rowGap": 9, "placements": {
            "A": {"row": 1, "column": "x", "horizontalAlign": "right"},
            "service": [{"row": 1}, {"column": 2}], "constructorX": {"row": 3}}}})
    );
    let mut args = json!({"grid": {"placements": [{"row": 1}]}});
    sanitize_directive(&mut args, &known);
    assert_eq!(args, json!({"grid": {"placements": []}}));
}

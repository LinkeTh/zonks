use super::super::parse_db_with;

fn tree(source: &str) -> Result<serde_json::Value, String> {
    crate::parse::from_source(
        |code, cfg| parse_db_with(code, cfg).map(|db| serde_json::to_value(db).unwrap()["root"].clone()),
        source,
        &serde_json::json!({}),
    )
    .map_err(|e| format!("{e:#}"))
}

/// The cases probed against Mermaid 12.2.0.
#[test]
fn line_structure_follows_mermaid() {
    assert_eq!(
        tree("ishikawa Effect\n  C1\n    D\n").unwrap(),
        serde_json::json!({"text": "Effect", "children": [
            {"text": "C1", "children": [{"text": "D", "children": []}]}
        ]})
    );
    assert_eq!(tree("ishikawa-betax\n").unwrap()["text"], "-betax");
    assert_eq!(tree("ISHIKAWA\nA\n\nB\n").unwrap()["children"][0]["text"], "B");
    assert!(tree("ishikawa\n\n").unwrap().is_null());
    // A blank line right after the header is a statement that needs a
    // line break, not the next cause.
    for bad in ["ishikawa\n\nB\n", "ishikawa\n  \nB\n", "ishikawa", "fish\n"] {
        let e = tree(bad).unwrap_err();
        assert!(e.starts_with("Parse error on line"), "{bad:?}: {e}");
    }
}

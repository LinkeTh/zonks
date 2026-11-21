use super::Links;

#[test]
fn links_keep_json_parse_key_order() {
    let Links(entries) = serde_json::from_str(r#"{"Repo": "a", "Dashboard": "b", "Repo": "c", "1": "d"}"#).unwrap();
    let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["Repo", "Dashboard", "1"]);
    assert_eq!(entries[0].1, "c");
    let order = super::super::renderer::js_key_order(&entries.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>());
    assert_eq!(order, ["1", "Repo", "Dashboard"]);
}

/// `__proto__` assigned with a primitive creates no own property, so no
/// menu entry; an object would replace the prototype (not modelled).
#[test]
fn proto_links_create_no_entry() {
    assert!(!super::own_property("__proto__", &serde_json::json!("https://example.com")).unwrap());
    assert!(super::own_property("__proto__", &serde_json::json!({"a": "b"})).is_err());
    assert!(super::own_property("proto", &serde_json::json!("x")).unwrap());
}

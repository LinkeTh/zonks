use super::{check_render_id, css_identifier};

#[test]
fn render_ids_are_xml_names() {
    for id in ["my-svg", "_a", "a.b:c-1"] {
        assert!(check_render_id(id).is_ok(), "{id}");
    }
    for id in ["", "1a", "-a", "a b", "a{b}", "a\"b", "a#b", "a\u{e9}"] {
        assert!(check_render_id(id).is_err(), "{id:?}");
    }
    assert!(check_render_id(&"a".repeat(1025)).is_err());
}

#[test]
fn serializes_css_identifiers() {
    assert_eq!(css_identifier("my-svg"), "my-svg");
    assert_eq!(css_identifier("a.b:c"), r"a\.b\:c");
    assert_eq!(css_identifier("1a"), r"\31 a");
    assert_eq!(css_identifier("-1"), r"-\31 ");
    assert_eq!(css_identifier("-"), r"\-");
    assert_eq!(css_identifier("a\u{1}\0\u{e9}#"), "a\\1 \u{FFFD}\u{e9}\\#");
}

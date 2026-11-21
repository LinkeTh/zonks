use super::{attribute_value, checked_link, purified_attribute};

/// Links are checked on the characters their entity placeholders stand
/// for.
#[test]
fn links_are_checked_after_entity_decoding() {
    let p = checked_link;
    // `#106;avascript:alert(1)` and `javascript#58;alert(1)`.
    assert_eq!(p("\u{fb02}\u{b0}\u{b0}106\u{b6}\u{df}avascript:alert(1)"), None);
    assert_eq!(p("javascript\u{fb02}\u{b0}\u{b0}58\u{b6}\u{df}alert(1)"), None);
    // Named references decode from the WHATWG table.
    assert_eq!(p("javascript\u{fb02}\u{b0}colon\u{b6}\u{df}x"), None);
    assert_eq!(p("x\u{fb02}\u{b0}copy\u{b6}\u{df}"), Some("x\u{a9}".into()));
    assert_eq!(
        p("https\u{fb02}\u{b0}\u{b0}58\u{b6}\u{df}//x.test/?a=1&b"),
        Some("https://x.test/?a=1&b".into())
    );
    // A literal `&#106;` stays text (its `&` is escaped).
    assert_eq!(p("&#106;x"), Some("&#106;x".into()));
    // Numeric references decode without their `;` and in hex.
    assert_eq!(p("\u{fb02}\u{b0}\u{b0}106avascript:alert(1)"), None);
    assert_eq!(p("\u{fb02}\u{b0}#x6A;avascript:alert(1)"), None);
    assert_eq!(p("https\u{fb02}\u{b0}#58//x"), Some("https://x".into()));
    // Out of range is U+FFFD (as HTML decodes it); controls fail.
    assert_eq!(
        purified_attribute("title", "a\u{fb02}\u{b0}\u{b0}99999999999").unwrap(),
        Some("a\u{fffd}".into())
    );
    assert_eq!(
        purified_attribute("title", "a\u{fb02}\u{b0}\u{b0}1\u{b6}\u{df}").unwrap(),
        Some("a\u{fffd}".into())
    );
    // Without `;`, a legacy name followed by `=` or an alphanumeric stays
    // text; at the end (or before other characters) it decodes.
    assert_eq!(p("?x=1\u{fb02}\u{b0}amp=2"), Some("?x=1&amp=2".into()));
    assert_eq!(p("?\u{fb02}\u{b0}ampx"), Some("?&ampx".into()));
    assert_eq!(p("?\u{fb02}\u{b0}amp"), Some("?&".into()));
    assert_eq!(p("?\u{fb02}\u{b0}notit;"), Some("?&notit;".into()));
    assert_eq!(p("?\u{fb02}\u{b0}not/"), Some("?\u{ac}/".into()));
    // Unknown names stay text.
    assert_eq!(p("?\u{fb02}\u{b0}bogus\u{b6}\u{df}"), Some("?&bogus;".into()));
    // `&` followed by neither stays text.
    assert_eq!(p("\u{fb02}\u{b0}#;a"), Some("&#;a".into()));
    // Empty links are dropped, also after trimming.
    assert_eq!(p(""), None);
    assert_eq!(p("  "), None);
    assert_eq!(p("about:blank"), None);
    assert_eq!(purified_attribute("title", " a-->b ").unwrap(), None);
    assert_eq!(attribute_value("\u{fb02}\u{b0}\u{b0}106\u{b6}\u{df}s&t"), "js&t");
    // References XML rejects become U+FFFD; lone placeholders are `&`.
    assert_eq!(
        attribute_value("\u{fb02}\u{b0}\u{b0}1\u{b6}\u{df}\u{fb02}\u{b0}#65535;\u{fb02}\u{b0} x"),
        "\u{fffd}\u{fffd}& x"
    );
}

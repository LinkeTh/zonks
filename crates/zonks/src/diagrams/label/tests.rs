use super::*;
use serde_json::json;

fn html(text: &LabelText) -> Option<&str> {
    text.markup.as_ref().map(|m| m.html.as_str())
}

#[test]
fn a_markdown_string_is_told_by_its_quotes() {
    assert_eq!(quoted_markdown(" \"`*x*`\" "), Some("*x*"));
    for plain in ["`*x*`", "\"*x*\"", "a \"`*x*`\"", "\"`a` b`\""] {
        assert_eq!(quoted_markdown(plain), None, "{plain}");
    }
    let config = json!({"securityLevel": "strict"});
    let labels = Reader::new(&config, "pie");
    assert_eq!(html(&labels.label("\"`*x*`\"").unwrap()), Some("<p><em>x</em></p>"));
    assert_eq!(html(&labels.quoted("`*x*`").unwrap()), Some("<p><em>x</em></p>"));
    for (label, plain) in [
        (labels.label("`*x*`"), "`*x*`"),
        (labels.quoted("*x*"), "*x*"),
        (labels.text("\"`*x*`\""), "\"`*x*`\""),
    ] {
        let label = label.unwrap();
        assert!(!label.is_rich() && label == plain);
    }
}

/// A Markdown string without markup is its text, without the backticks.
#[test]
fn markdown_without_markup_is_plain() {
    let config = json!({"securityLevel": "strict"});
    let labels = Reader::new(&config, "pie");
    for (source, text) in [("two words", "two words"), ("7-x", "7-x"), ("a &amp; b", "a & b")] {
        let label = labels.markdown(source).unwrap();
        assert!(!label.is_rich() && label == text, "{source}: {label:?}");
    }
    assert!(labels.markdown("two words").unwrap().laid_out().is_rich());
}

/// The section decides over the top level, else the type's default.
#[test]
fn always_on_follows_the_section() {
    for (config, section, on) in [
        (json!({}), "pie", false),
        (json!({}), "architecture", true),
        (json!({"markdownAlwaysOn": true}), "pie", true),
        (json!({"markdownAlwaysOn": false}), "architecture", false),
        (json!({"markdownAlwaysOn": true, "pie": {"markdownAlwaysOn": false}}), "pie", false),
        (json!({"wardley-beta": {"markdownAlwaysOn": true}}), "wardley-beta", true),
        (json!({"pie": {"markdownAlwaysOn": "yes"}}), "pie", false),
    ] {
        let label = Reader::new(&config, section).label("*x*").unwrap();
        assert_eq!(label.is_rich(), on, "{section} {config}");
    }
}

#[test]
fn affixes_are_plain_text_around_the_markup() {
    let config = json!({"securityLevel": "strict"});
    let labels = Reader::new(&config, "c4");
    let label = labels.markdown("*x*").unwrap().prefixed("<1> ").suffixed(" [2]");
    assert_eq!(html(&label), Some("<p>&lt;1&gt; <em>x</em> [2]</p>"));
    let plain = labels.markdown("x").unwrap().prefixed("1. ").suffixed(" [2]");
    assert!(!plain.is_rich() && plain == "1. x [2]");
    assert_eq!(bracketed_markdown("[Container: `*x*`]"), Some(("[Container: ", "*x*", "]")));
    assert_eq!(bracketed_markdown("[*x*]"), None);
}

/// References written with `&` or `#` are read once, `<` stays a character.
#[test]
fn plain_text_reads_character_references() {
    let config = json!({"securityLevel": "strict"});
    let labels = Reader::new(&config, "pie");
    let placeholder = "\u{fb02}\u{b0}amp\u{b6}\u{df}lt;";
    for (source, text) in [
        ("a &lt; b &amp; c", "a < b & c"),
        ("a < b & c", "a < b & c"),
        ("&amp;lt;", "&lt;"),
        (placeholder, "&lt;"),
    ] {
        let label = labels.text(source).unwrap();
        assert!(!label.is_rich() && label == text, "{source}: {label:?}");
    }
    // A family with its own lines draws the source: it needs the characters.
    assert!(labels.with_own_breaks().text("a &lt; b").unwrap().is_rich());
}

/// TeX is no markup: a formula's `_`, `*` and `<` stay its own.
#[test]
fn formulas_are_kept_out_of_the_markup() {
    let config = json!({"securityLevel": "strict"});
    let label = Reader::new(&config, "pie").markdown("*x* $$a_1*b_2*c < d$$").unwrap();
    let markup = label.markup.as_ref().unwrap();
    assert_eq!(markup.formulas, ["a_1*b_2*c < d"]);
    assert_eq!(markup.html.matches("<em>").count(), 1);
}

#[test]
fn tags_and_breaks_draw_in_plain_text() {
    let config = json!({"securityLevel": "strict"});
    let labels = Reader::new(&config, "pie");
    for source in ["<b>x</b>", "a<br>b", "a\\nb"] {
        assert!(labels.text(source).unwrap().is_rich(), "{source}");
    }
    let broken = labels.with_own_breaks();
    assert!(!broken.text("a<br>b").unwrap().is_rich());
    assert!(broken.text("a<br><b>b</b>").unwrap().is_rich());
    assert!(!labels.text("a < b").unwrap().is_rich());
}

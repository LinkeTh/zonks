use super::*;

#[test]
fn openers_follow_mermaid_13() {
    assert_eq!(opener("  mermaid login[\"Login flow\"] {"), Some("login"));
    assert_eq!(opener("mermaid model {  "), Some("model"));
    assert_eq!(opener("mermaid a{"), Some("a"));
    for line in ["mermaid", "mermaid[\"T\"] {", "mermaid --> B", "mermaid {", "mermaidx a {", "mermaid a"] {
        assert_eq!(opener(line), None, "{line}");
    }
    assert_eq!(opener_title("mermaid a[\"T ] x\"] {").as_deref(), Some("T ] x"));
    assert_eq!(opener_title("mermaid a[ plain ] {").as_deref(), Some("plain"));
    assert_eq!(opener_title("mermaid a {"), None);
}

#[test]
fn extraction_blanks_bodies_by_line_braces() {
    let text = "flowchart LR\n  mermaid s[\"S\"] {\n    stateDiagram-v2\n      state A {\n        \"}\" --> B\n      }\n  }\n  s --> é\n";
    let e = extract(text).unwrap().unwrap();
    assert_eq!(e.text.len(), text.len());
    assert_eq!(e.text.lines().count(), text.lines().count());
    assert_eq!(e.blocks.len(), 1);
    let b = &e.blocks[0];
    assert_eq!((b.id.as_str(), b.title.as_deref()), ("s", Some("S")));
    assert!(
        b.body.starts_with("    stateDiagram-v2\n") && b.body.ends_with("      }\n"),
        "{:?}",
        b.body
    );
    assert!(e.text.contains("  mermaid s[\"S\"] {\n") && e.text.contains("\n  }\n  s --> é\n"));
    assert!(!e.text.contains("state A"));
    assert_eq!(
        extract("flowchart LR\n  mermaid s {\n  pie\n").unwrap_err(),
        Unclosed { id: "s".into(), opener: 15 }
    );
}

#[test]
fn bodies_lose_their_common_indentation() {
    assert_eq!(dedent("    a\n\n      b\n    c\n"), ("a\n\n  b\nc\n".to_owned(), 4));
    assert_eq!(dedent("a\n  b\n"), ("a\n  b\n".to_owned(), 0));
}

#[test]
fn prefixes_are_one_to_one() {
    assert_eq!(prefix("m", "login"), "m-login");
    assert_eq!(prefix("m", "a_b"), "m-a__b");
    assert_eq!(prefix("m", "a.b"), "m-a_2e_b");
    assert_eq!(prefix("m", "a-b"), "m-a_2d_b");
}

#[test]
fn folded_types_are_detected_or_the_first_word() {
    assert_eq!(folded_type("  sequenceDiagram\n    A->>B: x\n"), "sequence");
    assert_eq!(folded_type("  ---\n  title: x\n  ---\n  classDiagram\n"), "class");
    assert_eq!(folded_type("  notADiagramYet\n    anything\n"), "notADiagramYet");
}

#[test]
fn inner_roots_take_their_natural_size() {
    let inner = Inner::new(
        "<svg id=\"x-a\" width=\"100%\" xmlns=\"http://www.w3.org/2000/svg\" style=\"max-width: 120px;\" viewBox=\"-5 -5 120 60\"><g/></svg>",
        "a",
    )
    .unwrap();
    assert_eq!((inner.width, inner.height), (120.0, 60.0));
    assert_eq!(
        inner.markup,
        "<svg data-id=\"a\" viewBox=\"-5 -5 120 60\" width=\"120\" height=\"60\" xmlns=\"http://www.w3.org/2000/svg\"><g/></svg>"
    );
}

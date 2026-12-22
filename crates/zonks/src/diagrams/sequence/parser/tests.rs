use super::super::db::SequenceDb;
use super::super::general::parse_db_with;
use serde_json::json;

fn db(source: &str) -> anyhow::Result<SequenceDb> {
    crate::parse::from_source(|code, cfg| parse_db_with(code, &std::sync::Arc::new(cfg.clone())), source, &json!({}))
}

#[test]
fn statements() {
    let d = db("sequenceDiagram\n  participant A as Alice\n  actor B@{ \"type\": \"boundary\" }\n\
         autonumber 10 5\n  A->>+B: hi\n  loop every day\n    B-->>-A: wrap:back\n  end\n\
         Note over A,B: both\n")
    .unwrap();
    assert_eq!(d.actor("A").unwrap().description, "Alice");
    assert_eq!(d.actor("B").unwrap().kind, "boundary");
    // `end` before `-User` is the keyword (Mermaid's `end\b`).
    assert!(db("sequenceDiagram\n  End-User->>A: x\n").is_err());
    assert_eq!(d.notes[0].actor, json!(["A", "B"]));
    assert!(d.messages.iter().any(|m| m.wrap && m.from.as_deref() == Some("B")));
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("sequenceDiagram\n  A->>B\n", 2, 8),
        ("sequenceDiagram\n  loop x\n  A->>B: m\n", 3, 11),
        ("sequenceDiagram\n  participant\n", 2, 14),
        ("sequenceDiagram\nelse x\n", 2, 1),
        // A message without an arrow (Mermaid's `ACTOR TXT` state): at
        // its `:`, in source lines, past comments and front matter.
        ("sequenceDiagram\n  Nothing:Valid", 2, 10),
        ("sequenceDiagram\nAlice->>Bob: Hi\nBob: Wrong", 3, 4),
        ("sequenceDiagram\r\n%% comment\r\nAlice->>Bob: Hi\r\n Bob: Wrong", 4, 5),
        ("---\nconfig:\n  theme: dark\n---\nsequenceDiagram\nBob: Wrong\n", 6, 4),
        ("sequenceDiagram\nloop L\nBob: Wrong\nend\n", 3, 4),
        ("sequenceDiagram\nA->>B: #35; hi\nBob: Wrong #59;\n", 3, 4),
    ] {
        let Err(e) = db(source) else { panic!("{source:?} parsed") };
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

#[test]
fn box_colours_follow_the_regex() {
    let d = db("sequenceDiagram\n  box rgb(1, 2, 3) Team\n  participant A\n  end\n  box Aqua\n  end\n  box Just a title\n  end\n").unwrap();
    assert_eq!(d.boxes[0].fill, "rgb(1, 2, 3)");
    assert_eq!(d.boxes[0].name.as_deref(), Some("Team"));
    assert_eq!(d.boxes[1].fill, "Aqua");
    assert_eq!(d.boxes[1].name, None);
    assert_eq!(d.boxes[2].fill, "transparent");
    assert_eq!(d.boxes[2].name.as_deref(), Some("Just a title"));
}

#[test]
fn a_sign_right_after_an_arrow_is_the_activation_shortcut() {
    use super::super::db::LineType;
    // Mermaid 13 (D875): `-x` after an arrow is `-` then the actor `x…`.
    for (source, from, to) in [
        ("sequenceDiagram\nJohn->>+John: on\nJohn-->>-xAlice: hi\n", "John", "xAlice"),
        ("sequenceDiagram\nBob->>+Bob: on\nBob-x-x: Bye\n", "Bob", "x"),
        ("sequenceDiagram\nJohn->>+John: on\nJohn-->> -Xavier: Bye\n", "John", "Xavier"),
    ] {
        let d = db(source).unwrap_or_else(|e| panic!("{source:?}: {e:#}"));
        let kinds: Vec<_> = d.messages.iter().map(|m| (m.kind, m.from.as_deref(), m.to.as_deref())).collect();
        let n = kinds.len();
        assert_eq!((kinds[n - 2].1, kinds[n - 2].2), (Some(from), Some(to)), "{source:?}: {kinds:?}");
        assert_eq!((kinds[n - 1].0, kinds[n - 1].1), (LineType::ActiveEnd, Some(from)), "{source:?}");
    }
    // A line break right after the arrow leaves the state; `+` after
    // blanks still activates.
    let d = db("sequenceDiagram\nA->>  +B: hi\n").unwrap();
    assert!(
        d.messages
            .iter()
            .any(|m| m.kind == LineType::ActiveStart && m.from.as_deref() == Some("B"))
    );
    assert!(db("sequenceDiagram\nA->>\n-B: hi\n").is_err());
}

#[test]
fn create_and_destroy_bind_to_their_own_message() {
    // Mermaid 13 (D123): a note or block line between the declaration and
    // its message no longer drops the creation or destruction.
    let d = db(
        "sequenceDiagram\nA->>A: start\ncreate participant B\nNote over A: between\nloop again\nA->>B: hi\nend\n\
         destroy B\nNote over A: gap\nB->>A: bye\n",
    )
    .unwrap();
    let at = |kind: &str| {
        d.messages
            .iter()
            .position(|m| m.message == super::super::db::MessageText::Text(kind.into()))
            .unwrap()
    };
    assert_eq!(d.created_actors, [("B".to_owned(), at("hi"))]);
    assert_eq!(d.destroyed_actors, [("B".to_owned(), at("bye"))]);
}

#[test]
fn menu_data_that_is_no_object_merges_by_index() {
    let d = db("sequenceDiagram\nA->>B: hi\nlinks A: [\"https://a.example\"]\nproperties B: \"xy\"\nlinks B: true\n").unwrap();
    assert_eq!(d.actor("A").unwrap().links.0, [("0".to_owned(), json!("https://a.example"))]);
    let props = &d.actor("B").unwrap().properties;
    assert_eq!((props.get("0"), props.get("1")), (Some(&json!("x")), Some(&json!("y"))));
    assert!(d.actor("B").unwrap().links.is_empty());
}

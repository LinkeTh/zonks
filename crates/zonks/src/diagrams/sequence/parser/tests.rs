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

use super::*;

#[test]
fn records() {
    let r = parse("SANKEY-beta\nA,\"B, \"\"quoted\"\"\",1.5\n a b ,c,\"2\"").unwrap();
    assert_eq!(
        r,
        [
            Record {
                source: "A".into(),
                target: "B, \"\"quoted\"\"".into(),
                value: "1.5".into(),
                markdown: [false, false],
            },
            Record {
                source: " a b ".into(),
                target: "c".into(),
                value: "2".into(),
                markdown: [false, false],
            },
        ]
    );
    let db = db(r, None, &serde_json::json!({})).unwrap();
    assert_eq!(db.nodes[1].id, "B, \"quoted\"");
    assert_eq!(db.nodes[2].id, "a b");
}

#[test]
fn errors() {
    for (input, offset) in [
        ("sankeyx\nA,B,1", 0),
        ("sankey \nA,B,1", 6),
        ("sankey\nA,B", 10),
        ("sankey\nA,\"\",1", 10),
        ("sankey\nA,B,1,2", 12),
        ("sankey\nA,B\u{7},1", 10),
        ("sankey\nA,B,1\n", 13),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}

#[test]
fn names_take_any_text_and_decode_entities() {
    // Non-ASCII text, and an entity placeholder (`#38;` in the source).
    let r = parse("sankey\n\u{c4}pfel,A \u{fb02}\u{b0}\u{b0}38\u{b6}\u{df} B,3").unwrap();
    let db = db(r, None, &serde_json::json!({})).unwrap();
    assert_eq!(db.nodes[0].id, "\u{c4}pfel");
    assert_eq!(db.nodes[1].id, "A & B");
}

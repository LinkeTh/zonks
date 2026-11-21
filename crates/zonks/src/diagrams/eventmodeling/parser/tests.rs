use super::*;

fn db_of(input: &str) -> Result<Db> {
    let ast = parse(input).map_err(|e| anyhow::anyhow!("{} at {:?}", e.message, e.offset))?;
    db(ast, input, None, &serde_json::json!({}))
}

#[test]
fn statements() {
    let d = db_of(
        "eventmodeling\ntf 01 ui Shop . Screen `json` { a: {b} }\nrf 2 evtx\ndata D `md` {\n x\n}\ntf 03 cmd X ->> 01 ->> 2 [[D]] 'q'\nnote 03 {\n}\ngwt 03 given evt A cmd B then rmo C\nentity a.b // c\n/* d */\n",
    );
    let e = d.unwrap_err().to_string();
    // `evtx` is an `EM_ID`, not an entity type.
    assert!(e.contains("entity type"), "{e}");
    let d = db_of(
        "eventmodeling\ntf 01 ui Shop . Screen `json` { a: {b} }\nrf 2 evt X\ndata D `md` {\n x\n}\ntf 03 cmd X ->> 01 ->> 2 [[D]] 'q'\nnote 03 {\n}\ngwt 03 given evt A cmd B then rmo C\nentity a.b // c\n/* d */\n",
    )
    .unwrap();
    assert_eq!(d.frames[0].entity_identifier, "Shop.Screen");
    assert_eq!(d.frames[0].data_type.as_deref(), Some("json"));
    assert_eq!(d.frames[0].data_inline_value.as_deref(), Some("{ a: {b} }"));
    assert!(d.frames[1].is_reset());
    assert_eq!(d.frames[2].source_frames, ["01", "2"]);
    assert_eq!(d.frames[2].data_reference.as_deref(), Some("D"));
    assert_eq!(d.data_entities[0].data_block_value, "{\n x\n}\n");
    assert_eq!(d.gwt_entities[0].given_statements.len(), 2);
    assert_eq!(d.model_entities[0].name, "a.b");
}

#[test]
fn errors() {
    for (input, offset) in [
        ("eventmodeling\ntf 1234 ui A\n", 20),
        ("eventmodeling\ndata D { x }\n", 21),
        ("eventmodeling\ntf 01 ui ui\n", 23),
        ("eventmodelling\n", 0),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
    let e = db_of("eventmodeling\ntf 01 ui A\n\ntf 01 ui B\n").unwrap_err();
    assert_eq!(e.to_string(), "Duplicate event modeling frame ID \"01\" on line 4");
}

#[test]
fn common_statements_on_their_own_line() {
    // Mermaid lexes `title` at a line start as an `EM_ID` and fails; the
    // text, entity placeholders (`#38;`) and non-ASCII included, is the title.
    let d = db_of("eventmodeling\ntitle A \u{fb02}\u{b0}\u{b0}38\u{b6}\u{df} B \u{e4}\n  accTitle: T\ntf 01 ui Cart\n").unwrap();
    assert_eq!(d.common.title, "A & B \u{e4}");
    assert_eq!(d.common.acc_title, "T");
    // After another token on its line, as in Mermaid.
    assert_eq!(db_of("eventmodeling title X\ntf 01 ui A\n").unwrap().common.title, "X");
    assert_eq!(db_of("eventmodeling\ntf 01 ui A title X\n").unwrap().common.title, "X");
    let crlf = db_of("eventmodeling\ntf 01 ui A\r\n  accDescr {\r\nhi\r\n}\r\n").unwrap();
    assert_eq!(crlf.common.acc_description, "hi");
    // `titles` at a line start is a name, not a title.
    let e = db_of("eventmodeling\ntitles\n").unwrap_err().to_string();
    assert!(e.contains("`titles`"), "{e}");
}

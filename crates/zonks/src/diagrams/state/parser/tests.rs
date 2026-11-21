use super::super::db::parse_db;

fn root_doc(source: &str) -> serde_json::Value {
    let config = serde_json::json!({});
    let db = parse_db(source, &config).unwrap_or_else(|e| panic!("{source:?}: {e:#}"));
    db.oracle_view()["rootDoc"].clone()
}

/// `processId`: an id's text from a `%%` on is lexed again (here a
/// comment); a bare `state X` is pushed as its token text.
#[test]
fn ids_end_at_comments() {
    let doc = root_doc("stateDiagram-v2\nA%%c\nstate B\n");
    assert_eq!(doc[0]["id"], "A");
    assert_eq!(doc[1], "B");
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("stateDiagram-v2\nA --> \n", 2, 7),
        ("stateDiagram-v2\nstate a b {\n}\n", 2, 7),
        ("stateDiagram-v2\nnote left of A\n", 2, 15),
    ] {
        let Err(e) = parse_db(source, &serde_json::json!({})) else {
            panic!("{source:?} parsed")
        };
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

use super::super::parse_db_with;

fn nodes(source: &str) -> anyhow::Result<Vec<super::super::db::DataNode>> {
    crate::parse::from_source(
        |code, cfg| parse_db_with(code, cfg)?.data().map_err(anyhow::Error::msg),
        source,
        &serde_json::json!({}),
    )
}

#[test]
fn statements() {
    let n = nodes(
        "kanban board\n  todo[\"To do\"]\n%% note\n    id1[A]\n    ::icon(fa fa-x)\n\
         \n    b @{ ticket: 7, assigned: \"x\n      y\" }\n",
    )
    .unwrap();
    let ids: Vec<_> = n.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["board", "todo", "id1", "b "]);
    assert_eq!(n[1].label, "To do");
    assert_eq!(n[2].icon.as_deref(), Some("fa fa-x"));
    assert_eq!(n[3].ticket.as_deref(), Some("7"));
    assert_eq!(n[3].assigned.as_deref(), Some("x<br/>y"));
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        // A blank line straight after the header is a statement.
        ("kanban\n\n  todo\n", 3, 1),
        ("kanban\n  todo\n  x}y\n", 3, 4),
        ("kanban\n  todo[]\n", 2, 8),
        ("kanban", 1, 7),
        ("  todo\n", 1, 3),
    ] {
        let e = nodes(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

/// Mermaid 13 (D855): a column id used again names the first column, in
/// its place: a shape gives it its title, and the cards are appended in
/// order. Card ids stay distinct.
#[test]
fn columns_that_share_an_id_merge() {
    let n = nodes("kanban\n  todo[Todo]\n    a[A]\n  docs[Docs]\n    b[B]\n  todo[To do now]\n    c[C]\n  docs\n    b[B again]\n").unwrap();
    let rows: Vec<_> = n.iter().map(|n| (n.id.as_str(), n.label.as_str(), n.is_group)).collect();
    assert_eq!(
        rows,
        [
            ("todo", "To do now", true),
            ("a", "A", false),
            ("c", "C", false),
            ("docs", "Docs", true),
            ("b", "B", false),
            ("b", "B again", false),
        ]
    );
    // `@{ label }` retitles it too, and a decoration after it reaches it.
    let cfg = serde_json::json!({});
    let db = crate::parse::from_source(
        parse_db_with,
        "kanban\n  todo[Todo]\n  done\n  todo@{ label: Later }\n  ::icon(x)\n",
        &cfg,
    )
    .unwrap();
    assert_eq!((db.nodes[0].label.as_str(), db.nodes[0].icon.as_deref()), ("Later", Some("x")));
    assert_eq!(db.data().unwrap().len(), 2);
}

/// Mermaid 13 (D742): `accTitle: …`, `accDescr: …` and `accDescr { … }` on
/// a line of their own set the accessible title and description and add no
/// item; `accTitle` without a colon stays an item.
#[test]
fn accessibility_statements() {
    let cfg = serde_json::json!({});
    let db = crate::parse::from_source(
        parse_db_with,
        "kanban\n  accTitle: The  board\naccDescr {\n  one\n   two\n}\n  ACCDESCR: x\n  todo[Todo]\n    accTitle\n",
        &cfg,
    )
    .unwrap();
    assert_eq!(db.statements.acc_title.as_deref(), Some("The board"));
    assert_eq!(db.statements.acc_descr.as_deref(), Some("x"));
    let n = db.data().unwrap();
    let ids: Vec<_> = n.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["todo", "accTitle"]);
    let db = crate::parse::from_source(parse_db_with, "kanban\naccDescr {\n  one\n   two\n}\n  todo\n", &cfg).unwrap();
    assert_eq!(db.statements.acc_descr.as_deref(), Some("one\ntwo"));
    assert!(nodes("kanban\n  todo\n  accDescr { open\n").is_err());
}

/// Shape data that is a scalar or a list is ignored, as in Mermaid; `null`
/// data and a shape that is no lower-case name fail with Mermaid 13's
/// messages, not a JavaScript error's.
#[test]
fn shape_data_that_is_no_mapping() {
    let n = nodes("kanban\n  a\n    b@{\n      - x\n    }\n    c@{\n      hello\n    }\n").unwrap();
    assert_eq!(n.len(), 3);
    for (source, message) in [
        ("kanban\n  a@{\n    null\n  }\n", "empty or `null`"),
        ("kanban\n  a@{ shape: 5 }\n", "No such shape: 5"),
        ("kanban\n  ::icon(x)\n", "decorates the item before it"),
    ] {
        let e = format!("{:#}", nodes(source).unwrap_err());
        assert!(e.contains(message), "{source:?}: {e}");
    }
}

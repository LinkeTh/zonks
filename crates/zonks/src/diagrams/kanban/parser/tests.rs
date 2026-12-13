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

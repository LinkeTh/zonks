use super::super::db::MindmapDb;
use serde_json::{Value, json};

/// The database of a mindmap source.
fn parse_db<'c>(source: &str, cfg: &'c Value) -> anyhow::Result<MindmapDb<'c>> {
    let code = crate::config::preprocess_diagram(source).map_err(anyhow::Error::msg)?;
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(&code, &input);
    MindmapDb::from_input(&input, cfg).map_err(|e| crate::parse::located(e, &map))
}

#[test]
fn statements() {
    let config = json!({});
    let d = parse_db(
        "mindmap\n  root((Root))\n%% c\n    a[\"`**A**`\"]\n    ::icon(fa fa-x)\n\
         \n    b\n    :::urgent large\n",
        &config,
    )
    .unwrap();
    let ids: Vec<_> = d.nodes.iter().map(|n| n.node_id.as_str()).collect();
    assert_eq!(ids, ["root", "a", "b"]);
    assert_eq!(d.nodes[0].children, [1, 2]);
    assert_eq!(d.nodes[1].descr, "**A**");
    assert_eq!(d.nodes[1].icon.as_deref(), Some("fa fa-x"));
    assert_eq!(d.nodes[2].class.as_deref(), Some("urgent large"));
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("mindmap\n\n  root\n", 3, 1),
        ("mindmap\n  root\n  a[]\n", 3, 5),
        ("mindmap\n  root\n  second\n", 3, 1),
        ("mindmap\n  a}b\n", 2, 4),
    ] {
        let e = parse_db(source, &json!({})).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

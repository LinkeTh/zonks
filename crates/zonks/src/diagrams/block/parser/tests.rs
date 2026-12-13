use super::super::db::BlockDb;
use super::super::parse_db;
use serde_json::json;

fn db(source: &str) -> anyhow::Result<BlockDb<'static>> {
    parse_db(source, Box::leak(Box::new(json!({}))))
}

#[test]
fn statements() {
    let d = db(
        "block-beta\n  columns 3\n  a[\"A\"] b:2 space:2\n  block:g\n    c<[\"C\"]>(right, up)\n  end\n\
         a -- \"go\" --> c\n  classDef hot fill:#f00\n  class a hot\n  style b color:red\n",
    )
    .unwrap();
    let root = &d.blocks[0];
    assert_eq!(root.columns, Some(3));
    let ids: Vec<_> = root.children.iter().map(|&i| d.blocks[i].id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "id-1-0", "id-1-1", "g"]);
    assert_eq!(d.get("b").and_then(|b| b.width_in_columns), Some(2));
    let c = d.get("c").unwrap();
    assert_eq!(c.kind, "block_arrow");
    assert_eq!(c.directions.as_deref(), Some(&["right".into(), "up".into()][..]));
    assert_eq!(d.edges[0].label, "go");
    assert_eq!(d.get("a").unwrap().classes.as_deref(), Some(&["hot".into()][..]));
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("block-beta\n  a[A]\n", 2, 5),
        ("block-beta\n  a -- b --> c\n", 2, 8),
        ("block-beta\n", 1, 11),
        ("block-beta\n  block\n  a\n", 3, 4),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

#[test]
fn chains_and_edge_headers_keep_mermaids_undefined_block() {
    // `$1.id` of the previous edge's array is `undefined`: `a`, `b` and
    // both edges drop out, as do `x`, `y` and the header's edge.
    let ids = |d: &BlockDb| d.blocks[0].children.iter().map(|&i| d.blocks[i].id.clone()).collect::<Vec<_>>();
    let d = db("block-beta\n  a --> b --> c\n").unwrap();
    assert_eq!(ids(&d), ["undefined", "c"]);
    assert_eq!(d.get("undefined").unwrap().label.as_deref(), Some(""));
    assert!(d.edges.is_empty());
    let d = db("block-beta\n  block:x --> y\n    z\n  end\n").unwrap();
    assert_eq!(ids(&d), ["undefined"]);
    assert_eq!(d.get("undefined").unwrap().kind, "composite");
    assert!(d.edges.is_empty());
}

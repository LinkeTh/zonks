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

/// The ids of `parent`'s children in the tree.
fn children(d: &BlockDb, parent: &str) -> Vec<String> {
    d.get(parent).unwrap().children.iter().map(|&i| d.blocks[i].id.clone()).collect()
}

#[test]
fn redeclared_composites_keep_their_first_children() {
    // Mermaid 12.4.1 (`populateBlockDatabase`): the redeclaration's type and
    // label reach the first block; its statement object, with its
    // `columns` and children, stays out of the tree, though its new ids
    // name blocks (drawn nowhere, also when declared again later).
    let d = db("block\n  block:g[\"Old\"]\n    a\n  end\n  block:g[\"New\"]\n    columns 3\n    b\n  end\n  b\n  a --> b\n").unwrap();
    assert_eq!(children(&d, "root"), ["g"]);
    assert_eq!(children(&d, "g"), ["a"]);
    let g = d.get("g").unwrap();
    assert_eq!((g.label.as_deref(), g.columns), (Some("New"), None));
    assert!(d.get("b").unwrap().children.is_empty());
    assert_eq!(d.edges.len(), 1);
    // Without a label the redeclaration empties the first one's.
    let d = db("block\n  block:g[\"Old\"]\n    a\n  end\n  block:g\n    a\n  end\n").unwrap();
    assert_eq!(d.get("g").unwrap().label.as_deref(), Some(""));
    assert_eq!(children(&d, "g"), ["a"]);
    // A plain block redeclared as a composite becomes an empty one.
    let d = db("block\n  g\n  block:g\n    x\n  end\n").unwrap();
    assert_eq!(children(&d, "root"), ["g"]);
    let g = d.get("g").unwrap();
    assert_eq!((g.kind.as_str(), g.label.as_deref()), ("composite", Some("")));
    assert!(g.children.is_empty());
    // New composites among the dropped children still take a color index.
    let d = db("block\n  block:g\n    a\n  end\n  block:g\n    block:inner\n      d\n    end\n  end\n  block:k\n    e\n  end\n").unwrap();
    assert_eq!(children(&d, "root"), ["g", "k"]);
    assert_eq!(d.get("inner").unwrap().color_index, Some(1));
    assert_eq!(d.get("k").unwrap().color_index, Some(2));
}

#[test]
fn padded_class_ids_name_new_blocks() {
    // `setCssClass` looks ` b` up as is and sets a new `na` block under the
    // trimmed id: the declared `b` stays in the tree without the class.
    let d = db("block\n  a\n  b\n  class a, b foo\n").unwrap();
    assert_eq!(children(&d, "root"), ["a", "b"]);
    let tree_b = d.blocks[d.blocks[0].children[1]].clone();
    assert_eq!((tree_b.kind.as_str(), tree_b.classes), ("na", None));
    let named = d.get("b").unwrap();
    assert_eq!(named.classes.as_deref(), Some(&["foo".into()][..]));
    assert_eq!((named.kind.as_str(), named.label.as_deref()), ("na", None));
    assert_eq!(d.get("a").unwrap().classes.as_deref(), Some(&["foo".into()][..]));
    // `a, a`: the first lookup classes the declared block.
    let d = db("block\n  a\n  class a, a foo\n").unwrap();
    assert_eq!(d.blocks[d.blocks[0].children[0]].classes.as_deref(), Some(&["foo".into()][..]));
    assert!(d.get("a").unwrap().classes.is_some());
    // Generated ids hold a `-`, which declared ids cannot.
    let d = db("block\n  block\n    id1\n  end\n  space\n").unwrap();
    assert_eq!(children(&d, "root"), ["id-1", "id-2-0"]);
}

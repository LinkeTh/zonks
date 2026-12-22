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

/// The ids of the top level's blocks.
fn top(d: &BlockDb) -> Vec<String> {
    d.blocks[0].children.iter().map(|&i| d.blocks[i].id.clone()).collect()
}

/// The ids of `parent`'s children in the tree.
fn children(d: &BlockDb, parent: &str) -> Vec<String> {
    d.get(parent).unwrap().children.iter().map(|&i| d.blocks[i].id.clone()).collect()
}

/// The edges as `start->end`.
fn edges(d: &BlockDb) -> Vec<String> {
    d.edges.iter().map(|e| format!("{}->{}", e.start, e.end)).collect()
}

/// `db` with the warnings collected.
fn db_warnings(source: &str) -> (BlockDb<'static>, Vec<crate::engine::Warning>) {
    let (d, w) = crate::engine::collect_warnings(|| db(source));
    (d.unwrap(), w)
}

#[test]
fn chains_declare_every_block_and_edge() {
    // Mermaid 13 (D442); Mermaid 12 kept an unnamed block, `c` and no edge.
    let d = db("block-beta\n  a --> b --> c\n").unwrap();
    assert_eq!(top(&d), ["a", "b", "c"]);
    assert_eq!(edges(&d), ["a->b", "b->c"]);
    assert_eq!(d.get("b").unwrap().label.as_deref(), Some("b"));
    // The span after a chain's first block is dropped, as in Mermaid 12.
    let d = db("block-beta\n  a:2 --> b\n  c:2\n").unwrap();
    assert_eq!(d.get("a").unwrap().width_in_columns, None);
    assert_eq!(d.get("c").unwrap().width_in_columns, Some(2));
    // A chain in a composite header: the composite is its first block, the
    // edge and `y` stand beside it.
    let d = db("block-beta\n  block:x --> y\n    z\n  end\n").unwrap();
    assert_eq!(top(&d), ["x", "y"]);
    assert_eq!(d.get("x").unwrap().kind, "composite");
    assert_eq!(children(&d, "x"), ["z"]);
    assert_eq!(edges(&d), ["x->y"]);
}

#[test]
fn reopened_blocks_keep_their_place_and_add_children() {
    // A composite reopened adds the second body; the last label and
    // `columns` win.
    let d = db("block\n  block:g[\"Old\"]\n    a\n  end\n  block:g[\"New\"]\n    columns 3\n    b\n  end\n  b\n  a --> b\n").unwrap();
    assert_eq!(top(&d), ["g"]);
    assert_eq!(children(&d, "g"), ["a", "b"]);
    let g = d.get("g").unwrap();
    assert_eq!((g.label.as_deref(), g.columns), (Some("New"), Some(3)));
    assert_eq!(d.edges.len(), 1);
    // Without a label the reopening empties the first one's.
    let d = db("block\n  block:g[\"Old\"]\n    a\n  end\n  block:g\n    a\n  end\n").unwrap();
    assert_eq!(d.get("g").unwrap().label.as_deref(), Some(""));
    assert_eq!(children(&d, "g"), ["a"]);
    // A leaf later opened as a composite keeps its place and takes the
    // children (and a colour slot).
    let d = db("block\n  p\n  g\n  q\n  block:g\n    x\n  end\n").unwrap();
    assert_eq!(top(&d), ["p", "g", "q"]);
    let g = d.get("g").unwrap();
    assert_eq!((g.kind.as_str(), g.label.as_deref(), g.color_index), ("composite", Some(""), Some(0)));
    assert_eq!(children(&d, "g"), ["x"]);
    // Composites take colour slots in declaration order.
    let d = db("block\n  block:g\n    a\n  end\n  block:g\n    block:inner\n      d\n    end\n  end\n  block:k\n    e\n  end\n").unwrap();
    assert_eq!(top(&d), ["g", "k"]);
    assert_eq!(children(&d, "g"), ["a", "inner"]);
    assert_eq!(d.get("inner").unwrap().color_index, Some(1));
    assert_eq!(d.get("k").unwrap().color_index, Some(2));
}

#[test]
fn classes_trim_ids_and_reach_later_blocks() {
    // `class a, b foo` trims ` b` (Mermaid 12 made a hidden block of it).
    let d = db("block\n  a\n  b\n  class a, b foo\n").unwrap();
    assert_eq!(top(&d), ["a", "b"]);
    assert_eq!(d.blocks.len(), 3);
    for id in ["a", "b"] {
        assert_eq!(d.get(id).unwrap().classes.as_deref(), Some(&["foo".into()][..]), "{id}");
    }
    // A class before its block applies when the block is declared, and the
    // block is drawn where it is declared.
    let d = db("block\n  class later foo\n  class later bar\n  a\n  later\n").unwrap();
    assert_eq!(top(&d), ["a", "later"]);
    assert_eq!(d.get("later").unwrap().classes.as_deref(), Some(&["foo".into(), "bar".into()][..]));
    // `a, a`: once per mention.
    let d = db("block\n  a\n  class a, a foo\n").unwrap();
    assert_eq!(d.get("a").unwrap().classes.as_ref().map(Vec::len), Some(2));
}

#[test]
fn root_is_an_ordinary_id() {
    // Mermaid 12 merged `root` into the top level.
    let d = db("block\n  columns 2\n  root[\"R\"] a\n  root --> a\n").unwrap();
    assert_eq!(top(&d), ["root", "a"]);
    assert_eq!(d.blocks[0].columns, Some(2));
    let root = d.get("root").unwrap();
    assert_eq!((root.kind.as_str(), root.label.as_deref()), ("square", Some("R")));
    assert_eq!(edges(&d), ["root->a"]);
}

#[test]
fn styles_apply_after_every_statement() {
    // A `style` before its block, and one naming an unknown id, apply
    // leniently (Mermaid 13, D443; Mermaid 12 threw a TypeError).
    let (d, warnings) = db_warnings("block\n  style a, ghost fill:#f00,stroke:#0f0\n  a\n  style a color:red\n  style nobody fill:#00f\n");
    assert_eq!(d.get("a").unwrap().styles.as_deref(), Some(&["color:red".into()][..]));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].kind, crate::engine::WarningKind::UnknownTarget);
    assert!(warnings[0].message.contains("ghost, nobody"), "{}", warnings[0].message);
    let (d, warnings) = db_warnings("block\n  a\n  style a fill:#f00,stroke:#0f0\n");
    assert_eq!(
        d.get("a").unwrap().styles.as_deref(),
        Some(&["fill:#f00".into(), "stroke:#0f0".into()][..])
    );
    assert!(warnings.is_empty());
}

#[test]
fn degenerate_sizes_are_read_as_mermaid_13() {
    // D445: `columns 0` is `auto`, `:0` is `:1`, one warning.
    let (d, warnings) = db_warnings("block\n  columns 0\n  a:0 b:0\n");
    assert_eq!(d.blocks[0].columns, Some(-1));
    assert_eq!(d.get("a").unwrap().width_in_columns, Some(1));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].kind, crate::engine::WarningKind::OutOfRangeSetting);
    // Spans are capped at 1,000 and spaces at 100,000 cells.
    let (d, warnings) = db_warnings("block\n  a:99999999999999999999999 space:100001\n");
    assert_eq!(d.get("a").unwrap().width_in_columns, Some(1_000));
    assert_eq!(d.blocks[0].children.len(), 1 + 100_000);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    // Block-arrow directions are trimmed.
    let d = db("block\n  a<[\"A\"]>( right , left )\n").unwrap();
    assert_eq!(d.get("a").unwrap().directions.as_deref(), Some(&["right".into(), "left".into()][..]));
}

#[test]
fn generated_ids_follow_source_order() {
    // An anonymous composite's id is taken at its opener, before its
    // statements' (Mermaid 13); block ids cannot contain `-`.
    let d = db("block\n  block\n    space\n  end\n  space\n").unwrap();
    assert_eq!(top(&d), ["id-1", "id-3-0"]);
    assert_eq!(children(&d, "id-1"), ["id-2-0"]);
}

/// A diagram without blocks draws an empty document (Mermaid 13); zonks
/// failed with `an empty block diagram`.
#[test]
fn diagrams_without_blocks_render_empty() {
    for source in ["block-beta\n  columns 3\n", "block\n  class a, b c\n", "block\n  classDef c fill:red\n"] {
        let mut s = crate::EngineSession::new(crate::fonts::default());
        let svg = s.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e}"));
        assert!(svg.contains(r#"viewBox="-5 -5 10 10""#), "{source}: {svg}");
    }
}

use super::*;

fn db_of(input: &str) -> Result<Db> {
    let ast = parse(input).map_err(|e| anyhow::anyhow!("{} at {:?}", e.message, e.offset))?;
    db(ast, None, &serde_json::json!({}))
}

#[test]
fn nodes() {
    let d = db_of("treeView-beta\ntitle T\nsrc/ :::hot icon(mdi:folder) ## sources\n   \"a b.rs\"  lib.rs  icon()\nREADME\n").unwrap();
    assert_eq!(d.common.title, "T");
    let src = &d.root.children[0];
    assert_eq!(src.name, "src");
    assert_eq!(src.node_type, NodeType::Directory);
    assert_eq!(src.css_class.as_deref(), Some("hot"));
    assert_eq!(src.icon.as_deref(), Some("mdi:folder"));
    assert_eq!(src.description.as_deref(), Some("sources"));
    // The blanks after a quoted name start the next node (`lib.rs`, at
    // level 2, a sibling).
    assert_eq!(src.children[0].name, "a b.rs");
    assert_eq!(src.children[1].name, "lib.rs");
    assert_eq!(src.children[1].level, 2.0);
    assert_eq!(src.children[1].icon.as_deref(), Some("none"));
    assert_eq!(d.root.children[1].name, "README");
}

#[test]
fn errors() {
    for (input, offset) in [
        ("treeView-beta\na\n  title x\n", 16),
        ("treeView-beta\n\"a\n", 14),
        ("treeViewx\n", 0),
        ("treeView x\n", 0),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}

#[test]
fn bare_header() {
    let d = db_of("treeView\ntreeView\n  a\n").unwrap();
    assert_eq!(d.root.children[0].name, "treeView");
    assert_eq!(d.root.children[0].children[0].name, "a");
    // The box drawing preprocessing finds the bare header line too.
    let text = preprocess("treeView\nsrc\n\u{251c}\u{2500}\u{2500} a\n").unwrap();
    assert!(!text.contains('\u{251c}'), "{text:?}");
}

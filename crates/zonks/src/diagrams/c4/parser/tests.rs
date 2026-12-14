use super::super::db::C4Db;
use super::super::parse_db_with;
use serde_json::json;

fn db(source: &str) -> anyhow::Result<C4Db> {
    crate::parse::from_source(|code, cfg| parse_db_with(code, &std::sync::Arc::new(cfg.clone())), source, &json!({}))
}

#[test]
fn statements() {
    let d = db("C4Context\ntitle Bank\nBoundary(b, \"Zone\") {\n  Person(p, \"User\", $tags=\"v1\")\n}\n\
         Rel(p, s, \"Uses\")\nUpdateLayoutConfig($c4ShapeInRow=\"2\")\n")
    .unwrap();
    assert_eq!(d.title, "Bank");
    assert_eq!(d.shapes[0].str("parentBoundary"), Some("b"));
    assert_eq!(d.shapes[0].str("tags"), Some("v1"));
    assert_eq!(d.rels[0].str("to"), Some("s"));
    assert_eq!(d.shape_in_row, 2);
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("C4Context\nPerson (p)\n", 2, 7),
        ("C4Context\nPerson(\"p\")Person(\"q\")\n", 2, 12),
        ("C4Context\n", 1, 10),
        ("C4Context\nBoundary(b, \"Z\") {\n}\n", 3, 1),
        // Mermaid's `direction` token, which no statement takes.
        ("C4Context\ndirection TB\n", 2, 1),
    ] {
        let Err(e) = db(source) else { panic!("{source:?} parsed") };
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

/// A `$alias=...` pair renames the bag: later statements find it under the
/// new alias, and the old one makes a new bag (Mermaid's lookups by alias).
#[test]
fn alias_pairs_rename_bags() {
    let d = db("C4Context\nPerson(p, \"P\", $alias=\"q\")\nPerson(q, \"Q\")\nPerson(p, \"P2\")\n\
         Boundary(b, \"B\", \"t\", $alias=\"c\") {\nPerson(x, \"X\")\n}\nBoundary(c, \"C\") {\nPerson(y, \"Y\")\n}\n\
         Boundary(b, \"B2\") {\nPerson(z, \"Z\")\n}\n")
    .unwrap();
    let aliases = |bags: &[super::super::db::Bag]| bags.iter().map(|b| b.str("alias").unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(aliases(&d.shapes), ["q", "p", "x", "y", "z"]);
    assert_eq!(d.shapes[0].text("label"), Some("Q"));
    assert_eq!(aliases(&d.boundaries), ["global", "c", "b"]);
    assert_eq!(d.boundaries[1].text("label"), Some("C"));
}

/// `c4Db` moves no argument: a `$key=value` pair in an alias or label slot
/// is stored there as the object `{ key: value }`.
#[test]
fn pairs_in_alias_and_label_slots_stay_objects() {
    use super::super::db::{Key, Val};
    let d = db(
        "C4Container\nPerson($sprite=\"x\", \"L\")\nPerson($sprite=\"x\", \"L2\")\nPerson(a, $descr=\"x\")\n\
         Container(c, $techn=\"T\", \"D2\")\nBoundary($x=\"1\", \"B\") {\nPerson(p, \"P\")\n}\n\
         UpdateElementStyle($x=\"a\", \"red\")\n",
    )
    .unwrap();
    // Each object alias is a new element, which no name finds; the sprite
    // pair sets no sprite.
    assert!(matches!(d.shapes[0].get("alias"), Some(Val::Obj(_))));
    assert_ne!(d.shapes[0].key("alias"), d.shapes[1].key("alias"));
    assert_eq!(d.shapes[0].text("label"), Some("L"));
    assert_eq!(d.shapes[0].get("sprite"), None);
    // An object label (no name is drawn); the pair's key is not set.
    assert!(matches!(d.shapes[2].get("label"), Some(Val::Obj(_))));
    assert_eq!(d.shapes[2].text("descr"), Some(""));
    // The positional arguments after it keep their slots.
    assert_eq!(d.shapes[3].text("techn"), Some("D2"));
    assert_eq!(d.shapes[3].get("descr"), Some(&Val::Text(String::new())));
    // A boundary with an object alias holds the elements declared in it.
    let boundary = d.boundaries[1].key("alias");
    assert!(matches!(boundary, Some(Key::Obj(_))));
    assert_eq!(d.shapes[4].key("parentBoundary"), boundary);
    // An object element name matches nothing.
    assert!(d.shapes.iter().chain(&d.boundaries).all(|s| s.get("bgColor").is_none()));
}

#[test]
fn pairs_in_relationship_slots() {
    use super::super::db::Val;
    let base = "C4Context\nPerson(a, \"A\")\nPerson(b, \"B\")\n";
    // An object end draws nowhere: Mermaid's `drawRels` throws.
    for source in ["Rel($x=\"1\", b, \"L\")", "Rel(a, $x=\"1\", \"L\")"] {
        let e = db(&format!("{base}{source}\n")).err().unwrap();
        assert!(format!("{e:#}").contains("\"[object Object]\""), "{e:#}");
    }
    // An object label is kept until a later `Rel` of the same ends replaces it.
    let d = db(&format!("{base}Rel(a, b, $techn=\"t\")\n")).unwrap();
    assert!(matches!(d.rels[0].get("label"), Some(Val::Obj(_))));
    assert_eq!(d.rels[0].text("techn"), Some(""));
    let d = db(&format!("{base}Rel(a, b, $techn=\"t\")\nRel(a, b, \"L\")\n")).unwrap();
    assert_eq!(d.rels[0].text("label"), Some("L"));
    // `UpdateRelStyle` with an object end changes nothing.
    let d = db(&format!("{base}Rel(a, b, \"L\")\nUpdateRelStyle($x=\"a\", b, \"red\")\n")).unwrap();
    assert_eq!(d.rels[0].get("textColor"), None);
}

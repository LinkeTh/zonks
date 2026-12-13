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

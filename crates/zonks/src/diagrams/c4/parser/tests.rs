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
        // A boundary's body starts with a diagram statement, after any `direction`.
        ("C4Context\nBoundary(b, \"Z\") {\ndirection LR\n}\n", 4, 1),
        // A `direction` goes on a line of its own.
        ("C4Context\ndirection LR Person(a, \"A\")\n", 2, 14),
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
    let aliases = |bags: &[super::super::db::Bag]| bags.iter().map(|b| b.str("alias").unwrap_or("<root>").to_owned()).collect::<Vec<_>>();
    assert_eq!(aliases(&d.shapes), ["q", "p", "x", "y", "z"]);
    assert_eq!(d.shapes[0].text("label"), Some("Q"));
    assert_eq!(aliases(&d.boundaries), ["<root>", "c", "b"]);
    assert_eq!(d.boundaries[1].text("label"), Some("C"));
}

/// Mermaid 13 (D452): a `$key=value` pair in an alias or label slot sets the
/// field it names and leaves the slot empty (Mermaid 12 stored the object
/// `{ key: value }` there).
#[test]
fn pairs_in_alias_and_label_slots_set_their_fields() {
    let d = db("C4Container\nPerson($sprite=\"x\", \"L\")\nPerson(a, $descr=\"x\")\n\
         Container(c, $techn=\"T\", \"D2\")\nBoundary($x=\"1\", \"B\") {\nPerson(p, \"P\")\n}\n\
         Boundary(b, $label=\"Zone\") {\nPerson(q, \"Q\")\n}\nUpdateElementStyle($x=\"a\", \"red\")\n")
    .unwrap();
    assert_eq!(d.shapes[0].str("alias"), Some(""));
    assert_eq!(d.shapes[0].text("label"), Some("L"));
    assert_eq!(d.shapes[0].str("sprite"), Some("x"));
    assert_eq!((d.shapes[1].text("label"), d.shapes[1].text("descr")), (Some(""), Some("x")));
    // The positional arguments after it keep their slots; a later one wins.
    assert_eq!((d.shapes[2].text("label"), d.shapes[2].text("techn")), (Some(""), Some("D2")));
    assert_eq!(d.boundaries[1].str("alias"), Some(""));
    assert_eq!(d.boundaries[1].str("x"), Some("1"));
    assert_eq!(d.shapes[3].str("parentBoundary"), Some(""));
    assert_eq!(d.boundaries[2].text("label"), Some("Zone"));
    // A pair where `UpdateElementStyle`'s element belongs matches nothing.
    assert!(d.shapes.iter().chain(&d.boundaries).all(|s| s.get("bgColor").is_none()));
}

#[test]
fn pairs_in_relationship_slots() {
    let base = "C4Context\nPerson(a, \"A\")\nPerson(b, \"B\")\n";
    // A pair where an end belongs leaves the end empty: no element is.
    for (source, ends) in [("Rel($x=\"1\", b, \"L\")", "\"\" -> \"b\""), ("Rel(a, $x=\"1\", \"L\")", "\"a\" -> \"\"")] {
        let e = db(&format!("{base}{source}\n")).err().unwrap();
        assert!(
            format!("{e:#}").contains(&format!("C4 rel {ends} references an unknown shape or boundary")),
            "{e:#}"
        );
    }
    // A pair in the label slot sets its field; the label is empty.
    let d = db(&format!("{base}Rel(a, b, $techn=\"t\")\n")).unwrap();
    assert_eq!((d.rels[0].text("label"), d.rels[0].text("techn")), (Some(""), Some("t")));
    // `UpdateRelStyle` with a pair end changes nothing.
    let d = db(&format!("{base}Rel(a, b, \"L\")\nUpdateRelStyle($x=\"a\", b, \"red\")\n")).unwrap();
    assert_eq!(d.rels[0].get("textColor"), None);
}

/// Mermaid 13 (#730): `direction` where a token starts sets the fill order of
/// the top level or of the boundary whose braces hold it (the last wins); in
/// a label or a comment it is text.
#[test]
fn direction_statements() {
    use super::super::db::{Direction, Key, ROOT};
    let d = db(
        "C4Context\ndirection LR\ndirection RL\nPerson(a, \"go direction LR now\") %% direction BT\n\
         Boundary(b, \"B\") {\n  direction BT\n  Person(c, direction TB)\n}\nBoundary(e, \"E\") {\nPerson(f, \"F\")\n}\n",
    )
    .unwrap();
    let root = match ROOT {
        super::super::db::Val::Obj(n) => Key::Obj(n),
        _ => unreachable!(),
    };
    assert_eq!(d.direction(root), Some(Direction::RL));
    assert_eq!(d.direction(Key::Name("b")), Some(Direction::BT));
    assert_eq!(d.direction(Key::Name("e")), None);
    assert_eq!(d.shapes[0].text("label"), Some("go direction LR now"));
    assert_eq!(d.shapes[1].text("label"), Some("direction TB"));
    // Alone after the header.
    assert_eq!(db("C4Context\ndirection TB\n").unwrap().direction(root), Some(Direction::TB));
}

/// Mermaid 13 (D452, #683): an unquoted argument stops at `)` and the line
/// end, a tab may come before a quote, a trailing `%%` comment keeps its line
/// break, `title`/`accDescription` run over `#` and a lone `title` is empty.
#[test]
fn mermaid_13_lexing() {
    let d = db("C4Context\nPerson(a, A)\nPerson(b,\t\"B\")\nPerson(c, \"C\") %% note\nPerson(d, D\nPerson(e, \"A \\\"q\\\" B\")\n").unwrap();
    let labels: Vec<_> = d.shapes.iter().map(|s| s.text("label").unwrap()).collect();
    assert_eq!(labels, ["A", "B", "C", "D", "A \\"]);
    assert_eq!(d.shapes[4].text("descr"), Some("q\\\" B\""));
    let d = db("C4Context\ntitle   Shop #1  \naccDescription a #b\nPerson(a, \"A\")\n").unwrap();
    assert_eq!((d.title.as_str(), d.acc_description.as_str()), ("Shop #1", "a #b"));
    let d = db("C4Context\ntitle\nPerson(a, \"A\")\n").unwrap();
    assert_eq!((d.title.as_str(), d.shapes.len()), ("", 1));
    // An empty `%%` line before the header leaves a line break.
    assert!(db("%%\n\nC4Context\nPerson(a, \"A\")\n").is_ok());
}

/// Mermaid 13 (D453): `accTitle:` sets the accessible title only; the
/// front-matter title is drawn when the text has none.
#[test]
fn titles() {
    let d = db("---\ntitle: FM\n---\nC4Context\naccTitle: AT\nPerson(a, \"A\")\n").unwrap();
    assert_eq!((d.title.as_str(), d.acc_title.as_str()), ("FM", "AT"));
    let d = db("---\ntitle: FM\n---\nC4Context\ntitle T\nPerson(a, \"A\")\n").unwrap();
    assert_eq!(d.title, "T");
}

/// Mermaid 13 (D454): `global` is an ordinary alias.
#[test]
fn global_is_an_ordinary_alias() {
    let d = db("C4Context\nBoundary(global, \"G\") {\nPerson(a, \"A\")\n}\n").unwrap();
    assert_eq!(d.boundaries.len(), 2);
    assert!(d.boundaries[0].is_root());
    assert_eq!(d.boundaries[1].text("label"), Some("G"));
    assert_eq!(d.shapes[0].str("parentBoundary"), Some("global"));
}

/// Mermaid 13 (D808, D457): an `UpdateRelStyle` pair sets the field it names
/// in any slot (an offset only when it names one), and an offset that is no
/// number counts as 0 with a warning.
#[test]
fn update_rel_style_pairs_and_offsets() {
    use super::super::db::Val;
    let source = "C4Context\nPerson(a, \"A\")\nPerson(b, \"B\")\nRel(a, b, \"L\")\n\
         UpdateRelStyle(a, b, \"red\", \"green\", \"5\", \"x\", $lineColor=\"blue\")\nUpdateRelStyle(a, b, $offsetX=\"abc\")\n";
    let (d, warnings) = crate::engine::collect_warnings(|| db(source).unwrap());
    let r = &d.rels[0];
    assert_eq!((r.str("textColor"), r.str("lineColor")), (Some("red"), Some("blue")));
    assert_eq!((r.get("offsetX"), r.get("offsetY")), (Some(&Val::Num(0.0)), Some(&Val::Num(0.0))));
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings.iter().all(|w| w.kind == crate::engine::WarningKind::InvalidSetting));
}

/// An empty `%%` line between statements is one more line break (Mermaid
/// 13's `nl`); 12.4.1's lexer kept two line breaks and failed.
#[test]
fn empty_comment_lines_between_statements() {
    for source in [
        "C4Context\nPerson(a, \"A\")\n%%\nPerson(b, \"B\")\n",
        "C4Context\nPerson(a, \"A\")\n%%\n%%\nPerson(b, \"B\")\n",
    ] {
        let d = db(source).unwrap_or_else(|e| panic!("{source}: {e}"));
        assert_eq!(d.shapes.len(), 2, "{source}");
    }
}

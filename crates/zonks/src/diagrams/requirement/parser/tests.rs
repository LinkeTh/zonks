use super::super::db::{RequirementDb, parse_db};

fn db(source: &str) -> anyhow::Result<RequirementDb<'static>> {
    static EMPTY: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| serde_json::json!({}));
    parse_db(source, &EMPTY)
}

/// The body's first line wins (its action runs last), keywords are
/// case-insensitive and `unqString` is trimmed.
#[test]
fn statements() {
    let d = db("requirementDiagram\nREQUIREMENT  my req :::c1 {\nid: 1\nID: 2\nrisk: HIGH\n}\n\
                element e {\ntype: t\n}\nmy req - satisfies -> e\nclass e c2\n")
    .unwrap();
    let v = d.oracle_view();
    assert_eq!(v["requirements"][0]["name"], "my req");
    assert_eq!(v["requirements"][0]["requirementId"], "1");
    assert_eq!(v["requirements"][0]["risk"], "High");
    assert_eq!(v["requirements"][0]["classes"][1], "c1");
    assert_eq!(v["relationships"][0]["src"], "my req");
    assert_eq!(v["elements"][0]["classes"][1], "c2");
}

/// JavaScript's non-Unicode `/i` does not fold `ſ` to `s`: `riſk` is no
/// field keyword.
#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("requirementDiagram\nrequirement r {\nrisk: none\n}\n", 3, 7),
        ("requirementDiagram\na - b -> c\n", 2, 5),
        ("requirementDiagram\nrequirement r {\nri\u{17F}k: low\n}\n", 3, 1),
        ("requirement\n", 1, 1),
    ] {
        let Err(e) = db(source) else { panic!("{source:?} parsed") };
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

/// Mermaid 13 (D431): a blank before a line end no longer swallows the line
/// break, so it is a line break where the grammar needs one (after the
/// header, after `{`, after a keyword or quoted value), where Mermaid 12
/// rejected the diagram.
#[test]
fn trailing_blanks_end_their_line() {
    for source in [
        "requirementDiagram \nrequirement a {\n}",
        "requirementDiagram\t\nrequirement a {\n}",
        "requirementDiagram  \n\nrequirement a {\n}",
        "requirementDiagram\nrequirement a { \n}",
        "requirementDiagram\nrequirement a {\n  risk: high \n  verifymethod: test\t\n}",
        "requirementDiagram\nrequirement a {\n  text: \"x\" \n}",
        "requirementDiagram\nrequirement a {\u{2028}\n}",
        "requirementDiagram\nrequirement a { \n  \n\t\n  id: 1\n}",
        "requirementDiagram\r\nrequirement a { \r\n  risk: low \r\n}",
    ] {
        let d = db(source).unwrap_or_else(|e| panic!("{source:?}: {e:#}"));
        assert_eq!(d.oracle_view()["requirements"][0]["name"], "a", "{source:?}");
    }
    let d = db("requirementDiagram\nrequirement a {\n  risk: high \n  verifymethod: test\t\n}").unwrap();
    assert_eq!(d.oracle_view()["requirements"][0]["verifyMethod"], "Test");
}

/// Where the grammar needs no line break, a line break after blanks is a
/// blank, as Mermaid 12's `\s+` read it: the forms Mermaid 12 accepted that
/// way keep their model.
#[test]
fn a_line_break_after_blanks_inside_a_statement_is_a_blank() {
    let d = db("requirementDiagram\nrequirement \n a {\n}\na - traces \n-> b\na - \ntraces -> b\n\"c\" \n- copies -> a").unwrap();
    let v = d.oracle_view();
    assert_eq!(v["requirements"][0]["name"], "a");
    let relations: Vec<_> = v["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["src"].clone(), r["dst"].clone()))
        .collect();
    assert_eq!(relations.len(), 3, "{relations:?}");
    assert_eq!(relations[2].0, "c");
    let d = db("requirementDiagram\nrequirement a {\n  risk: \nhigh\n}\nrequirement \"b\" \n{\n}").unwrap();
    let v = d.oracle_view();
    assert_eq!(v["requirements"][0]["risk"], "High");
    assert_eq!(v["requirements"][1]["name"], "b");
}

/// Mermaid 13 (D432): `direction` is a statement only at the start of a
/// line, and it ends its line; elsewhere the words are text.
#[test]
fn direction_only_at_a_line_start() {
    let d = db("requirementDiagram\na - traces -> b direction LR").unwrap();
    assert_eq!(d.direction(), "TB");
    assert_eq!(d.oracle_view()["relationships"][0]["dst"], "b direction LR");
    let d = db("requirementDiagram\nrequirement a {\n  text: go direction LR now\n}").unwrap();
    assert_eq!(d.oracle_view()["requirements"][0]["text"], "go direction LR now");
    for (source, direction) in [
        ("requirementDiagram\n  direction LR\nrequirement a {\n}", "LR"),
        ("requirementDiagram\ndirection lr\n", "LR"),
        ("requirementDiagram\ndirection\tRL # c\n", "RL"),
        ("requirementDiagram\ndirection BT", "BT"),
        ("requirementDiagram\na - traces -> b\n  direction LR", "LR"),
    ] {
        assert_eq!(
            db(source).unwrap_or_else(|e| panic!("{source:?}: {e:#}")).direction(),
            direction,
            "{source:?}"
        );
    }
    for source in [
        "requirementDiagram\ndirection BT x direction TB",
        "requirementDiagram\ndirection TBX\n",
        "requirementDiagram\ndirection LR foo bar\nrequirement a {\n}",
        "requirementDiagram\nfoo direction LR\n",
        "requirementDiagram\ndirection LR a - traces -> b\n",
        "requirementDiagram\ndirection LR;\n",
        "requirementDiagram\nxdirection LR\n",
        "requirementDiagram\ndirection\nTB foo\nx",
    ] {
        assert!(db(source).is_err(), "{source:?} parsed");
    }
}

use super::super::{Db, parse_db_with};
use serde_json::json;

fn db(source: &str) -> anyhow::Result<Db<'static>> {
    static CONFIG: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| json!({}));
    crate::parse::from_source(parse_db_with, source, &CONFIG)
}

#[test]
fn statements() {
    let d = db("venn-beta\ntitle Sets\nset A [\"Alpha\"]: 3\nset B\n  text b1 [one]\n\
         union A, B [AB]\ntext A x\nstyle A fill: #f00, stroke: rgb(1, 2, 3) red\n")
    .unwrap();
    assert_eq!(d.title, "Sets");
    assert_eq!(d.subsets.len(), 3);
    assert_eq!(d.subsets[0].label.as_deref(), Some("Alpha"));
    assert_eq!(d.subsets[0].size, 3.0);
    assert_eq!(d.texts[0], (vec!["B".into()], "b1".into(), Some("one".into())));
    assert_eq!(d.texts[1].1, "x");
    assert_eq!(d.styles[0].1[1].1, "rgb(1, 2, 3) red");
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("venn-beta\nunion A\n", 2, 1),
        ("venn-beta\n  text x\n", 2, 9),
        ("venn-beta\nset A @\n", 2, 7),
        ("vennx\n", 1, 1),
        ("venn-x\n", 1, 1),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

#[test]
fn bare_header() {
    let d = db("venn\nset venn\nset B\nunion venn, B\n").unwrap();
    assert_eq!(d.subsets.len(), 3);
    assert_eq!(d.subsets[0].sets, vec!["venn".to_owned()]);
}

#[test]
fn quotes_around_a_title_are_no_text() {
    for (title, text) in [
        ("\"My title\"", "My title"),
        (" \"a\" b \"c\" ", "a\" b \"c"),
        ("\"a\" b", "\"a\" b"),
        ("\"a", "\"a"),
        // A Markdown string, drawn without its backticks.
        ("\"`**y** z`\"", "**y** z"),
    ] {
        assert_eq!(db(&format!("venn-beta\ntitle {title}\nset A\n")).unwrap().title, text, "{title}");
    }
}

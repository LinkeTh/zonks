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

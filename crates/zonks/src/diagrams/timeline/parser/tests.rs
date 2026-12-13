use super::super::parse_db_with;

fn db(source: &str) -> anyhow::Result<super::Db<'static>> {
    crate::parse::from_source(parse_db_with, source, Box::leak(Box::new(serde_json::json!({}))))
}

#[test]
fn statements() {
    let d = db("timeline td\ntitle History\nsection 2000s\n2002 : LinkedIn : a:b\n     : Facebook\n2004\n").unwrap();
    assert_eq!(d.direction, "TD");
    assert_eq!(d.title, "History");
    assert_eq!(d.sections, ["2000s"]);
    assert_eq!(d.tasks[0].task, "2002 ");
    assert_eq!(d.tasks[0].events, ["LinkedIn ", "a:b", "Facebook"]);
    assert_eq!(d.tasks[1].events, Vec::<String>::new());
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        // An event needs a period (Mermaid fails with a TypeError).
        ("timeline\n  : orphan\n", 2, 3),
        ("timeline\n  2002:x\n", 2, 7),
        ("timelines\n", 1, 1),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

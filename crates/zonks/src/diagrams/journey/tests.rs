fn db(source: &str) -> anyhow::Result<super::Db<'static>> {
    crate::parse::from_source(super::parse_db_with, source, Box::leak(Box::new(serde_json::json!({}))))
}

#[test]
fn statements() {
    let d =
        db("journey\ntitle  My day\nsection Go to work\n  Make tea: 5: Me, Cat\n  Work:1\naccTitle: t\naccDescr {\n a\n}\naccDescr {}\n").unwrap();
    assert_eq!(d.title, " My day");
    assert_eq!(d.sections, ["Go to work"]);
    assert_eq!(d.tasks[0].task, "Make tea");
    assert_eq!(d.tasks[0].people, ["Me", "Cat"]);
    assert_eq!(d.tasks[1].score, 1.0);
    assert_eq!((d.acc_title.as_str(), d.acc_description.as_str()), ("t", "a"));
    // Keywords are case-insensitive; `title` needs a space.
    assert_eq!(db("JOURNEY\nTitle x\n").unwrap().title, "x");
    assert_eq!(db("journey\ntitles: 3\n").unwrap().tasks[0].task, "titles");
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("journey\n  Task without score\n", 2, 21),
        ("journey\n  a: 1; b\n", 2, 7),
        ("journeys\n", 1, 1),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

#[test]
fn legend_line_breaks_take_javascript_whitespace() {
    // U+FEFF is `\s` in JavaScript, not in Rust's Unicode `\s`.
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("journey\nsection S\n  T: 3: a<br\u{feff}>b\n", "m").unwrap();
    assert!(svg.contains(r#"<tspan x="50">a b</tspan>"#), "{svg}");
}

#[test]
fn actor_names_follow_javascript_object_keys() {
    // `Object.keys(actors)`: array indices first, numerically; `__proto__`
    // sets the prototype and leaves the legend, but its task circle draws.
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("journey\nsection S\n  T: 3: b, 10, 2, __proto__, 01, a\n", "m").unwrap();
    let legend: Vec<&str> = svg.split("<tspan x=\"50\">").skip(1).map(|t| &t[..t.find('<').unwrap()]).collect();
    assert_eq!(legend, ["2", "10", "01", "a", "b"], "{svg}");
    assert!(svg.contains("<title>__proto__</title>"), "{svg}");
}

#[test]
fn breaking_after_an_astral_character_leaves_a_replacement_character() {
    // `brokenWord.slice(0, -1)` keeps a lone surrogate, written as U+FFFD.
    let fonts = crate::fonts::FontSet::new(vec![
        include_bytes!("../../../assets/fonts/LiberationSans-Regular.ttf").to_vec(),
        include_bytes!("../../../fixtures/fonts/NotoSansMath-Regular.ttf").to_vec(),
    ]);
    let mut s = crate::engine::EngineSession::new(fonts);
    let word = "\u{1d400}".repeat(80);
    let svg = s.render_svg(&format!("journey\nsection S\n  T: 3: {word}\n"), "m").unwrap();
    assert!(svg.contains("\u{1d400}\u{fffd}-</tspan>"), "{svg}");
}

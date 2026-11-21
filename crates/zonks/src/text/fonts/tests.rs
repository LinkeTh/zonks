use super::*;

#[test]
fn parses_css_family_lists() {
    assert_eq!(
        parse_family_list(r#""trebuchet ms", verdana,  arial , sans-serif"#).unwrap(),
        ["trebuchet ms", "verdana", "arial", "sans-serif"]
    );
    assert_eq!(
        parse_family_list(r#""Recursive Variable",arial,sans-serif"#).unwrap(),
        ["Recursive Variable", "arial", "sans-serif"]
    );
    assert!(parse_family_list("a, , b").is_err());
    assert!(parse_family_list("inherit, courier").is_err());
    assert!(parse_family_list("123, courier").is_err());
    assert!(parse_family_list("--x, courier").is_err());
    assert!(parse_family_list("\"a\\\"\"").is_err());
}

#[test]
fn resolves_families_aliases_and_fallback_faces() {
    let files = [
        &include_bytes!("../../../assets/fonts/LiberationSans-Regular.ttf")[..],
        include_bytes!("../../../assets/fonts/default/LiberationMono-Regular.ttf"),
        include_bytes!("../../../assets/fonts/default/LiberationMono-Bold.ttf"),
        include_bytes!("../../../fixtures/fonts/DejaVuSans.ttf"),
    ]
    .map(FontFile::Static);
    let book = FaceSet::new(&files).unwrap();
    let ps = |id: ID| book.database().face(id).unwrap().post_script_name.clone();
    let name = |families: &str, weight: u16| book.font(families, weight, false, 16.0).map(|font| ps(font.face));
    assert_eq!(name(r#""trebuchet ms", verdana, arial, sans-serif"#, 400).unwrap(), "LiberationSans");
    assert_eq!(name("courier", 400).unwrap(), "LiberationMono");
    assert_eq!(name("Courier New", 700).unwrap(), "LiberationMono-Bold");
    assert_eq!(name("monospace", 400).unwrap(), "LiberationMono");
    assert_eq!(name("verdana, sans-serif", 400).unwrap(), "LiberationSans");
    assert_eq!(name("DejaVu Sans", 400).unwrap(), "DejaVuSans");
    assert!(name("verdana", 400).is_err());
    // Per-glyph fallback: a supplied face that covers the character.
    let arrow = book.fallback_face('\u{2603}', 400, false).unwrap();
    assert_eq!(arrow.map(ps).as_deref(), Some("DejaVuSans"));
    // The requested weight wins among covering faces.
    let a = book.fallback_face('A', 700, false).unwrap().unwrap();
    assert_eq!(ps(a), "LiberationMono-Bold");
    assert_eq!(book.fallback_face('\u{4e00}', 400, false).unwrap(), None);
}

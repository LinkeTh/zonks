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
        &include_bytes!("../../../assets/fonts/core/NotoSans-Regular.ttf")[..],
        include_bytes!("../../../assets/fonts/core/NotoSansMono-Regular.ttf"),
        include_bytes!("../../../assets/fonts/core/NotoSansMono-Bold.ttf"),
        include_bytes!("../../../fixtures/fonts/DejaVuSans.ttf"),
    ]
    .map(FontFile::Static);
    let book = FaceSet::new(&files).unwrap();
    let ps = |id: ID| book.database().face(id).unwrap().post_script_name.clone();
    let name = |families: &str, weight: u16| book.font(families, weight, false, 16.0).map(|font| ps(font.face));
    assert_eq!(name(r#""trebuchet ms", verdana, arial, sans-serif"#, 400).unwrap(), "NotoSans-Regular");
    assert_eq!(name("courier", 400).unwrap(), "NotoSansMono-Regular");
    assert_eq!(name("Courier New", 700).unwrap(), "NotoSansMono-Bold");
    assert_eq!(name("monospace", 400).unwrap(), "NotoSansMono-Regular");
    assert_eq!(name("verdana, sans-serif", 400).unwrap(), "NotoSans-Regular");
    // Mermaid 13's default stack.
    assert_eq!(
        name(r#"Arimo, Arial, "Liberation Sans", Helvetica, sans-serif"#, 400).unwrap(),
        "NotoSans-Regular"
    );
    assert_eq!(name("arimo", 400).unwrap(), "NotoSans-Regular");
    assert_eq!(name("\"Liberation Sans\"", 400).unwrap(), "NotoSans-Regular");
    assert_eq!(name("DejaVu Sans", 400).unwrap(), "DejaVuSans");
    assert!(name("verdana", 400).is_err());
    // Per-glyph fallback: a supplied face that covers the character.
    let arrow = book.fallback_face('\u{2603}', 400, false).unwrap();
    assert_eq!(arrow.map(ps).as_deref(), Some("DejaVuSans"));
    // A face outside the standard families (DejaVu Sans) wins over the
    // faces of Noto Sans and Noto Sans Mono, whatever the weight.
    let a = book.fallback_face('A', 700, false).unwrap().unwrap();
    assert_eq!(ps(a), "DejaVuSans");
    assert_eq!(book.fallback_face('\u{4e00}', 400, false).unwrap(), None);
    // Among the standard families, the requested weight wins.
    let standard = FaceSet::new(&files[..3]).unwrap();
    let ps = |id: ID| standard.database().face(id).unwrap().post_script_name.clone();
    assert_eq!(ps(standard.fallback_face('A', 700, false).unwrap().unwrap()), "NotoSansMono-Bold");
    assert_eq!(
        ps(standard.fallback_face('\u{2192}', 400, false).unwrap().unwrap()),
        "NotoSansMono-Regular"
    );
}

/// Of two supplied faces of one family and weight, CSS font matching takes
/// the first supplied, whether the weight matches exactly or the nearest
/// lighter or heavier weight is taken.
#[test]
fn equal_weight_faces_match_in_supply_order() {
    let regular = &include_bytes!("../../../assets/fonts/core/NotoSans-Regular.ttf")[..];
    let files = [regular, regular].map(FontFile::Static);
    let book = FaceSet::new(&files).unwrap();
    let first = book.database().faces().next().unwrap().id;
    // Exact, 400 to 500 (lighter), below 400 (heavier) and above 500
    // (lighter).
    for weight in [400, 450, 300, 700] {
        assert_eq!(book.family_face("Noto Sans", weight, false), Some(first), "{weight}");
    }
}

#[test]
fn computes_css_font_weights() {
    for (value, parent, weight) in [
        ("normal", 700, Some(400)),
        ("Bold", 100, Some(700)),
        ("bolder", 100, Some(400)),
        ("bolder", 400, Some(700)),
        ("bolder", 600, Some(900)),
        ("bolder", 950, Some(950)),
        ("lighter", 50, Some(50)),
        ("lighter", 400, Some(100)),
        ("lighter", 600, Some(400)),
        ("lighter", 900, Some(700)),
        (" 1 ", 400, Some(1)),
        ("650", 400, Some(650)),
        ("1000", 400, Some(1000)),
        ("0", 400, None),
        ("1001", 400, None),
        ("600.5", 400, None),
        ("heavy", 400, None),
    ] {
        assert_eq!(css_font_weight(value, parent), weight, "{value} {parent}");
    }
}

use super::data_text;

#[test]
fn data_is_the_text_between_its_delimiters() {
    for (token, lines) in [
        ("{ a: 1 }", vec!["a: 1"]),
        ("{a:1}", vec!["a:1"]),
        ("\" x \"", vec!["x"]),
        ("'x'", vec!["x"]),
        ("{}", vec![]),
        ("\"\"", vec![]),
        ("{\n}\n", vec![]),
        ("{\n\n  a\n    b  \n\n  c\n \n}", vec!["a", "  b", "", "c"]),
        ("{\n\ta\n\t  \tb\tc\n}\n", vec!["a", "    b   c"]),
        ("{{\"a\": {}}}", vec!["{\"a\": {}}"]),
    ] {
        assert_eq!(data_text(token), lines, "{token:?}");
    }
}

/// Each namespace has one lane per band, whichever frames come between.
#[test]
fn a_namespace_has_one_lane_per_band() {
    let mut engine = crate::EngineSession::new(crate::fonts::default());
    let svg = engine
        .render_svg(
            "eventmodeling\ntf 01 ui Cart.Page\ntf 02 cmd Cart.Add\ntf 03 evt Cart.Added\ntf 04 evt Shop.Opened\n\
             tf 05 evt Plain\ntf 06 evt Cart.Removed\ntf 07 cmd Cart.Clear\n",
            "m",
        )
        .unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let texts: Vec<_> = doc.descendants().filter(|n| n.has_tag_name("text")).filter_map(|n| n.text()).collect();
    let lanes: Vec<_> = texts.into_iter().filter(|t| t.contains(':') || *t == "Events").collect();
    assert_eq!(lanes, ["UI/A: Cart", "C/RM: Cart", "Events", "Stream: Cart", "Stream: Shop"], "{svg}");
}

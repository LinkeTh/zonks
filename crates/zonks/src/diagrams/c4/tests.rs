const COMPONENT: &str = "C4Component\nComponent(a, \"Accounts Controller\", \"Rust\", \"Provides account summaries to signed-in customers\")\n";

/// The rendered description's lines and the element's width.
fn description(source: &str) -> (usize, f64) {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    let descr = &svg[svg.find("class=\"c4-descr\"").expect("a description")..];
    let descr = &descr[..descr.find("</text>").unwrap()];
    let rect = &svg[svg.find("<rect").unwrap()..];
    let at = rect.find(" width=\"").unwrap() + 8;
    let width = rect[at..at + rect[at..].find('"').unwrap()].parse().unwrap();
    (descr.matches("text-outer-tspan").count(), width)
}

#[test]
fn elements_grow_before_their_text_wraps() {
    let (lines, width) = description(COMPONENT);
    assert_eq!(lines, 1);
    assert!(width > 216.0 && width <= 324.0, "{width}");
}

#[test]
fn an_explicit_width_or_padding_keeps_mermaids_wrapping() {
    for config in ["width: 216", "c4ShapePadding: 20"] {
        let (lines, width) = description(&format!("---\nconfig:\n  c4:\n    {config}\n---\n{COMPONENT}"));
        assert!(lines > 1, "{config}: {lines}");
        assert_eq!(width, 216.0, "{config}");
    }
}

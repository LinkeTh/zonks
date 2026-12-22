use serde_json::json;

fn render(config: serde_json::Value, source: &str) -> String {
    let options = crate::Options {
        config,
        embed_fonts: false,
        ..Default::default()
    };
    crate::render_with(source, &options).unwrap()
}

#[test]
fn the_painter_writes_mermaid_13s_structure() {
    let svg = render(
        json!({"theme": "dark", "pie": {"highlightSlice": "A"}}),
        "pie title T\n  accDescr: D\n  \"A\": 2\n  \"B\": 1\n",
    );
    assert!(!svg.contains("<style") && !svg.contains(" id=\"chart-"), "{svg}");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let root = doc.root_element();
    assert_eq!(root.attribute("class"), Some("mermaid mermaid-pie"));
    assert_eq!(root.attribute("role"), Some("img"));
    assert_eq!(root.attribute("aria-describedby"), Some("mermaid-desc"));
    assert!(root.attribute("font-family").is_some() && root.attribute("fill").is_some());
    let slices: Vec<_> = doc
        .descendants()
        .filter(|n| n.attribute("class").is_some_and(|c| c.starts_with("pieCircle")))
        .collect();
    // `.pieCircle.highlighted` over `.pieCircle`.
    assert_eq!(slices[0].attribute("opacity"), Some("1"));
    assert_eq!(slices[0].attribute("style"), Some("scale: 1.05"));
    assert_eq!(slices[1].attribute("opacity"), Some("0.7"));
    let title = doc.descendants().find(|n| n.attribute("class") == Some("pieTitleText")).unwrap();
    assert_eq!(title.attribute("text-anchor"), Some("middle"));
    assert_eq!(title.attribute("font-size"), Some("25px"));
}

#[test]
fn an_empty_pie_shows_its_whole_circle() {
    // As in Mermaid 13: the legend takes its place without a text.
    for (position, moved) in [("right", false), ("left", true)] {
        let source = "%%{init: {\"pie\": {\"legendPosition\": \"{position}\"}}}%%\npie".replace("{position}", position);
        let svg = crate::render(&source, "x").unwrap();
        assert!(svg.contains("viewBox=\"0 0 512 450\""), "{svg}");
        assert_eq!(svg.contains("translate(22, 0)"), moved, "{svg}");
    }
}

#[test]
fn the_painter_writes_mermaid_13s_structure() {
    let options = crate::Options {
        config: serde_json::json!({"themeVariables": {"packet": {"startByteColor": "red", "blockFillColor": "#123456"}}}),
        embed_fonts: false,
        ..Default::default()
    };
    let svg = crate::render_with("packet\n  accTitle: A\n  0-7: \"a\"\n  8-15: \"b\"\n", &options).unwrap();
    assert!(!svg.contains("<style") && !svg.contains("chart-title"), "{svg}");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let root = doc.root_element();
    assert_eq!(root.attribute("class"), Some("mermaid mermaid-packet"));
    assert_eq!(root.attribute("aria-labelledby"), Some("mermaid-title"));
    let class = |c: &str| doc.descendants().find(|n| n.attribute("class") == Some(c)).unwrap();
    assert_eq!(class("packetBlock").attribute("fill"), Some("#123456"));
    assert_eq!(class("packetByte start").attribute("fill"), Some("red"));
    assert_eq!(class("packetByte start").attribute("font-size"), Some("10px"));
    assert_eq!(class("packetByte end").attribute("fill"), Some("black"));
    assert_eq!(class("packetLabel").attribute("font-size"), Some("12px"));
}

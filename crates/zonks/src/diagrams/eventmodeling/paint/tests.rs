/// The render is Mermaid 13's structure: no stylesheet or `<marker>`, the
/// box texts' styles as attributes, the arrowheads drawn in place.
#[test]
fn renders_write_the_paint_and_draw_arrowheads_in_place() {
    let options = crate::Options {
        embed_fonts: false,
        ..Default::default()
    };
    let svg = crate::render_with("eventmodeling\ntf 01 cmd Shop.Place\ntf 02 evt Orders.Placed ->> 01", &options).unwrap();
    assert!(
        !svg.contains("<style") && !svg.contains("<marker") && !svg.contains("marker-end"),
        "{svg}"
    );
    assert!(svg.contains(r#"class="mermaid mermaid-eventmodeling""#), "{svg}");
    assert!(
        svg.contains(r##"></path><g class="marker" transform="##) && svg.contains(r##"<polygon points="0 0, 10 3.5, 0 7" fill="#333333">"##),
        "{svg}"
    );
    assert!(svg.contains(r#"<tspan font-weight="700">"#), "{svg}");
    assert!(!svg[svg.find('>').unwrap()..].contains(" style="), "{svg}");
}

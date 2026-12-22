use super::*;

/// The paint equals the declarations of the pinned Mermaid's railroad
/// rules (`fixtures/mermaid-stylesheets.json`), rule by rule.
#[test]
fn paint_matches_mermaids_rules() {
    let capture: Value = serde_json::from_str(include_str!("../../../../fixtures/mermaid-stylesheets.json")).unwrap();
    let case = capture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["module"] == "diagrams/railroad/styles.ts")
        .unwrap();
    let mut state = crate::config::ConfigState::new();
    state
        .initialize(&serde_json::json!({"theme": case["theme"], "look": case["look"]}))
        .unwrap();
    let theme = Theme::of(&state.effective()).unwrap();
    let paints = theme.paints();
    let css = case["output"].as_str().unwrap();
    let mut compared = 0;
    for rule in css.split('}') {
        let Some((selectors, body)) = rule.split_once('{') else { continue };
        let selector = selectors.split(',').next().unwrap().split_once(' ').map_or("", |(_, s)| s);
        let paint = match selector {
            ".railroad-terminal rect" => paints.of(Part::Rect(BoxKind::Terminal)),
            ".railroad-terminal text" => paints.of(Part::Text(BoxKind::Terminal)),
            ".railroad-nonterminal rect" => paints.of(Part::Rect(BoxKind::NonTerminal)),
            ".railroad-nonterminal text" => paints.of(Part::Text(BoxKind::NonTerminal)),
            ".railroad-special rect" => paints.of(Part::Rect(BoxKind::Special)),
            ".railroad-special text" => paints.of(Part::Text(BoxKind::Special)),
            ".railroad-line" => paints.of(Part::Line),
            ".railroad-start circle" => paints.of(Part::Marker),
            ".railroad-rule-name" => paints.of(Part::RuleName),
            // No comment is drawn; the root is the rules' scope, not
            // inside it.
            s if s.starts_with(".railroad-comment") || s == ".railroad-diagram" || !s.starts_with(".railroad-") => continue,
            s => panic!("unported rule {s}"),
        };
        let declarations: Vec<(&str, &str)> = body.split(';').filter_map(|d| d.split_once(':')).collect();
        assert_eq!(*paint, Paint::checked(&declarations), "{selector}");
        compared += 1;
    }
    assert_eq!(compared, 9);
}

#[test]
fn renders_write_the_paint_as_attributes() {
    let mut session = crate::EngineSession::new(crate::fonts::default());
    session.initialize(None);
    session.set_embed_fonts(false);
    let svg = session.render_svg("railroad-ebnf\nrule = \"a\" , b ;\n", "r").unwrap();
    assert!(!svg.contains("<style"), "{svg}");
    assert!(svg.contains(r#"class="mermaid mermaid-railroad railroad-diagram""#), "{svg}");
    assert!(svg.contains(r##"rx="10" ry="10" fill="#ffffde" stroke="##), "{svg}");
    assert!(svg.contains(r#"class="railroad-line""#) && svg.contains(r#"fill="none""#), "{svg}");
}

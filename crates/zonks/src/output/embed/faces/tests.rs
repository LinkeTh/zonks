use super::*;

fn split(svg: &str) -> String {
    let set = crate::fonts::default();
    let db = set.database();
    split_text_by_face(svg, &set, |id| db.face(id).unwrap().post_script_name.clone())
        .unwrap()
        .into_owned()
}

/// The `(x, font-family, text)` of each run span of `svg`.
fn spans(svg: &str) -> Vec<(f64, String, String)> {
    let doc = roxmltree::Document::parse(svg).unwrap();
    doc.descendants()
        .filter(|n| n.has_tag_name("tspan") && n.attribute("text-anchor") == Some("start"))
        .map(|n| {
            (
                n.attribute("x").unwrap().parse().unwrap(),
                n.attribute("font-family").unwrap().trim_matches('"').to_owned(),
                n.text().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn mixed_lines_become_one_placed_chunk_per_face() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><text style="font-family: arial; font-size: 20px; text-anchor: middle"><tspan x="100" y="10">A &amp; B</tspan><tspan x="100" y="40">x → y</tspan></text></svg>"#;
    let out = split(svg);
    // A line drawn with its own face alone stays.
    assert!(out.contains(r#"<tspan x="100" y="10">A &amp; B</tspan>"#), "{out}");
    let math = if crate::fonts::BUNDLES_FALLBACKS {
        "NotoSansMath-Regular"
    } else {
        "NotoSansMono-Regular"
    };
    let runs = spans(&out);
    let names: Vec<(&str, &str)> = runs.iter().map(|(_, f, t)| (f.as_str(), t.as_str())).collect();
    assert_eq!(names, [("NotoSans-Regular", "x "), (math, "→"), ("NotoSans-Regular", " y")]);
    // Placed left to right around the anchor by the measured advances.
    let set = crate::fonts::default();
    let render = RenderFonts::new(&set, None);
    let width: f64 = render.drawn_runs("arial", 400, false, 20.0, "x → y").unwrap().iter().map(|r| r.2).sum();
    assert!((runs[0].0 - (100.0 - width / 2.0)).abs() < 1e-9, "{runs:?}");
    assert!(runs[0].0 < runs[1].0 && runs[1].0 < runs[2].0, "{runs:?}");
}

#[test]
fn right_to_left_runs_are_placed_in_visual_order() {
    if !crate::fonts::BUNDLES_FALLBACKS {
        return;
    }
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><text style="font-family: arial; font-size: 16px"><tspan x="0">Order طلب جديد now</tspan></text></svg>"#;
    let runs = spans(&split(svg));
    let at = |text: &str| runs.iter().find(|r| r.2 == text).unwrap_or_else(|| panic!("{text} in {runs:?}")).0;
    // The Arabic words read right to left: the first word on the right.
    assert!(at("Order ") < at("جديد") && at("جديد") < at("طلب") && at("طلب") < at(" now"), "{runs:?}");
}

#[test]
fn other_text_stays() {
    let set = crate::fonts::default();
    // One face; a family the set lacks; text outside a line; spacing.
    for svg in [
        r#"<svg xmlns="http://www.w3.org/2000/svg" font-family="serif"><text x="0">plain</text></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><text x="0" font-family="Unknown Family">→</text></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" font-family="serif"><text>a→</text></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" font-family="serif"><text x="0">a<tspan x="5">→</tspan>b</text></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" font-family="serif"><text x="0">a<tspan dy="5">→</tspan></text></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" font-family="serif"><text x="0" letter-spacing="2">a→</text></svg>"#,
    ] {
        assert!(
            matches!(split_text_by_face(svg, &set, |_| "x".into()).unwrap(), Cow::Borrowed(_)),
            "{svg}"
        );
    }
    let mixed = r#"<svg xmlns="http://www.w3.org/2000/svg" font-family="serif"><text x="0">a→</text></svg>"#;
    assert!(split_text_by_face(mixed, &set, |_| "a\"b".into()).is_err());
    let styled = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>text{}</style><text x="0">a</text></svg>"#;
    assert!(split_text_by_face(styled, &set, |_| "x".into()).is_err());
}

#[test]
fn inline_spans_keep_their_styles() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" font-family="serif"><text x="10">a <tspan font-weight="bold">→ b</tspan></text></svg>"#;
    let out = split(svg);
    let math = if crate::fonts::BUNDLES_FALLBACKS {
        "NotoSansMath-Regular"
    } else {
        // The bold weight of the other standard family's face.
        "NotoSansMono-Bold"
    };
    let runs = spans(&out);
    let names: Vec<(&str, &str)> = runs.iter().map(|(_, f, t)| (f.as_str(), t.as_str())).collect();
    assert_eq!(names, [("NotoSerif-Regular", "a "), (math, "→"), ("NotoSerif-Bold", " b")]);
    assert_eq!(runs[0].0, 10.0);
    assert!(out.contains(r#"<tspan font-weight="bold"><tspan x="#), "{out}");
}

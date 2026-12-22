use super::*;

fn render(source: &str, config: serde_json::Value) -> String {
    let mut session = crate::engine::EngineSession::new(crate::fonts::default());
    session.initialize(Some(&config));
    session.render_svg(source, "t").unwrap()
}

fn render_err(source: &str) -> String {
    let mut session = crate::engine::EngineSession::new(crate::fonts::default());
    session.initialize(None);
    format!("{:#}", session.render_svg(source, "t").unwrap_err())
}

#[test]
fn flowchart_labels_are_svg_text() {
    let svg = render(
        "flowchart TD\n  A[\"`Start **bold** _it_`\"] -->|edge label| B[\"line one<br>line two\"]\n",
        serde_json::json!({}),
    );
    assert!(!svg.contains("<foreignObject"), "{svg}");
    assert!(svg.contains(">Start <tspan font-weight=\"700\">bold</tspan>"), "{svg}");
    assert!(svg.contains("<tspan font-style=\"italic\">it</tspan>"), "{svg}");
    assert!(svg.contains(">line one</tspan><tspan"), "{svg}");
    assert!(svg.contains(">edge label</tspan>"), "{svg}");
    // The edge label's background rects are styled by the stylesheet.
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let background = doc
        .descendants()
        .find(|n| n.has_tag_name("rect") && n.attribute("class") == Some("labelBkg"))
        .expect("the edge label background");
    assert_eq!(background.attribute("fill"), Some("rgba(204, 204, 204, 0.5)"), "{svg}");
    assert!(doc.descendants().any(|n| n.has_tag_name("tspan")));
}

#[test]
fn label_families_write_text() {
    for source in [
        "stateDiagram-v2\n  [*] --> Waiting\n  Waiting --> Done : finish\n",
        "classDiagram\n  class Animal {\n    +name\n    +eat()\n  }\n",
        "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  CUSTOMER {\n    string name\n  }\n",
        "requirementDiagram\n  requirement r {\n    id: 1\n    text: the text\n  }\n",
        "kanban\n  todo[Todo]\n    a[Write]\n",
        "journey\n  section Morning\n    Make tea: 5: Me\n",
        "venn-beta\n  set A\n    text note\n",
        "eventmodeling\ntf 01 evt Placed\n",
    ] {
        let svg = render(source, serde_json::json!({}));
        assert!(!svg.contains("<foreignObject"), "{source}: {svg}");
        assert!(svg.contains("<tspan x="), "{source}: {svg}");
    }
}

#[test]
fn inline_paint_reaches_the_runs() {
    let svg = render(
        "flowchart TD\n  A[\"a <u>b</u> <s>c</s> <span style='color: #ff0000'>d</span>\"]\n",
        serde_json::json!({}),
    );
    assert!(svg.contains("<tspan text-decoration=\"underline\">b<"), "{svg}");
    assert!(svg.contains("<tspan text-decoration=\"line-through\">c<"), "{svg}");
    assert!(svg.contains("<tspan fill=\"#ff0000\">d<"), "{svg}");
}

#[test]
fn wrapped_labels_keep_their_breaks() {
    let long = "word ".repeat(40);
    let svg = render(&format!("flowchart TD\n  A[\"{}\"]\n", long.trim()), serde_json::json!({}));
    let lines = svg.matches("<tspan x=").count();
    assert!(lines > 1, "{svg}");
}

#[test]
fn image_sizes_mermaid_13_does_not_read_fall_back() {
    // A width Mermaid 13 does not read takes the given height (a square).
    let svg = render(
        "flowchart TD\n  A[\"<img src='x.png' width='10%' height='5'>\"]\n",
        serde_json::json!({"imageLabels": true}),
    );
    assert!(svg.contains(r#"width="5" height="5""#), "{svg}");
}

#[test]
fn label_links_wrap_their_runs() {
    let svg = render(
        "flowchart TD\n  A[\"see <a href='https://example.com/?a=1&b=2'>the <b>docs</b></a> now\"]\n",
        serde_json::json!({}),
    );
    assert!(
        svg.contains(">see <a xlink:href=\"https://example.com/?a=1&amp;b=2\" target=\"_blank\" rel=\"noopener noreferrer\">the <tspan font-weight=\"700\">docs</tspan></a> now</tspan>"),
        "{svg}"
    );
    roxmltree::Document::parse(&svg).unwrap();
    // Links outside the policy draw their text unlinked, however encoded;
    // the drawing is the same as without the link.
    let plain = render("flowchart TD\n  A[\"x <b>y</b>\"]\n", serde_json::json!({}));
    for href in [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        " javascript:alert(1)",
        "&#106;avascript:alert(1)",
        "java&#9;script:alert(1)",
        "data:text/html,x",
        "vbscript:x",
    ] {
        let svg = render(
            &format!("flowchart TD\n  A[\"<a href='{href}'>x <b>y</b></a>\"]\n"),
            serde_json::json!({"securityLevel": "loose"}),
        );
        // Kept links are relative (`java&script:` has no scheme).
        let doc = roxmltree::Document::parse(&svg).unwrap();
        for a in doc.descendants().filter(|n| n.has_tag_name("a")) {
            let value = a.attribute(("http://www.w3.org/1999/xlink", "href")).unwrap().to_ascii_lowercase();
            let scheme = value.split(':').next().unwrap();
            assert!(value == scheme || !scheme.chars().all(|c| c.is_ascii_alphanumeric()), "{href}: {value}");
        }
        if !svg.contains("<a ") {
            let text = |s: &str| s[s.find("<text").unwrap()..].split("</text>").next().unwrap().to_owned();
            assert_eq!(text(&svg), text(&plain), "{href}");
        }
    }
}

#[test]
fn label_images_are_inline_boxes() {
    let svg = render(
        "flowchart TD\n  A[\"a <img src='logo.png' width='20' height='40' alt='Logo'> b\"]\n  B[\"<img src='https://example.com/i.png' height='30'>\"]\n",
        serde_json::json!({"imageLabels": true}),
    );
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let images: Vec<_> = doc.descendants().filter(|n| n.has_tag_name("image")).collect();
    assert_eq!(images.len(), 2, "{svg}");
    let attr = |n: &roxmltree::Node, a: &str| n.attribute(a).unwrap().parse::<f64>().unwrap();
    let href = |n: &roxmltree::Node| n.attribute(("http://www.w3.org/1999/xlink", "href")).unwrap().to_owned();
    assert_eq!(href(&images[0]), "logo.png");
    assert_eq!((attr(&images[0], "width"), attr(&images[0], "height")), (20.0, 40.0));
    assert_eq!(images[0].attribute("aria-label"), Some("Logo"));
    // One side given: a square (Mermaid 13).
    assert_eq!(href(&images[1]), "https://example.com/i.png");
    assert_eq!((attr(&images[1], "width"), attr(&images[1], "height")), (30.0, 30.0));
    // The image's bottom sits on the baseline, the line box grows to hold
    // it, and the text after it starts past it.
    let line = doc.descendants().find(|n| n.has_tag_name("tspan") && n.attribute("y").is_some()).unwrap();
    assert!((attr(&images[0], "y") + 40.0 - attr(&line, "y")).abs() < 1e-6, "{svg}");
    assert!(attr(&images[0], "y").abs() < 1e-6, "{svg}");
    let after = line.children().find(|n| n.has_tag_name("tspan")).unwrap();
    assert!((attr(&after, "x") - attr(&images[0], "x") - 20.0).abs() < 1e-6, "{svg}");
    // A source the link policy refuses is removed, as DOMPurify removes it:
    // the box stays, nothing is drawn.
    let svg = render(
        "flowchart TD\n  A[\"<img src='javascript:alert(1)' width='5' height='5'>\"]\n",
        serde_json::json!({"imageLabels": true}),
    );
    assert!(!svg.contains("<image"), "{svg}");
    // Without the integrator's `imageLabels`, an image is drawn as written.
    let svg = render("flowchart TD\n  A[\"<img src='logo.png'>\"]\n", serde_json::json!({}));
    assert!(!svg.contains("<image") && svg.contains("&lt;img src="), "{svg}");
}

#[test]
fn label_paint_values_stay_plain() {
    assert_eq!(css_color(" #ff0000 ").unwrap(), "#ff0000");
    assert_eq!(css_color("rgb(1, 2, 3)").unwrap(), "rgb(1, 2, 3)");
    assert_eq!(css_color("rgba(1 2 3 / 50%)").unwrap(), "rgba(1 2 3 / 50%)");
    assert_eq!(css_color("hsl(120deg, 50%, 25%)").unwrap(), "hsl(120deg, 50%, 25%)");
    assert_eq!(css_color("Tomato").unwrap(), "Tomato");
    assert_eq!(css_color("oklch(60% 0.1 120 / none)").unwrap(), "oklch(60% 0.1 120 / none)");
    assert_eq!(css_color("color-mix(in lch, red 40%, blue)").unwrap(), "color-mix(in lch, red 40%, blue)");
    for bad in [
        // Valid, but above 64 bytes.
        "color-mix(in srgb, rgb(from red r g b / alpha), color(srgb 1 1 1 / 1))",
        "url(#x)",
        "red; fill: blue",
        "\"x\"",
        "expression(alert(1))",
        "var(--x)",
        "rgb(calc(1), 2, 3)",
        "#12345",
        "",
        "none",
        "inherit",
        "\u{a0}red",
    ] {
        assert!(css_color(bad).is_err(), "{bad}");
    }
    assert_eq!(css_color("transparent").unwrap(), "transparent");
    assert_eq!(css_color("currentColor").unwrap(), "currentColor");
    // `none` is no colour: the browser drops the declaration.
    assert_eq!(css_paint("color", " None ").unwrap(), None);
    assert_eq!(css_paint("background-color", "none").unwrap(), None);
    assert_eq!(css_paint("background", "none").unwrap().as_deref(), Some("none"));
    assert_eq!(css_paint("color", "red").unwrap().as_deref(), Some("red"));
    // A dropped declaration neither paints nor claims `!important`.
    let color = |style: &str| label_style(style).unwrap().color;
    assert_eq!(color("color:red!important;color:none!important").as_deref(), Some("red"));
    assert_eq!(color("color:none!important;color:red").as_deref(), Some("red"));
    assert_eq!(color("color:none"), None);
    assert_eq!(css_number(" 0.5 ").unwrap(), "0.5");
    assert!(css_number("50%").is_ok());
    assert!(css_number("calc(1)").is_err());
}

#[test]
fn writes_lines_runs_and_backgrounds() {
    let run = |text: &str, weight, paint: Paint| TextRun {
        text: text.into(),
        weight,
        italic: false,
        mono: false,
        paint,
        x: 2.0,
        width: 5.0,
        size: None,
        rise: 0.0,
    };
    let label = TextLabel {
        family: "arial".into(),
        size: 14.0,
        weight: 400,
        italic: false,
        width: 30.0,
        height: 21.0,
        ascent: 13.0,
        descent: 3.0,
        align: Align::Center,
        inset: 0.0,
        lines: vec![TextLine {
            baseline: 15.5,
            width: 20.0,
            runs: vec![
                run("a<", 400, Paint::default()),
                run(
                    "b",
                    700,
                    Paint {
                        background: Some("#00ff00".into()),
                        ..Paint::default()
                    },
                ),
            ],
        }],
        fills: vec![],
        marks: vec![],
    };
    let out = label_fragment(
        &label,
        &Look {
            class: "nodeLabel ",
            style: "color: red !important; stroke: blue; opacity: 0.5",
            background: Background::Rect,
        },
    )
    .unwrap()
    .markup();
    assert!(out.starts_with("<rect class=\"background\""), "{out}");
    // The run background sits on the line's content area.
    assert!(
        out.contains("<rect x=\"7\" y=\"2.5\" width=\"5\" height=\"16\" style=\"fill: #00ff00; stroke: none; opacity: 0.5;\">"),
        "{out}"
    );
    assert!(out.contains("<text class=\"nodeLabel\" fill=\"currentColor\""), "{out}");
    assert!(out.contains("fill: red; opacity: 0.5;\">"), "{out}");
    assert!(
        out.contains("<tspan x=\"5\" y=\"15.5\">a&lt;<tspan style=\"font-weight: 700;\">b</tspan></tspan>"),
        "{out}"
    );
    // An empty label writes no text.
    let empty = label_fragment(&TextLabel::empty(), &Look::default()).unwrap();
    assert!(empty.markup().is_empty());
}

#[test]
fn backgrounds_titles_and_zero_line_heights_survive() {
    let config = serde_json::json!({"flowchart": {"htmlLabels": true}});
    // A highlighted span stays highlighted across its bold part.
    let svg = render(
        "flowchart TD\n  A[\"<span style='background: yellow'>a<b>b</b>c</span>\"]\n",
        config.clone(),
    );
    assert_eq!(svg.matches(r#"fill="yellow""#).count(), 3, "{svg}");
    // A span's title reaches its text.
    let svg = render("flowchart TD\n  A[\"<span title='tip'>x</span>\"]\n", config);
    assert!(svg.contains("<title>tip</title>"), "{svg}");
}

#[test]
fn superscripts_and_subscripts_shift_and_shrink() {
    let svg = render(
        "flowchart TD\n  A[\"H<sub>2</sub>O and x<sup>2</sup>\"]\n",
        serde_json::json!({"flowchart": {"htmlLabels": true}}),
    );
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let runs: Vec<(String, Option<&str>, Option<&str>)> = doc
        .descendants()
        .filter(|n| n.has_tag_name("tspan") && n.attribute("x").is_none())
        .map(|n| (n.text().unwrap_or("").to_owned(), n.attribute("dy"), n.attribute("font-size")))
        .collect();
    // The subscript goes down and the text after it back up; the
    // superscript goes up; both are smaller.
    assert_eq!(runs.len(), 3, "{svg}");
    let dy = |k: usize| runs[k].1.unwrap().parse::<f64>().unwrap();
    assert!(dy(0) > 0.0 && (dy(0) + dy(1)).abs() < 1e-6, "{runs:?}");
    assert!(dy(2) < 0.0, "{runs:?}");
    assert_eq!(runs[0].0, "2");
    assert!(runs[0].2.unwrap().ends_with("px"), "{runs:?}");
    // Nested scripts shrink and shift again from their parent's baseline.
    let svg = render(
        "flowchart TD\n  A[\"x<sup>a<sup>b</sup></sup>\"]\n  B[\"x<sup>a</sup>\"]\n",
        serde_json::json!({"flowchart": {"htmlLabels": true}}),
    );
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let runs: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("tspan") && n.attribute("dy").is_some())
        .collect();
    let num = |n: &roxmltree::Node, a: &str| n.attribute(a).unwrap().parse::<f64>().unwrap();
    assert_eq!(runs.len(), 3, "{svg}");
    assert!(num(&runs[1], "dy") < 0.0, "{svg}");
    assert!(runs[1].attribute("font-size").unwrap().starts_with("9.72"), "{svg}");
    // Superscripts raise the line box: the doubly raised label is taller.
    let heights: Vec<f64> = doc
        .descendants()
        .filter(|n| n.has_tag_name("rect") && n.attribute("class") == Some("basic label-container"))
        .map(|n| num(&n, "height"))
        .collect();
    assert!(heights[0] > heights[1], "{heights:?}");
    let deep = "<sup>".repeat(5) + "x" + &"</sup>".repeat(5);
    assert!(render_err(&format!("flowchart TD\n  A[\"{deep}\"]\n")).contains("nested deeper"));
}

#[test]
fn math_labels_are_positioned_glyphs_and_rules() {
    let svg = render(
        "flowchart LR\n  A[\"$$\\frac{u}{v}$$\"] --> B[\"$$\\sqrt{x^2}$$\"]\n",
        serde_json::json!({}),
    );
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let label = |id: &str| doc.descendants().find(|n| n.attribute("data-id") == Some(id)).unwrap();
    let num = |n: &roxmltree::Node, a: &str| n.attribute(a).unwrap().parse::<f64>().unwrap();
    // The fraction: numerator above the bar above the denominator, the
    // identifiers in the serif family's italic face.
    let a = label("flowchart-A-0");
    let texts: Vec<_> = a.descendants().filter(|n| n.has_tag_name("text")).collect();
    let rules: Vec<_> = a
        .descendants()
        .filter(|n| n.has_tag_name("rect") && n.attribute("fill") == Some("currentColor"))
        .collect();
    assert_eq!(texts.len(), 2, "{svg}");
    assert_eq!(rules.len(), 1, "{svg}");
    assert_eq!(texts[0].text(), Some("u"));
    assert_eq!(texts[0].attribute("font-family"), Some("\"Noto Serif\""));
    assert_eq!(texts[0].attribute("font-style"), Some("italic"));
    let bar = num(&rules[0], "y");
    assert!(num(&texts[0], "y") < bar && bar < num(&texts[1], "y"), "{svg}");
    // The root: a stretched radical sign and its overbar.
    let b = label("flowchart-B-1");
    assert!(b.descendants().any(|n| n.has_tag_name("text") && n.text() == Some("\u{221a}")), "{svg}");
    assert_eq!(
        b.descendants()
            .filter(|n| n.has_tag_name("rect") && n.attribute("fill") == Some("currentColor"))
            .count(),
        1,
        "{svg}"
    );
    // Glyphs no supplied font has draw as the missing glyph, with a warning;
    // the `fallback-fonts` feature's Noto Sans Math covers them (`∝`; Noto Sans Mono
    // has `∈`).
    let source = "flowchart LR\n  A[\"$$x \\propto A$$\"]\n";
    if cfg!(feature = "fallback-fonts") {
        let svg = render(source, serde_json::json!({}));
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let element = doc
            .descendants()
            .find(|n| n.has_tag_name("text") && n.text() == Some("\u{221d}"))
            .unwrap();
        assert_eq!(element.attribute("font-family"), Some("\"Noto Sans Math\""), "{svg}");
        // The identifiers stay in Noto Serif's italic face.
        let x = doc.descendants().find(|n| n.has_tag_name("text") && n.text() == Some("x")).unwrap();
        assert_eq!(x.attribute("font-family"), Some("\"Noto Serif\""));
    } else {
        let (svg, warnings) = crate::Options::default().render_with_warnings(source);
        assert!(svg.unwrap().contains("\u{221d}"));
        assert!(
            warnings
                .iter()
                .any(|w| w.kind == crate::WarningKind::MissingGlyph && w.message.contains("U+221D")),
            "{warnings:?}"
        );
    }
}

#[test]
fn math_mixed_with_text_is_one_centred_row() {
    let svg = render("flowchart LR\n  A[\"half $$\\frac{1}{2}$$ done\"]\n", serde_json::json!({}));
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let num = |n: &roxmltree::Node, a: &str| n.attribute(a).unwrap().parse::<f64>().unwrap();
    // The text items as one line, their space beside the formula kept (as in
    // Mermaid 13); the second placed after the formula.
    let spans: Vec<_> = doc.descendants().filter(|n| n.has_tag_name("tspan")).collect();
    assert_eq!(spans.len(), 2, "{svg}");
    assert_eq!(spans[0].text(), Some("half "));
    assert_eq!(spans[1].text(), Some(" done"));
    let glyph = |t: &str| doc.descendants().find(|n| n.has_tag_name("text") && n.text() == Some(t)).unwrap();
    let bar = doc
        .descendants()
        .find(|n| n.has_tag_name("rect") && n.attribute("fill") == Some("currentColor"))
        .unwrap();
    // The formula between the two runs, its bar (its middle) about the
    // text's middle, above the baseline.
    let (x0, x1) = (num(&spans[0], "x"), num(&spans[1], "x"));
    assert!(x0 < num(&glyph("1"), "x") && num(&glyph("1"), "x") < x1, "{svg}");
    let baseline = num(&spans[0], "y");
    let middle = num(&bar, "y");
    assert!(middle < baseline && baseline - middle < 14.0, "{svg}");
    // Each `$$…$$` pair is a formula of the row.
    let svg = render("flowchart LR\n  A[\"from $$a$$ to $$b$$\"]\n", serde_json::json!({}));
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let texts: Vec<_> = doc
        .descendants()
        .filter_map(|n| n.has_tag_name("tspan").then(|| n.text()).flatten())
        .collect();
    assert_eq!(texts, ["from ", " to "], "{svg}");
    let glyph = |t: &str| doc.descendants().find(|n| n.has_tag_name("text") && n.text() == Some(t)).unwrap();
    assert!(num(&glyph("a"), "x") < num(&glyph("b"), "x"), "{svg}");
    // Markup beside a formula is drawn.
    let svg = render("flowchart LR\n  A[\"<b>area</b> $$x^2$$\"]\n", serde_json::json!({}));
    assert!(svg.contains("font-weight=\"700\">area</tspan>") && !svg.contains("$$"), "{svg}");
}

#[test]
fn wrapped_labels_draw_their_kept_white_space() {
    // A wrapping label is `white-space: break-spaces` (jdi #280): the
    // doubled spaces are measured and drawn, a tab places the text after
    // it at its stop.
    let long = "aaa  bbb ccc ddd eee fff ggg hhh iii jjj kkk lll mmm nnn ooo ppp qqq rrr sss ttt uuu vvv";
    let svg = render(&format!("flowchart TD\n  A[\"{long}\"]\n"), serde_json::json!({}));
    assert!(svg.contains(">aaa  bbb "), "{svg}");
    let svg = render(&format!("flowchart TD\n  A[\"tab\taaa {long}\"]\n"), serde_json::json!({}));
    assert!(!svg.contains('\t'), "{svg}");
    assert!(svg.contains(">tab<tspan x=\""), "{svg}");
    // Short labels keep `nowrap`: collapsed.
    let svg = render("flowchart TD\n  A[\"a  b\"]\n", serde_json::json!({}));
    assert!(svg.contains(">a b</tspan>"), "{svg}");
}

/// `\\` in a flowchart formula is KaTeX's row break, in node and edge
/// labels alike (deliberate deviation, jdi #582): Mermaid's `createText`
/// collapses `\\` to `\` before KaTeX (`inputForKatex`), so there a
/// matrix is one row; its sequence diagrams keep `\\`, as zonks does
/// everywhere. A Mermaid-targeted `\\\\` is two breaks: an empty middle row.
#[test]
fn math_double_backslash_breaks_rows_in_flowchart_labels() {
    let rows = |tex: &str| {
        let svg = render(&format!("flowchart LR\n  A[\"$${tex}$$\"] -->|\"$${tex}$$\"| B\n"), serde_json::json!({}));
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let ys = |t: &str| -> Vec<f64> {
            doc.descendants()
                .filter(|n| n.has_tag_name("text") && n.text() == Some(t))
                .map(|n| n.attribute("y").unwrap().parse().unwrap())
                .collect()
        };
        let (a, b) = (ys("a"), ys("b"));
        assert_eq!((a.len(), b.len()), (2, 2), "node and edge label: {svg}");
        // The node's and the edge label's formula alike.
        assert!((a[0] - a[1]).abs() < 1e-9 && (b[0] - b[1]).abs() < 1e-9, "{svg}");
        b[0] - a[0]
    };
    let one_break = rows(r"\begin{matrix} a \\ b \end{matrix}");
    let two_breaks = rows(r"\begin{matrix} a \\\\ b \end{matrix}");
    assert!(one_break > 10.0, "two rows: {one_break}");
    assert!(two_breaks > one_break + 5.0, "an empty middle row: {two_breaks} vs {one_break}");
}

/// Mermaid 13's inline links: `_blank` with `rel` by default, another
/// allowed target as given, `tel:` and network paths refused, and only
/// relative links under `stricter`.
#[test]
fn label_links_follow_mermaid_13() {
    let svg = render(
        "flowchart TD\n  A[\"<a href='x.html' target='_self'>s</a> <a href='https://e.org' target='frame'>f</a>\"]\n",
        serde_json::json!({}),
    );
    assert!(svg.contains(r#"<a xlink:href="x.html" target="_self">"#), "{svg}");
    assert!(
        svg.contains(r#"<a xlink:href="https://e.org" target="_blank" rel="noopener noreferrer">"#),
        "{svg}"
    );
    let svg = render(
        "flowchart TD\n  A[\"<a href='tel:+1'>t</a> <a href='//evil.org'>e</a>\"]\n",
        serde_json::json!({}),
    );
    assert!(!svg.contains("<a "), "{svg}");
    let svg = render(
        "flowchart TD\n  A[\"<a href='https://e.org'>abs</a> <a href='docs/x.html'>rel</a>\"]\n",
        serde_json::json!({"securityLevel": "stricter"}),
    );
    assert!(!svg.contains("https://e.org") && svg.contains(r#"xlink:href="docs/x.html""#), "{svg}");
}

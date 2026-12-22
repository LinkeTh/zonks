//! Per-family edge cases.
use super::*;

/// The family stylesheet (`createUserStyles`) of `source` rendered as `id`
/// after `initialize(init)`: the v12 rules a painter's attributes are
/// checked against.
fn family_rules(init: &serde_json::Value, source: &str, id: &str) -> String {
    let mut state = crate::config::ConfigState::new();
    state.initialize(init).unwrap();
    let resolved = crate::config::Resolved::render(&state, source).unwrap();
    resolved.stylesheet_with(id, &[]).unwrap()
}

#[test]
fn usecase_renders_well_formed_xml_and_rejects_unrepresentable_input() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = session.render_svg("usecase-beta\nA(A)", "uc").unwrap();
    roxmltree::Document::parse(&svg).unwrap();
    // Characters XML cannot represent become U+FFFD.
    let svg = session.render_svg("usecase-beta\naccTitle: x\u{1}y\nA(A)", "uc").unwrap();
    assert!(svg.contains("x\u{fffd}y") && !svg.contains('\u{1}'), "{svg}");
    // So do controls in a label (jdi #133).
    let svg = session.render_svg("usecase-beta\nA(A\u{1}B)", "uc").unwrap();
    assert!(svg.contains(">A\u{fffd}B<"), "{svg}");
    // A lexer error is a parse error at its position.
    let e = session.render_svg("usecase-beta\n a \"b", "uc").unwrap_err();
    assert_eq!(e.category, ErrorCategory::Parse, "{e}");
    // The edge label's `div.labelBkg` has `padding: 0 2px`: the box is 4px
    // wider than the `<p>`, which starts 2px in.
    let svg = session
        .render_svg("usecase-beta\nactor U\nL(\"Login\")\nU -- \"uses\" --> L\n", "uc")
        .unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let rect = |class: &str| {
        let r = doc.descendants().find(|n| n.attribute("class") == Some(class)).unwrap();
        let num = |a: &str| r.attribute(a).unwrap().parse::<f64>().unwrap();
        (num("x"), num("width"))
    };
    let ((bx, bw), (px, pw)) = (rect("labelBkg"), rect("labelP"));
    assert!(bx == 0.0 && px == 2.0 && (bw - pw - 4.0).abs() < 1e-9, "{svg}");
    // Colliding DOM ids (`A`, `_A`) are written twice, and the first
    // element takes both annotations, as in Mermaid.
    let svg = session.render_svg("usecase-beta\nA(Alpha)\n_A(Other)", "uc").unwrap();
    assert_eq!(svg.matches("data-id=\"usecase-A\"").count(), 2, "{svg}");
    assert_eq!(svg.matches("data-usecase-id=").count(), 1, "{svg}");
    assert!(svg.contains("data-usecase-id=\"_A\""), "{svg}");
}

#[test]
fn usecase_annotations_follow_mermaid_edge_cases() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"fontFamily": "courier"})));
    let render = |s: &mut EngineSession, source: &str| s.render_svg(source, "uc").map_err(Box::new);
    // The folded stereotype wraps its own node's text only.
    let svg = render(&mut session, "usecase-beta\nA(Alpha) <<primary>>\nB(Beta)").unwrap();
    assert_eq!(svg.matches(">«primary»</tspan>").count(), 1, "{svg}");
    let at = svg.find(">«primary»</tspan>").unwrap();
    assert!(svg[at..].find(">Alpha</tspan>").unwrap() < svg[at..].find(">Beta</tspan>").unwrap());
    // Strict security trims the annotations (DOMPurify).
    let svg = render(&mut session, "usecase-beta\nA(\"Alpha \")").unwrap();
    assert!(svg.contains("aria-label=\"use case Alpha\""), "{svg}");
    // An empty icon is no icon (JavaScript truthiness).
    let svg = render(&mut session, "usecase-beta\nactor A @{ icon: \"\" }").unwrap();
    assert!(svg.contains("usecase-actor-normal"), "{svg}");
    // Unmeasured label styles are written but not measured.
    render(&mut session, "usecase-beta\nA(Hello world)\nstyle A font-style:italic").unwrap();
}

/// Sequence inputs the port does not reproduce fail explicitly; the
/// actor counter advances as Mermaid's header actors would.
#[test]
fn sequence_renderer_rejects_divergent_inputs() {
    let session = |config: Value| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s
    };
    let courier = json!({"fontFamily": "courier"});
    let mut s = session(courier.clone());
    // Settings of the wrong type fall back: `wrap` by its truthiness, a
    // font size or weight and a number by their defaults.
    for config in [
        json!({"fontFamily": "courier", "sequence": {"wrap": "true"}}),
        json!({"fontFamily": "courier", "sequence": {"actorFontSize": "big", "messageFontWeight": "heavy", "width": []}}),
        json!({"fontFamily": "courier", "sequence": {"textPlacement": "fo"}}),
    ] {
        let mut s = session(config);
        s.render_svg("sequenceDiagram\nA->>B: hi\nlinks A: {\"x\": \"https://e.com\"}\n", "a")
            .unwrap();
    }
    // A scalar actor link is its `String()` (Mermaid fails at `trim`), a
    // falsy one no link (Mermaid's `about:blank`).
    let svg = s
        .render_svg("sequenceDiagram\nA->>B: hi\nlinks A: {\"Dash\": 5, \"Off\": 0, \"No\": false}\n", "a")
        .unwrap();
    assert!(svg.contains("xlink:href=\"5\"") && svg.matches("<a").count() == 3, "{svg}");
    assert!(s.warnings().iter().any(|w| w.kind == crate::engine::WarningKind::NonTextValue));
    // Entity placeholders are decoded to their characters.
    let svg = s.render_svg("sequenceDiagram\nA->>B: #35; x\n", "a").unwrap();
    assert!(svg.contains("># x<") && !svg.contains('\u{fb02}'), "{svg}");
    // Lifeline ids count per render; a link that is no text is left out
    // with a warning (Mermaid 13 draws no menu; 12.4.1 failed).
    let mut s = session(json!({"fontFamily": "courier", "sequence": {"hideUnusedParticipants": true}}));
    s.render_svg("sequenceDiagram\nparticipant U\nA->>B: hi\nlinks A: {\"x\": [1]}\n", "a")
        .unwrap();
    assert!(s.warnings().iter().any(|w| w.message.contains("it is left out")));
    // Mermaid 13's output has no lifeline ids: each line has its
    // `data-id`, the participant's name.
    let svg = s.render_svg("sequenceDiagram\nA->>B: hi\n", "b").unwrap();
    assert!(
        !svg.contains(" id=\"b-actor") && svg.contains(r#"data-et="life-line" data-id="A""#),
        "{svg}"
    );
}

/// ZenUML is drawn by the sequence renderer: its annotators are the
/// sequence participant figures, its title the diagram title.
#[test]
fn zenuml_renders_as_a_sequence_diagram() {
    let mut s = EngineSession::new(crate::fonts::default());
    let source = "zenuml\n    title Annotators\n    @Actor Alice\n    @Database Bob\n    Alice->Bob: Hi Bob\n    Bob->Alice: Hi Alice\n";
    let svg = s.render_svg(source, "z").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    assert_eq!(doc.root_element().attribute("aria-roledescription"), Some("zenuml"));
    let types: Vec<_> = doc.descendants().filter_map(|n| n.attribute("data-type")).collect();
    assert!(types.contains(&"actor") && types.contains(&"database"), "{types:?}");
    assert!(doc.descendants().any(|n| n.text() == Some("Annotators")), "{svg}");
    assert!(doc.descendants().any(|n| n.text() == Some("Hi Bob")), "{svg}");
    // The sequence settings apply.
    s.initialize(Some(&json!({"sequence": {"mirrorActors": false}})));
    let unmirrored = s.render_svg(source, "z").unwrap();
    assert!(
        unmirrored.matches("actor-bottom").count() < svg.matches("actor-bottom").count(),
        "{unmirrored}"
    );
}

/// A front matter title is painted; notes over one and over two actors are
/// as wide as their text in the family it is drawn in (the root family the
/// dropped `;`-ended declaration inherits, not the probe's serif).
#[test]
fn sequence_titles_paint_and_notes_fit_their_text() {
    const LONG: &str = "register-client is session-exempt - no requireSession check";
    let source = format!("---\ntitle: Registration\n---\nsequenceDiagram\nA->>B: hi\nNote over A: {LONG}\nNote over A,B: {LONG}\n");
    let svg = EngineSession::new(crate::fonts::default()).render_svg(&source, "s").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    assert!(doc.descendants().any(|n| n.text() == Some("Registration")), "{svg}");
    let fonts = crate::fonts::default();
    // The default theme's root family.
    let root = "\"Recursive Variable\", arial, sans-serif";
    let (text, _, _) = crate::text::measure::calculate_text_dimensions(&fonts.book().unwrap(), LONG, root, 16.0, 400).unwrap();
    let notes: Vec<f64> = doc
        .descendants()
        .filter(|n| n.attribute("class") == Some("note"))
        .map(|n| n.attribute("width").unwrap().parse().unwrap())
        .collect();
    assert_eq!(notes.len(), 2, "{svg}");
    assert!(notes.iter().all(|&w| w >= text), "{notes:?} narrower than {text}");
}

/// A KaTeX actor's box follows `calculateMathMLDimensions`, which measures
/// in the page's `body` (16px), not at the diagram's font size.
#[test]
fn sequence_math_actor_height_is_measured_at_the_body_size() {
    let height = |size: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"themeVariables": {"fontSize": size}})));
        let svg = s.render_svg("sequenceDiagram\nparticipant A as $$\\sqrt{\\beta}$$\n", "a").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let rect = doc.descendants().find(|n| n.attribute("class") == Some("actor actor-top")).unwrap();
        rect.attribute("height").unwrap().parse::<f64>().unwrap()
    };
    assert_eq!(height("10px"), height("16px"));
}

#[test]
fn c4_settings_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").unwrap()
    };
    let base = "C4Context\nSystem(a, \"A\")\nSystem(b, \"B\")\nRel(a, b, \"Uses\")\n";
    // An empty border override adds no stroke (`borderColor ?? config`).
    let svg = render(
        json!({"fontFamily": "courier"}),
        &format!("{base}UpdateElementStyle(a, \"red\", \"white\", \"\")\n"),
    );
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let rect = doc.descendants().find(|n| n.attribute("class") == Some("basic label-container")).unwrap();
    assert_eq!(rect.attribute("fill"), Some("red"), "{svg}");
    assert_eq!(rect.attribute("style"), Some("rx: 12px; ry: 12px"), "{svg}");
    assert_eq!(rect.attribute("stroke"), None, "{svg}");
    // `setConf`: `c4.fontSize` replaces the message font size.
    let svg = render(json!({"fontFamily": "courier", "c4": {"fontSize": 30}}), base);
    assert!(svg.contains("font-size=\"30px\""), "{svg}");
    // `parseInt` reads hexadecimal offsets.
    let a = render(
        json!({"fontFamily": "courier"}),
        &format!("{base}UpdateRelStyle(a, b, $offsetX=\"0x10\")\n"),
    );
    let b = render(
        json!({"fontFamily": "courier"}),
        &format!("{base}UpdateRelStyle(a, b, $offsetX=\"16\")\n"),
    );
    assert_eq!(a, b);
}

/// `$key=value` in an alias or label slot, rendered as Mermaid 12.4.1 does
/// in Chromium.
#[test]
fn c4_pairs_in_alias_and_label_slots_follow_mermaid() {
    let render = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        s.render_svg(source, "a")
    };
    // Mermaid 13 (D452): a pair in an alias or label slot sets the field it
    // names and leaves the slot empty (Mermaid 12 stored the object there).
    let svg = render("C4Context\nPerson($sprite=\"x\", \"L\")\n").unwrap();
    assert!(svg.contains("data-id=\"\"") && !svg.contains("[object Object]"), "{svg}");
    assert_eq!(
        render("C4Context\nPerson(a, $descr=\"x\", \"D\")\n").unwrap(),
        render("C4Context\nPerson(a, \"\", \"D\")\n").unwrap()
    );
    // A pair in a relationship's label slot: an empty label, drawn.
    let rel = "Person(a, \"A\")\nPerson(b, \"B\")\nRel(a, b, $techn=\"t\")\n";
    let dynamic = render(&format!("C4Dynamic\n{rel}")).unwrap();
    assert!(dynamic.contains(">1: <") && dynamic.contains("[t]"), "{dynamic}");
    assert!(render(&format!("C4Context\n{rel}")).is_ok());
    // A boundary's `$label` in its label slot is its label (Mermaid 12 threw).
    let svg = render("C4Context\nBoundary(b, $label=\"Zone\") {\nPerson(p, \"P\")\n}\n").unwrap();
    assert!(svg.contains(">Zone<"), "{svg}");
}

/// `c4.textPlacement: "old"` draws relationship and boundary texts as one
/// `byText` line, centred in their box (a boundary's is the whole boundary).
#[test]
fn c4_old_text_placement_draws_by_text() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier", "c4": {"textPlacement": "old"}})));
    let svg = s
        .render_svg(
            "C4Context\nBoundary(b, \"Zone\") {\nPerson(a, \"A\")\nPerson(c, \"C\")\n}\nRel(a, c, \"Uses\", \"HTTP\")\n",
            "a",
        )
        .unwrap();
    for text in ["Zone", "Uses", "[HTTP]"] {
        assert!(svg.contains(&format!("text-anchor=\"middle\">{text}</text>")), "{text}: {svg}");
    }
    assert!(!svg.contains("alignment-baseline=\"mathematical\""), "{svg}");
}

/// Settings of the wrong type or out of range render with their defaults.
#[test]
fn mistyped_settings_fall_back_to_their_defaults() {
    let gantt = "gantt\n  dateFormat YYYY-MM-DD\n  tickInterval 1week\n  section S\n    T :2020-01-01, 20d\n";
    let flow = "flowchart TD\n  A(round) --> B\n";
    for (config, source) in [
        (
            json!({"c4": {"textPlacement": "fo", "messageFontWeight": [], "diagramMarginX": "x", "fontSize": "big"}}),
            "C4Context\nSystem(a, \"A\")\nSystem(b, \"B\")\nRel(a, b, \"Uses\")\n",
        ),
        (
            json!({"gantt": {"numberSectionStyles": 0, "weekday": "someday", "barHeight": "x", "axisFormat": 5}}),
            gantt,
        ),
        (json!({"architecture": {"padding": "x"}}), "architecture-beta\n  service a(db)[A]\n"),
        (json!({"kanban": {"sectionWidth": "wide"}}), "kanban\n  a[A]\n    b[B]\n"),
        (
            json!({"venn": {"width": "x", "useDebugLayout": true}}),
            "venn-beta\n  set A\n  set B\n  union A,B\n",
        ),
        (json!({"treemap": {"valueFormat": 5}}), "treemap-beta\n\"A\"\n  \"B\": 1\n"),
        (json!({"er": {"entityPadding": "x"}}), "erDiagram\nA {\n  int a\n}\n"),
        (json!({"class": {"padding": "x"}}), "classDiagram\nclass A\n"),
        (
            json!({"themeVariables": {"nodeShadow": "yes", "radius": "x", "useGradient": true, "gradientStart": []}}),
            flow,
        ),
        (json!({"fontSize": [], "fontWeight": "x"}), "classDiagram\nclass A {\n  +int a\n}\n"),
        (json!({"flowchart": {"curve": "wiggly"}}), flow),
        (json!({"timeline": {"leftMargin": "x", "padding": "x"}}), "timeline\n  2020 : a\n"),
        (json!({"block": {"padding": "x"}}), "block-beta\na b\n"),
        (json!({"pie": {"textPosition": "x", "donutHole": "x"}}), "pie\n  \"A\": 1\n"),
        (
            json!({"xyChart": {"width": "x", "xAxis": {"labelFontSize": []}}}),
            "xychart\n  bar [1, 2]\n",
        ),
        (json!({"treemap": {"padding": "x", "diagramPadding": "x"}}), "treemap-beta\n\"A\": 1\n"),
        (json!({"ishikawa": {"diagramPadding": "x"}}), "ishikawa-beta\n  Effect\n    Cause\n"),
        (
            json!({"usecase": {"diagramPadding": "x", "actorFontSize": "x"}, "flowchart": {"wrappingWidth": "x"}}),
            "usecase-beta\nA(A)\n",
        ),
        (json!({"agentflow": {"diagramPadding": "x"}}), "agentflow LR\n  a --> b\n"),
        (json!({"flowchart": {"titleTopMargin": "x"}}), "---\ntitle: T\n---\nflowchart TD\n  A\n"),
    ] {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "a").unwrap_or_else(|e| panic!("{config}: {e}"));
        assert!(!svg.contains("NaN") && !svg.contains("Infinity"), "{config}: {svg}");
    }
}

/// Unknown or invalid styles and markup are ignored: the input renders
/// without them.
#[test]
fn unknown_styles_and_markup_are_ignored() {
    for source in [
        "flowchart TD\n  A[\"<p style='margin-top:-5px;margin-bottom:2vh;line-height:200' lang='en'>x</p>\"]\n",
        "flowchart TD\n  A@{shape: bow-rect}\n  style A stroke-dasharray:0x5,stroke-width:2.50px\n",
        "flowchart TD\n  A[Hello]\n  style A font-weight:900,font-style:oblique,text-align:right,letter-spacing:4px\n",
        "flowchart TD\n  A -->|x| B\n  linkStyle 0 font-family:serif\n",
        "sequenceDiagram\nbox canvas Group\nparticipant A\nend\nA->>A: x\n",
        "sequenceDiagram\nbox rgb(1 2 3) Group\nparticipant A\nend\nA->>A: x\n",
        "stateDiagram-v2\n  state \"T\" as A: d\n  style A letter-spacing:4px\n",
    ] {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        let svg = s.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e}"));
        assert!(!svg.contains("NaN"), "{source}: {svg}");
    }
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    // A word that only starts like a colour function is title text.
    let svg = s
        .render_svg("sequenceDiagram\nbox rgbfoo Group\nparticipant A\nend\nA->>A: x\n", "a")
        .unwrap();
    assert!(!svg.contains("fill=\"rgbfoo\"") && svg.contains("rgbfoo Group"), "{svg}");
    // A written paragraph is text in Mermaid 13: its style sets nothing.
    s.render_svg("flowchart TD\n  A[\"<p style='margin-top:-5px'>x</p>\"]\n", "a").unwrap();
    assert!(s.warnings().iter().all(|w| w.kind != crate::engine::WarningKind::UnsupportedStyle));
}

/// Any CSS `font-weight` of a node label is measured with the face CSS
/// font matching picks (with Noto Sans' Regular and Bold: 1 to 500 the
/// Regular face, 600 to 1000 the Bold face; `bolder` and `lighter` from
/// the normal weight) and keeps its value in the drawn text.
#[test]
fn label_font_weights_measure_the_matched_face() {
    let render = |weight: &str| {
        let mut s = noto_sans();
        let source = format!("flowchart LR\n  A[\"Weighted label\"]:::w\n  classDef w font-weight:{weight}\n");
        let svg = s.render_svg(&source, "a").unwrap();
        assert!(s.warnings().is_empty(), "{weight}: {:?}", s.warnings());
        svg
    };
    // The centred line's start: half the node's minimum width less half
    // the measured text width.
    let start = |svg: &str| svg.split("<tspan x=\"").nth(1).and_then(|v| v.split('"').next()).map(str::to_owned);
    let (regular, bold) = (start(&render("400")), start(&render("700")));
    assert_ne!(regular, bold);
    for weight in ["1", "100", "200", "300", "450", "500", "normal", "lighter", "NORMAL"] {
        assert_eq!(start(&render(weight)), regular, "{weight}");
    }
    for weight in ["600", "650", "800", "900", "1000", "bold", "bolder"] {
        assert_eq!(start(&render(weight)), bold, "{weight}");
    }
    let svg = render("600");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let text = doc.descendants().find(|n| n.attribute("class") == Some("nodeLabel")).unwrap();
    assert_eq!(crate::tests::effective(text, "font-weight"), Some("600"), "{svg}");
}

/// Text with white space the browser collapses is measured collapsed: it
/// lays out as the text with single spaces.
#[test]
fn collapsible_white_space_lays_out_collapsed() {
    let render = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        let svg = s.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e}"));
        svg.split("viewBox=\"").nth(1).and_then(|v| v.split('"').next()).map(str::to_owned)
    };
    for (spaced, single) in [
        ("pie\n  \"A  B\": 1\n", "pie\n  \"A B\": 1\n"),
        ("timeline\n  2020 : a  b\n", "timeline\n  2020 : a b\n"),
        ("gitGraph\n  commit id: \"a  b\"\n", "gitGraph\n  commit id: \"a b\"\n"),
    ] {
        assert_eq!(render(spaced), render(single), "{spaced}");
    }
    render("treeView-beta\n a\tb\n");
}

/// KaTeX in sequence labels draws as formulas (`drawKatex`, `byKatex`):
/// actor descriptions, messages, notes and loop titles; text with markup
/// beside a formula stays raw.
#[test]
fn sequence_katex_draws_formulas() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = s
        .render_svg(
            "sequenceDiagram\nparticipant A as $$a$$\nA->>B: send $$x^2$$\nNote over A: $$\\frac{p}{q}$$\nloop $$z$$\nA->>A: w\nend\nNote over B: y\n",
            "a",
        )
        .unwrap();
    assert!(!svg.contains("$$"), "{svg}");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let glyph = |t: &str| {
        doc.descendants()
            .find(|n| n.has_tag_name("text") && n.text() == Some(t))
            .unwrap_or_else(|| panic!("{t}: {svg}"))
    };
    for t in ["a", "x", "2", "p", "q", "z"] {
        glyph(t);
    }
    // The text beside a formula (the loop title is `[$$z$$]`).
    assert!(svg.contains(">send <") && svg.contains(">[<tspan") && svg.contains(">]</tspan>"), "{svg}");
    // The note grows to the fraction: taller than the text note.
    let notes: Vec<f64> = doc
        .descendants()
        .filter(|n| n.has_tag_name("rect") && n.attribute("class") == Some("note"))
        .map(|n| n.attribute("height").unwrap().parse().unwrap())
        .collect();
    assert!(notes[0] > notes[1], "{notes:?}");
    // The message's formula sits above its line.
    let line_y: f64 = doc
        .descendants()
        .find(|n| n.has_tag_name("line") && n.attribute("class").is_some_and(|c| c.starts_with("messageLine")))
        .unwrap()
        .attribute("y1")
        .unwrap()
        .parse()
        .unwrap();
    let sup: f64 = glyph("2").attribute("y").unwrap().parse().unwrap();
    let g = glyph("2").ancestors().find(|n| n.attribute("transform").is_some()).unwrap();
    let dy: f64 = g
        .attribute("transform")
        .unwrap()
        .split([',', ')'])
        .nth(1)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(dy + sup < line_y, "{svg}");
    let raw = s.render_svg("sequenceDiagram\nA->>B: $$x$$<b>y</b>\n", "b").unwrap();
    assert!(raw.contains("$$x$$"), "{raw}");
    // Line breaks stack text and formula lines, the text left aligned.
    let svg = s.render_svg("sequenceDiagram\nA->>B: wide words<br/>$$x$$<BR>w\n", "c").unwrap();
    assert!(!svg.contains("$$") && svg.contains(">x</text>"), "{svg}");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let ys: Vec<f64> = ["wide", "words", "w"]
        .iter()
        .map(|t| {
            let span = doc.descendants().find(|n| n.has_tag_name("tspan") && n.text().map(str::trim) == Some(*t));
            let span = span.unwrap_or_else(|| panic!("{t}: {svg}"));
            assert_eq!(span.attribute("x"), Some("0"), "{svg}");
            span.attribute("y").unwrap().parse().unwrap()
        })
        .collect();
    assert!(ys[0] < ys[1] && ys[1] < ys[2], "{ys:?}");
}

/// `\overset`/`\underset` over an ordinary base leave an empty `<mi>` after Mermaid's sanitizing: the label
/// renders (the text beside the formula), the diagram does not fail.
#[test]
fn math_over_an_ordinary_base_renders() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    for source in [
        "flowchart TD\n  A[\"$$\\overset{a}{b}$$\"] --> B[\"$$x \\underset{a}{b} y$$\"]\n",
        "sequenceDiagram\nA->>B: $$\\overset{a}{b}$$\nA->>B: $$x \\underset{a}{b} y$$\n",
    ] {
        let svg = s.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e:#}"));
        let doc = roxmltree::Document::parse(&svg).unwrap();
        for t in ["x", "y"] {
            assert!(doc.descendants().any(|n| n.has_tag_name("text") && n.text() == Some(t)), "{t}: {svg}");
        }
    }
}

/// A front matter title of a family that draws none is ignored.
#[test]
fn front_matter_titles_are_ignored_where_not_drawn() {
    for body in [
        "block-beta\na b\n",
        "kanban\n  Todo\n    a[A]\n",
        "mindmap\n  root\n    a\n",
        "treeView-beta\n file\n",
    ] {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        let titled = s
            .render_svg(&format!("---\ntitle: T\n---\n{body}"), "a")
            .unwrap_or_else(|e| panic!("{body}: {e}"));
        assert_eq!(titled, s.render_svg(body, "a").unwrap(), "{body}");
    }
}

/// A numeric string is its number wherever a setting is numeric, and an
/// invalid theme font size is written as the size it is measured with.
#[test]
fn numeric_strings_and_invalid_sizes_are_read_alike() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").unwrap_or_else(|e| panic!("{config}: {e}"))
    };
    let radar = "radar-beta\naxis A, B, C\ncurve one{1, 2, 3}";
    assert_eq!(
        render(json!({"radar": {"width": "500"}}), radar),
        render(json!({"radar": {"width": 500}}), radar)
    );
    let pie = "pie\n  \"A\": 1\n";
    // The font sizes of the elements whose class has `class` as its first
    // word.
    let sizes = |svg: &str, class: &str| -> Vec<String> {
        let doc = roxmltree::Document::parse(svg).unwrap();
        doc.descendants()
            .filter(|n| n.attribute("class").and_then(|c| c.split(' ').next()) == Some(class))
            .map(|n| n.attribute("font-size").unwrap_or_default().to_owned())
            .collect()
    };
    let svg = render(json!({"themeVariables": {"pieLegendTextSize": "big", "pieTitleTextSize": "20"}}), pie);
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let legend = doc.descendants().find(|n| n.attribute("class") == Some("legend")).unwrap();
    let legend = legend.descendants().find(|n| n.has_tag_name("text")).unwrap();
    assert_eq!(legend.attribute("font-size"), Some("17px"), "{svg}");
    assert_eq!(sizes(&svg, "pieTitleText"), ["20px"], "{svg}");
    assert!(!svg.contains("big"), "{svg}");
    let git = "gitGraph\n  commit\n  branch b\n  commit tag: \"t\"\n";
    let svg = render(
        json!({"themeVariables": {"fontSize": "big", "commitLabelFontSize": "x", "tagLabelFontSize": "x"}}),
        git,
    );
    let doc = roxmltree::Document::parse(&svg).unwrap();
    assert_eq!(doc.root_element().attribute("font-size"), Some("16px"), "{svg}");
    assert_eq!(sizes(&svg, "tag-label"), ["10px"], "{svg}");
    let svg = render(
        json!({"themeVariables": {"treeView": {"labelFontSize": "0px"}}}),
        "treeView-beta\n file\n",
    );
    let labels = sizes(&svg, "treeView-node-label");
    assert!(!labels.is_empty() && labels.iter().all(|size| size == "16px"), "{svg}");
    // A unitless numeric actor font size is pixels.
    let seq = "sequenceDiagram\nA->>B: hi\nlinks A: {\"x\": \"https://e.com\"}\n";
    assert_eq!(
        render(json!({"sequence": {"actorFontSize": "16"}}), seq),
        render(json!({"sequence": {"actorFontSize": 16}}), seq)
    );
}

#[test]
fn graph_spacing_reads_numeric_strings_and_warns_on_others() {
    let render = |config: Value| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg("flowchart LR\n  A --> B\n  A --> C\n", "a").unwrap();
        (svg, s.warnings().iter().map(ToString::to_string).collect::<Vec<_>>())
    };
    let (number, none) = render(json!({"flowchart": {"nodeSpacing": 200, "rankSpacing": 200}}));
    assert!(none.is_empty(), "{none:?}");
    assert_eq!(
        render(json!({"flowchart": {"nodeSpacing": "200", "rankSpacing": "200"}})),
        (number.clone(), none)
    );
    let (bad, warnings) = render(json!({"flowchart": {"nodeSpacing": "abc"}}));
    assert_ne!(bad, number);
    assert_eq!(bad, render(json!({"flowchart": {"nodeSpacing": 10}})).0);
    assert_eq!(warnings, ["`nodeSpacing` is \"abc\", not a number; 10 is used [invalid-setting]"]);
    let (negative, warnings) = render(json!({"flowchart": {"rankSpacing": -5}}));
    assert_eq!(negative, render(json!({})).0);
    assert_eq!(warnings, ["`rankSpacing` is -5, below 0; 10 is used [out-of-range-setting]"]);
}

/// A spacing of 0, `null`, `false`, `""`, a numeric string "0" or a
/// negative number at any level of dagre's precedence (top level, the
/// family's own section, `flowchart`) counts as unset, as under Mermaid's
/// `||`, and ends on the family's zonks default, not Mermaid's literal 50
/// (jdi #329): it renders as the unset key does (flowchart 10; state and
/// class 50; agentflow 50; er 140/80). Only a negative value that the
/// precedence reaches warns.
#[test]
fn graph_spacing_zero_counts_as_unset_at_every_level() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "a").unwrap();
        (svg, s.warnings().iter().map(ToString::to_string).collect::<Vec<_>>())
    };
    let flowchart = "flowchart LR\n  A --> B\n  A --> C\n";
    let state = "stateDiagram-v2\n  A --> B\n  A --> C\n";
    let class = "classDiagram\n  A <|-- B\n  A <|-- C\n";
    let er = "erDiagram\n  A ||--o{ B : has\n  A ||--o{ C : has\n";
    let agentflow = "agentflow-beta LR\n  a --> b\n  a --> c\n";
    // Each case: the diagram, the levels to set (None: the top level), and
    // the family default the unset render uses.
    let cases: [(&str, &[Option<&str>], f64, f64); 5] = [
        (flowchart, &[None, Some("flowchart")], 10.0, 10.0),
        (state, &[None, Some("state"), Some("flowchart")], 50.0, 50.0),
        (class, &[None, Some("state"), Some("flowchart")], 50.0, 50.0),
        (agentflow, &[None, Some("agentflow"), Some("flowchart")], 50.0, 50.0),
        (er, &[None, Some("er"), Some("flowchart")], 140.0, 80.0),
    ];
    for (source, levels, node, rank) in cases {
        let (unset, none) = render(json!({}), source);
        assert!(none.is_empty(), "{none:?}");
        // The defaults are what an unset key renders with.
        let explicit = json!({"nodeSpacing": node, "rankSpacing": rank});
        assert_eq!(render(explicit, source).0, unset, "{source}");
        for level in levels {
            for value in [json!(0), json!(null), json!(false), json!(""), json!("0"), json!(-1)] {
                let mut config = json!({});
                let at = match level {
                    Some(section) => &mut config[section],
                    None => &mut config,
                };
                at["nodeSpacing"] = value.clone();
                at["rankSpacing"] = value.clone();
                let (svg, warnings) = render(config.clone(), source);
                assert_eq!(svg, unset, "{source} {config}");
                // `flowchart` is only reached where the family's own
                // setting is falsy, which its default never is.
                let reached = source == flowchart || *level != Some("flowchart");
                if value == json!(-1) && reached {
                    assert_eq!(
                        warnings,
                        [
                            format!("`nodeSpacing` is -1, below 0; {node} is used [out-of-range-setting]"),
                            format!("`rankSpacing` is -1, below 0; {rank} is used [out-of-range-setting]"),
                        ],
                        "{source} {config}"
                    );
                } else {
                    assert!(warnings.is_empty(), "{source} {config}: {warnings:?}");
                }
            }
        }
    }
}

#[test]
fn negative_c4_sizes_warn() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"c4": {"width": -100, "messageFontSize": -1}})));
    s.render_svg("C4Context\nPerson(a, \"A\")\nSystem(b, \"B\")\nRel(a, b, \"Uses\")\n", "a")
        .unwrap();
    let warnings: Vec<_> = s.warnings().iter().map(ToString::to_string).collect();
    assert_eq!(
        warnings,
        [
            "c4.messageFontSize `-1` is not a size; it is ignored and the setting below it or the default is used [invalid-setting]",
            "`c4.width` is -100, below 0; it is used as given, as in Mermaid [out-of-range-setting]",
        ]
    );
}

#[test]
fn xychart_edge_cases_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let courier = json!({"fontFamily": "courier"});
    for (config, source, reason) in [
        (courier.clone(), "xychart\n  x-axis [a, b]\n", "No Plot to render"),
        (
            json!({"fontFamily": "courier", "xyChart": {"width": 0}}),
            "xychart\n  bar [1, 2]\n",
            "without a positive size",
        ),
        (
            courier.clone(),
            &format!("xychart\n  y-axis 0.{0}1 --> 0.{0}2\n  line [1, 2]\n", "0".repeat(307)),
            "Invalid array length",
        ),
    ] {
        let e = render(config, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    // A numeric string is its number.
    render(
        json!({"fontFamily": "courier", "xyChart": {"legendFontSize": "14"}}),
        "xychart\n  line \"A\" [1, 2]\n",
    )
    .unwrap();
    // Any positive width renders (nothing scales the measurements).
    let wide = render(json!({"fontFamily": "courier", "xyChart": {"width": 3000}}), "xychart\n  bar [1, 2]\n").unwrap();
    assert!(wide.contains("max-width: 3000px"), "{}", &wide[..300]);
    // Many categories render in linear time.
    let categories: Vec<String> = (0..2000).map(|i| format!("c{i}")).collect();
    let values: Vec<String> = (0..2000).map(|i| (i % 7).to_string()).collect();
    let start = std::time::Instant::now();
    render(
        courier.clone(),
        &format!("xychart\n  x-axis [{}]\n  bar [{}]\n", categories.join(", "), values.join(", ")),
    )
    .unwrap();
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    // Extra values beyond the categories are dropped.
    let svg = render(courier, "xychart\n  x-axis [a]\n  bar [1, 2, 3]\n").unwrap();
    assert_eq!(svg.matches("<rect x=").count(), 1, "{svg}");
}

#[test]
fn ishikawa_edge_cases_fail_explicitly() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    // White space collapses as SVG text collapses it.
    let viewbox = |svg: String| svg.split("viewBox=\"").nth(1).and_then(|v| v.split('"').next()).map(str::to_owned);
    let spaced = render(json!({"fontFamily": "courier"}), "ishikawa-beta\n  Effect\n    A \t B\n").unwrap();
    let single = render(json!({"fontFamily": "courier"}), "ishikawa-beta\n  Effect\n    A B\n").unwrap();
    assert_eq!(viewbox(spaced), viewbox(single));
    // The header ignores case, as Mermaid's detector and lexer do.
    let upper = render(json!({"fontFamily": "courier"}), "ISHIKAWA-Beta\n  Effect\n    A B\n").unwrap();
    assert_eq!(
        viewbox(upper),
        viewbox(render(json!({"fontFamily": "courier"}), "ishikawa-beta\n  Effect\n    A B\n").unwrap())
    );
    // `ishikawa` without `-beta` renders too.
    assert!(render(json!({"fontFamily": "courier"}), "ishikawa\n  Effect\n").is_ok());
    // `wrapText` splits white-space runs: no line starts with a space.
    let svg = render(
        json!({"fontFamily": "courier"}),
        "ishikawa-beta\n  Effect\n    Cause\n      abcdefghijklmno  B\n",
    )
    .unwrap();
    assert!(svg.contains(">B</tspan>"), "{svg}");
    // `parseFontSize`: `parseInt` of a string.
    let a = render(json!({"fontFamily": "courier", "fontSize": "14.5px"}), "ishikawa\n  E\n    C\n").unwrap();
    let b = render(json!({"fontFamily": "courier", "fontSize": 14}), "ishikawa\n  E\n    C\n").unwrap();
    assert_eq!(a.split("<g class=\"ishikawa\"").nth(1), b.split("<g class=\"ishikawa\"").nth(1));
}

#[test]
fn pie_settings_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    // `parseFontSize("2.5px")` is 2: the outer circle's radius is 186.
    let svg = render(
        json!({"fontFamily": "courier", "themeVariables": {"pieOuterStrokeWidth": "2.5px"}}),
        "pie\n  \"A\": 1\n",
    )
    .unwrap();
    assert!(svg.contains("r=\"186\""), "{svg}");
    // Palette entries that are not strings and invalid colours leave the
    // slice and its swatch unfilled.
    for pie1 in [json!(123), json!("nocolour")] {
        let svg = render(json!({"fontFamily": "courier", "themeVariables": {"pie1": pie1}}), "pie\n  \"A\": 1\n").unwrap();
        assert!(!svg.contains("fill:123") && !svg.contains("fill:nocolour"), "{svg}");
    }
    // An unreadable legend size is the default 17px.
    render(
        json!({"fontFamily": "courier", "themeVariables": {"pieLegendTextSize": "big"}}),
        "pie\n  \"A\": 1\n",
    )
    .unwrap();
    // A no-break space has width: the legend is not empty.
    let nbsp = render(json!({"fontFamily": "courier"}), "pie\n  \"\u{a0}\": 1\n").unwrap();
    let plain = render(json!({"fontFamily": "courier"}), "pie\n  \"\": 1\n").unwrap();
    assert_ne!(nbsp.split("viewBox").nth(1), plain.split("viewBox").nth(1));
    // An empty pie: the legend takes its place without a text, as in
    // Mermaid 13.
    for position in ["right", "left"] {
        let svg = render(json!({"fontFamily": "courier", "pie": {"legendPosition": position}}), "pie\n").unwrap();
        assert!(svg.contains("viewBox=\"0 0 512 450\"") && !svg.contains("Infinity"), "{svg}");
    }
}

#[test]
fn timeline_edge_cases_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let courier = json!({"fontFamily": "courier"});
    // An event before any period (upstream's `currentTask.events` throws a
    // TypeError): a parse error.
    let e = render(courier.clone(), "timeline\n  : orphan\n").unwrap_err();
    assert!(e.contains("needs a time period"), "{e}");
    // A title wider than the drawing widens the viewBox to hold it.
    for dir in ["", " TD"] {
        let long = "A very very very long title for a tiny timeline";
        let wide = render(courier.clone(), &format!("timeline{dir}\n  title {long}\n  2020 : a\n")).unwrap();
        let short = render(courier.clone(), &format!("timeline{dir}\n  title T\n  2020 : a\n")).unwrap();
        let width = |svg: &str| -> f64 {
            let v = svg.split("viewBox=\"").nth(1).unwrap().split('"').next().unwrap();
            v.split(' ').nth(2).unwrap().parse().unwrap()
        };
        assert!(width(&wide) > width(&short) + 300.0, "{dir}: {wide}");
    }
    // A front matter title is drawn where the text has none, as in Mermaid 13.
    for (body, title) in [
        ("timeline\n  section S\n    2020 : a\n", "Q#35;1 &amp; Q2"),
        ("timeline TD\n  2020 : a\n", "Q#35;1 &amp; Q2"),
        ("timeline\n  title Own\n  2020 : a\n", "Own"),
    ] {
        let svg = render(courier.clone(), &format!("---\ntitle: 'Q#35;1 & Q2'\n---\n{body}")).unwrap();
        assert!(svg.contains(&format!(">{title}<")), "{body}: {svg}");
        assert_eq!(svg.contains("Q2"), title != "Own", "{body}: {svg}");
    }
    // `% 0` would yield `section-NaN`: 0 and unreadable limits are 12, an
    // unreadable font size the default.
    for config in [
        json!({"themeVariables": {"THEME_COLOR_LIMIT": 0}}),
        json!({"themeVariables": {"THEME_COLOR_LIMIT": "x"}}),
        json!({"fontSize": "big"}),
    ] {
        let svg = render(config, "timeline\n  2020 : a\n").unwrap();
        assert!(!svg.contains("NaN"), "{svg}");
    }
    // A numeric string coerces under `%`.
    render(
        json!({"fontFamily": "courier", "themeVariables": {"THEME_COLOR_LIMIT": "3"}}),
        "timeline\n  2020 : a\n",
    )
    .unwrap();
    // `disableMulticolor` is a truthiness check.
    let two = "timeline\n  2020 : a\n  2021 : b\n";
    let plain = render(courier.clone(), two).unwrap();
    let mono = render(json!({"fontFamily": "courier", "timeline": {"disableMulticolor": "yes"}}), two).unwrap();
    assert!(plain.contains("timeline-node section-0"), "{plain}");
    assert!(!mono.contains("timeline-node section-0"), "{mono}");
    // The vertical renderer has no gradient.
    let gradient = json!({"fontFamily": "courier", "look": "default",
        "themeVariables": {"useGradient": true}});
    let td = render(gradient.clone(), "timeline TD\n  2020 : a\n").unwrap();
    assert!(!td.contains("linearGradient"), "{td}");
    let lr = render(gradient, "timeline\n  2020 : a\n").unwrap();
    assert!(lr.contains("linearGradient"), "{lr}");
    // `useGradient` is a truthiness check.
    let truthy = json!({"fontFamily": "courier", "look": "default",
        "themeVariables": {"useGradient": 1}});
    let lr = render(truthy, "timeline\n  2020 : a\n").unwrap();
    assert!(lr.contains("linearGradient"), "{lr}");
}

#[test]
fn venn_edge_cases_follow_mermaid() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    let e = s.render_svg("venn-beta\n  set A\n  union A,B\n", "a").unwrap_err();
    assert!(format!("{e:?}").contains("unknown set identifier: B"), "{e:?}");
    // An indented `text` attaches to the current set.
    let svg = s.render_svg("venn-beta\n  set A\n    text note\n", "c").unwrap();
    assert!(svg.contains(">note</tspan>"), "{svg}");
    // Text nodes without sets: venn.js normalizes no circles and throws.
    let e = s.render_svg("venn-beta\n  text A note\n", "d").unwrap_err();
    assert!(format!("{e:?}").contains("reading 'bounds'"), "{e:?}");
    // Object.prototype member names as set identifiers: unlabelled, venn.js
    // labels them with the inherited function and `wrapText` throws;
    // `__proto__` fails however it is written.
    for (src, message) in [
        ("set constructor\n", "label.split is not a function"),
        ("set toString\n  set B\n", "label.split is not a function"),
        ("set __proto__[\"P\"]\n", "Object.prototype's accessor"),
        ("set A\n  set __proto__:0\n", "Object.prototype's accessor"),
    ] {
        let e = s.render_svg(&format!("venn-beta\n  {src}"), "e").unwrap_err();
        assert!(format!("{e:?}").contains(message), "{src}: {e:?}");
    }
    // Labelled or empty, they render as in Mermaid + Chromium: the circle
    // counts as inside every area (`setid in areaids`), so A's and B's
    // label centres are disjoint (0, -1000); its venn.js colour is the
    // inherited function, which CSSOM drops, so it takes the stylesheet's
    // text colour (its own declaration order no longer shows in the
    // written attributes).
    let svg = s
        .render_svg("venn-beta\n  set A\n  set constructor[\"C\"]\n  set B\n  union A,B\n", "e")
        .unwrap();
    let labels: Vec<&str> = svg.split("<text class=\"label\"").skip(1).collect();
    assert_eq!(labels.len(), 4, "{svg}");
    for i in [0, 2, 3] {
        assert!(labels[i].contains("x=\"0\" y=\"-1000\" fill=\""), "{i}: {svg}");
    }
    assert!(labels[1].contains("x=\"640\" y=\"225\" fill=\""), "{svg}");
    assert!(labels.iter().all(|l| l.contains("font-size=\"24px\"")), "{svg}");
    assert!(labels[1].contains(">C</tspan>"), "{svg}");
    // greedyLayout counts the inherited name as positioned before it is
    // (`element.set in positioned`): C is placed against it at 1e10, which
    // moves C's and T's label centres to Chromium's (205, 224), (322, 224).
    let svg = s
        .render_svg(
            "venn-beta\n  set A\n  set B\n  set C\n  set toString[\"T\"]\n  union A,B\n  union C,toString\n",
            "e",
        )
        .unwrap();
    let xy: Vec<&str> = svg
        .split("<text class=\"label\" text-anchor=\"middle\" dy=\".35em\" ")
        .skip(1)
        .map(|t| &t[..t.find(" fill").unwrap_or(0)])
        .collect();
    assert_eq!(
        xy,
        [
            "x=\"0\" y=\"-1000\"",
            "x=\"0\" y=\"-1000\"",
            "x=\"205\" y=\"224\"",
            "x=\"322\" y=\"224\"",
            "x=\"0\" y=\"-1000\"",
            "x=\"205\" y=\"224\""
        ],
        "{svg}"
    );
    let svg = s.render_svg("venn-beta\n  set A\n  set toString:0\n", "e").unwrap();
    assert!(svg.contains(">A</tspan>") && !svg.contains("toString"), "{svg}");
    // As style and text targets they only meet `Map`s, as other ids; a
    // union of them is unknown.
    let svg = s
        .render_svg(
            "venn-beta\n  set A\n  style constructor fill:red\n  text toString note\n  text A __proto__\n",
            "e",
        )
        .unwrap();
    assert!(svg.contains(">__proto__<") && !svg.contains("red"), "{svg}");
    let e = s.render_svg("venn-beta\n  set A\n  union A,constructor\n", "e").unwrap_err();
    assert!(format!("{e:?}").contains("unknown set identifier: constructor"), "{e:?}");
    // Functions other than calc(), min(), max(), clamp() and var(), and
    // what Chromium keeps unsimplified, are not emulated.
    for style in ["stroke-width:\"url(x)\"", "stroke-width:\"min(1px, 2em)\"", "fill-opacity:\"calc(pi)\""] {
        let e = s.render_svg(&format!("venn-beta\n  set A\n  style A {style}\n"), "f").unwrap_err();
        assert!(format!("{e:?}").contains("venn style"), "{style}: {e:?}");
    }
    // A repeated property takes the last value.
    let svg = s.render_svg("venn-beta\n  set A\n  style A fill:red,fill:blue\n", "g").unwrap();
    assert!(svg.contains("fill=\"blue\""), "{svg}");
    assert!(!svg.contains("fill=\"red\""), "{svg}");
    // A blank quoted label keeps the identifier.
    let svg = s.render_svg("venn-beta\n  set A[\"  \"]\n", "h").unwrap();
    assert!(svg.contains(">A</tspan>"), "{svg}");
    // Mermaid lays the sets out a second time with or without text
    // nodes, so the session's random numbers advance equally.
    let after = |first: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        s.render_svg(first, "x").unwrap();
        s.render_svg("venn-beta\n  set A\n  set B\n  set C\n  set D\n  union A,B\n  union C,D\n", "y")
            .unwrap()
    };
    let sets = "venn-beta\n  set P\n  set Q\n  set R\n  set S\n  union P,Q\n  union R,S\n";
    assert_eq!(after(sets), after(&format!("{sets}text P note\n")));
}

#[test]
fn venn_debug_layout_draws_the_text_grid() {
    let render = |debug: bool| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier", "venn": {"useDebugLayout": debug}})));
        s.render_svg("venn-beta\n  set A\n    text a\n    text b\n    text c\n", "a").unwrap()
    };
    let svg = render(true);
    assert_eq!(svg.matches("class=\"venn-text-debug-circle\"").count(), 1, "{svg}");
    assert_eq!(svg.matches("class=\"venn-text-debug-cell\"").count(), 3, "{svg}");
    assert!(svg.contains("stroke-dasharray=\"3 2\""), "{svg}");
    assert!(!render(false).contains("venn-text-debug"));
}

#[test]
fn venn_styles_follow_cssom() {
    // The circle path's style as Chromium's CSSOM serializes it, written as
    // the path's attributes; rejected values are dropped with a warning (no
    // injected declarations).
    let path_style = |style: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        let svg = s.render_svg(&format!("venn-beta\n  set A\n  style A {style}\n"), "a").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let path = doc.descendants().find(|n| n.has_tag_name("path")).expect("path");
        let attributes: Vec<(String, String)> = path
            .attributes()
            .filter(|a| a.name() != "d")
            .map(|a| (a.name().to_owned(), a.value().to_owned()))
            .collect();
        (attributes, s.warnings().len())
    };
    for (style, opacity, width, warnings) in [
        ("fill-opacity:0.50", "0.5", "2.5", 0),
        ("fill-opacity:\"1e2\"", "100", "2.5", 0),
        // Unquoted, the parser reads `1 e2`.
        ("fill-opacity:1e2", "0.25", "2.5", 1),
        ("fill-opacity:\"-0.000001\"", "-1e-06", "2.5", 0),
        ("fill-opacity:\"5%\"", "0.05", "2.5", 0),
        ("fill-opacity:\"1; fill:blue\"", "0.25", "2.5", 1),
        ("fill-opacity:\"\"", "", "2.5", 0),
        ("stroke-width:5px", "0.1", "", 1),
        ("stroke-width:\"-1\"", "0.1", "", 1),
        ("stroke-width:\"1; fill:blue\"", "0.1", "", 1),
        ("stroke-width:\"5PX\"", "0.1", "5px", 0),
        ("stroke-width:\"+1E2%\"", "0.1", "100%", 0),
        ("stroke-width:1234567", "0.1", "1.23457e+06", 0),
        ("stroke-width:INHERIT", "0.1", "inherit", 0),
        // Escapes, comments, newer units, math functions, var() (jdi #99).
        ("stroke-width:\"5\\70x\"", "0.1", "5px", 0),
        ("stroke-width:\"5/**/lh\"", "0.1", "", 1),
        ("stroke-width:\"/**/5lh\"", "0.1", "5lh", 0),
        ("stroke-width:\"calc(1in + 1em)\"", "0.1", "calc(1em + 96px)", 0),
        ("stroke-width:\"calc(1px+1em)\"", "0.1", "", 1),
        ("fill-opacity:\"calc(50% / 2)\"", "calc(25%)", "2.5", 0),
        ("fill-opacity:\"min(1, 0.5)\"", "calc(0.5)", "2.5", 0),
        // The SVG contract resolves `var()` to its fallback (no custom
        // properties are defined).
        ("stroke-width:\"var(--w, 2px)\"", "0.1", "2px", 0),
    ] {
        let (got, n) = path_style(style);
        for (expected, property) in [(opacity, "fill-opacity"), (width, "stroke-width")] {
            let value = got.iter().find(|(name, _)| name == property).map(|(_, v)| v.as_str());
            assert_eq!(value, Some(expected).filter(|e| !e.is_empty()), "{style}: {got:?}");
        }
        assert!(!got.iter().any(|(_, v)| v.contains("blue")), "{style}: {got:?}");
        assert_eq!(n, warnings, "{style}");
    }
}

#[test]
fn wardley_edge_cases_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let plain = json!({});
    for (config, source, reason) in [
        (
            plain.clone(),
            "wardley-beta\n  component A [150.5, 0.5]\n",
            "must be between 0-1 (decimal) or 0-100",
        ),
        (
            plain.clone(),
            "wardley-beta\n  pipeline P {\n    component C [0.5]\n  }\n",
            "must reference an existing component",
        ),
    ] {
        let e = render(config, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    // A setting of the wrong type is the default.
    render(json!({"wardley-beta": {"padding": "48"}}), "wardley-beta\n  component A [0.5, 0.5]\n").unwrap();
    // The theme's annotation fill reaches the annotations box.
    let source = "wardley-beta\n  annotation 1,[0.5, 0.5] \"Wide annotation text\"\n  annotations [0.1, 0.9]\n";
    let svg = render(json!({"themeVariables": {"wardley": {"annotationFill": "#123456"}}}), source).unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let rect = doc
        .descendants()
        .find(|n| n.attribute("class") == Some("wardley-annotations-box"))
        .and_then(|g| g.children().find(|n| n.has_tag_name("rect")))
        .unwrap();
    assert_eq!(rect.attribute("fill"), Some("#123456"), "{svg}");
    // The annotations box is measured with the theme's font family.
    let box_width = |family: &str| {
        let svg = render(json!({"fontFamily": family}), source).unwrap();
        let at = svg.find("class=\"wardley-annotations-box\"").unwrap();
        let w = &svg[at..][svg[at..].find("width=\"").unwrap() + 7..];
        w[..w.find('"').unwrap()].to_owned()
    };
    assert_ne!(box_width("courier"), box_width("serif"));
}

#[test]
fn cynefin_edge_cases_follow_mermaid() {
    let mut s = EngineSession::new(crate::fonts::default());
    // A numeric string is its number; other values of the wrong type are
    // the defaults.
    s.initialize(Some(
        &json!({"cynefin": {"width": "600", "height": []}, "themeVariables": {"cynefin": {"itemFontSize": "x"}}}),
    ));
    let svg = s.render_svg("cynefin-beta\n  complex\n", "a").unwrap();
    assert!(svg.contains("viewBox=\"0 0 680 680\""), "{svg}");
    // Self-loops are dropped, so no marker is drawn.
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = s.render_svg("cynefin-beta\n  complex\n  \"A\"\n  clear --> clear\n", "b").unwrap();
    assert!(!svg.contains("cynefin-arrow-b"), "{svg}");
    // Neo and Redux define no `cynefin` block: the default theme's values.
    for theme in ["neo", "redux-dark"] {
        s.initialize(Some(&json!({"theme": theme})));
        let svg = s.render_svg("cynefin-beta\n  complex\n", "c").unwrap();
        assert!(svg.contains("fill=\"#E8F5E9\""), "{theme}: {svg}");
    }
}

#[test]
fn quadrant_edge_cases_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let plain = json!({});
    for (config, source, reason) in [
        (
            plain.clone(),
            "quadrantChart\n  A: [0.5, 0.5] radius: big\n",
            "value for radius big is invalid",
        ),
        (
            plain.clone(),
            "quadrantChart\n  A: [0.5, 0.5] shape: x\n",
            "style named shape is not supported",
        ),
    ] {
        let e = render(config, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    // A setting of the wrong type is the default.
    render(json!({"quadrantChart": {"chartWidth": "500"}}), "quadrantChart\n  A: [0.5, 0.5]\n").unwrap();
    // Named references decode from the WHATWG table; `&#0;` (no XML
    // character) is written as U+FFFD, as HTML decodes it.
    for (title, want) in [("#copy;", ">\u{a9}</text>"), ("#0;", ">\u{fffd}</text>")] {
        let svg = render(plain.clone(), &format!("quadrantChart\n title {title}\n")).unwrap();
        assert!(svg.contains(want), "{title}: {svg}");
        roxmltree::Document::parse(&svg).unwrap();
    }
    // Points are drawn newest first (`[...points, ...this.data.points]`).
    let svg = render(plain, "quadrantChart\n  A: [0.1, 0.1]\n  B: [0.9, 0.9]\n").unwrap();
    assert!(svg.find(">B</text>") < svg.find(">A</text>"), "{svg}");
}

#[test]
fn sankey_edge_cases_follow_mermaid() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    let base = "sankey-beta\nA,B,1\n";
    // Element ids count per render; the referenced gradient's carries the
    // diagram's id.
    let first = s.render_svg(base, "a").unwrap();
    let second = s.render_svg(base, "b").unwrap();
    assert!(
        first.contains("data-id=\"node-1\"") && first.contains("id=\"a-linearGradient-3\""),
        "{first}"
    );
    assert!(
        second.contains("data-id=\"node-1\"") && second.contains("id=\"b-linearGradient-3\""),
        "{second}"
    );
    // Without any flow d3 draws NaN breadths; zonks draws zero-height nodes.
    let svg = s.render_svg("sankey-beta\nA,B,0\nB,C,0\n", "z").unwrap();
    assert!(
        svg.contains("data-id=\"node-3\"") && svg.contains("height=\"0\"") && !svg.contains("NaN"),
        "{svg}"
    );
    // A value that is no finite number of 0 or more counts as 0 (Mermaid 13, D394).
    let svg = s.render_svg("sankey-beta\nA,B,x\nB,C,1\n", "c").unwrap();
    assert!(svg.contains("data-id=\"node-3\"") && !svg.contains("NaN"), "{svg}");
    let warnings: Vec<_> = s.warnings().iter().map(|w| (w.kind, w.message.clone())).collect();
    assert_eq!(
        warnings,
        [(
            crate::engine::WarningKind::InvalidValue,
            "The value \"x\" of the link from \"A\" to \"B\" is not a number, so the link counts as 0.".to_owned()
        )]
    );
    s.render_svg("sankey-beta\nA,B,-1\nB,C,Infinity\nC,D,-Infinity\nD,E,2\n", "c").unwrap();
    assert_eq!(
        s.warnings()[0].message,
        "3 links have a value that is not a finite number of 0 or more (the first is the value \"-1\" of the link from \"A\" to \"B\"), so each counts as 0."
    );
    // Unknown or mistyped settings are the defaults.
    s.initialize(Some(
        &json!({"fontFamily": "courier", "sankey": {"nodeAlignment": "middle", "width": "x", "nodeColors": {"A": 1}}}),
    ));
    let svg = s.render_svg(base, "d").unwrap();
    assert!(svg.contains("viewBox=\"0 0 600 ") && !svg.contains("NaN"), "{svg}");
    s.initialize(Some(&json!({"fontFamily": "courier", "sankey": {"nodeWidth": -10}})));
    let svg = s.render_svg(base, "e").unwrap();
    assert!(svg.contains("width=\"10\""), "{svg}");
    assert_eq!(s.warnings().len(), 1, "{:?}", s.warnings());
}

#[test]
fn eventmodeling_edge_cases_fail_explicitly() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let courier = json!({"fontFamily": "courier"});
    let e = render(courier.clone(), "eventmodeling\ntf 01 ui A\ntf 01 evt B\n").unwrap_err();
    assert!(e.contains("Duplicate event modeling frame ID"), "{e}");
    // A setting of the wrong type is the default.
    render(
        json!({"fontFamily": "courier", "eventmodeling": {"padding": "8"}}),
        "eventmodeling\ntf 01 ui A\n",
    )
    .unwrap();
    // Long white space runs are checked once (linear).
    let long = format!(
        "eventmodeling\ntf 01 ui A\ntf 02 evt B [[D]]\ndata D\n{{\n  a{}b\n}}\n",
        "\n".repeat(20000)
    );
    let started = std::time::Instant::now();
    let _ = render(courier.clone(), &long);
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    // A line feed in measured SVG text collapses to a space.
    render(courier, "eventmodeling\ntf 01 ui A\ntf 02 evt B [[D]]\ndata D\n{\n  a: 1,\n  b: 2\n}\n").unwrap();
}

#[test]
fn journey_edge_cases_fail_explicitly() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let courier = json!({"fontFamily": "courier"});
    let task = "journey\n  section S\n    T: 3: Me\n";
    render(courier, task).unwrap();
    // Any other text placement draws tspans; mistyped settings are the defaults.
    let fallback = json!({"fontFamily": "courier", "journey": {"textPlacement": "old", "boxTextMargin": [], "titleFontSize": []}});
    render(fallback, "journey\n  title T\n  section S\n    T: 3: Me\n").unwrap();
}

/// An ER attribute with angle brackets and a formula draws its text content
/// (Mermaid sets the div's `textContent`), with a warning.
#[test]
fn er_angled_attribute_with_math_draws_its_text() {
    let mut s = EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("erDiagram\nA {\n  List~$$x$$~ name\n}\n", "a").unwrap();
    assert!(svg.contains(">List&lt;$$x$$&gt;<"), "{svg}");
    let warnings = s.warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].kind, crate::engine::WarningKind::UnsupportedMarkup);
}

/// A session on the bundled faces with `fontFamily` Noto Sans, as the
/// Chromium measurements of Mermaid 12.4.1 below (`tools/chromium-captures`).
fn noto_sans() -> EngineSession {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "Noto Sans"})));
    s
}

/// The attributes of each `<text>` whose content is `content`, as
/// `name="value"` pairs in document order, without the class and position.
fn text_attributes(svg: &str, content: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(svg).unwrap();
    doc.descendants()
        .filter(|n| n.has_tag_name("text") && n.text().unwrap_or_default() == content)
        .map(|n| {
            // In name order: the painters write them in their own order.
            let mut attributes: Vec<String> = n
                .attributes()
                .filter(|a| !matches!(a.name(), "class" | "x" | "y"))
                .map(|a| format!("{}=\"{}\"", a.name(), a.value()))
                .collect();
            attributes.sort();
            attributes.join(" ")
        })
        .collect()
}

/// An ER attribute comment with angle brackets in Noto Sans: the drawn
/// comment text and the SVG's width, which Mermaid 12.4.1 in Chromium
/// sizes by the div's `textContent` after `addText`'s undo.
fn er_angled_comment(comment: &str) -> (String, f64) {
    let mut s = noto_sans();
    let svg = s.render_svg(&format!("erDiagram\nA {{\n  int name \"{comment}\"\n}}\n"), "a").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let g = doc
        .descendants()
        .find(|n| n.attribute("class") == Some("label attribute-comment"))
        .unwrap();
    let text: String = g.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect();
    let view_box = doc.root_element().attribute("viewBox").unwrap();
    let width = view_box.split(' ').nth(2).unwrap().parse().unwrap();
    (text, width)
}

/// `<br>` in an angled ER label is dropped from the text content: one line
/// (Chromium: `<ab> c`, SVG width 188.672).
#[test]
fn er_angled_label_drops_br() {
    for comment in ["&lt;a<br>b&gt; c", "&lt;a<br/>b&gt; c"] {
        let (text, width) = er_angled_comment(comment);
        assert_eq!(text, "<ab> c");
        assert!((width - 188.672).abs() < 0.05, "{comment}: {width}");
    }
}

/// A newline in an angled ER label is markdown's `<br/>`, dropped (Chromium:
/// `<ab`, SVG width 170.313); a code span does not reach over it
/// (Mermaid 13).
#[test]
fn er_angled_label_drops_newline() {
    let (text, width) = er_angled_comment("&lt;a\nb");
    assert_eq!(text, "<ab");
    assert!((width - 170.313).abs() < 0.05, "{width}");
    let (text, _) = er_angled_comment("&lt;a `x\ny` b");
    assert_eq!(text, "<a `xy` b");
}

/// A written `\n` in an angled ER label breaks the line (Mermaid 13
/// breaks at it in every label; Mermaid 12 drew it as text).
#[test]
fn er_angled_label_breaks_at_a_written_backslash_n() {
    let (text, _) = er_angled_comment("&lt;a\\n  b");
    assert_eq!(text, "<a b");
}

/// An icon in an angled ER label is dropped from the text content, so it
/// needs no icon pack (Chromium: `<a  b`, SVG width 173.953); icon syntax
/// that only the text content spells stays text (`<fa:fa-user b`, 228.734).
#[test]
fn er_angled_label_drops_icons() {
    let (text, width) = er_angled_comment("&lt;a fa:fa-user b");
    assert_eq!(text, "<a b");
    assert!((width - 173.953).abs() < 0.05, "{width}");
    let (text, width) = er_angled_comment("&lt;fa#58;fa-user b");
    assert_eq!(text, "<fa:fa-user b");
    assert!((width - 228.734).abs() < 0.05, "{width}");
}

/// Entity placeholders (`#169;`, `#quot;`) in an angled ER label are their
/// characters (Chromium: `<a © b`, SVG width 189.234; `<a " b`, 183.297).
#[test]
fn er_angled_label_decodes_entity_placeholders() {
    let (text, width) = er_angled_comment("&lt;a #169; b");
    assert_eq!(text, "<a \u{a9} b");
    assert!((width - 189.234).abs() < 0.05, "{width}");
    let (text, width) = er_angled_comment("&lt;a #quot; b");
    assert_eq!(text, "<a \" b");
    assert!((width - 183.297).abs() < 0.05, "{width}");
}

/// A class `font-family` draws a treemap's labels in that family, and the
/// label is sized to fit with it.
#[test]
fn treemap_class_font_family_measures_the_label() {
    let render = |class: &str| {
        let source = format!("treemap-beta\n\"Section\"\n  \"a fairly long leaf name\": 10{class}\n  \"b\": 10\nclassDef cc font-family:courier\n");
        EngineSession::new(crate::fonts::default()).render_svg(&source, "a").unwrap()
    };
    let size = |svg: &str| {
        let label = &text_attributes(svg, "a fairly long leaf name")[0];
        let size = &label[label.find("font-size=\"").unwrap() + 11..];
        size[..size.find("px").unwrap()].to_owned()
    };
    let (plain, courier) = (render(""), render(":::cc"));
    assert!(
        text_attributes(&courier, "a fairly long leaf name")[0].contains("font-family=\"courier\""),
        "{courier}"
    );
    assert_ne!(size(&plain), size(&courier), "{plain}\n{courier}");
}

/// Class `font-weight`, `font-style` and `font-size` reach the labels'
/// inline styles and their fitting (Mermaid 12.4.1 in Chromium, Noto
/// Sans): bold fits a smaller size; `style("font-size", …)` replaces a
/// class's `!important` size in place with `parseInt`'s whole pixels.
#[test]
fn treemap_class_font_styles_measure_the_labels() {
    let render = |class: &str| {
        let source = format!("treemap-beta\n\"Section\"\n  \"a fairly long leaf name\": 10:::cc\n  \"b\": 30\nclassDef cc {class}\n");
        noto_sans().render_svg(&source, "a").unwrap()
    };
    for (class, label, value) in [
        (
            "color:red",
            "color=\"red\" dominant-baseline=\"middle\" fill=\"red\" font-size=\"21px\"",
            "color=\"red\" dominant-baseline=\"hanging\" fill=\"red\" font-size=\"13px\"",
        ),
        (
            "font-weight:bold",
            "dominant-baseline=\"middle\" fill=\"black\" font-size=\"20px\" font-weight=\"bold\"",
            "dominant-baseline=\"hanging\" fill=\"black\" font-size=\"12px\" font-weight=\"bold\"",
        ),
        (
            "font-style:italic",
            "dominant-baseline=\"middle\" fill=\"black\" font-size=\"22px\" font-style=\"italic\"",
            "dominant-baseline=\"hanging\" fill=\"black\" font-size=\"13px\" font-style=\"italic\"",
        ),
        // The fitted sizes (20px, 12px) replace the class's in the inline
        // style without `!important`, so the class's `!important` rule
        // wins the cascade, as in Chromium.
        (
            "font-weight:bold,font-style:italic,font-size:36.9px",
            "dominant-baseline=\"middle\" fill=\"black\" font-size=\"36.9px\" font-style=\"italic\" font-weight=\"bold\"",
            "dominant-baseline=\"hanging\" fill=\"black\" font-size=\"36.9px\" font-style=\"italic\" font-weight=\"bold\"",
        ),
    ] {
        let svg = render(class);
        let clip = "clip-path=\"url(#a-clip-a-1)\"";
        let label = format!("{clip} {label} text-anchor=\"middle\"");
        assert_eq!(text_attributes(&svg, "a fairly long leaf name"), [label], "{class}: {svg}");
        let value = format!("{clip} {value} text-anchor=\"middle\"");
        assert_eq!(text_attributes(&svg, "10"), [value], "{class}: {svg}");
    }
    // A section label's class size wins over its 12px: at 12px an ellipsis
    // fits the narrow section, at 30px nothing does.
    let section = |class: &str| {
        let source = format!("treemap-beta\n\"Section\"\n  \"x\": 50\n\"Second section with a long name\":::big\n  \"e\": 2\nclassDef big {class}\n");
        noto_sans().render_svg(&source, "a").unwrap()
    };
    let svg = section("color:black");
    let ellipsis = text_attributes(&svg, "...");
    assert!(ellipsis.len() == 1 && ellipsis[0].contains("fill=\"black\" font-size=\"12px\""), "{svg}");
    let svg = section("font-size:30px");
    assert!(!svg.contains(">...<"), "{svg}");
    assert!(
        text_attributes(&svg, "")
            .iter()
            .any(|t| t.contains("url(#a-clip-section-a-2)") && t.contains("font-size=\"30px\"")),
        "{svg}"
    );
}

/// A leaf label or value whose inline style `style("font-size", …)` or
/// `style("display", "none")` re-writes carries its colours as Chromium's
/// CSSOM serializes them (Mermaid 12.4.1 in Chromium, Noto Sans); an
/// untouched style keeps them as written.
#[test]
fn treemap_rewritten_label_styles_serialize_colours() {
    let render = |source: &str| noto_sans().render_svg(source, "a").unwrap();
    // The fill and size of the leaf labels and values with `content`.
    let paint = |svg: &str, content: &str| -> Vec<String> {
        let doc = roxmltree::Document::parse(svg).unwrap();
        doc.descendants()
            .filter(|n| matches!(n.attribute("class"), Some("treemapLabel" | "treemapValue")) && n.text() == Some(content))
            .map(|n| {
                let display = n.attribute("display").map(|d| format!(" display={d}")).unwrap_or_default();
                format!("{} {}{display}", n.attribute("fill").unwrap(), n.attribute("font-size").unwrap())
            })
            .collect()
    };
    let svg = render("treemap-beta\n\"S1\"\n  \"a\": 10\n\"S2\"\n  \"b\": 7\n\"S3\"\n  \"c\": 7\n");
    // The label keeps its 38px: setting the same size leaves the text alone.
    assert_eq!(paint(&svg, "a"), ["#ffffff 38px"], "{svg}");
    assert_eq!(paint(&svg, "10"), ["rgb(255, 255, 255) 23px"], "{svg}");
    assert!(paint(&svg, "7").contains(&"black 23px".to_owned()), "{svg}");
    // A class colour is re-written too, a hidden label's as well.
    let svg = render("treemap-beta\n\"S\"\n  \"long leaf name\": 1000:::cc\n  \"tiny\": 1:::cc\nclassDef cc color:#F008\n");
    assert_eq!(paint(&svg, "long leaf name"), ["#F008 38px"], "{svg}");
    assert_eq!(paint(&svg, "1,000"), ["rgba(255, 0, 0, 0.533) 23px"], "{svg}");
    assert_eq!(paint(&svg, "tiny"), ["rgba(255, 0, 0, 0.533) 38px display=none"], "{svg}");
    let svg = render("treemap-beta\n\"S\"\n  \"a\": 10:::cc\n  \"b\": 30\nclassDef cc color:Red,font-size:30px\n");
    assert_eq!(paint(&svg, "a"), ["red 30px"], "{svg}");
}

/// A class colour whose CSSOM re-serialization is not ported stays as
/// written in a re-written label style, with a warning, instead of failing.
#[test]
fn treemap_rewritten_label_styles_keep_unported_colours() {
    let mut s = noto_sans();
    let svg = s
        .render_svg(
            "treemap-beta\n\"S\"\n  \"long leaf name\": 1000:::cc\n  \"tiny\": 1:::cc\nclassDef cc color:oklch(0.5 0.1 120)\n",
            "a",
        )
        .unwrap();
    let colour = "color=\"oklch(0.5 0.1 120)\"";
    let fill = "fill=\"oklch(0.5 0.1 120)\"";
    assert!(
        text_attributes(&svg, "1,000")[0].contains(&format!("{colour} dominant-baseline=\"hanging\" {fill} font-size=\"23px\"")),
        "{svg}"
    );
    assert!(
        text_attributes(&svg, "tiny")[0].contains(&format!(
            "{colour} display=\"none\" dominant-baseline=\"middle\" {fill} font-size=\"38px\""
        )),
        "{svg}"
    );
    let warnings: Vec<_> = s.warnings().iter().map(ToString::to_string).collect();
    assert_eq!(
        warnings,
        ["fill: oklch(0.5 0.1 120) is kept as written where Chromium re-serializes the colour [unsupported-style]"]
    );
}

/// An empty class definition styles nothing, as in Mermaid (its one empty
/// style reaches the box as `: !important`).
#[test]
fn treemap_empty_class_definitions_are_no_ops() {
    let render = |source: &str| EngineSession::new(crate::fonts::default()).render_svg(source, "a").unwrap();
    let plain = render("treemap-beta\n\"S\"\n  \"a\": 10\n");
    let empty = render("treemap-beta\n\"S\"\n  \"a\": 10:::cc\nclassDef cc\n");
    assert_eq!(
        empty.replace("leaf0 cc\"", "leaf0\"").replace("style=\": !important\"", "style=\"\""),
        plain,
        "{empty}"
    );
}

/// `treemap.titleFontSize` in em, rem, % and pt resolves as Chromium
/// computes it: against the SVG's 16px and the page root's 16px.
#[test]
fn treemap_title_font_sizes_resolve_relative_units() {
    let render = |size: Value| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(
            &json!({"fontFamily": "Noto Sans", "themeVariables": {"treemap": {"titleFontSize": size}}}),
        ));
        let svg = s.render_svg("treemap-beta\ntitle Budget Title\n\"A\"\n  \"e\": 2\n", "a");
        svg.map(|svg| svg[svg.find("viewBox").unwrap()..].split('"').nth(1).unwrap().to_owned())
            .map_err(|e| format!("{e:?}"))
    };
    let px = |n: f64| render(json!(format!("{n}px"))).unwrap();
    assert_eq!(render(json!("2em")).unwrap(), px(32.0));
    assert_eq!(render(json!("1.5rem")).unwrap(), px(24.0));
    assert_eq!(render(json!("150%")).unwrap(), px(24.0));
    assert_eq!(render(json!("18pt")).unwrap(), px(24.0));
    assert_ne!(px(32.0), px(24.0));
    // Any other size is the default's.
    for unsupported in [json!("1vw"), json!("big"), json!("-1em"), json!("0px")] {
        assert_eq!(render(unsupported.clone()).unwrap(), px(14.0), "{unsupported}");
    }
    // A bare number is pixels, as everywhere in the theme.
    assert_eq!(render(json!("32")).unwrap(), px(32.0));
    assert_eq!(render(json!(32)).unwrap(), px(32.0));
}

#[test]
fn treemap_edge_cases_fail_explicitly() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let courier = json!({"fontFamily": "courier"});
    for (source, reason) in [
        (
            "treemap-beta\n\"A\": 1:::big\nclassDef big text-decoration:underline\n",
            "label styles other than color",
        ),
        ("treemap-beta\n\"A\": 1:::big\nclassDef big font-size:2em\n", "font sizes other than px"),
        (&format!("treemap-beta\n\"A\": 1{}\n", "0".repeat(307)), "finite range"),
        (
            "treemap-beta\n\"A\": 1\nclassDef treemapLeafGroup font-size:1000px\n",
            "renderer's classes",
        ),
        ("treemap-beta\n\"A\": 1:::hidden\nclassDef hidden display:none\n", "display styles"),
    ] {
        let e = render(courier.clone(), source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    // Section texts wider than their section count in the bounds as
    // `getBBox` counts them, the clip ignored: the ellipsis at 990 + 6
    // (Mermaid 12.4.1 with Noto Sans: `viewBox="2 27 1012.125 371"`).
    let svg = EngineSession::new(crate::fonts::default())
        .render_svg(
            "treemap-beta\n\"Big\"\n  \"x\": 100000\n\"Tiny Section With Long Name\"\n  \"y\": 1000\n",
            "a",
        )
        .unwrap();
    assert!(svg.contains(">...</text>") && svg.contains("viewBox=\"2 27 1012.1"), "{svg}");
    // A title moves the container down by 30px; accessibility statements
    // label the SVG; an empty treemap draws its root as one leaf.
    let svg = render(courier.clone(), "treemap-beta\ntitle Budget\naccTitle: T\naccDescr: D\n\"A\": 1\n").unwrap();
    assert!(svg.contains(">Budget</text><g transform=\"translate(0, 30)\""), "{svg}");
    assert!(
        svg.contains("aria-labelledby=\"a-title\"")
            && svg.contains("aria-describedby=\"a-desc\"")
            && svg.contains("<title id=\"a-title\">T</title><desc id=\"a-desc\">D</desc>"),
        "{svg}"
    );
    // A front matter title is drawn too; a `title` statement wins over it.
    let svg = render(courier.clone(), "---\ntitle: Front\n---\ntreemap-beta\n\"A\": 1\n").unwrap();
    assert!(svg.contains(">Front</text>"), "{svg}");
    let svg = render(courier.clone(), "---\ntitle: Front\n---\ntreemap-beta\ntitle Budget\n\"A\": 1\n").unwrap();
    assert!(svg.contains(">Budget</text>") && !svg.contains("Front"), "{svg}");
    let svg = render(courier.clone(), "treemap-beta\n").unwrap();
    assert!(svg.contains("viewBox=\"-8 -8 1016 416\""), "{svg}");
    assert!(svg.contains("class=\"treemapLeaf\" fill=\"transparent\""), "{svg}");
    // White space collapses as SVG text collapses it.
    let spaced = render(courier.clone(), "treemap-beta\n\"A  B\": 1\n").unwrap();
    let single = render(courier.clone(), "treemap-beta\n\"A B\": 1\n").unwrap();
    assert_eq!(spaced.replace("A  B", "A B"), single);
    // An invalid specifier falls back to `,`.
    let svg = render(
        json!({"fontFamily": "courier", "treemap": {"valueFormat": "%%"}}),
        "treemap-beta\n\"R\"\n  \"A\": 1500\n",
    )
    .unwrap();
    assert!(svg.contains(">1,500</text>"), "{svg}");
    // A dollar format d3 rejects falls back to `,` as well (Mermaid 13, D900).
    let svg = render(
        json!({"fontFamily": "courier", "treemap": {"valueFormat": "$%%"}}),
        "treemap-beta\n\"R\"\n  \"A\": 1500\n",
    )
    .unwrap();
    assert!(svg.contains(">1,500</text>"), "{svg}");
    // A dollar format passes its whole specifier to d3 (12.4.1 kept only the precision).
    for (format, value) in [("$,.2f", "$1,234.50"), ("$0,0", "$1,234.5"), ("$.1f", "$1234.5")] {
        let svg = render(
            json!({"fontFamily": "courier", "treemap": {"valueFormat": format}}),
            "treemap-beta\n\"R\"\n  \"A\": 1234.5\n",
        )
        .unwrap();
        assert!(svg.contains(&format!(">{value}</text>")), "{format}: {svg}");
    }
    // Space-padded values are measured collapsed.
    render(
        json!({"fontFamily": "courier", "treemap": {"valueFormat": "100d"}}),
        "treemap-beta\n\"A\": 1\n",
    )
    .unwrap();
    let e = render(
        json!({"fontFamily": "courier", "treemap": {"diagramPadding": 1e300}}),
        "treemap-beta\n\"A\": 1\n",
    )
    .unwrap_err();
    assert!(e.contains("diagramPadding"), "{e}");
}

#[test]
fn kanban_follows_mermaid() {
    let api = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let courier = json!({"fontFamily": "courier"});
    // `getSection`: a node above the section level.
    let e = api(courier.clone(), "kanban\n    a[A]\n  b[B]\n  c[C]\n").unwrap_err();
    assert!(e.contains("Items without section detected"), "{e}");
    // Shape names must be lowercase.
    let e = api(courier.clone(), "kanban\n  a[A]\n    b[B]@{ shape: Rect }\n").unwrap_err();
    assert!(e.contains("No such shape: Rect"), "{e}");
    // A falsy section width is the default.
    let zero = api(
        json!({"fontFamily": "courier", "kanban": {"sectionWidth": 0}}),
        "kanban\n  a[A]\n    b[B]\n",
    )
    .unwrap();
    assert!(zero.contains("width=\"200\""), "{zero}");
    // Priorities: unknown ones draw no bar (Mermaid 13, D375).
    let svg = api(courier.clone(), "kanban\n  a[A]\n    b[B]@{ priority: Urgent }\n").unwrap();
    assert!(!svg.contains("<line"), "{svg}");
    // Ticket links: `String.replace` expands `$` patterns of the ticket.
    for (ticket, href) in [("a$&b$`c$'d$1$", "https://x/a#TICKET#bhttps://x/c/zd$1$/z"), ("$$1$$", "https://x/$1$/z")] {
        let svg = api(
            json!({"fontFamily": "courier", "kanban": {"ticketBaseUrl": "https://x/#TICKET#/z"}}),
            &format!("kanban\n  a[A]\n    b[B]@{{ ticket: \"{ticket}\" }}\n"),
        )
        .unwrap();
        assert!(svg.contains(&format!("href=\"{href}\"")), "{svg}");
    }
    // The final DOMPurify pass drops a disallowed href.
    let svg = api(
        json!({"fontFamily": "courier", "kanban": {"ticketBaseUrl": "javascript:alert(1)//#TICKET#"}}),
        "kanban\n  a[A]\n    b[B]@{ ticket: MC-1 }\n",
    )
    .unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let link = doc.descendants().find(|n| n.attribute("class") == Some("kanban-ticket-link")).unwrap();
    assert!(link.attributes().all(|a| a.name() != "href"), "{svg}");
    assert!(!svg.contains("javascript"), "{svg}");
    // A lone `$$` (no KaTeX pair) is text in the label and the link.
    let svg = api(
        json!({"fontFamily": "courier", "kanban": {"ticketBaseUrl": "https://x/#TICKET#/z"}}),
        "kanban\n  a[A]\n    b[B]@{ ticket: \"a$$b\" }\n",
    )
    .unwrap();
    assert!(svg.contains("href=\"https://x/a$b/z\"") && svg.contains(">a$$b</tspan>"), "{svg}");
    // Shape data as js-yaml's `JSON_SCHEMA` reads it, then `toString()`
    // (Mermaid 12.4.1, probed): quoted scalars stay text, `0123` is 123,
    // a label may be a number and an array joins its items.
    let svg = api(
        courier.clone(),
        "kanban\n  a[A]\n    b[B]@{ ticket: 0123, assigned: \"true\", priority: \"123\" }\n    \
         c[C]@{ label: 42, ticket: \"2037\" }\n    d[D]@{ label: \"1st task\", assigned: [x, y] }\n",
    )
    .unwrap();
    for text in [
        ">123</tspan>",
        ">true</tspan>",
        ">42</tspan>",
        ">2037</tspan>",
        ">1st task</tspan>",
        ">x,y</tspan>",
    ] {
        assert!(svg.contains(text), "{text}: {svg}");
    }
    // Narrow sections (probed): at 20 the label width (-5) is an invalid
    // `max-width`, the title keeps its natural width; at 25 it is 0, so
    // `flowchart.wrappingWidth` wraps the title.
    for (width, item) in [(20, "width=\"5\" height=\"56\""), (25, "width=\"10\" height=\"80\"")] {
        let svg = api(
            json!({"fontFamily": "courier", "kanban": {"sectionWidth": width}}),
            "kanban\n  a[Todo]\n    b[Some longer task text]@{ ticket: MC-1 }\n",
        )
        .unwrap();
        assert!(svg.contains(item), "{width}: {svg}");
    }
    // Sections sharing an id are one section (Mermaid 13, D855), titled by
    // the later shape, with the item once.
    let svg = api(courier.clone(), "kanban\n  a[A]\n    b[B]@{ ticket: MC-1 }\n  a[A again]\n").unwrap();
    assert_eq!(svg.matches("class=\"cluster section-").count(), 1, "{svg}");
    assert_eq!(svg.matches(" height=\"56\" ").count(), 1, "{svg}");
    assert!(svg.contains(">A again</tspan>"), "{svg}");
    // The final DOMPurify pass trims classes and links and drops the
    // target.
    let strict = api(
        json!({"fontFamily": "courier", "kanban": {"ticketBaseUrl": "https://x/#TICKET#"}}),
        "kanban\n  a[A]\n    b[B]@{ ticket: 'MC-1 ' }\n",
    )
    .unwrap();
    assert!(strict.contains("class=\"node\" data-id="), "{strict}");
    let doc = roxmltree::Document::parse(&strict).unwrap();
    let link = doc.descendants().find(|n| n.attribute("class") == Some("kanban-ticket-link")).unwrap();
    let names: Vec<_> = link.attributes().map(|a| (a.name(), a.value())).collect();
    assert!(
        names.contains(&("href", "https://x/MC-1")) && !names.iter().any(|(n, _)| *n == "target"),
        "{strict}"
    );
    // `insertLabel` ignores `markdownAutoWrap: false`: the assignee
    // keeps ordinary spaces.
    let svg = api(
        json!({"fontFamily": "courier", "markdownAutoWrap": false}),
        "kanban\n  a[A]\n    b[B]@{ assigned: 'two words' }\n",
    )
    .unwrap();
    assert!(svg.contains(">two words</tspan>"), "{svg}");
    // Registered icon packs: a Font Awesome label's icon is drawn from the
    // pack named `fa`, its body rebuilt to the drawable shapes.
    let mut session = EngineSession::new(crate::fonts::default());
    let pack: RegisteredIconPack = serde_json::from_value(json!({
        "name":"fa", "data":{"prefix":"fa","width":24,"height":24,
        "icons":{"car":{"body":"<rect width=\"24\" height=\"24\"/>"}}}
    }))
    .unwrap();
    session.register_icon_pack(pack).unwrap();
    session.initialize(Some(&courier));
    let svg = session.render_svg("kanban\n  a[A]\n    b[fa:fa-car]\n", "a").unwrap();
    assert!(
        svg.contains("<rect width=\"24\" height=\"24\" fill=\"currentColor\" stroke=\"none\""),
        "{svg}"
    );
}

#[test]
fn block_edge_cases_render_as_mermaid_13() {
    let render = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    // Mermaid 13 caps spans at 1,000 (D445) and trims block-arrow
    // directions, so `(right )` draws as `(right)`.
    render("block-beta\na:9223372036854775807 b\n").unwrap();
    let trimmed = render("block-beta\na<[\"Hello\"]>(right ) b\na --> b\n").unwrap();
    assert_eq!(trimmed, render("block-beta\na<[\"Hello\"]>(right) b\na --> b\n").unwrap());
    // Label styles on blocks are not measured.
    for source in [
        "block-beta\na<[\"Hello\"]>(right)\nstyle a font-size:40px\n",
        "block-beta\na[\"Hello\"]\nstyle a color:red\n",
    ] {
        render(source).unwrap();
    }
    // A composite whose body holds no block is a box without extent; one
    // with no statement at all is an error in Mermaid 13 too.
    for body in ["columns 1", "classDef x fill:red", "space:0"] {
        let svg = render(&format!("block\n  block:a\n    {body}\n  end\n")).unwrap();
        assert!(svg.contains("viewBox=\"-5 -5 10 10\"") && svg.contains("data-id=\"a\""), "{body}: {svg}");
    }
    assert!(render("block\n  block:a\n  end\n").is_err());
}

#[test]
fn block_config_is_read_as_mermaid_13() {
    let render = |config: serde_json::Value| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg("block-beta\n  a --> b\n", "a").map_err(|e| format!("{e:?}"));
        (svg, s.warnings().to_vec())
    };
    let (basis, _) = render(json!({}));
    // `block.padding` below 0 lays out at 8, over 1,000 at 1,000 (D445).
    let (negative, warnings) = render(json!({"block": {"padding": -5}}));
    assert_eq!(negative.unwrap(), basis.unwrap());
    assert!(
        warnings.iter().any(|w| w.kind == crate::engine::WarningKind::OutOfRangeSetting),
        "{warnings:?}"
    );
    let (huge, warnings) = render(json!({"block": {"padding": 5000}}));
    let (cap, _) = render(json!({"block": {"padding": 1000}}));
    assert_eq!(huge.unwrap(), cap.unwrap());
    assert!(warnings.iter().any(|w| w.message.contains("over 1000")), "{warnings:?}");
}

#[test]
fn block_redeclarations_follow_mermaid_13() {
    let render = |source: &str| EngineSession::new(crate::fonts::default()).render_svg(source, "a").unwrap();
    // A reopened composite adds the second body (Mermaid 13, D442), so the
    // edge to `n` is drawn.
    let svg = render("block\n  block:g\n    a\n  end\n  block:g\n    n\n  end\n  a --> n\n  n\n");
    assert!(
        svg.contains("data-id=\"g\"") && svg.contains("data-id=\"a\"") && svg.contains("data-id=\"n\""),
        "{svg}"
    );
    assert!(svg.contains("data-id=\"a-1-a-n\""), "{svg}");
    // `class a, b foo` trims its ids: both drawn blocks get the class.
    let svg = render("block\n  a\n  b\n  class a, b foo\n  classDef foo fill:#f00\n  a --> b\n");
    assert!(svg.contains("class=\"node foo flowchart-label\" data-id=\"a\""), "{svg}");
    assert!(svg.contains("class=\"node foo flowchart-label\" data-id=\"b\""), "{svg}");
}

#[test]
fn block_default_class_fonts_follow_mermaid() {
    let render = |source: &str| EngineSession::new(crate::fonts::default()).render_svg(source, "a").unwrap();
    let height = |svg: &str| -> f64 {
        let rest = &svg[svg.find("data-id=\"a\"").unwrap()..];
        let rest = &rest[rest.find(" height=\"").unwrap() + 9..];
        rest[..rest.find('"').unwrap()].parse().unwrap()
    };
    // `classDef default` font styles measure the classless blocks' labels
    // (Mermaid's `.default span` rule), not the classed ones.
    let plain = render("block-beta\na b\nclassDef foo fill:#f00\nclass b foo\n");
    let styled = render("block-beta\na b\nclassDef foo fill:#f00\nclass b foo\nclassDef default font-size:24px\n");
    assert!(height(&styled) > height(&plain), "{styled}");
    let doc = roxmltree::Document::parse(&styled).unwrap();
    let sizes: Vec<_> = doc
        .descendants()
        .filter(|n| n.attribute("class") == Some("nodeLabel"))
        .map(|n| crate::tests::effective(n, "font-size").unwrap())
        .collect();
    assert_eq!(sizes, ["24px", "16px"], "{styled}");
}

#[test]
fn block_class_font_family_measures_the_label() {
    let render = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        s.render_svg(source, "a").unwrap()
    };
    let label_x = |svg: &str| -> f64 {
        let rest = &svg[svg.find("class=\"label\"").unwrap()..];
        let rest = &rest[rest.find("translate(").unwrap() + 10..];
        rest[..rest.find(',').unwrap()].parse().unwrap()
    };
    let plain = render("block-beta\na[\"hello world\"]\nclassDef c font-family:serif\n");
    let serif = render("block-beta\na[\"hello world\"]\nclassDef c font-family:serif\nclass a c\n");
    // The label is laid out and drawn with the class's family.
    let doc = roxmltree::Document::parse(&serif).unwrap();
    let text = doc.descendants().find(|n| n.attribute("class") == Some("nodeLabel")).unwrap();
    assert_eq!(crate::tests::effective(text, "font-family"), Some("serif"), "{serif}");
    assert!((label_x(&plain) - label_x(&serif)).abs() > 1.0, "{plain}\n{serif}");
}

#[test]
fn block_composite_and_arrow_styles_leave_their_labels() {
    let render = |source: &str| EngineSession::new(crate::fonts::default()).render_svg(source, "a").unwrap();
    // `style` font styles reach the outline only (Mermaid's `labelStyle`
    // keeps `color` and `text-align`); class rules still style the label.
    let svg = render(
        "block-beta\nblock:C[\"comp\"]\n  a\nend\nb<[\"arrow\"]>(right)\nstyle C font-weight:bold,font-size:30px\nstyle b font-weight:bold,font-size:30px\n",
    );
    // The font size and weight of each label.
    let labels = |svg: &str| -> Vec<(String, String)> {
        let doc = roxmltree::Document::parse(svg).unwrap();
        doc.descendants()
            .filter(|n| n.attribute("class") == Some("nodeLabel"))
            .map(|n| {
                (
                    crate::tests::effective(n, "font-size").unwrap().to_owned(),
                    crate::tests::effective(n, "font-weight").unwrap().to_owned(),
                )
            })
            .collect()
    };
    let plain = ("16px".to_owned(), "400".to_owned());
    assert_eq!(labels(&svg), [plain.clone(), plain.clone(), plain], "{svg}");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let outline = doc
        .descendants()
        .find(|n| n.attribute("class") == Some("basic cluster composite label-container"))
        .unwrap();
    assert_eq!(
        (outline.attribute("font-size"), outline.attribute("font-weight")),
        (Some("30px"), Some("bold"))
    );
    let svg = render("block-beta\nb<[\"arrow\"]>(right)\nclassDef big font-size:30px\nclass b big\n");
    assert_eq!(labels(&svg), [("30px".to_owned(), "400".to_owned())], "{svg}");
    // `composite` writes `node.style ?? null`: a block's (empty) style
    // (flowchart vertices write none: `tests::device_shapes_and_composites…`),
    // which the painter fills with the composite rules' paint.
    let svg = render("block-beta\nblock:C\n  a\nend\n");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let outline = doc
        .descendants()
        .find(|n| n.attribute("class") == Some("basic cluster composite label-container"))
        .unwrap();
    assert_eq!(
        (outline.attribute("fill"), outline.attribute("stroke"), outline.attribute("stroke-width")),
        (Some("rgba(255, 255, 222, 0.5)"), Some("#9370DB"), Some("1px")),
        "{svg}"
    );
    assert!(outline.attribute("style").is_some_and(|s| s.starts_with("box-shadow:")), "{svg}");
}

#[test]
fn block_double_circles_follow_mermaid() {
    let render = |source: &str| EngineSession::new(crate::fonts::default()).render_svg(source, "a").unwrap();
    let attr = |svg: &str, from: &str, name: &str| -> f64 {
        let rest = &svg[svg.find(from).unwrap()..];
        let rest = &rest[rest.find(&format!(" {name}=\"")).unwrap() + name.len() + 3..];
        rest[..rest.find('"').unwrap()].parse().unwrap()
    };
    // A double circle redrawn at its laid-out width: the inner radius is
    // half that width plus the label padding (16), the outer 12 more.
    let svg = render("block-beta\na(((\"dbl\")))\n");
    let outer = attr(&svg, "outer-circle", "r");
    let inner = attr(&svg, "inner-circle", "r");
    assert!((outer - inner - 12.0).abs() < 1e-9, "{svg}");
    let centre: f64 = {
        let rest = &svg[svg.find("data-id=\"a\"").unwrap()..];
        let rest = &rest[rest.find("translate(").unwrap() + 10..];
        rest[..rest.find(',').unwrap()].parse().unwrap()
    };
    // The first pass's outer radius is half the laid-out width.
    assert!((inner - (centre + 16.0)).abs() < 1e-9, "{svg}");
}

#[test]
fn git_graph_edge_cases_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let courier = json!({"fontFamily": "courier"});
    // Ids are text: a tag in one is drawn as written.
    let svg = render(courier.clone(), "gitGraph\n  commit id: \"<b>x=1</b>\"\n").unwrap();
    assert!(svg.contains(">&lt;b&gt;x=1&lt;/b&gt;<"), "{svg}");
    // Colour limits that `calcColorIndex` would divide by zero with are
    // 12; mistyped settings are the defaults.
    for (theme, limit) in [("redux", 0), ("redux-color", 1)] {
        let config = json!({"fontFamily": "courier", "theme": theme,
            "themeVariables": {"THEME_COLOR_LIMIT": limit, "noteFontWeight": "heavy", "fontSize": "big"},
            "gitGraph": {"showBranches": "yes", "mainBranchName": 5}});
        let svg = render(config, "gitGraph\n  commit\n  branch b\n  commit\n").unwrap();
        assert!(!svg.contains("NaN") && svg.contains(">main<"), "{svg}");
    }
    // Titles are measured with their white space collapsed.
    let spaced = render(courier.clone(), "---\ntitle: A  B\n---\ngitGraph\n  commit\n").unwrap();
    let single = render(courier.clone(), "---\ntitle: A B\n---\ngitGraph\n  commit\n").unwrap();
    let viewbox = |svg: &str| svg.split("viewBox=\"").nth(1).and_then(|v| v.split('"').next()).map(str::to_owned);
    assert_eq!(viewbox(&spaced), viewbox(&single));
    // An infinite branch order (`INT` beyond f64) sorts last, as in Mermaid.
    let order = "9".repeat(309);
    let svg = render(courier.clone(), &format!("gitGraph\n  commit\n  branch b order: {order}\n  commit\n")).unwrap();
    assert!(svg.contains("class=\"branch branch1\""), "{svg}");
    // Blank lines are linear in preprocessing and lexing.
    let blank = format!("gitGraph\n{}  commit\n", "\n".repeat(20_000));
    let start = std::time::Instant::now();
    render(courier, &blank).unwrap();
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// ER and requirement inputs whose Mermaid output depends on behavior
/// the ports do not reproduce fail explicitly; `stroke:none` drops the
/// requirement outline as roughjs does.
#[test]
fn er_and_requirement_edge_cases_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    // Icon labels in entities without a pack are shown as written.
    assert!(
        render(json!({"fontFamily": "courier"}), "erDiagram\nA[\"fa:fa-user X\"]\nB\n")
            .unwrap()
            .contains("fa:fa-user X")
    );
    render(json!({"fontFamily": "courier"}), "erDiagram\nA-background\nA\n").unwrap();
    // `addText`'s undo leaves the div's text content (markup dropped).
    let angled = "erDiagram\nA {\n  type~T~ name \"**&lt;T&gt;** &amp; x\"\n}\n";
    let svg = render(json!({"fontFamily": "courier", "handDrawnSeed": 1}), angled).unwrap();
    assert!(svg.contains(">&lt;T&gt; &amp; x</tspan>"), "{svg}");
    let svg = render(
        json!({"fontFamily": "courier", "theme": "redux-color", "handDrawnSeed": 1}),
        "requirementDiagram\nrequirement a {\nid: 1\n}\nstyle a stroke:none\n",
    )
    .unwrap();
    let outer = svg
        .split("class=\"basic label-container outer-path\"")
        .nth(1)
        .and_then(|s| s.split("</g>").next())
        .unwrap();
    assert_eq!(outer.matches("<path").count(), 1, "{outer}");
}

/// Mindmaps lay out on the tidy tree, never on zonks-flow (`layout:
/// cose-bilkent` on another family is an alias of zonks-flow);
/// non-numeric mindmap sizes are the defaults.
#[test]
fn mindmap_layouts_follow_mermaid() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier", "layout": "cose-bilkent"})));
    s.render_svg("erDiagram\nA\n", "a").unwrap();
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier", "layout": "zonks-flow"})));
    assert!(s.render_svg("mindmap\n  root\n", "a").is_err());
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier", "layout": "tidy-tree"})));
    s.render_svg("mindmap\n  root\n    a\n    b\n    c\n", "a").unwrap();
    for config in [
        json!({"fontFamily": "courier", "mindmap": {"padding": "25"}}),
        json!({"fontFamily": "courier", "mindmap": {"maxNodeWidth": "50"}}),
    ] {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg("mindmap\n  root\n", "a").unwrap();
    }
}

#[test]
fn agentflow_flow_containers_keep_their_exact_label_class() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"securityLevel": "loose"})));
    let svg = session
        .render_svg("agentflow-beta TB\n  flow f[\"F\"]\n    a[\"A\"]\n  end\n", "a")
        .unwrap();
    assert!(svg.contains("class=\"cluster-label\""), "{svg}");
    assert!(!svg.contains("class=\"cluster-label \""), "{svg}");
}

/// Mermaid 12.4: `agentflow` is the header keyword, `agentflow-beta` its
/// alias; after the header `agentflow` is an ordinary node id.
#[test]
fn agentflow_keyword_and_its_beta_alias_render_alike() {
    let mut s = EngineSession::new(crate::fonts::default());
    let body = "  agentflow[\"A\"] --> b[\"B\"]\n";
    let new = s.render_svg(&format!("agentflow LR\n{body}"), "a").unwrap();
    let beta = s.render_svg(&format!("agentflow-beta LR\n{body}"), "a").unwrap();
    assert_eq!(new, beta);
    assert!(new.contains("data-id=\"L_agentflow_b_0\""), "{new}");
    // A bare `agentflow` after the header is the keyword rule's `NODE_STRING`.
    let bare = s.render_svg("agentflow LR\n  agentflow --> b\n", "a").unwrap();
    assert!(bare.contains("data-id=\"L_agentflow_b_0\""), "{bare}");
    assert!(s.render_svg("agentflowx\n  a --> b\n", "a").is_err());
}

/// Mermaid 12.4: `node SPACE shapeData`, a space or tab (not a line break)
/// before `@{`, in flowcharts.
#[test]
fn flowchart_shape_data_may_follow_a_space() {
    let mut s = EngineSession::new(crate::fonts::default());
    let mut svg = |src: &str| s.render_svg(&format!("flowchart TB\n  {src}\n"), "a");
    for (spaced, tight) in [
        ("D @{ shape: circle }", "D@{ shape: circle }"),
        ("D\t@{ shape: circle }", "D@{ shape: circle }"),
        ("A --> B @{ shape: circle }", "A --> B@{ shape: circle }"),
        (
            "D @{ shape: rounded } & E @{ shape: circle }",
            "D@{ shape: rounded } & E@{ shape: circle }",
        ),
    ] {
        assert_eq!(svg(spaced).unwrap(), svg(tight).unwrap(), "{spaced}");
    }
    assert!(svg("D\n@{ shape: rounded }").is_err());
}

/// Mermaid 12.3: include and extend relationships are labelled `«include»`
/// and `«extend»`; their accessible names keep the bare type.
#[test]
fn usecase_include_and_extend_labels_carry_guillemets() {
    let mut s = EngineSession::new(crate::fonts::default());
    let svg = s
        .render_svg("usecase-beta\nCheckout ..> : include Browse\nCheckout ..> : extend Coupon\n", "a")
        .unwrap();
    for kind in ["include", "extend"] {
        assert!(svg.contains(&format!("«{kind}»")), "{svg}");
        assert!(svg.contains(&format!("aria-label=\"{kind} from Checkout")), "{svg}");
    }
}
#[test]
fn architecture_edge_cases_follow_mermaid() {
    let render = |config: Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    let c = json!({"fontFamily": "courier"});
    // marked's GFM autolinks are link tokens, which `markdownToLines` drops.
    let svg = render(c.clone(), "architecture-beta\nservice db(database)[see https://example.com now]\n").unwrap();
    assert!(
        svg.contains(">see</tspan>") && svg.contains("> now</tspan>") && !svg.contains("example"),
        "{svg}"
    );
    for (config, source, reason) in [
        (
            c.clone(),
            "architecture-beta\n  service a(server)[A]\n  service a(disk)[B]\n",
            "already in use by another node",
        ),
        (
            c.clone(),
            "architecture-beta\n  service a(server)[A] in nowhere\n",
            "parent does not exist",
        ),
        (
            c.clone(),
            "architecture-beta\n  service a(server)[A]\n  service b(server)[B] in a\n",
            "parent is not a group",
        ),
        (
            c.clone(),
            "architecture-beta\n  group g\n  service a(server)[A]\n  a:R -- L:g\n",
            "is a group. Add {group} to a service inside it instead.",
        ),
        (
            c.clone(),
            "architecture-beta\n  group g\n  service a[A] in g\n  service b[B] in g\n  a{group}:R -- L:b\n",
            "does not pass through two groups",
        ),
        (
            c.clone(),
            "architecture-beta\n  group g\n  service a[A]\n  service b[B]\n  align row a g\n",
            "not a service or junction",
        ),
    ] {
        let e = render(config, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
}

#[test]
fn architecture_conflicting_alignments_are_left_out_with_a_warning() {
    let render = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        let svg = s.render_svg(source, "a").map_err(|e| format!("{e:?}"))?;
        Ok::<_, String>((svg, s.warnings().iter().map(ToString::to_string).collect::<Vec<_>>()))
    };
    let services = "architecture-beta\n  service a(server)[A]\n  service b(server)[B]\n  service c(server)[C]\n";
    let groups = "architecture-beta\n  group g\n  service a(server)[A]\n  service x(server)[X] in g\n  service y(server)[Y] in g\n";
    let warning = |statement: &str, line: usize| {
        format!(
            "`{statement}` conflicts with the earlier alignments, the groups or the edge sides; the layout leaves it out (line {line}, column 3) [conflicting-constraint]"
        )
    };
    for (source, kept, dropped) in [
        // A row and a column through the same two services: the later one goes.
        (
            format!("{services}  a:R -- L:b\n  align row a b\n  align column a b\n"),
            format!("{services}  a:R -- L:b\n  align row a b\n"),
            vec![warning("align column a b", 7)],
        ),
        // Only the conflicting statement goes; a later compatible one stays.
        (
            format!("{services}  align row a b c\n  align column a c\n  align column b c\n"),
            format!("{services}  align row a b c\n"),
            vec![warning("align column a c", 6), warning("align column b c", 7)],
        ),
        (
            format!("{services}  align column a b\n  align row b c\n  align row a c\n  align column a b c\n"),
            format!("{services}  align column a b\n  align row b c\n"),
            vec![warning("align row a c", 7), warning("align column a b c", 8)],
        ),
        // A service outside a group cannot sit between two of its members.
        (
            format!("{groups}  align row x a y\n  align column x y\n"),
            format!("{groups}  align column x y\n"),
            vec![warning("align row x a y", 6)],
        ),
    ] {
        let (svg, warnings) = render(&source).unwrap();
        assert_eq!(warnings, dropped, "{source}");
        // The layout is the one without the statements left out.
        let (expected, none) = render(&kept).unwrap();
        assert!(none.is_empty(), "{kept}: {none:?}");
        assert_eq!(svg, expected, "{source}");
    }
    // The position is the source's, front matter and comments included.
    let (_, warnings) = render(&format!("---\ntitle: T\n---\n%% c\n{services}  align row a b\n  align column a b\n")).unwrap();
    assert_eq!(warnings, [warning("align column a b", 10)]);
    // A diagram whose alignments all hold renders without warnings.
    let (_, warnings) = render(&format!("{services}  align row a b\n  align column b c\n")).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn gantt_edge_cases_follow_mermaid() {
    let session = || {
        let mut s = EngineSession::new(crate::fonts::default());
        s.set_clock(Some(1_767_225_600_000)).unwrap();
        s.set_width(Some(1424.0)).unwrap();
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        s
    };
    // (Each in a new session: `taskDb` persists across renders.)
    let err = |source: &str| format!("{:?}", session().render_svg(source, "g").unwrap_err());
    // The `topAxis` statement draws the top axis (Mermaid 13, D273): two
    // axis groups, as `gantt.topAxis` gives.
    let axes = |source: &str| session().render_svg(source, "g").unwrap().matches("class=\"grid\"").count();
    let plain = axes("gantt\n  A :a, 2024-01-01, 1d\n");
    assert_eq!(axes("gantt\n  topAxis\n  A :a, 2024-01-01, 1d\n"), plain + 1);
    // Tasks waiting for each other keep their row without a bar, with a
    // warning (Mermaid 13, #4424).
    let mut s = session();
    let svg = s
        .render_svg("gantt\n  A :a, after b, 1d\n  B :b, after a, 1d\n  C :c, 2024-01-01, 1d\n", "g")
        .unwrap();
    assert_eq!(svg.matches("<rect data-id=\"").count(), 1, "{svg}");
    assert!(
        s.warnings()
            .iter()
            .any(|w| w.kind == crate::engine::WarningKind::ConflictingConstraint && w.to_string().contains("\"a\", \"b\""))
    );
    // Four data fields: no start; a first task after nothing.
    assert!(err("gantt\n  A :a, b, 2024-01-01, 1d\n").contains("reading 'type'"));
    assert!(err("gantt\n  A : 1d\n").contains("reading 'endTime'"));
    // Only tags: `data[0]` is undefined.
    assert!(err("gantt\n  A :done\n").contains("reading 'match'"));
    // An invalid date for every parser.
    assert!(err("gantt\n  A :a, 2024-99-99, 1d\n").contains("Invalid date:2024-99-99"));
    // Dates outside `dateFormat` go to `new Date`, which rejects ordinals.
    assert!(err("gantt\n  A :a, Jan 5th 2024, 1d\n").contains("Invalid date:Jan 5th 2024"));
    // Task ids belong to their chart: a later render does not resolve
    // `after x` to an earlier chart's task (Mermaid's `taskDb` would).
    let mut s = session();
    s.render_svg("gantt\n  dateFormat YYYY-MM-DD\n  A :a, 2024-01-01, 1d\n  X :x, 2024-01-02, 3d\n", "a")
        .unwrap();
    let svg = s
        .render_svg(
            "gantt\n  dateFormat YYYY-MM-DD\n  P :p, 2024-01-01, 10d\n  Q :q, 2024-01-05, 1d\n  R :r, after x, 1d\n",
            "b",
        )
        .unwrap();
    let fresh = session()
        .render_svg(
            "gantt\n  dateFormat YYYY-MM-DD\n  P :p, 2024-01-01, 10d\n  Q :q, 2024-01-05, 1d\n  R :r, after x, 1d\n",
            "b",
        )
        .unwrap();
    assert_eq!(svg, fresh);
    // Clicks add the `clickable` class (callbacks bind events only).
    let svg = session()
        .render_svg(
            "gantt\n  dateFormat YYYY-MM-DD\n  A :a, 2024-01-01, 1d\n  click a href \"https://example.com\"\n",
            "c",
        )
        .unwrap();
    assert!(svg.contains("class=\"task task0 clickable\""), "{svg}");
    // Section names key plain objects upstream: the compact mode throws on
    // an `Object.prototype` member; otherwise `__proto__` gets no label and
    // repeats in `categories` (shifting the later sections' styles).
    assert!(err("---\ndisplayMode: compact\n---\ngantt\n  section constructor\n  A :a, 2024-01-01, 1d\n").contains("not a function"));
    let svg = session()
        .render_svg(
            "gantt\n  section constructor\n  A :a, 2024-01-01, 1d\n  section __proto__\n  B :b, 2024-01-01, 1d\n  C :c, 2024-01-01, 1d\n  section D\n  D :d, 2024-01-01, 1d\n",
            "p",
        )
        .unwrap();
    assert!(svg.contains(">constructor</tspan>") && !svg.contains(">__proto__</tspan>"), "{svg}");
    // `categories` is [constructor, __proto__, __proto__, D].
    assert!(
        svg.contains("class=\"task task2\"") && svg.contains("class=\"sectionTitle sectionTitle3\""),
        "{svg}"
    );
    // A string `sectionFontSize` is the attribute as given.
    let mut s = session();
    s.initialize(Some(&json!({"fontFamily": "courier", "gantt": {"sectionFontSize": "24px"}})));
    let svg = s.render_svg("gantt\n  section S\n  A :a, 2024-01-01, 1d\n", "f").unwrap();
    assert!(svg.contains("font-size=\"24px\" class=\"sectionTitle"), "{svg}");
    assert!(err("gantt\n  A :a, 2024_01_01, 1d\n").contains("Invalid date:2024_01_01"));
    // `useWidth` sets the chart's width over the session's.
    let mut s = session();
    s.initialize(Some(&json!({"fontFamily": "courier", "gantt": {"useWidth": 900}})));
    let svg = s.render_svg("gantt\n  A :a, 2024-01-01, 1d\n", "w").unwrap();
    assert!(svg.contains("viewBox=\"0 0 900 "), "{svg}");
}
#[test]
fn packet_rejects_invalid_fields_and_preserves_session_metadata() {
    let mut session = EngineSession::new(crate::fonts::default());
    for source in [
        "packet\n+0: 'bad'",
        "packet\n1: 'gap'",
        "packet\n0-2: 'a'\n2-4: 'overlap'",
        "packet\n0: unquoted",
    ] {
        assert!(session.outcome(source, "probe").error.is_some(), "{source}");
    }
    session.initialize(None);
    let titled = session.outcome("---\ntitle: First\n---\npacket\n0: 'a'", "probe");
    assert!(titled.error.is_none());
    let plain = session.outcome("packet", "probe");
    assert!(plain.error.is_none());
    assert!(!plain.svg.unwrap().contains("First"));
    let a11y = session.outcome("packet\naccTitle: Bits\n0: 'a'", "probe");
    assert!(a11y.svg.unwrap().contains("<title id=\"probe-title\">Bits</title>"));
    // Info parses titles and ignores them, as Mermaid does.
    assert!(session.outcome("---\ntitle: Keep visible\n---\ninfo", "probe").error.is_none());
}
/// Labels with markup, entity or escape characters, an invalid config and
/// rows past the cap draw (Mermaid 13, D342/D343); zonks rejected them.
#[test]
fn packet_draws_what_mermaid_13_draws() {
    use crate::engine::WarningKind;
    let mut session = EngineSession::new(crate::fonts::default());
    let svg = session
        .render_svg("packet\ntitle a < b #35;\n0-15: '<b>rich</b> & #lt; \\ #35;'\n16-31: 'x'", "p")
        .unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    // The tag draws bold; `\ ` is an escaped blank in the label string.
    let bold = doc.descendants().find(|n| n.attribute("font-weight") == Some("700")).expect("a bold run");
    assert_eq!(bold.text().map(str::trim), Some("rich"), "{svg}");
    assert!(svg.contains("&amp; &lt;"), "{svg}");
    assert!(!svg.contains("&lt;b&gt;"), "{svg}");
    let title = doc.descendants().find(|n| n.attribute("class") == Some("packetTitle")).unwrap();
    assert!(title.text().unwrap().starts_with("a "), "{svg}");
    // Invalid lengths fall back to their defaults with a warning; numeric strings are numbers.
    session.initialize(Some(
        &json!({"packet": {"bitsPerRow": 1.5, "rowHeight": "8", "paddingX": -1, "showBits": "false", "useWidth": 9}}),
    ));
    let svg = session.render_svg("packet\n0-31: 'a'\n32-63: 'b'", "p").unwrap();
    let warnings: Vec<_> = session.warnings().iter().map(|w| (w.kind, w.message.clone())).collect();
    assert!(
        warnings.contains(&(
            WarningKind::InvalidSetting,
            "packet.bitsPerRow is 1.5, not a whole number of 1 or more; using the default 32.".into()
        )),
        "{warnings:?}"
    );
    assert!(warnings.iter().any(|w| w.1.starts_with("packet.paddingX is -1")), "{warnings:?}");
    assert!(warnings.iter().any(|w| w.0 == WarningKind::UnknownKey), "{warnings:?}");
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert!(svg.contains("height=\"8\" class=\"packetBlock\""), "{svg}");
    // Rows past 10,000 are not drawn.
    session.initialize(Some(&json!({"packet": {"bitsPerRow": 1}})));
    let svg = session.render_svg("packet\n0-99999: 'huge'", "p").unwrap();
    assert_eq!(svg.matches("class=\"packetBlock\"").count(), 10_000);
    assert_eq!(
        session.warnings()[0].message,
        "The packet has more than 10000 rows: bit 10000 and the bits after it are not drawn."
    );
}

/// An unset packet `bitWidth` grows until every label fits, up to its cap
/// (jdi #317); a set one keeps Mermaid's meaning.
#[test]
fn packet_bit_width_grows_to_the_labels_unless_set() {
    let width = |config: serde_json::Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "p").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let v = doc.root_element().attribute("viewBox").unwrap().split(' ').nth(2).unwrap().to_owned();
        v.parse::<f64>().unwrap()
    };
    // Labels that fit keep Mermaid's 32 px bit: 32 x 32 + 2.
    assert_eq!(width(json!({}), "packet\n0-15: 'Source Port'\n16-31: 'Destination'"), 1026.0);
    // A 1-bit "Flags" widens every bit.
    let flag = "packet\n0: 'Flags'\n1-31: 'Rest'";
    let grown = width(json!({}), flag);
    assert!(grown > 1026.0 && grown < 64.0 * 32.0 + 2.0, "{grown}");
    // Up to the cap.
    let long = "packet\n0: 'A very long label for one bit'\n1-31: 'Rest'";
    assert_eq!(width(json!({}), long), crate::config::zonks_defaults::PACKET_BIT_WIDTH_MAX * 32.0 + 2.0);
    // A set width keeps Mermaid's, the default value included.
    assert_eq!(width(json!({"packet": {"bitWidth": 32}}), flag), 1026.0);
    assert_eq!(width(json!({"packet": {"bitWidth": 20}}), flag), 642.0);
}

#[test]
fn treeview_follows_mermaid_and_fails_explicitly() {
    // No fonts: nothing can be measured.
    let mut session = EngineSession::new(vec![]);
    session.initialize(Some(&json!({"fontFamily":"courier"})));
    assert!(session.outcome("treeView-beta\n file", "probe").error.is_some());
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    // Icons, highlights, descriptions and deep trees render.
    for source in [
        "treeView-beta\n file icon(file)",
        "treeView-beta\n file :::highlight",
        "treeView-beta\n file ## note",
        "treeView-beta\n missing icon(nope:thing)",
        // Bold (dir) and italic (description class) at once (jdi #75).
        "treeView-beta\n dir/ :::treeView-node-description",
    ] {
        let r = s.outcome(source, "probe");
        assert!(r.error.is_none(), "{source}: {:?}", r.error);
    }
    let mut deep = "treeView-beta".to_string();
    for depth in 0..130 {
        deep.push_str(&format!("\n{}dir/", " ".repeat(depth + 1)));
    }
    assert!(s.outcome(&deep, "probe").error.is_none());
    // Box-drawing input with stray indentation, as upstream reports.
    let e = s.outcome("treeView-beta\nroot/\n  child\n└── leaf\n", "probe").error.unwrap();
    assert!(e.message.contains("Unexpected indentation"), "{e:?}");
    s.initialize(Some(
        &json!({"fontFamily": "courier", "treeView": {"showIcons": true, "filenameIcons": {"file": 123}}}),
    ));
    let e = s.outcome("treeView-beta\n file", "probe").error.unwrap();
    assert!(e.message.contains("icon.includes is not a function"), "{e:?}");
    // Mermaid 13 removed `dompurifyConfig`: the icons draw as without it.
    let mut icons = |config: serde_json::Value| {
        s.initialize(Some(&config));
        s.render_svg("treeView-beta\n file", "probe").unwrap()
    };
    let plain = icons(json!({"fontFamily": "courier", "treeView": {"showIcons": true}}));
    assert!(plain.contains("treeView-node-icon"), "{plain}");
    let configured = icons(json!({"fontFamily": "courier", "treeView": {"showIcons": true}, "dompurifyConfig": {"FORBID_TAGS": ["path"]}}));
    assert_eq!(configured, plain);
    // Mistyped or out-of-range settings are the defaults.
    s.initialize(Some(
        &json!({"fontFamily": "courier", "treeView": {"paddingX": "5"}, "themeVariables": {"treeView": {"labelFontSize": "0px"}}}),
    ));
    assert!(s.outcome("treeView-beta\n file", "probe").error.is_none());
}
#[test]
fn radar_checks_grammar_configuration_and_session_isolation() {
    let mut session = EngineSession::new(crate::fonts::default());
    let base = "radar-beta\naxis A, B, C\ncurve one{1, 2, 3}";
    // Langium's parse errors and `radarDb`'s own.
    for (tail, reason) in [
        ("\ncurve bad{1, 2,}", ""),
        ("\ncurve bad{A:1, 2, C:3}", ""),
        ("\nshowLegend yes", ""),
        ("\ngraticule invalid", ""),
        ("\ncurve bad{A:1, B:2, D:3}", "Missing entry for axis C"),
    ] {
        let source = format!("{base}{tail}");
        let e = session.outcome(&source, "probe").error;
        let e = e.unwrap_or_else(|| panic!("{source}"));
        assert!(e.message.contains(reason), "{source}: {e:?}");
    }
    let e = session.outcome("radar-beta\ncurve c{A: 1}", "probe").error.unwrap();
    assert!(e.message.contains("Axes must be populated"), "{e:?}");
    // Entity placeholders decode to their characters (named ones from the
    // WHATWG table), under either security level.
    let refs = "radar-beta\naxis A[\"#35; x\"], B, C\ncurve c{1, 2, 3}";
    let svg = session.outcome(refs, "probe").svg.unwrap();
    assert!(svg.contains("># x<") && !svg.contains('\u{fb02}'), "{svg}");
    let named = refs.replace("#35;", "#copy;");
    let svg = session.outcome(&named, "probe").svg.unwrap();
    assert!(svg.contains("\u{a9} x"), "{svg}");
    session.initialize(Some(&json!({"securityLevel": "loose"})));
    let svg = session.outcome(&named, "probe").svg.unwrap();
    assert!(svg.contains("\u{a9} x"), "{svg}");
    // Strings would concatenate in upstream's arithmetic: the default.
    session.initialize(Some(&json!({"radar": {"width": "600"}})));
    assert!(session.outcome(base, "probe").error.is_none());
    // Any theme, and repeated axes, render as upstream does.
    session.initialize(Some(&json!({"theme": "dark"})));
    let svg = session.outcome(&format!("{base}\naxis A\nticks 40"), "probe").svg.unwrap();
    assert_eq!(svg.matches("radarGraticule\"").count(), 32);
    session.initialize(None);
    let source = format!("---\ntitle: Metadata\n---\n{base}\ntitle Body wins");
    let titled = session.outcome(&source, "probe");
    assert!(titled.error.is_none());
    let svg = titled.svg.unwrap();
    assert!(svg.contains(">Body wins</text>"));
    assert!(!svg.contains("Metadata"));
    let fresh = session.outcome(base, "probe");
    assert!(fresh.error.is_none());
    assert!(!fresh.svg.unwrap().contains("Body wins"));
}

/// An unset gantt `leftPadding` grows to the widest section title, up to a
/// quarter of the width (jdi #317); a set one keeps Mermaid's meaning.
#[test]
fn gantt_left_padding_grows_to_section_titles_unless_set() {
    let left = |config: serde_json::Value, section: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let source = format!("gantt\ndateFormat YYYY-MM-DD\nsection {section}\nA task :a, 2024-01-01, 3d\n");
        let svg = s.render_svg(&source, "g").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let grid = doc.descendants().find(|n| n.attribute("class") == Some("grid")).unwrap();
        let t = grid.attribute("transform").unwrap();
        t["translate(".len()..t.find(',').unwrap()].parse::<f64>().unwrap()
    };
    // A short title keeps Mermaid's 75 px column.
    assert_eq!(left(json!({}), "A"), 75.0);
    let grown = left(json!({}), "Documentation and more");
    assert!(grown > 100.0 && grown < 300.0, "{grown}");
    // Up to a quarter of the 1200 px default width.
    assert_eq!(left(json!({}), &"Long ".repeat(80)), 300.0);
    // A set padding keeps Mermaid's, the default value included.
    assert_eq!(left(json!({"gantt": {"leftPadding": 75}}), "Documentation and more"), 75.0);
    assert_eq!(left(json!({"gantt": {"leftPadding": 40}}), "Documentation and more"), 40.0);
}

/// An unset sankey width grows until the inner column gaps hold their
/// labels, up to a cap (jdi #317); a set one keeps Mermaid's meaning.
#[test]
fn sankey_width_grows_to_inner_labels_unless_set() {
    let width = |config: serde_json::Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "s").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        // The layout width: the last column's node ends there.
        let x = doc.descendants().filter(|n| n.attribute("class") == Some("node"));
        x.map(|n| n.attribute("x").unwrap().parse::<f64>().unwrap()).fold(0.0, f64::max) + 10.0
    };
    let short = "sankey-beta\nA,B,10\nB,C,10\n";
    let long = "sankey-beta\nA,A rather long name for the middle column,10\nA rather long name for the middle column,C,10\n";
    assert_eq!(width(json!({}), short), 600.0);
    let grown = width(json!({}), long);
    assert!(grown > 650.0, "{grown}");
    let huge = long.replace("A rather long name", &"Long ".repeat(100));
    assert_eq!(width(json!({}), &huge), crate::config::zonks_defaults::SANKEY_WIDTH_MAX);
    // A set width keeps Mermaid's, the default value included.
    assert_eq!(width(json!({"sankey": {"width": 600}}), long), 600.0);
}

/// A quadrant chart's view box grows to the measured text past the chart,
/// up to 1.5 x (jdi #317), also where the chart size is set (Mermaid 13).
#[test]
fn quadrant_view_box_grows_to_text() {
    let view_box = |config: serde_json::Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "q").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let v: Vec<f64> = doc
            .root_element()
            .attribute("viewBox")
            .unwrap()
            .split(' ')
            .map(|n| n.parse().unwrap())
            .collect();
        (v[0], v[1], v[2], v[3])
    };
    let chart = |point: &str| format!("quadrantChart\ntitle Reach\nx-axis Low --> High\ny-axis Cheap --> Dear\n{point}: [0.98, 0.5]\n");
    // Text inside the chart keeps Mermaid's 500 x 500.
    assert_eq!(view_box(json!({}), &chart("A")), (0.0, 0.0, 500.0, 500.0));
    // A point label past the right edge widens it there, in whole pixels.
    let (x, y, w, h) = view_box(json!({}), &chart("A rather long point label"));
    assert!(x == 0.0 && y == 0.0 && w > 550.0 && w < 750.0 && w.fract() == 0.0 && h == 500.0, "{w}");
    // Up to a quarter of the chart per side (a point label is centred).
    let huge = chart(&"Long ".repeat(80));
    assert_eq!(view_box(json!({}), &huge), (-125.0, 0.0, 750.0, 500.0));
    let title = format!("quadrantChart\ntitle {}\n", "Wide ".repeat(80));
    assert_eq!(view_box(json!({}), &title), (-125.0, 0.0, 750.0, 500.0));
    // A set size is the chart's.
    let set = json!({"quadrantChart": {"chartWidth": 500, "chartHeight": 500}});
    assert_eq!(view_box(set.clone(), &chart("A")), (0.0, 0.0, 500.0, 500.0));
    assert_eq!(view_box(set, &chart("A rather long point label")), (x, y, w, h));
}

/// A point label that collides with a quadrant title, the chart title,
/// an axis label or an earlier point label moves to a clear side of its
/// point; one that collides with nothing keeps Mermaid's place exactly
/// (jdi #328).
#[test]
fn quadrant_point_labels_clear_titles_and_axis_labels() {
    let source = "quadrantChart\n\
        title Prioritizing the municipal archive collections for digitization\n\
        x-axis Stable and well-documented media --> Fragile and poorly documented media\n\
        y-axis Little demand from the public, schools and researchers --> Strong demand from the public, schools and researchers\n\
        quadrant-1 Digitize first\n\
        quadrant-2 Schedule access copies\n\
        quadrant-3 Monitor condition\n\
        quadrant-4 Stabilize originals\n\
        Regional town newspapers: [0.95, 0.88]\n\
        Oral history tapes: [0.81, 0.65]\n\
        Council minutes from 1890: [0.02, 0.76]\n\
        Published indexes: [0.18, 0.0]\n\
        Street directories: [0.45, 0.99]\n";
    let mut s = EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "q").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    // Each text's anchor and translation.
    let text = |t: &str| {
        let n = doc.descendants().find(|n| n.has_tag_name("text") && n.text() == Some(t)).unwrap();
        let transform = n.attribute("transform").unwrap();
        let xy = transform.trim_start_matches("translate(").split(')').next().unwrap();
        let (x, y) = xy.split_once(", ").unwrap();
        (
            n.attribute("text-anchor").unwrap().to_owned(),
            x.parse::<f64>().unwrap(),
            y.parse::<f64>().unwrap(),
        )
    };
    // Mermaid: the quadrants span x 31..495 and y 45..469 (title above, x
    // axis below); a label hangs `pointTextPadding` (5) under its point.
    let mermaid = |px: f64, py: f64| ("middle".to_owned(), 31.0 + 464.0 * px, 45.0 + 424.0 * (1.0 - py) + 5.0);
    let close = |a: (String, f64, f64), b: (String, f64, f64)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-9 && (a.2 - b.2).abs() < 1e-9;
    for (label, px, py) in [("Oral history tapes", 0.81, 0.65), ("Regional town newspapers", 0.95, 0.88)] {
        assert!(close(text(label), mermaid(px, py)), "{label}: {:?}", text(label));
    }
    // Under the quadrant-2 title (hanging at y 50, 16 px), which spans both
    // sides of the point: moved down past it.
    let (anchor, x, y) = text("Street directories");
    let (_, mx, my) = mermaid(0.45, 0.99);
    assert!(anchor == "middle" && x == mx && y > 50.0 + 16.0 && y < my + 20.0, "{y}");
    // Over the y axis label: right of the point.
    let (anchor, x, _) = text("Council minutes from 1890");
    assert!(anchor == "start" && x > mermaid(0.02, 0.76).1, "{x}");
    // Over the x axis label: above the point.
    let (anchor, _, y) = text("Published indexes");
    assert!(anchor == "middle" && y < 469.0, "{y}");
}

/// The measured boxes of a quadrant chart's texts by class of their group
/// (`labels` for the axis labels, `title`), each a union of its lines
/// (`<tspan>`s or the text itself) under the text's translation and
/// rotation, and whether any text has wrapped lines.
fn quadrant_text_boxes(svg: &str) -> (Vec<(String, crate::svg::Bounds)>, bool) {
    let doc = roxmltree::Document::parse(svg).unwrap();
    let set = crate::fonts::default();
    let book = set.book().unwrap();
    let family = "\"trebuchet ms\", verdana, arial, sans-serif";
    let mut boxes = vec![];
    let mut wrapped = false;
    for t in doc.descendants().filter(|n| n.has_tag_name("text")) {
        let group = t
            .ancestors()
            .find_map(|a| a.attribute("class").filter(|c| ["labels", "title"].contains(c)));
        let Some(group) = group else { continue };
        let size: f64 = t.attribute("font-size").unwrap().parse().unwrap();
        let font = book.font_or_standard(family, 400, false, size).unwrap();
        let shift = crate::text::measure::dominant_baseline_shift(&book, font, t.attribute("dominant-baseline").unwrap()).unwrap();
        let anchor = t.attribute("text-anchor").unwrap();
        let spans: Vec<_> = t.children().filter(|n| n.has_tag_name("tspan")).collect();
        wrapped |= !spans.is_empty();
        let lines: Vec<(String, f64)> = if spans.is_empty() {
            vec![(t.text().unwrap().to_owned(), 0.0)]
        } else {
            spans
                .iter()
                .map(|s| (s.text().unwrap().to_owned(), s.attribute("y").unwrap().parse().unwrap()))
                .collect()
        };
        let mut b: Option<crate::svg::Bounds> = None;
        for (line, y) in lines {
            let edges = crate::text::measure::svg_line_edges(&book, font, &line, shift).unwrap().unwrap();
            let l = edges.bounds(0.0, y, anchor);
            b.get_or_insert(l).union(l);
        }
        let b = b.unwrap();
        // `translate(x, y) rotate(r)`, r 0 or -90.
        let transform = t.attribute("transform").unwrap();
        let nums: Vec<f64> = transform
            .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .filter(|n| !n.is_empty())
            .map(|n| n.parse().unwrap())
            .collect();
        let (x, y, r) = (nums[0], nums[1], nums[2]);
        let placed = if r == -90.0 {
            crate::svg::Bounds {
                x: x + b.y,
                y: y - b.x - b.w,
                w: b.h,
                h: b.w,
            }
        } else {
            b.translated(x, y)
        };
        boxes.push((group.to_owned(), placed));
    }
    (boxes, wrapped)
}

/// Long axis labels wrap to their half of the axis, so the two x labels,
/// the two y labels, and the y labels and the chart title stay apart; a
/// title above a top x axis moves up by the added lines; labels that fit
/// keep Mermaid's one line, whether the chart size is set or not
/// (jdi #332).
#[test]
fn quadrant_long_axis_labels_wrap_clear_of_each_other() {
    let render = |config: serde_json::Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "q").unwrap()
    };
    let overlap = |a: &crate::svg::Bounds, b: &crate::svg::Bounds| a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
    let long = "quadrantChart\n\
        title Prioritizing the municipal archive collections for digitization\n\
        x-axis Stable and well-documented media --> Fragile and poorly documented media\n\
        y-axis Little demand from the public, schools and researchers --> Strong demand from the public, schools and researchers\n\
        quadrant-1 Digitize first\n\
        Street directories: [0.45, 0.99]\n";
    let (boxes, wrapped) = quadrant_text_boxes(&render(json!({}), long));
    assert!(wrapped);
    // The axis labels: x left, x right, y bottom, y top; then the title.
    let axis: Vec<_> = boxes.iter().filter(|(g, _)| g == "labels").map(|(_, b)| *b).collect();
    let title = boxes.iter().find(|(g, _)| g == "title").unwrap().1;
    assert_eq!(axis.len(), 4);
    assert!(!overlap(&axis[0], &axis[1]), "{:?}", &axis[..2]);
    assert!(!overlap(&axis[2], &axis[3]), "{:?}", &axis[2..]);
    assert!(!overlap(&axis[2], &title) && !overlap(&axis[3], &title), "{axis:?} {title:?}");
    // Without points the x axis sits on top: the title rises above it.
    let top = "quadrantChart\n\
        title Reach and engagement of the campaigns\n\
        x-axis Low reach among the target audience --> High reach among the target audience\n\
        y-axis Low --> High\n";
    let svg = render(json!({}), top);
    let (boxes, wrapped) = quadrant_text_boxes(&svg);
    assert!(wrapped);
    let title = boxes.iter().find(|(g, _)| g == "title").unwrap().1;
    for (_, b) in boxes.iter().filter(|(g, _)| g == "labels") {
        assert!(!overlap(b, &title), "{b:?} {title:?}");
    }
    assert!(title.y < 0.0 && svg.contains("viewBox=\"0 -"), "{title:?}");
    // Labels that fit stay on one line, at Mermaid's places.
    let short = "quadrantChart\ntitle Reach\nx-axis Low --> High\ny-axis Cheap --> Dear\nA: [0.5, 0.5]\n";
    let svg = render(json!({}), short);
    assert!(!quadrant_text_boxes(&svg).1 && svg.contains("translate(250, 10)"));
    // A set chart size changes nothing about them.
    let both = json!({"quadrantChart": {"chartWidth": 500, "chartHeight": 500}});
    assert_eq!(render(both, long), render(json!({}), long));
}

/// A treemap section header reserves its measured value, at least
/// Mermaid's 30 px, when it truncates the section label (jdi #317).
#[test]
fn treemap_section_labels_stay_clear_of_wide_values() {
    let label = |value: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"treemap": {"valueFormat": "$0,0"}})));
        let source = format!("treemap\n\"{}\"\n  \"Leaf\": {value}\n", "Long ".repeat(200));
        let svg = s.render_svg(&source, "t").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let labels = doc.descendants().filter(|n| n.attribute("class") == Some("treemapSectionLabel"));
        labels.map(|n| n.text().unwrap_or("").chars().count()).max().unwrap()
    };
    // Values narrower than 30 px keep Mermaid's truncation.
    assert_eq!(label("5"), label("50"));
    // A wider value truncates the label further.
    assert!(label("5000000") < label("5"), "{} {}", label("5000000"), label("5"));
}

/// An event model's boxes move right until each lane label clears its
/// lane's first box, from Mermaid's 250 px up to 1.5 x (jdi #317).
#[test]
fn eventmodeling_lane_labels_clear_the_first_box() {
    let first_box = |namespace: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        let source = format!("eventmodeling\ntf 01 ui {namespace}.Screen\ntf 02 cmd Inventory.AddItem\n");
        let svg = s.render_svg(&source, "e").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let boxes = doc.descendants().filter(|n| n.attribute("class") == Some("em-box"));
        let xs = boxes.map(|b| b.first_element_child().unwrap().attribute("x").unwrap().parse::<f64>().unwrap());
        xs.fold(f64::INFINITY, f64::min)
    };
    // A short label keeps Mermaid's start.
    assert_eq!(first_box("Shop"), 250.0);
    let grown = first_box("WarehouseLogisticsAndPricing");
    assert!(grown > 290.0 && grown < 375.0 && grown.fract() == 0.0, "{grown}");
    // Up to 1.5 x Mermaid's 250 px.
    assert_eq!(first_box(&"Long".repeat(40)), 375.0);
}

/// Cynefin item badges grow from Mermaid's 26 px to the item font's line,
/// up to 1.5 x (jdi #317).
#[test]
fn cynefin_badges_grow_to_the_item_line() {
    let badge = |size: f64| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"themeVariables": {"cynefin": {"itemFontSize": size}}})));
        let svg = s.render_svg("cynefin-beta\n  complex\n    \"Discovery\"\n", "c").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let rect = doc.descendants().find(|n| n.attribute("class") == Some("cynefinItem")).unwrap();
        rect.attribute("height").unwrap().parse::<f64>().unwrap()
    };
    // The default 12 px items keep Mermaid's 26 px.
    assert_eq!(badge(12.0), 26.0);
    let grown = badge(20.0);
    assert!(grown > 26.0 && grown < 39.0 && grown.fract() == 0.0, "{grown}");
    assert_eq!(badge(60.0), 39.0);
}

/// Cynefin's stacked label, subtitles and badges keep Mermaid's offsets at
/// the default font sizes and move apart where larger lines would overlap
/// (jdi #317).
#[test]
fn cynefin_stacked_texts_keep_their_lines_apart() {
    // The y of the complex domain's label, subtitles and first badge.
    let stack = |config: serde_json::Value| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg("cynefin-beta\n  complex\n    \"Discovery\"\n", "c").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let ys = |class: &str| -> Vec<f64> {
            doc.descendants()
                .filter(|n| n.attribute("class") == Some(class) && n.attribute("x") == Some("200"))
                .map(|n| n.attribute("y").unwrap().parse().unwrap())
                .filter(|y: &f64| *y < 300.0)
                .collect()
        };
        let badge = doc
            .descendants()
            .find(|n| n.attribute("class") == Some("cynefinItem"))
            .and_then(|n| n.parent())
            .and_then(|g| g.attribute("transform"))
            .unwrap()
            .to_owned();
        (ys("cynefinDomainLabel"), ys("cynefinSubtitle"), badge)
    };
    // Mermaid's `cy − 30`, `cy − 10`, `cy + 5` and `cy + 25` (cy = 150).
    let (label, subtitles, badge) = stack(json!({}));
    assert_eq!((label, subtitles), (vec![120.0], vec![140.0, 155.0]));
    assert!(badge.ends_with(", 175)"), "{badge}");
    // 19 px subtitles: the label stays, the lines move apart.
    let (label, subtitles, badge) = stack(json!({"themeVariables": {"cynefin": {"itemFontSize": 20}}}));
    assert_eq!(label, vec![120.0]);
    assert!(subtitles[0] >= 140.0 && subtitles[1] - subtitles[0] > 15.0, "{subtitles:?}");
    assert!(subtitles.iter().all(|y| y.fract() == 0.0), "{subtitles:?}");
    assert!(!badge.ends_with(", 175)"), "{badge}");
}

/// With `showValues` off, an unset sankey node padding grows to the label
/// line and the height by what the longest column's gaps add (jdi #317);
/// set ones keep Mermaid's meaning.
#[test]
fn sankey_node_padding_holds_a_label_line_unless_set() {
    // The gap between the last column's first two nodes, and the layout height.
    let layout = |sankey: serde_json::Value| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({ "sankey": sankey })));
        let svg = s.render_svg("sankey-beta\nA,B,1\nA,C,1\nA,D,1\nA,E,100\n", "s").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let mut column: Vec<(f64, f64)> = doc
            .descendants()
            .filter(|n| n.attribute("class") == Some("node") && n.attribute("x") != Some("0"))
            .map(|n| {
                let y: f64 = n.attribute("y").unwrap().parse().unwrap();
                let h: f64 = n.first_element_child().unwrap().attribute("height").unwrap().parse().unwrap();
                (y, y + h)
            })
            .collect();
        column.sort_by(|a, b| a.0.total_cmp(&b.0));
        let bottom = column.iter().map(|c| c.1).fold(0.0, f64::max);
        (((column[1].0 - column[0].1) * 1e6).round() / 1e6, (bottom * 1e6).round() / 1e6)
    };
    let off = json!({"showValues": false});
    let (gap, height) = layout(off);
    assert!(
        gap > 12.0 && gap <= crate::config::zonks_defaults::SANKEY_NODE_PADDING_MAX && gap.fract() == 0.0,
        "{gap}"
    );
    let (_, mermaid_height) = layout(json!({"showValues": false, "nodePadding": 12}));
    assert_eq!(height, mermaid_height + 3.0 * (gap - 12.0));
    // With values shown Mermaid's 12 + 15 px already holds a line.
    assert_eq!(layout(json!({})).0, 27.0);
    // A set padding or height keeps Mermaid's meaning.
    assert_eq!(layout(json!({"showValues": false, "nodePadding": 12})).0, 12.0);
    let (gap, height) = layout(json!({"showValues": false, "height": 600}));
    assert!(gap > 12.0 && height == 600.0, "{gap} {height}");
}

/// Unset radar margins grow to the measured labels and legend (jdi #317);
/// set ones keep Mermaid's frame.
#[test]
fn radar_margins_grow_with_text_unless_set() {
    let view_box = |config: serde_json::Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "r").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let v: Vec<f64> = doc
            .root_element()
            .attribute("viewBox")
            .unwrap()
            .split(' ')
            .map(|n| n.parse().unwrap())
            .collect();
        (v[2], v[3])
    };
    let short = "radar-beta\naxis A, B, C, D\ncurve one{1, 2, 3, 4}";
    let long = "radar-beta\naxis Up, p[\"Performance and reliability\"], Down, Maintainability\ncurve c[\"A rather long curve name\"]{1, 2, 3, 4}";
    // Short text fits Mermaid's 700 x 700 frame (no title: no growth).
    assert_eq!(view_box(json!({}), short), (700.0, 700.0));
    let (w, h) = view_box(json!({}), long);
    assert!(w > 850.0 && h == 700.0, "{w} x {h}");
    // A fractional tick count draws a ring beyond the radius: it fits too.
    assert_eq!(view_box(json!({}), &format!("{short}\nticks 2.5")), (736.0, 736.0));
    // A margin grows up to its cap.
    let huge = long.replace("Maintainability", &"M".repeat(200));
    let (w, _) = view_box(json!({}), &huge);
    assert!(w <= 600.0 + 2.0 * crate::config::zonks_defaults::RADAR_MARGIN_MAX, "{w}");
    // Set margins keep Mermaid's meaning, the default value included.
    let set = json!({"radar": {"marginLeft": 50, "marginRight": 50}});
    assert_eq!(view_box(set, long), (700.0, 700.0));
    let one = json!({"radar": {"marginRight": 20}});
    let (w, _) = view_box(one, long);
    let (grown, _) = view_box(json!({"radar": {"marginRight": 50}}), long);
    assert!((grown - w - 30.0).abs() < 1e-9 && w > 700.0, "{w} {grown}");
}

/// Entity placeholders decode to characters written as well-formed XML in
/// text and attribute values, under either security level: references to
/// characters XML rejects become U+FFFD, a lone placeholder a literal `&`,
/// and escaped text stays escaped.
#[test]
fn entity_references_are_well_formed_xml() {
    let render = |config: serde_json::Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "e").unwrap();
        roxmltree::Document::parse(&svg).unwrap_or_else(|e| panic!("{source}: {e}\n{svg}"));
        svg
    };
    let loose = json!({"securityLevel": "loose"});
    for config in [json!({}), loose.clone()] {
        for (label, want) in [
            ("a #1; b", "a \u{fffd} b"),
            ("a #65535; b", "a \u{fffd} b"),
            ("a #55296; b", "a \u{fffd} b"),
            // `#x41;` is a name to `encodeEntities`, and no entity: as written.
            ("a #x41; b", "a #x41; b"),
            ("a #amp; b", "a &amp; b"),
            ("a \u{fb02}\u{b0} b", "a &amp; b"),
            ("a \u{fb02}\u{b0}amp b", "a &amp; b"),
            ("a & b <c", "a &amp; b &lt;c"),
            // XML has no uppercase `&#X…;`: written as the character.
            ("a \u{fb02}\u{b0}#X41\u{b6}\u{df} b", "a A b"),
            ("a \u{fb02}\u{b0}#X3c\u{b6}\u{df} b", "a &lt; b"),
        ] {
            let svg = render(config.clone(), &format!("pie\n \"{label}\" : 3\n"));
            assert!(svg.contains(&format!(">{want}</text>")), "{label}: {svg}");
            // Event-model box text is laid out on its characters: U+FFFD,
            // which the bundled set lacks, measures as the missing glyph.
            let source = format!("eventmodeling\ntf 01 cmd AddItem {{ {label} }}\n");
            let svg = render(config.clone(), &source);
            assert!(!svg.contains('\u{fb02}'), "{label}: {svg}");
        }
    }
    // Link attributes without the final purification.
    let svg = render(
        loose.clone(),
        "flowchart LR\nA --> B\nclick A \"/x/#1;#65535;\u{fb02}\u{b0}x\" \"t #1;\"\n",
    );
    assert!(svg.contains("xlink:href=\"/x/\u{fffd}\u{fffd}&amp;x\""), "{svg}");
    // The use-case accessible names (set after the render) too.
    for config in [json!({}), loose.clone()] {
        let svg = render(config, "usecase-beta\n actor User\n Login(\"a #copy; #38; b\")\n User --> Login\n");
        assert!(svg.contains("aria-label=\"use case a \u{a9} &amp; b\""), "{svg}");
    }
    // An uppercase-`X` reference in an attribute (the tooltip) and a link.
    let svg = render(
        loose,
        "flowchart LR\nA --> B\nclick A \"/\u{fb02}\u{b0}#X41\u{b6}\u{df}\" \"t \u{fb02}\u{b0}#X41\u{b6}\u{df}\"\n",
    );
    assert!(svg.contains("title=\"t A\""), "{svg}");
    assert!(svg.contains("xlink:href=\"/A\""), "{svg}");
    assert!(!svg.contains("&#X"), "{svg}");
}

/// Gantt and kanban element ids (written as `data-id` where nothing
/// references them) stay unique when task or node ids repeat or look like
/// the ids derived from them, and a first occurrence keeps its id.
#[test]
fn gantt_and_kanban_ids_are_unique() {
    let ids = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({})));
        let svg = s.render_svg(source, "my-svg").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let all: Vec<String> = doc
            .descendants()
            .flat_map(|n| [n.attribute("id"), n.attribute("data-id")])
            .flatten()
            .map(str::to_owned)
            .collect();
        let unique: std::collections::HashSet<_> = all.iter().collect();
        assert_eq!(unique.len(), all.len(), "{source}: {all:?}");
        all
    };
    let gantt = |tasks: &[&str]| {
        let mut source = "gantt\ndateFormat YYYY-MM-DD\nsection S\n".to_owned();
        for (i, t) in tasks.iter().enumerate() {
            source += &format!("T{i} :{t}, 2024-01-{:02}, 1d\n", i + 1);
        }
        ids(&source)
    };
    let all = gantt(&["x", "x-text"]);
    assert!(all.contains(&"x".into()) && all.contains(&"x-text".into()), "{all:?}");
    assert!(all.contains(&"x-text-2".into()), "{all:?}");
    let all = gantt(&["a", "a", "a-2"]);
    for want in ["a", "a-2", "a-3"] {
        assert!(all.contains(&want.to_owned()), "{all:?}");
    }
    // Fuzz-like: look-alike task ids in random order.
    let atoms = ["a", "a-2", "a-text", "a-text-2", "a-2-text", "b"];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    for _ in 0..40 {
        let mut tasks = vec![];
        for _ in 0..1 + state % 6 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            tasks.push(atoms[(state % atoms.len() as u64) as usize]);
        }
        gantt(&tasks);
    }
    let all = ids("kanban\n  a[A]\n    a-2[x]\n    b[y]\n  a[A again]\n    a-2-2[z]\n");
    assert!(all.contains(&"a-2".into()), "{all:?}");
}

/// Edge label backgrounds draw Mermaid's HTML boxes (`div.labelBkg` and the
/// `<p>` over it) as `rect.labelBkg` and `rect.labelP`, filled as the
/// family's `.labelBkg` and `.edgeLabel p` rules fill the HTML (not by the
/// half-transparent `.edgeLabel rect`).
#[test]
fn edge_label_backgrounds_draw_the_html_boxes() {
    // A family's source and the upstream rules whose colours fill the
    // `div` and the `p` (`None`: no rule, transparent).
    let families: [(&str, Option<&str>, Option<&str>); 4] = [
        (
            "flowchart LR\n  A -- go --> B\n",
            Some(".labelBkg{background-color:"),
            Some(".edgeLabel p{background-color:"),
        ),
        ("stateDiagram-v2\n  A --> B : go\n", None, Some(".edgeLabel p{background-color:")),
        ("classDiagram\n  A --> B : go\n", Some(".labelBkg{background:"), None),
        ("erDiagram\n  A ||--o{ B : go\n", Some(".labelBkg{background-color:"), None),
    ];
    let value = |svg: &str, rule: &str| -> String {
        let at = svg.find(rule).unwrap_or_else(|| panic!("{rule}: {svg}")) + rule.len();
        svg[at..].split([';', '}']).next().unwrap().to_owned()
    };
    // The fill of the first edge label's `rect.{class}`.
    let fill = |svg: &str, class: &str| -> String {
        let doc = roxmltree::Document::parse(svg).unwrap();
        let label = doc.descendants().find(|n| n.attribute("class") == Some("edgeLabel")).unwrap();
        let rect = label.descendants().find(|n| n.attribute("class") == Some(class)).unwrap();
        rect.attribute("fill").unwrap().to_owned()
    };
    for theme in ["default", "dark", "forest", "neutral", "base"] {
        for (source, div, p) in families {
            let render = || {
                let mut session = EngineSession::new(crate::fonts::default());
                session.initialize(Some(&json!({"theme": theme})));
                session.render_svg(source, "t").unwrap()
            };
            let svg = render();
            let rules = family_rules(&json!({"theme": theme}), source, "t");
            let label = &svg[svg.find("<g class=\"edgeLabel\"").unwrap()..];
            let label = &label[..label.find("</g></g>").unwrap()];
            assert!(
                label.contains("<rect class=\"labelBkg\" x=\"0\" y=\"0\"")
                    && label.contains("<rect class=\"labelP\" x=\"0\" y=\"0\"")
                    && !label.contains("class=\"background\""),
                "{theme} {source}: {label}"
            );
            let expected = |rule: Option<&str>| match rule {
                Some(rule) => value(&rules, &format!("#t {rule}")),
                None => "none".to_owned(),
            };
            assert_eq!(fill(&svg, "labelBkg"), expected(div), "{theme} {source}");
            assert_eq!(fill(&svg, "labelP"), expected(p), "{theme} {source}");
        }
    }
    // Theme variables reach the HTML backgrounds.
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"themeVariables": {"edgeLabelBackground": "#123456"}})));
    let svg = session.render_svg(families[0].0, "t").unwrap();
    assert_eq!(fill(&svg, "labelP"), "#123456", "{svg}");
}

/// Icon shapes' HTML labels draw Mermaid's HTML boxes: the `div.labelBkg`
/// and the `<p>` over it, padded by `.icon-shape p { padding: 2px }` (the
/// label box grows by 4px, the text moves in by 2px), as `rect.labelBkg`
/// and `rect.labelP` filled as the `.labelBkg` and `.icon-shape p` rules
/// fill the HTML (not by the half-transparent `.icon-shape .label rect`); an
/// empty label has the `div` only. Wrapped labels count the padding towards
/// the wrapping width.
#[test]
fn icon_shape_labels_draw_the_padded_html_boxes() {
    let value = |svg: &str, rule: &str| -> String {
        let at = svg.find(rule).unwrap_or_else(|| panic!("{rule}: {svg}")) + rule.len();
        svg[at..].split([';', '}', '"']).next().unwrap().to_owned()
    };
    // The label group of node `id`.
    let label = |svg: &str, id: &str| -> String {
        let node = &svg[svg.find(&format!("data-id=\"flowchart-{id}-")).unwrap()..];
        let group = &node[node.find("<g class=\"label\"").unwrap()..];
        group[..group.find("</g>").unwrap()].to_owned()
    };
    let number = |markup: &str, name: &str| -> f64 { value(markup, &format!(" {name}=\"")).parse().unwrap() };
    let source = "flowchart LR\n  A@{ icon: 'fa:bell', label: 'Bell' } --> B@{ icon: 'fa:bell' }\n";
    for theme in ["default", "dark", "forest", "neutral", "base"] {
        let render = || {
            let mut session = EngineSession::new(crate::fonts::default());
            session.initialize(Some(&json!({"theme": theme})));
            session.render_svg(source, "t").unwrap()
        };
        let svg = render();
        let rules = family_rules(&json!({"theme": theme}), source, "t");
        let a = label(&svg, "A");
        let bkg = &a[a.find("<rect class=\"labelBkg\"").expect(&a)..];
        let p = &a[a.find("<rect class=\"labelP\"").expect(&a)..];
        assert!(!a.contains("class=\"background\""), "{theme}: {a}");
        let (width, height) = (number(bkg, "width"), number(bkg, "height"));
        assert_eq!((number(p, "width"), number(p, "height")), (width, height));
        // One 24px line (16px, `line-height: 1.5`) in the 2px padding; the
        // text starts 2px in.
        assert_eq!(height, 28.0, "{theme}: {a}");
        assert!(a.contains("<tspan x=\"2\""), "{theme}: {a}");
        // The label group is centred on the padded box.
        assert!(
            a.contains(&format!("translate({},", crate::svg::common::number(-width / 2.0))),
            "{theme}: {a}"
        );
        // An empty label: the `div` only, without a box.
        let b = label(&svg, "B");
        assert!(
            b.contains("<rect class=\"labelBkg\" x=\"0\" y=\"0\" width=\"0\" height=\"0\"") && !b.contains("labelP"),
            "{theme}: {b}"
        );
        assert_eq!(value(bkg, " fill=\""), value(&rules, "#t .labelBkg{background-color:"), "{theme}");
        assert_eq!(
            value(p, " fill=\""),
            value(&rules, "#t .icon-shape p,#t .image-shape p{background-color:"),
            "{theme}"
        );
    }
    // Theme variables reach the boxes.
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"themeVariables": {"edgeLabelBackground": "#123456"}})));
    let svg = session.render_svg(source, "t").unwrap();
    let a = label(&svg, "A");
    assert_eq!(value(&a[a.find("<rect class=\"labelP\"").expect(&a)..], " fill=\""), "#123456", "{a}");
    // A label wider than the wrapping width (120, set: zonks' default lets
    // it grow) less the padding wraps onto lines of its own (as Mermaid
    // 12.2.0 draws it).
    session.initialize(Some(&json!({"flowchart": {"wrappingWidth": 120}})));
    let wrapped = "flowchart LR\n  A@{ icon: 'fa:bell', label: 'azure-container-app with more words' }\n";
    let svg = session.render_svg(wrapped, "t").unwrap();
    let a = label(&svg, "A");
    assert!(a.matches("<tspan x=").count() >= 2, "{a}");
    // Both boxes are the padded wrapped label (probed 120 × 67).
    for class in ["labelBkg", "labelP"] {
        let rect = &a[a.find(&format!("<rect class=\"{class}\"")).expect(&a)..];
        assert_eq!((number(rect, "width"), number(rect, "height")), (120.0, 67.0), "{a}");
    }
}

/// The `w` and `h` shape data (`assetWidth`, `assetHeight`) size an icon
/// shape's icon: `max(h ?? 48, w ?? 48)` square, the form around it and the
/// outer box with it (Mermaid 12.4.1's `icon`, `iconSquare`).
#[test]
fn icon_shape_asset_sizes_size_the_icon() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(None);
    let svg = session
        .render_svg("flowchart LR\n  A@{ icon: 'fa:bell', h: 64, label: 'Bell' }\n", "t")
        .unwrap();
    let node = &svg[svg.find("data-id=\"flowchart-A-").unwrap()..];
    // The icon's `<svg>` is 64 px, its invisible box 64 square.
    assert!(node.contains("width=\"64\" height=\"64\" viewBox="), "{node}");
    assert!(node.contains("d=\"M-32 -32 L32 -32 L32 32 L-32 32\""), "{node}");
    // The outer box: 64 + 8 + the padded label's 25 (one 21px line).
    assert!(node.contains("d=\"M-32 -48.5 L32 -48.5 L32 48.5 L-32 48.5\""), "{node}");
    // `iconSquare` adds the padding to the larger side (`w`).
    let svg = session
        .render_svg("flowchart LR\n  A@{ icon: 'fa:bell', form: 'square', w: 80, h: 30 }\n", "t")
        .unwrap();
    let node = &svg[svg.find("data-id=\"flowchart-A-").unwrap()..];
    assert!(node.contains("width=\"80\" height=\"80\" viewBox="), "{node}");
}

/// Image nodes (`@{ img: … }`) draw their image as an `<image>` above or
/// below the label, Mermaid 13's 80 px by default (`w`, `h` size it;
/// `constraint: on` keeps its aspect), with the source through
/// `checkImageUrl`'s rules: a refused one keeps its box, empty.
#[test]
fn image_nodes_draw_their_image() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(None);
    // Mermaid 13's documentation example.
    let source = "flowchart TD\n  A@{ img: \"https://mermaid.js.org/favicon.svg\", label: \"My example image label\", pos: \"t\", h: 60, constraint: \"on\" }\n";
    let svg = session.render_svg(source, "t").unwrap();
    let node = &svg[svg.find("data-id=\"flowchart-A-").unwrap()..];
    let image = &node[node.find("<image ").unwrap()..];
    let image = &image[..image.find('>').unwrap()];
    assert!(image.contains("href=\"https://mermaid.js.org/favicon.svg\""), "{image}");
    assert!(image.contains("width=\"80\" height=\"60\""), "{image}");
    assert!(image.contains("preserveAspectRatio=\"xMidYMid meet\""), "{image}");
    assert!(node.contains("My example image"), "{node}");
    // The label is on top: the image ends at the box's bottom edge.
    let label_at = node.find("class=\"label\"").unwrap();
    assert!(label_at < node.find("<image ").unwrap());
    // Without a label or a size: an 80 px square, stretched.
    let svg = session.render_svg("flowchart LR\n  A@{ img: 'pic.png' }\n", "t").unwrap();
    assert!(
        svg.contains("<image href=\"pic.png\" width=\"80\" height=\"80\" preserveAspectRatio=\"none\" transform=\"translate(-40,-40)\""),
        "{svg}"
    );
    // A refused source draws no image; the node keeps its size.
    for img in ["javascript:alert(1)", "data:image/svg+xml,<svg/>"] {
        let svg = session
            .render_svg(&format!("flowchart LR\n  A@{{ img: '{img}', label: 'x' }}\n"), "t")
            .unwrap();
        assert!(!svg.contains("<image"), "{svg}");
        assert!(svg.contains("class=\"image-shape default\""), "{svg}");
    }
}

/// Each `<p>` of an icon shape's label is padded (`.icon-shape p { padding:
/// 2px }`): two one-line paragraphs stack 2 × (21 + 4) px, each line 2px
/// into its own paragraph.
#[test]
fn icon_shape_labels_pad_every_paragraph() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(None);
    let source = "flowchart LR\n  A[\"`one\n\ntwo`\"]\n  A@{ icon: 'fa:bell' }\n";
    let svg = session.render_svg(source, "t").unwrap();
    let node = &svg[svg.find("data-id=\"flowchart-A-").unwrap()..];
    let label = &node[node.find("<g class=\"label\"").unwrap()..];
    let label = &label[..label.find("</g>").unwrap()];
    assert!(label.contains("class=\"labelP\" x=\"0\" y=\"0\""), "{label}");
    assert!(label.contains("height=\"50\""), "{label}");
    assert!(label.contains(" y=\"17.351\">") && label.contains(" y=\"42.351\">"), "{label}");
    // Written paragraphs are text (Mermaid 13): one paragraph.
    let svg = session
        .render_svg("flowchart LR\n  A@{ icon: 'fa:bell', label: '<p>a</p>b' }\n", "t")
        .unwrap();
    assert!(svg.contains("&lt;p&gt;a&lt;/p&gt;b"), "{svg}");
}

/// `htmlLabels: false` does not change an icon shape's label: labels are
/// laid out as HTML whatever `htmlLabels` says (docs/architecture.md,
/// "Labels"), so the icon shape draws its padded HTML label.
#[test]
fn icon_shape_labels_ignore_html_labels_false() {
    let source = "flowchart LR\n  A@{ icon: 'fa:bell', label: 'Bell' }\n";
    let render = |config: serde_json::Value| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&config));
        session.render_svg(source, "t").unwrap()
    };
    let html = render(json!({}));
    assert_eq!(render(json!({"htmlLabels": false})), html);
    assert_eq!(render(json!({"flowchart": {"htmlLabels": false}})), html);
}

/// Mermaid's detectors match a prefix, so a doubled `-beta` suffix detects
/// but no renderer takes it (an unsupported family, not an unknown diagram);
/// a head no detector matches is an unknown diagram.
#[test]
fn doubled_beta_suffixes_detect_but_do_not_render() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(None);
    for head in [
        "sankey-beta-beta",
        "xychart-beta-beta",
        "block-beta-beta",
        "packet-beta-beta",
        "architecture-beta-beta",
        "treemap-beta-beta",
        "radar-beta-beta",
        "venn-beta-beta",
        "pie-beta-beta",
        "mindmap-beta-beta",
    ] {
        let error = session.render_svg(head, "d").unwrap_err();
        assert_eq!(error.category, ErrorCategory::Unsupported, "{head}: {error:?}");
        assert!(
            error.message.contains(&format!("does not implement diagram family {head}")),
            "{head}: {error:?}"
        );
    }
    for head in ["usecaseDiagram", "vennx", "cynefinx"] {
        let error = session.render_svg(head, "d").unwrap_err();
        assert_eq!(error.category, ErrorCategory::UnknownDiagram, "{head}: {error:?}");
    }
}

#[test]
fn event_models_draw_their_title_above_the_lanes() {
    let render = |source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({})));
        session.render_svg(source, "em").unwrap()
    };
    let svg = render("eventmodeling\ntitle Orders #38; Payments\ntf 01 ui Cart\n");
    assert!(svg.contains(">Orders &amp; Payments</text>"), "{svg}");
    // The viewBox grows upwards to hold it; without a title nothing is added.
    let top = |svg: &str| -> f64 {
        let view = svg.split("viewBox=\"").nth(1).unwrap();
        view.split(' ').nth(1).unwrap().parse().unwrap()
    };
    let plain = render("eventmodeling\ntf 01 ui Cart\n");
    assert!(!plain.contains("em-title"));
    assert!(top(&svg) < top(&plain) - 20.0, "{svg}");
    let front = render("---\ntitle: From front matter\n---\neventmodeling\ntf 01 ui Cart\n");
    assert!(front.contains(">From front matter</text>"), "{front}");
}

/// Mermaid 12.4.1: a container listed inside itself, directly or through a
/// nested one, loses the nesting that would close the loop (class
/// diagrams: a namespace sharing a class's id is laid out as
/// `<id>-namespace`), and the diagram renders.
#[test]
fn containment_cycles_drop_the_closing_nesting() {
    let parents = |source: &str| {
        let (svg, inspection) = crate::inspect::capture(|| crate::render(source, "a"));
        svg.unwrap();
        let mut parents: Vec<String> = inspection.graphs[0]
            .nodes
            .iter()
            .filter_map(|n| n.parent.as_ref().map(|p| format!("{}<{p}", n.id)))
            .collect();
        parents.sort();
        parents
    };
    let groups = "  subgraph A\n    subgraph B\n      A\n    end\n  end\n  subgraph C\n    D\n  end\n  subgraph D\n    C\n  end\n";
    assert_eq!(parents(&format!("flowchart TD\n{groups}")), ["B<A", "C<D"]);
    // A collapsed subgraph hides its members but not the expanded
    // subgraph whose nesting under it was dropped.
    assert_eq!(
        parents("flowchart TD\nsubgraph C\n  D\n  x\nend\nsubgraph D\n  C\n  y\nend\nC@{ view: collapsed }"),
        ["C<D", "y<D"]
    );
    assert_eq!(
        parents("flowchart TD\nsubgraph A\n  a1\n  subgraph B\n    A\n    b1\n  end\nend\nB@{ view: collapsed }"),
        ["B<A", "a1<A"]
    );
    assert_eq!(parents(&format!("erDiagram\n{groups}  E ||--o{{ F : has\n")), ["B<A", "C<D"]);
    assert_eq!(
        parents("stateDiagram-v2\n  state Test {\n    [*] --> Thing\n    Test\n  }\n  state A {\n    state B {\n      A\n    }\n  }\n")
            .iter()
            .filter(|p| !p.contains("start"))
            .collect::<Vec<_>>(),
        ["B<A", "Thing<Test"]
    );
    assert_eq!(
        parents(
            "classDiagram\n  namespace A {\n    class A\n    class B\n  }\n  namespace C {\n    namespace D {\n      class C\n    }\n  }\n  A --> B\n"
        ),
        ["A<A-namespace", "B<A-namespace", "C.D<C-namespace", "C<C.D"]
    );
}

/// Only a source that is `error` draws the error diagram; anything after it
/// is no diagram.
#[test]
fn the_error_diagram_draws_the_dragon_and_the_versions() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(None);
    for source in ["      error\n", "ERROR", " error \n%% c\n"] {
        let svg = session.render_svg(source, "e").unwrap();
        assert!(svg.contains("href=\"data:image/png;base64,iVBOR"), "{svg}");
        assert!(svg.contains(">Syntax error in text</text>"), "{svg}");
        assert!(
            svg.contains(&format!(">zonks {} · Mermaid syntax 13.0.0</text>", env!("CARGO_PKG_VERSION"))),
            "{svg}"
        );
    }
    let error = session.render_svg("error\nfoo", "e").unwrap_err();
    assert_eq!(error.category, ErrorCategory::UnknownDiagram, "{error:?}");
}

/// Participant metadata as js-yaml reads it (Mermaid 12.4.1, probed): a
/// numeric type draws a participant, a non-finite one reads as null, a
/// numeric alias (which fails upstream) is drawn as its string with a warning.
#[test]
fn sequence_metadata_scalars_follow_js_yaml() {
    let render = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    for kind in ["0012", ".inf", "'actor'"] {
        render(&format!("sequenceDiagram\n  participant A@{{ \"type\": {kind} }}\n  A->>A: hi\n")).unwrap();
    }
    // Mermaid fails on a numeric alias (`t.match is not a function`); zonks
    // draws it as its string with a warning.
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = s
        .render_svg("sequenceDiagram\n  participant A@{ \"type\": \"actor\", \"alias\": 0012 }\n", "a")
        .unwrap();
    assert!(svg.contains(">12<"), "{svg}");
    let kinds: Vec<&str> = s.warnings().iter().map(|w| w.kind.as_str()).collect();
    assert_eq!(kinds, ["non-text-value"]);
    // An array alias is ignored (Mermaid 13): the id is drawn.
    let svg = render("sequenceDiagram\n  participant A@{ \"alias\": [1] }\n").unwrap();
    assert!(svg.contains(">A<"), "{svg}");
}

#[test]
fn numeric_flowchart_labels_render_with_a_warning() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = s.render_svg("flowchart TD\n  A@{ label: 0012 }\n", "a").unwrap();
    assert!(svg.contains(">12<"), "{svg}");
    let w = s.warnings();
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].kind.as_str(), "non-text-value");
    assert!(w[0].message.starts_with("shape data label 12 is a number"), "{}", w[0].message);
}

/// No edge route of fuzz-elk-random-452 crosses itself: the `n10` loop's
/// label, shifted off its neighbour's stubs, keeps its middle between the
/// loop's ports (jdi #104; it used to turn back across its first leg).
#[test]
fn a_loop_label_shifted_off_a_neighbour_keeps_its_loop_uncrossed() {
    let source = "flowchart RL\n  n0[n0 checkwwwwwww]\n  n1[n1 check retry routeww]\n  n2(n2 data load datawwwwwwww)\n  n3(n3 routewwww)\n  n4[n4 loadwwwwwwww]\n  n5(n5 datawww)\n  n6(n6 x datawwwwwwwwwww)\n  n7([n7 load storewwwwwwwww])\n  n8[[n8 x datawww]]\n  n9(n9 route routewwwwwww)\n  n10(n10 check loadwwwwwwwww)\n  n11(n11 load storewwwwwww)\n  n0 --- n0\n  n6 ---|route retry checkwwwwwwwwwww| n6\n  n6 -->|data x store retry store check parse parse route check| n1\n  n10 --> n7\n  n6 ==>|checkwwwwwwwww| n1\n  n10 --> n7\n  n8 --- n1\n  n10 ---|x retry datawwwwwww| n10\n  n0 ==> n9\n  n0 -->|retrywwwwwwwww| n11\n  n1 --> n2\n  n6 ==>|send x store load route send x data| n6\n  n5 --- n1\n  n10 ==> n10\n  n3 --> n9\n  n2 ==> n8\n  n0 --> n0\n  n1 --> n5\n  n10 ==>|retry| n9\n  n7 ==>|load parse sendwwwwwwww| n7\n  n11 --> n4\n  n7 -.-> n7\n";
    assert_no_self_crossings(source, 22);
}

/// Every one of the `expected` routes of `source`'s flowchart is free of
/// self-crossings.
fn assert_no_self_crossings(source: &str, expected: usize) {
    let svg = EngineSession::new(crate::fonts::default()).render_svg(source, "a").unwrap();
    // The corners of an `M`/`L`/`Q` path (a rounded corner's control point).
    let points = |d: &str| {
        let tokens: Vec<&str> = d
            .split(|c: char| c == ',' || c.is_ascii_whitespace() || "MLQ".contains(c))
            .filter(|t| !t.is_empty())
            .collect();
        let values: Vec<f64> = tokens.iter().map(|t| t.parse().unwrap()).collect();
        values.chunks(2).map(|p| zonks_flow::geometry::Point::new(p[0], p[1])).collect::<Vec<_>>()
    };
    let mut routes = 0;
    for path in svg.split("<path").skip(1).filter(|p| p.contains("flowchart-link")) {
        let d = &path[path.find(" d=\"").unwrap() + 4..];
        let route = points(&d[..d.find('"').unwrap()]);
        assert_eq!(zonks_flow::geometry::self_crossings(&route), 0, "{path}");
        routes += 1;
    }
    assert_eq!(routes, expected);
}

#[test]
fn a_loop_returns_round_its_label_not_through_its_own_stub() {
    // fuzz-elk-random-765: `n8 ---|sendwwwwww| n8`'s return leg passed
    // through its own source stub; a slide then drew it through its label.
    let source = "flowchart TD\n  n0[[n0 x data]]\n  n1(n1 route load retry retry load retry data route store check check send)\n  n2\n  n3\n  n4[[n4 route xwwwww]]\n  n5([n5 parse parseww])\n  n6\n  n7(n7 load checkwwwww)\n  n8(n8 store load load)\n  n9([n9 send loadwwwwwwwwwwww])\n  n10(n10 data load routewwwwwwwwwww)\n  n11\n  n12{n12 load xwwwwwwwwww}\n  n13([n13 routewwwwwwww])\n  n14([n14 x checkwwwwwwwwwww])\n  n15[n15 send sendww]\n  n16{n16 parse parse retry}\n  n17\n  n18([n18 xwwwwwwwwww])\n  n19[[n19 parse route parsewww]]\n  n20([n20 sendwwwwwwwwwwww])\n  n3 ==> n18\n  n11 -->|data check routewwwwwww| n5\n  n18 --> n13\n  n8 ==> n1\n  n0 ==> n4\n  n1 -.-> n13\n  n20 --- n20\n  n3 ==> n19\n  n10 -.-> n11\n  n11 ==>|routewwwwwww| n5\n  n5 --> n2\n  n8 ---|sendwwwwww| n8\n  n18 --- n8\n  n16 ==> n19\n  n8 --> n8\n  n5 --> n1\n  n17 ==> n4\n  n5 --> n17\n  n1 ==>|data parse| n5\n  n17 -.-> n12\n  n1 --> n4\n  n6 --> n4\n  n4 --> n19\n  n0 --> n4\n  n6 -.-> n14\n  n5 --> n2\n  n17 --- n20\n  n0 --- n6\n  n10 -->|checkwww| n20\n  n14 -.-> n0\n  n15 --> n10\n  n10 ==>|parse load xww| n14\n  n19 --- n19\n";
    assert_no_self_crossings(source, 33);
}

#[test]
fn a_group_to_member_link_keeps_its_route_uncrossed() {
    // regressions/flowchart/mermaid-12.4-grid-dev-routing-group-member
    // (jdi #107): the group's border dock lies 44 from its member's, closer
    // than their stubs reach together, and a quarter off its line (the two
    // sides' port bounds); the stubs ran past each other, so `G --> M`
    // turned back across its own source run.
    let source = "---\nconfig:\n  layout: grid\n  grid:\n    rowGap: 72\n    columnGap: 96\n---\nflowchart TB\n  subgraph G[\"Group\"]\n    M[\"Member\"]@{ row: 1, column: 1 }\n  end\n  G@{ row: 1, column: 1 }\n  O[\"Outside\"]@{ row: 2, column: 4 }\n\n  G --> M\n  M --> G\n  M -->|<b>very long HTML label that must detour cleanly</b>| O\n";
    assert_no_self_crossings(source, 3);
}

/// An unreadable pie font size warns and takes its default (jdi #72).
#[test]
fn pie_font_sizes_warn_when_unreadable() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"themeVariables": {"pieLegendTextSize": "big", "pieTitleTextSize": "30px"}})));
    let svg = s.render_svg("pie title T\n\"a\": 1\n", "p").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let legend = doc.descendants().find(|n| n.attribute("class") == Some("legend")).unwrap();
    let legend = legend.descendants().find(|n| n.has_tag_name("text")).unwrap();
    assert_eq!(legend.attribute("font-size"), Some("17px"), "{svg}");
    let messages: Vec<&str> = s.warnings().iter().map(|w| w.message.as_str()).collect();
    assert_eq!(
        messages,
        ["themeVariables.pieLegendTextSize `big` is not a size; it is ignored and the theme's own value is used"]
    );
}

#[test]
fn hebrew_and_arabic_labels_render_in_logical_order_with_a_supplied_font() {
    let fonts = crate::fonts::FontSet::new(vec![include_bytes!("../../../fixtures/fonts/DejaVuSans.ttf").to_vec()]);
    let mut s = EngineSession::new(fonts);
    s.initialize(Some(&json!({"fontFamily": "DejaVu Sans"})));
    let svg = s
        .render_svg(
            "flowchart LR\n  A[\"שלום עולם\"] --> B[\"مرحبا بالعالم\"]\n  B --> C[\"السعر 250 دينار\"]\n",
            "rtl",
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    // Logical order: the viewer applies the bidi algorithm to each line.
    for label in ["שלום עולם", "مرحبا بالعالم", "السعر 250 دينار"] {
        assert!(svg.contains(&format!("{label}</tspan>")), "{svg}");
    }
}

/// Mermaid's JS artefacts of an undefined `cssClasses` (`node undefined`,
/// `cluster undefined`) and of `lastCreated.name` / `lastDestroyed.name`
/// on a string are left out by the maintainer's decision.
#[test]
fn no_undefined_artefacts_in_classes_or_participant_errors() {
    let render = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        s.render_svg(source, "a").map_err(|e| e.message)
    };
    let classes = |svg: &str| -> Vec<String> { svg.split("class=\"").skip(1).map(|s| s[..s.find('"').unwrap()].to_owned()).collect() };
    let kanban = render("kanban\n  todo[Todo]\n    a[A]\n  done[Done]\n").unwrap();
    let class = render("classDiagram\nnamespace N {\nclass A\n}\nnote for A \"hi\"\nA ()-- B\n").unwrap();
    for svg in [&kanban, &class] {
        for c in classes(svg) {
            assert!(!c.split(' ').any(|t| t == "undefined"), "{c:?}");
            assert!(!c.starts_with(' ') && !c.ends_with(' ') && !c.contains("  "), "{c:?}");
        }
    }
    let kanban = classes(&kanban);
    assert!(kanban.iter().any(|c| c == "node"), "{kanban:?}");
    assert!(kanban.iter().any(|c| c == "cluster section-1"), "{kanban:?}");
    assert!(kanban.iter().any(|c| c == "cluster section-2"), "{kanban:?}");
    let class = classes(&class);
    assert!(class.iter().any(|c| c == "cluster"), "{class:?}");
    assert_eq!(class.iter().filter(|c| *c == "node").count(), 2, "{class:?}");
    // The participant the declaration named, not `undefined`.
    let e = render("sequenceDiagram\nA->>B: hi\ndestroy Bo\nB->>A: ok\n").unwrap_err();
    assert!(
        e.contains("The destroyed participant Bo does not have an associated destroying message"),
        "{e}"
    );
    let e = render("sequenceDiagram\ncreate actor D as Donald\nA->>B: hi\n").unwrap_err();
    assert!(
        e.contains("The created participant D does not have an associated creating message"),
        "{e}"
    );
}

/// Under every theme, dark ones included, the journey and timeline titles and
/// the class-diagram notes are drawn in the theme's text colours. The titles
/// carry no fill of their own and take the diagram's `fill: textColor`: an
/// empty `fill=""` (Mermaid's journey title, jdi #470) is ignored by browsers
/// but painted black by resvg. A class note's text takes `noteTextColor`
/// over `.label text` (the class text colour, light on a dark theme's light
/// note; jdi #469). The colours are compared with the rules of the
/// family's stylesheet rules (`family_rules`), which the painter writes as
/// attributes.
#[test]
fn titles_and_class_notes_take_the_theme_text_colours() {
    let value = |svg: &str, rule: &str| -> String {
        let at = svg.find(rule).unwrap_or_else(|| panic!("{rule}: {svg}")) + rule.len();
        svg[at..].split([';', '}']).next().unwrap().to_owned()
    };
    let title = |svg: &str, text: &str| -> String {
        let end = svg.find(&format!(">{text}</text>")).unwrap_or_else(|| panic!("{text}: {svg}"));
        svg[svg[..end].rfind("<text").unwrap()..end].to_owned()
    };
    let mut dark = 0;
    for theme in crate::theme::names() {
        let vars = crate::theme::variables(theme, None).unwrap().unwrap();
        let color = |key: &str| vars[key].as_str().unwrap_or_else(|| panic!("{theme} {key}")).to_owned();
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({"theme": theme})));
        for (source, text) in [
            ("journey\n  title My day\n  section Go\n    Make tea: 5: Me\n", "My day"),
            ("timeline\n  title Boot sequence\n  section A\n    x : y\n", "Boot sequence"),
        ] {
            let svg = session.render_svg(source, "t").unwrap();
            let element = title(&svg, text);
            assert!(!element.contains(" fill="), "{theme}: {element}");
            // The SVG itself carries the text colour.
            let doc = roxmltree::Document::parse(&svg).unwrap();
            assert_eq!(doc.root_element().attribute("fill"), Some(color("textColor").as_str()), "{theme} {text}");
        }
        let class = "classDiagram\n  class A\n  note for A \"hello note\"\n";
        let svg = session.render_svg(class, "t").unwrap();
        let rules = family_rules(&json!({"theme": theme}), class, "t");
        let label = value(&rules, "#t .label text{fill:");
        let note = value(&rules, "#t .noteLabel text{fill:");
        assert_eq!(note, value(&rules, "#t .noteLabel .nodeLabel,#t .noteLabel .edgeLabel{color:"), "{theme}");
        // Equal specificity: the later rule wins, and the note's text is
        // painted in it.
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let group = doc.descendants().find(|n| n.attribute("class") == Some("label noteLabel"));
        let text = group.and_then(|g| g.descendants().find(|n| n.has_tag_name("text"))).expect(&svg);
        assert_eq!(
            (text.attribute("fill"), text.attribute("color")),
            (Some(note.as_str()), Some(note.as_str())),
            "{theme}"
        );
        if theme.contains("dark") {
            dark += 1;
            assert_ne!(note, label, "{theme}: the note text is not the class text colour");
        }
    }
    assert_eq!(dark, 12);
}

#[test]
fn bare_headers_render_as_their_beta_forms() {
    // Mermaid 13 drops `-beta` from these headers (D946, D812); the bare
    // word stays an ordinary name after the header.
    let cases = [
        ("usecase", "usecase-beta", "\nactor usecase\nL(Login)\nusecase --> L\n"),
        ("venn", "venn-beta", "\nset venn\nset B\nunion venn, B\n"),
        ("radar", "radar-beta", "\naxis radar, b, c\ncurve x{1, 2, 3}\n"),
        ("radar:", "radar-beta:", "\naxis radar, b, c\ncurve x{1, 2, 3}\n"),
        ("wardley", "wardley-beta", "\ncomponent wardley [0.5, 0.5]\n"),
        ("treeView", "treeView-beta", "\ntreeView\n  a\n"),
        ("swimlane", "swimlane-beta", " LR\nswimlane --> B\n"),
        ("architecture", "architecture-beta", "\nservice architecture(server)[A]\n"),
        ("cynefin", "cynefin-beta", "\ncomplex \"a\"\n"),
        ("cynefin:", "cynefin-beta:", "\ncomplex \"a\"\n"),
        ("railroad", "railroad-beta", "\nrailroad = terminal(\"a\");\n"),
        ("railroad-ebnf", "railroad-ebnf-beta", "\nrailroad ::= \"a\" ;\n"),
        ("railroad-abnf", "railroad-abnf-beta", "\nrailroad = \"a\" ;\n"),
        ("railroad-peg", "railroad-peg-beta", "\nrailroad <- \"a\" ;\n"),
    ];
    let mut session = EngineSession::new(crate::fonts::default());
    for (bare, beta, body) in cases {
        let want = session
            .render_svg(&format!("{beta}{body}"), "m")
            .unwrap_or_else(|e| panic!("{beta}: {e}"));
        let got = session
            .render_svg(&format!("{bare}{body}"), "m")
            .unwrap_or_else(|e| panic!("{bare}: {e}"));
        assert_eq!(got, want, "{bare}");
    }
}

/// Block edges draw with `flowchart.curve` as Mermaid 12.4.1's `insertEdge`
/// does: every named curve renders, an unknown one draws as `basis`
/// (jdi #693).
#[test]
fn block_edges_take_every_flowchart_curve() {
    let render = |curve: Value| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({"flowchart": {"curve": curve}})));
        let svg = session
            .render_svg("block-beta\n  columns 3\n  a space b\n  a --> b\n", "x")
            .unwrap_or_else(|e| panic!("{curve}: {e}"));
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let path = doc
            .descendants()
            .find(|n| n.attribute("class").is_some_and(|c| c.contains("flowchart-link")))
            .unwrap_or_else(|| panic!("{curve}: no edge"));
        path.attribute("d").unwrap().to_owned()
    };
    let basis = render(json!("basis"));
    for curve in [
        "linear",
        "rounded",
        "step",
        "stepAfter",
        "stepBefore",
        "natural",
        "cardinal",
        "monotoneX",
        "bumpY",
    ] {
        let d = render(json!(curve));
        assert!(!d.is_empty(), "{curve}");
        if curve == "linear" {
            assert!(!d.contains('C'), "{curve}: {d}");
        }
    }
    assert_eq!(render(json!("bogus")), basis);
    assert_eq!(render(json!(3)), basis);
}

/// Mermaid 13 renders sequence input 12.4.1 failed on: an activation of a
/// participant nothing declares is left out with a warning; `links` and
/// `properties` that are JSON but no object merge by index (or nothing);
/// `details` reads nothing.
#[test]
fn sequence_draws_what_mermaid_13_draws_with_a_fallback() {
    let mut s = EngineSession::new(crate::fonts::default());
    let svg = s
        .render_svg(
            "sequenceDiagram\nA->>B: hi\nactivate C\ndeactivate C\ncreate participant D\nA->>D: new\n",
            "u",
        )
        .unwrap();
    let warnings: Vec<String> = s.warnings().iter().map(ToString::to_string).collect();
    assert!(warnings.iter().any(|w| w.contains("undeclared sequence participants: C")), "{warnings:?}");
    // The creation still binds to its message after the dropped rows.
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let top_y = |name: &str| {
        doc.descendants()
            .find(|n| n.attribute("name") == Some(name) && n.attribute("class").is_some_and(|c| c.contains("actor-top")))
            .and_then(|n| n.attribute("y")?.parse::<f64>().ok())
            .unwrap()
    };
    assert!(top_y("D") > top_y("A"));
    for source in [
        "sequenceDiagram\nA->>B: hi\nlinks A: [\"https://a.example\"]\n",
        "sequenceDiagram\nA->>B: hi\nproperties A: \"x\"\n",
        "sequenceDiagram\nA->>B: hi\nlinks A: 5\n",
        "sequenceDiagram\nA->>B: hi\ndetails A: x\n",
        // Empty blocks draw a frame across the participants.
        "sequenceDiagram\nA->>B: hi\nloop empty\nend\nrect rgb(0, 0, 255)\nend\nalt x\nelse y\nend\nB->>A: back\n",
        "sequenceDiagram\nloop alone\nend\n",
        // Properties Mermaid 13 does not read: an icon, a class that is no text.
        "sequenceDiagram\nA->>B: hi\nproperties A: {\"icon\": \"https://e.com/i.png\", \"class\": 5}\n",
        // An alias that is not text is ignored.
        "sequenceDiagram\nparticipant A@{ \"alias\": [1] }\nA->>A: x\n",
        // Mermaid 13 keys participants in a `Map`: `__proto__` is a name.
        "sequenceDiagram\nparticipant __proto__\n__proto__->>B: hi\nactivate __proto__\ndeactivate __proto__\n",
    ] {
        s.render_svg(source, "m").unwrap_or_else(|e| panic!("{source}: {e}"));
    }
    // The empty loop's frame reaches from the first participant to the last.
    let svg = s.render_svg("sequenceDiagram\nA->>B: hi\nloop empty\nend\n", "e").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let top = doc.descendants().find(|n| n.attribute("class") == Some("loopLine")).unwrap();
    let x = |k: &str| top.attribute(k).unwrap().parse::<f64>().unwrap();
    assert!(x("x1") <= 0.0 && x("x2") >= 350.0, "{svg}");
}

/// Mermaid 13: the frames of blocks without messages lie inside the
/// `viewBox`, also without participants, where a title breaks between its
/// words.
#[test]
fn empty_sequence_frames_are_not_clipped() {
    let mut s = EngineSession::new(crate::fonts::default());
    for source in [
        "sequenceDiagram\nloop Every minute\nend\n",
        "sequenceDiagram\nloop outer\nopt inner\nend\nend\n",
        "sequenceDiagram\ncritical one\noption another\nend\nbreak done\nend\n",
        "sequenceDiagram\nalt x\nelse y\nend\n",
        "sequenceDiagram\nrect rgb(200, 200, 200)\nend\n",
        "sequenceDiagram\nparticipant A\nloop Every minute of the day\nend\n",
        "---\nconfig:\n  sequence:\n    mirrorActors: false\n---\nsequenceDiagram\nparticipant A\nA->>A: hi\npar p\nand q\nend\n",
    ] {
        let svg = s.render_svg(source, "e").unwrap_or_else(|e| panic!("{source}: {e}"));
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let view: Vec<f64> = doc
            .root_element()
            .attribute("viewBox")
            .unwrap()
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect();
        let (x0, y0, x1, y1) = (view[0], view[1], view[0] + view[2], view[1] + view[3]);
        let mut frames = 0;
        for n in doc.descendants() {
            let v = |k: &str| n.attribute(k).unwrap().parse::<f64>().unwrap();
            let (left, top, right, bottom) = match n.attribute("class") {
                Some("loopLine") => (v("x1"), v("y1"), v("x2"), v("y2")),
                Some("rect") => (v("x"), v("y"), v("x") + v("width"), v("y") + v("height")),
                _ => continue,
            };
            frames += 1;
            assert!(left >= x0 && top >= y0 && right <= x1 && bottom <= y1, "{source}: {svg}");
        }
        assert!(frames > 0, "{source}: {svg}");
    }
    let svg = s.render_svg("sequenceDiagram\nloop Every minute\nend\n", "e").unwrap();
    assert!(svg.contains(">[Every<") && svg.contains(">minute]<"), "{svg}");
}

/// Mermaid 13: a leaf's class attribute ends with its class (D403, no
/// stray `x`), and section fills cycle through slots 1 to 12 so the 13th
/// section is not transparent (D612).
#[test]
fn treemap_leaf_classes_and_section_fills_follow_mermaid_13() {
    let mut s = EngineSession::new(crate::fonts::default());
    let svg = s
        .render_svg("treemap-beta\n\"S\"\n  \"a\": 10:::cc\n\"b\": 1\nclassDef cc fill:red\n", "a")
        .unwrap();
    assert!(svg.contains("class=\"treemapNode treemapLeafGroup leaf0 cc\""), "{svg}");
    assert!(svg.contains("class=\"treemapNode treemapLeafGroup leaf1\""), "{svg}");
    let source: String = std::iter::once("treemap-beta\n".to_owned())
        .chain((0..13).map(|i| format!("\"S{i}\"\n  \"l{i}\": 1\n")))
        .collect();
    let svg = s.render_svg(&source, "a").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let fills: Vec<&str> = doc
        .descendants()
        .filter(|n| n.attribute("class").is_some_and(|c| c.starts_with("treemapSection section")))
        .map(|n| n.attribute("fill").unwrap())
        .collect();
    assert_eq!(fills.len(), 14, "{fills:?}");
    // The hidden root keeps `transparent`; the 13th section takes the first section's colour.
    assert_eq!(fills[0], "transparent");
    assert!(fills[1..].iter().all(|f| *f != "transparent"), "{fills:?}");
    assert_eq!(fills[13], fills[1]);
}

/// A treemap whose only leaf is `NaN` (`.`) draws without boxes instead of
/// failing (Mermaid 13, D402); a `NaN` leaf prints no value.
#[test]
fn treemap_nan_leaves_take_no_area() {
    let mut s = EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("treemap\n\"a\": .\n", "a").unwrap();
    assert!(!svg.contains("NaN"), "{svg}");
    let svg = s.render_svg("treemap\n\"S\"\n  \"a\": .\n  \"b\": 2\n", "a").unwrap();
    assert!(!svg.contains("NaN"), "{svg}");
}

/// A pie never draws NaN or Infinity (Mermaid 13, D226): a value too large
/// for a double is left out with a warning, values whose sum overflows
/// still share the pie, and a zero sum draws the circle and the legend.
#[test]
fn pie_values_never_draw_nan() {
    let mut s = EngineSession::new(crate::fonts::default());
    let huge = "9".repeat(400);
    let svg = s.render_svg(&format!("pie\n\"a\": {huge}\n\"b\": 1\n"), "p").unwrap();
    assert!(!svg.contains("NaN") && !svg.contains("Infinity"), "{svg}");
    assert!(svg.contains(">100%</text>") && !svg.contains(">a</text>"), "{svg}");
    assert_eq!(
        s.warnings()[0].message,
        "\"a\" has a value too large to draw: the section is left out. Slice values must be below 1.8e308."
    );
    let max = format!("17{}", "0".repeat(307));
    let svg = s.render_svg(&format!("pie showData\n\"a\": {max}\n\"b\": {max}\n"), "p").unwrap();
    assert!(!svg.contains("NaN") && !svg.contains("Infinity"), "{svg}");
    assert_eq!(svg.matches(">50%</text>").count(), 2, "{svg}");
    let svg = s.render_svg("pie\n\"a\": 0\n\"b\": 0\n", "p").unwrap();
    assert!(
        !svg.contains("NaN") && svg.contains("pieOuterCircle") && svg.contains(">b</text>"),
        "{svg}"
    );
}

/// The `state` shape in a flowchart is the `rounded` one (Mermaid 13).
#[test]
fn flowchart_state_shape_is_the_rounded_one() {
    let render = |shape: &str| {
        noto_sans()
            .render_svg(&format!("flowchart LR\n  a@{{shape: {shape}, label: \"Published\"}} --> b\n"), "a")
            .unwrap()
    };
    assert_eq!(render("state"), render("rounded"));
}

/// A wardley stage's second name follows its `/` even when it is empty
/// (Mermaid 13).
#[test]
fn wardley_stages_keep_an_empty_second_name() {
    let render = |stage: &str| {
        noto_sans()
            .render_svg(&format!("wardley-beta\n  evolution {stage} -> \"End\"\n  component A [0.5, 0.5]\n"), "a")
            .unwrap()
    };
    assert!(render("\"Genesis\" / \"\"").contains(">Genesis / <"));
    assert!(render("\"Genesis\"").contains(">Genesis<"));
}

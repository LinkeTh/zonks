//! Per-family edge cases.
use super::*;

#[test]
fn usecase_renders_well_formed_xml_and_rejects_unrepresentable_input() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = session.render_svg("usecase-beta\nA(A)", "uc").unwrap();
    roxmltree::Document::parse(&svg).unwrap();
    // Characters XML cannot represent and colliding DOM ids fail
    // explicitly.
    for source in ["usecase-beta\naccTitle: x\u{1}y\nA(A)", "usecase-beta\nA(Alpha)\n_A(Other)"] {
        assert!(session.render_svg(source, "uc").is_err(), "{source:?}");
    }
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
    for source in [
        "sequenceDiagram\nloop empty\nend\n",
        "sequenceDiagram\nparticipant A@{ \"alias\": 123 }\nA->>A: x\n",
        "sequenceDiagram\n__proto__->>B: hi\n",
    ] {
        assert!(s.render_svg(source, "a").is_err(), "{source}");
    }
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
    // Entity placeholders are decoded to their characters.
    let svg = s.render_svg("sequenceDiagram\nA->>B: #35; x\n", "a").unwrap();
    assert!(svg.contains("># x<") && !svg.contains('\u{fb02}'), "{svg}");
    // Lifeline ids count per render, whatever failed before.
    let mut s = session(json!({"fontFamily": "courier", "sequence": {"hideUnusedParticipants": true}}));
    // Fails in the popup, after the actors are drawn.
    let error = s
        .render_svg("sequenceDiagram\nparticipant U\nA->>B: hi\nlinks A: {\"x\": 1}\n", "a")
        .unwrap_err();
    assert!(error.message.contains("actor links that are not text"), "{}", error.message);
    let svg = s.render_svg("sequenceDiagram\nA->>B: hi\n", "b").unwrap();
    assert!(svg.contains("id=\"b-actor0\""), "{svg}");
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
    assert!(
        svg.contains("style=\"fill:red !important;rx:12px !important;ry:12px !important\""),
        "{svg}"
    );
    // `setConf`: `c4.fontSize` replaces the message font size.
    let svg = render(json!({"fontFamily": "courier", "c4": {"fontSize": 30}}), base);
    assert!(svg.contains("font-size: 30px"), "{svg}");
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
    // A paragraph's style applies wherever it stands among its attributes.
    let mut p = |attrs: &str| s.render_svg(&format!("flowchart TD\n  A[\"<p {attrs}>x</p>\"]\n"), "a").unwrap();
    assert_eq!(p("lang='en' style='margin-top:30px'"), p("style='margin-top:30px' lang='en'"));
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
    assert!(svg.contains(">send<") && svg.contains(">[<tspan") && svg.contains(">]</tspan>"), "{svg}");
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

/// A front matter title of a family that draws none is ignored.
#[test]
fn front_matter_titles_are_ignored_where_not_drawn() {
    for body in [
        "block-beta\na b\n",
        "kanban\n  Todo\n    a[A]\n",
        "ishikawa-beta\n  Effect\n    Cause\n",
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
    let svg = render(json!({"themeVariables": {"pieLegendTextSize": "big", "pieTitleTextSize": "20"}}), pie);
    assert!(
        svg.contains("font-size:17px") && svg.contains("font-size:20px") && !svg.contains("big"),
        "{svg}"
    );
    let git = "gitGraph\n  commit\n  branch b\n  commit tag: \"t\"\n";
    let svg = render(
        json!({"themeVariables": {"fontSize": "big", "commitLabelFontSize": "x", "tagLabelFontSize": "x"}}),
        git,
    );
    assert!(svg.contains("font-size:16px;") && svg.contains(".tag-label{font-size:10px;"), "{svg}");
    let svg = render(
        json!({"themeVariables": {"treeView": {"labelFontSize": "0px"}}}),
        "treeView-beta\n file\n",
    );
    assert!(svg.contains("treeView-node-label{font-size:16px;"), "{svg}");
    // A unitless numeric actor font size is pixels.
    let seq = "sequenceDiagram\nA->>B: hi\nlinks A: {\"x\": \"https://e.com\"}\n";
    assert_eq!(
        render(json!({"sequence": {"actorFontSize": "16"}}), seq),
        render(json!({"sequence": {"actorFontSize": 16}}), seq)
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
            courier.clone(),
            "xychart\n  x-axis [a, b, c]\n  bar [1, 2]\n",
            "fewer values than categories",
        ),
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
    // An empty pie: the legend width is `Math.max()`, -Infinity, so the
    // title alone sizes the view box.
    for position in ["right", "left"] {
        let svg = render(json!({"fontFamily": "courier", "pie": {"legendPosition": position}}), "pie\n").unwrap();
        assert!(svg.contains("viewBox=\"0 0 225 450\"") && !svg.contains("Infinity"), "{svg}");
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
    // No accessibility markup: the timeline db does not expose it.
    let svg = render(courier.clone(), "timeline\n  accTitle: T\n  2020 : a\n").unwrap();
    assert!(!svg.contains("aria-labelledby"), "{svg}");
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
    // Object.prototype member names as set identifiers.
    for id in ["__proto__", "constructor", "toString"] {
        let e = s.render_svg(&format!("venn-beta\n  set {id}\n"), "e").unwrap_err();
        assert!(format!("{e:?}").contains("Object.prototype"), "{id}: {e:?}");
    }
    // Style values reach CSSOM's setProperty: no injected declarations.
    for style in ["stroke-width:\"1; fill:blue\"", "fill-opacity:0.50", "stroke-width:\"url(x)\""] {
        let e = s.render_svg(&format!("venn-beta\n  set A\n  style A {style}\n"), "f").unwrap_err();
        assert!(format!("{e:?}").contains("venn style"), "{style}: {e:?}");
    }
    // A repeated property takes the last value.
    let svg = s.render_svg("venn-beta\n  set A\n  style A fill:red,fill:blue\n", "g").unwrap();
    assert!(svg.contains("fill: blue"), "{svg}");
    assert!(!svg.contains("fill: red"), "{svg}");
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
    // Unlike Mermaid, the stylesheet stays, so the theme's annotation fill applies.
    let source = "wardley-beta\n  annotation 1,[0.5, 0.5] \"Wide annotation text\"\n  annotations [0.1, 0.9]\n";
    let svg = render(json!({"themeVariables": {"wardley": {"annotationFill": "#123456"}}}), source).unwrap();
    assert!(svg.contains(".wardley-annotations-box rect{fill:#123456;"), "{svg}");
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
    // Element ids carry the diagram's id and count per render.
    let first = s.render_svg(base, "a").unwrap();
    let second = s.render_svg(base, "b").unwrap();
    assert!(first.contains("id=\"a-node-1\""), "{first}");
    assert!(second.contains("id=\"b-node-1\""), "{second}");
    let e = s.render_svg("sankey-beta\nA,B,x\n", "c").unwrap_err();
    assert!(format!("{e:?}").contains("non-numeric Sankey value"), "{e:?}");
    // Unknown or mistyped settings are the defaults.
    s.initialize(Some(
        &json!({"fontFamily": "courier", "sankey": {"nodeAlignment": "middle", "width": "x", "nodeColors": {"A": 1}}}),
    ));
    let svg = s.render_svg(base, "d").unwrap();
    assert!(svg.contains("viewBox=\"0 0 600 ") && !svg.contains("NaN"), "{svg}");
    s.initialize(Some(&json!({"fontFamily": "courier", "sankey": {"nodeWidth": -10}})));
    let e = s.render_svg(base, "e").unwrap_err();
    assert!(format!("{e:?}").contains("negative width"), "{e:?}");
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
    let e = render(courier.clone(), "journey\n  section S\n    T: 3: 12\n").unwrap_err();
    assert!(e.contains("array indices"), "{e}");
    render(courier, task).unwrap();
    // Any other text placement draws tspans; mistyped settings are the defaults.
    let fallback = json!({"fontFamily": "courier", "journey": {"textPlacement": "old", "boxTextMargin": [], "titleFontSize": []}});
    render(fallback, "journey\n  title T\n  section S\n    T: 3: Me\n").unwrap();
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
            "treemap-beta\n\"A\": 1:::big\nclassDef big font-size:30px\n",
            "label styles other than color",
        ),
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
    // (Mermaid 12.4.1: `viewBox="2 27 1012.015625 371"`).
    let svg = render(
        json!({}),
        "treemap-beta\n\"Big\"\n  \"x\": 100000\n\"Tiny Section With Long Name\"\n  \"y\": 1000\n",
    )
    .unwrap();
    assert!(svg.contains(">...</text>") && svg.contains("viewBox=\"2 27 1012.0"), "{svg}");
    // A title moves the container down by 30px; accessibility statements
    // label the SVG; an empty treemap draws its root as one leaf.
    let svg = render(courier.clone(), "treemap-beta\ntitle Budget\naccTitle: T\naccDescr: D\n\"A\": 1\n").unwrap();
    assert!(svg.contains(">Budget</text><g transform=\"translate(0, 30)\""), "{svg}");
    assert!(
        svg.contains("<title id=\"chart-title-a\">T</title><desc id=\"chart-desc-a\">D</desc>"),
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
    // Dollar formats evaluate their specifier per value: no fallback.
    let e = render(
        json!({"fontFamily": "courier", "treemap": {"valueFormat": "$%%"}}),
        "treemap-beta\n\"R\"\n  \"A\": 1500\n",
    )
    .unwrap_err();
    assert!(e.contains("invalid format"), "{e}");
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
    // Priorities: unknown ones draw the bar without a colour.
    let svg = api(courier.clone(), "kanban\n  a[A]\n    b[B]@{ priority: Urgent }\n").unwrap();
    assert!(svg.contains("stroke-width=\"4\"></line>"), "{svg}");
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
    assert!(svg.contains("<a class=\"kanban-ticket-link\"><g"), "{svg}");
    assert!(!svg.contains("javascript"), "{svg}");
    // js-yaml treats `0123` as a number while the diagram YAML reader keeps its spelling.
    let e = api(courier.clone(), "kanban\n  a[A]\n    b[B]@{ ticket: 0123 }\n").unwrap_err();
    assert!(e.contains("js-yaml"), "{e}");
    // Sections sharing an id: `getData` lists the item under each, each
    // section inserts both copies, and a second insertion keeps the
    // first height (56) and adds the ticket again (68).
    let svg = api(courier.clone(), "kanban\n  a[A]\n    b[B]@{ ticket: MC-1 }\n  a[A again]\n").unwrap();
    assert_eq!(svg.matches("height=\"56\"></rect>").count(), 2, "{svg}");
    assert_eq!(svg.matches("height=\"68\"></rect>").count(), 2, "{svg}");
    // The final DOMPurify pass trims classes and links and drops the
    // target.
    let strict = api(
        json!({"fontFamily": "courier", "kanban": {"ticketBaseUrl": "https://x/#TICKET#"}}),
        "kanban\n  a[A]\n    b[B]@{ ticket: 'MC-1 ' }\n",
    )
    .unwrap();
    assert!(strict.contains("class=\"node undefined\""), "{strict}");
    assert!(strict.contains("xlink:href=\"https://x/MC-1\">"), "{strict}");
    // `insertLabel` ignores `markdownAutoWrap: false`: the assignee
    // keeps ordinary spaces.
    let svg = api(
        json!({"fontFamily": "courier", "markdownAutoWrap": false}),
        "kanban\n  a[A]\n    b[B]@{ assigned: 'two words' }\n",
    )
    .unwrap();
    assert!(svg.contains(">two words</tspan>"), "{svg}");
    // Registered icon packs: a Font Awesome label's icon is drawn from the
    // pack named `fa`, which needs path-only bodies.
    let mut session = EngineSession::new(crate::fonts::default());
    let pack: RegisteredIconPack = serde_json::from_value(json!({
        "name":"fa", "data":{"prefix":"fa","width":24,"height":24,
        "icons":{"car":{"body":"<rect width=\"24\" height=\"24\"/>"}}}
    }))
    .unwrap();
    session.register_icon_pack(pack).unwrap();
    session.initialize(Some(&courier));
    let e = session
        .render_svg("kanban\n  a[A]\n    b[fa:fa-car]\n", "a")
        .map_err(|e| format!("{e:?}"))
        .unwrap_err();
    assert!(e.contains("only path elements"), "{e}");
}

#[test]
fn block_edge_cases_fail_explicitly() {
    let render = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"fontFamily": "courier"})));
        s.render_svg(source, "a").map_err(|e| format!("{e:?}"))
    };
    for (source, reason) in [
        ("block-beta\na:9223372036854775807 b\n", "block number"),
        ("block-beta\na<[\"Hello\"]>(right ) b\na --> b\n", "without a known direction"),
    ] {
        let e = render(source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    assert!(render("block-beta\na<[\"Hello\"]>(right) b\na --> b\n").is_ok());
    // Label styles on blocks are not measured.
    for source in [
        "block-beta\na<[\"Hello\"]>(right)\nstyle a font-size:40px\n",
        "block-beta\na[\"Hello\"]\nstyle a color:red\n",
    ] {
        render(source).unwrap();
    }
}

#[test]
fn block_default_class_fonts_follow_mermaid() {
    let render = |source: &str| EngineSession::new(crate::fonts::default()).render_svg(source, "a").unwrap();
    let height = |svg: &str| -> f64 {
        let rest = &svg[svg.find("id=\"a-a\"").unwrap()..];
        let rest = &rest[rest.find(" height=\"").unwrap() + 9..];
        rest[..rest.find('"').unwrap()].parse().unwrap()
    };
    // `classDef default` font styles measure the classless blocks' labels
    // (Mermaid's `.default span` rule), not the classed ones.
    let plain = render("block-beta\na b\nclassDef foo fill:#f00\nclass b foo\n");
    let styled = render("block-beta\na b\nclassDef foo fill:#f00\nclass b foo\nclassDef default font-size:24px\n");
    assert!(height(&styled) > height(&plain), "{styled}");
    assert_eq!(styled.matches("font-size: 24px").count(), 1, "{styled}");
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
        let rest = &svg[svg.find("id=\"a-a\"").unwrap()..];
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
    // Command arguments are sanitized with the gitGraph section (no
    // securityLevel): markup and `=` are escaped.
    let svg = render(courier.clone(), "gitGraph\n  commit id: \"<b>x=1</b>\"\n").unwrap();
    assert!(svg.contains("&amp;lt;b&amp;gt;x&amp;equals;1"), "{svg}");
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
    let err = |r: std::result::Result<String, String>| r.unwrap_err();
    // Icon labels in entities fail for the missing pack.
    assert!(err(render(json!({"fontFamily": "courier"}), "erDiagram\nA[\"fa:fa-user X\"]\nB\n")).contains("needs a registered icon pack"));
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
            "reading 'in'",
        ),
        (
            c.clone(),
            "architecture-beta\n  group g\n  service a[A] in g\n  service b[B] in g\n  a{group}:R -- L:b\n",
            "does not pass through two groups",
        ),
        (
            c.clone(),
            "architecture-beta\n  service a[A]\n  service b[B]\n  a:R -- L:b\n  a:R -- L:b\n",
            "second element",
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
    // `yy.TopAxis()` does not exist in ganttDb.
    assert!(err("gantt\n  topAxis\n  A :a, 2024-01-01, 1d\n").contains("yy.TopAxis"));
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
    let mut session = EngineSession::new(vec![]);
    for source in [
        "packet\n+0: 'bad'",
        "packet\n1: 'gap'",
        "packet\n0-2: 'a'\n2-4: 'overlap'",
        "packet\n0: '<b>rich</b>'",
        "packet\n0-999999999: 'huge'",
        "packet\n0: unquoted",
    ] {
        assert!(session.outcome(source, "probe").error.is_some(), "{source}");
    }
    session.initialize(Some(&json!({"packet":{"showBits":"false"}})));
    assert!(session.outcome("packet", "probe").error.is_some());
    session.initialize(Some(&json!({"packet":{"bitsPerRow":1.5}})));
    assert!(session.outcome("packet", "probe").error.is_some());
    session.initialize(None);
    let titled = session.outcome("---\ntitle: First\n---\npacket\n0: 'a'", "probe");
    assert!(titled.error.is_none());
    let plain = session.outcome("packet", "probe");
    assert!(plain.error.is_none());
    assert!(!plain.svg.unwrap().contains("First"));
    let a11y = session.outcome("packet\naccTitle: Bits\n0: 'a'", "probe");
    assert!(a11y.svg.unwrap().contains("<title id=\"chart-title-probe\">Bits</title>"));
    // Info parses titles and ignores them, as Mermaid does.
    assert!(session.outcome("---\ntitle: Keep visible\n---\ninfo", "probe").error.is_none());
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
    for (config, reason) in [
        (
            json!({"fontFamily": "courier", "treeView": {"showIcons": true, "filenameIcons": {"file": 123}}}),
            "icon.includes is not a function",
        ),
        (
            json!({"fontFamily": "courier", "treeView": {"showIcons": true}, "dompurifyConfig": {"FORBID_TAGS": ["path"]}}),
            "custom dompurifyConfig",
        ),
    ] {
        s.initialize(Some(&config));
        let e = s.outcome("treeView-beta\n file", "probe").error.unwrap();
        assert!(e.message.contains(reason), "{config}: {e:?}");
    }
    // Mistyped or out-of-range settings are the defaults.
    s.initialize(Some(
        &json!({"fontFamily": "courier", "treeView": {"paddingX": "5"}, "themeVariables": {"treeView": {"labelFontSize": "0px"}}}),
    ));
    assert!(s.outcome("treeView-beta\n file", "probe").error.is_none());
}
#[test]
fn radar_checks_grammar_configuration_and_session_isolation() {
    let mut session = EngineSession::new(vec![]);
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
            // `#x41;` is a name to `encodeEntities`, and no HTML entity.
            ("a #x41; b", "a &amp;x41; b"),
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

/// Gantt and kanban element ids stay unique when task or node ids repeat or
/// look like the ids derived from them, and a first occurrence keeps its id.
#[test]
fn gantt_and_kanban_ids_are_unique() {
    let ids = |source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({})));
        let svg = s.render_svg(source, "my-svg").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let all: Vec<String> = doc.descendants().filter_map(|n| n.attribute("id").map(str::to_owned)).collect();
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
    assert!(all.contains(&"my-svg-x".into()) && all.contains(&"my-svg-x-text".into()));
    assert!(all.contains(&"my-svg-x-text-2".into()), "{all:?}");
    let all = gantt(&["a", "a", "a-2"]);
    for want in ["my-svg-a", "my-svg-a-2", "my-svg-a-3"] {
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
    assert!(all.contains(&"my-svg-a-2".into()), "{all:?}");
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
    for theme in ["default", "dark", "forest", "neutral", "base"] {
        for (source, div, p) in families {
            let mut session = EngineSession::new(crate::fonts::default());
            session.initialize(Some(&json!({"theme": theme})));
            let svg = session.render_svg(source, "t").unwrap();
            let label = &svg[svg.find("<g class=\"edgeLabel\"").unwrap()..];
            let label = &label[..label.find("</g></g>").unwrap()];
            assert!(
                label.contains("<rect class=\"labelBkg\" x=\"0\" y=\"0\"")
                    && label.contains("<rect class=\"labelP\" x=\"0\" y=\"0\"")
                    && !label.contains("class=\"background\""),
                "{theme} {source}: {label}"
            );
            let fill = |class: &str| value(&svg, &format!(".edgeLabel .label rect.{class}{{opacity:1;fill:"));
            let expected = |rule: Option<&str>| match rule {
                Some(rule) => value(&svg, &format!("#t {rule}")),
                None => "none".to_owned(),
            };
            assert_eq!(fill("labelBkg"), expected(div), "{theme} {source}");
            assert_eq!(fill("labelP"), expected(p), "{theme} {source}");
        }
    }
    // Theme variables reach the HTML backgrounds.
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"themeVariables": {"edgeLabelBackground": "#123456"}})));
    let svg = session.render_svg(families[0].0, "t").unwrap();
    assert!(svg.contains(".edgeLabel .label rect.labelP{opacity:1;fill:#123456;}"), "{svg}");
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
        let node = &svg[svg.find(&format!("id=\"t-flowchart-{id}-")).unwrap()..];
        let group = &node[node.find("<g class=\"label\"").unwrap()..];
        group[..group.find("</g>").unwrap()].to_owned()
    };
    let number = |markup: &str, name: &str| -> f64 { value(markup, &format!(" {name}=\"")).parse().unwrap() };
    let source = "flowchart LR\n  A@{ icon: 'fa:bell', label: 'Bell' } --> B@{ icon: 'fa:bell' }\n";
    for theme in ["default", "dark", "forest", "neutral", "base"] {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({"theme": theme})));
        let svg = session.render_svg(source, "t").unwrap();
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
        let fill = |class: &str| {
            value(
                &svg,
                &format!(".icon-shape .label rect.{class},#t .image-shape .label rect.{class}{{opacity:1;fill:"),
            )
        };
        assert_eq!(fill("labelBkg"), value(&svg, "#t .labelBkg{background-color:"), "{theme}");
        assert_eq!(
            fill("labelP"),
            value(&svg, "#t .icon-shape p,#t .image-shape p{background-color:"),
            "{theme}"
        );
    }
    // Theme variables reach the boxes.
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"themeVariables": {"edgeLabelBackground": "#123456"}})));
    let svg = session.render_svg(source, "t").unwrap();
    assert!(
        svg.contains(".icon-shape .label rect.labelP,#t .image-shape .label rect.labelP{opacity:1;fill:#123456;}"),
        "{svg}"
    );
    // A label wider than the wrapping width (120) less the padding wraps
    // onto lines of its own (as Mermaid 12.2.0 draws it).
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
    for head in ["usecaseDiagram", "venn", "cynefin"] {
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
            svg.contains(&format!(">zonks {} · Mermaid syntax 12.4.1</text>", env!("CARGO_PKG_VERSION"))),
            "{svg}"
        );
    }
    let error = session.render_svg("error\nfoo", "e").unwrap_err();
    assert_eq!(error.category, ErrorCategory::UnknownDiagram, "{error:?}");
}

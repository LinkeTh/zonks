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

/// The handDrawn look draws use-case bodies, actor glyphs, JSON cells and
/// boundaries with rough.js; the icon frame's outline is mermaid-cli
/// 12.2.0's (rough.js 4.6.6, seed 7), its numbers to two decimals.
#[test]
fn usecase_hand_drawn_follows_roughjs() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"look": "handDrawn", "handDrawnSeed": 7})));
    let source = "usecase-beta\nactor F(\"Missing icon\")@{ icon: \"not-registered:user\" }\n\
                  actor H@{ type: hollow }\nsystemBoundary S\n  A(Alpha)\nend\n\
                  json J@{ \"k\": \"v\" }\nF --> A\nA --> J";
    let svg = session.render_svg(source, "uc").unwrap();
    roxmltree::Document::parse(&svg).unwrap();
    const FRAME: &str = "M-27.4 -28.88 C-14.37 -27.69, -5.14 -27.87, 24.91 -28.88 M-26.38 -28.1 C-8.47 -27.86, 10.77 -27.85, 25.96 -28.51 M25.13 -28.17 C26.06 -10.8, 26.65 5.9, 27.21 25.34 M26.06 -27.72 C25.86 -13.52, 26.68 1.13, 26.59 24.33 M25.56 22.95 C9.34 23.39, -6.06 23.53, -25.4 24.82 M25.58 24.7 C13.54 24.18, 1.64 24.25, -25.6 24.21 M-26.73 22.62 C-25.09 14.11, -25.18 3.28, -25.9 -28.31 M-26.33 24.69 C-25.71 5.58, -26.03 -12.23, -26.64 -27.36";
    assert!(svg.contains(&format!("d=\"{FRAME}\"")), "{svg}");
    for class in [
        "<g class=\"usecase-actor-icon-frame\"",
        "<g class=\"usecase-actor-hollow-body\"",
        "<g class=\"usecase-actor-hollow-head\"",
        "<g class=\"basic label-container\"",
        "<g class=\"label-container usecase-json-border\"",
        "<g class=\"boundary-body label-container\"",
        "class=\"rough-node default usecase-actor",
    ] {
        assert!(svg.contains(class), "{class}: {svg}");
    }
    // The hollow body is unfilled; its head hatches with `fill: none`
    // as rough.js does.
    assert!(!svg.contains("<ellipse"), "{svg}");
    assert!(!svg.contains("<rect class=\"usecase-json-cell"), "{svg}");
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
    // Unmeasured label styles fail explicitly.
    assert!(render(&mut session, "usecase-beta\nA(Hello world)\nstyle A font-style:italic").is_err());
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
    for config in [
        json!({"fontFamily": "courier", "securityLevel": "sandbox"}),
        json!({"fontFamily": "courier", "sequence": {"wrap": "true"}}),
    ] {
        let mut s = session(config);
        assert!(s.render_svg("sequenceDiagram\nA->>B: hi\n", "a").is_err());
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
        (courier.clone(), "xychart\n  x-axis [\"a &amp; b\"]\n  bar [1]\n", "entities"),
        (
            json!({"fontFamily": "courier", "xyChart": {"legendFontSize": "14"}}),
            "xychart\n  line \"A\" [1, 2]\n",
            "numeric xyChart.legendFontSize",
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
    // The handDrawn look draws rough.js shapes and arrow heads, the spine
    // last, without the marker.
    let svg = render(
        json!({"fontFamily": "courier", "look": "handDrawn", "handDrawnSeed": 1}),
        "ishikawa-beta\n  Effect\n    Cause\n",
    )
    .unwrap();
    assert!(!svg.contains("<marker"), "{svg}");
    assert!(svg.contains("<g class=\"ishikawa-spine\"><path"), "{svg}");
    assert!(svg.contains("<g class=\"ishikawa-head\"><path"), "{svg}");
    let e = render(json!({"fontFamily": "courier"}), "ishikawa-beta\n  Effect\n    A  B\n").unwrap_err();
    assert!(e.contains("collapsible white space"), "{e}");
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
    // Palette entries that are not strings fail.
    let e = render(json!({"fontFamily": "courier", "themeVariables": {"pie1": 123}}), "pie\n  \"A\": 1\n").unwrap_err();
    assert!(e.contains("themeVariables.pie1"), "{e}");
    // A no-break space has width: the legend is not empty.
    let nbsp = render(json!({"fontFamily": "courier"}), "pie\n  \"\u{a0}\": 1\n").unwrap();
    let plain = render(json!({"fontFamily": "courier"}), "pie\n  \"\": 1\n").unwrap();
    assert_ne!(nbsp.split("viewBox").nth(1), plain.split("viewBox").nth(1));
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
    // A vertical title that ends the drawing (its `4ex` size is unverified).
    let e = render(
        courier.clone(),
        "timeline TD\n  title A very very very long title for a tiny timeline\n  2020 : a\n",
    )
    .unwrap_err();
    assert!(e.contains("end beyond the drawing"), "{e}");
    // No accessibility markup: the timeline db does not expose it.
    let svg = render(courier.clone(), "timeline\n  accTitle: T\n  2020 : a\n").unwrap();
    assert!(!svg.contains("aria-labelledby"), "{svg}");
    // `% 0` would yield `section-NaN`.
    let e = render(
        json!({"fontFamily": "courier", "themeVariables": {"THEME_COLOR_LIMIT": 0}}),
        "timeline\n  2020 : a\n",
    )
    .unwrap_err();
    assert!(e.contains("THEME_COLOR_LIMIT 0"), "{e}");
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
    // The vertical renderer has no neo gradient.
    let neo = json!({"fontFamily": "courier", "look": "neo",
        "themeVariables": {"useGradient": true}});
    let td = render(neo.clone(), "timeline TD\n  2020 : a\n").unwrap();
    assert!(!td.contains("linearGradient"), "{td}");
    let lr = render(neo, "timeline\n  2020 : a\n").unwrap();
    assert!(lr.contains("linearGradient"), "{lr}");
    // `useGradient` is a truthiness check.
    let truthy = json!({"fontFamily": "courier", "look": "neo",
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
    s.initialize(Some(&json!({"fontFamily": "courier", "look": "handDrawn"})));
    // The handDrawn look replaces the paths with rough.js drawings: a
    // hachured circle, a cross-hatched intersection with a custom fill.
    let svg = s
        .render_svg("venn-beta\n  set A\n  set B\n  union A,B\n  style A,B fill:red\n", "b")
        .unwrap();
    assert!(!svg.contains("fill-opacity: 0.1"), "{svg}");
    assert!(svg.contains("stroke=\"rgba(255, 0, 0, 0.7)\""), "{svg}");
    // An indented `text` attaches to the current set.
    s.initialize(Some(&json!({"fontFamily": "courier"})));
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
        (
            json!({"wardley-beta": {"padding": "48"}}),
            "wardley-beta\n  component A [0.5, 0.5]\n",
            "non-numeric wardley-beta.padding",
        ),
    ] {
        let e = render(config, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    // The renderer removes the stylesheet.
    let svg = render(plain, "wardley-beta\n  component A [0.5, 0.5]\n").unwrap();
    assert!(!svg.contains("<style"), "{svg}");
}

#[test]
fn cynefin_edge_cases_follow_mermaid() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"cynefin": {"width": "800"}})));
    let e = s.render_svg("cynefin-beta\n  complex\n", "a").unwrap_err();
    assert!(format!("{e:?}").contains("non-numeric cynefin.width"), "{e:?}");
    // Self-loops are dropped, so no marker is drawn.
    s.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = s.render_svg("cynefin-beta\n  complex\n  \"A\"\n  clear --> clear\n", "b").unwrap();
    assert!(!svg.contains("cynefin-arrow-b"), "{svg}");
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
        (
            json!({"quadrantChart": {"chartWidth": "500"}}),
            "quadrantChart\n  A: [0.5, 0.5]\n",
            "non-numeric quadrantChart.chartWidth",
        ),
    ] {
        let e = render(config, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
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
    s.initialize(Some(&json!({"fontFamily": "courier", "sankey": {"nodeAlignment": "middle"}})));
    let e = s.render_svg(base, "d").unwrap_err();
    assert!(format!("{e:?}").contains("nodeAlignment"), "{e:?}");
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
    for (config, source, reason) in [
        (
            courier.clone(),
            "eventmodeling\ntf 01 ui A\ntf 01 evt B\n",
            "Duplicate event modeling frame ID",
        ),
        (
            json!({"fontFamily": "courier", "eventmodeling": {"padding": "8"}}),
            "eventmodeling\ntf 01 ui A\n",
            "non-numeric eventmodeling.padding",
        ),
    ] {
        let e = render(config, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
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
    for (config, source, reason) in [
        (
            json!({"fontFamily": "courier", "journey": {"textPlacement": "old"}}),
            task,
            "textPlacement old",
        ),
        (
            json!({"fontFamily": "courier", "securityLevel": "sandbox"}),
            task,
            "securityLevel sandbox",
        ),
        (courier.clone(), "journey\n  section S\n    T: 3: 12\n", "array indices"),
    ] {
        let e = render(config, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    render(courier, task).unwrap();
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
        ("treemap-beta\ntitle Budget\n\"A\": 1\n", "title statements"),
        ("treemap-beta\n", "empty treemaps"),
        (
            "treemap-beta\n\"A\": 1:::big\nclassDef big font-size:30px\n",
            "label styles other than color",
        ),
        ("treemap-beta\n\"A  B\": 1\n", "collapsible white space"),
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
    // Space-padded values would be measured collapsed.
    let e = render(
        json!({"fontFamily": "courier", "treemap": {"valueFormat": "100d"}}),
        "treemap-beta\n\"A\": 1\n",
    )
    .unwrap_err();
    assert!(e.contains("collapsible white space"), "{e}");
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
    // Ticket links: `$` replacement patterns and SVG labels fail.
    let e = api(
        json!({"fontFamily": "courier", "kanban": {"ticketBaseUrl": "https://x/#TICKET#"}}),
        "kanban\n  a[A]\n    b[B]@{ ticket: 'a$1' }\n",
    )
    .unwrap_err();
    assert!(e.contains("tickets with `$`"), "{e}");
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
        ("block-beta\na[\"Hello\"]\nclassDef default font-size:40px\n", "default block class"),
        (
            "block-beta\na<[\"Hello\"]>(right)\nstyle a font-size:40px\n",
            "font styles on block_arrow",
        ),
        ("block-beta\na[\"Hello\"]\nstyle a color:red\n", "label styles on block"),
        ("block-beta\na<[\"Hello\"]>(right ) b\na --> b\n", "without a known direction"),
    ] {
        let e = render(source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    assert!(render("block-beta\na<[\"Hello\"]>(right) b\na --> b\n").is_ok());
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
    // Colour limits that `calcColorIndex` would divide by zero with.
    for (theme, limit) in [("redux", 0), ("redux-color", 1)] {
        let config = json!({"fontFamily": "courier", "theme": theme,
            "themeVariables": {"THEME_COLOR_LIMIT": limit}});
        let e = render(config, "gitGraph\n  commit\n  branch b\n  commit\n").unwrap_err();
        assert!(e.contains("THEME_COLOR_LIMIT"), "{e}");
    }
    // Unmeasurable titles fail instead of leaving the viewBox.
    let e = render(courier.clone(), "---\ntitle: A  B\n---\ngitGraph\n  commit\n").unwrap_err();
    assert!(e.contains("white space"), "{e}");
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
    let hand = json!({"fontFamily": "courier", "look": "handDrawn", "handDrawnSeed": 1});
    let err = |r: std::result::Result<String, String>| r.unwrap_err();
    // Icon labels in handDrawn entities fail only for the missing pack.
    assert!(err(render(hand.clone(), "erDiagram\nA[\"fa:fa-user X\"]\nB\n")).contains("needs a registered icon pack"));
    render(json!({"fontFamily": "courier"}), "erDiagram\nA-background\nA\n").unwrap();
    // `addText`'s undo leaves the div's text content (markup dropped).
    let angled = "erDiagram\nA {\n  type~T~ name \"**&lt;T&gt;** &amp; x\"\n}\n";
    let svg = render(json!({"fontFamily": "courier", "handDrawnSeed": 1}), angled).unwrap();
    assert!(svg.contains(">&lt;T&gt; &amp; x</tspan>"), "{svg}");
    let svg = render(
        json!({"fontFamily": "courier", "theme": "redux-color", "look": "classic", "handDrawnSeed": 1}),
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
/// non-numeric mindmap sizes fail.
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
        assert!(s.render_svg("mindmap\n  root\n", "a").is_err());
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
        (c.clone(), "architecture-beta\n  service a[A]\n  a:R -- L:a\n", "itself"),
        (
            json!({"fontFamily": "courier", "architecture": {"iconSize": 60}}),
            "architecture-beta\n  service a[A]\n",
            "architecture.iconSize = 60",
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
    // Dates outside `dateFormat` are ISO dates only (no `new Date` forms).
    assert!(err("gantt\n  A :a, Jan 5 2024, 1d\n").contains("Invalid date:Jan 5 2024"));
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
    // Section names key plain objects upstream.
    assert!(err("gantt\n  section constructor\n  A :a, 2024-01-01, 1d\n").contains("Object.prototype"));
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
            json!({"fontFamily": "courier", "themeVariables": {"treeView": {"labelFontSize": "0px"}}}),
            "not a positive px size",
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
    s.initialize(Some(&json!({"fontFamily": "courier", "treeView": {"paddingX": "5"}})));
    let e = s.outcome("treeView-beta\n file", "probe").error.unwrap();
    assert!(e.message.contains("non-numeric treeView.paddingX"), "{e:?}");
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
    // Strings would concatenate in upstream's arithmetic.
    session.initialize(Some(&json!({"radar": {"width": "600"}})));
    let e = session.outcome(base, "probe").error.unwrap();
    assert!(e.message.contains("non-numeric radar.width"), "{e:?}");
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
fn hand_drawn_architecture_is_the_classic_drawing() {
    // Mermaid's architecture renderer does not read `look`.
    let render = |config: Value| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(
            "architecture-beta\n  group g(cloud)[G]\n  service a(server)[A] in g\n  service b(disk)[B] in g\n  a:R -- L:b\n",
            "a",
        )
        .unwrap()
    };
    assert_eq!(render(json!({"look": "handDrawn"})), render(json!({})));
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

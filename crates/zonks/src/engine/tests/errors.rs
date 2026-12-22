//! Failure categories, messages and sites.
use super::*;

#[test]
fn flowchart_inputs_outside_the_verified_subset_fail_or_stay_escaped() {
    let render = |config: Value, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&config));
        session.render_svg(source, "e").map_err(|e| e.message)
    };
    // An animation name cannot leave the class attribute.
    let svg = render(
        json!({}),
        "flowchart TD\n  A e1@--> B\n  e1@{ animation: \"slow\\\" onmouseover=\\\"x\" }\n",
    )
    .unwrap();
    assert!(!svg.contains("\" onmouseover"), "{svg}");
    assert!(svg.contains("edge-animation-slow&quot; onmouseover=&quot;x"), "{svg}");
    // A classDef border changes no label size (labels are SVG text).
    assert!(render(json!({}), "flowchart TD\n  A[Hello]:::x\n  classDef x border:5px solid red\n").is_ok());
    // Fractional font sizes are measured rounded, with a warning.
    assert!(render(json!({}), "flowchart TD\n  A[Hello]:::x\n  classDef x font-size:16.1px\n").is_ok());
    // An icon shape without an icon paints no fallback icon upstream.
    assert!(render(json!({}), "flowchart TB\n  A@{ shape: icon, label: \"Hi\" }\n").is_err());
    // themeCSS is left out (Mermaid 13 removed it).
    assert!(render(json!({"themeCSS": "/* } */ .node rect { fill:red }"}), "flowchart TD\n  A --> B\n").is_ok());
}

/// Class ids count per render: a failed render before does not shift them
/// (Mermaid's module-level `classCounter` would).
#[test]
fn class_ids_do_not_count_earlier_renders() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"fontFamily": "courier", "handDrawnSeed": 1})));
    // `addAnnotation` on a class that does not exist fails after `class A`
    // took id 0.
    assert!(session.render_svg("classDiagram\nclass A\n<<interface>> Missing\n", "a").is_err());
    let svg = session.render_svg("classDiagram\nclass B\n", "b").unwrap();
    assert!(svg.contains("data-id=\"classId-B-0\""), "{svg}");
}

#[test]
fn errors_name_the_cause_and_where_it_happened() {
    let render = |config: Value, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&config));
        session.render_svg(source, "e").unwrap_err()
    };
    let m = &failing_math();
    let yaml = m.replace('\\', r"\\");
    // A failing node label: the node's id, position and stage.
    let e = render(
        json!({}),
        &format!("flowchart TD\n  A[Start] --> B\n  B --> C@{{ shape: bow-rect, label: \"{yaml}\" }}\n"),
    );
    assert_eq!(e.category, ErrorCategory::LimitExceeded);
    // The message is the cause; the sites are fields, and `Display`
    // writes them all.
    assert!(!e.message.contains("node `C`"), "{}", e.message);
    assert!(e.to_string().contains("node `C`"), "{e}");
    assert_eq!(e.sites.node.as_deref(), Some("C"));
    assert_eq!(e.location, Some(Location { line: 3, column: 9 }));
    assert_eq!(e.sites.stage.as_deref(), Some("math labels"));
    // A syntax error, positioned in the source (after the front matter).
    let e = render(json!({}), "---\ntitle: T\n---\nflowchart TD\n  A --> B)\n");
    assert!(e.is_parse_diagnostic(), "{e:?}");
    assert!(
        e.message.starts_with("Parse error on line 5, column 10: unexpected `)` in a flowchart"),
        "{}",
        e.message
    );
    assert_eq!(e.location.unwrap().line, 5);
    // Architecture too: its parser reads the render's preprocessing of the
    // source (front matter and comment lines before the error count).
    let e = render(
        json!({}),
        "---\ntitle: T\n---\n%% c\narchitecture-beta\n  service a(db)[A]\n  junk here\n",
    );
    assert!(e.message.starts_with("Parse error on line 7, column 8:"), "{}", e.message);
    assert_eq!(e.location, Some(Location { line: 7, column: 8 }));
    // The text size check reports the processed diagram and the settings
    // with the front matter's.
    let source = "---\nconfig:\n  theme: forest\n---\nflowchart TD\n  A --> B\n";
    let e = render(json!({"maxTextSize": "invalid"}), source);
    assert_eq!(e.category, ErrorCategory::Unsupported);
    assert_eq!(e.sites.diagram.as_deref(), Some("flowchart"));
    assert_eq!(e.sites.configured, ["maxTextSize", "theme"]);
    let e = render(json!({"maxTextSize": 20}), "%%{init: {\"theme\": \"dark\"}}%%\npie\n\"A\": -1\n");
    assert_eq!(e.sites.diagram.as_deref(), Some("pie"), "{e:?}");
    assert_eq!(e.sites.configured, ["maxTextSize", "theme"]);
    // Once configured, errors report the processed diagram and all user settings.
    // Mermaid 13 removed `dompurifyConfig`: ignored, no failure.
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"dompurifyConfig": {"ADD_TAGS": ["x"]}})));
    session.render_svg(source, "e").unwrap();
    let kinds: Vec<_> = session.warnings().iter().map(|w| w.kind).collect();
    assert_eq!(kinds, [crate::engine::WarningKind::UnsupportedSetting]);
    // A renderer profile gate: the family and the configured keys.
    let e = render(
        json!({"theme": "forest", "themeVariables": {"fontSize": "1e9px"}}),
        "classDiagram\n  A <|-- B\n",
    );
    assert_eq!(e.sites.diagram.as_deref(), Some("classDiagram"));
    assert!(e.sites.configured.contains(&"theme".to_owned()), "{e:?}");
    assert!(e.to_string().contains("configured: theme, themeVariables.fontSize"), "{e}");
    let at = |e: &RenderError| e.location.map(|l| (l.line, l.column));
    // Positions come from the parse, not text search: the comment and
    // the label naming `B` do not move them.
    let e = render(
        json!({}),
        &format!("flowchart TD\n  %% B is special\n  A[\"B\"] --> C\n  C --> B@{{ shape: bow-rect, label: \"{yaml}\" }}\n"),
    );
    assert_eq!(at(&e), Some((4, 9)), "{e:?}");
    // The failing one of two edges between the same nodes.
    let e = render(json!({}), &format!("flowchart TD\n  A --> B\n  A e1@-->|\"{m}\"| B\n"));
    assert_eq!(e.sites.edge.as_ref().map(|e| e.id.as_str()), Some("e1"), "{e:?}");
    assert_eq!(at(&e).map(|l| l.0), Some(3), "{e:?}");
    // A failing statement: its own position.
    let e = render(json!({}), "flowchart TD\n  A --> B\n  linkStyle 9 stroke:red\n");
    assert_eq!(e.location.unwrap().line, 3, "{e}");
    // Rewritten parser input (entities): no position rather than a
    // wrong one.
    let e = render(json!({}), "flowchart TD\n  A[\"#35;\"] --> B)\n");
    assert!(e.is_parse_diagnostic() || e.location.is_none(), "{e:?}");
    if let Some(l) = &e.location {
        assert_eq!(l.column, 16, "{e:?}");
    }
    // The dagre path names the element too.
    let e = render(
        json!({"layout": "dagre"}),
        &format!("flowchart TD\n  A --> B@{{ shape: bow-rect, label: \"{yaml}\" }}\n"),
    );
    assert_eq!(e.sites.node.as_deref(), Some("B"));
    // Ids are unique per element kind: edge `e1` is not node `e1`.
    let e = render(json!({}), &format!("flowchart TD\n  e1\n  A e1@-->|\"{m}\"| B\n"));
    assert_eq!(at(&e).map(|l| l.0), Some(3), "{e}");
    // A syntax error at the end of the input.
    for source in ["flowchart TD\nA[", "flowchart TD\nA[\n"] {
        let e = render(json!({}), source);
        assert!(e.is_parse_diagnostic(), "{e:?}");
        assert_eq!(e.location.unwrap().line, 2, "{source:?}");
        assert!(e.message.contains("error on line 2"), "{e:?}");
    }
    // Parse diagnostics stay parse diagnostics without a position.
    let e = render(json!({}), "flowchart TD\n  A[\"#35;\"] --> B)\n");
    assert!(e.is_parse_diagnostic(), "{e:?}");
    // Inputs a parser rewrites further (lines joined or dropped) report
    // the right line or none; a dropped declaration semicolon does not
    // shift the column.
    for (source, expected) in [
        ("flowchart TD\nA{B}\n\n)\n", 4),
        ("treeView-beta\nroot\n├── good\n│\n:::invalid\n", 5),
        ("flowchart TD\nstyle A fill:#fff;)\n", 2),
    ] {
        let e = render(json!({}), source);
        if let Some(l) = e.location {
            assert_eq!(l.line, expected, "{source:?}: {e}");
        }
        if source.contains(";)") {
            assert_ne!(at(&e), Some((2, 18)), "{e}");
        }
    }
}

#[test]
fn front_matter_failures_come_from_the_one_preprocessing() {
    let render = |source: &str| {
        EngineSession::new(crate::fonts::default())
            .render_svg(source, "e")
            .map_err(|e| (e.category, e.message))
    };
    let preprocess = |source: &str| match render(source) {
        Err((ErrorCategory::Preprocess, message)) => message,
        other => panic!("{source:?}: {other:?}"),
    };
    assert!(preprocess("---\nfoo: [\n---\npie\n\"A\": 1\n").starts_with("invalid YAML frontmatter: "));
    assert_eq!(preprocess("---\nconfig: 5\n---\npie\n\"A\": 1\n"), "frontmatter config must be an object");
    assert_eq!(
        preprocess("---\ntitle: {a: 1}\n---\npie\n\"A\": 1\n"),
        "frontmatter title must be text, not a mapping or a sequence"
    );
    let big = format!("---\nk: {}\n---\npie\n\"A\": 1\n", "x".repeat(17 * 1024));
    assert_eq!(preprocess(&big), "frontmatter exceeds 16 KiB");
    // Front matter that is never closed.
    for source in ["---\ntitle: T\npie\n\"A\": 1\n", "\n%% c\n  ---\ntitle: T\npie\n\"A\": 1\n"] {
        assert!(
            preprocess(source).starts_with("unterminated YAML frontmatter: frontmatter not recognized"),
            "{source:?}"
        );
    }
    // Detection without rendering fails alike.
    for source in ["---\ntitle: T\npie\n", "---\nconfig: 5\n---\npie\n"] {
        assert_eq!(
            crate::detect_checked(source).unwrap_err().category,
            ErrorCategory::Preprocess,
            "{source:?}"
        );
    }
    // Falsy values are absent, as in Mermaid; scalar titles are text.
    assert!(render("---\nconfig: null\ntitle: \"\"\n---\nsequenceDiagram\nA->>B: hi\n").is_ok());
    let svg = render("---\ntitle: 2024\n---\npie\n\"A\": 1\n").unwrap();
    assert!(svg.contains(">2024</text>"), "{svg}");
}

/// A colour the theme cannot derive others from is dropped with a warning,
/// from the layer that sets it: the one below then applies.
#[test]
fn a_colour_no_theme_can_be_derived_from_is_dropped() {
    let source = "flowchart TD\n  A --> B\n";
    let site = |colour: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"theme": "base", "themeVariables": {"primaryColor": colour}})));
        s
    };
    let front = |colour: &str| format!("---\nconfig:\n  theme: base\n  themeVariables:\n    primaryColor: {colour}\n---\n{source}");
    let mut plain = EngineSession::new(crate::fonts::default());
    plain.initialize(Some(&json!({"theme": "base"})));
    let plain = plain.render_svg(source, "a").unwrap();
    let red = site("#ff0000").render_svg(source, "a").unwrap();
    assert_ne!(plain, red);
    for colour in ["nocolour", "oklch(0.7 0.1 200)", "none", "currentColor", "var(--x)"] {
        let mut s = site(colour);
        assert_eq!(s.render_svg(source, "a").unwrap(), plain, "{colour}");
        let warnings = s.warnings();
        assert_eq!(warnings.len(), 1, "{colour}: {warnings:?}");
        assert_eq!(warnings[0].kind, crate::engine::WarningKind::InvalidSetting);
        assert!(warnings[0].message.starts_with("themeVariables.primaryColor `"), "{warnings:?}");
        // The diagram's own is dropped, the site's stays.
        let mut s = site("#ff0000");
        assert_eq!(s.render_svg(&front(colour), "a").unwrap(), red, "{colour}");
        assert_eq!(s.warnings().len(), 1, "{colour}: {:?}", s.warnings());
        // And only for that render.
        assert_eq!(s.render_svg(source, "a").unwrap(), red);
        assert!(s.warnings().is_empty(), "{:?}", s.warnings());
    }
}

#[test]
fn input_limits_report_their_own_stage() {
    let mut s = EngineSession::new(crate::fonts::default());
    let nest = |open: &str, inner: &str, close: &str, n: usize| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
    for (source, stage) in [
        (format!("flowchart TD\n a[\"{}\"]\n", failing_math()), "math labels"),
        (format!("railroad-abnf-beta\nr = {} ;\n", nest("(", "\"a\"", ")", 60)), "railroad parsing"),
        (format!("zenuml\n{}", nest("if(x) {\n", "A.m()\n", "}\n", 101)), "ZenUML parsing"),
    ] {
        let e = s.render_svg(&source, "a").unwrap_err();
        assert_eq!(e.category, ErrorCategory::LimitExceeded, "{e}");
        assert_eq!(e.sites.stage.as_deref(), Some(stage), "{e}");
    }
}

#[test]
fn numeric_settings_beyond_the_magnitude_bound_fail_as_configuration() {
    let mut s = EngineSession::new(crate::fonts::default());
    for (directive, key) in [
        (r#"{"flowchart":{"diagramPadding":1.7e308}}"#, "flowchart.diagramPadding"),
        (r#"{"mindmap":{"padding":-1e300}}"#, "mindmap.padding"),
        (r#"{"themeVariables":{"fontSize":1e10}}"#, "themeVariables.fontSize"),
        // Strings count as their readers read them.
        (r#"{"themeVariables":{"fontSize":"1.7e308px"}}"#, "themeVariables.fontSize"),
        (r#"{"railroad":{"padding":" 1e300"}}"#, "railroad.padding"),
        (
            r#"{"themeVariables":{"railroad":{"strokeWidth":"1e300"}}}"#,
            "themeVariables.railroad.strokeWidth",
        ),
        (
            r#"{"themeVariables":{"treeView":{"labelFontSize":"1e308px"}}}"#,
            "themeVariables.treeView.labelFontSize",
        ),
        (r#"{"flowchart":{"padding":"Infinity"}}"#, "flowchart.padding"),
        (r#"{"flowchart":{"padding":"NaN"}}"#, "flowchart.padding"),
        // Exemptions are key paths, not key names, and exempt settings are
        // still finite.
        (r#"{"flowchart":{"seed":1e10}}"#, "flowchart.seed"),
        (r#"{"cynefin":{"seed":"Infinity"}}"#, "cynefin.seed"),
    ] {
        let source = format!("%%{{init:{directive}}}%%\nflowchart TD\na-->b\n");
        let e = s.render_svg(&source, "a").unwrap_err();
        assert_eq!(e.category, ErrorCategory::Configuration, "{e}");
        assert!(e.to_string().contains(&format!("`{key}`")), "{e}");
    }
    // The bound itself, and the settings that are counts or seeds, render;
    // so do the non-finite values railroad's `sanitizeNumberValue` replaces
    // by its default.
    let flowchart = "flowchart TD\na-->b\n";
    let railroad = "railroad-ebnf-beta\nr = \"a\" | \"b\" ;\n";
    for (directive, body) in [
        (r#"{"flowchart":{"diagramPadding":1e9}}"#, flowchart),
        (r#"{"maxTextSize":1e300,"handDrawnSeed":12345678901}"#, flowchart),
        (r#"{"deterministicIds":true,"deterministicIDSeed":12345678901}"#, flowchart),
        (r#"{"railroad":{"padding":"1e999"}}"#, railroad),
        (r#"{"railroad":{"padding":"Infinity"}}"#, railroad),
        (r#"{"themeVariables":{"railroad":{"strokeWidth":"1e999"}}}"#, railroad),
    ] {
        let source = format!("%%{{init:{directive}}}%%\n{body}");
        if let Err(e) = s.render_svg(&source, "a") {
            panic!("{directive}: {e}");
        }
    }
}

#[test]
fn text_settings_that_read_as_numbers_stay_text() {
    let mut s = EngineSession::new(crate::fonts::default());
    let flowchart = "flowchart TD\na-->b\n";
    for (directive, body) in [
        (r#"{"deterministicIDSeed":"12345678901"}"#, flowchart),
        (r#"{"gitGraph":{"mainBranchName":"20240101123"}}"#, "gitGraph\ncommit\n"),
        (r#"{"gitGraph":{"mainBranchName":"inf"}}"#, "gitGraph\ncommit\n"),
        (r#"{"pie":{"highlightSlice":"Infinity"}}"#, "pie\n\"a\": 1\n\"b\": 2\n"),
        (r#"{"sankey":{"suffix":" 1e12"}}"#, "sankey-beta\na,b,1\n"),
        (
            r#"{"kanban":{"ticketBaseUrl":"1e999.example/#TICKET#"}}"#,
            "kanban\n  todo\n    t[Task]@{ ticket: 1 }\n",
        ),
        (r#"{"fontFamily":"Infinity"}"#, flowchart),
        (r#"{"fontFamily":"inf"}"#, flowchart),
        (r#"{"themeVariables":{"fontFamily":"NaN"}}"#, flowchart),
    ] {
        let source = format!("%%{{init:{directive}}}%%\n{body}");
        if let Err(e) = s.render_svg(&source, "a") {
            panic!("{directive}: {e}");
        }
    }
    // A family that is none is dropped for its own reason.
    let source = "%%{init:{\"fontFamily\":\"1e999 a{b}\"}}%%\nflowchart TD\na-->b\n";
    s.render_svg(source, "a").unwrap();
    assert!(
        s.warnings()[0].message.starts_with("fontFamily `1e999 a{b}` is not"),
        "{:?}",
        s.warnings()
    );
}

#[test]
fn negative_spacing_and_ignored_settings_render() {
    let render = |config: Value, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&config));
        session.render_svg(source, "e").map_err(|e| e.message)
    };
    // A negative spacing is none (other renderers accept it): every negative
    // value lays out alike, closer than Mermaid's default of 50 (zonks's own
    // default is below a connector's stubs, which then set the gap alike).
    // (A `0` is unset under Mermaid's `||` and takes the default.)
    let source = "flowchart TD; A --> B";
    for key in ["nodeSpacing", "rankSpacing"] {
        let small = render(json!({"flowchart": {key: -1}}), source).unwrap();
        assert_eq!(render(json!({"flowchart": {key: -1000}}), source).unwrap(), small, "{key}");
    }
    let wide = render(json!({"flowchart": {"rankSpacing": 50}}), source).unwrap();
    assert_ne!(render(json!({"flowchart": {"rankSpacing": -1}}), source).unwrap(), wide);
    // The top-level setting, read by every family.
    assert!(render(json!({"nodeSpacing": -2}), "stateDiagram-v2\n  A --> B\n").is_ok());
    assert!(render(json!({"er": {"rankSpacing": -5}}), "erDiagram\n  A ||--o{ B : has\n").is_ok());
    // Sequence diagram settings do not apply to ZenUML: ignored.
    let sequence = json!({"sequence": {"mirrorActors": false, "height": 40, "actorMargin": 80}});
    let zenuml = "zenuml\n Client.checkout() { Cart.validate() { verify() { return Ok } } }";
    assert!(render(sequence, zenuml).is_ok());
}

/// The canvas has to have a colour of its own: `currentColor` has none.
#[test]
fn an_invalid_native_theme_background_is_dropped() {
    let source = "pie\n  \"a\": 1\n";
    let render = |config: Value, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&config));
        let svg = session.render_svg(source, "e").unwrap();
        (svg, session.warnings().to_vec())
    };
    let (plain, _) = render(json!({"theme": "nord"}), source);
    for background in ["rgb(1 2 3 4)", "currentColor", "none", "url(#x)"] {
        let variables = json!({"background": background});
        let front = |theme: &str| format!("---\nconfig: {}\n---\n{source}", json!({"theme": theme, "themeVariables": variables}));
        for (svg, warnings) in [
            render(json!({"theme": "nord", "themeVariables": variables}), source),
            render(json!({"theme": "nord"}), &front("nord")),
            render(json!({"theme": "nord"}), &front("nord").replace("\"theme\":\"nord\",", "")),
            render(json!({}), &front("nord")),
        ] {
            assert_eq!(svg, plain, "{background}");
            assert_eq!(warnings.len(), 1, "{background}: {warnings:?}");
            assert!(warnings[0].message.starts_with("themeVariables.background `"), "{warnings:?}");
        }
    }
}

/// The label sanitizer's resource bounds (markup length, tag count, tree
/// size) fail a render as a limit of the input; markup outside the subset
/// stays unsupported.
#[test]
fn label_sanitizer_bounds_are_input_limits() {
    let mut s = EngineSession::new(crate::fonts::default());
    let tags = "<b>x</b>".repeat(1100);
    let markdown = format!("`{}`", "**_".repeat(8000));
    for source in [
        // Markdown that becomes more tags than the bound when measured.
        format!("flowchart TD\n a[\"{markdown}\"]\n"),
        format!("erDiagram\n A[\"{tags}\"] {{\n }}\n"),
        format!("pie title {tags}\n \"a\": 1\n"),
        format!("sankey-beta\n\"{tags}\",b,1\n"),
    ] {
        let e = s.render_svg(&source, "a").unwrap_err();
        assert_eq!(e.category, ErrorCategory::LimitExceeded, "{e}");
        assert_eq!(e.sites.stage.as_deref(), Some(crate::diagnostics::LABEL_BOUNDS), "{e}");
        assert!(e.message.contains("tags, more than 2048"), "{e}");
    }
    // Tags outside the drawn set are text (Mermaid 13), no failure.
    for source in ["erDiagram\n A[\"<table>x</table>\"] {\n }\n", "pie title <table>x</table>\n \"a\": 1\n"] {
        s.render_svg(source, "a").unwrap();
    }
}

/// The source position a render of `source` fails at, with the failure.
fn failure_position(source: &str) -> (Option<(usize, usize)>, RenderError) {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({})));
    let e = session.render_svg(source, "e").unwrap_err();
    (e.location.map(|l| (l.line, l.column)), e)
}

/// A label that fails to measure: a formula whose macro output is past the
/// math parser's limit (TeX that does not parse, or nests too deep, is
/// drawn as written).
fn failing_math() -> String {
    format!(r"$$\def\a{{{}}}{}$$", "x".repeat(200), r"\a".repeat(400))
}

#[test]
fn agentflow_failures_name_where_the_element_is_declared() {
    let m = &failing_math();
    for (source, expected) in [
        (format!("agentflow-beta TB\n  b\n  a[\"{m}\"]\n"), (3, 3)),
        (format!("agentflow-beta TB\n  a --> b\n  a -->|\"{m}\"| c\n"), (3, 3)),
        (format!("agentflow-beta TB\n  b\n  flow f[\"{m}\"]\n    a[\"A\"]\n  end\n"), (3, 3)),
    ] {
        let (at, e) = failure_position(&source);
        assert_eq!(at, Some(expected), "{source:?}: {e}");
    }
}

#[test]
fn class_failures_name_where_the_element_is_declared() {
    let m = &failing_math();
    for (source, expected) in [
        (format!("classDiagram\n  class B\n  class A[\"{m}\"]\n"), (3, 3)),
        // A relation's edge, a namespace and a note.
        (format!("classDiagram\n  class A\n  A --> B : {m}\n"), (3, 3)),
        (format!("classDiagram\n  class B\n  namespace N[\"{m}\"] {{\n    class A\n  }}\n"), (3, 3)),
        (format!("classDiagram\n  class A\n  note for A \"{m}\"\n"), (3, 3)),
    ] {
        let (at, e) = failure_position(&source);
        assert_eq!(at, Some(expected), "{source:?}: {e}");
    }
}

#[test]
fn er_failures_name_where_the_element_is_declared() {
    let m = &failing_math();
    for (source, expected) in [
        (format!("erDiagram\n  B\n  A {{\n    string name \"{m}\"\n  }}\n"), (3, 3)),
        (format!("erDiagram\n  C\n  A ||--o{{ B : \"{m}\"\n"), (3, 3)),
    ] {
        let (at, e) = failure_position(&source);
        assert_eq!(at, Some(expected), "{source:?}: {e}");
    }
}

#[test]
fn requirement_failures_name_where_the_element_is_declared() {
    let m = &failing_math();
    for (source, expected) in [
        (
            format!("requirementDiagram\n  element e {{\n  }}\n  requirement r {{\n    id: 1\n    text: \"{m}\"\n  }}\n"),
            (4, 3),
        ),
        // A quoted name: the statement, not the token after the quote.
        (format!("requirementDiagram\n  element e {{\n  }}\n  element \"{m}\" {{\n  }}\n"), (4, 3)),
    ] {
        let (at, e) = failure_position(&source);
        assert_eq!(at, Some(expected), "{source:?}: {e}");
    }
}

#[test]
fn state_failures_name_where_the_element_is_declared() {
    let m = &failing_math();
    for (source, expected) in [
        (format!("stateDiagram-v2\n  s0\n  s1 : {m}\n"), (3, 3)),
        (format!("stateDiagram-v2\n  s0\n  s1 --> s2 : {m}\n"), (3, 3)),
        // A composite state, at its statement rather than its id.
        (format!("stateDiagram-v2\n  s0\n  state \"{m}\" as S {{\n    a --> b\n  }}\n"), (3, 3)),
        (format!("stateDiagram-v2\n  s0\n  state S {{\n    a --> b\n  }}\n  S : {m}\n"), (3, 3)),
        (format!("stateDiagram-v2\n  s0\n  note right of s0 : {m}\n"), (3, 3)),
    ] {
        let (at, e) = failure_position(&source);
        assert_eq!(at, Some(expected), "{source:?}: {e}");
    }
}

#[test]
fn mindmap_failures_name_where_the_node_is_declared() {
    let m = &failing_math();
    for (source, expected) in [
        (format!("mindmap\n  root((\"{m}\"))\n"), (2, 3)),
        (format!("mindmap\n  root\n    a\n    child[\"{m}\"]\n"), (4, 5)),
    ] {
        let (at, e) = failure_position(&source);
        assert_eq!(at, Some(expected), "{source:?}: {e}");
    }
}

#[test]
fn usecase_failures_name_where_the_element_is_declared() {
    let m = &failing_math();
    for (source, expected) in [
        (format!("usecase-beta\n  A(A)\n  B(\"{m}\")\n"), (3, 3)),
        (format!("usecase-beta\n  A(A)\n  B(B)\n  A -- \"{m}\" --> B\n"), (4, 3)),
    ] {
        let (at, e) = failure_position(&source);
        assert_eq!(at, Some(expected), "{source:?}: {e}");
    }
}

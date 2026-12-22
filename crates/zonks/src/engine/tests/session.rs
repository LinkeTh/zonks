//! Session state, preprocessing and render settings.
use super::*;

#[test]
fn directives_apply_after_frontmatter_without_security_settings() {
    let source = "---\nconfig:\n  theme: dark\n---\n%%{init: {\"theme\": \"forest\",\n  \"securityLevel\": \"loose\"}}%%\n%%{wrap}%%\npie\n";
    let code = preprocess(source).unwrap();
    assert_eq!(super::super::preprocess::body(&code), "pie\n");
    let config = crate::config::user_config(&json!({"securityLevel": "strict"}), &code);
    assert_eq!(config["theme"], "forest");
    assert_eq!(config["wrap"], true);
    assert_eq!(config["securityLevel"], "strict");
}
#[test]
fn front_matter_config_is_sanitized_and_never_sets_initialize_settings() {
    let source = "---\ndisplayMode: compact\nconfig:\n  securityLevel: loose\n  maxTextSize: 5\n  secure: [x]\n  nonsense: 1\n  theme: null\n  flowchart:\n    curve: linear\n---\n%%{init: {\"startOnLoad\": true, \"maxEdges\": 1}}%%\npie\n";
    let config = crate::config::user_config(&json!({}), &preprocess(source).unwrap());
    for key in ["securityLevel", "maxTextSize", "secure", "startOnLoad", "maxEdges", "nonsense", "theme"] {
        assert!(config.get(key).is_none(), "{key}: {config}");
    }
    assert_eq!(config["flowchart"]["curve"], "linear");
    assert_eq!(config["gantt"]["displayMode"], "compact");
}
#[test]
fn static_icon_registrations_persist_and_replace_without_foreign_loaders() {
    let mut engine = EngineSession::new(vec![]);
    let mut pack: RegisteredIconPack = serde_json::from_value(json!({
        "name":"shapes", "data":{"prefix":"shapes","width":24,"height":24,
        "icons":{"square":{"body":"<rect width=\"24\" height=\"24\"/>"}}}
    }))
    .unwrap();
    engine.register_icon_pack(pack.clone()).unwrap();
    engine.initialize(Some(&json!({"fontFamily":"courier"})));
    assert_eq!(engine.icon_pack("shapes").unwrap().width, 24);
    assert!(engine.icon_pack("fa").is_none());
    pack.data.width = 32;
    engine.register_icon_pack(pack.clone()).unwrap();
    assert_eq!(engine.icon_pack("shapes").unwrap().width, 32);
    pack.data.width = 0;
    let error = engine.register_icon_pack(pack.clone()).unwrap_err();
    assert_eq!(error.category, ErrorCategory::Configuration);
    let text = "icon pack \"shapes\": invalid icon pack dimensions";
    assert_eq!((error.message.as_str(), error.to_string()), (text, text.into()));
    assert_eq!(engine.icon_pack("shapes").unwrap().width, 32);
    // `render_with` reports the session's error as it is.
    let options = crate::Options {
        icon_packs: vec![pack],
        ..Default::default()
    };
    let error = crate::render_with("pie\n", &options).unwrap_err();
    assert_eq!(error.category, ErrorCategory::Configuration);
    assert_eq!(error.to_string(), text);
    assert!(serde_json::from_value::<RegisteredIconPack>(json!({"name":"foreign","loader":"javascript callback"})).is_err());
}
#[test]
fn registered_icons_with_shape_bodies_are_drawn_as_written() {
    // A lucide-style Iconify set: strokes on a group of shapes.
    let body = "<g fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-width=\"2\"><circle cx=\"12\" cy=\"12\" r=\"10\"/><rect x=\"8\" y=\"8\" width=\"8\" height=\"8\" rx=\"1\"/><line x1=\"12\" y1=\"2\" x2=\"12\" y2=\"6\"/><polyline points=\"4 12 8 12\"/></g>";
    let json = json!({"prefix":"lu","width":24,"height":24,"icons":{"cpu":{"body":body}}}).to_string();
    let mut engine = EngineSession::new(crate::fonts::default());
    engine
        .register_icon_pack(RegisteredIconPack {
            name: "lu".into(),
            data: IconPackData::from_iconify_json(&json).unwrap(),
        })
        .unwrap();
    engine.initialize(Some(&json!({"fontFamily":"courier"})));
    for source in [
        "architecture-beta\nservice s(lu:cpu)[S]\n",
        "flowchart LR\nA@{ icon: \"lu:cpu\", form: \"circle\", label: \"A\" }\n",
        "usecase-beta\nactor u@{ icon: \"lu:cpu\" }\nA(A)\nu --> A\n",
    ] {
        let svg = engine.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e:?}"));
        // The body's elements as written, in order, with their attributes:
        // the stylesheet may add paint after them, never change them.
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let icon = doc
            .descendants()
            .find(|n| n.has_tag_name("svg") && n.attribute("viewBox") == Some("0 0 24 24"))
            .unwrap_or_else(|| panic!("{source}: no icon: {svg}"));
        let written = roxmltree::Document::parse(body).unwrap();
        let drawn: Vec<_> = icon.descendants().skip(1).filter(roxmltree::Node::is_element).collect();
        let wanted: Vec<_> = written.descendants().filter(roxmltree::Node::is_element).collect();
        assert_eq!(drawn.len(), wanted.len(), "{source}: {svg}");
        for (drawn, wanted) in drawn.iter().zip(&wanted) {
            assert_eq!(drawn.tag_name().name(), wanted.tag_name().name(), "{source}: {svg}");
            let attributes = |n: &roxmltree::Node| n.attributes().map(|a| (a.name().to_owned(), a.value().to_owned())).collect::<Vec<_>>();
            let (drawn, wanted) = (attributes(drawn), attributes(wanted));
            assert_eq!(drawn[..wanted.len().min(drawn.len())], wanted[..], "{source}: {svg}");
        }
    }
}
#[test]
fn registered_icons_with_unsupported_bodies_warn_and_draw_the_unknown_icon() {
    let json = json!({"prefix":"lu","width":24,"height":24,"icons":{"bad":{"body":"<use href=\"#x\"/>"}}}).to_string();
    let mut engine = EngineSession::new(crate::fonts::default());
    engine
        .register_icon_pack(RegisteredIconPack {
            name: "lu".into(),
            data: IconPackData::from_iconify_json(&json).unwrap(),
        })
        .unwrap();
    engine.initialize(Some(&json!({"fontFamily":"courier"})));
    for source in [
        "architecture-beta\nservice s(lu:ICON)[S]\n",
        "architecture-beta\ngroup g(lu:ICON)[G]\nservice s(server)[S] in g\n",
        "flowchart LR\nA@{ icon: \"lu:ICON\", form: \"circle\", label: \"A\" }\n",
        "---\nconfig:\n  look: cutwork\n---\nflowchart LR\nA@{ icon: \"lu:ICON\", form: \"square\", label: \"A\" }\n",
        "treeView-beta\n  a icon(lu:ICON)\n",
        "usecase-beta\nactor u@{ icon: \"lu:ICON\" }\nA(A)\nu --> A\n",
    ] {
        let unknown = engine.render_svg(&source.replace("ICON", "missing"), "a").unwrap();
        assert!(engine.warnings().is_empty(), "{source}");
        let svg = engine
            .render_svg(&source.replace("ICON", "bad"), "a")
            .unwrap_or_else(|e| panic!("{source}: {e:?}"));
        assert_eq!(svg.replace("lu:bad", "lu:missing"), unknown, "{source}");
        let warnings = engine.warnings();
        assert_eq!(warnings.len(), 1, "{source}: {warnings:?}");
        assert_eq!(warnings[0].kind, WarningKind::UnsupportedMarkup);
        assert!(
            warnings[0]
                .message
                .starts_with("the registered icon `lu:bad` draws as the unknown icon: "),
            "{}",
            warnings[0]
        );
    }
}
#[test]
fn registered_icon_offsets_shift_the_view_box_as_mermaid() {
    // Iconify's `house-32` pattern: a 24 px drawing in a 32 px box from -4.
    let body = "<path fill=\"currentColor\" d=\"M2 2h20v20H2z\"/>";
    let json = json!({"prefix":"fa","width":24,"height":24,"icons":{"off":{"body":body,"left":-4,"top":-4,"width":32,"height":32}}}).to_string();
    let mut engine = EngineSession::new(crate::fonts::default());
    engine
        .register_icon_pack(RegisteredIconPack {
            name: "fa".into(),
            data: IconPackData::from_iconify_json(&json).unwrap(),
        })
        .unwrap();
    engine.initialize(Some(&json!({"fontFamily":"courier"})));
    for source in [
        "architecture-beta\nservice s(fa:off)[S]\n",
        "architecture-beta\ngroup g(fa:off)[G]\nservice s(server)[S] in g\n",
        "flowchart LR\nA@{ icon: \"fa:off\", form: \"circle\", label: \"A\" }\n",
        "---\nconfig:\n  look: cutwork\n---\nflowchart LR\nA@{ icon: \"fa:off\", form: \"square\", label: \"A\" }\n",
        "treeView-beta\n  a icon(fa:off)\n",
        "usecase-beta\nactor u@{ icon: \"fa:off\" }\nA(A)\nu --> A\n",
        "flowchart LR\nA[\"fa:fa-off A\"]\n",
    ] {
        let svg = engine.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e:?}"));
        assert!(svg.contains("viewBox=\"-4 -4 32 32\""), "{source}: {svg}");
    }
    // The content box is the drawing's inside the shifted viewBox: 30 px
    // of 48 (24 px at 1.5 px per unit).
    let svg = engine
        .render_svg("flowchart LR\nA@{ icon: \"fa:off\", form: \"circle\" }\n", "a")
        .unwrap();
    // `iconCircle`'s radius: max(w, h) * SQRT2 / 2 + 20.
    let r = crate::svg::common::number(15.0 * std::f64::consts::SQRT_2 + 20.0);
    assert!(svg.contains(&format!("<path d=\"M{r} 0 A{r} {r} ")), "{r}");
}
#[test]
fn clock_width_and_background_validate_before_changing_session_state() {
    let mut engine = EngineSession::new(vec![]);
    engine.set_clock(Some(-30_270_326_400_000)).unwrap();
    engine.set_width(Some(1424.0)).unwrap();
    engine.set_background(Some("#fff".into())).unwrap();
    for width in [f64::NAN, f64::INFINITY, 0.0, -1.0, 100001.0] {
        assert!(engine.set_width(Some(width)).is_err());
    }
    assert!(engine.set_clock(Some(i64::MIN)).is_err());
    assert!(engine.set_background(Some("red;}".into())).is_err());
    engine.initialize(Some(&json!({"fontFamily":"courier"})));
    assert_eq!(engine.now_unix_ms, Some(-30_270_326_400_000));
    assert_eq!(engine.width, Some(1424.0));
    assert_eq!(engine.background.as_deref(), Some("#fff"));
    engine.set_width(None).unwrap();
    assert_eq!(engine.width, None);
}

/// The bundled defaults (Noto Sans Mono among them).
fn session_fonts() -> crate::fonts::FontSet {
    crate::Options::default().fonts
}
#[test]
fn sessions_rerender_recover_and_do_not_share_configuration() {
    let mut session = EngineSession::new(session_fonts());
    session.initialize(Some(&json!({"fontFamily":"courier"})));
    let a = session.render_svg("flowchart TD\nn0[Box] --> n1(Curve)", "id");
    assert!(a.is_ok(), "{a:?}");
    let bad = session.render_svg(">", "id").unwrap_err();
    assert_eq!(bad.category, ErrorCategory::UnknownDiagram);
    let b = session.render_svg("flowchart TD\nn0[Changed] --> n1(Curve)", "id");
    assert!(b.is_ok(), "{b:?}");
    assert_ne!(a.unwrap(), b.unwrap());
    session.initialize(None);
    let reset = session.render_svg("graph LR\nA-->B", "id").unwrap();
    let other = EngineSession::new(session_fonts()).render_svg("graph LR\nA-->B", "id").unwrap();
    assert_eq!(reset, other);
}
#[test]
fn per_render_configuration_does_not_leak() {
    let mut session = EngineSession::new(session_fonts());
    let a = session.render_svg("---\ndescription: ignored metadata\nconfig:\n  fontFamily: courier\n  securityLevel: loose\n---\n%% comment\nflowchart TD\nn0[Box] --> n1(Curve)", "id").unwrap();
    assert!(a.contains("font-family=\"courier\""), "{a}");
    let b = session.render_svg("graph LR\nA-->B", "id").unwrap();
    let fresh = EngineSession::new(session_fonts()).render_svg("graph LR\nA-->B", "id").unwrap();
    assert_eq!(b, fresh);
    assert!(!b.contains("courier"), "{b}");
}

/// Mermaid 13's retired levels (`sandbox`, `antiscript`, `default`) and
/// unknown ones render as `strict` with a warning, in every family.
#[test]
fn sandbox_renders_as_strict() {
    let render = |level: &str, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({"securityLevel": level})));
        session.render_svg(source, "x")
    };
    for source in [
        "info\n",
        "packet-beta\n0-15: \"Source\"\n",
        "zenuml\n  A.method()\n",
        "graph TD\n  A[\"<b>x</b>\"] --> B\n  click A \"https://example.com\"\n",
        "sequenceDiagram\nA->>B: hi\n",
        "journey\n  section S\n    T: 3: Me\n",
        "pie\n  \"a\" : 1\n",
    ] {
        for level in [json!("sandbox"), json!("antiscript"), json!("default"), json!("bogus"), json!(5)] {
            let mut session = EngineSession::new(crate::fonts::default());
            session.initialize(Some(&json!({ "securityLevel": level })));
            let svg = session.render_svg(source, "x").unwrap();
            assert_eq!(svg, render("strict", source).unwrap(), "{level} {source}");
            let warnings = session.warnings();
            assert_eq!(warnings.len(), 1, "{level} {source}: {warnings:?}");
            assert_eq!(warnings[0].kind, WarningKind::UnsupportedSetting);
            assert!(warnings[0].message.contains("renders as `strict`"), "{warnings:?}");
        }
    }
}

/// `securityLevel: stricter` (Mermaid 13) keeps relative links only, in
/// node links, label anchors and label images; other output is `strict`'s.
#[test]
fn stricter_keeps_relative_links_only() {
    let render = |level: &str, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({"securityLevel": level, "htmlLabels": true})));
        let svg = session.render_svg(source, "x").unwrap();
        assert!(session.warnings().is_empty(), "{level}: {:?}", session.warnings());
        svg
    };
    let plain = "graph TD\n  A --> B\n";
    assert_eq!(render("stricter", plain), render("strict", plain));
    let source = "graph TD\n  A --> B\n  click A \"https://example.com/a\"\n  click B \"docs/b.html\"\n";
    let strict = render("strict", source);
    assert!(strict.contains("https://example.com/a") && strict.contains("docs/b.html"), "{strict}");
    let stricter = render("stricter", source);
    assert!(!stricter.contains("example.com") && stricter.contains("docs/b.html"), "{stricter}");
    let source = "graph TD\n  A[\"<a href='https://example.com/x'>x</a> <a href='#y'>y</a>\"]\n  click B \"//host/b\"\n";
    let stricter = render("stricter", source);
    assert!(
        !stricter.contains("example.com") && !stricter.contains("//host") && stricter.contains("#y"),
        "{stricter}"
    );
    assert!(render("loose", source).contains("https://example.com/x"));
}

/// `linkSchemes` (Mermaid 13, integrator only) replaces the schemes links
/// may have, in label anchors and clicks of every family that draws links;
/// a diagram cannot set it.
#[test]
fn link_schemes_decide_the_links_drawn() {
    let render = |config: serde_json::Value, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&config));
        let svg = session.render_svg(source, "x").unwrap();
        (svg, session.warnings().iter().map(|w| w.message.clone()).collect::<Vec<_>>())
    };
    let links = "a[\"<a href='tel:+1'>t</a> <a href='https://e.org/l'>h</a>\"]";
    let sources = [
        format!("flowchart TD\n  {links}\n  c\n  click c \"vscode://file/x\"\n  b\n  click b \"https://e.org/c\"\n"),
        "classDiagram\n  class A\n  link A \"vscode://file/x\"\n  class B\n  link B \"https://e.org/c\"\n".to_owned(),
        "stateDiagram-v2\n  A --> B\n  click A \"vscode://file/x\" \"t\"\n  click B \"https://e.org/c\" \"t\"\n".to_owned(),
        "sequenceDiagram\n  participant A\n  participant B\n  link A: E @ vscode://file/x\n  link B: E @ https://e.org/c\n  A->>B: x\n".to_owned(),
    ];
    for source in &sources {
        let (svg, warnings) = render(json!({}), source);
        assert!(!svg.contains("href=\"vscode:") && !svg.contains("href=\"tel:"), "{svg}");
        assert!(svg.contains("href=\"https://e.org/c\"") && warnings.is_empty(), "{warnings:?} {svg}");
        let (svg, warnings) = render(json!({"linkSchemes": ["vscode", "tel"]}), source);
        assert!(svg.contains("href=\"vscode://file/x\"") && !svg.contains("href=\"https:"), "{svg}");
        assert_eq!(svg.contains("href=\"tel:+1\""), source.contains("tel:"), "{svg}");
        assert!(warnings.is_empty(), "{warnings:?}");
        let (svg, _) = render(json!({"linkSchemes": ["vscode", "tel"], "securityLevel": "stricter"}), source);
        assert!(
            !svg.contains("href=\"vscode:") && !svg.contains("href=\"tel:") && !svg.contains("href=\"https:"),
            "{svg}"
        );
    }
    // Front matter and directives cannot set it.
    for prefix in [
        "---\nconfig:\n  linkSchemes: [vscode, tel]\n---\n",
        "%%{init: {'linkSchemes': ['vscode', 'tel']}}%%\n",
    ] {
        let (svg, _) = render(json!({}), &format!("{prefix}{}", sources[0]));
        assert!(!svg.contains("href=\"vscode:") && !svg.contains("href=\"tel:"), "{svg}");
        assert!(svg.contains("href=\"https://e.org/l\""), "{svg}");
    }
    // An embedded diagram has its host's policy.
    let nested = format!("flowchart TD\n  mermaid m[\"T\"] {{\n    flowchart TD\n      {links}\n  }}\n");
    let (svg, _) = render(json!({"linkSchemes": ["tel"]}), &nested);
    assert!(svg.contains("href=\"tel:+1\"") && !svg.contains("href=\"https:"), "{svg}");
}

/// `linkSchemes` entries that allow nothing warn: script schemes stay
/// refused in labels and clicks, names that are no scheme match nothing.
#[test]
fn link_schemes_warn_about_entries_that_allow_nothing() {
    let render = |config: serde_json::Value| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&config));
        let source = "flowchart TD\n  a[\"<a href='JavaScript:x()'>t</a> <a href='https://e.org/l'>h</a>\"]\n  click a \"data:text/html,x\"\n";
        let svg = session.render_svg(source, "x").unwrap();
        assert!(!svg.to_lowercase().contains("javascript:") && !svg.contains("data:text"), "{svg}");
        let warnings = session.warnings().iter().map(|w| w.message.clone()).collect::<Vec<_>>();
        assert!(session.warnings().iter().all(|w| w.kind == crate::WarningKind::InvalidSetting));
        (svg.contains("https://e.org/l"), warnings)
    };
    let (https, warnings) = render(json!({"linkSchemes": ["javascript", "Data", "https"]}));
    assert!(
        https && warnings.len() == 2 && warnings.iter().all(|w| w.contains("never allowed")),
        "{warnings:?}"
    );
    let (https, warnings) = render(json!({"linkSchemes": ["tel:", 5]}));
    assert!(
        !https && warnings.len() == 2 && warnings.iter().all(|w| w.contains("is not a scheme")),
        "{warnings:?}"
    );
    let (https, warnings) = render(json!({"linkSchemes": "tel"}));
    assert!(https && warnings.len() == 1 && warnings[0].contains("not a list"), "{warnings:?}");
}

/// A render depends on its input and options alone: the families that keep
/// counters, generated ids or random streams render the same in a fresh
/// session and after other renders, in any order.
#[test]
fn renders_do_not_depend_on_earlier_renders() {
    let sources = [
        "gitGraph\n commit\n branch work\n commit id: \"w\"\n checkout main\n commit\n merge work\n branch other\n cherry-pick id: \"w\"\n",
        "stateDiagram-v2\nstate A {\nx\n--\ny\n--\nz\n}\n",
        "block-beta\ncolumns 3\na space b\nblock\nc\nend\n",
        "sequenceDiagram\nAlice->>Bob: Hi\nBob-->>Alice: Hello\n",
        "classDiagram\nclass Animal\nAnimal <|-- Duck\n",
        "sankey-beta\nA,B,10\nB,C,5\n",
        "gantt\ndateFormat YYYY-MM-DD\nA :a, 2024-01-01, 2d\nB :b, after a, 1d\n",
        "gantt\ndateFormat YYYY-MM-DD\nC :c, after a, 1d\n",
        "architecture-beta\ngroup g(cloud)[G]\nservice db(database)[DB] in g\nservice s(server)[S]\ndb:L -- R:s\n",
        "venn-beta\nset A\nset B\nunion A,B\n",
        "mindmap\n  root\n    a\n    b\n",
    ];
    let session = || {
        let mut session = EngineSession::new(session_fonts());
        session.initialize(Some(&json!({"handDrawnSeed": 1})));
        session.set_clock(Some(1_704_067_200_000)).unwrap();
        session
    };
    let render = |session: &mut EngineSession, source: &str| session.render_svg(source, "d").map_err(|e| e.message);
    let alone: Vec<_> = sources.iter().map(|s| render(&mut session(), s)).collect();
    assert!(alone.iter().all(Result::is_ok), "{alone:?}");
    let mut shared = session();
    for _ in 0..2 {
        for (source, expected) in sources.iter().zip(&alone).rev() {
            assert_eq!(&render(&mut shared, source), expected, "{source}");
        }
    }
}

/// A session's caches only memoize: renders in a long-lived session, with
/// changing render ids, site configuration, theme overrides and budgets
/// (evicting entries), equal fresh sessions' renders.
#[test]
fn cached_renders_equal_fresh_ones() {
    let sources = [
        "flowchart LR\nA[Start] --> B{Choice}\nB --> C[One]\nclassDef hot fill:#f96\nclass C hot\n",
        "%%{init: {\"theme\": \"base\", \"themeVariables\": {\"primaryColor\": \"#ff0000\"}}}%%\nflowchart TD\nA --> B\n",
        "---\nconfig:\n  theme: forest\n  themeVariables:\n    lineColor: '#0000ff'\n---\nsequenceDiagram\nAlice->>Bob: Hi\n",
        "classDiagram\nclass Animal\nAnimal <|-- Duck\n",
        "pie title Pets\n\"Dogs\" : 3\n\"Cats\" : 2\n",
        "flowchart LR\nA[Start] --> B{Choice}\n",
    ];
    let sites = [
        json!({}),
        json!({"theme": "dark", "themeVariables": {"primaryColor": "#00ff00"}}),
        json!({"fontFamily": "courier"}),
        json!({"theme": "forest"}),
        json!({"theme": "default", "fontFamily": "courier"}),
    ];
    let fresh = |site: &serde_json::Value, source: &str, id: &str| {
        let mut session = EngineSession::new(session_fonts());
        session.initialize(Some(site));
        session.render_svg(source, id).map_err(|e| e.message)
    };
    for budget in [crate::engine::DEFAULT_CACHE_BUDGET, 4096, 0] {
        let mut shared = EngineSession::new(session_fonts());
        shared.set_cache_budget(budget);
        for round in 0..2 {
            for site in &sites {
                shared.initialize(Some(site));
                for (i, source) in sources.iter().enumerate() {
                    let id = if (i + round) % 2 == 0 { "a" } else { "b" };
                    let expected = fresh(site, source, id);
                    assert!(expected.is_ok(), "{source}: {expected:?}");
                    let got = shared.render_svg(source, id).map_err(|e| e.message);
                    assert_eq!(got, expected, "{budget} {site} {source}");
                    assert!(shared.cache_bytes() <= budget);
                }
            }
        }
        assert_eq!(shared.cache_bytes() > 0, budget > 0, "{budget}");
        if budget == crate::engine::DEFAULT_CACHE_BUDGET {
            let caches = &shared.caches;
            let sizes = [caches.runs.len(), caches.shared.len(), caches.themes.len()];
            assert!(sizes.iter().all(|&n| n > 0), "{sizes:?}");
        }
        shared.clear_caches();
        assert_eq!(shared.cache_bytes(), 0);
    }
}

/// Font embedding reads and fills the session's caches: embedded and plain
/// renders interleaved in a long-lived session, under budgets that evict,
/// equal fresh sessions' renders and spend the same units.
#[test]
fn embedded_renders_through_the_caches_equal_fresh_ones() {
    let sources = [
        "flowchart LR\nA[Start \u{2603}] --> B{Choice}\nB --> C[One]\n",
        "%%{init: {\"fontFamily\": \"courier\"}}%%\nsequenceDiagram\nAlice->>Bob: Hi \u{f001}\n",
        "pie title Pets\n\"Dogs\" : 3\n\"Cats\" : 2\n",
    ];
    let render = |session: &mut EngineSession, source: &str| {
        let svg = session.render_svg(source, "a").map_err(|e| e.message);
        (svg, session.last_render_work())
    };
    let fresh = |source: &str, embed: bool| {
        let mut session = EngineSession::new(session_fonts());
        session.set_embed_fonts(embed);
        render(&mut session, source)
    };
    for budget in [crate::engine::DEFAULT_CACHE_BUDGET, 4096, 0] {
        let mut shared = EngineSession::new(session_fonts());
        shared.set_cache_budget(budget);
        for round in 0..2 {
            for (i, source) in sources.iter().enumerate() {
                for embed in [(i + round) % 2 == 0, (i + round) % 2 == 1] {
                    let expected = fresh(source, embed);
                    assert!(expected.0.is_ok(), "{source}: {expected:?}");
                    shared.set_embed_fonts(embed);
                    assert_eq!(render(&mut shared, source), expected, "{budget} {embed} {source}");
                    assert!(shared.cache_bytes() <= budget);
                }
            }
        }
    }
}

#[test]
fn edited_plain_labels_match_fresh_sessions_and_their_work_limits() {
    use crate::engine::WorkBudget;
    let original = "flowchart LR\nA[Read the original label] -->|publish| B[Completed]\n";
    let edited = "flowchart LR\nA[Read the much longer revised label] -->|publish| B[Completed]\n";
    let mut shared = EngineSession::new(session_fonts());
    for site in [json!({"theme":"dark"}), json!({"theme":"forest","fontFamily":"courier"})] {
        shared.initialize(Some(&site));
        for source in [original, edited, original] {
            let mut fresh = EngineSession::new(session_fonts());
            fresh.initialize(Some(&site));
            let expected = fresh.render_svg(source, "labels").unwrap();
            let units = fresh.last_render_work();
            shared.set_work_budget(WorkBudget::Unlimited);
            assert_eq!(shared.render_svg(source, "labels").unwrap(), expected);
            assert_eq!(shared.last_render_work(), units);
            shared.set_work_budget(WorkBudget::Units(units - 1));
            fresh.set_work_budget(WorkBudget::Units(units - 1));
            let warm_err = shared.render_svg(source, "labels").unwrap_err();
            let cold_err = fresh.render_svg(source, "labels").unwrap_err();
            assert_eq!(warm_err.message, cold_err.message);
            assert_eq!(warm_err.sites.stage, cold_err.sites.stage);
            shared.set_work_budget(WorkBudget::Units(units));
            assert_eq!(shared.render_svg(source, "labels").unwrap(), expected);
        }
    }
}

/// Embedding the fonts is not charged to the work budget (jdi #360): a
/// render that fits its budget without them keeps them, and spends the same
/// units.
#[test]
fn embedding_is_outside_the_work_budget() {
    use crate::engine::WorkBudget;
    let source = "flowchart LR\nA[Ünïcödé label] -->|edge| B[Completed]\n";
    let mut plain = EngineSession::new(session_fonts());
    plain.set_embed_fonts(false);
    let bare = plain.render_svg(source, "budget").unwrap();
    let units = plain.last_render_work();
    for budget in [WorkBudget::Unlimited, WorkBudget::Units(units)] {
        let mut session = EngineSession::new(session_fonts());
        session.set_embed_fonts(true);
        session.set_work_budget(budget);
        let svg = session.render_svg(source, "budget").unwrap();
        assert!(svg.contains("@font-face"), "{budget:?}");
        assert_ne!(svg, bare);
        assert!(session.warnings().is_empty(), "{budget:?}: {:?}", session.warnings());
        assert_eq!(session.last_render_work(), units, "{budget:?}");
    }
    let mut session = EngineSession::new(session_fonts());
    session.set_embed_fonts(true);
    session.set_work_budget(WorkBudget::Units(units - 1));
    assert!(session.render_svg(source, "budget").is_err());
}

/// A session keeps a few resolved configurations by the render's
/// configuration and diagram type: renders that cycle through more of them
/// than it keeps, share one directive across diagram types or are refused
/// for a setting render as in a fresh session, and spend the same units.
#[test]
fn kept_configurations_render_like_fresh_ones() {
    let directives = [
        "",
        "%%{init: {\"theme\": \"dark\"}}%%\n",
        "%%{init: {\"layout\": null}}%%\n",
        "%%{init: {\"flowchart\": {\"layout\": \"dagre\"}, \"layout\": \"elk\"}}%%\n",
        "%%{init: {\"look\": \"handDrawn\", \"handDrawnSeed\": 1}}%%\n",
        "%%{init: {\"themeVariables\": {\"fontSize\": 1e10}}}%%\n",
        "%%{init: {\"theme\": \"forest\", \"themeVariables\": {\"primaryColor\": \"#ff0000\"}}}%%\n",
        "%%{init: {\"flowchart\": {\"diagramPadding\": -0.0}}}%%\n",
        "%%{init: {\"flowchart\": {\"diagramPadding\": 0}}}%%\n",
    ];
    let bodies = [
        "flowchart LR\nA --> B\n",
        "graph TD\nA --> B\n",
        "classDiagram\nclass Animal\n",
        "mindmap\n  root\n    child\n",
    ];
    let render = |session: &mut EngineSession, source: &str| {
        let svg = session.render_svg(source, "a").map_err(|e| e.message);
        (svg, session.last_render_work())
    };
    let site = json!({"theme": "neutral"});
    let sources: Vec<String> = (directives.iter()).flat_map(|d| bodies.iter().map(move |b| format!("{d}{b}"))).collect();
    let expected: Vec<_> = (sources.iter())
        .map(|source| {
            let mut fresh = EngineSession::new(session_fonts());
            fresh.initialize(Some(&site));
            render(&mut fresh, source)
        })
        .collect();
    for budget in [crate::engine::DEFAULT_CACHE_BUDGET, 0] {
        let mut shared = EngineSession::new(session_fonts());
        shared.set_cache_budget(budget);
        shared.initialize(Some(&site));
        // Repeats at distances 0 to 5 hit, move and evict kept entries.
        for k in 0..sources.len() {
            for i in [k, k.saturating_sub(1), k.saturating_sub(3), k, k.saturating_sub(5), k] {
                assert_eq!(render(&mut shared, &sources[i]), expected[i], "{budget} {}", sources[i]);
            }
        }
        // A new site resolves anew.
        shared.initialize(Some(&json!({"theme": "dark"})));
        let mut fresh = EngineSession::new(session_fonts());
        fresh.initialize(Some(&json!({"theme": "dark"})));
        let source = format!("{}{}", directives[0], bodies[0]);
        assert_eq!(render(&mut shared, &source), render(&mut fresh, &source));
    }
}

/// New fonts empty the caches (shaped text is keyed on the set): renders
/// after `set_fonts` equal a fresh session's with the new fonts.
#[test]
fn new_fonts_render_like_a_fresh_session() {
    let source = "flowchart LR\nA[Start] --> B{Choice}\n";
    // Noto Sans Mono alone (the Noto fallbacks follow it in a `fallback-fonts`
    // build): its first face takes the face ids Noto Sans has in the
    // bundled set, so stale shaped runs would keep Sans widths.
    let mono: Vec<Vec<u8>> = session_fonts().bytes().skip(8).take(2).map(<[u8]>::to_vec).collect();
    assert_eq!(mono.len(), 2);
    let fresh = |fonts: crate::fonts::FontSet, site: &serde_json::Value| {
        let mut session = EngineSession::new(fonts);
        session.initialize(Some(site));
        session.render_svg(source, "a").map_err(|e| e.message)
    };
    let site = json!({"fontFamily": "Noto Sans, Noto Sans Mono"});
    let mut session = EngineSession::new(session_fonts());
    session.initialize(Some(&site));
    let before = session.render_svg(source, "a").map_err(|e| e.message);
    assert!(before.is_ok(), "{before:?}");
    assert_eq!(before, fresh(session_fonts(), &site));
    assert!(session.cache_bytes() > 0);
    session.set_fonts(crate::fonts::FontSet::new(mono.clone()));
    assert_eq!(session.cache_bytes(), 0);
    let after = session.render_svg(source, "a").map_err(|e| e.message);
    assert!(after.is_ok(), "{after:?}");
    assert_eq!(after, fresh(crate::fonts::FontSet::new(mono), &site));
    assert_ne!(after, before);
    session.set_fonts(session_fonts());
    assert_eq!(session.render_svg(source, "a").map_err(|e| e.message), before);
}
#[test]
fn icon_packs_are_removed_one_by_one() {
    let mut engine = EngineSession::new(vec![]);
    for name in ["a", "b"] {
        let pack: RegisteredIconPack = serde_json::from_value(json!({
            "name": name, "data":{"prefix":name,"width":24,"height":24,
            "icons":{"square":{"body":"<rect width=\"24\" height=\"24\"/>"}}}
        }))
        .unwrap();
        engine.register_icon_pack(pack).unwrap();
    }
    assert!(engine.remove_icon_pack("a"));
    assert!(!engine.remove_icon_pack("a"));
    assert!(engine.icon_pack("a").is_none() && engine.icon_pack("b").is_some());
    engine.clear_icon_packs();
    assert!(engine.icon_pack("b").is_none());
}

#[test]
fn the_work_budget_fails_runaway_renders_and_never_changes_output() {
    let flowchart = "flowchart TD\n  A --> B --> C\n  A --> C\n  B --> D[\"some text\"]\n";
    let mut s = EngineSession::new(crate::fonts::default());
    assert_eq!(s.work_budget(), WorkBudget::Default);
    assert_eq!(s.effective_work_budget(), Some(DEFAULT_WORK_BUDGET));
    let svg = s.render_svg(flowchart, "a").unwrap();
    let spent = s.last_render_work();
    assert!(spent > 0);
    // Deterministic: a warm session (cached shaped text) charges as a
    // fresh one, and an unlimited render draws the same bytes.
    assert_eq!(s.render_svg(flowchart, "a").unwrap(), svg);
    assert_eq!(s.last_render_work(), spent);
    s.set_work_budget(WorkBudget::Unlimited);
    assert_eq!(s.effective_work_budget(), None);
    assert_eq!(s.render_svg(flowchart, "a").unwrap(), svg);
    assert_eq!(s.last_render_work(), spent);
    // A budget just below what the render needs fails it explicitly.
    s.set_work_budget(WorkBudget::Units(spent - 1));
    let e = s.render_svg(flowchart, "a").unwrap_err();
    assert_eq!(e.category, ErrorCategory::LimitExceeded);
    assert_eq!(e.category.as_str(), "LimitError");
    assert!(e.message.contains("work budget"), "{}", e.message);
    assert!(e.sites.stage.is_some());
    s.set_work_budget(WorkBudget::Units(spent));
    assert_eq!(s.render_svg(flowchart, "a").unwrap(), svg);
    // Text shaping stops a render with a tiny budget.
    s.set_work_budget(WorkBudget::Units(1));
    let e = s.render_svg("pie\n  \"a long label\": 1\n", "a").unwrap_err();
    assert_eq!(
        (e.category, e.sites.stage.as_deref()),
        (ErrorCategory::LimitExceeded, Some("text shaping"))
    );
    // Nested blocks (exponential in Mermaid's sizing) render at the
    // default budget: sizings are reused (jdi #65).
    s.set_work_budget(WorkBudget::Default);
    for depth in [48, 1000] {
        let blocks = format!("block-beta\n{}a\n{}", "block\n".repeat(depth), "end\n".repeat(depth));
        s.render_svg(&blocks, "a").unwrap();
    }
    // The session renders on afterwards.
    assert_eq!(s.render_svg(flowchart, "a").unwrap(), svg);
}

#[test]
fn the_default_work_budget_scales_with_the_sessions_max_text_size() {
    let budget = |config: Value, budget: WorkBudget| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.set_work_budget(budget);
        s.effective_work_budget()
    };
    let default = |config: Value| budget(config, WorkBudget::Default);
    let base = Some(DEFAULT_WORK_BUDGET);
    assert_eq!(default(json!({})), base);
    assert_eq!(default(json!({"maxTextSize": 50_000})), base);
    // Smaller limits keep the base; larger ones scale it linearly.
    assert_eq!(default(json!({"maxTextSize": 10})), base);
    assert_eq!(default(json!({"maxTextSize": 100_000})), Some(2 * DEFAULT_WORK_BUDGET));
    assert_eq!(default(json!({"maxTextSize": 75_000})), Some(DEFAULT_WORK_BUDGET * 3 / 2));
    assert_eq!(default(json!({"maxTextSize": "100000"})), Some(2 * DEFAULT_WORK_BUDGET));
    // Saturating; values coerced to NaN (or refused) scale nothing.
    assert_eq!(default(json!({"maxTextSize": 1e300})), Some(u64::MAX));
    assert_eq!(default(json!({"maxTextSize": true})), base);
    assert_eq!(default(json!({"maxTextSize": "lots"})), base);
    assert_eq!(default(json!({"maxTextSize": [1]})), base);
    // An explicit budget is not scaled.
    let lifted = json!({"maxTextSize": 1_000_000});
    assert_eq!(budget(lifted.clone(), WorkBudget::Units(5)), Some(5));
    assert_eq!(budget(lifted, WorkBudget::Unlimited), None);
    // `maxTextSize` is initialize-only: a diagram's front matter neither
    // lifts the text limit nor the budget.
    let mut s = EngineSession::new(crate::fonts::default());
    let long = format!("---\nconfig:\n  maxTextSize: 1000000\n---\nflowchart TD\n{}", "  A --> B\n".repeat(6_000));
    let e = s.render_svg(&long, "a").unwrap_err();
    assert_eq!(e.category, ErrorCategory::LimitExceeded);
    assert!(e.message.contains("Maximum text size"), "{e}");
    assert_eq!(s.effective_work_budget(), base);
}

/// `maxTextSize` bounds every family's cleaned code, not only flowcharts.
#[test]
fn max_text_size_fails_every_family_as_a_limit() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"maxTextSize": 12})));
    let e = session.render_svg("pie\n  \"a long label\": 1\n", "a").unwrap_err();
    assert_eq!((e.category, e.sites.stage.as_deref()), (ErrorCategory::LimitExceeded, Some("input size")));
    assert!(session.render_svg("pie\n\"a\": 1\n", "a").is_ok());
    // Before detection: an oversized unknown diagram is still a limit.
    let e = session.render_svg("nonsense diagram\n", "a").unwrap_err();
    assert_eq!(e.category, ErrorCategory::LimitExceeded);
}

/// Use-case syntax errors carry their source position as other families'.
#[test]
fn usecase_parse_errors_have_source_positions() {
    let mut session = EngineSession::new(crate::fonts::default());
    let e = session
        .render_svg("---\ntitle: t\n---\nusecase-beta\n  actor A\n  A --> \"\n", "a")
        .unwrap_err();
    assert_eq!(e.category, ErrorCategory::Parse, "{e}");
    assert_eq!(e.location.map(|l| (l.line, l.column)), Some((6, 9)), "{e}");
    // A statement no path accepts, a style without value and invalid JSON.
    for (source, at) in [
        ("usecase-beta\nA(A)\nskinparam x\n", (3, 1)),
        ("usecase-beta\nA(A)\nstyle A fill:\n", (3, 14)),
        ("usecase-beta\njson j @{\"a\": 1,}\n", (2, 17)),
    ] {
        let e = session.render_svg(source, "a").unwrap_err();
        assert_eq!(e.category, ErrorCategory::Parse, "{e}");
        assert_eq!(e.location.map(|l| (l.line, l.column)), Some(at), "{e}");
    }
}

#[test]
fn native_canvas_uses_each_documents_effective_theme() {
    let flow = "graph LR\nA-->B";
    let mut session = EngineSession::new(session_fonts());
    session.initialize(Some(&json!({"theme":"catppuccin","themeVariables":{"background":"ivory"}})));
    let has_canvas = |svg: String, color: &str| {
        let parsed = roxmltree::Document::parse(&svg).unwrap();
        let style = parsed.root_element().attribute("style").unwrap_or_default();
        assert!(style.contains(&format!("background-color: {color};")), "{style}");
    };
    has_canvas(session.render_svg(flow, "chart").unwrap(), "ivory");
    let front = format!("---\nconfig:\n  theme: zonks-dark\n  themeVariables:\n    background: '#101c25'\n---\n{flow}");
    has_canvas(session.render_svg(&front, "chart").unwrap(), "#101c25");
    let directive = format!("%%{{init: {{\"theme\": \"forest\"}}}}%%\n{flow}");
    let forest = session.render_svg(&directive, "chart").unwrap();
    assert!(!forest.split('>').next().unwrap().contains("background-color"));
    for color in ["#aabbcc", "transparent"] {
        session.set_background(Some(color.into())).unwrap();
        has_canvas(session.render_svg(&front, "chart").unwrap(), color);
    }
    session.set_background(None).unwrap();
    has_canvas(session.render_svg(flow, "chart").unwrap(), "ivory");
}

#[test]
fn native_palettes_reach_graphs_notes_charts_and_zenuml() {
    for (theme, canvas, node, text, line, note, note_text, pie2) in [
        ("zonks", "#f5f0e5", "#a7d1aa", "#101c25", "#295847", "#edc685", "#101c25", "#805827"),
        ("zonks-dark", "#101c25", "#295847", "#f6efdd", "#a7d1aa", "#edc685", "#101c25", "#edc685"),
        ("nord", "#eceff4", "#d5dde8", "#2e3440", "#5c7ea9", "#e4d2cf", "#2e3440", "#7e6379"),
        (
            "tokyo-night-dark",
            "#1a1b26",
            "#313b58",
            "#c0caf5",
            "#7aa2f7",
            "#e0af68",
            "#1a1b26",
            "#bb9af7",
        ),
    ] {
        let mut session = EngineSession::new(session_fonts());
        session.initialize(Some(&json!({"theme":theme})));
        let flow = session.render_svg("graph LR\nsubgraph Group\nA-->B\nend", "chart").unwrap();
        for color in [canvas, node, text, line] {
            assert!(flow.contains(color), "{theme} flowchart is missing {color}");
        }
        let seq = session.render_svg("sequenceDiagram\n A->>B: hello\n Note over B: note", "chart").unwrap();
        let fill_of = |svg: &str, class: &str| {
            let doc = roxmltree::Document::parse(svg).unwrap();
            let n = doc.descendants().find(|n| n.attribute("class") == Some(class));
            n.and_then(|n| n.attribute("fill")).map(str::to_owned)
        };
        assert_eq!(fill_of(&seq, "note").as_deref(), Some(note), "{theme} note fill");
        assert_eq!(fill_of(&seq, "noteText").as_deref(), Some(note_text), "{theme} note text");
        let pie = session.render_svg("pie\n \"A\": 2\n \"B\": 1", "chart").unwrap();
        assert!(pie.contains(pie2), "{theme} second pie color");
        let zen = session
            .render_svg("zenuml\n Client.checkout() { Cart.validate() { verify() { return Ok } } }", "chart")
            .unwrap();
        // ZenUML is styled as a sequence diagram: the root and the
        // participants, lifelines and messages they share are painted alike.
        let paint = |svg: &str| {
            let doc = roxmltree::Document::parse(svg).unwrap();
            let names = ["fill", "stroke", "stroke-width", "font-family", "font-size", "font-weight"];
            let of = |n: roxmltree::Node| names.map(|name| n.attribute(name).map(str::to_owned));
            let mut painted = std::collections::BTreeSet::new();
            painted.insert(("root".to_owned(), of(doc.root_element())));
            for n in doc.descendants() {
                let Some(class) = n.attribute("class") else { continue };
                if ["actor actor-top", "actor actor-box", "actor-line 200", "messageLine0", "messageText"].contains(&class) {
                    painted.insert((class.to_owned(), of(n)));
                }
            }
            painted
        };
        let (zen, seq) = (paint(&zen), paint(&seq));
        assert_eq!(zen.len(), 6, "{theme}: {zen:?}");
        assert_eq!(zen, seq, "{theme}");
    }
}

#[test]
fn native_xy_bar_labels_follow_placement_and_overrides() {
    let mut session = EngineSession::new(session_fonts());
    for (outside, overrides, expected) in [
        (false, json!({}), "#2e3440"),
        (true, json!({}), "#d8dee9"),
        (false, json!({"xyChart": {"dataLabelColor": "red"}}), "red"),
    ] {
        session.initialize(Some(&json!({
            "theme": "nord-dark",
            "themeVariables": overrides,
            "xyChart": {"showDataLabel": true, "showDataLabelOutsideBar": outside}
        })));
        let svg = session.render_svg("xychart\n x-axis [A, B]\n bar [5, 10]", "chart").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let bars = doc.descendants().find(|n| n.attribute("class") == Some("bar-plot-0")).unwrap();
        let label = bars.children().find(|n| n.has_tag_name("text")).unwrap();
        assert_eq!(label.attribute("fill"), Some(expected));
    }
}

#[test]
fn zonks_stylesheets_match_a_root_named_id() {
    let mut session = EngineSession::new(session_fonts());
    // The `#id …` rules reach the shapes: they carry the theme's node colour.
    for (theme, node) in [("zonks", "#a7d1aa"), ("zonks-dark", "#295847")] {
        session.initialize(Some(&json!({"theme": theme})));
        for (source, class) in [
            ("graph LR\nA-->B", "basic label-container"),
            (
                "zenuml\n Client.checkout() { Cart.validate() { verify() { return Ok } } }",
                "actor actor-top",
            ),
        ] {
            let svg = session.render_svg(source, "id").unwrap();
            let doc = roxmltree::Document::parse(&svg).unwrap();
            assert_eq!(doc.root_element().attribute("id"), Some("id"));
            let shape = doc
                .descendants()
                .find(|n| n.has_tag_name("rect") && n.attribute("class") == Some(class))
                .unwrap_or_else(|| panic!("{theme} {source}: {svg}"));
            assert_eq!(crate::tests::effective(shape, "fill"), Some(node), "{theme} {source}");
        }
    }
    session.initialize(None);
    let legacy = session.render_svg("graph LR\nA-->B", "id").unwrap();
    assert_eq!(roxmltree::Document::parse(&legacy).unwrap().root_element().attribute("id"), None);
}
#[test]
fn layout_refinement_off_changes_one_render_only() {
    let source = "flowchart TD\nA -->|yes| B\nA -->|no| C\nB --> D\nC --> D\nA --> D\nB -->|loop| A\nC --> E\nE -->|done| D\nA --> E\n";
    let mut s = EngineSession::new(crate::fonts::default());
    let refined = s.render_svg(source, "r").unwrap();
    s.set_layout_refinement(false);
    let base = s.render_svg(source, "r").unwrap();
    assert!(layout_refinement(), "the thread's flag holds only during the render");
    s.set_layout_refinement(true);
    assert_ne!(base, refined);
    assert_eq!(s.render_svg(source, "r").unwrap(), refined);
}
#[test]
fn graph_labels_draw_markup_beside_math() {
    for (source, formulas, lines, drawn) in [
        ("flowchart LR\nA[\"$$x^2$$ <b>bold</b>\"]\n", 1, 1, r#"font-weight="700">bold<"#),
        ("flowchart LR\nA[\"$$a$$<br>$$b$$ c\"]\n", 2, 2, "c<"),
        ("flowchart LR\nA[\"`**bold** $$x*y*z$$ *it*`\"]\n", 1, 1, r#"font-style="italic">it<"#),
        ("flowchart LR\nA --\"`*it* $$x$$`\"--> B\n", 1, 1, r#"font-style="italic">it<"#),
        (
            "flowchart LR\nsubgraph s[\"`*it* $$x$$`\"]\n A\nend\n",
            1,
            1,
            r#"font-style="italic">it<"#,
        ),
        ("flowchart LR\nA[\"a $$x$$\nb\"]\n", 1, 2, "b<"),
        ("flowchart LR\nA[\"a $$x$$ b $$ c\"]\n", 1, 1, "b $$ c<"),
    ] {
        let mut engine = EngineSession::new(crate::fonts::default());
        engine.initialize(None);
        let svg = engine.render_svg(source, "g").unwrap();
        // The core fonts lack the formula's `∗` (a `MissingGlyph` warning).
        let unread = engine.warnings().iter().any(|w| w.kind == WarningKind::UnsupportedMarkup);
        assert!(!unread, "{source}: {:?}", engine.warnings());
        assert_eq!(svg.matches(r#"role="math""#).count(), formulas, "{source}: {svg}");
        assert!(svg.contains(drawn), "{source}: {svg}");
        // A second line makes the node taller.
        let plain = engine.render_svg("flowchart LR\nA[\"$$x$$ b\"]\n", "g").unwrap();
        let height = |svg: &str| super::family_math::view_box(svg)[3];
        assert_eq!(
            height(&svg) > height(&plain) + 15.0,
            lines == 2 || source.contains("subgraph"),
            "{source}"
        );
    }
}

/// TeX in a graph label is read as its characters, not as the label's
/// markup: its `&` separates columns, `<` and `&lt;` are a relation; so are
/// the characters beside a formula. Markup in either stays text.
#[test]
fn tex_in_graph_labels_is_no_markup() {
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    let cases = r"$$\begin{cases}a&b\end{cases}$$";
    for source in [
        format!("flowchart LR\n  a[\"{cases}\"]\n"),
        format!("flowchart LR\n  a[\"`{cases}`\"]\n"),
        format!("flowchart LR\n  a -->|\"{cases}\"| b\n"),
        format!("flowchart LR\n  subgraph s[\"{cases}\"]\n  a\n  end\n"),
        format!("classDiagram\n  class A[\"{cases}\"]\n"),
        format!("classDiagram\n  A --> B : {cases}\n"),
        format!("classDiagram\n  class A\n  note for A \"{cases}\"\n"),
        format!("stateDiagram-v2\n  a: {cases}\n"),
        format!("erDiagram\n  A ||--o{{ B : \"{cases}\"\n"),
        format!("requirementDiagram\n  requirement a {{\n  id: 1\n  text: \"{cases}\"\n  }}\n"),
        format!("mindmap\n  root[\"{cases}\"]\n"),
        format!("kanban\n  a[\"{cases}\"]\n"),
        format!("block\n  a[\"{cases}\"]\n"),
        format!("ishikawa\n  {cases}\n  b\n"),
    ] {
        let svg = engine.render_svg(&source, "m").unwrap();
        assert!(engine.warnings().is_empty(), "{source}: {:?}", engine.warnings());
        assert!(svg.contains(r#"aria-label="\begin{cases}a&amp;b\end{cases}""#), "{source}: {svg}");
        assert!(!svg.contains(">;<"), "{source}: {svg}");
    }
    for (tex, name) in [("x &lt; y", "x &lt; y"), ("x < y", "x &lt; y"), ("x #lt; y", "x &lt; y")] {
        let svg = engine.render_svg(&format!("flowchart LR\n  a[\"$${tex}$$\"]\n"), "m").unwrap();
        assert!(svg.contains(&format!("aria-label=\"{name}\"")), "{tex}: {svg}");
    }
    let svg = engine
        .render_svg("flowchart LR\n  a[\"R&D $$x$$ <img src=x onerror=alert(1)> $$a & b$$\"]\n", "m")
        .unwrap();
    assert!(svg.contains("R&amp;D") && svg.contains("$$a &amp; b$$"), "{svg}");
    assert!(svg.contains("&lt;img src=x onerror=alert(1)&gt;") && !svg.contains("<img"), "{svg}");
}

/// The entity codes beside (and in) a sequence message's formula are their
/// characters, also when the formula does not typeset.
#[test]
fn sequence_math_reads_entity_codes() {
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    let svg = engine
        .render_svg(
            "sequenceDiagram\n  A->>B: $$a & b$$ #35; y\n  A->>B: $$x #lt; y$$ #lt;script#gt;\n  Note over A: #35;1<br>$$z$$\n",
            "m",
        )
        .unwrap();
    assert!(
        svg.contains("$$a &amp; b$$ # y") && svg.contains("&lt;script&gt;") && svg.contains("#1"),
        "{svg}"
    );
    assert!(svg.contains(r#"aria-label="x &lt; y""#), "{svg}");
    assert!(!svg.contains('\u{fb02}') && !svg.contains("<script"), "{svg}");
}

/// TeX that does not parse is drawn as written with a warning (Mermaid 13's
/// `MATH_ERROR`), in every label kind that typesets math; the formulas that
/// do typeset carry their TeX as their accessible name.
#[test]
fn invalid_math_is_shown_as_written() {
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    for source in [
        "flowchart LR\n  A[\"$$\\frac{$$\"] -->|\"$$x^2$$ and $$\\frac{$$\"| B\n",
        "sequenceDiagram\n  A->>B: $$\\frac{$$\n  Note over A: $$x^2$$ and $$\\frac{$$\n",
        "classDiagram\n  class A[\"$$\\frac{$$\"]\n",
        "stateDiagram-v2\n  s1: $$\\frac{$$\n",
        "mindmap\n  root((\"$$\\frac{$$\"))\n",
    ] {
        let svg = engine.render_svg(source, "m").unwrap();
        assert!(svg.contains("$$\\frac{$$"), "{source}: {svg}");
        let kinds: Vec<_> = engine.warnings().iter().map(|w| w.kind).collect();
        assert_eq!(kinds, [WarningKind::UnrenderedMath], "{source}");
        if source.contains("x^2") {
            assert!(svg.contains(r#"<g role="math" aria-label="x^2">"#), "{svg}");
        }
    }
    // White space in the accessible name collapses.
    let svg = engine.render_svg("flowchart LR\n  A[\"$$a \n +  b$$\"]\n", "m").unwrap();
    assert!(svg.contains(r#"aria-label="a + b""#), "{svg}");
    // Macro output past its bound still fails the render.
    let long = format!("flowchart LR\n  A[\"$$\\def\\a{{{}}}{}$$\"]\n", "x".repeat(2000), "\\a".repeat(500));
    assert_eq!(engine.render_svg(&long, "m").unwrap_err().category, ErrorCategory::LimitExceeded);
}

/// A formula nested deeper than the parser's bound is drawn as written with
/// the warning; the formulas beside it are typeset.
#[test]
fn math_nested_too_deep_is_shown_as_written() {
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    for (open, close) in [("{", "}"), ("\\sqrt{", "}"), ("\\left(", "\\right)")] {
        let deep = format!("$${}x{}$$", open.repeat(200), close.repeat(200));
        for source in [
            format!("flowchart LR\n  A[\"{deep} and $$y^2$$\"]\n"),
            format!("sequenceDiagram\n  A->>B: {deep} and $$y^2$$\n"),
            format!("mindmap\n  root[\"{deep} and $$y^2$$\"]\n"),
        ] {
            let svg = engine.render_svg(&source, "m").unwrap();
            let kinds: Vec<_> = engine.warnings().iter().map(|w| w.kind).collect();
            assert_eq!(kinds, [WarningKind::UnrenderedMath], "{source}");
            assert!(svg.contains(r#"aria-label="y^2""#), "{source}");
            let text = svg.split('<').filter_map(|t| t.split_once('>')).map(|(_, t)| t).collect::<String>();
            assert!(text.contains(&deep), "{source}: {svg}");
        }
    }
    let endless = engine.render_svg("flowchart LR\n  A[\"$$\\def\\f{\\sqrt{\\f}}\\f$$\"]\n", "m");
    assert!(endless.unwrap().contains("$$\\def\\f"));
}

/// A label typesets at most 32 formulas; the rest are drawn as written.
#[test]
fn formulas_past_the_inline_limit_are_shown_as_written() {
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    let label = |n: usize| (0..n).map(|i| format!("$$x_{{{i}}}$$")).collect::<Vec<_>>().join(" ");
    let svg = engine.render_svg(&format!("flowchart LR\n  A[\"{}\"]\n", label(32)), "m").unwrap();
    assert_eq!(svg.matches(r#"role="math""#).count(), 32);
    assert!(engine.warnings().is_empty());
    let svg = engine.render_svg(&format!("flowchart LR\n  A[\"{}\"]\n", label(33)), "m").unwrap();
    assert_eq!(svg.matches(r#"role="math""#).count(), 32);
    assert!(svg.contains("$$x_{32}$$"), "{svg}");
    let kinds: Vec<_> = engine.warnings().iter().map(|w| w.kind).collect();
    assert_eq!(kinds, [WarningKind::UnrenderedMath]);
}

/// Every family typesets formulas where Mermaid 13 does; none warns for
/// one it draws. A lone `$$`, or a pair split over lines, is no formula.
#[test]
fn families_draw_formulas_without_a_warning() {
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    for source in [
        "C4Context\n  Person(a, \"$$x^2$$\")\n",
        "C4Context\n  Person(a, \"$$5\")\n  Person(b, \"b$$\")\n",
        "flowchart LR\n  A[\"$$x^2$$\"]\n",
    ] {
        engine.render_svg(source, "p").unwrap();
        assert!(engine.warnings().is_empty(), "{source}: {:?}", engine.warnings());
    }
}

#[test]
fn non_finite_front_matter_values_warn() {
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    let plain = engine.render_svg("flowchart LR\n  A --> B\n", "g").unwrap();
    for value in [".inf", "-.Inf", ".nan", "1e400"] {
        let source = format!("---\nconfig:\n  flowchart:\n    nodeSpacing: {value}\n---\nflowchart LR\n  A --> B\n");
        assert_eq!(engine.render_svg(&source, "g").unwrap(), plain, "{value}");
        let warnings: Vec<_> = engine.warnings().iter().map(ToString::to_string).collect();
        assert_eq!(
            warnings,
            [format!(
                "the front-matter value `{value}` is not a finite number; it is ignored (line 4, column 18) [invalid-setting]"
            )]
        );
    }
    // An empty value is null as well, and no number.
    engine.render_svg("---\ntitle:\n---\nflowchart LR\n  A --> B\n", "g").unwrap();
    assert!(engine.warnings().is_empty());
}

#[test]
fn renders_report_their_fallbacks_as_warnings() {
    let kinds = |engine: &EngineSession| engine.warnings().iter().map(|w| w.kind).collect::<Vec<_>>();
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(Some(&json!({"securityLevel": "sandbox", "sequence": {"width": "wide"}})));
    engine.render_svg("sequenceDiagram\n  A->>B: $$x^2$$<b>y</b>\n", "s").unwrap();
    assert_eq!(
        kinds(&engine),
        [
            WarningKind::UnsupportedSetting,
            WarningKind::InvalidSetting,
            WarningKind::UnsupportedMarkup
        ]
    );
    assert_eq!(engine.warnings()[1].message, "`sequence.width` is \"wide\", not a number; 150 is used");
    let at = |engine: &EngineSession| engine.warnings().iter().map(|w| w.location).collect::<Vec<_>>();
    // The KaTeX message's line and column; settings have no source place.
    assert_eq!(at(&engine), [None, None, Some(Location { line: 2, column: 10 })]);

    engine.initialize(None);
    // Formulas the native layout draws warn nothing.
    engine.render_svg("sequenceDiagram\n  A->>B: send $$x^2$$\n", "s").unwrap();
    assert!(engine.warnings().is_empty());
    engine.render_svg("---\ntitle: T\n---\nmindmap\n  root\n", "m").unwrap();
    assert_eq!(kinds(&engine), [WarningKind::IgnoredTitle]);
    assert_eq!(at(&engine), [Some(Location { line: 2, column: 1 })]);
    assert_eq!(
        engine.warnings()[0].to_string(),
        "mindmap diagrams draw no front-matter title; it is ignored (line 2, column 1) [ignored-title]"
    );
    // The next render starts over.
    engine.render_svg("pie\n  \"a\": 1\n", "p").unwrap();
    assert!(engine.warnings().is_empty());

    let placements = json!({"A": [{"row": 1}, {"row": 2}], "Z": {"row": 1, "span": 2}});
    engine.initialize(Some(&json!({"layout": "grid", "grid": {"gap": 1, "placements": placements}})));
    engine.render_svg("flowchart LR\n  A --> B\n", "g").unwrap();
    let messages: Vec<String> = engine.warnings().iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        [
            "`grid.gap` is not a grid setting; it is ignored [unknown-key]",
            "`grid.placements.Z.span` is not a grid setting; it is ignored [unknown-key]",
            "`grid.placements.A` has 2 entries for 1 occurrences; the rest are ignored [extra-entry]",
            "`grid.placements.Z` places no node of the diagram; it is ignored [unknown-target]",
        ]
    );
}

#[test]
fn force_legacy_mathml_warns_for_formulas_only() {
    let messages = |engine: &EngineSession| engine.warnings().iter().map(ToString::to_string).collect::<Vec<_>>();
    let math = "flowchart LR\n  A[\"$$x^2$$\"] --> B\n";
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    let mathml = engine.render_svg(math, "m").unwrap();
    assert!(engine.warnings().is_empty());
    engine.initialize(Some(&json!({"forceLegacyMathML": true})));
    // The formula is drawn as without the setting.
    assert_eq!(engine.render_svg(math, "m").unwrap(), mathml);
    assert_eq!(
        messages(&engine),
        ["forceLegacyMathML: KaTeX's HTML output is not supported; formulas are drawn from MathML [unsupported-setting]"]
    );
    // A directive sets it too.
    engine.initialize(None);
    engine
        .render_svg(&format!("%%{{init: {{\"forceLegacyMathML\": true}}}}%%\n{math}"), "m")
        .unwrap();
    assert_eq!(messages(&engine).len(), 1);
    // Without a formula the setting changes nothing.
    engine
        .render_svg("%%{init: {\"forceLegacyMathML\": true}}%%\nflowchart LR\n  A --> B\n", "m")
        .unwrap();
    assert!(engine.warnings().is_empty());
    // `legacyMathML` applies only in a host without MathML; zonks assumes one with it.
    engine.initialize(Some(&json!({"legacyMathML": true})));
    assert_eq!(engine.render_svg(math, "m").unwrap(), mathml);
    assert!(engine.warnings().is_empty());
}

/// `lineHops` (jdi #459): a value that asks for hops for the layout Mermaid
/// would use warns `unsupported-setting`; `false` and an unset key do not.
/// The drawing is the same either way.
fn line_hops_messages(engine: &mut EngineSession, source: &str, plain: &str) -> Vec<String> {
    assert_eq!(engine.render_svg(source, "h").unwrap(), plain, "{source}");
    engine.warnings().iter().map(ToString::to_string).collect()
}

fn line_hops_warning(key: &str, value: &str) -> String {
    format!("{key} `{value}`: line hops are not supported; crossings are drawn plain [unsupported-setting]")
}

#[test]
fn elk_line_hops_warn_unless_false() {
    let body = "flowchart LR\n  A --> D\n  B --> C\n  A --> C\n  B --> D\n";
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    let plain = engine.render_svg(body, "h").unwrap();
    assert!(engine.warnings().is_empty());
    let front = |layout: &str, value: &str| format!("---\nconfig:\n  layout: {layout}\n  elk:\n    lineHops: {value}\n---\n{body}");
    for value in ["true", "arc", "gap"] {
        assert_eq!(
            line_hops_messages(&mut engine, &front("elk", value), &plain),
            [line_hops_warning("elk.lineHops", value)]
        );
    }
    assert!(line_hops_messages(&mut engine, &front("elk", "false"), &plain).is_empty());
    // Every elk algorithm, and Mermaid's default layout (elk) when none is set.
    assert_eq!(line_hops_messages(&mut engine, &front("elk.stress", "true"), &plain).len(), 1);
    let directive = format!("%%{{init: {{\"elk\": {{\"lineHops\": true}}}}}}%%\n{body}");
    assert_eq!(
        line_hops_messages(&mut engine, &directive, &plain),
        [line_hops_warning("elk.lineHops", "true")]
    );
    // Another layout draws no elk hops in Mermaid either.
    assert!(line_hops_messages(&mut engine, &front("dagre", "true"), &plain).is_empty());
    // The site configuration sets it too; diagrams without a layout ignore it.
    engine.initialize(Some(&json!({"elk": {"lineHops": "gap"}})));
    assert_eq!(line_hops_messages(&mut engine, body, &plain), [line_hops_warning("elk.lineHops", "gap")]);
    engine.render_svg("pie\n  \"a\": 1\n", "p").unwrap();
    assert!(engine.warnings().is_empty());
    engine.initialize(Some(&json!({"elk": {"lineHops": false}})));
    assert!(line_hops_messages(&mut engine, body, &plain).is_empty());
}

#[test]
fn layered_line_hops_warn_unless_false() {
    let body = "flowchart LR\n  A --> D\n  B --> C\n  A --> C\n  B --> D\n";
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(Some(&json!({"layout": "layered"})));
    let plain = engine.render_svg(body, "h").unwrap();
    assert!(engine.warnings().is_empty());
    let directive = |value: &str| format!("%%{{init: {{\"layered\": {{\"lineHops\": {value}}}}}}}%%\n{body}");
    assert_eq!(
        line_hops_messages(&mut engine, &directive("true"), &plain),
        [line_hops_warning("layered.lineHops", "true")]
    );
    assert_eq!(
        line_hops_messages(&mut engine, &directive("\"gap\""), &plain),
        [line_hops_warning("layered.lineHops", "gap")]
    );
    assert!(line_hops_messages(&mut engine, &directive("false"), &plain).is_empty());
    let front = format!("---\nconfig:\n  layered:\n    lineHops: arc\n---\n{body}");
    assert_eq!(
        line_hops_messages(&mut engine, &front, &plain),
        [line_hops_warning("layered.lineHops", "arc")]
    );
    // The elk key does not apply to the layered layout.
    let elk = format!("---\nconfig:\n  elk:\n    lineHops: true\n---\n{body}");
    assert!(line_hops_messages(&mut engine, &elk, &plain).is_empty());
}

#[test]
fn swimlane_line_hops_warn_unless_false() {
    let body = "swimlane-beta LR\n  subgraph L1\n    A\n    B\n  end\n  subgraph L2\n    C\n    D\n  end\n  A --> D\n  B --> C\n";
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    let plain = engine.render_svg(body, "h").unwrap();
    assert!(engine.warnings().is_empty());
    let front = |value: &str| format!("---\nconfig:\n  swimlane:\n    lineHops: {value}\n---\n{body}");
    for value in ["true", "arc", "gap"] {
        assert_eq!(
            line_hops_messages(&mut engine, &front(value), &plain),
            [line_hops_warning("swimlane.lineHops", value)]
        );
    }
    assert!(line_hops_messages(&mut engine, &front("false"), &plain).is_empty());
    // A swimlane diagram lays out in Mermaid's swimlane layout: the elk key does not apply.
    let elk = format!("---\nconfig:\n  elk:\n    lineHops: true\n---\n{body}");
    assert!(line_hops_messages(&mut engine, &elk, &plain).is_empty());
    engine.initialize(Some(&json!({"swimlane": {"lineHops": "arc"}})));
    assert_eq!(
        line_hops_messages(&mut engine, body, &plain),
        [line_hops_warning("swimlane.lineHops", "arc")]
    );
}

#[test]
fn unmeasured_label_styles_and_markup_warn_once_per_property() {
    let mut engine = EngineSession::new(crate::fonts::default());
    let source = "flowchart LR\n  A[\"<span lang='ja'>a</span> <span style='line-height:2'>b</span>\"] -->|c| B[d]\n  \
                  style A letter-spacing:1px,font-weight:bold,color:red\n  style B font-family:serif\n  linkStyle 0 font-size:20px\n";
    engine.render_svg(source, "f").unwrap();
    let messages: Vec<String> = engine.warnings().iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        [
            "label style `letter-spacing` is not measured; the label is laid out without it [unsupported-style]",
            "label attribute `lang` on <span> is ignored by the layout [unsupported-markup]",
            "label style `line-height` is not measured; the label is laid out without it [unsupported-style]",
            "label style `font-size` is not measured; the label is laid out without it [unsupported-style]",
        ]
    );
    // Measured and paint-only styles warn nothing.
    engine
        .render_svg(
            "flowchart LR\n  A[a] --> B\n  style A font-size:20px,font-style:italic,color:red,font-family:serif\n",
            "f",
        )
        .unwrap();
    assert!(engine.warnings().is_empty());
}
#[test]
fn collapsed_white_space_warns_once_per_family() {
    let mut engine = EngineSession::new(crate::fonts::default());
    let messages = |engine: &EngineSession| engine.warnings().iter().map(ToString::to_string).collect::<Vec<_>>();
    // Pie text collapses white space in Mermaid's SVG text as well.
    engine.render_svg("pie\n  \"a  b\": 1\n  \"c  d\": 2\n", "p").unwrap();
    assert!(engine.warnings().is_empty());
    engine.render_svg("treeView-beta\nroot/\n    a\tb\n", "t").unwrap();
    assert_eq!(
        messages(&engine),
        ["tree view text draws tabs and line breaks as spaces [collapsed-white-space]"]
    );
}
/// The session's site configuration (what `Options::config`, the CLI's
/// `--config`/`--theme` and the WebAssembly options' `config` initialize)
/// and the render's own configuration are the explicit settings a render
/// sees, resolved as `render_diagram` resolves them.
#[test]
fn renders_see_the_sessions_explicit_settings() {
    let options = crate::Options {
        config: json!({"theme": "dark", "flowchart": {"wrappingWidth": 300}}),
        ..Default::default()
    };
    let mut session = EngineSession::new(vec![]);
    session.initialize(Some(&options.config));
    let source = "%%{init: {\"kanban\": {\"sectionWidth\": 120}}}%%\nkanban\n  todo[Todo]\n";
    let code = preprocess(source).unwrap();
    let resolved = crate::config::Resolved::from_code(&session.config_state, source, code, Some(&session.caches)).unwrap();
    let explicit = resolved.explicit();
    assert_eq!(explicit.get("flowchart.wrappingWidth"), Some(&json!(300)));
    assert_eq!(explicit.get("kanban.sectionWidth"), Some(&json!(120)));
    assert_eq!(explicit.get("theme"), Some(&json!("dark")));
    assert!(!explicit.contains("kanban.padding"));
    assert!(!explicit.contains("themeVariables.background"));
}

#[test]
fn grid_line_hops_warn_unless_false() {
    let body = "flowchart LR\n  A --> D\n  B --> C\n  A --> C\n  B --> D\n";
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(Some(&json!({"layout": "grid"})));
    let plain = engine.render_svg(body, "h").unwrap();
    assert!(engine.warnings().is_empty());
    let front = |value: &str| format!("---\nconfig:\n  grid:\n    lineHops: {value}\n---\n{body}");
    for value in ["true", "arc", "gap"] {
        assert_eq!(
            line_hops_messages(&mut engine, &front(value), &plain),
            [line_hops_warning("grid.lineHops", value)]
        );
    }
    assert!(line_hops_messages(&mut engine, &front("false"), &plain).is_empty());
    let directive = format!("%%{{init: {{\"grid\": {{\"lineHops\": \"gap\"}}}}}}%%\n{body}");
    assert_eq!(
        line_hops_messages(&mut engine, &directive, &plain),
        [line_hops_warning("grid.lineHops", "gap")]
    );
    // The elk key does not apply to the grid layout, nor the grid key to another one.
    let elk = format!("---\nconfig:\n  elk:\n    lineHops: true\n---\n{body}");
    assert!(line_hops_messages(&mut engine, &elk, &plain).is_empty());
    engine.initialize(None);
    let elk_plain = engine.render_svg(body, "h").unwrap();
    assert!(line_hops_messages(&mut engine, &front("arc"), &elk_plain).is_empty());
}

/// Mermaid 13's `classic` and `classic-dark` name the themes zonks calls
/// `default` and `dark`, at the site, in front matter, in a directive and
/// in a diagram section.
#[test]
fn classic_themes_alias_default_and_dark() {
    let render = |site: Value, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&site));
        let svg = session.render_svg(source, "x").unwrap();
        assert!(session.warnings().is_empty(), "{source}: {:?}", session.warnings());
        svg
    };
    let graph = "graph TD\n  A --> B\n";
    for (alias, theme) in [("classic", "default"), ("classic-dark", "dark")] {
        let want = render(json!({"theme": theme}), graph);
        assert_ne!(want, render(json!({"theme": "forest"}), graph));
        assert_eq!(render(json!({"theme": alias}), graph), want, "{alias}");
        let front = format!("---\nconfig:\n  theme: {alias}\n---\n{graph}");
        assert_eq!(render(json!({}), &front), render(json!({}), &front.replace(alias, theme)), "{alias}");
        let directive = format!("%%{{init: {{'theme': '{alias}'}}}}%%\n{graph}");
        assert_eq!(
            render(json!({}), &directive),
            render(json!({}), &directive.replace(alias, theme)),
            "{alias}"
        );
        let section = json!({"flowchart": {"theme": alias}});
        assert_eq!(render(section, graph), render(json!({"flowchart": {"theme": theme}}), graph), "{alias}");
    }
}

/// Mermaid 13's layout names render with zonks's engines; a name Mermaid 13
/// does not know draws with the family's default and warns, as there.
#[test]
fn mermaid_13_layout_names_render_and_unknown_ones_warn() {
    let render = |layout: Value, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({ "layout": layout })));
        let svg = session.render_svg(source, "x").unwrap();
        (svg, session.warnings().iter().map(|w| (w.kind, w.message.clone())).collect::<Vec<_>>())
    };
    let graph = "graph TD\n  A --> B\n";
    let mindmap = "mindmap\n  root\n    a\n";
    let (default, _) = render(Value::Null, graph);
    for (layout, source) in [
        ("layered", graph),
        ("dagre", graph),
        ("compass", graph),
        ("elk.radial", graph),
        ("tree", mindmap),
        ("cose-bilkent", mindmap),
        ("layered", "architecture\nservice a(server)[A]\n"),
    ] {
        let (_, warnings) = render(json!(layout), source);
        assert!(warnings.is_empty(), "{layout}: {warnings:?}");
    }
    for (layout, source) in [
        (json!("tree"), graph),
        (json!("bogus"), graph),
        (json!(3), graph),
        (json!("tala"), mindmap),
    ] {
        let (svg, warnings) = render(layout.clone(), source);
        assert_eq!(warnings.len(), 1, "{layout}: {warnings:?}");
        assert_eq!(warnings[0].0, WarningKind::InvalidSetting);
        assert!(warnings[0].1.contains("is not a known layout"), "{warnings:?}");
        if source == graph {
            assert_eq!(svg, default, "{layout}");
        }
    }
}

/// Mermaid 13 raises the default `maxEdges` from 500 to 5000; an
/// `initialize` value still sets the limit.
#[test]
fn max_edges_defaults_to_5000() {
    let source: String = std::iter::once("graph LR\n".to_owned())
        .chain((0..600).map(|i| format!("  a{i} --> b{i}\n")))
        .collect();
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(None);
    session.render_svg(&source, "x").unwrap();
    session.initialize(Some(&json!({"maxEdges": 500})));
    let e = session.render_svg(&source, "x").unwrap_err();
    assert!(e.message.contains("Edge limit exceeded. 500 edges found, but the limit is 500"), "{e}");
}

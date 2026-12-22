//! Settings over every family: the built-in themes and looks, and values no
//! style can hold.
use super::embedded::FAMILIES;
use super::*;

/// Diagrams beside [`FAMILIES`]: the headers it leaves out and the elements
/// with settings of their own.
const MORE: &[&str] = &[
    "C4Context\n  title T\n  Person_Ext(pe, \"P\", \"d\")\n  System(s, \"S\", \"d\")\n  SystemDb(sd, \"S\")\n  SystemQueue(sq, \"S\")\n  System_Ext(se, \"S\")\n  SystemDb_Ext(sde, \"S\")\n  SystemQueue_Ext(sqe, \"S\")\n  Boundary(b, \"B\") {\n    Container(c, \"C\", \"t\")\n    ContainerDb(cd, \"C\", \"t\")\n    ContainerQueue(cq, \"C\", \"t\")\n    Container_Ext(ce, \"C\", \"t\")\n    ContainerDb_Ext(cde, \"C\", \"t\")\n    ContainerQueue_Ext(cqe, \"C\", \"t\")\n    Component(k, \"K\", \"t\")\n    ComponentDb(kd, \"K\", \"t\")\n    ComponentQueue(kq, \"K\", \"t\")\n    Component_Ext(ke, \"K\", \"t\")\n    ComponentDb_Ext(kde, \"K\", \"t\")\n    ComponentQueue_Ext(kqe, \"K\", \"t\")\n  }\n  Rel(pe, s, \"uses\", \"https\")\n",
    "c4-beta\ntitle T\nperson u \"User\"\nsoftwareSystem s \"S\" {\n  container w \"Web\"\n}\nu --> w\nlegend on\n",
    "sankey\n\nA,B,10\nA,C,5\n",
    "yaml\na: 1\nb: [1, 2]\n",
    "xychart\n  title T\n  x-axis X [a, b]\n  y-axis Y 0 --> 3\n  bar [1, 2]\n",
    "sequenceDiagram\n  title T\n  autonumber\n  box Aqua G\n    actor A\n    participant B\n  end\n  A->>B: hi\n",
];

/// `f` of every item, on a third of the machine's cores: the three sweeps
/// here run at once, beside tests that compare times.
fn each<T: Sync>(items: &[T], f: impl Fn(&T) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |cores| cores.get().div_ceil(3)) {
            scope.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    f(item);
                }
            });
        }
    });
}

/// Every diagram of the sweeps.
fn diagrams() -> Vec<&'static str> {
    FAMILIES.iter().chain(MORE).copied().collect()
}

/// A theme that lacks a variable a family reads failed the family's renders
/// (`xyChart.dataLabelColor` of the neo and redux themes, jdi #776).
#[test]
fn every_family_renders_with_every_theme_and_look() {
    let looks = crate::looks::names().chain(["classic", "neo", "handDrawn"]);
    let settings: Vec<(&str, &str)> = looks.flat_map(|look| crate::theme::names().map(move |theme| (theme, look))).collect();
    each(&settings, |(theme, look)| {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({"theme": theme, "look": look, "xyChart": {"showDataLabel": true}})));
        for source in diagrams() {
            let svg = session
                .render_svg(source, "x")
                .unwrap_or_else(|e| panic!("{theme}, {look}: {e}\n{source}"));
            assert!(session.warnings().is_empty(), "{theme}, {look}: {:?}\n{source}", session.warnings());
            for unset in ["\"undefined", "\"null", "\"calculated", "NaN"] {
                assert!(!svg.contains(unset), "{theme}, {look}: {unset}\n{source}");
            }
        }
    });
}

/// Every configuration key and theme variable.
fn keys() -> Vec<&'static str> {
    let mut keys: Vec<&str> = crate::config::config_keys()
        .iter()
        .chain(&crate::theme::vars::key::NAMES)
        .copied()
        // Settings of the render itself, limits, and names.
        .filter(|key| {
            ![
                "theme",
                "look",
                "layout",
                "maxTextSize",
                "maxEdges",
                "THEME_COLOR_LIMIT",
                "mainBranchName",
            ]
            .contains(key)
        })
        .collect();
    keys.extend([
        "cScale1",
        "cScaleInv1",
        "cScaleLabel1",
        "pie1",
        "git0",
        "gitInv0",
        "gitBranchLabel0",
        "venn1",
        "surface0",
    ]);
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// Renders `source` with `value` under all of `keys` at once in the settings
/// `wrap` makes of them; where that fails, each half on its own, down to the
/// keys that fail alone (`refused`). `check` sees every SVG.
fn sweep(
    source: &str,
    keys: &[&str],
    value: &Value,
    wrap: &dyn Fn(Value) -> Value,
    check: &dyn Fn(&str, &[&str]),
    refused: &mut dyn FnMut(&str, RenderError),
) {
    let mut session = EngineSession::new(crate::fonts::default());
    let settings: serde_json::Map<String, Value> = keys.iter().map(|k| ((*k).to_owned(), value.clone())).collect();
    session.initialize(Some(&wrap(Value::Object(settings))));
    match session.render_svg(source, "x") {
        Ok(svg) => check(&svg, keys),
        Err(e) if keys.len() == 1 => refused(keys[0], e),
        Err(_) => {
            let (left, right) = keys.split_at(keys.len() / 2);
            sweep(source, left, value, wrap, check, refused);
            sweep(source, right, value, wrap, check, refused);
        }
    }
}

/// The places a setting can stand for a diagram of `section`.
fn places(section: &str) -> [Box<dyn Fn(Value) -> Value + '_>; 4] {
    [
        Box::new(|settings| settings),
        Box::new(|settings| json!({(section): settings})),
        Box::new(|settings| json!({"themeVariables": settings})),
        Box::new(|settings| json!({"themeVariables": {(section): settings}})),
    ]
}

/// The configuration section of `source`'s diagram type.
fn section(source: &str) -> &'static str {
    crate::config::config_key(preprocess(source).unwrap().detected.unwrap())
}

/// No configuration key of any family takes a reference outside the
/// document, a second declaration or markup into the SVG (jdi #775, where
/// `journey.titleColor` and `titleFontFamily` did).
#[test]
fn no_setting_puts_a_reference_outside_the_document_into_the_svg() {
    let keys = keys();
    each(&diagrams(), |source| {
        for text in [
            "url(https://evil.example/x)",
            "red;fill:url(//evil.example/x)",
            "red\"} * {fill:url('//evil.example/x')",
            "\"/><image href=\"//evil.example/x\"/>",
            "u\\72l(//evil.example/x)",
        ] {
            for value in [json!(text), json!([text]), json!({"A": text, "a": text})] {
                for wrap in places(section(source)) {
                    let check = |svg: &str, keys: &[&str]| {
                        let doc = roxmltree::Document::parse(svg).unwrap_or_else(|e| panic!("{e}: {value} for {keys:?}\n{source}"));
                        for node in doc.descendants().filter(roxmltree::Node::is_element) {
                            let element = node.tag_name().name();
                            assert!(
                                element != "style" || !node.text().is_some_and(|t| t.contains("evil")),
                                "{value} for {keys:?}\n{source}"
                            );
                            for a in node.attributes() {
                                let name = a.name();
                                // Texts (`data-*`, `aria-*`) and links, which the link policy governs.
                                let text = name.starts_with("data-") || name.starts_with("aria-") || (element, name) == ("a", "href");
                                assert!(
                                    text || !a.value().contains("evil"),
                                    "{}=\"{}\" with {value} for one of {keys:?}\n{source}",
                                    name,
                                    a.value()
                                );
                            }
                        }
                    };
                    sweep(source, &keys, &value, &*wrap, &check, &mut |_, _| {});
                }
            }
        }
    });
}

/// No unreadable colour, size, weight or alignment, and no CSS colour the
/// themes cannot compute with, fails a render of any family, in any layer
/// (jdi #778). Left out are the names of fonts (a family nobody supplied
/// is an error of the fonts), switches and the diagrams' own sizes.
#[test]
fn no_unreadable_colour_or_size_fails_a_render() {
    // Sizes of the layout, and objects of switches.
    const OTHER: [&str; 9] = [
        "height",
        "iconSize",
        "nodeWidth",
        "padding",
        "sectionWidth",
        "width",
        "xAxis",
        "xyChart",
        "yAxis",
    ];
    let keys: Vec<&str> = keys()
        .into_iter()
        .filter(|key| !key.ends_with("ontFamily") && !key.starts_with("show") && !OTHER.contains(key))
        .collect();
    each(&diagrams(), |source| {
        for value in [
            json!("notacolor"),
            json!("oklch(0.7 0.1 200)"),
            json!("var(--x)"),
            json!("2 em px"),
            json!(-3),
            json!(true),
            json!(["red", 5]),
        ] {
            for wrap in places(section(source)) {
                sweep(source, &keys, &value, &*wrap, &|_, _| {}, &mut |key, e| {
                    panic!("{key}: {value}: {e}\n{source}")
                });
            }
        }
    });
}

/// The SVG and the warnings of `source` under the site configuration `config`.
fn warned(config: serde_json::Value, source: &str) -> (String, Vec<(WarningKind, String)>) {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&config));
    let svg = session.render_svg(source, "x").unwrap_or_else(|e| panic!("{config}: {e}\n{source}"));
    let warnings = session.warnings().iter().map(|w| (w.kind, w.message.clone())).collect();
    (svg, warnings)
}

/// `{"a": {"b": value}}` for the path `a.b`.
fn nested(path: &str, value: serde_json::Value) -> serde_json::Value {
    path.rsplit('.').fold(value, |value, key| serde_json::json!({ key: value }))
}

/// Mermaid 13 ignores these with a warning (jdi #780, #783).
#[test]
fn a_switch_or_size_that_is_none_leaves_the_default() {
    use serde_json::json;
    let xy = "xychart\n  title T\n  x-axis X [a, b]\n  y-axis Y 0 --> 3\n  bar b [1, 2]\n";
    let sankey = "sankey\n\nA,B,10\nA,C,5\n";
    let architecture = "architecture\n  group g(cloud)[G]\n  service a(server)[A] in g\n  service b(server)[B] in g\n  a:R -- L:b\n";
    let kanban = "kanban\n  Todo\n    [Task]\n";
    let switches = [
        "showDataLabel",
        "showDataLabelOutsideBar",
        "showTitle",
        "showLegend",
        "xAxis.showLabel",
        "xAxis.showTitle",
        "yAxis.showTick",
        "yAxis.showAxisLine",
    ];
    let mut cases = vec![];
    for key in switches {
        cases.extend([json!("false"), json!(0), json!([])].map(|value| (format!("xyChart.{key}"), value, xy)));
    }
    for group in [json!([1, 2]), json!("red"), json!(5)] {
        cases.push(("themeVariables.xyChart".to_owned(), group, xy));
    }
    for (path, source) in [
        ("sankey.width", sankey),
        ("sankey.height", sankey),
        ("sankey.nodeWidth", sankey),
        ("sankey.nodePadding", sankey),
        ("kanban.sectionWidth", kanban),
        ("architecture.iconSize", architecture),
        ("architecture.padding", architecture),
    ] {
        cases.extend([json!(-10), json!("-10")].map(|value| (path.to_owned(), value, source)));
    }
    cases.push(("architecture.iconSize".to_owned(), json!(0), architecture));
    for (path, value, source) in cases {
        let (svg, warnings) = warned(nested(&path, value.clone()), source);
        assert_eq!(svg, warned(json!({}), source).0, "{path}: {value}");
        assert!(
            matches!(warnings.as_slice(), [(WarningKind::InvalidSetting, message)] if message.starts_with(&format!("{path} `"))),
            "{path}: {value}: {warnings:?}"
        );
    }
}

#[test]
fn an_xychart_palette_may_be_a_list() {
    use serde_json::json;
    let source = "xychart\n  x-axis [a, b]\n  bar [1, 2]\n  line [2, 1]\n";
    let palette = |value| warned(nested("themeVariables.xyChart.plotColorPalette", value), source);
    let (list, warnings) = palette(json!(["rgb(1, 2, 3)", "blue"]));
    assert!(list.contains("rgb(1, 2, 3)") && list.contains("blue"), "{list}");
    assert_eq!(warnings, []);
    assert_eq!(palette(json!(["red", "blue"])), palette(json!("red, blue")));
    let (default, warnings) = palette(json!([]));
    assert!(default.contains("#ECECFF"), "{default}");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

/// A font nobody supplied is laid out in `serif` in every family, with one
/// warning in each render (jdi #782).
#[test]
fn a_font_nobody_supplied_warns_and_draws_in_serif() {
    use serde_json::json;
    for source in diagrams() {
        for path in ["fontFamily", "themeVariables.fontFamily"] {
            let mut session = EngineSession::new(crate::fonts::default());
            session.initialize(Some(&nested(path, json!("Nobody Sans"))));
            for _ in 0..2 {
                session.render_svg(source, "x").unwrap_or_else(|e| panic!("{path}: {e}\n{source}"));
                let messages: Vec<_> = session.warnings().iter().filter(|w| w.message.contains("Nobody Sans")).collect();
                assert_eq!(messages.len(), 1, "{messages:?}\n{source}");
                assert_eq!(messages[0].kind, WarningKind::UnsupportedSetting);
                assert!(messages[0].message.starts_with(&format!("{path} `Nobody Sans`")), "{messages:?}");
            }
        }
    }
    let source = "sequenceDiagram\n  A->>B: hi\n  Note over A: n\n";
    for key in ["actorFontFamily", "messageFontFamily", "noteFontFamily"] {
        let path = format!("sequence.{key}");
        let (_, warnings) = warned(nested(&path, json!("Nobody Sans")), source);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].1.starts_with(&path), "{warnings:?}");
        assert_eq!(warned(nested(&path, json!("Nobody Sans, sans-serif")), source).1, []);
    }
}

/// `none` and `transparent` paint nothing; they failed the render (jdi #781).
#[test]
fn shapes_draw_without_fill_or_stroke() {
    use serde_json::json;
    let note = "stateDiagram-v2\n  A --> B\n  note right of A : hi\n";
    for look in ["classic", "handDrawn"] {
        for paint in ["none", "transparent"] {
            for keys in [&["noteBkgColor"][..], &["noteBorderColor"], &["noteBkgColor", "noteBorderColor"]] {
                let variables: serde_json::Map<_, _> = keys.iter().map(|key| ((*key).to_owned(), json!(paint))).collect();
                let (svg, warnings) = warned(json!({"look": look, "themeVariables": variables}), note);
                assert!(svg.contains(">hi<"), "{svg}");
                assert_eq!(warnings, []);
            }
        }
    }
    let shapes = [
        "doc",
        "docs",
        "notch-rect",
        "cyl",
        "win-pane",
        "cross-circ",
        "hex",
        "fork",
        "bolt",
        "tag-doc",
        "delay",
        "stadium",
    ];
    for shape in shapes {
        for style in ["fill:none", "stroke:none", "fill:transparent", "fill:none,stroke:none"] {
            let (svg, _) = warned(json!({}), &format!("flowchart LR\n  A@{{shape: {shape}}}\n  style A {style}\n"));
            let property = &style[..style.find(':').expect("a declaration")];
            assert!(
                svg.contains(&format!("{property}=\"none\"")) || svg.contains("transparent"),
                "{shape} {style}: {svg}"
            );
        }
    }
}

/// Every reference inside an SVG has its target (jdi #779: the redux themes'
/// `url(#drop-shadow)` on sequence notes and git tags).
#[test]
fn every_reference_has_its_target() {
    let own = [
        "sequenceDiagram\n  A->>B: hi\n  Note over A,B: note\n",
        "gitGraph\n  commit\n  branch dev\n  commit id: \"x\" tag: \"v1\"\n",
    ];
    // Kanban defines neither its neo gradient nor its redux shadow (jdi #824).
    let others = diagrams().into_iter().filter(|source| !source.starts_with("kanban"));
    let sources: Vec<&str> = own.into_iter().chain(others).collect();
    let themes = ["zonks", "default", "neo", "redux", "redux-dark", "redux-color", "redux-dark-color"];
    let cases: Vec<(&str, &str)> = themes
        .iter()
        .flat_map(|theme| sources.iter().map(move |source| (*theme, *source)))
        .collect();
    each(&cases, |(theme, source)| {
        let (svg, _) = warned(serde_json::json!({ "theme": theme }), source);
        for reference in svg.split("url(#").skip(1) {
            let id = reference.split(')').next().expect("a split has a part");
            assert!(svg.contains(&format!(" id=\"{id}\"")), "{theme}: `{id}`\n{source}");
        }
        if own.contains(source) && theme.starts_with("redux") {
            let shape = if source.starts_with("git") {
                "class=\"tag-label-bkg\""
            } else {
                "class=\"note\""
            };
            let element = svg.split('<').find(|element| element.contains(shape)).expect("the shape");
            assert!(element.contains("filter=\"url(#x-drop-shadow)\""), "{theme}: {element}");
        }
    });
}

/// The text beside a formula keeps its space, collapsed, and none at the
/// label's ends, as in Mermaid 13 (jdi #772).
#[test]
fn text_beside_a_formula_keeps_its_space() {
    let texts = |source: &str| -> Vec<String> {
        let (svg, _) = warned(serde_json::json!({}), source);
        let runs = svg.split("<tspan").skip(1).filter_map(|run| run.split_once('>')?.1.split('<').next());
        runs.filter(|run| !run.is_empty() && !["A", "B"].contains(run))
            .map(str::to_owned)
            .collect()
    };
    for (label, runs) in [
        ("a $$x$$ b", &["a ", " b"][..]),
        ("a$$x$$b", &["a", "b"]),
        ("  a   $$x$$   b  ", &["a ", " b"]),
        ("$$x$$ $$y$$", &[" "]),
        ("a\u{a0}$$x$$", &["a\u{a0}"]),
    ] {
        assert_eq!(texts(&format!("flowchart LR\n  n[\"{label}\"]\n")), runs, "{label}");
        assert_eq!(texts(&format!("sequenceDiagram\n  A->>B: {label}\n")), runs, "{label}");
    }
}

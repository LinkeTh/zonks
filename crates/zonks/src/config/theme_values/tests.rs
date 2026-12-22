use super::*;
use crate::engine::{EngineSession, WarningKind};

fn session(config: &Value) -> EngineSession {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(config));
    session
}

/// A diagram per way the families read their theme: the four whose theme
/// record once failed the render, graph families and chart families.
const DIAGRAMS: [&str; 12] = [
    "timeline\n  title T\n  2002 : a : b\n",
    "gitGraph\n  commit\n  branch dev\n  commit\n",
    "architecture\n  service a(server)[A]\n  service b(database)[B]\n  a:R --> L:b\n",
    "C4Context\n  Person(a, \"A\")\n  System(b, \"B\")\n  Rel(a, b, \"uses\")\n",
    "flowchart LR\n  a --> b\n",
    "stateDiagram-v2\n  [*] --> A\n",
    "block\n  a b\n",
    "sequenceDiagram\n  A->>B: hi\n",
    "pie\n  \"a\": 1\n  \"b\": 2\n",
    "eventmodeling\n\ntf 01 ui A\ntf 02 cmd B\n",
    "json\n{\"a\": 1}\n",
    "quadrantChart\n  A: [0.3, 0.6]\n",
];

#[test]
fn an_unusable_value_leaves_the_themes_own_in_every_family() {
    let unusable = [
        "red}*{x:y",
        "\"red",
        "re\\64",
        "\"><script>x</script>",
        "red/*",
        "red;fill:blue",
        "url(https://example.com/a)",
        ")",
        "!important",
    ];
    for source in DIAGRAMS {
        let plain = session(&json!({"theme": "default"})).render_svg(source, "x").unwrap();
        for value in unusable {
            for config in [
                json!({"theme": "default", "fontFamily": value}),
                json!({"theme": "default", "themeVariables": {
                    "fontFamily": value, "mainBkg": value, "primaryColor": value, "lineColor": value, "nodeBorder": value,
                    "textColor": value, "cScale0": value, "git0": value, "archEdgeColor": value, "personBkg": value,
                    "pie1": value, "emUiFill": value, "quadrant1Fill": value, "actorBkg": value, "strokeWidth": value,
                    "dropShadow": value, "borderColorArray": ["red", value], "radar": {"axisColor": value},
                }}),
            ] {
                let mut s = session(&config);
                let svg = s.render_svg(source, "x").unwrap_or_else(|e| panic!("{config}: {e}\n{source}"));
                assert_eq!(svg, plain, "{config}\n{source}");
                let warned = s.warnings().iter().filter(|w| w.kind == WarningKind::InvalidSetting).count();
                let set = config.get("themeVariables").map_or(1, |v| v.as_object().unwrap().len());
                assert_eq!(warned, set, "{:?}", s.warnings());
            }
        }
    }
}

#[test]
fn a_dropped_value_leaves_the_layer_below() {
    let source = "---\nconfig:\n  theme: default\n  themeVariables:\n    mainBkg: 'red}'\n    lineColor: '#0000ff'\n---\nflowchart LR\n  a --> b\n";
    let mut s = session(&json!({"themeVariables": {"mainBkg": "#abcdef"}}));
    // Each render warns, also one the session remembers.
    for _ in 0..2 {
        let svg = s.render_svg(source, "x").unwrap();
        assert!(svg.contains("fill=\"#abcdef\""), "{svg}");
        assert!(svg.contains("stroke=\"#0000ff\""), "{svg}");
        let messages: Vec<&str> = s.warnings().iter().map(|w| w.message.as_str()).collect();
        assert_eq!(
            messages,
            ["themeVariables.mainBkg `red}` is not a usable style value; it is ignored and the theme's own value is used"]
        );
    }
    // An embedded diagram draws with the host's values and adds no warning.
    let svg = s
        .render_svg(&source.replace("a --> b", "mermaid m {\n    flowchart LR\n      c --> d\n  }"), "x")
        .unwrap();
    assert!(svg.contains("fill=\"#abcdef\""), "{svg}");
    assert_eq!(s.warnings().len(), 1, "{:?}", s.warnings());
}

#[test]
fn an_important_value_is_drawn_and_wins_among_the_themes_rules() {
    // The root's section rule sets its border over `nodeBorder`'s.
    let source = "mindmap\n  root((R))\n    a\n";
    let front = |flag: &str| format!("---\nconfig:\n  theme: default\n  themeVariables:\n    nodeBorder: '#123456{flag}'\n---\n{source}");
    let site = |flag: &str| json!({"theme": "default", "themeVariables": {"nodeBorder": format!("#123456{flag}")}});
    let root = |svg: &str| {
        let at = svg.find("<circle class=\"basic label-container\"").unwrap();
        svg[at..at + svg[at..].find('>').unwrap()].to_owned()
    };
    for (flag, wins) in [("", false), (" !important", true), (" ! IMPORTANT", true)] {
        for svg in [
            session(&site(flag)).render_svg(source, "x").unwrap(),
            session(&json!({})).render_svg(&front(flag), "x").unwrap(),
        ] {
            assert_eq!(root(&svg).contains("stroke=\"#123456\""), wins, "{flag}: {}", root(&svg));
            assert!(!svg.to_lowercase().contains("important"), "{flag}");
        }
    }
    // A diagram's own `style` is `!important` as well and closer.
    let config = json!({"theme": "default", "themeVariables": {"mainBkg": "#123456 !important"}});
    let svg = session(&config)
        .render_svg("flowchart LR\n  a --> b\n  style a fill:#ff0000\n", "x")
        .unwrap();
    assert!(svg.contains("fill=\"#ff0000\"") && svg.contains("fill=\"#123456\""), "{svg}");
    // Where nothing competes it draws as the plain value does, the colours
    // derived from it included.
    for source in DIAGRAMS {
        let render = |flag: &str| {
            let value = format!("#123456{flag}");
            let mut s = session(&json!({"theme": "default", "fontFamily": format!("Arial{flag}"),
                "themeVariables": {"primaryColor": value, "pie1": value, "archEdgeColor": value, "fontSize": format!("18px{flag}")}}));
            let svg = s.render_svg(source, "x").unwrap_or_else(|e| panic!("{flag}: {e}\n{source}"));
            assert!(s.warnings().is_empty(), "{:?}", s.warnings());
            svg
        };
        assert_eq!(render(" !important"), render(""), "{source}");
    }
}

#[test]
fn usable_values_stay_as_written() {
    let mut dropped = vec![];
    let mut layer = json!({
        "fontFamily": "\"Open Sans\", Arial;",
        "themeVariables": {"a": "", "b": "rgb(1, 2, 3)", "c": 4, "d": ["#fff", null], "e": "url(#own)", "f": "red ;"},
    });
    drop_unusable(&mut layer, &mut dropped);
    assert_eq!(dropped, Vec::<String>::new());
    assert_eq!(
        layer,
        json!({
            "fontFamily": "\"Open Sans\", Arial",
            "themeVariables": {"a": "", "b": "rgb(1, 2, 3)", "c": 4, "d": ["#fff", null], "e": "url(#own)", "f": "red "},
        })
    );
}

#[test]
fn an_important_palette_size_is_read_as_the_plain_one() {
    let render = |limit: &str| {
        session(&json!({"themeVariables": {"THEME_COLOR_LIMIT": limit}}))
            .render_svg("timeline\n  2002 : a\n  2003 : b\n", "x")
            .map_err(|e| e.to_string())
    };
    for limit in ["1", "12", "300", "100000000"] {
        for end in [" !important", ";", " !important;"] {
            assert_eq!(render(&format!("{limit}{end}")), render(limit), "{limit}{end}");
        }
    }
    let refused = render("300 !important").unwrap_err();
    assert!(refused.contains("exceeds the maximum"), "{refused}");
}

/// A diagram of `section` per setting of its own that styles or measures.
const SECTION_SETTINGS: [(&str, &str, &str); 14] = [
    ("journey", "titleColor", "journey\n  title T\n  section S\n    Make tea: 5: Me\n"),
    ("journey", "titleFontFamily", "journey\n  title T\n  section S\n    Make tea: 5: Me\n"),
    ("journey", "titleFontSize", "journey\n  title T\n  section S\n    Make tea: 5: Me\n"),
    ("journey", "actorColours", "journey\n  title T\n  section S\n    Make tea: 5: Me\n"),
    ("sankey", "linkColor", "sankey\n\nA,B,10\nA,C,5\n"),
    ("sequence", "actorFontFamily", "sequenceDiagram\n  A->>B: hi\n  Note over A: n\n"),
    ("sequence", "noteFontFamily", "sequenceDiagram\n  A->>B: hi\n  Note over A: n\n"),
    ("sequence", "messageFontFamily", "sequenceDiagram\n  A->>B: hi\n  Note over A: n\n"),
    ("sequence", "messageAlign", "sequenceDiagram\n  A->>B: hi\n  Note over A: n\n"),
    ("usecase", "actorFontFamily", "usecase\n  actor U\n  U --> Buy\n"),
    ("usecase", "usecaseFontFamily", "usecase\n  actor U\n  U --> Buy\n"),
    (
        "c4",
        "personFontFamily",
        "C4Context\n  Person(a, \"A\")\n  System(b, \"B\")\n  Rel(a, b, \"uses\")\n",
    ),
    (
        "c4",
        "messageFontWeight",
        "C4Context\n  Person(a, \"A\")\n  System(b, \"B\")\n  Rel(a, b, \"uses\")\n",
    ),
    ("railroad", "terminalFill", "railroad-ebnf\na = \"x\" | b ;\n"),
];

#[test]
fn an_unusable_section_setting_leaves_the_default() {
    for (section, key, source) in SECTION_SETTINGS {
        let plain = session(&json!({})).render_svg(source, "x").unwrap();
        for value in ["url(https://example.com/a)", "\"red", "red;fill:blue", "a}b{", "re\\64"] {
            let mut s = session(&json!({(section): {(key): value}}));
            let svg = s.render_svg(source, "x").unwrap_or_else(|e| panic!("{section}.{key} {value}: {e}"));
            assert_eq!(svg, plain, "{section}.{key} {value}");
            let messages: Vec<&str> = s.warnings().iter().map(|w| w.message.as_str()).collect();
            assert_eq!(
                messages,
                [format!(
                    "{section}.{key} `{value}` is not a usable style value; it is ignored and the setting below it or the default is used"
                )]
            );
        }
    }
}

/// The diagram's unusable value leaves the site's, in front matter and in a
/// directive alike.
#[test]
fn a_dropped_section_setting_leaves_the_site_s() {
    let source = "journey\n  title T\n  section S\n    Make tea: 5: Me\n";
    for layered in [
        format!("---\nconfig:\n  journey:\n    titleColor: 'url(https://example.com/a)'\n---\n{source}"),
        format!("%%{{init: {{\"journey\": {{\"titleColor\": \"url(https://example.com/a)\"}}}}}}%%\n{source}"),
    ] {
        let mut s = session(&json!({"journey": {"titleColor": "#123456"}}));
        let svg = s.render_svg(&layered, "x").unwrap();
        assert!(svg.contains("fill=\"#123456\"") && !svg.contains("example.com"), "{svg}");
        assert_eq!(s.warnings().len(), 1, "{:?}", s.warnings());
    }
}

/// An embedded block's own sections are checked as well; the host's value
/// stays.
#[test]
fn an_embedded_block_s_settings_are_checked() {
    let source = "---\nconfig:\n  journey:\n    titleColor: '#123456'\n---\nflowchart LR\n  a --> m\n  mermaid m {\n    ---\n    config:\n      journey:\n        titleColor: 'url(https://example.com/a)'\n    ---\n    journey\n      title T\n      section S\n        Make tea: 5: Me\n  }\n";
    let mut s = session(&json!({}));
    let svg = s.render_svg(source, "x").unwrap();
    assert!(svg.contains("fill=\"#123456\"") && !svg.contains("example.com"), "{svg}");
    let messages: Vec<&str> = s.warnings().iter().map(|w| w.message.as_str()).collect();
    assert!(messages.len() == 1 && messages[0].starts_with("journey.titleColor `url("), "{messages:?}");
}

/// Texts, names and switches are no style values.
#[test]
fn other_section_settings_are_not_checked() {
    let layer = json!({
        "containerColors": true,
        "themeCSS": "a{b:c}",
        "sankey": {"prefix": "url(x) {", "suffix": ")", "nodeColors": {"A \"b\"": "#fff"}},
        "gantt": {"axisFormat": "%Y (%m"},
        "gitGraph": {"mainBranchName": "a{b"},
        "treeView": {"filenameIcons": {"myColor": "a:b}"}},
        "timeline": {"disableMulticolor": true},
        "journey": {"titleColor": "", "actorColours": ["red", null]},
    });
    let (mut checked, mut dropped) = (layer.clone(), vec![]);
    drop_unusable(&mut checked, &mut dropped);
    assert_eq!((checked, dropped), (layer, vec![]));
    // The defaults pass as they are.
    let defaults: Value = serde_json::from_str(include_str!("../defaults.json")).unwrap();
    let mut checked = defaults.clone();
    let mut dropped = vec![];
    drop_unusable(&mut checked, &mut dropped);
    // The default font family's closing `;` goes.
    checked["fontFamily"] = defaults["fontFamily"].clone();
    assert_eq!((checked, dropped), (defaults, vec![]));
}

/// The names' kinds are those of every built-in theme's values, so a new
/// variable with a name of another form shows here.
#[test]
fn every_built_in_theme_value_is_of_its_kind() {
    fn check(members: &Map<String, Value>, theme: &str) {
        for (key, value) in members {
            let kind = Place::Theme.kind(key).unwrap();
            let colour = |text: &str| zonks_html::style_attribute::is_colour(text.trim());
            let texts: Vec<&str> = match value {
                Value::Object(inner) => {
                    check(inner, theme);
                    continue;
                }
                Value::Array(items) => items.iter().map(|v| v.as_str().unwrap()).collect(),
                Value::String(text) => vec![text],
                _ => {
                    assert!(kind.takes(value), "{theme}: {key} {value}");
                    continue;
                }
            };
            for text in texts {
                // A placeholder of the constructor no diagram reads.
                if text == "calculated" {
                    continue;
                }
                let plain = usable_value(text).unwrap();
                assert!(kind.reads(plain), "{theme}: {key} `{text}` is no {kind:?}");
                let named = matches!(kind, Kind::Colour | Kind::Colours);
                let coloured = colour(plain) || plain.split(',').all(colour);
                assert_eq!(named, coloured, "{theme}: {key} `{text}` is a {kind:?}");
            }
        }
    }
    for theme in crate::theme::names() {
        let variables = crate::theme::variables(theme, None).unwrap().unwrap();
        check(variables.as_object().unwrap(), theme);
    }
}

#[test]
fn unreadable_values_are_named_by_what_they_are_not() {
    let check = |layer: Value| {
        let (mut kept, mut dropped) = (layer, vec![]);
        drop_unusable(&mut kept, &mut dropped);
        (kept, dropped)
    };
    for (key, value, noun) in [
        ("primaryColor", json!("notacolor"), "colour"),
        ("pie3", json!(5), "colour"),
        ("cScale0", json!({"a": "red"}), "colour"),
        ("borderColorArray", json!(["red", "nored"]), "list of colours"),
        ("fontSize", json!("big"), "font size in pixels"),
        ("fontSize", json!("2em"), "font size in pixels"),
        ("fontSize", json!(0), "font size in pixels"),
        ("strokeWidth", json!("thick"), "size"),
        ("noteFontWeight", json!("heavy"), "font weight"),
    ] {
        let (kept, dropped) = check(json!({"themeVariables": {(key): value}}));
        assert_eq!(kept, json!({"themeVariables": {}}), "{key}");
        let what = format!(" is not a {noun}; it is ignored and the theme's own value is used");
        assert!(dropped.len() == 1 && dropped[0].ends_with(&what), "{key}: {dropped:?}");
    }
    for (section, key, value, noun) in [
        ("c4", "personFontSize", json!(-3), "size"),
        ("usecase", "actorFontWeight", json!("heavy"), "font weight"),
        ("sequence", "noteAlign", json!("up"), "text alignment"),
        ("sankey", "linkColor", json!("middle"), "colour"),
        ("sankey", "nodeColors.A", json!("nored"), "colour"),
        ("journey", "actorColours", json!(["nored"]), "list of colours"),
    ] {
        let settings = match key.split_once('.') {
            Some((key, name)) => json!({(key): {(name): value}}),
            None => json!({(key): value}),
        };
        let (_, dropped) = check(json!({(section): settings}));
        assert!(
            dropped.len() == 1 && dropped[0].starts_with(&format!("{section}.{key} `")) && dropped[0].contains(&format!(" is not a {noun};")),
            "{section}.{key}: {dropped:?}"
        );
    }
    // Readable ones stay; a bare font size is pixels.
    for (value, kept) in [
        (json!(20), "20px"),
        (json!("20"), "20px"),
        (json!("1.5px"), "1.5px"),
        (json!("20 !important"), "20px !important"),
    ] {
        assert_eq!(
            check(json!({"themeVariables": {"fontSize": value}})),
            (json!({"themeVariables": {"fontSize": kept}}), vec![])
        );
    }
    let readable = json!({
        "themeVariables": {"primaryColor": "none", "lineColor": "currentColor", "pie1": "url(#g)", "mainBkg": "oklch(0.7 0.1 200)", "strokeWidth": 2},
        "sankey": {"linkColor": "gradient"},
        "journey": {"titleFontSize": "large"},
        "maxTextSize": "invalid",
    });
    assert_eq!(check(readable.clone()), (readable, vec![]));
    // The magnitude bound refuses these: they stay.
    for size in [json!(1e10), json!("1e10px"), json!("-1e10")] {
        assert_eq!(check(json!({"themeVariables": {"fontSize": size}})).1, Vec::<String>::new(), "{size}");
    }
}

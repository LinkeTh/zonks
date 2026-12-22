use super::Sheet;
use super::reference::{create_user_styles, user_styles};
use super::sheet::{check_substitution, check_value, minify};
use serde_json::Value;

/// A diagram type each upstream style module is registered for.
const MODULES: [(&str, &str); 31] = [
    ("diagrams/architecture/architectureStyles.ts", "architecture"),
    ("diagrams/c4/styles.js", "c4"),
    ("diagrams/timeline/styles.js", "timeline"),
    ("diagrams/git/styles.js", "gitGraph"),
    ("diagrams/flowchart/styles.ts", "flowchart-v2"),
    ("diagrams/mindmap/styles.ts", "mindmap"),
    ("diagrams/agentflow/styles.ts", "agentflow"),
    ("diagrams/kanban/styles.ts", "kanban"),
    ("diagrams/class/styles.js", "classDiagram"),
    ("diagrams/er/styles.ts", "er"),
    ("diagrams/gantt/styles.js", "gantt"),
    ("diagrams/pie/pieStyles.ts", "pie"),
    ("diagrams/requirement/styles.js", "requirement"),
    ("diagrams/sequence/styles.js", "sequence"),
    ("diagrams/swimlanes/styles.ts", "swimlane"),
    ("diagrams/state/styles.js", "stateDiagram"),
    ("diagrams/user-journey/styles.js", "journey"),
    ("diagrams/quadrant-chart/quadrantDiagram.ts", "quadrantChart"),
    ("diagrams/sankey/styles.js", "sankey"),
    ("diagrams/packet/styles.ts", "packet"),
    ("diagrams/block/styles.ts", "block"),
    ("diagrams/eventmodeling/styles.js", "eventmodeling"),
    ("diagrams/treeView/styles.ts", "treeView"),
    ("diagrams/radar/styles.ts", "radar"),
    ("diagrams/ishikawa/ishikawaStyles.ts", "ishikawa"),
    ("diagrams/treemap/styles.ts", "treemap"),
    ("diagrams/railroad/styles.ts", "railroad"),
    ("diagrams/venn/styles.ts", "venn"),
    ("diagrams/wardley/styles.ts", "wardley"),
    ("diagrams/cynefin/styles.ts", "cynefin"),
    ("diagrams/usecase/styles.ts", "usecase"),
];

/// The style modules whose rules the family's painter writes as attributes
/// (Mermaid 13's structure) and whose selectors share no class to filter
/// them by ([`PAINTED`]): their stylesheets are not compared (the
/// family's painter tests check its attributes against the rules).
const PAINTED_MODULES: &[&str] = &["diagrams/sequence/styles.js"];

/// Every style module's stylesheet equals the pinned Mermaid's, captured
/// once (`fixtures/mermaid-stylesheets.json`) under the site configurations
/// `{theme, look}` recorded with it.
#[test]
fn stylesheets_match_mermaid() {
    let capture: Value = serde_json::from_str(include_str!("../../../fixtures/mermaid-stylesheets.json")).unwrap();
    let namespace = capture["namespace"].as_str().unwrap();
    let render_id = namespace.strip_prefix('#').unwrap();
    let mut failures = vec![];
    let mut compared = 0;
    for case in capture["cases"].as_array().unwrap() {
        let module = case["module"].as_str().unwrap();
        if PAINTED_MODULES.contains(&module) {
            continue;
        }
        // Node has no CSSOM: C4's font rules failed upstream.
        let Some(expected) = case["output"].as_str() else {
            assert_eq!(module, "diagrams/c4/styles.js");
            continue;
        };
        let expected = without_painted_rules(&as_default_look(&without_rough_nodes(expected)), module);
        let expected = expected.as_str();
        let (theme, look) = (case["theme"].as_str().unwrap(), case["look"].as_str().unwrap());
        let mut state = crate::config::ConfigState::new();
        state.initialize(&serde_json::json!({"theme": theme, "look": look})).unwrap();
        let config = state.effective();
        let id = MODULES
            .iter()
            .find(|(m, _)| *m == module)
            .unwrap_or_else(|| panic!("{module} is not registered"))
            .1;
        compared += 1;
        match user_styles(&config, id, &[], render_id, false).map(|css| without_own_rules(&css, module)) {
            Ok(actual) if actual == expected => {}
            Ok(actual) => {
                let at = actual.chars().zip(expected.chars()).take_while(|(a, b)| a == b).count();
                let around = |s: &str| s.chars().skip(at.saturating_sub(60)).take(140).collect::<String>();
                failures.push(format!(
                    "{module} {theme}/{look}: differs at char {at}\n  expected: {:?}\n  actual:   {:?}",
                    around(expected),
                    around(&actual)
                ));
            }
            Err(error) => failures.push(format!("{module} {theme}/{look}: {error}")),
        }
    }
    assert!(compared > 10, "only {compared} cases");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The modules whose family rules the painters write as attributes
/// (Mermaid 13's structure), by a class their selectors name: the
/// stylesheet no longer holds them (each family's paint tests compare them
/// with the capture).
const PAINTED: [(&str, &[&str]); 17] = [
    ("diagrams/railroad/styles.ts", &[".railroad-"]),
    ("diagrams/treeView/styles.ts", &[".treeView-"]),
    ("diagrams/cynefin/styles.ts", &[".cynefin"]),
    ("diagrams/ishikawa/ishikawaStyles.ts", &[".ishikawa"]),
    ("diagrams/pie/pieStyles.ts", &[".pie", ".slice", ".legend"]),
    ("diagrams/packet/styles.ts", &[".packet"]),
    (
        "diagrams/user-journey/styles.js",
        &[
            ".label",
            ".mouth",
            "svg line",
            ".legend",
            ".face",
            " .node",
            ".arrowheadPath",
            ".edgePaths",
            ".flowchart-link",
            ".edgeLabel",
            ".cluster text",
            ".mermaidTooltip",
            "-type-",
        ],
    ),
    (
        "diagrams/gantt/styles.js",
        &[
            ".mermaid-main-font",
            ".exclude-range",
            ".section",
            ".grid",
            ".today",
            ".task",
            ".milestone",
            ".done",
            ".active",
            ".crit",
            ".vert",
            ".titleText",
        ],
    ),
    ("diagrams/radar/styles.ts", &[".radar"]),
    (
        "diagrams/sankey/styles.js",
        &[" .label", ".node-labels", ".sankey-label", " .node rect", " .link"],
    ),
    ("diagrams/wardley/styles.ts", &[".wardley"]),
    ("diagrams/venn/styles.ts", &[".venn"]),
    ("diagrams/treemap/styles.ts", &[".treemap"]),
    (
        "diagrams/timeline/styles.js",
        &[
            "=.edge",
            ".section-",
            ".node-icon-",
            ".disabled",
            ".lineWrapper",
            ".icon-container",
            ".eventWrapper",
            ".edge-depth-",
        ],
    ),
    (
        "diagrams/git/styles.js",
        &[".commit", ".branch", ".label", ".arrow", ".tag-", ".gitTitleText"],
    ),
    (
        "diagrams/architecture/architectureStyles.ts",
        &["=.edge", ".arrow", ".node-bkg", ".node-icon-text"],
    ),
    ("diagrams/c4/styles.js", &[".person", "marker path", ".c4-shape"]),
];

/// `css` without the rules [`PAINTED`] names for `module`.
fn without_painted_rules(css: &str, module: &str) -> String {
    let Some((_, classes)) = PAINTED.iter().find(|(m, _)| *m == module) else {
        return css.to_owned();
    };
    let mut out = String::new();
    let mut rest = css;
    while let Some(close) = rest.find('}') {
        let rule = &rest[..=close];
        let selectors = rule.split('{').next().unwrap_or_default();
        // `=selector`: a selector of the list that is exactly this one
        // (after the SVG's scope), where its name also starts others'.
        let exact = |s: &str| {
            selectors
                .split(',')
                .any(|one| one.split_once(' ').map_or("&", |(_, rest)| rest.trim()) == s)
        };
        let names = |class: &&str| match class.strip_prefix('=') {
            Some(s) => exact(s),
            None => selectors.contains(class),
        };
        if !classes.iter().any(names) {
            out.push_str(rule);
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Rules zonks adds to a module's stylesheet on purpose, by their selector
/// (deliberate deviations, each documented where its rule is added).
const OWN_RULES: [(&str, &str); 1] = [
    // A class note's SVG text takes the note text colour (jdi #469).
    ("diagrams/class/styles.js", ".noteLabel text{"),
];

/// `css` without the rules of [`OWN_RULES`] for `module`; each must be there.
fn without_own_rules(css: &str, module: &str) -> String {
    let mut out = css.to_owned();
    for (_, selector) in OWN_RULES.iter().filter(|(m, _)| *m == module) {
        let at = out.find(selector).unwrap_or_else(|| panic!("{module}: no {selector}"));
        // From the end of the previous rule, so the namespace prefix goes too.
        let start = out[..at].rfind('}').map_or(0, |i| i + 1);
        let end = at + out[at..].find('}').expect("a rule ends") + 1;
        out.replace_range(start..end, "");
    }
    out
}

/// Mermaid's neo look as zonks names it: `[data-look]` selectors for every look, the
/// `solid-line` divider class, and without the two rules for classes nothing draws.
fn as_default_look(css: &str) -> String {
    let mut out = css
        .replace(r#"[data-look="neo"]"#, "[data-look]")
        .replace("[data-look=neo]", "[data-look]");
    out = out.replace(".neo-line ", ".solid-line ");
    for dead in [".node .neo-node{", "[data-look].icon-shape .icon-neo path{"] {
        if let Some(at) = out.find(dead) {
            // From the end of the previous rule, so the namespace prefix goes too.
            let start = out[..at].rfind('}').map_or(0, |i| i + 1);
            let end = at + out[at..].find('}').expect("a rule ends") + 1;
            out.replace_range(start..end, "");
        }
    }
    out
}

/// `css` without its `.rough-node` selectors (the dropped handDrawn look), which zonks
/// does not write: each is removed with its separating comma.
fn without_rough_nodes(css: &str) -> String {
    let mut out = css.to_owned();
    while let Some(at) = out.find(".rough-node") {
        let start = out[..at].rfind([',', '}', '{']).map_or(0, |i| i + 1);
        let end = at + out[at..].find([',', '{']).expect("a selector ends");
        if out[end..].starts_with(',') {
            out.replace_range(start..=end, "");
        } else {
            assert!(out[..start].ends_with(','), "a rule of .rough-node selectors only");
            out.replace_range(start - 1..end, "");
        }
    }
    out
}

#[test]
fn rules_are_confined_to_the_svg_and_minified() {
    let mut s = Sheet::new("#d");
    s.line("&{fill:red;}").unwrap();
    s.line("@keyframes k{to{x:0;}}").unwrap();
    s.rule(".a > b ,  .c:not(.x, .y)", " fill : red ; stroke:  ; font-family: \"a b\" ,  c ")
        .unwrap();
    s.rule(".empty", "stroke:;").unwrap();
    assert_eq!(
        s.finish(),
        "#d{fill:red;}@keyframes k{to{x:0;}}#d .a>b,#d .c:not(.x, .y){fill:red;font-family:\"a b\",c;}"
    );
    assert_eq!(minify("rgba(1, 2, 3)  9,5 !important"), "rgba(1, 2, 3) 9,5!important");
}

#[test]
fn filled_values_cannot_change_the_rule_structure() {
    for value in ["red}", "a{b", "url(x", "\"open", "a\\b", "x /* y", "a)("] {
        assert!(check_value(value).is_err(), "{value}");
    }
    for value in [
        "rgba(1, 2, 3, 0.5)",
        "\"trebuchet ms\", verdana",
        "drop-shadow( 1px 2px 2px rgba(0,0,0,1));",
    ] {
        assert!(check_value(value).is_ok(), "{value}");
    }
    let mut state = crate::config::ConfigState::new();
    state
        .initialize(&serde_json::json!({"themeVariables": {"lineColor": "red} * {fill:red"}}))
        .unwrap();
    // The configuration drops such a value before any rule is filled.
    let css = create_user_styles(&state.effective(), "flowchart-v2", &[], "d").unwrap();
    assert!(!css.contains("fill:red"), "{css}");
    // A line break ends a CSS string (a bad string).
    for value in ["\"a\nb\"", "'a\rb'", "\"a\x0Cb\""] {
        assert!(check_value(value).is_err(), "{value:?}");
    }
}

/// A theme variable is one property value: it cannot add declarations (to the
/// rule on the SVG itself, say), fetch resources, or leave a quoted string.
#[test]
fn substitutions_are_single_values() {
    let styles = |vars: Value| {
        let mut state = crate::config::ConfigState::new();
        state.initialize(&serde_json::json!({ "themeVariables": vars })).unwrap();
        create_user_styles(&state.effective(), "flowchart-v2", &[], "d")
    };
    for vars in [
        serde_json::json!({"textColor": "red;position:fixed"}),
        serde_json::json!({"textColor": "red;position:fixed;"}),
        serde_json::json!({"fontSize": "16px;width:100vw"}),
        serde_json::json!({"mainBkg": "url(https://example.invalid/x.png)"}),
        serde_json::json!({"mainBkg": "URL( 'x.svg#a')"}),
        serde_json::json!({"mainBkg": "image-set(\"x.png\" 1x)"}),
        serde_json::json!({"fontFamily": "\"a\nb\""}),
    ] {
        assert_eq!(styles(vars.clone()), styles(serde_json::json!({})), "{vars}");
        let value = vars.as_object().unwrap().values().next().unwrap().as_str().unwrap();
        assert!(check_substitution(value, false, true).is_err(), "{value}");
    }
    // Palette colours are written into rules directly: checked the same way.
    let palette = |module: &str, color: &str| {
        let mut state = crate::config::ConfigState::new();
        state
            .initialize(&serde_json::json!({
                "theme": "redux-color",
                "themeVariables": {"borderColorArray": [color]},
            }))
            .unwrap();
        create_user_styles(&state.effective(), module, &[], "d")
    };
    for (module, _) in MODULES {
        let css = palette(module, "red;position:fixed").unwrap();
        assert!(!css.contains("position:fixed"), "{module}");
    }
    for module in ["flowchart-v2", "er", "classDiagram", "stateDiagram"] {
        assert!(palette(module, "#123456").unwrap().contains("stroke:#123456;"));
    }
    let fragment = styles(serde_json::json!({"mainBkg": "url(#pattern)"})).unwrap();
    assert!(fragment.contains("fill:url(#pattern);"), "{fragment}");

    // A trailing `;` where the template ends the declaration is dropped.
    assert_eq!(check_substitution("a(1);", false, true).unwrap(), "a(1)");
    assert!(check_substitution("a(1);", false, false).is_err());
    // In a quoted template string, plain text only.
    assert_eq!(check_substitution("neo", true, false).unwrap(), "neo");
    for value in ["a\"];x:y;[\"", "a'b", "a\nb", "a\\b"] {
        assert!(check_substitution(value, true, false).is_err(), "{value:?}");
    }
}

#[test]
fn the_rule_on_the_svg_itself_sets_only_its_font_and_text_colour() {
    let mut s = Sheet::new("#d");
    s.line("&{font-family:a;font-size:1px;fill:red;}").unwrap();
    for body in ["position:fixed", "fill:red;width:100vw", "inset:0"] {
        assert!(s.rule("&", body).is_err(), "{body}");
        assert!(s.rule(".a,&", body).is_err(), "{body}");
    }
    s.rule(".a", "position:fixed").unwrap();
    assert_eq!(s.finish(), "#d{font-family:a;font-size:1px;fill:red;}#d .a{position:fixed;}");
}

/// A planned template line writes what the general path writes, for every
/// value: inert values take the plan, all others (white space at the ends,
/// delimiters, groups, quotes, comments, empty values) the general path.
#[test]
fn planned_lines_equal_the_general_path() {
    const TEMPLATES: [&str; 19] = [
        ".a{fill:${x};stroke:${y};}",
        ".a .b,.c>.d{stroke-width:${x}px;font-family:\"${y}\";}",
        ".a{background:url(${x}) ${y};filter:drop-shadow(0 0 ${x} ${y});}",
        ".a{${x}:${y};}",
        ".a{fill: ${x} ;stroke:${y}!important;}",
        ".a{fill:${x}${y};x:${x} ${y} ;}",
        ".a{fill:${x}}",
        ".a{content:'${x} ${y}';fill:${y};}",
        ".a{fill:/${x};stroke:${y}*;}",
        ".a{fill:[${x}];stroke:(${y});}",
        "  .a  ,  .b  {  fill  :  ${x}  ;  ;  stroke  :  ${y}  }  ",
        "&{font-family:${x};fill:${y};}",
        ".a{x:url(${x}-g);y:${y};}",
        ".a{${x} :1;y:${y}}",
        ".a{${x}}",
        "[data-look=\"${x}\"][data-id=\"c-${y}\"].a rect,[data-look=\"${x}\"] .b{fill:${y};}",
        ".a${x},${y} .b{fill:red;}",
        "${x}{fill:${y};}",
        ".a ${x} > ${y}, .b:not(${x}){stroke:${x}}",
    ];
    const VALUES: [&str; 43] = [
        "#9370DB",
        "red",
        "1",
        "16px",
        "rgba(232,232,232, 0.8)",
        "hsl(240, 100%, 46.2745098039%)",
        "trebuchet ms",
        "\"trebuchet ms\", verdana, arial, sans-serif",
        "",
        " red",
        "red ",
        "a  b",
        "a;b",
        "a:b",
        "red;",
        "url(#x)",
        "url(http://x)",
        "*a",
        "a/",
        "a/*b",
        "(a",
        "a)",
        "[a]",
        "a,",
        ",a",
        "!a",
        "a!",
        "(a b)",
        "(a  b)",
        "a\nb",
        "a\\b",
        "a}b",
        "\u{E000}",
        "é b",
        "a(b) c",
        "(a)(b)",
        "&",
        "a&b",
        "a b,c",
        "\u{a0}",
        "\u{a0}a",
        "a\u{3000}",
        "\u{feff}a",
    ];
    let mut planned_lines = 0;
    for template in TEMPLATES {
        for x in VALUES {
            for y in VALUES {
                let lookup = |name: &str| if name == "x" { x } else { y }.to_owned();
                let mut planned = Sheet::new("#my-svg");
                let planned = planned.template_with(template, &lookup).map(|()| planned.finish());
                let mut general = Sheet::new("#my-svg");
                let general = general.template_general(template, &lookup).map(|()| general.finish());
                assert_eq!(planned, general, "{template:?} with x={x:?}, y={y:?}");
                planned_lines += usize::from(super::sheet::takes_plan(template, &lookup));
            }
        }
    }
    // The fast path is taken where it can be.
    assert!(planned_lines > 300, "{planned_lines}");
}

/// A look that redraws shapes as paths twins every rule naming a shape tag.
#[test]
fn reshaped_shapes_keep_their_tag_rules() {
    assert_eq!(
        super::reference::reshaped_selector("#d .node rect.basic").as_deref(),
        Some("#d .node path[data-shape=\"rect\"].basic")
    );
    assert_eq!(super::reference::reshaped_selector("#d .rectangle,#d .rect").as_deref(), None);
    assert_eq!(
        super::reference::reshaped_selector("#d :not(circle)").as_deref(),
        Some("#d :not(path[data-shape=\"circle\"])")
    );
    let css = "#d .a rect{fill:red;}@keyframes k{to{x:0;}}#d .b path{fill:blue;}";
    assert_eq!(
        super::reference::reshaped_tags(css),
        "#d .a rect{fill:red;}#d .a path[data-shape=\"rect\"]{fill:red;}@keyframes k{to{x:0;}}#d .b path{fill:blue;}"
    );
}

#[test]
fn css_drop_shadows_become_filter_parameters() {
    let shadow = super::parse_shadow("drop-shadow( 0px 1px 2px rgba(0, 0, 0, 0.25));").unwrap();
    assert_eq!(
        (shadow.dx, shadow.dy, shadow.deviation, shadow.color.as_str()),
        (0.0, 1.0, 1.0, "rgba(0, 0, 0, 0.25)")
    );
    let shadow = super::parse_shadow("drop-shadow(5px 6px #333)").unwrap();
    assert_eq!((shadow.dx, shadow.dy, shadow.deviation, shadow.color.as_str()), (5.0, 6.0, 0.0, "#333"));
    for other in [
        "none",
        "url(#drop-shadow)",
        "drop-shadow(1px red)",
        "blur(2px)",
        "drop-shadow(1px 2px 3px)",
    ] {
        assert_eq!(super::parse_shadow(other), None, "{other}");
    }
}

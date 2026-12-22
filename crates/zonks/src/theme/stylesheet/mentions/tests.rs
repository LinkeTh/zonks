use super::*;
use crate::theme::stylesheet::create_user_styles;
use serde_json::json;
use std::collections::BTreeSet;

/// The families whose labels are checked against their rules.
const FAMILIES: [&str; 10] = [
    "flowchart-v2",
    "flowchart-elk",
    "swimlane",
    "agentflow",
    "classDiagram",
    "stateDiagram",
    "er",
    "requirement",
    "usecase",
    "mindmap",
];

fn class_def(id: &str, styles: &[&str], text_styles: &[&str]) -> ClassDef {
    let owned = |s: &[&str]| s.iter().map(|s| (*s).to_owned()).collect();
    ClassDef {
        id: id.into(),
        styles: owned(styles),
        text_styles: owned(text_styles),
        comma_split: false,
    }
}

/// The names after `sigil` in `text`, escapes kept; one starts with a
/// letter, `_`, `-` or an escape.
fn names(text: &str, sigil: char, out: &mut BTreeSet<String>) {
    for (at, _) in text.match_indices(sigil) {
        if text[..at].ends_with('\\') {
            continue;
        }
        let mut name = String::new();
        let mut chars = text[at + 1..].chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => name.extend([Some(c), chars.next()].into_iter().flatten()),
                c if c.is_alphanumeric() || c == '-' || c == '_' => name.push(c),
                _ => break,
            }
        }
        if name.starts_with(|c: char| !c.is_ascii_digit()) {
            out.insert(name);
        }
    }
}

/// The classes the selectors of `css` name, and the ids they name or its
/// values refer to (`url(#id)`).
fn tokens(css: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut classes, mut ids) = (BTreeSet::new(), BTreeSet::new());
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let selectors = rest[..open].rsplit('}').next().unwrap();
        if !selectors.starts_with('@') {
            // Attribute selectors hold no class.
            for (i, part) in selectors.split(['[', ']']).enumerate() {
                if i % 2 == 0 {
                    names(part, '.', &mut classes);
                    names(part, '#', &mut ids);
                }
            }
        }
        rest = &rest[open + 1..];
    }
    for url in css.split("url(").skip(1) {
        names(&url[..url.find(')').unwrap()], '#', &mut ids);
    }
    (classes, ids)
}

/// The typed mentions are the tokens of the rules Mermaid 12's stylesheet
/// holds, for every family under every theme and look.
#[test]
fn mentions_equal_the_stylesheets_tokens() {
    let classes = [
        class_def("warm", &["fill:#f00", "color:red"], &["color:red"]),
        class_def("node-x", &["stroke:blue"], &[]),
        class_def("onlyText", &[], &["color:red"]),
        class_def("dropped", &["bogus:1"], &[]),
        class_def("bare", &[], &[]),
    ];
    let mut configs = vec![];
    for theme in crate::theme::themes::names() {
        configs.push(json!({"theme": theme}));
        configs.push(json!({"theme": theme, "containerColors": true}));
    }
    for look in crate::looks::names() {
        configs.push(json!({"look": look}));
        configs.push(json!({"look": look, "theme": "redux-color"}));
    }
    for limit in [0, 1, 3] {
        configs.push(json!({"themeVariables": {"THEME_COLOR_LIMIT": limit}}));
    }
    configs.push(json!({"themeVariables": {"useGradient": true}}));
    configs.push(json!({"themeVariables": {"dropShadow": "url(#drop-shadow)"}}));
    configs.push(json!({"themeVariables": {"dropShadow": "none"}}));
    configs.push(json!({"theme": "redux-color", "usecase": {"colorScheme": "rotate"}}));
    let mut slots = 0;
    for init in &configs {
        let mut state = crate::config::ConfigState::new();
        state.initialize(init).unwrap();
        let resolved = crate::config::Resolved::render(&state, "flowchart LR\nA").unwrap();
        for family in FAMILIES {
            for (defs, id) in [(&classes[..], "my-svg"), (&[], "a.b:c")] {
                let css = create_user_styles(&resolved.config, family, defs, id).unwrap();
                let (mut in_classes, in_ids) = tokens(&css);
                // A look's shadow rule names the render id unescaped
                // (`#a.b:c-look-shadow`): `class` finds it in the references.
                in_classes.remove("b");
                let mentions = Mentions::new(&resolved.config, family, defs, id).unwrap();
                let at = format!("{family} {init} {id}");
                let named: BTreeSet<String> = mentions.named().classes.iter().map(|c| c.to_string()).collect();
                assert_eq!(named, in_classes, "{at}");
                let mut references = BTreeSet::new();
                names(&mentions.named().references, '#', &mut references);
                assert_eq!(references, in_ids, "{at}");
                slots += usize::from(named.contains("swimlane-title") || named.contains("af-kind-tool"));
                for name in ["warm", "dropped", "section-0", "node", "nod", "b", "other"] {
                    assert_eq!(mentions.class(name), super::mentions(&css, '.', name), ".{name} {at}");
                }
                for name in ["my-svg", "my-svg-gradient", "my-svg-look-shadow", "drop-shadow", "a", "a.b:c", "other"] {
                    assert_eq!(mentions.id(name), super::mentions(&css, '#', name), "#{name} {at}");
                }
            }
        }
    }
    assert!(slots > 0);
}

#[test]
fn no_rules_name_nothing() {
    let none = Mentions::none();
    assert!(!none.class("node") && !none.id("mermaid"));
}

/// What the stylesheet refused still fails.
#[test]
fn unusable_rules_fail() {
    let error = |config: Value, family: &str, defs: &[ClassDef]| Mentions::new(&config, family, defs, "d").err();
    let defs = [class_def("1a", &["fill:red"], &[])];
    assert_eq!(error(json!({}), "flowchart-v2", &defs).unwrap(), "unsupported class name \"1a\"");
    assert_eq!(
        error(json!({"fontFamily": "a}b"}), "usecase", &[]).unwrap(),
        "unsupported fontFamily value \"a}b\""
    );
}

//! Explicit settings across the configuration sources.
use super::Explicit;
use crate::config::{ConfigState, Resolved};
use serde_json::{Value, json};

/// The explicit settings of one render of `source` after
/// `initialize(site)`.
fn explicit(site: Value, source: &str) -> Explicit {
    let mut state = ConfigState::new();
    state.initialize(&site).expect("initialize");
    Resolved::render(&state, source).expect("resolved").explicit().clone()
}

const KANBAN: &str = "kanban\n  todo[Todo]\n    a[A]\n";

#[test]
fn defaults_are_not_explicit() {
    let e = explicit(json!({}), KANBAN);
    for path in [
        "kanban.sectionWidth",
        "kanban.padding",
        "flowchart.wrappingWidth",
        "fontSize",
        "theme",
        "themeVariables.fontSize",
    ] {
        assert_eq!(e.get(path), None, "{path}");
    }
}

#[test]
fn the_site_configuration_is_explicit() {
    let e = explicit(json!({"kanban": {"sectionWidth": 300}, "fontSize": 14}), KANBAN);
    assert_eq!(e.get("kanban.sectionWidth"), Some(&json!(300)));
    assert_eq!(e.get("fontSize"), Some(&json!(14)));
    assert!(!e.contains("kanban.padding"));
}

#[test]
fn front_matter_and_directives_are_explicit() {
    let front = "---\nconfig:\n  kanban:\n    sectionWidth: 250\n---\n";
    assert_eq!(
        explicit(json!({}), &format!("{front}{KANBAN}")).get("kanban.sectionWidth"),
        Some(&json!(250))
    );
    let init = "%%{init: {\"flowchart\": {\"wrappingWidth\": 150}}}%%\n";
    assert_eq!(
        explicit(json!({}), &format!("{init}{KANBAN}")).get("flowchart.wrappingWidth"),
        Some(&json!(150))
    );
    // Front matter's top-level gantt shorthands and `%%{wrap}%%`.
    assert_eq!(
        explicit(json!({}), "%%{wrap}%%\nsequenceDiagram\n  A->>B: x\n").get("wrap"),
        Some(&json!(true))
    );
}

#[test]
fn directives_win_over_the_site() {
    let site = json!({"kanban": {"sectionWidth": 300, "padding": 4}});
    let e = explicit(site, &format!("%%{{init: {{\"kanban\": {{\"sectionWidth\": 120}}}}}}%%\n{KANBAN}"));
    assert_eq!(e.get("kanban.sectionWidth"), Some(&json!(120)));
    // The site's other keys of the section stay explicit.
    assert_eq!(e.get("kanban.padding"), Some(&json!(4)));
}

#[test]
fn the_default_value_written_is_explicit() {
    let default = crate::config::default_value("kanban.sectionWidth").unwrap().clone();
    let e = explicit(json!({"kanban": {"sectionWidth": default.clone()}}), KANBAN);
    assert_eq!(e.get("kanban.sectionWidth"), Some(&default));
}

#[test]
fn invalid_values_are_explicit_as_written() {
    // The renderer reads them as Mermaid does (its fallback included).
    for value in [json!("abc"), json!(0), json!("300"), json!([1])] {
        let e = explicit(json!({"kanban": {"sectionWidth": value.clone()}}), KANBAN);
        assert_eq!(e.get("kanban.sectionWidth"), Some(&value), "{value}");
    }
    // A negative one is dropped with a warning (`theme_values::layout_kind`).
    assert!(!explicit(json!({"kanban": {"sectionWidth": -5}}), KANBAN).contains("kanban.sectionWidth"));
}

#[test]
fn null_is_not_explicit() {
    assert!(!explicit(json!({"kanban": {"sectionWidth": null}}), KANBAN).contains("kanban.sectionWidth"));
    assert!(!explicit(json!({"kanban": null}), KANBAN).contains("kanban.sectionWidth"));
    let front = "---\nconfig:\n  kanban:\n    sectionWidth: null\n---\n";
    assert!(!explicit(json!({}), &format!("{front}{KANBAN}")).contains("kanban.sectionWidth"));
    // A directive's `null` does not hide the site's value: it is dropped.
    let site = json!({"kanban": {"sectionWidth": 300}});
    let e = explicit(site, &format!("%%{{init: {{\"kanban\": {{\"sectionWidth\": null}}}}}}%%\n{KANBAN}"));
    assert_eq!(e.get("kanban.sectionWidth"), Some(&json!(300)));
}

#[test]
fn a_section_without_the_key_is_not_explicit() {
    let e = explicit(json!({"flowchart": {}}), &format!("---\nconfig:\n  kanban: {{}}\n---\n{KANBAN}"));
    assert!(e.contains("flowchart"));
    assert!(!e.contains("flowchart.wrappingWidth"));
    assert!(!e.contains("kanban.sectionWidth"));
}

#[test]
fn a_non_object_does_not_hide_the_sites_keys() {
    let site = json!({"flowchart": {"wrappingWidth": 300}});
    let e = explicit(site, &format!("%%{{init: {{\"flowchart\": 5}}}}%%\n{KANBAN}"));
    assert_eq!(e.get("flowchart.wrappingWidth"), Some(&json!(300)));
}

#[test]
fn theme_derived_values_are_not_explicit() {
    let e = explicit(json!({"theme": "dark"}), &format!("%%{{init: {{\"theme\": \"forest\"}}}}%%\n{KANBAN}"));
    assert_eq!(e.get("theme"), Some(&json!("forest")));
    assert!(!e.contains("themeVariables.fontSize"));
    assert!(!e.contains("themeVariables.primaryColor"));
    let e = explicit(json!({"themeVariables": {"fontSize": "20px"}}), KANBAN);
    assert_eq!(e.get("themeVariables.fontSize"), Some(&json!("20px")));
}

#[test]
fn sanitized_directive_settings_are_not_explicit() {
    // Keys outside Mermaid's configuration and the site's `secure` keys
    // never reach the resolved configuration.
    let source = format!("%%{{init: {{\"nonsense\": 1, \"kanban\": {{\"sectionWidth\": 120}}}}}}%%\n{KANBAN}");
    assert!(!explicit(json!({}), &source).contains("nonsense"));
    let e = explicit(json!({"secure": ["kanban"]}), &source);
    assert!(!e.contains("kanban.sectionWidth"));
    // Front matter cannot set initialize-only settings.
    let front = "---\nconfig:\n  maxTextSize: 5\n---\n";
    assert!(!explicit(json!({}), &format!("{front}{KANBAN}")).contains("maxTextSize"));
}

#[test]
fn kept_resolutions_keep_their_explicit_settings() {
    let mut state = ConfigState::new();
    state.initialize(&json!({"kanban": {"padding": 4}})).expect("initialize");
    let source = format!("%%{{init: {{\"kanban\": {{\"sectionWidth\": 120}}}}}}%%\n{KANBAN}");
    for _ in 0..2 {
        let resolved = Resolved::render(&state, &source).expect("resolved");
        assert_eq!(resolved.explicit().get("kanban.sectionWidth"), Some(&json!(120)));
        assert_eq!(resolved.explicit().get("kanban.padding"), Some(&json!(4)));
    }
    // Another render on the same state does not see them.
    let other = Resolved::render(&state, KANBAN).expect("resolved");
    assert!(!other.explicit().contains("kanban.sectionWidth"));
}

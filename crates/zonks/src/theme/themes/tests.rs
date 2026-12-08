use super::variables;
use serde_json::{Value, json};

fn theme(name: &str, overrides: Value) -> Value {
    variables(name, Some(&overrides)).unwrap().unwrap().into_json()
}

#[test]
fn themes_compute_their_variables() {
    let default = theme("default", json!({}));
    assert_eq!(default["primaryColor"], "#ECECFF");
    assert_eq!(default["primaryBorderColor"], "hsl(240, 60%, 86.2745098039%)");
    assert_eq!(default["cScale1"], "hsl(60, 100%, 73.5294117647%)");
    // The constructor's `calculated` placeholders never reach the output.
    let values = default.as_object().unwrap();
    assert!(!values.values().any(|v| v == "calculated"));
    assert!(variables("nope", None).is_none());
    for name in [
        "base",
        "dark",
        "forest",
        "neutral",
        "neo",
        "neo-dark",
        "redux",
        "redux-dark",
        "redux-color",
        "redux-dark-color",
    ] {
        let values = theme(name, json!({}));
        assert!(values["fontFamily"].is_string(), "{name}");
    }
}

#[test]
fn overrides_win_and_feed_the_derived_colors() {
    let dark = theme("base", json!({"primaryColor": "#ff0000", "darkMode": true}));
    assert_eq!(dark["primaryColor"], "#ff0000");
    assert_eq!(dark["secondaryColor"], "hsl(-120, 100%, 50%)");
    // Object-valued variables merge key by key.
    let merged = theme("default", json!({"xyChart": {"titleColor": "red"}}));
    assert_eq!(merged["xyChart"]["titleColor"], "red");
    assert!(merged["xyChart"]["backgroundColor"].is_string());
    // `base`: an explicit node border turns the gradient off unless asked for.
    assert_eq!(theme("base", json!({}))["useGradient"], true);
    assert_eq!(theme("base", json!({"nodeBorder": "#333"}))["useGradient"], false);
    assert_eq!(theme("base", json!({"nodeBorder": "#333", "useGradient": true}))["useGradient"], true);
    // An unparsable colour fails the theme.
    assert!(variables("default", Some(&json!({"primaryColor": 12}))).unwrap().is_err());
}

#[test]
fn zonks_overrides_feed_derived_colors_and_preserve_sibling_roles() {
    let variables = theme(
        "zonks-dark",
        json!({
            "primaryColor":"#324456", "cScale0":"#abc123",
            "xyChart":{"titleColor":"orange"}, "packet":{"labelColor":"gold"},
        }),
    );
    assert_eq!(variables["nodeBkg"], "#324456");
    assert_eq!(variables["packet"]["blockFillColor"], "#324456");
    assert_eq!(variables["packet"]["labelColor"], "gold");
    assert_eq!(variables["xyChart"]["titleColor"], "orange");
    assert!(variables["xyChart"]["plotColorPalette"].as_str().unwrap().starts_with("#abc123,"));
}

#[test]
fn playground_palettes_use_the_ui_canvas_and_text() {
    for (name, canvas, text) in [
        ("yeti", "#ffffff", "#000000"),
        ("yeti-dark", "#282828", "#ffffff"),
        ("nord", "#eceff4", "#2e3440"),
        ("nord-dark", "#2e3440", "#d8dee9"),
        ("dracula", "#f8f8f2", "#282a36"),
        ("dracula-dark", "#282a36", "#f8f8f2"),
        ("tokyo-night", "#e1e2e7", "#3760bf"),
        ("tokyo-night-dark", "#1a1b26", "#c0caf5"),
        ("catppuccin", "#eff1f5", "#4c4f69"),
        ("catppuccin-dark", "#1e1e2e", "#cdd6f4"),
        ("hornet", "#ffffff", "#000000"),
        ("hornet-dark", "#161a20", "#e6e9ef"),
    ] {
        let vars = theme(name, json!({}));
        assert_eq!(vars["background"], canvas, "{name}");
        assert_eq!(vars["primaryTextColor"], text, "{name}");
        assert_eq!(vars["darkMode"], name.ends_with("-dark"), "{name}");
    }
}

/// `setSiteConfig` feeds the variables `initialize` derived back in as
/// overrides; without user overrides the site reuses them, which needs
/// every built-in theme's variables to reproduce themselves.
#[test]
fn builtin_variables_are_their_own_fixed_point() {
    for (name, ..) in super::THEMES {
        let plain = theme(name, json!({}));
        let again = theme(name, plain.clone());
        assert_eq!(serde_json::to_string(&again).unwrap(), serde_json::to_string(&plain).unwrap(), "{name}");
    }
}

/// The default theme's variables are read from the bundled configuration
/// instead of derived, so both must agree.
#[test]
fn the_bundled_configuration_holds_the_default_variables() {
    let derived = serde_json::to_string(&theme("default", json!({}))).unwrap();
    let bundled = crate::config::default_value("themeVariables").unwrap();
    assert_eq!(serde_json::to_string(bundled).unwrap(), derived);
    let served = crate::theme::variables("default", None).unwrap().unwrap();
    assert_eq!(serde_json::to_string(&served).unwrap(), derived);
}

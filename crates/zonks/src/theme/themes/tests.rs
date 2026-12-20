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
        ("phosphor", "#f4f8f0", "#0a3317"),
        ("phosphor-dark", "#0b100c", "#7dffa0"),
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

/// The native theme families, in [`super::THEMES`] order (`-dark` variants left out).
fn native_families() -> Vec<&'static str> {
    super::names().filter(|name| super::is_native(name) && !name.ends_with("-dark")).collect()
}

/// The text of `doc` between `start` and the next `end`.
fn span<'a>(doc: &'a str, start: &str, end: &str, site: &str) -> &'a str {
    let from = doc.find(start).unwrap_or_else(|| panic!("{site}: no `{start}`")) + start.len();
    let len = doc[from..].find(end).unwrap_or_else(|| panic!("{site}: no `{end}`"));
    &doc[from..from + len]
}

/// The `code` spans of a list (`zonks`, `yeti`, …).
fn code_spans(list: &str) -> Vec<String> {
    list.split('`').skip(1).step_by(2).map(str::to_owned).collect()
}

/// The documents that name every native theme family list all of them, in
/// order, so a new palette cannot be left out of them.
#[test]
fn the_documented_theme_lists_name_every_native_family() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // Whitespace runs read as one space, so line breaks never split a marker.
    let read = |path: &str| {
        let doc = std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        doc.replace("//!", "").split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let families = native_families();
    let words = |name: &str, sep: &str| {
        name.split('-')
            .map(|word| word[..1].to_uppercase() + &word[1..])
            .collect::<Vec<_>>()
            .join(sep)
    };
    let readme = read("README.md");
    let lib = read("crates/zonks/src/lib.rs");
    let cli = read("crates/zonks-cli/README.md");
    let desktop = read("tools/desktop/src/session.rs");
    let playground = read("tools/playground/README.md");
    let expected: Vec<String> = families.iter().map(|name| (*name).to_owned()).collect();
    for (site, list) in [
        ("README.md", span(&readme, "Native themes are", "each with", "README.md")),
        ("lib.rs", span(&lib, "Native themes are", "each with", "lib.rs")),
        (
            "zonks-cli/README.md",
            span(&cli, "Native palettes include", "Append", "zonks-cli/README.md"),
        ),
    ] {
        assert_eq!(code_spans(list), expected, "{site}");
    }
    let pascal: Vec<String> = families.iter().map(|name| words(name, "")).collect();
    assert_eq!(
        code_spans(span(&desktop, "Palette family name (", ")", "session.rs")),
        pascal,
        "session.rs"
    );
    let listed: Vec<String> = span(&playground, "dark version of ", ". Each native", "playground/README.md")
        .split(", ")
        .map(|name| name.trim_start_matches("or ").to_owned())
        .collect();
    let labels: Vec<String> = families.iter().map(|name| words(name, " ")).collect();
    assert_eq!(listed, labels, "playground/README.md");
}

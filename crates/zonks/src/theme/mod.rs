//! Theme engine: Mermaid's themes (`themes`) computing the theme variables
//! with the khroma colour functions (`zonks-css`), and the stylesheet.
pub(crate) mod classes;
pub(crate) use zonks_css::khroma;

use serde_json::Value;
use std::sync::OnceLock;

pub(crate) mod stylesheet;
mod themes;
pub(crate) mod vars;

/// Mermaid 13's names for the themes Mermaid 12 called `default` and `dark`
/// (D909). zonks keeps 12's `default` and `dark`; the new names are aliases.
const ALIASES: [(&str, &str); 2] = [("classic", "default"), ("classic-dark", "dark")];

/// The built-in theme an alias names, or `name` itself.
pub(crate) fn canonical_name(name: &str) -> &str {
    ALIASES.iter().find(|(alias, _)| *alias == name).map_or(name, |(_, theme)| theme)
}

/// Rewrites theme aliases (`classic`, `classic-dark`) in a configuration's
/// `theme` and its diagram sections' `theme` to the built-in names.
pub(crate) fn canonicalize(config: &mut Value) {
    let Value::Object(object) = config else {
        return;
    };
    let rename = |value: &mut Value| {
        if let Value::String(name) = value
            && canonical_name(name) != name
        {
            *name = canonical_name(name).to_owned();
        }
    };
    if let Some(theme) = object.get_mut("theme") {
        rename(theme);
    }
    for section in object.values_mut() {
        if let Some(theme) = section.as_object_mut().and_then(|s| s.get_mut("theme")) {
            rename(theme);
        }
    }
}

/// The built-in theme names, in registry order.
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    themes::names()
}

pub(crate) fn is_builtin(name: &str) -> bool {
    themes::index(name).is_some()
}

/// Whether the built-in theme `name` is one of zonks' own.
pub(crate) fn is_native(name: &str) -> bool {
    themes::is_native(name)
}

/// The native themes supply a canvas color and family-specific paint defaults.
pub(crate) fn native_variables(config: &Value) -> Option<&Value> {
    themes::is_native(config.get("theme")?.as_str()?).then(|| &config["themeVariables"])
}

/// Whether `overrides` sets any theme variable (otherwise a built-in
/// theme's variables are the process-wide constant ones).
pub(crate) fn has_overrides(overrides: Option<&Value>) -> bool {
    themes::has_entries(overrides)
}

/// `theme[name].getThemeVariables(overrides)` as JSON; `None` for an unknown
/// theme name. A built-in theme's variables without overrides are computed
/// once per process (they derive only from the bundled themes), the default
/// theme's not at all.
pub(crate) fn variables(name: &str, overrides: Option<&Value>) -> Option<Result<Value, String>> {
    static BUILT_IN: [OnceLock<Result<Value, String>>; themes::COUNT] = [const { OnceLock::new() }; themes::COUNT];
    let compute = |overrides| themes::variables(name, overrides).map(|r| r.map(vars::ThemeVars::into_json));
    if themes::has_entries(overrides) {
        return compute(overrides);
    }
    let slot = &BUILT_IN[themes::index(name)?];
    let init = || match crate::config::default_value("themeVariables") {
        // The bundled configuration already holds the default theme's
        // variables (`the_bundled_configuration_holds_the_default_variables`).
        Some(bundled) if name == "default" => Ok(bundled.clone()),
        _ => compute(None).expect("a built-in theme"),
    };
    Some(slot.get_or_init(init).clone())
}

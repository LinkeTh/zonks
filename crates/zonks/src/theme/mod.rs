//! Theme engine: Mermaid's themes (`themes`) computing the theme variables
//! with the khroma colour functions (`zonks-css`), and the stylesheet.
pub(crate) mod classes;
pub(crate) use zonks_css::khroma;

use serde_json::Value;
use std::sync::OnceLock;

pub(crate) mod stylesheet;
mod themes;
pub(crate) mod vars;

/// The built-in theme names, in registry order.
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    themes::names()
}

pub(crate) fn is_builtin(name: &str) -> bool {
    themes::index(name).is_some()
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

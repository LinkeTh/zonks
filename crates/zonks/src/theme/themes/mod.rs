//! Mermaid's themes (`themes/theme-*.js`): each computes its variables in a
//! constructor (the theme's own values) and `update_colors` (the derived
//! values, keeping the ones a user override already set).
use super::vars::{Key, Res, ThemeVars, b, s, strict_eq};
use crate::theme::vars::key as K;
use serde_json::Value;

mod base;
mod dark;
mod default;
mod forest;
mod native;
mod neo;
mod neo_dark;
mod neutral;
mod redux;
mod redux_color;
mod redux_dark;
mod redux_dark_color;

type Step = fn(&mut ThemeVars) -> Res<()>;

enum Preset {
    Native(&'static native::Palette),
    Mermaid(Step, Step),
}

use Preset::{Mermaid, Native};

const THEMES: &[(&str, Preset)] = &[
    ("zonks", Native(&native::ZONKS)),
    ("zonks-dark", Native(&native::ZONKS_DARK)),
    ("yeti", Native(&native::YETI)),
    ("yeti-dark", Native(&native::YETI_DARK)),
    ("nord", Native(&native::NORD)),
    ("nord-dark", Native(&native::NORD_DARK)),
    ("dracula", Native(&native::DRACULA)),
    ("dracula-dark", Native(&native::DRACULA_DARK)),
    ("tokyo-night", Native(&native::TOKYO_NIGHT)),
    ("tokyo-night-dark", Native(&native::TOKYO_NIGHT_DARK)),
    ("catppuccin", Native(&native::CATPPUCCIN)),
    ("catppuccin-dark", Native(&native::CATPPUCCIN_DARK)),
    ("hornet", Native(&native::HORNET)),
    ("hornet-dark", Native(&native::HORNET_DARK)),
    ("phosphor", Native(&native::PHOSPHOR)),
    ("phosphor-dark", Native(&native::PHOSPHOR_DARK)),
    ("base", Mermaid(base::constructor, base::update_colors)),
    ("dark", Mermaid(dark::constructor, dark::update_colors)),
    ("default", Mermaid(default::constructor, default::update_colors)),
    ("forest", Mermaid(forest::constructor, forest::update_colors)),
    ("neutral", Mermaid(neutral::constructor, neutral::update_colors)),
    ("neo", Mermaid(neo::constructor, neo::update_colors)),
    ("neo-dark", Mermaid(neo_dark::constructor, neo_dark::update_colors)),
    ("redux", Mermaid(redux::constructor, redux::update_colors)),
    ("redux-dark", Mermaid(redux_dark::constructor, redux_dark::update_colors)),
    ("redux-color", Mermaid(redux_color::constructor, redux_color::update_colors)),
    (
        "redux-dark-color",
        Mermaid(redux_dark_color::constructor, redux_dark_color::update_colors),
    ),
];

/// The number of built-in themes.
pub(super) const COUNT: usize = THEMES.len();

/// The built-in theme names, in [`THEMES`] order.
pub(super) fn names() -> impl Iterator<Item = &'static str> {
    THEMES.iter().map(|(name, _)| *name)
}

/// The position of a built-in theme in [`THEMES`]; `None` for an unknown name.
pub(super) fn index(name: &str) -> Option<usize> {
    THEMES.iter().position(|(theme, ..)| *theme == name)
}

pub(super) fn is_native(name: &str) -> bool {
    index(name).is_some_and(|i| matches!(THEMES[i].1, Native(_)))
}

/// `theme[name].getThemeVariables(overrides)`; `None` for an unknown theme.
pub(crate) fn variables(name: &str, overrides: Option<&Value>) -> Option<Res<ThemeVars>> {
    let mut theme = ThemeVars::default();
    let (initialized, update): (_, Step) = match THEMES[index(name)?].1 {
        Native(palette) => (native::initialize(&mut theme, palette, name.ends_with("-dark")), native::update_colors),
        Mermaid(constructor, update) => (constructor(&mut theme), update),
    };
    Some(initialized.and_then(|()| calculate(&mut theme, name, overrides, update)).map(|()| theme))
}

/// Whether `overrides` sets any variable: `calculate` treats `undefined`,
/// `null`, non-objects and empty objects or arrays alike.
pub(super) fn has_entries(overrides: Option<&Value>) -> bool {
    match overrides {
        Some(Value::Object(map)) => !map.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        _ => false,
    }
}

/// `Theme.calculate(overrides)`: the overrides set first (base colours), the
/// derived colours computed, then the overrides applied again (derived values),
/// object-valued variables merged key by key (`applyOverride`).
fn calculate(theme: &mut ThemeVars, name: &str, overrides: Option<&Value>, update: Step) -> Res<()> {
    if name == "default" {
        // Placeholders of the constructor: unset before calculating.
        for key in theme.keys() {
            if strict_eq(&theme.get(key.clone()), &s("calculated")) {
                theme.set(key, None);
            }
        }
    }
    // `typeof overrides !== 'object'`; `null` and arrays are objects (an
    // array's keys are its indices).
    let entries: Vec<(String, Value)> = match overrides {
        Some(Value::Object(map)) => map.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Some(Value::Array(items)) => items.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        Some(Value::Null) => vec![],
        _ => return update(theme),
    };
    for (key, value) in &entries {
        theme.set(Key::name(key), Some(value.clone()));
    }
    update(theme)?;
    for (key, value) in &entries {
        let merged = match (theme.get(Key::name(key)), value) {
            (Some(Value::Object(mut generated)), Value::Object(user)) => {
                generated.extend(user.iter().map(|(k, v)| (k.clone(), v.clone())));
                Value::Object(generated)
            }
            _ => value.clone(),
        };
        theme.set(Key::name(key), Some(merged));
    }
    // `base`: an explicit `nodeBorder` turns the default gradient off unless
    // `useGradient` is set too.
    if name == "base"
        && let Some(Value::Object(map)) = overrides
        && map.contains_key("nodeBorder")
        && !map.contains_key("useGradient")
    {
        theme.set(K::USE_GRADIENT, b(false));
    }
    Ok(())
}

#[cfg(test)]
mod tests;

//! `diagrams/common/colorThemeGate.ts`: the per-item colour palette of the
//! colour themes (`redux-color`, `redux-dark-color`).
use crate::theme::stylesheet::sheet::check_substitution;
use crate::theme::vars::{Res, V, to_string};
use serde_json::Value;

/// The palette's entries, when it is a non-empty array.
fn entries(value: &V) -> Option<&[Value]> {
    match value {
        Some(Value::Array(items)) if !items.is_empty() => Some(items),
        _ => None,
    }
}

/// The palette's colours, when it is a non-empty array; each must be a
/// single property value, as they are written into rules.
pub(super) fn palette(value: &V) -> Res<Option<Vec<String>>> {
    let Some(items) = entries(value) else {
        return Ok(None);
    };
    let colors = items
        .iter()
        .map(|v| {
            let color = to_string(&Some(v.clone()));
            check_substitution(&color, false, false)?;
            Ok(color)
        })
        .collect::<Res<_>>()?;
    Ok(Some(colors))
}

/// `isColorTheme(theme, palette)`.
pub(super) fn is_color_theme(theme: &V, palette_value: &V) -> bool {
    matches!(theme, Some(Value::String(t)) if t == "redux-color" || t == "redux-dark-color") && entries(palette_value).is_some()
}

/// `safeLook(look)`: a bare word, else `classic`.
pub(super) fn safe_look(look: &V) -> String {
    let text = match look {
        Some(Value::String(_) | Value::Number(_)) => to_string(look),
        _ => String::new(),
    };
    let word = !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if word { text } else { "classic".into() }
}

/// `colorSlotCount(themeColorLimit, palette)`.
pub(super) fn color_slot_count(limit: &V, palette_value: &V) -> usize {
    if let Some(colors) = entries(palette_value) {
        return colors.len();
    }
    match limit {
        Some(Value::Number(n)) => match n.as_f64() {
            Some(n) if n.fract() == 0.0 && n > 0.0 && n <= 64.0 => n as usize,
            _ => 12,
        },
        _ => 12,
    }
}

//! The railroad style option checks (`diagrams/railroad/styles.ts`), shared
//! by the renderer and its paint (`paint.rs`).
use serde_json::Value;

/// A number or `parseFloat` of a string; NaN otherwise.
fn parsed(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => crate::parse::parse_float(text).unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// `sanitizeNumberValue`: a finite non-negative number, else `fallback`.
pub(crate) fn number(value: Option<&Value>, fallback: f64) -> f64 {
    let n = parsed(value);
    if n.is_finite() && n >= 0.0 { n } else { fallback }
}

/// `parseThemeFontSize`: a finite positive number.
pub(crate) fn theme_font_size(value: Option<&Value>) -> Option<f64> {
    let n = parsed(value);
    (n.is_finite() && n > 0.0).then_some(n)
}

/// `sanitizeFontFamilyValue`: word characters, spaces, quotes, commas, dots
/// and hyphens; else `fallback`.
pub(crate) fn font_family(value: Option<&Value>, fallback: &str) -> String {
    match value.and_then(Value::as_str).map(zonks_num::string::trim) {
        Some(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || " _\"',.-".contains(c)) => s.to_owned(),
        _ => fallback.to_owned(),
    }
}

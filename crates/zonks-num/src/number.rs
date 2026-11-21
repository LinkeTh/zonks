//! Number spelling for SVG attributes, CSS and labels:
//!
//! - [`to_string_finite`]: the shortest decimal that reads back as the same
//!   `f64` (żmij); plain for magnitudes in `[1e-5, 1e16)`, otherwise Rust's
//!   exponent form (`1.5e-7`, `1e16`). Zero (either sign) is `0`.
//! - [`to_string`]: the same, with `NaN`, `Infinity` and `-Infinity`.
//! - [`to_fixed`]: exactly `digits` fraction digits, the exact binary value
//!   rounded half to even; no negative zero (`-0.001` at two digits is `0.00`).
use anyhow::{Result, ensure};

/// [`to_string_finite`], including NaN (`NaN`) and the infinities
/// (`Infinity`, `-Infinity`).
pub fn to_string(value: f64) -> String {
    if value.is_nan() {
        "NaN".into()
    } else if value.is_infinite() {
        if value > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else {
        to_string_finite(value)
    }
}

/// The shortest round-trip spelling of a finite number (module docs).
pub fn to_string_finite(value: f64) -> String {
    let mut out = String::new();
    push_finite(&mut out, value);
    out
}

/// [`to_string_finite`] appended to `out` (no allocation of its own).
pub fn push_finite(out: &mut String, value: f64) {
    use std::fmt::Write;
    assert!(value.is_finite(), "finite SVG coordinate required");
    if value == 0.0 {
        out.push('0');
    } else if (1e-5..1e16).contains(&value.abs()) {
        // Żmij writes these plain (decimal exponents -5 to 15; an integer
        // with `.0`).
        let mut buffer = zmij::Buffer::new();
        let text = buffer.format_finite(value);
        out.push_str(text.strip_suffix(".0").unwrap_or(text));
    } else {
        write!(out, "{value:e}").expect("writing to a String");
    }
}

/// `value` with exactly `digits` fraction digits (module docs).
pub fn to_fixed(value: f64, digits: usize) -> Result<String> {
    ensure!(value.is_finite(), "non-finite numbers are not implemented");
    let text = format!("{value:.digits$}");
    Ok(match text.strip_prefix('-') {
        Some(magnitude) if magnitude.bytes().all(|b| b == b'0' || b == b'.') => magnitude.into(),
        _ => text,
    })
}

#[cfg(test)]
mod tests;

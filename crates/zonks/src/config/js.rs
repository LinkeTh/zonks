//! JavaScript's reading of JSON configuration values: truthiness,
//! `String(value)`, `Number(value)` and `parseFontSize`. `undefined` is
//! `None` where a function takes an `Option`; the merges are in
//! `config::merge`.
use serde_json::Value;

/// JavaScript truthiness of a JSON value (`null`, `false`, `0` and `""` are
/// falsy; arrays and objects truthy).
pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(number_truthy),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// [`truthy`] of a possibly `undefined` (`None`) value.
pub(crate) fn truthy_opt(value: Option<&Value>) -> bool {
    value.is_some_and(truthy)
}

/// JavaScript truthiness of a number (`0`, `-0` and `NaN` are falsy).
pub(crate) fn number_truthy(n: f64) -> bool {
    n != 0.0 && !n.is_nan()
}

/// `String(value)`: numbers as `zonks_num::number::to_string` spells
/// them (JavaScript's spelling except Rust's exponent form, `1e21` for
/// `1e+21`), arrays joined with `,` (`null` elements empty), objects
/// `[object Object]`.
pub(crate) fn string(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => zonks_num::number::to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|v| match v {
                Value::Null => String::new(),
                v => string(v),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// The attribute text d3's `selection.attr(name, value)` writes:
/// `null` and `undefined` (`None`) remove the attribute, any other value
/// is `String(value)` (`[null]` is empty, `["#f00","#0f0"]` is
/// `#f00,#0f0`, an object `[object Object]`).
pub(crate) fn attr_value(value: Option<&Value>) -> Option<String> {
    value.filter(|v| !v.is_null()).map(string)
}

/// `String(value)` of a possibly `undefined` (`None`) value.
pub(crate) fn string_opt(value: Option<&Value>) -> String {
    value.map_or_else(|| "undefined".into(), string)
}

/// `Number(value)`: strings as [`number_text`] reads them; `[x]` reads as
/// `String(x)`; other arrays and objects are NaN.
pub(crate) fn number(value: &Value) -> f64 {
    number_trimming(value, zonks_num::string::trim)
}

/// `Number(text)`: JavaScript's white space trimmed, empty is `0`, then a
/// decimal, `Infinity` or an unsigned `0x`/`0o`/`0b` integer (`Infinity`
/// past `u64`); anything else is NaN.
pub(crate) fn number_text(text: &str) -> f64 {
    text_number(zonks_num::string::trim(text))
}

fn text_number(t: &str) -> f64 {
    if t.is_empty() {
        return 0.0;
    }
    let radix = match t.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0o" | "0O") => 8,
        Some("0b" | "0B") => 2,
        _ => 0,
    };
    if radix != 0 {
        let digits = &t[2..];
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return f64::NAN;
        }
        return u64::from_str_radix(digits, radix).map_or(f64::INFINITY, |v| v as f64);
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    // Rust also reads `inf` and `NaN`, which `Number` does not.
    let decimal = t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'));
    if decimal { t.parse().unwrap_or(f64::NAN) } else { f64::NAN }
}

/// [`number`] trimming Rust's `str::trim` white space (Unicode `White_Space`:
/// U+0085 is trimmed, U+FEFF is not), as the theme variables read numbers.
pub(crate) fn number_unicode_trim(value: &Value) -> f64 {
    number_trimming(value, str::trim)
}

fn number_trimming(value: &Value, trim: fn(&str) -> &str) -> f64 {
    let text = |s: &str| text_number(trim(s));
    match value {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => text(s),
        Value::Array(items) => match items.as_slice() {
            [] => 0.0,
            [one] => text(&string(one)),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

/// `utils.parseFontSize(value)[0]`: a number as given, a string by
/// `parseInt` (leading white space, a sign and the digits; `"2.5px"` is 2),
/// `None` for anything else or no digits.
pub(crate) fn parse_font_size(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim_start_matches(zonks_num::string::is_whitespace);
            let (sign, rest) = match t.strip_prefix('-') {
                Some(r) => (-1.0, r),
                None => (1.0, t.strip_prefix('+').unwrap_or(t)),
            };
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if digits.is_empty() {
                return None;
            }
            digits.parse::<f64>().ok().map(|v| sign * v)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;

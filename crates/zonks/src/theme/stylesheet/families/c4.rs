//! `diagrams/c4/styles.js`: shared C4 rules and each element type's font
//! rule from the `c4` configuration (`personFontFamily` and friends). Font
//! values are checked against their property's grammar, as upstream builds
//! them through the CSSOM; values outside it fail explicitly.
use super::{Options, Res, Sheet};
use crate::theme::vars::{to_string, truthy};
use serde_json::Value;

/// `C4_ELEMENT_TYPES` (`c4ShapeAdapter.ts`): each type and its external twin.
const ELEMENT_TYPES: [&str; 10] = [
    "person",
    "system",
    "system_db",
    "system_queue",
    "container",
    "container_db",
    "container_queue",
    "component",
    "component_db",
    "component_queue",
];

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    s.template(".person{stroke:${personBorder};fill:${personBkg};}", o, &[])?;
    if crate::theme::native_variables(o.config).is_some() {
        s.template("marker path{fill:${arrowheadColor};stroke:${lineColor};}", o, &[])?;
    }
    let c4 = o.config.get("c4").cloned().unwrap_or(Value::Null);
    for kind in ELEMENT_TYPES.iter().flat_map(|t| [t.to_string(), format!("external_{t}")]) {
        let get = |suffix: &str| c4.get(format!("{kind}{suffix}")).cloned();
        let mut body = String::new();
        if let Some(family) = get("FontFamily").filter(|v| truthy(&Some(v.clone()))) {
            body.push_str(&declaration("font-family", &to_string(&Some(family)))?);
        }
        if let Some(size) = get("FontSize").filter(|v| truthy(&Some(v.clone()))) {
            let size = match size {
                Value::Number(_) => format!("{}px", to_string(&Some(size))),
                size => to_string(&Some(size)),
            };
            body.push_str(&declaration("font-size", &size)?);
        }
        if let Some(weight) = get("FontWeight").filter(|v| truthy(&Some(v.clone()))) {
            body.push_str(&declaration("font-weight", &to_string(&Some(weight)))?);
        }
        s.rule(&format!(".c4-shape.c4-{kind} .label"), &body)?;
    }
    s.template(
        r#"
.c4-shape .label,.c4-shape .label text{color:inherit;fill:currentColor;}
.c4-shape .label .c4-name{font-weight:bold;}
.c4-shape .label .c4-type{font-size:0.75em;}
.c4-shape .label .c4-descr{font-size:0.82em;}
.c4-shape .basic,.c4-shape rect,.c4-shape path,.c4-shape circle,.c4-shape ellipse,.c4-shape line{stroke-width:2px;}
"#,
        o,
        &[],
    )
}

/// `property:value;` for a value of the property's grammar.
fn declaration(property: &str, value: &str) -> Res<String> {
    let value = value.trim();
    let valid = match property {
        "font-family" => font_family(value),
        "font-size" => font_size(value),
        _ => font_weight(value),
    };
    if !valid {
        return Err(format!("unsupported CSS value {property}: {value:?}"));
    }
    Ok(format!("{property}:{value};"))
}

/// An ASCII identifier (`--x`, `-x`, `x`).
fn ident(word: &str) -> bool {
    let start = |c: char| c.is_ascii_alphabetic() || c == '_';
    let mut chars = word.chars();
    let valid_start = match chars.next() {
        Some('-') => matches!(chars.next(), Some(c) if start(c) || c == '-'),
        Some(c) => start(c),
        None => false,
    };
    valid_start && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

const CSS_WIDE: [&str; 6] = ["inherit", "initial", "unset", "revert", "revert-layer", "default"];

/// A `font-family` list of quoted names (printable ASCII, no escapes) and
/// identifier sequences, without CSS-wide keywords.
fn font_family(value: &str) -> bool {
    value.split(',').all(|family| {
        let family = family.trim();
        if let Some(quote) = family.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let Some(name) = family[1..].strip_suffix(quote) else {
                return false;
            };
            !name.is_empty() && name.chars().all(|c| (' '..='~').contains(&c) && !"\\\"'".contains(c))
        } else {
            let words: Vec<&str> = family.split_whitespace().collect();
            !words.is_empty() && words.iter().all(|w| ident(w)) && !CSS_WIDE.contains(&words[0].to_ascii_lowercase().as_str())
        }
    })
}

/// A non-negative number with at most one `.`.
fn plain_number(text: &str) -> Option<f64> {
    let valid = !text.is_empty() && text.chars().all(|c| c.is_ascii_digit() || c == '.') && text.matches('.').count() <= 1 && !text.ends_with('.');
    valid.then(|| text.parse::<f64>().ok()).flatten().filter(|n| n.is_finite())
}

/// A `font-size` keyword or a length in px, em, rem, % or pt.
fn font_size(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    const KEYWORDS: [&str; 10] = [
        "xx-small",
        "x-small",
        "small",
        "medium",
        "large",
        "x-large",
        "xx-large",
        "xxx-large",
        "smaller",
        "larger",
    ];
    if KEYWORDS.contains(&lower.as_str()) {
        return true;
    }
    let Some(unit_at) = lower.find(|c: char| !(c.is_ascii_digit() || c == '.')) else {
        return false;
    };
    let (n, unit) = lower.split_at(unit_at);
    plain_number(n).is_some() && ["px", "em", "rem", "%", "pt"].contains(&unit)
}

/// A `font-weight` keyword or a number from 1 to 1000.
fn font_weight(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    ["normal", "bold", "bolder", "lighter"].contains(&lower.as_str()) || plain_number(&lower).is_some_and(|n| (1.0..=1000.0).contains(&n))
}

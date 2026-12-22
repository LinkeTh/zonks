//! The values of `diagrams/c4/styles.js`: shared C4 rules and each element
//! type's font rule from the `c4` configuration (`personFontFamily` and
//! friends), which the C4 painter writes (`diagrams::c4::render::paint`).
//! Font values are checked against their property's grammar, as upstream
//! builds them through the CSSOM; values outside it fail explicitly.
use crate::output::paint::Paint;
use crate::theme::stylesheet::{Options, Shared};
use crate::theme::vars::key as K;
use crate::theme::vars::{Key, Res, to_string, truthy};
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

/// The C4 theme values for one render.
#[derive(Debug)]
pub(crate) struct Theme {
    pub(crate) shared: Shared,
    /// `.person{stroke:${personBorder};fill:${personBkg}}`.
    pub(crate) person: Paint,
    /// `marker path{fill:${arrowheadColor};stroke:${lineColor}}` (native
    /// themes).
    pub(crate) marker_path: Option<Paint>,
    /// `.c4-shape.c4-${type} .label{font-family;font-size;font-weight}`
    /// by element type (`external_` twins included).
    pub(crate) label_fonts: Vec<(String, Paint)>,
}

/// The C4 values for the options `o` (the stylesheet's checks included).
pub(crate) fn theme(o: &Options) -> Res<Theme> {
    let shared = Shared::of(o)?;
    let person = Paint::checked::<&str>(&[
        ("stroke", &o.value(Key::name("personBorder"))?),
        ("fill", &o.value(Key::name("personBkg"))?),
    ]);
    let marker_path = match crate::theme::native_variables(o.config) {
        Some(_) => Some(Paint::checked::<&str>(&[
            ("fill", &o.value(Key::name("arrowheadColor"))?),
            ("stroke", &o.value(K::LINE_COLOR)?),
        ])),
        None => None,
    };
    let c4 = o.config.get("c4").cloned().unwrap_or(Value::Null);
    let mut label_fonts = vec![];
    for kind in ELEMENT_TYPES.iter().flat_map(|t| [t.to_string(), format!("external_{t}")]) {
        let get = |suffix: &str| c4.get(format!("{kind}{suffix}")).cloned();
        let mut declarations: Vec<(&str, String)> = vec![];
        if let Some(family) = get("FontFamily").filter(|v| truthy(&Some(v.clone()))) {
            declarations.push(("font-family", declaration("font-family", &to_string(&Some(family)))?));
        }
        if let Some(size) = get("FontSize").filter(|v| truthy(&Some(v.clone()))) {
            let size = match size {
                Value::Number(_) => format!("{}px", to_string(&Some(size))),
                size => to_string(&Some(size)),
            };
            declarations.push(("font-size", declaration("font-size", &size)?));
        }
        if let Some(weight) = get("FontWeight").filter(|v| truthy(&Some(v.clone()))) {
            declarations.push(("font-weight", declaration("font-weight", &to_string(&Some(weight)))?));
        }
        let pairs: Vec<(&str, &str)> = declarations.iter().map(|(n, v)| (*n, v.as_str())).collect();
        label_fonts.push((kind, Paint::checked::<&str>(&pairs)));
    }
    Ok(Theme {
        shared,
        person,
        marker_path,
        label_fonts,
    })
}

/// The value of a declaration of `property`, when it is of the property's
/// grammar (minified as the stylesheet writes it).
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
    Ok(crate::theme::stylesheet::sheet::minify(value))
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

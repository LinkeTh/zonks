//! The user's rules (`createCssStyles`): the `:root` font custom
//! properties and the class definitions (`themeCSS` is gone, as in
//! Mermaid 13). Bounded: only rules that
//! cannot change label metrics, fetch resources or escape the SVG are
//! accepted; anything else fails explicitly.
#[cfg(test)]
use crate::theme::classes::class_rules;
use crate::theme::classes::{ClassDef, check_names};
use crate::theme::vars::to_string;
use serde_json::Value;

/// A rule: selector list and declarations.
#[cfg(test)]
pub(crate) type Rule = (String, String);

/// A custom property value kept as written: identifiers, numbers, commas and
/// quoted strings (no escapes, brackets or other delimiters).
fn custom_property_value(text: &str) -> bool {
    // A lone CSS-wide keyword is that keyword, not a value.
    let lower = text.to_ascii_lowercase();
    if ["inherit", "initial", "unset", "revert", "revert-layer"].contains(&lower.as_str()) {
        return false;
    }
    let mut chars = text.chars();
    let mut any = false;
    while let Some(c) = chars.next() {
        match c {
            '"' | '\'' => {
                let quote = c;
                loop {
                    match chars.next() {
                        Some(c) if c == quote => break,
                        // Printable ASCII only: no escapes or string-ending characters.
                        Some(c) if (' '..='~').contains(&c) && c != '\\' => {}
                        _ => return false,
                    }
                }
            }
            c if c.is_ascii_alphanumeric() || " ,._#%+-".contains(c) => {}
            _ => return false,
        }
        any = true;
    }
    any
}

/// Fails where [`rules`] does.
pub(crate) fn check(config: &Value, classes: &[ClassDef]) -> Result<(), String> {
    font_properties(config)?;
    check_names(classes)
}

/// `createCssStyles(config, classDefs)`: the `:root` font custom
/// properties and the class definition rules.
#[cfg(test)]
pub(crate) fn rules(config: &Value, classes: &[ClassDef]) -> Result<Vec<Rule>, String> {
    // `themeCSS` is gone (Mermaid 13): the render warns and leaves it out
    // (`engine::dispatch`).
    let mut rules: Vec<Rule> = font_properties(config)?
        .into_iter()
        .map(|(property, text)| (":root".into(), format!("{property}:{text};")))
        .collect();
    rules.extend(class_rules(classes)?);
    Ok(rules)
}

/// The font custom properties and their values.
fn font_properties(config: &Value) -> Result<Vec<(&'static str, String)>, String> {
    let mut properties = vec![];
    for (key, property) in [("fontFamily", "--mermaid-font-family"), ("altFontFamily", "--mermaid-alt-font-family")] {
        let Some(value) = config.get(key).filter(|v| !v.is_null()) else {
            continue;
        };
        // `:root { --p: VALUE}`: a custom property value ends at the first
        // `;`; only a trailing one (Mermaid's default) is supported.
        let text = to_string(&Some(value.clone()));
        let text = text.trim_ascii();
        let text = text.strip_suffix(';').map_or(text, str::trim_ascii_end);
        if !custom_property_value(text) {
            return Err(format!("unsupported {key} value {text:?}"));
        }
        properties.push((property, text.to_owned()));
    }
    Ok(properties)
}

#[cfg(test)]
mod tests;

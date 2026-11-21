//! The user's rules (`createCssStyles`): `themeCSS`, the `:root` font
//! custom properties and the class definitions. Bounded: only rules that
//! cannot change label metrics, fetch resources or escape the SVG are
//! accepted; anything else fails explicitly.
use crate::theme::classes::{ClassDef, class_rules};
use crate::theme::vars::to_string;
use serde_json::Value;

/// A rule: selector list and declarations.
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

/// `themeCSS`: paint rules on a few selectors (flowchart node shapes,
/// sequence loop texts and label boxes), declarations kept as written.
fn theme_css(input: &str) -> Result<Vec<Rule>, String> {
    if input.len() > 16384 {
        return Err("themeCSS exceeds supported length".into());
    }
    // Mermaid's `sanitizeCss` replacement for unbalanced CSS: one rule with
    // an empty prelude, which the browser drops.
    if input.trim_ascii() == "{ /* ERROR: Unbalanced CSS */ }" {
        return Ok(vec![]);
    }
    // Comments, strings and escapes would need CSS tokenization.
    if input.contains("/*") || input.contains(['"', '\'', '\\']) {
        return Err("themeCSS with comments, strings or escapes is not implemented".into());
    }
    let mut rest = input.trim_ascii();
    let mut rules = vec![];
    while !rest.is_empty() {
        let (selector, after) = rest.split_once('{').ok_or("invalid themeCSS rule")?;
        let (declarations, next) = after.split_once('}').ok_or("unterminated themeCSS rule")?;
        let selector = selector.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        // A stray `}` before a rule is part of its prelude: an invalid
        // selector, so the browser drops the rule (`'} * { background: red }'`).
        if (selector.is_empty() || selector.contains('}')) && !declarations.contains(['{', '}']) {
            rest = next.trim_ascii();
            continue;
        }
        if ![".node rect", ".node polygon", ".loopText", ".labelBox"].contains(&selector.as_str()) {
            return Err(format!("unsupported themeCSS selector {selector}"));
        }
        let mut body = String::new();
        for declaration in declarations.split(';').filter(|s| !s.trim_ascii().is_empty()) {
            let (property, value) = declaration.split_once(':').ok_or("invalid themeCSS declaration")?;
            let (property, value) = (property.trim_ascii(), value.trim_ascii());
            let (value, important) = match value.strip_suffix("important") {
                Some(v) if v.trim_ascii_end().ends_with('!') => (v.trim_ascii_end().trim_end_matches('!').trim_ascii_end(), "!important"),
                _ => (value, ""),
            };
            if value.contains('!') {
                return Err("unsupported themeCSS priority".into());
            }
            if !["fill", "stroke"].contains(&property) {
                return Err(format!("unsupported themeCSS property {property}"));
            }
            let named = ["white", "black", "red", "blue", "green", "none", "transparent"];
            let hex = value
                .strip_prefix('#')
                .is_some_and(|h| [3, 6].contains(&h.len()) && h.bytes().all(|c| c.is_ascii_hexdigit()));
            if !named.contains(&value) && !hex {
                return Err("unsupported themeCSS paint value".into());
            }
            body.push_str(&format!("{property}:{value}{important};"));
        }
        rules.push((selector, body));
        rest = next.trim_ascii();
    }
    Ok(rules)
}

/// `createCssStyles(config, classDefs)`: `themeCSS`, the `:root` font
/// custom properties and the class definition rules.
pub(crate) fn rules(config: &Value, classes: &[ClassDef]) -> Result<Vec<Rule>, String> {
    let theme = match config.get("themeCSS") {
        None | Some(Value::Null) => vec![],
        Some(Value::String(css)) => theme_css(css)?,
        Some(_) => return Err("themeCSS must be a string".into()),
    };
    let mut rules = theme;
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
        rules.push((":root".into(), format!("{property}:{text};")));
    }
    rules.extend(class_rules(classes)?);
    Ok(rules)
}

#[cfg(test)]
mod tests;

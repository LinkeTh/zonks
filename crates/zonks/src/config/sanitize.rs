//! Ports of `config.ts` `sanitize` and `utils/sanitizeDirective.ts`.
use serde_json::{Map, Value};

/// `sanitize(options)`: removes secure keys, `__` keys and markup-bearing
/// strings at every level. `secure` is the site configuration's list.
pub(crate) fn sanitize(options: &mut Value, secure: &[String]) {
    match options {
        Value::Object(object) => {
            object.remove("secure");
            for key in secure {
                object.remove(key);
            }
            object.retain(|key, _| !key.starts_with("__"));
            object.retain(|_, value| !is_markup(value));
            for value in object.values_mut() {
                sanitize(value, secure);
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                if is_markup(item) {
                    // `delete array[index]` leaves a hole, serialized as null.
                    *item = Value::Null;
                } else {
                    sanitize(item, secure);
                }
            }
        }
        _ => {}
    }
}

fn is_markup(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|s| s.contains('<') || s.contains('>') || s.contains("url(data:"))
}

fn dictionary_pattern(key: &str) -> Option<fn(&str) -> bool> {
    match key {
        // /^#[\da-f]{3,8}$|^rgb\([\d\s%,.]+\)$|^hsl\([\d\s%,.]+\)$|^[a-z]+$/i
        "nodeColors" => Some(|value| {
            let lower = value.to_ascii_lowercase();
            let numeric = |inner: &str| !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit() || c.is_whitespace() || "%,.".contains(c));
            (lower.starts_with('#') && (4..=9).contains(&lower.len()) && lower[1..].bytes().all(|b| b.is_ascii_hexdigit()))
                || lower.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')).is_some_and(numeric)
                || lower.strip_prefix("hsl(").and_then(|r| r.strip_suffix(')')).is_some_and(numeric)
                || (!lower.is_empty() && lower.bytes().all(|b| b.is_ascii_lowercase()))
        }),
        // /^[\w-]+(?::[\w-]+)?$/
        "filenameIcons" | "extensionIcons" => Some(|value| {
            let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            match value.split_once(':') {
                Some((a, b)) => word(a) && word(b),
                None => word(value),
            }
        }),
        _ => None,
    }
}

fn forbidden_key(key: &str) -> bool {
    key.starts_with("__") || key.contains("proto") || key.contains("constr")
}

/// Whether diagram text may hold `c` in a theme variable
/// (`/^[\d "#%(),.;A-Za-z]+$/`).
pub(super) fn theme_variable_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || " \"#%(),.;".contains(c)
}

/// `sanitizeDirective(args)`; `config_keys` is `defaultConfig.ts` `configKeys`.
pub(crate) fn sanitize_directive(args: &mut Value, config_keys: &dyn Fn(&str) -> bool) {
    match args {
        Value::Array(items) => {
            for item in items {
                sanitize_directive(item, config_keys);
            }
        }
        Value::Object(object) => {
            let keys: Vec<String> = object.keys().cloned().collect();
            for key in keys {
                let value = &object[&key];
                if forbidden_key(&key) || !config_keys(&key) || value.is_null() {
                    object.remove(&key);
                    continue;
                }
                if value.is_object() || value.is_array() {
                    let value = object.get_mut(&key).unwrap();
                    match (dictionary_pattern(&key), value) {
                        (Some(pattern), Value::Object(dict)) => sanitize_dictionary(dict, pattern),
                        (Some(_), _) => {}
                        // `grid.placements` is keyed by node ids.
                        (None, Value::Object(grid)) if key == "grid" => {
                            let placements = grid.remove("placements").filter(|p| !p.is_null()).map(|mut p| {
                                sanitize_grid_placements(&mut p);
                                p
                            });
                            let mut rest = Value::Object(std::mem::take(grid));
                            sanitize_directive(&mut rest, config_keys);
                            if let Value::Object(rest) = rest {
                                *grid = rest;
                            }
                            if let Some(placements) = placements {
                                grid.insert("placements".into(), placements);
                            }
                        }
                        (None, value) => sanitize_directive(value, config_keys),
                    }
                    continue;
                }
                if ["themeCSS", "fontFamily", "altFontFamily"].iter().any(|css| key.contains(css))
                    && let Some(text) = object[&key].as_str()
                {
                    let sanitized = sanitize_css(text);
                    object.insert(key.clone(), Value::String(sanitized));
                }
            }
            if let Some(Value::Object(variables)) = object.get_mut("themeVariables") {
                // /^[\d "#%(),.;A-Za-z]+$/ (the empty string does not match).
                for value in variables.values_mut() {
                    if value
                        .as_str()
                        .is_some_and(|text| text.is_empty() || !text.chars().all(theme_variable_char))
                    {
                        *value = Value::String(String::new());
                    }
                }
            }
        }
        _ => {}
    }
}

/// `sanitizeGridPlacements`: an array has no ids to keep; an entry keeps
/// a placement object or a nonempty array of them, and a placement its
/// coordinates (checked by the grid layout) and valid alignments.
fn sanitize_grid_placements(dict: &mut Value) {
    let Value::Object(map) = dict else {
        *dict = Value::Array(vec![]);
        return;
    };
    map.retain(|key, value| {
        let entries: Vec<&mut Value> = match value {
            Value::Array(items) if !items.is_empty() => items.iter_mut().collect(),
            Value::Object(_) => vec![value],
            _ => return false,
        };
        // `UNSAFE_OBJECT_KEYS`; `sanitize` drops `__` keys at every level.
        let unsafe_key = key.starts_with("__") || matches!(key.as_str(), "constructor" | "prototype");
        if unsafe_key || !entries.iter().all(|e| e.is_object()) {
            return false;
        }
        for entry in entries {
            let Value::Object(placement) = entry else {
                continue;
            };
            placement.retain(|k, v| match k.as_str() {
                "row" | "column" => true,
                "horizontalAlign" => matches!(v.as_str(), Some("left" | "center" | "right")),
                "verticalAlign" => matches!(v.as_str(), Some("top" | "center" | "bottom")),
                _ => false,
            });
        }
        true
    });
}

fn sanitize_dictionary(dict: &mut Map<String, Value>, pattern: fn(&str) -> bool) {
    dict.retain(|key, value| !forbidden_key(key) && value.as_str().is_some_and(pattern));
}

/// `sanitizeCss`: unbalanced braces replace the whole value.
pub(crate) fn sanitize_css(text: &str) -> String {
    let (mut open, mut close) = (0usize, 0usize);
    for c in text.chars() {
        if open < close {
            return "{ /* ERROR: Unbalanced CSS */ }".into();
        }
        match c {
            '{' => open += 1,
            '}' => close += 1,
            _ => {}
        }
    }
    if open != close {
        return "{ /* ERROR: Unbalanced CSS */ }".into();
    }
    text.into()
}

#[cfg(test)]
mod tests;

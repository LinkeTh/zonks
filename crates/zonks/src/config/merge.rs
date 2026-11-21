//! Mermaid's object merges: `assignWithDepth` (configuration layering),
//! es-toolkit's `merge` (used by `cleanAndMerge`) and the engine's
//! object-only merge of front matter and directives. JavaScript `undefined` is a
//! missing key or `None`; `null` is `Value::Null`.
use serde_json::{Map, Value};

/// JavaScript `typeof value === 'object'` (objects, arrays and null).
fn is_object_type(value: &Value) -> bool {
    matches!(value, Value::Object(_) | Value::Array(_) | Value::Null)
}

/// Port of `assignWithDepth(dst, src, { depth })`; returns the new `dst`.
pub(crate) fn assign_with_depth(dst: Option<Value>, src: &Value, depth: i32) -> Option<Value> {
    // An array source merges each element into a non-array destination in place.
    if let Value::Array(items) = src {
        return match dst {
            Some(Value::Array(mut existing)) => {
                for item in items {
                    if !existing.contains(item) {
                        existing.push(item.clone());
                    }
                }
                Some(Value::Array(existing))
            }
            Some(Value::Object(object)) => {
                let mut dst = Some(Value::Object(object));
                for item in items {
                    dst = assign_with_depth(dst, item, depth);
                }
                dst
            }
            // `assignWithDepth(undefined, s)` results are discarded upstream.
            other => other,
        };
    }
    match dst {
        None | Some(Value::Null) => Some(src.clone()),
        Some(dst) if depth <= 0 => {
            if is_object_type(&dst) && is_object_type(src) {
                // Object.assign: a shallow copy of own enumerable properties.
                match (dst, src) {
                    (Value::Object(mut object), Value::Object(source)) => {
                        for (key, value) in source {
                            match object.get_mut(key) {
                                Some(current) => *current = value.clone(),
                                None => {
                                    object.insert(key.clone(), value.clone());
                                }
                            }
                        }
                        Some(Value::Object(object))
                    }
                    (dst, _) => Some(dst),
                }
            } else {
                Some(src.clone())
            }
        }
        Some(Value::Object(mut object)) => {
            if let Value::Object(source) = src {
                for (key, value) in source {
                    if is_object_type(value) {
                        if value.is_null() {
                            continue;
                        }
                        let current = object.remove(key).unwrap_or_else(|| {
                            if value.is_array() {
                                Value::Array(vec![])
                            } else {
                                Value::Object(Map::new())
                            }
                        });
                        let merged = if is_object_type(&current) {
                            assign_with_depth(Some(current), value, depth - 1)
                        } else {
                            Some(current)
                        };
                        if let Some(merged) = merged {
                            object.insert(key.clone(), merged);
                        }
                    } else {
                        // An existing key keeps its place and its key text.
                        match object.get_mut(key) {
                            Some(current) if is_object_type(current) => {}
                            Some(current) => *current = value.clone(),
                            None => {
                                object.insert(key.clone(), value.clone());
                            }
                        }
                    }
                }
            }
            Some(Value::Object(object))
        }
        // Arrays and primitives with depth left are returned unchanged.
        Some(dst) => Some(dst),
    }
}

/// `assignWithDepth(dst, src)` with the default depth of 2 on objects.
pub(crate) fn assign(dst: Value, src: &Value) -> Value {
    match (&dst, src) {
        (Value::Object(object), Value::Object(_)) if object.is_empty() => assign_fresh(src, 2),
        _ => assign_with_depth(Some(dst), src, 2).unwrap_or(Value::Null),
    }
}

/// [`assign_with_depth`] into a fresh destination of `src`'s kind (an empty
/// object for an object, an empty array for an array): no key of the
/// destination exists before its source key is merged, so the merge is a
/// copy that drops `null` members where depth is left and repeated array
/// elements ([`settle_fresh`]).
fn assign_fresh(src: &Value, depth: i32) -> Value {
    let mut copy = src.clone();
    settle_fresh(&mut copy, depth);
    copy
}

/// `assign({}, value)` for an owned `value`: [`assign`] without the copy
/// for an object (other values take the general merge).
pub(crate) fn assign_owned(mut value: Value) -> Value {
    if value.is_object() {
        settle_fresh(&mut value, 2);
        value
    } else {
        assign(Value::Object(Map::new()), &value)
    }
}

/// Turns a copy of a source into what [`assign_with_depth`] makes of it in a
/// fresh destination of its kind: an array keeps the first of equal
/// elements (as they are), an object with depth left drops its `null`
/// members and settles the others one level deeper, an object without depth
/// is copied as it is (`Object.assign`).
fn settle_fresh(value: &mut Value, depth: i32) {
    match value {
        Value::Array(items) => {
            let mut i = 0;
            while i < items.len() {
                if items[..i].contains(&items[i]) {
                    items.remove(i);
                } else {
                    i += 1;
                }
            }
        }
        Value::Object(_) if depth <= 0 => {}
        Value::Object(object) => object.retain(|_, member| match member {
            Value::Null => false,
            Value::Object(_) | Value::Array(_) => {
                settle_fresh(member, depth - 1);
                true
            }
            _ => true,
        }),
        _ => {}
    }
}

/// Port of es-toolkit `merge(target, source)` for JSON values: plain objects
/// and arrays merge recursively (arrays by index); other values overwrite.
pub(crate) fn deep_merge(target: &mut Value, source: &Value) {
    match (target, source) {
        (Value::Object(target), Value::Object(source)) => {
            for (key, value) in source {
                match target.get_mut(key) {
                    Some(existing) if (existing.is_object() && value.is_object()) || (existing.is_array() && value.is_array()) => {
                        deep_merge(existing, value)
                    }
                    _ => {
                        let mut fresh = match value {
                            Value::Object(_) => Value::Object(Map::new()),
                            Value::Array(_) => Value::Array(vec![]),
                            other => other.clone(),
                        };
                        if value.is_object() || value.is_array() {
                            deep_merge(&mut fresh, value);
                        }
                        target.insert(key.clone(), fresh);
                    }
                }
            }
        }
        (Value::Array(target), Value::Array(source)) => {
            for (index, value) in source.iter().enumerate() {
                if index < target.len() {
                    if (target[index].is_object() && value.is_object()) || (target[index].is_array() && value.is_array()) {
                        deep_merge(&mut target[index], value);
                    } else {
                        target[index] = value.clone();
                    }
                } else {
                    target.push(value.clone());
                }
            }
        }
        (target, source) => *target = source.clone(),
    }
}

/// Objects merged key by key, recursively; any other source value (arrays
/// included, unlike [`deep_merge`]) replaces the target.
pub(crate) fn merge_objects(target: &mut Value, patch: &Value) {
    if let (Some(target), Some(patch)) = (target.as_object_mut(), patch.as_object()) {
        for (key, value) in patch {
            merge_objects(target.entry(key.clone()).or_insert(Value::Null), value);
        }
    } else {
        *target = patch.clone();
    }
}

#[cfg(test)]
mod tests;

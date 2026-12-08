//! Test support for the checked-in captures of Mermaid's parser and
//! database calls (`fixtures/*.json`) that the db tests of the graph
//! families compare against.
use serde_json::Value;
use std::collections::HashMap;

/// Probe values back to JSON: `"\u0000<n>"` strings are numbers.
pub(crate) fn decode(value: &Value) -> Value {
    match value {
        Value::String(s) if s.starts_with('\u{0}') => {
            let n: f64 = s[1..].parse().unwrap();
            serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number)
        }
        Value::Array(items) => Value::Array(items.iter().map(decode).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), decode(v))).collect()),
        Value::Number(n) => serde_json::Number::from_f64(n.as_f64().unwrap()).map_or(Value::Null, Value::Number),
        other => other.clone(),
    }
}

/// A checked-in capture of Mermaid's parser and database calls (a slice,
/// captured once): the recorded `cases` and, by case id, the `tests` they
/// ran (configuration and per-step source and render id). zonks renders
/// one look, `default`: the classic and neo captures differ from it only in `look`.
pub(crate) fn fixture(text: &str) -> (Value, HashMap<String, Value>) {
    let text = text
        .replace(r#"\"look\":\"classic\""#, r#"\"look\":\"default\""#)
        .replace(r#"\"look\":\"neo\""#, r#"\"look\":\"default\""#);
    let mut capture: Value = serde_json::from_str(&text).unwrap();
    let tests = match capture["tests"].take() {
        Value::Object(tests) => tests.into_iter().collect(),
        _ => panic!("fixture without tests"),
    };
    (capture, tests)
}

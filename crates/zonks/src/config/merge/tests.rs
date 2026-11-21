use super::*;
use serde_json::json;

#[test]
fn assign_with_depth_matches_upstream_semantics() {
    // Nulls in the source are skipped; nested objects merge to depth 2.
    let merged = assign(json!({"a": 1, "b": {"c": 1}}), &json!({"a": null, "b": {"d": 2}, "e": null}));
    assert_eq!(merged, json!({"a": 1, "b": {"c": 1, "d": 2}}));
    // A primitive never replaces an object, and an object never replaces a primitive.
    let merged = assign(json!({"a": {"x": 1}, "b": 1}), &json!({"a": 2, "b": {"y": 1}}));
    assert_eq!(merged, json!({"a": {"x": 1}, "b": 1}));
    // Arrays merge as sets.
    let merged = assign(json!({"s": ["a"]}), &json!({"s": ["a", "b"]}));
    assert_eq!(merged, json!({"s": ["a", "b"]}));
    // Beyond depth 2, objects are assigned shallowly.
    let merged = assign(json!({"a": {"b": {"c": 1, "d": 1}}}), &json!({"a": {"b": {"c": 2}}}));
    assert_eq!(merged, json!({"a": {"b": {"c": 2, "d": 1}}}));
    let merged = assign(json!({"a": {"b": {"c": {"x": 1}}}}), &json!({"a": {"b": {"c": {"y": 1}}}}));
    assert_eq!(merged, json!({"a": {"b": {"c": {"y": 1}}}}));
    // An array source merges each element into an object.
    let merged = assign(json!({}), &json!([{"a": 1}, {"b": 2}]));
    assert_eq!(merged, json!({"a": 1, "b": 2}));
}

#[test]
fn deep_merge_overwrites_leaves_and_merges_containers() {
    let mut target = json!({"a": {"b": 1, "c": [1, 2]}, "d": 1});
    deep_merge(&mut target, &json!({"a": {"c": [3]}, "d": {"e": 1}}));
    assert_eq!(target, json!({"a": {"b": 1, "c": [3, 2]}, "d": {"e": 1}}));
}

#[test]
fn merge_objects_replaces_arrays_and_leaves() {
    let mut target = json!({"a": {"b": 1, "c": [1, 2]}, "d": 1, "e": {"f": 1}});
    merge_objects(&mut target, &json!({"a": {"c": [3], "g": null}, "d": {"e": 1}, "e": 2}));
    assert_eq!(target, json!({"a": {"b": 1, "c": [3], "g": null}, "d": {"e": 1}, "e": 2}));
}

/// `assign({}, object)`'s direct copy equals the general merge into an empty
/// object: nulls dropped where depth is left, arrays without repeated
/// elements (not recursed into), objects without depth copied as they are.
#[test]
fn fresh_assign_equals_the_general_merge() {
    let sources = [
        json!({}),
        json!({"a": null, "b": 1, "c": "x", "d": true}),
        json!({"a": {"b": null, "c": {"d": null, "e": [1, 1, {"f": null}]}}}),
        json!({"a": [1, 2, 1, [3], [3], {"x": 1}, {"x": 1}, null, null]}),
        json!({"z": {"y": {"x": {"w": null}}}, "a": [[], []], "m": {"n": [0, 0]}}),
        json!({"themeVariables": {"fontSize": "16px", "nested": {"k": null}}, "list": []}),
    ];
    for src in &sources {
        let general = assign_with_depth(Some(json!({})), src, 2).unwrap();
        assert_eq!(assign(json!({}), src), general, "{src}");
        assert_eq!(assign_owned(src.clone()), general, "{src}");
    }
}

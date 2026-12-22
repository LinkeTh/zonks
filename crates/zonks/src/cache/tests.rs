use super::*;

fn text(value: Value) -> JsonText {
    JsonText::new(std::sync::Arc::new(value))
}

#[test]
fn json_keys_are_equal_when_their_texts_are() {
    use std::hash::BuildHasher;
    let hash = |v: &JsonText| rustc_hash::FxBuildHasher.hash_one(v);
    let values: Vec<Value> = [
        r#"{"a":1,"b":[1.0,"x",null,true]}"#,
        r#"{"b":[1.0,"x",null,true],"a":1}"#,
        r#"{"a":1,"b":[1,"x",null,true]}"#,
        r#"{"a":-0.0}"#,
        r#"{"a":0.0}"#,
        r#"{"a":0}"#,
        r#"{"a":-1}"#,
        r#"{"a":18446744073709551615}"#,
        r#"{"a":"1"}"#,
        r#"[{"a":1},{}]"#,
        r#"[{"a":1}]"#,
    ]
    .iter()
    .map(|t| serde_json::from_str(t).unwrap())
    .collect();
    for a in &values {
        for b in &values {
            let (ka, kb) = (text(a.clone()), text(b.clone()));
            let same = json_key(a) == json_key(b);
            assert_eq!(ka == kb, same, "{a} {b}");
            if same {
                assert_eq!(hash(&ka), hash(&kb));
            }
        }
    }
}

fn put(caches: &Caches, key: &str, bytes: usize) -> String {
    caches
        .remember(&caches.themes, (key.into(), String::new()), || Ok::<_, ()>(Value::Null), |_, _| bytes)
        .unwrap();
    key.into()
}

#[test]
fn remembers_successes_only() {
    let caches = Caches::new(DEFAULT_CACHE_BUDGET);
    let mut computed = 0;
    for _ in 0..3 {
        let value = caches.remember(
            &caches.themes,
            ("a".into(), "{}".into()),
            || {
                computed += 1;
                Ok::<_, ()>(Value::from(1))
            },
            |_, _| 10,
        );
        assert_eq!(value, Ok(Value::from(1)));
    }
    assert_eq!(computed, 1);
    assert_eq!(caches.used(), ENTRY_OVERHEAD + 10);
    let failed = caches.remember(
        &caches.shared,
        (text(Value::Null), "flowchart".into(), vec![], "d".into()),
        || Err::<SharedValue, _>("no"),
        |_, _| 0,
    );
    assert_eq!(failed.err(), Some("no"));
    assert_eq!(caches.shared.len(), 0);
}

#[test]
fn a_full_budget_clears_the_cache_then_all() {
    let entry = ENTRY_OVERHEAD + 100;
    let caches = Caches::new(3 * entry);
    put(&caches, "a", 100);
    put(&caches, "b", 100);
    caches
        .remember(
            &caches.shared,
            (text(Value::Null), "pie".into(), vec![], "d".into()),
            || Ok::<_, ()>(Arc::new(()) as SharedValue),
            |_, _| 100,
        )
        .unwrap();
    assert_eq!(caches.used(), 3 * entry);
    // The theme cache makes room by clearing itself.
    put(&caches, "c", 100);
    assert_eq!((caches.themes.len(), caches.shared.len()), (1, 1));
    assert_eq!(caches.used(), 2 * entry);
    // A larger entry clears every cache.
    caches
        .remember(
            &caches.shared,
            (text(Value::Null), "pie".into(), vec![], "e".into()),
            || Ok::<_, ()>(Arc::new(()) as SharedValue),
            |_, _| 2 * entry,
        )
        .unwrap();
    assert_eq!((caches.themes.len(), caches.shared.len()), (0, 1));
    assert_eq!(caches.used(), ENTRY_OVERHEAD + 2 * entry);
    // One larger than the budget is computed but not kept.
    put(&caches, "huge", 3 * entry);
    assert_eq!(caches.themes.len(), 0);
    assert_eq!(caches.used(), ENTRY_OVERHEAD + 2 * entry);
}

#[test]
fn a_zero_budget_keeps_nothing() {
    let caches = Caches::new(0);
    put(&caches, "a", 0);
    assert_eq!((caches.themes.len(), caches.used()), (0, 0));
}

#[test]
fn json_estimates_count_strings_and_nodes() {
    assert_eq!(json_bytes(&serde_json::json!("abc")), 35);
    assert_eq!(json_bytes(&serde_json::json!({"k": [1, "x"]})), 32 + 1 + 32 + 32 + 33);
}

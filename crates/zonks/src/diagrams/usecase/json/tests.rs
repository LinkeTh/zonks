use super::*;

#[test]
fn rows_flatten_in_source_order() {
    let v = parse_object(r#"{"b": 1, "a": {"y": [1, "x", null], "z": []}, "b": 2.5, "c": [{"d": true}]}"#, 0).unwrap();
    let got: Vec<(String, String, String)> = rows(&v).into_iter().map(|r| (r.key, r.accessible_key, r.value)).collect();
    let want = [
        ("b", "b", "2.5"),
        ("a.y", "a.y", "1"),
        ("", "a.y", "x"),
        ("", "a.y", "null"),
        ("a.z", "a.z", "[]"),
        ("c[0].d", "c[0].d", "true"),
    ];
    assert_eq!(got, want.map(|(a, b, c)| (a.to_owned(), b.to_owned(), c.to_owned())));
    assert!(parse_object("{\"a\": 1,}", 0).is_err());
    let deep = format!("{{\"a\": {}{}}}", "[".repeat(10_000), "]".repeat(10_000));
    assert!(parse_object(&deep, 0).is_err());
}

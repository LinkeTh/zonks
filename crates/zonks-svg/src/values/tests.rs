#[test]
fn independent_css_numeric_serialization() {
    // Chromium's CSS number serialization, captured once.
    let capture: serde_json::Value = serde_json::from_str(include_str!("../../fixtures/css-numeric-serialization.json")).unwrap();
    for case in capture["cases"].as_array().unwrap() {
        assert_eq!(
            format!("{}px", super::css_number(case["input"].as_str().unwrap().parse().unwrap())),
            case["css"].as_str().unwrap(),
            "{}",
            case["input"]
        );
    }
}

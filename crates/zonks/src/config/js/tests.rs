use super::*;
use serde_json::json;

#[test]
fn truthiness_follows_javascript() {
    for falsy in [json!(null), json!(false), json!(0), json!(-0.0), json!("")] {
        assert!(!truthy(&falsy), "{falsy}");
    }
    for truthy_value in [json!(true), json!(1), json!(-0.5), json!("0"), json!(" "), json!([]), json!({})] {
        assert!(truthy(&truthy_value), "{truthy_value}");
    }
    assert!(!truthy_opt(None));
    assert!(truthy_opt(Some(&json!("x"))));
    assert!(!number_truthy(f64::NAN));
    assert!(!number_truthy(-0.0));
    assert!(number_truthy(f64::INFINITY));
}

#[test]
fn string_follows_javascript_but_for_exponents() {
    for (value, text) in [
        (json!(null), "null"),
        (json!(true), "true"),
        (json!(1.0), "1"),
        (json!(1.5e-7), "1.5e-7"),
        // Rust's exponent form (JavaScript: `1e+21`).
        (json!(1e21), "1e21"),
        (json!("a b"), "a b"),
        (json!([1, null, [2, null, "x"]]), "1,,2,,x"),
        (json!([]), ""),
        (json!({"a": 1}), "[object Object]"),
    ] {
        assert_eq!(string(&value), text, "{value}");
    }
    assert_eq!(string_opt(None), "undefined");
    assert_eq!(string_opt(Some(&json!(2))), "2");
}

#[test]
fn number_follows_javascript_with_explicit_trimming() {
    for (value, n) in [
        (json!(null), 0.0),
        (json!(true), 1.0),
        (json!(false), 0.0),
        (json!(2.5), 2.5),
        (json!(" \t 12 \n"), 12.0),
        (json!(""), 0.0),
        (json!("  "), 0.0),
        (json!([]), 0.0),
        (json!([" 7 "]), 7.0),
        (json!([[3]]), 3.0),
    ] {
        assert_eq!(number(&value), n, "{value}");
        assert_eq!(number_unicode_trim(&value), n, "{value}");
    }
    for value in [json!("1px"), json!([1, 2]), json!({})] {
        assert!(number(&value).is_nan(), "{value}");
    }
    // JavaScript white space: U+FEFF trims, U+0085 does not; Rust's `trim`
    // is the other way round.
    assert_eq!(number(&json!("\u{feff}5")), 5.0);
    assert!(number(&json!("\u{85}5")).is_nan());
    assert!(number_unicode_trim(&json!("\u{feff}5")).is_nan());
    assert_eq!(number_unicode_trim(&json!("\u{85}5")), 5.0);
}

#[test]
fn number_text_reads_javascript_literals() {
    // `Number('0x200000000000011')` rounds once, ties to even.
    assert_eq!(number_text("0x200000000000011"), 144115188075855890.0);
    assert_eq!(number_text(" 0b101 "), 5.0);
    assert_eq!(number_text("0O17"), 15.0);
    assert_eq!(number_text(&format!("0x1{}", "0".repeat(256))), f64::INFINITY);
    assert_eq!(number_text("-Infinity"), f64::NEG_INFINITY);
    assert_eq!(number_text("1.5e3"), 1500.0);
    for nan in ["0x", "+-Infinity", "-0x1", "0x+1", "inf", "NaN", "1px"] {
        assert!(number_text(nan).is_nan(), "{nan}");
    }
}

#[test]
fn attr_value_is_d3s_attribute_text() {
    assert_eq!(attr_value(None), None);
    assert_eq!(attr_value(Some(&json!(null))), None);
    assert_eq!(attr_value(Some(&json!([null]))).as_deref(), Some(""));
    assert_eq!(attr_value(Some(&json!(["#f00", "#0f0"]))).as_deref(), Some("#f00,#0f0"));
    assert_eq!(attr_value(Some(&json!({"a": 1}))).as_deref(), Some("[object Object]"));
    assert_eq!(attr_value(Some(&json!(false))).as_deref(), Some("false"));
    assert_eq!(attr_value(Some(&json!(1.5))).as_deref(), Some("1.5"));
}

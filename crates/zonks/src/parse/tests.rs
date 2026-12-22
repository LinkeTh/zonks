use super::*;

#[test]
fn yaml_values_in_frontmatter_and_metadata() {
    let yaml = "null: [null, ~, TRUE, off, 0123, 1_000, '12', !!str 12, !!binary YQ==, .nan, -.inf]
defaults: &defaults {count: 1}
item: {<<: *defaults, count: 3}";
    assert_eq!(
        yaml_value(yaml, 1).unwrap(),
        serde_json::json!({
            "null": [null, null, true, "off", "0123", "1_000", "12", "12", "YQ==", null, null],
            "defaults": {"count": 1},
            "item": {"<<": {"count": 1}, "count": 3},
        })
    );
    // js-yaml rejects a duplicated mapping key
    for invalid in ["label: !unknown text", "one\n---\ntwo", "label: [", "a: 1\na: 2", "m: {a: 1, a: 2}"] {
        assert!(load_yaml(invalid).unwrap_err().starts_with("invalid shape data: "), "{invalid}");
    }
}

#[test]
fn shape_data_scalars_resolve_as_js_yaml_json_schema() {
    // Mermaid 12.4.1's kanban ticket (`String(value)`), probed.
    let yaml = "{a: 0123, b: -012, c: 00, d: 0x1F, e: 0o17, f: 0b11, g: +12, h: .5, i: 1., j: 1e3, k: 012e1, \
                l: True, m: TRUE, n: Null, o: ~, p: 9007199254740993, q: 0.0, \
                r: 1_000, s: 0X1F, t: 0O17, u: tRUE, v: yes, w: 1:20, x: 2001-12-14, y: 0x_1F, z: +.nan, \
                q1: '0123', q2: \"true\", q3: 'null', q4: [1, '2']}";
    let doc = load_yaml(yaml).unwrap();
    let js: Vec<String> = doc.as_object().unwrap().values().map(crate::config::js::string).collect();
    assert_eq!(
        js,
        [
            "123",
            "-12",
            "0",
            "31",
            "15",
            "3",
            "12",
            "0.5",
            "1",
            "1000",
            "120",
            "true",
            "true",
            "null",
            "null",
            "9007199254740992",
            "0",
            // (The map is sorted.)
            "0123",
            "true",
            "null",
            "1,2",
            "1_000",
            "0X1F",
            "0O17",
            "tRUE",
            "yes",
            "1:20",
            "2001-12-14",
            "0x_1F",
            "+.nan",
        ]
    );
    for (key, value) in [("q1", "0123"), ("q2", "true"), ("q3", "null")] {
        assert_eq!(doc[key], serde_json::json!(value), "{key}");
    }
    // Non-finite numbers have no JSON value: null, as before.
    for non_finite in [".inf", "-.Inf", ".NaN", "1e400"] {
        assert_eq!(
            load_yaml(&format!("{{a: {non_finite}}}")).unwrap(),
            serde_json::json!({"a": null}),
            "{non_finite}"
        );
    }
    assert_eq!(load_yaml("{a: '.inf'}").unwrap(), serde_json::json!({"a": ".inf"}));
    // The front matter keeps the spelling of leading-zero numbers.
    assert_eq!(yaml_value("a: 0123", 1).unwrap(), serde_json::json!({"a": "0123"}));
}

#[test]
fn js_space_class_is_js_space() {
    let class = regex::Regex::new(&format!("^{JS_SPACE_CLASS}$")).expect("class");
    for c in (0..=0x10FFFF_u32).filter_map(char::from_u32) {
        let mut buf = [0; 4];
        let matched = class.is_match(c.encode_utf8(&mut buf));
        assert_eq!(matched, js_space(c), "{:#X}", c as u32);
    }
}

#[test]
fn hidden_tokens() {
    let mut s = Scanner::new("  %% note\n");
    s.skip_hidden();
    assert_eq!(s.rest(), "\n");
    let mut s = Scanner::new("%%{init: {}}%%\nx");
    s.skip_hidden();
    assert_eq!(s.rest(), "x");
    let mut s = Scanner::new("---\na: 1\n---\nx");
    s.skip_hidden();
    assert_eq!(s.rest(), "x");
}

#[test]
fn strings_and_keywords() {
    assert_eq!(string_len(r#""a\"b" c"#), Some(6));
    assert_eq!(string_len("'a\nb'"), Some(5));
    assert_eq!(string_len("\"a\\\nb\""), None);
    assert_eq!(convert_string(r#""a\tb\q""#), "a\tbq");
    let mut s = Scanner::new("pie%%x");
    assert!(s.keyword("pie"));
    assert!(!Scanner::new("pies").keyword("pie"));
}

#[test]
fn common_tokens() {
    use common::{Kind, token, value};
    assert_eq!(token("  title  A  b \n"), Some((Kind::Title, 14)));
    assert_eq!(token("titlex"), Some((Kind::Title, 5)));
    assert_eq!(token("title a %% c"), Some((Kind::Title, 8)));
    assert_eq!(token("accTitle : x\n"), Some((Kind::AccTitle, 12)));
    assert_eq!(token("accDescr {\n a\n b\n}\n"), Some((Kind::AccDescr, 18)));
    assert_eq!(token("accDescr x"), None);
    assert_eq!(value(Kind::Title, "  title  A  b "), "A b");
    assert_eq!(value(Kind::AccDescr, "accDescr {\n a\n\n b\n}"), "a\nb");
}

#[test]
fn parse_int_follows_javascript() {
    assert_eq!(parse_int("0x10", None), 16.0);
    assert_eq!(parse_int(" -0X1f", None), -31.0);
    assert_eq!(parse_int("12px", None), 12.0);
    assert_eq!(parse_int("0x10", Some(10)), 0.0);
    assert!(parse_int("x", None).is_nan());
    assert!(parse_int("0x", None).is_nan());
}

/// `parse_float`'s scanner matches what the regular expression of
/// `parseFloat`'s grammar it replaces matched.
#[test]
fn float_prefixes_match_the_grammar() {
    let grammar = regex::Regex::new(r"^[+-]?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?").unwrap();
    let parts = ["+", "-", "1", "12", ".", "5", "e", "E", "x", " ", "0", "e5", "é"];
    let mut samples = vec![String::new()];
    for _ in 0..4 {
        samples = samples.iter().flat_map(|s| parts.iter().map(move |p| format!("{s}{p}"))).collect();
        for text in &samples {
            let expected = grammar.find(text).map(|m| m.end());
            assert_eq!(super::float_prefix(text.as_bytes()), expected, "{text:?}");
        }
    }
    for (text, value) in [
        ("  3.5px", Some(3.5)),
        ("-.5e2", Some(-50.0)),
        ("1e", Some(1.0)),
        ("1.", Some(1.0)),
        ("abc", None),
        ("+", None),
        ("1e+", Some(1.0)),
        ("1e400", Some(f64::INFINITY)),
    ] {
        assert_eq!(super::parse_float(text), value, "{text:?}");
    }
}

/// Mermaid 13 reads flowchart and agentflow shape data with its own YAML
/// reader: anchors, aliases and tags are a parse error.
#[test]
fn shape_data_rejects_anchors_aliases_and_tags() {
    for invalid in ["{x: &a 1}", "{x: &a 1, y: *a}", "{x: *a}", "{x: !t 1}"] {
        assert!(
            load_shape_data_yaml(invalid).unwrap_err().starts_with("invalid shape data: "),
            "{invalid}"
        );
    }
    assert_eq!(
        load_shape_data_yaml("{label: \"a & b *c !d\", n: 1}").unwrap(),
        serde_json::json!({"label": "a & b *c !d", "n": 1})
    );
}

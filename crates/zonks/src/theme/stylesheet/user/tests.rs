use super::*;

fn rule(selector: &str, body: &str) -> Rule {
    (selector.into(), body.into())
}

#[test]
fn theme_css_is_left_out() {
    let config = serde_json::json!({"themeCSS": ".node rect {fill:red}", "fontFamily": "a"});
    assert_eq!(rules(&config, &[]).unwrap(), [rule(":root", "--mermaid-font-family:a;")]);
    assert_eq!(rules(&serde_json::json!({"themeCSS": 1}), &[]).unwrap(), []);
}

#[test]
fn root_custom_properties_are_bounded() {
    let config = |family: &str| serde_json::json!({ "fontFamily": family });
    assert_eq!(
        rules(&config("\"trebuchet ms\", verdana, arial, sans-serif;"), &[]).unwrap(),
        [rule(":root", "--mermaid-font-family:\"trebuchet ms\", verdana, arial, sans-serif;")]
    );
    for bad in [
        "Arial)",
        "a; b: c",
        "a{b}",
        "\"a",
        "url(x)",
        "a\\b",
        "",
        "\"a\rb\"",
        "\"a\u{c}b\"",
        "INITIAL",
        "unset",
        "\u{a0}a",
        "a\u{a0}",
        "\"a\nb\"",
    ] {
        assert!(rules(&config(bad), &[]).is_err(), "{bad:?}");
    }
}

use super::*;

fn rule(selector: &str, body: &str) -> Rule {
    (selector.into(), body.into())
}

#[test]
fn theme_css_is_bounded() {
    assert_eq!(
        theme_css(".node   rect {fill:#f0a ; stroke: white}\n.node polygon{}").unwrap(),
        [rule(".node rect", "fill:#f0a;stroke:white;"), rule(".node polygon", "")]
    );
    for css in [
        "body {fill:red}",
        ".node rect {font-size:20px}",
        ".node rect {fill:url(https://bad.invalid)}",
        ".node rect {fill:white",
        ".node rect {fill:#12}",
        // At-rules fetch resources or change how selectors match.
        "@import url(https://bad.invalid/x.css); .node rect {fill:red}",
        "@import 'x.css';",
        "@font-face {src:url(https://bad.invalid/f.woff)}",
        "@namespace svg url(http://www.w3.org/2000/svg);",
        "@media print {.node rect {fill:red}}",
        // Only CSS white space separates selector parts and values.
        ".node\u{a0}rect {fill:red}",
        ".node rect {fill:red\u{a0}}",
        "\u{a0}.node rect {fill:red}",
    ] {
        assert!(theme_css(css).is_err(), "{css}");
    }
    // Mermaid's injection test: the rule is dropped.
    assert_eq!(theme_css("} * { background: red }").unwrap(), []);
    assert_eq!(theme_css("{ /* ERROR: Unbalanced CSS */ }").unwrap(), []);
    let config = serde_json::json!({"themeCSS": ".node rect {fill:red}", "fontFamily": "a"});
    assert_eq!(
        rules(&config, &[]).unwrap(),
        [rule(".node rect", "fill:red;"), rule(":root", "--mermaid-font-family:a;")]
    );
    assert!(rules(&serde_json::json!({"themeCSS": 1}), &[]).is_err());
    assert_eq!(
        theme_css(".loopText { fill: #ffffff !important; } .labelBox { fill: red ! important; }").unwrap(),
        [rule(".loopText", "fill:#ffffff!important;"), rule(".labelBox", "fill:red!important;")]
    );
    for css in [
        ".labelBox {fill:red !IMPORTANT}",
        ".labelBox {fill:red !default}",
        ".loopText rect {fill:red}",
    ] {
        assert!(theme_css(css).is_err(), "{css}");
    }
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

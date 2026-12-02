use super::*;

#[test]
fn keeps_value_sources_without_important() {
    let d = declarations("color: rgb(1, 2, 3) !important; background:#fff ; x").unwrap();
    assert_eq!(d[0].source, "rgb(1, 2, 3)");
    assert!(d[0].important);
    assert_eq!(d[1].source, "#fff");
}

fn names(style: &str) -> Vec<String> {
    declarations(style).unwrap().into_iter().map(|d| d.name).collect()
}

#[test]
fn splits_declarations_like_a_browser() {
    let d = declarations("line-height:1.38;margin-top:0pt;margin-bottom:12pt;").unwrap();
    assert_eq!(
        d,
        vec![
            Declaration {
                name: "line-height".into(),
                value: vec![Component::Number(1.38)],
                source: "1.38".into(),
                important: false
            },
            Declaration {
                name: "margin-top".into(),
                value: vec![Component::Dimension(0.0, "pt".into())],
                source: "0pt".into(),
                important: false
            },
            Declaration {
                name: "margin-bottom".into(),
                value: vec![Component::Dimension(12.0, "pt".into())],
                source: "12pt".into(),
                important: false
            },
        ]
    );
    // The number keeps its double value.
    assert_eq!(
        declarations("line-height:1.7999999999999998").unwrap()[0].value,
        vec![Component::Number(1.7999999999999998)]
    );
    // Comments and strings do not split declarations.
    assert_eq!(
        names("/*;color:*/font-size:100px; --x: 'a;b'; COLOR: red !important"),
        ["font-size", "--x", "color"]
    );
    assert!(declarations("color: red !important").unwrap()[0].important);
    assert_eq!(declarations("font-size:").unwrap()[0].value, vec![]);
    // Escaped units and exponents.
    assert_eq!(
        declarations("--x:1\u{1F600}\\70; m:20p\\78; n:1e2px; o:5.5%").unwrap()[1..]
            .iter()
            .map(|d| d.value.clone())
            .collect::<Vec<_>>(),
        [
            vec![Component::Dimension(20.0, "px".into())],
            vec![Component::Dimension(100.0, "px".into())],
            vec![Component::Percentage(5.5)],
        ]
    );
    // At-rules and blocks recover differently in browsers: they fail.
    assert!(declarations("@foo{}font-size:100px").is_err());
    assert!(declarations("x{}font-size:100px").is_err());
}

#[test]
fn names_hashes_and_functions() {
    let values = |s: &str| declarations(s).unwrap().into_iter().map(|d| d.value).collect::<Vec<_>>();
    assert_eq!(
        values("color: #F0a; background: RGB(1, 2, 3) url(x); a: u\\72l(\"y\")"),
        [
            vec![Component::Hash("F0a".into())],
            vec![
                Component::Function(
                    "rgb".into(),
                    vec![
                        Component::Number(1.0),
                        Component::Comma,
                        Component::Number(2.0),
                        Component::Comma,
                        Component::Number(3.0),
                    ]
                ),
                Component::Function("url".into(), vec![Component::Other])
            ],
            vec![Component::Function("url".into(), vec![Component::Other])],
        ]
    );
    // Arguments: delimiters, strings and blocks; a nested function's
    // arguments are not read.
    assert_eq!(
        values("color: hsl(1turn 5% 6% / .5); b: f(\"s\" [x] g(h(1)))"),
        [
            vec![Component::Function(
                "hsl".into(),
                vec![
                    Component::Dimension(1.0, "turn".into()),
                    Component::Percentage(5.0),
                    Component::Percentage(6.0),
                    Component::Delim('/'),
                    Component::Number(0.5),
                ]
            )],
            vec![Component::Function(
                "f".into(),
                vec![
                    Component::Other,
                    Component::Other,
                    Component::Function("g".into(), vec![Component::Other]),
                ]
            )],
        ]
    );
    // Deeply nested functions do not recurse.
    let deep = format!("color: {}", "rgb(".repeat(100_000));
    assert_eq!(values(&deep).len(), 1);
}

#[test]
fn colours_as_browsers_read_them() {
    use super::{is_colour, is_named_colour};
    for colour in [
        "red",
        " RebeccaPurple ",
        "transparent",
        "currentColor",
        "#abc",
        "#aabbcc80",
        "rgb(1, 2, 3)",
        "RGBA(1,2,3,0.5)",
        "rgb(10 20% 30 / 50%)",
        "hsl(120 50 50)",
        "hsla(-1.5, 10%, 20%, .3)",
        "rgb(1e2 0 0)",
    ] {
        assert!(is_colour(colour), "{colour:?}");
    }
    for colour in [
        "",
        "foo",
        "none",
        "#12345",
        "red blue",
        "red;x",
        "red !important",
        "rgb(1, 2, 3",
        "rgb(10,20%,30)",
        "hsl(1,2,3)",
        "rgb(none 2 3)",
        "rgb(var(--x), 2, 3)",
        "lab(1 2 3)",
        "r\\65 d",
        "red/**/",
        "red\x0c",
        "rgb(1\x0c2 3)",
        "\"red\"",
    ] {
        assert!(!is_colour(colour), "{colour:?}");
    }
    assert!(is_named_colour("rebeccapurple") && !is_named_colour("transparent"));
}

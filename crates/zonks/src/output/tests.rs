#[test]
fn attribute_whitespace_escapes_attribute_values_only() {
    let svg = "<svg a=\"x\ty\"><!-- a\tb --><text b='1\n2'>c\nd</text><![CDATA[e\rf]]></svg>";
    assert_eq!(
        super::attribute_whitespace(svg),
        "<svg a=\"x&#9;y\"><!-- a\tb --><text b='1&#10;2'>c\nd</text><![CDATA[e\rf]]></svg>"
    );
    assert!(matches!(
        super::attribute_whitespace("<svg a=\"b\">c</svg>"),
        std::borrow::Cow::Borrowed(_)
    ));
}
#[test]
fn xml_chars_replaces_only_characters_xml_rejects() {
    let svg = "<svg><text x=\"\u{1}\">a\0b\tc\n\r\u{b}\u{1f} \u{7f}\u{fffe}\u{ffff}\u{fffd}\u{10000}</text></svg>";
    let out = super::xml_chars(svg.to_owned());
    assert_eq!(
        out,
        "<svg><text x=\"\u{fffd}\">a\u{fffd}b\tc\n\r\u{fffd}\u{fffd} \u{7f}\u{fffd}\u{fffd}\u{fffd}\u{10000}</text></svg>"
    );
    roxmltree::Document::parse(&out).unwrap();
    // Every render goes through it.
    let mut session = crate::engine::EngineSession::new(crate::fonts::default());
    session.initialize(None);
    let svg = session.render_svg("pie title T\0x\n  \"a\0b\" : 3\n", "p").unwrap();
    assert!(!svg.contains('\0') && svg.contains("a\u{fffd}b"), "{svg}");
    roxmltree::Document::parse(&svg).unwrap();
}
#[test]
fn attributes_xml_cannot_hold_are_dropped() {
    let svg = "<svg xmlns:q=\"u\"><span data-\u{d7}=\"x\" data-ok=\"1\" a:b=\"2\" q:c=\"3\" xlink:href=\"#\" data-a\u{fffd}=\"x\" data-a\u{fffd}=\"y\" t='a>b'>x<!--<i data-\u{d7}=\"\">--></span><br/></svg>";
    let out = super::xml_attribute_names(svg);
    assert_eq!(
        out,
        "<svg xmlns:q=\"u\"><span data-ok=\"1\" q:c=\"3\" xlink:href=\"#\" data-a\u{fffd}=\"x\" t='a>b'>x<!--<i data-\u{d7}=\"\">--></span><br/></svg>"
    );
    assert!(matches!(
        super::xml_attribute_names("<svg a=\"1\"><g b='2'/></svg>"),
        std::borrow::Cow::Borrowed(_)
    ));
    // Labels with `data-*` names DOMPurify allows, also after the
    // replacement of characters XML rejects.
    let mut session = crate::engine::EngineSession::new(crate::fonts::default());
    for config in [serde_json::json!({}), serde_json::json!({"securityLevel": "loose"})] {
        session.initialize(Some(&config));
        let svg = session
            .render_svg(
                "flowchart LR\nA[\"<span data-\u{d7}='x' data-a\u{fffe}='1' data-a\u{ffff}='2' data-ok='y'>hi</span>\"]\n",
                "p",
            )
            .unwrap();
        roxmltree::Document::parse(&svg).unwrap();
        // The label is SVG text: the attributes stay in the input.
        assert!(svg.contains(">hi</tspan>") && !svg.contains("data-ok"), "{svg}");
    }
}
#[test]
fn attribute_prefixes_follow_the_declarations_in_scope() {
    let fix = |svg: &str| {
        let out = super::xml_attribute_names(svg).into_owned();
        roxmltree::Document::parse(&out).unwrap_or_else(|e| panic!("{svg}: {e}\n{out}"));
        out
    };
    // A sibling's declaration does not reach; an ancestor's and the
    // element's own (wherever it stands) do.
    assert_eq!(fix("<svg><g xmlns:q=\"u\"/><g q:a=\"1\"/></svg>"), "<svg><g xmlns:q=\"u\"/><g/></svg>");
    assert_eq!(
        fix("<svg><g xmlns:q=\"u\"><i q:a=\"1\"/></g><i q:a=\"2\"/></svg>"),
        "<svg><g xmlns:q=\"u\"><i q:a=\"1\"/></g><i/></svg>"
    );
    assert_eq!(fix("<svg><g q:a=\"1\" xmlns:q=\"u\"/></svg>"), "<svg><g q:a=\"1\" xmlns:q=\"u\"/></svg>");
    // An unclosed HTML void element neither binds nor ends a scope.
    assert_eq!(
        super::xml_attribute_names("<svg><g xmlns:q=\"u\"><br></g><i q:a=\"1\"/></svg>"),
        "<svg><g xmlns:q=\"u\"><br></g><i/></svg>"
    );
    // Declarations are read from attributes only, not from text, comments
    // or other values.
    assert_eq!(
        fix("<svg><text> xmlns:q=\"u\"</text><!-- xmlns:r=\"u\" --><g title=' xmlns:q=\"u\"' q:a=\"1\" r:b=\"2\"/></svg>"),
        "<svg><text> xmlns:q=\"u\"</text><!-- xmlns:r=\"u\" --><g title=' xmlns:q=\"u\"'/></svg>"
    );
    // Two prefixes for one namespace: one attribute (the first stays),
    // also through references in the namespace name.
    assert_eq!(
        fix("<svg xmlns:a=\"u\" xmlns:b=\"&#117;\"><g a:x=\"1\" b:x=\"2\" a:y=\"3\"/></svg>"),
        "<svg xmlns:a=\"u\" xmlns:b=\"&#117;\"><g a:x=\"1\" a:y=\"3\"/></svg>"
    );
    assert_eq!(
        fix("<svg xmlns:l=\"http://www.w3.org/1999/xlink\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"><a xlink:href=\"#a\" l:href=\"#b\"/></svg>"),
        "<svg xmlns:l=\"http://www.w3.org/1999/xlink\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"><a xlink:href=\"#a\"/></svg>"
    );
    // A redeclared prefix means its inner namespace.
    assert_eq!(
        fix("<svg xmlns:a=\"u\" xmlns:b=\"v\"><g xmlns:b=\"u\" a:x=\"1\" b:x=\"2\"/></svg>"),
        "<svg xmlns:a=\"u\" xmlns:b=\"v\"><g xmlns:b=\"u\" a:x=\"1\"/></svg>"
    );
    // Declarations XML rejects, and what they would have bound.
    assert_eq!(
        fix(
            "<svg><g xmlns:q=\"\" q:a=\"1\" xmlns:xmlns=\"x\" xmlns:xml=\"x\" xmlns:p=\"http://www.w3.org/XML/1998/namespace\" xmlns:r=\"u\" xmlns:r=\"v\"/></svg>"
        ),
        "<svg><g xmlns:r=\"u\"/></svg>"
    );
    // Prefix and local part are each an NCName: names whose parts start
    // with a character a name cannot start with are dropped (`Name` alone
    // accepts them), declarations included.
    assert_eq!(
        fix(
            "<svg><g xmlns:1=\"u\" xml:1=\"v\" xmlns:-a=\"u\" xml:.b=\"v\" xlink:\u{b7}c=\"w\" xmlns:\u{300}d=\"u\" xmlns:ok=\"u\" ok:x=\"1\" xml:lang=\"en\"/></svg>"
        ),
        "<svg><g xmlns:ok=\"u\" ok:x=\"1\" xml:lang=\"en\"/></svg>"
    );
    // A prefix bound by a dropped declaration stays unbound.
    assert_eq!(
        fix("<svg><g xmlns:1=\"u\"><i 1:a=\"1\" b=\"2\"/></g></svg>"),
        "<svg><g><i b=\"2\"/></g></svg>"
    );
    // `xml` and the `xlink` the tree's serializer binds need no declaration.
    assert!(matches!(
        super::xml_attribute_names("<svg><g xml:space=\"preserve\" xlink:href=\"#\"/></svg>"),
        std::borrow::Cow::Borrowed(_)
    ));
}
#[test]
fn background_extends_or_creates_the_root_style_only() {
    let svg = "<svg id=\"a\" style=\"max-width: 10px;\"><g style=\"x\"/></svg>";
    assert_eq!(
        super::background(svg, "white").unwrap(),
        "<svg id=\"a\" style=\"max-width: 10px; background-color: white;\"><g style=\"x\"/></svg>"
    );
    assert_eq!(
        super::background("<svg style=\"\"/>", "#fff").unwrap(),
        "<svg style=\"background-color: #fff;\"/>"
    );
    assert_eq!(
        super::background("<svg id=\"a\"/>", "black").unwrap(),
        "<svg style=\"background-color: black;\" id=\"a\"/>"
    );
    // A style without a final `;` is extended, not merged.
    assert_eq!(
        super::background("<svg style=\"max-width: 1.5px\"/>", "red").unwrap(),
        "<svg style=\"max-width: 1.5px; background-color: red;\"/>"
    );
    for color in ["red;x", "#", "", "a b"] {
        assert!(super::background("<svg/>", color).is_err(), "{color:?}");
    }
}

#[test]
fn backgrounds_are_css_colors() {
    for color in [
        "white",
        "RebeccaPurple",
        "transparent",
        "#abc",
        "#abcd",
        "#AABBCC",
        "#aabbcc80",
        "rgb(1, 2, 3)",
        "rgba(1,2,3,0.5)",
        "rgb(100% 0% 0% / 50%)",
        "hsl(120deg 50% 50%)",
        "hsla(-1.5, 10%, 20%, .3)",
        "rgb(10 20% 30)",
        "rgb(10 20 30 / 50%)",
        "hsl(120 50 50)",
        "hsl(1turn, 2%, 3%)",
    ] {
        assert!(super::check_background(color).is_ok(), "{color:?}");
    }
    for color in [
        "foo",
        "#12",
        "#12345",
        "#ggg",
        "rgb(1, 2)",
        "rgb(a, b, c)",
        "rgb(1 2 3 4)",
        "rgb(1deg, 2, 3)",
        "lab(1 2 3)",
        "rgb(1, 2, 3",
        "currentColor",
        // Forms browsers drop: mixed legacy `rgb`, unitless legacy `hsl`
        // saturation and lightness, a percentage hue, `5.`.
        "rgb(10,20%,30)",
        "hsl(1,2,3)",
        "hsl(10%, 2%, 3%)",
        "rgb(5., 1, 2)",
        "rgb(.5 1 2 / 1.)",
    ] {
        assert!(super::check_background(color).is_err(), "{color:?}");
    }
}

#[test]
fn attribute_names_xml_cannot_hold_fail_the_render() {
    assert!(super::xml_output("<svg data-\u{d7}=\"x\"></svg>".into()).is_err());
    let svg = super::xml_output("<svg a=\"\u{1}\"></svg>".into()).unwrap();
    assert_eq!(svg, "<svg a=\"\u{fffd}\"></svg>");
}

#[test]
fn restoring_the_native_scope_id_only_changes_a_missing_root_id() {
    let mut svg = String::from(r#"<svg title="a > b"><g id="a"/></svg>"#);
    super::restore_scope_id(&mut svg).unwrap();
    super::restore_scope_id(&mut svg).unwrap();
    assert_eq!(svg, r#"<svg id="id" title="a > b"><g id="a"/></svg>"#);
}

#[test]
fn word_scans_find_what_byte_scans_find() {
    // Every byte value at every offset of a few word lengths.
    for len in [1, 7, 8, 9, 17, 40] {
        for at in 0..len {
            for b in 0..=255u8 {
                let mut bytes = vec![b'a'; len];
                bytes[at] = b;
                let found = |from| {
                    super::scan::find(
                        &bytes,
                        from,
                        |w| super::scan::has_below(w, 0x20) || super::scan::has(w, 0xEF),
                        |b| b < 0x20 || b == 0xEF,
                    )
                };
                let expected = (b < 0x20 || b == 0xEF).then_some(at);
                assert_eq!(found(0), expected, "{len} {at} {b}");
                assert_eq!(found(at + 1), None);
            }
        }
    }
}

#[test]
fn ascii_names_follow_the_name_production() {
    // Every ASCII character first and later, against the general rule.
    let general = |name: &str| {
        let start = |c: char| matches!(c, ':' | 'A'..='Z' | '_' | 'a'..='z');
        let mut chars = name.chars();
        chars.next().is_some_and(start) && chars.all(|c| start(c) || matches!(c, '-' | '.' | '0'..='9'))
    };
    for a in 0..128u8 {
        for b in 0..128u8 {
            let name = String::from_utf8(vec![a, b]).unwrap();
            assert_eq!(super::xml_name(&name), general(&name), "{name:?}");
        }
    }
    assert!(!super::xml_name(""));
    assert!(super::xml_name("é-x"));
}

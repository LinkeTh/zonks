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
        "lab(1 2 3)",
        "oklch(0.7 0.1 200 / 50%)",
        "rgb(from red r g none)",
        "color-mix(in srgb, red, blue 20%)",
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
        "lab(1 2 3deg)",
        "rgb(1, 2, 3",
        "currentColor",
        "color-mix(in srgb, CurrentColor, red)",
        "rgb(from currentcolor r g b)",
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
    assert!(super::xml_output(super::Rendered::text("<svg data-\u{d7}=\"x\"></svg>".into())).is_err());
    let svg = super::xml_output(super::Rendered::text("<svg a=\"\u{1}\"></svg>".into())).unwrap();
    assert_eq!(svg, "<svg a=\"\u{fffd}\"></svg>");
}

#[test]
fn values_dompurify_removes_drop_the_attribute_only() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:q=\"urn:x\"><path fill=\"foo:bar\" stroke=\"st&#10;roke:x\" d=\"M0,0\" class=\"a:b\" data-x=\"a:b\" style=\"stroke:foo:bar\"/><image href=\"data:image/png;base64,AA\"/><a href=\"data:x\"/><!--<g fill=\"a:b\">--></svg>";
    assert_eq!(
        super::xml_output(super::Rendered::text(svg.into())).unwrap(),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:q=\"urn:x\"><path d=\"M0,0\" class=\"a:b\" data-x=\"a:b\" style=\"stroke:foo:bar\"/><image href=\"data:image/png;base64,AA\"/><a/><!--<g fill=\"a:b\">--></svg>"
    );
    let plain = "<svg fill=\"red\"><g stroke=\"#f00\"/></svg>";
    assert_eq!(super::xml_output(super::Rendered::text(plain.into())).unwrap(), plain);
    // A marker clone coloured by a link style keeps its element.
    let mut session = crate::engine::EngineSession::new(crate::fonts::default());
    session.initialize(None);
    let svg = session.render_svg("flowchart LR\n a-->b\n linkStyle 0 stroke:foo:bar\n", "p").unwrap();
    assert!(!svg.contains("=\"foo:bar\""), "{svg}");
    // An unparsable colour is dropped, as CSS drops it: the edge keeps the
    // theme's stroke.
    assert!(!svg.contains("foo:bar"), "{svg}");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let edge = doc.descendants().find(|n| n.attribute("data-edge").is_some()).unwrap();
    assert_eq!(
        ["fill", "stroke", "stroke-width"].map(|name| crate::tests::effective(edge, name)),
        [Some("none"), Some("#000000"), Some("2px")],
        "{svg}"
    );
}

#[test]
fn restoring_the_native_scope_id_only_changes_a_missing_root_id() {
    let mut svg = super::Rendered::text(r#"<svg title="a > b"><g id="a"/></svg>"#.into());
    super::restore_scope_id(&mut svg).unwrap();
    super::restore_scope_id(&mut svg).unwrap();
    assert_eq!(svg.into_string(), r#"<svg id="id" title="a > b"><g id="a"/></svg>"#);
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

/// Values escape as [`crate::svg::escape`] does, wherever the character
/// stands, in an attribute also the white space it would lose.
#[test]
fn written_values_escape_every_character_anywhere() {
    for len in [1, 7, 8, 9, 17] {
        for at in 0..len {
            for b in 0..128u8 {
                let mut text = vec![b'a'; len];
                text[at] = b;
                let text = String::from_utf8(text).unwrap();
                let mut dom = super::dom::Dom::new("g");
                dom.attr(super::dom::Dom::ROOT, "class", &text);
                let escaped = crate::svg::escape(&text)
                    .replace('\t', "&#9;")
                    .replace('\n', "&#10;")
                    .replace('\r', "&#13;");
                assert_eq!(
                    dom.markup(super::dom::Dom::ROOT),
                    format!("<g class=\"{escaped}\"></g>"),
                    "{len} {at} {b}"
                );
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

#[test]
fn mixed_names_follow_the_name_production() {
    // ASCII and other characters in every order, against the whole rule.
    let start = |c: char| {
        matches!(c, ':' | 'A'..='Z' | '_' | 'a'..='z' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}'
            | '\u{f8}'..='\u{2ff}' | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}'
            | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}'
            | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}'
            | '\u{10000}'..='\u{effff}')
    };
    let general = |name: &str| {
        let mut chars = name.chars();
        chars.next().is_some_and(start)
            && chars.all(|c| start(c) || matches!(c, '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}'))
    };
    let chars: Vec<char> = (0..128u8)
        .map(char::from)
        .chain(['\u{b7}', 'é', '\u{300}', '\u{d7}', '\u{2040}', '\u{1f600}'])
        .collect();
    for &a in &chars {
        for &b in &chars {
            for c in ['a', '-', ' ', 'é', '\u{b7}'] {
                for name in [format!("{a}{b}"), format!("{a}{b}{c}"), format!("{c}{a}{b}")] {
                    assert_eq!(super::xml_name(&name), general(&name), "{name:?}");
                }
            }
        }
    }
}

#[test]
fn purify_keeps_agrees_with_the_uri_check() {
    let values = [
        "red",
        "currentColor",
        "url(#m)",
        "translate(1, 2)",
        "rgb(1,2,3)",
        "javascript:x",
        "java script:x",
        "foo:bar",
        "a&#58;b",
        "a&amp;b",
        "http://x",
        "mailto:x",
        "a b:c",
        "abc\u{a0}:x",
        "abc-",
        "a.b+c:d",
        "a\t:b",
        "abc\u{e9}:d",
        "x\u{7f}",
        "ab",
        "a:",
        "&lt;a",
    ];
    for name in ["fill", "href", "class"] {
        for value in values {
            assert_eq!(
                super::purify_keeps("path", name, value),
                zonks_html::sanitize::uri_check_keeps("path", name, &super::xml_unescape(value)),
                "{name}={value:?}"
            );
        }
    }
}

/// A small deterministic generator of strings from `pieces`.
fn pieces_strings(pieces: &[&str], count: usize, max_len: usize) -> Vec<String> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    (0..count)
        .map(|_| {
            let len = (next() % max_len as u64) as usize;
            (0..len).map(|_| pieces[(next() % pieces.len() as u64) as usize]).collect()
        })
        .collect()
}

#[test]
fn purify_keeps_agrees_with_the_uri_check_on_generated_values() {
    let pieces = [
        "a",
        "Z",
        "+",
        ".",
        "-",
        ":",
        "&",
        "&#58;",
        "&amp;",
        " ",
        "\t",
        "\n",
        "\r",
        "\u{a0}",
        "\u{2000}",
        "é",
        "0",
        "(",
        "#",
        "\u{7f}",
        "http",
        "javascript",
        ";",
    ];
    for value in pieces_strings(&pieces, 20_000, 8) {
        for name in ["fill", "href", "class", "style", "data-x", "aria-y", "d"] {
            assert_eq!(
                super::purify_keeps("path", name, &value),
                zonks_html::sanitize::uri_check_keeps("path", name, &super::xml_unescape(&value)),
                "{name}={value:?}"
            );
        }
    }
}

#[test]
fn tag_names_end_where_characters_end_them() {
    let by_chars = |tag: &str| {
        let t = tag[1..].strip_prefix('/').unwrap_or(&tag[1..]);
        let len = t.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(t.len());
        t[..len].to_owned()
    };
    let mut tags: Vec<String> = (0..128u8).map(|b| format!("<a{}b>", char::from(b))).collect();
    tags.extend((0..128u8).map(|b| format!("</{}x", char::from(b))));
    tags.extend(["<a\u{85}b>", "<a\u{a0}b>", "<é\u{2000}x", "<aé b>", "<a\u{3000}", "<", "</"].map(str::to_owned));
    for tag in tags {
        assert_eq!(super::tag_name(&tag).1, by_chars(&tag), "{tag:?}");
    }
}

#[test]
fn simple_start_tags_read_as_the_general_scan_reads_them() {
    let pieces = [
        "<", "g", "a", "x:y", "data-q", " ", "\t", "\n", "\u{b}", "=", "\"", "'", ">", "/", "é", "1", "&amp;", "<!--", "]]>",
    ];
    let mut checked = 0;
    for body in pieces_strings(&pieces, 50_000, 14) {
        let svg = format!("<{body}");
        let mut fast = vec![];
        let Some(end) = super::simple_start_tag(&svg, 0, &mut fast) else {
            continue;
        };
        checked += 1;
        assert_eq!(end, super::tag_end(svg.as_bytes(), 0), "{svg:?}");
        let tag = &svg[..end];
        let mut general = vec![];
        assert!(super::read_attributes(tag, super::tag_name(tag).1, &mut general).is_some(), "{svg:?}");
        assert_eq!(fast, general, "{svg:?}");
    }
    assert!(checked > 500, "{checked}");
    // The tree's own form.
    let svg = r#"<path d="M 0 0" class='x' style="a: &quot;b&quot;" data-x="1>2"/>"#;
    assert!(super::simple_start_tag(svg, 0, &mut vec![]).is_none());
    let svg = r#"<path d="M 0 0" style="a: &quot;b&quot;" data-x="1>2'"/>tail"#;
    assert_eq!(super::simple_start_tag(svg, 0, &mut vec![]), Some(svg.len() - 4));
}

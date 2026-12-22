use super::Dom;

#[test]
fn attribute_whitespace_is_written_as_character_references() {
    let mut dom = Dom::new("svg");
    let g = dom.append(Dom::ROOT, "g");
    dom.attr(g, "data-label", "a\tb\nc\rd & e");
    dom.attr(g, "id", "plain");
    let out = dom.document(Dom::ROOT, true).to_string();
    assert_eq!(out, "<svg><g data-label=\"a&#9;b&#10;c&#13;d &amp; e\" id=\"plain\"></g></svg>");
}

#[test]
fn the_root_binds_xlink_when_an_attribute_uses_it() {
    let mut dom = Dom::new("svg");
    dom.attr(Dom::ROOT, "id", "d");
    let a = dom.append(Dom::ROOT, "a");
    dom.attr(a, "xlink:href", "https://a.test");
    dom.attr(a, "style", "a:\t1");
    dom.append_raw(a, "<g x=\"1\n2\"></g>".into());
    assert_eq!(
        dom.markup(Dom::ROOT),
        "<svg xmlns:xlink=\"http://www.w3.org/1999/xlink\" id=\"d\"><a xlink:href=\"https://a.test\" style=\"a:&#9;1\"><g x=\"1&#10;2\"></g></a></svg>"
    );

    // In verbatim markup: attribute names of tags, not text or values.
    let mut dom = Dom::new("svg");
    dom.append_raw(Dom::ROOT, "<g data-x=\"xlink:a\">xlink:b<!-- <a xlink:c=\"\"> --></g>".into());
    assert!(!dom.uses_xlink(Dom::ROOT));
    dom.append_raw(Dom::ROOT, "<image\nxlink:href=\"#i\"></image>".into());
    assert!(dom.uses_xlink(Dom::ROOT));
    assert!(dom.markup(Dom::ROOT).starts_with("<svg xmlns:xlink="));
}

#[test]
fn verbatim_markup_writes_attribute_whitespace_as_references() {
    let mut dom = Dom::new("svg");
    dom.append_raw(Dom::ROOT, "<path d=\"M0\n0\">a\nb</path>".into());
    assert_eq!(dom.markup(Dom::ROOT), "<svg><path d=\"M0&#10;0\">a\nb</path></svg>");
}

#[test]
fn nodes_move_and_list_in_document_order() {
    let mut dom = Dom::new("svg");
    let g = dom.append(Dom::ROOT, "g");
    let a = dom.append(g, "a");
    let c = dom.append(a, "circle");
    let r = dom.detached("rect");
    dom.adopt(g, r);
    dom.attr(a, "href", "#");

    assert_eq!(dom.descendants(Dom::ROOT), [g, a, c, r]);
    assert_eq!(
        dom.markup(Dom::ROOT),
        "<svg><g><a href=\"#\"><circle></circle></a><rect></rect></g></svg>"
    );
    let at = dom.attr_index(c, "x");
    assert_eq!(at, None);
    dom.attr(c, "r", "1");
    dom.attr_at(c, 0, "cx", "0");
    dom.attr_at(c, 2, "aria-label", "a<b");
    assert_eq!(dom.markup(c), "<circle cx=\"0\" r=\"1\" aria-label=\"a&lt;b\"></circle>");
}

#[test]
fn text_nodes_and_fragments() {
    use super::Fragment;
    let mut fragment = Fragment::new();
    let t = fragment.append_with(Fragment::ROOT, "text", &[("x", "1\n2")]);
    fragment.append_text(t, "a<\n\u{b6}");
    let tspan = fragment.append(t, "tspan");
    fragment.append_text(tspan, "\u{b6}&");
    fragment.append_raw(Fragment::ROOT, "<path d=\"M0\n0\"></path>".into());
    assert_eq!(
        fragment.markup(),
        "<text x=\"1\n2\">a&lt;\n\u{b6}<tspan>\u{b6}&amp;</tspan></text><path d=\"M0\n0\"></path>"
    );
    let mut dom = Dom::new("svg");
    let g = dom.append(Dom::ROOT, "g");
    dom.append_fragment(g, &fragment);
    dom.append_fragment(g, &fragment);
    assert_eq!(dom.children(g).len(), 4);
    let copy = "<text x=\"1&#10;2\">a&lt;\n\u{b6}<tspan>\u{b6}&amp;</tspan></text><path d=\"M0&#10;0\"></path>";
    assert_eq!(dom.markup(g), format!("<g>{copy}{copy}</g>"));
    // Text nodes and verbatim markup are not elements.
    assert_eq!(dom.descendants(g).len(), 4);
}

#[test]
fn known_names_are_sorted_and_borrowed() {
    assert!(super::KNOWN_NAMES.windows(2).all(|w| w[0].as_bytes() < w[1].as_bytes()));
    for name in super::KNOWN_NAMES {
        assert!(matches!(super::intern(name), std::borrow::Cow::Borrowed(n) if n == *name));
    }
    for name in ["data-unknown", "", "xlink:hre", "rectx", "X"] {
        assert!(matches!(super::intern(name), std::borrow::Cow::Owned(n) if n == name));
    }
}

#[test]
fn copied_and_replaced_xlink_uses_bind_the_prefix() {
    // From a fragment's attribute.
    let mut fragment = super::Fragment::new();
    let a = fragment.append(super::Fragment::ROOT, "a");
    fragment.attr(a, "xlink:href", "#x");
    let mut dom = Dom::new("svg");
    assert!(!dom.uses_xlink(Dom::ROOT));
    dom.append_fragment(Dom::ROOT, &fragment);
    assert!(dom.uses_xlink(Dom::ROOT));
    // From verbatim markup a replacement completes.
    let mut dom = Dom::new("svg");
    let g = dom.append(Dom::ROOT, "g");
    dom.append_raw(g, "<image ID:href=\"#i\"></image>".into());
    assert!(!dom.uses_xlink(Dom::ROOT));
    dom.replace_text(g, "ID", "xlink");
    assert!(dom.uses_xlink(Dom::ROOT));
    // An attribute set in place.
    let mut dom = Dom::new("svg");
    let u = dom.append(Dom::ROOT, "use");
    dom.attr_at(u, 0, "xlink:href", "#u");
    assert!(dom.uses_xlink(Dom::ROOT));
}

/// `css_value` as it was when it returned owned values through
/// `css_color`: the borrowed version decides and spells alike.
#[test]
fn css_value_decides_as_the_owned_version_did() {
    fn owned(name: &str, value: &str) -> Option<String> {
        let v = value.trim();
        if matches!(name, "stroke" | "fill" | "color") {
            if v == "none" {
                return Some(v.to_owned());
            }
            return crate::theme::classes::css_color(v);
        }
        super::css_value(name, value).map(str::to_owned)
    }
    let values = [
        "",
        " ",
        "none",
        " none\t",
        "red",
        " #ff0000 ",
        "\u{a0}red\u{a0}",
        "\u{2003}#fff\n",
        "\x0c#abc\r",
        "rgb(1, 2, 3)",
        "rgba(1 2 3 / 50%)",
        "rgb(1 2 3 4)",
        "hsl(120deg, 50%, 25%)",
        "hwb(1 2% 3%)",
        "Tomato",
        "url(#x)",
        "red;fill:blue",
        "\u{85}blue\u{85}",
        "\u{feff}red",
    ];
    for name in ["stroke", "fill", "color"] {
        for value in values {
            assert_eq!(super::css_value(name, value).map(str::to_owned), owned(name, value), "{name}: {value:?}");
        }
    }
}

/// Attributes and declarations set on several elements in turn (their runs
/// move), inserted, removed and copied keep each element's own order.
#[test]
fn interleaved_attributes_keep_their_order() {
    let mut dom = Dom::new("svg");
    let a = dom.append(Dom::ROOT, "g");
    let b = dom.append(Dom::ROOT, "g");
    dom.attr(a, "id", "a");
    dom.attr(b, "id", "b");
    dom.attr_num(a, "x", 1.5);
    dom.style(b, "fill", Some("red")).unwrap();
    dom.attr(b, "y", "2");
    dom.style(a, "stroke", Some("none")).unwrap();
    dom.style(b, "opacity", Some("0.5")).unwrap();
    dom.attr(a, "id", "a2");
    dom.attr_at(a, 0, "class", "first");
    dom.attr_at(b, 1, "class", "middle");
    dom.attr(a, "z", "3");
    dom.remove_attr(a, "x");
    dom.style(b, "fill", None).unwrap();
    dom.style(b, "stroke", Some("blue")).unwrap();
    let c = dom.duplicate_after(b);
    dom.attr(c, "id", "c");
    dom.attr(b, "w", "4");
    dom.attr_num(c, "n", f64::NAN);
    assert_eq!(dom.attr_index(a, "z"), Some(2));
    assert_eq!(dom.get_attr(b, "y"), Some("2"));
    assert_eq!(
        dom.markup(Dom::ROOT),
        "<svg><g class=\"first\" id=\"a2\" z=\"3\" style=\"stroke: none;\"></g>\
         <g id=\"b\" class=\"middle\" y=\"2\" w=\"4\" style=\"opacity: 0.5; stroke: blue;\"></g>\
         <g id=\"c\" class=\"middle\" y=\"2\" n=\"NaN\" style=\"opacity: 0.5; stroke: blue;\"></g></svg>"
    );
}

/// `style` with its memo of checked values keeps exactly what checking
/// each value afresh keeps, through hits, misses and evictions.
#[test]
fn checked_style_values_decide_as_a_fresh_check() {
    let names = ["font-family", "font-size", "fill", "stroke", "color", "opacity", "font-weight"];
    let values = [
        "Arial",
        " 'trebuchet ms', verdana ",
        "a;b",
        "\"x;y\"",
        r"a\;b",
        "16px",
        " 16px ",
        "16.0px",
        "16",
        "red",
        " #fff ",
        "none",
        "bogus(",
        "0.5",
        "bold",
        "",
        " ",
        "\u{a0}red",
        "sans-serif",
    ];
    let mut dom = Dom::new("svg");
    // Many passes in different orders, more distinct values than the memo holds.
    for pass in 0..4 {
        for (i, name) in names.iter().enumerate() {
            for j in 0..values.len() {
                let value = values[(j * (pass + 1) + i) % values.len()];
                let g = dom.append(Dom::ROOT, "g");
                dom.style(g, name, Some(value)).unwrap();
                let expected = match super::style_value(name, value) {
                    Some(kept) => format!("<g style=\"{}\"></g>", super::escape_attribute(&format!("{name}: {kept};"))),
                    None => "<g></g>".to_owned(),
                };
                assert_eq!(dom.markup(g), expected, "{name}: {value:?}");
            }
        }
    }
    // The memo is the tree's: a value kept earlier is kept on later elements
    // with its own declarations intact.
    let g = dom.append(Dom::ROOT, "g");
    dom.style(g, "fill", Some(" red ")).unwrap();
    dom.style(g, "fill", Some("bogus(")).unwrap();
    dom.style(g, "stroke", Some("none")).unwrap();
    assert_eq!(dom.markup(g), "<g style=\"fill: red; stroke: none;\"></g>");
}

/// The writer's checks ([`Dom::document`]) decide as the scan of the
/// written document does: a document the writer passes is one
/// `scan_attributes` (with the URI check) keeps as it is, and
/// `xml_output` gives the same bytes (or fails the same way) whether the
/// writer passed it or not. Generated trees: element and attribute names
/// the scan reads differently from the tree (prefixes, namespace
/// declarations, duplicates through prefixes, names XML cannot hold, void
/// elements), values the URI check removes, and verbatim markup that leaves
/// tags, comments or elements open or closes its ancestors.
#[test]
fn the_writers_checks_decide_as_the_scan_of_the_written_document() {
    use crate::output::{Rendered, scan_attributes, xml_output};
    let tags = [
        "svg",
        "g",
        "a",
        "br",
        "img",
        "foreignObject",
        "p:q",
        "x:y",
        "1g",
        "é",
        "g g",
        "g>",
        "use",
        "text",
    ];
    let names = [
        "id",
        "href",
        "xlink:href",
        "xmlns",
        "xmlns:p",
        "xmlns:q",
        "xmlns:xlink",
        "xmlns:xml",
        "xmlns:xmlns",
        "xmlns:",
        "p:x",
        "q:x",
        "x",
        "xml:lang",
        "style",
        "data-\u{d7}",
        "a b",
        "fill",
        "class",
        "1x",
        "p:",
        ":x",
        "value",
        "a\"b",
        "a=b",
        "stroke",
        "xlink:x",
        "data-x",
    ];
    let values = [
        "",
        "red",
        " red ",
        "foo:bar",
        "javascript:alert(1)",
        " javascript:x",
        "java\tscript:x",
        "urn:p",
        "urn:q",
        "http://www.w3.org/XML/1998/namespace",
        "http://www.w3.org/2000/xmlns/",
        "http://www.w3.org/1999/xlink",
        "&amp;",
        "&#106;avascript:x",
        "a\tb\nc",
        "x\u{1}y",
        "data:image/png;base64,AA",
        "data:text/html,x",
        "#f00",
        "<",
        "\"q\"",
        "it's",
        "stroke:foo:bar",
        "\u{feff}x:y",
    ];
    let raws = [
        "<g></g>",
        "<g>",
        "</g>",
        "</a>",
        "</svg>",
        "<!-- x",
        "<!--c-->",
        "<!-->",
        "<path p:x=\"1\"/>",
        "<a href=\"javascript:x\"></a>",
        "<g xmlns:p=\"urn:p\"><g p:x=\"1\"/></g>",
        "<g xmlns:p=\"urn:p\">",
        "<br>",
        "<",
        "text",
        "<g a='1>'>",
        "<g a=\"1",
        "<?pi?>",
        "<?pi",
        "<![CDATA[ <x> ]]>",
        "<g\tb=\"\n\"></g>",
        "<use xlink:href=\"#a\"/>",
        "<g fill=\"foo:bar\"/>",
        "<g x=\"1\" x=\"2\"/>",
        "<g =\"1\"/>",
        "<g ",
        "<g x",
        "<g a='",
        "<!--",
        "<![CDATA[",
        "<g xmlns:p=\"urn:p\"><br xmlns:q=\"urn:q\">",
        "</br>",
    ];
    let texts = ["a<b", "x\u{0}", "&", "]]>"];
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut next = move |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let (mut passed, mut scanned) = (0, 0);
    for case in 0..30_000 {
        let mut dom = Dom::new(if next(4) == 0 { tags[next(tags.len())] } else { "svg" });
        let mut elements = vec![Dom::ROOT];
        for _ in 0..next(12) {
            let at = elements[next(elements.len())];
            match next(10) {
                0..=1 => elements.push(dom.append(at, tags[next(tags.len())])),
                2 => {
                    // A declaring element (a void one, or not) with a child
                    // using its prefix.
                    let parent = dom.append(at, ["br", "img", "g", "a"][next(4)]);
                    dom.attr(parent, ["xmlns:p", "xmlns:q"][next(2)], ["urn:p", "urn:q"][next(2)]);
                    let child = dom.append(parent, "g");
                    dom.attr(child, ["p:x", "q:x"][next(2)], "1");
                    elements.extend([parent, child]);
                }
                3..=6 => dom.attr(at, names[next(names.len())], values[next(values.len())]),
                7 => {
                    // Inline styles go through the declaration check.
                    let _ = dom.style(at, ["fill", "stroke", "x", "a:b"][next(4)], Some(values[next(values.len())]));
                }
                8 => {
                    let raw: String = (0..1 + next(2)).map(|_| raws[next(raws.len())]).collect();
                    dom.append_raw(at, raw);
                }
                _ => {
                    if next(2) == 0 {
                        dom.append_text(at, texts[next(texts.len())]);
                    } else {
                        dom.text(at, texts[next(texts.len())]);
                    }
                }
            }
        }
        let rendered = dom.document(Dom::ROOT, case % 2 == 0);
        let svg = rendered.to_string();
        if rendered.checked {
            passed += 1;
            assert!(
                matches!(scan_attributes(&svg, true), (std::borrow::Cow::Borrowed(_), false)),
                "the writer passed what the scan changes: {svg:?}"
            );
        } else {
            scanned += 1;
        }
        let fast = xml_output(rendered).map_err(|e| e.to_string());
        let full = xml_output(Rendered::text(svg.clone())).map_err(|e| e.to_string());
        assert_eq!(fast, full, "{svg:?}");
    }
    // Both ways are exercised.
    assert!(passed > 3_000 && scanned > 3_000, "{passed} passed, {scanned} scanned");
}

/// The names the writer marks `plain` (the known names without a prefix,
/// but `xmlns`) are XML names the scan reads as written.
#[test]
fn known_names_are_plain_xml_names() {
    for name in super::KNOWN_NAMES.iter().filter(|n| **n != "xmlns" && !n.contains(':')) {
        assert!(crate::output::xml_name(name) && crate::output::simple_attribute_name(name), "{name}");
    }
}

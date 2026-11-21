use super::Dom;

#[test]
fn attribute_whitespace_is_written_as_character_references() {
    let mut dom = Dom::new("svg");
    let g = dom.append(Dom::ROOT, "g");
    dom.attr(g, "data-label", "a\tb\nc\rd & e");
    dom.attr(g, "id", "plain");
    let mut out = String::new();
    dom.serialize(Dom::ROOT, &mut out);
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

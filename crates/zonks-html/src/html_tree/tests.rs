use super::*;

fn body_html(html: &str) -> String {
    let tree = Tree::parse_document_bounded(html, usize::MAX).unwrap();
    inner_html(&tree, tree.body().unwrap())
}

#[test]
fn builds_trees_as_the_html_parser_does() {
    // The parser closes a paragraph at a nested one, and a stray `</p>`
    // inserts an empty paragraph (the scratch golden of medium2).
    assert_eq!(
        body_html("<p><span id=\"g\"><p dir=\"ltr\">a</p><p>b</p></span></p>"),
        "<p><span id=\"g\"></span></p><p dir=\"ltr\">a</p><p>b</p><p></p>"
    );
    // Attributes keep source order; the first duplicate wins.
    assert_eq!(body_html("<b z=1 a=2 z=3>x"), "<b z=\"1\" a=\"2\">x</b>");
    // Misnested formatting elements (adoption agency).
    assert_eq!(body_html("<b>1<i>2</b>3</i>"), "<b>1<i>2</i></b><i>3</i>");
    // Scripting disabled: `noscript` content is markup.
    assert_eq!(body_html("a<noscript><b>x</b></noscript>"), "a<noscript><b>x</b></noscript>");
    let tree = Tree::parse_fragment("<p>a</p>b", "span");
    assert_eq!(inner_html(&tree, tree.fragment_root()), "<p>a</p>b");
}

/// Feeding the document in chunks (each ending before a `<`) builds the
/// tree a single feed builds, also with references, line breaks and
/// unterminated tags at the chunk boundaries.
#[test]
fn bounded_parsing_matches_a_single_feed() {
    for html in [
        "a &amp<b>x</b>&lt",
        "a\r<br>\r\n<i>é</i>&#x41<s>&notin</s>",
        "<b x='<'>y</b><i",
        "<p><b>1<p>2</b>3",
        "é<",
    ] {
        let whole = html5ever::parse_document(Sink::new(), options()).one(html);
        assert_eq!(body_html(html), inner_html(&whole, whole.body().unwrap()), "{html}");
    }
}

#[test]
fn bounded_parsing_stops_at_the_node_budget() {
    assert!(Tree::parse_document_bounded("<b>x</b>", 8).is_ok());
    assert!(Tree::parse_document_bounded(&"<b>x</b>".repeat(10), 8).is_err());
}

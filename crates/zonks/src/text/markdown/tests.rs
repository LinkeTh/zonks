use super::*;

fn text(s: &str) -> Inline {
    Inline::Text(s.into())
}

#[test]
fn paragraphs_keep_their_source_text() {
    assert_eq!(
        parse("a &amp; b **bo*ld*** <b>h</b>\n  next"),
        [Block::Paragraph(vec![
            text("a &amp; b "),
            Inline::Strong(vec![text("bo"), Inline::Em(vec![text("ld")])]),
            text(" "),
            Inline::Html("<b>".into()),
            text("h"),
            Inline::Html("</b>".into()),
            text("\n  next"),
        ])]
    );
    // Escapes, code, links, strikethrough and hard breaks.
    assert_eq!(
        parse("\\*c\\* ~~d~~ `c` [l](u)  \nx\r\ny"),
        [Block::Paragraph(vec![
            Inline::Escape("*".into()),
            text("c"),
            Inline::Escape("*".into()),
            text(" "),
            Inline::Other("~~d~~".into()),
            text(" "),
            Inline::Other("`c`".into()),
            text(" "),
            Inline::Other("[l](u)".into()),
            Inline::Other("  \n".into()),
            text("x\ny"),
        ])]
    );
    // An escape inside emphasis; a backslash a code span ends with.
    assert_eq!(
        parse("*\\*a* `x\\`b"),
        [Block::Paragraph(vec![
            Inline::Em(vec![Inline::Escape("*".into()), text("a")]),
            text(" "),
            Inline::Other("`x\\`".into()),
            text("b"),
        ])]
    );
}

#[test]
fn other_blocks_keep_their_source() {
    assert_eq!(
        parse("# h\n<div>x</div>\n\n[r]: /u\n\n- a\n\npara"),
        [
            Block::Other("# h\n".into()),
            Block::Html("<div>x</div>\n".into()),
            Block::Other("[r]: /u\n\n".into()),
            Block::Other("- a\n\n".into()),
            Block::Paragraph(vec![text("para")]),
        ]
    );
    assert!(parse("").is_empty());
}

#[test]
fn bare_urls_and_emails_are_links() {
    let other = |s: &str| Inline::Other(s.into());
    let para = |s: &str| match &parse(s)[..] {
        [Block::Paragraph(inlines)] => inlines.clone(),
        blocks => panic!("{blocks:?}"),
    };
    assert_eq!(
        para("see https://example.com now"),
        [text("see "), other("https://example.com"), text(" now")]
    );
    // Trailing punctuation, a reference and an unclosed `(` stay text; a
    // closed group stays in the link.
    assert_eq!(para("www.a.org/x)."), [other("www.a.org/x"), text(").")]);
    assert_eq!(para("http://a.b/c_(d)"), [other("http://a.b/c_(d)")]);
    assert_eq!(para("http://a.b&amp;"), [other("http://a.b"), text("&amp;")]);
    assert_eq!(para("ftp://a(b"), [other("ftp://a"), text("(b")]);
    // A scheme in capitals only where a token starts; inside words too.
    assert_eq!(para("HTTP://a.b x HTTP://c.d"), [other("HTTP://a.b"), text(" x HTTP://c.d")]);
    assert_eq!(para("xwww.a.b"), [text("x"), other("www.a.b")]);
    // Emails: the local part from the narrow characters before the `@`.
    assert_eq!(para("mail a!b@c.de, or"), [text("mail a!"), other("b@c.de"), text(", or")]);
    assert_eq!(para("a@b.cd- x@y z@w.v"), [other("a@b.c"), text("d- x@y "), other("z@w.v")]);
    assert_eq!(para("no www. or http:// here"), [text("no www. or http:// here")]);
    assert_eq!(para("http://a.b... x.y@z.com"), [other("http://a.b"), text("... "), other("x.y@z.com")]);
}

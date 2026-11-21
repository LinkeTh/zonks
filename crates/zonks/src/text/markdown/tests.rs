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

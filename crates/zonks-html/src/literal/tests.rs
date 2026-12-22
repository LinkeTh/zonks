use super::*;

fn label(markup: &str) -> (String, bool) {
    let (out, literal) = literal_markup(markup, Markup::Label, false);
    (out.into_owned(), literal.tags)
}

#[test]
fn keeps_the_drawn_tags() {
    for kept in [
        "<b>b</b><strong>s</strong><i>i</i><em>e</em><u>u</u><ins>n</ins>",
        "<s>s</s><strike>k</strike><del>d</del><sub>2</sub><sup>3</sup>",
        "a<br>b<br/>c</br>d<BR />e",
        "<b class=x width=3>attributes are read past</b>",
        "<a href=\"https://x.org\" title='a>b'>link</a>",
        "<span style=\"color:red\">r</span>",
        "<i class='fa fa-car'></i>",
    ] {
        assert_eq!(label(kept), (kept.to_owned(), false), "{kept}");
    }
}

#[test]
fn draws_every_other_tag_as_written() {
    assert_eq!(label("List<T>"), ("List&lt;T>".to_owned(), true));
    assert_eq!(
        label("<div>x</div> <code>c</code> <p>p</p>"),
        ("&lt;div>x&lt;/div> &lt;code>c&lt;/code> &lt;p>p&lt;/p>".to_owned(), true)
    );
    assert_eq!(
        label("<script>alert(1)</script><!-- c -->"),
        ("&lt;script>alert(1)&lt;/script>&lt;!-- c -->".to_owned(), true)
    );
    // A formatting name must end at white space, `/` or `>`.
    assert_eq!(label("<bx>").0, "&lt;bx>");
    assert_eq!(label("<b").0, "&lt;b");
    assert_eq!(label("<b x<i>").0, "&lt;b x<i>");
    // One link at a time; a stray `</a>` is text.
    assert_eq!(label("<a href=x><a href=y>z</a></a>").0, "<a href=x>&lt;a href=y>z</a>&lt;/a>");
    // Images only with `imageLabels`.
    assert_eq!(label("<img src=x>").0, "&lt;img src=x>");
    assert_eq!(literal_markup("<img src=x>", Markup::Label, true).0, "<img src=x>");
    // Plain comparisons are text either way.
    assert_eq!(label("a < b"), ("a &lt; b".to_owned(), false));
}

#[test]
fn internal_markup_keeps_paragraphs_and_code() {
    let (out, literal) = literal_markup("<p>a <code>c</code></p><div>", Markup::Internal, false);
    assert_eq!(out, "<p>a <code>c</code></p>&lt;div>");
    assert!(literal.tags);
}

#[test]
fn decodes_mermaid_13_references_only() {
    assert_eq!(
        label("&amp; &lt; &copy; &check; &vert; &#35; &#x41 &#65;").0,
        "&amp; &lt; &copy; &check; &vert; &#35; &#x41 &#65;"
    );
    // Unknown names are text.
    assert_eq!(label("&alpha; &bogus; &notanentity;").0, "&amp;alpha; &amp;bogus; &amp;notanentity;");
    // Legacy names without `;`, also as a word's start.
    assert_eq!(label("&copy &copyright &amp").0, "&copy; &copy;right &amp;");
    // A non-legacy name needs its `;`.
    assert_eq!(label("&check").0, "&amp;check");
    assert_eq!(label("& &# &;").0, "& &# &;");
    // Nothing to read borrows.
    assert!(matches!(literal_markup("plain", Markup::Label, false).0, Cow::Borrowed(_)));
}

#[test]
fn reads_one_mermaid_13_reference() {
    for (after, read) in [
        ("amp; x", Some((4, "&"))),
        ("num;", Some((4, "#"))),
        ("num", None),
        ("#35; x", Some((4, "#"))),
        ("#35 x", Some((3, "#"))),
        ("#x41;", Some((5, "A"))),
        // A legacy name needs no `;`, and leaves one after a longer word.
        ("copy x", Some((4, "©"))),
        ("copyright;", Some((4, "©"))),
        ("alpha;", None),
        ("#;", None),
        (" b", None),
        ("", None),
    ] {
        assert_eq!(decoded_reference(after), read.map(|(len, c)| (len, c.to_owned())), "{after:?}");
    }
}

#[test]
fn written_breaks_break_outside_math() {
    assert_eq!(with_written_breaks("a\\nb\\Nc"), "a<br>b<br>c");
    assert_eq!(with_written_breaks("$$a \\neq b$$ x\\ny"), "$$a \\neq b$$ x<br>y");
    // An unclosed `$$` is no math.
    assert_eq!(with_written_breaks("$$\\n"), "$$<br>");
    assert_eq!(with_written_breaks("a\\tb \\"), "a\\tb \\");
    assert!(matches!(with_written_breaks("plain"), Cow::Borrowed(_)));
}

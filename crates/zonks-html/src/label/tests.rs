use super::*;

/// [`super::sanitize_markup`] under the default link policy.
fn sanitize_markup(dirty: &str) -> Result<String, SanitizeError> {
    super::sanitize_markup(dirty, &Value::Null)
}

/// [`super::parsed_markup`] under the default link policy.
fn parsed_markup(dirty: &str) -> Result<String, SanitizeError> {
    super::parsed_markup(dirty, &Value::Null)
}

fn ok(dirty: &str) -> String {
    sanitize_markup(dirty).unwrap_or_else(|e| panic!("{dirty}: {e}"))
}

#[test]
fn keeps_the_label_subset() {
    assert_eq!(ok("plain & < text"), "plain &amp; &lt; text");
    // An unterminated tag at the end is dropped (the tokenizer emits none).
    assert_eq!(ok("a <b"), "a ");
    assert_eq!(ok("no markup &amp; at all"), "no markup &amp; at all");
    assert_eq!(ok("a<br>b<br/>c</br>"), "a<br>b<br>c<br>");
    assert_eq!(ok("<11"), "&lt;11");
    assert_eq!(ok("<b>x"), "<b>x</b>");
    assert_eq!(ok("x</b>y"), "xy");
    assert_eq!(ok("<STRONG>a</strong>"), "<strong>a</strong>");
    assert_eq!(
        ok("<b>b</b><i>i</i><u>u</u><s>s</s><em>e</em><del>d</del><sup>1</sup><sub>2</sub>"),
        "<b>b</b><i>i</i><u>u</u><s>s</s><em>e</em><del>d</del><sup>1</sup><sub>2</sub>"
    );
    // The parser repairs paragraphs and misnesting; a stray `</p>` before
    // any content is ignored (document parsing), later it is a paragraph.
    assert_eq!(ok("<p>a<p>b"), "<p>a</p><p>b</p>");
    assert_eq!(ok("</p>"), "");
    assert_eq!(ok("a</p>b"), "a<p></p>b");
    assert_eq!(ok("<b><i>x</b></i>"), "<b><i>x</i></b>");
    // Leading white space is kept.
    assert_eq!(ok(" \n<b>x</b>"), " \n<b>x</b>");
    // Global attributes, trimmed.
    assert_eq!(
        ok("<span title=' padded ' class='a b-c _d' id='x1' dir='ltr' lang='en-GB' data-x='1' aria-label='l'>x</span>"),
        "<span title=\"padded\" class=\"a b-c _d\" id=\"x1\" dir=\"ltr\" lang=\"en-GB\" data-x=\"1\" aria-label=\"l\">x</span>"
    );
    assert_eq!(
        ok("<span style='color: #f00; background: rgb(1, 2, 3) !important; --x: 1; font-size:'>x</span>"),
        "<span style=\"color: #f00; background: rgb(1, 2, 3) !important; --x: 1; font-size:\">x</span>"
    );
    assert_eq!(
        ok("<p style='line-height:1.38;margin-top:0pt;margin-bottom:12pt;'>x</p>"),
        "<p style=\"line-height:1.38;margin-top:0pt;margin-bottom:12pt;\">x</p>"
    );
    // Links and images through the link policy.
    assert_eq!(
        ok("<a href=' https://x.org/a?b=1&amp;c ' target=_blank>x</a>"),
        "<a href=\"https://x.org/a?b=1&amp;c\" target=\"_blank\">x</a>"
    );
    assert_eq!(ok("<a href='#frag'>x</a>"), "<a href=\"#frag\">x</a>");
    assert_eq!(
        ok("<img src='https://mermaid.js.org/logo.svg' alt='logo' width=20 height='10px'> t"),
        "<img src=\"https://mermaid.js.org/logo.svg\" alt=\"logo\" width=\"20\" height=\"10px\"> t"
    );
    // Values that only look like markup stay text.
    assert_eq!(ok("<span title='a-->b'>x</span>"), "<span title=\"a--&gt;b\">x</span>");
    for kept in ["<b>&lt;i</b>", "<p>&lt;11</p>", "<b>&lt;/x</b> <i>&lt;!a</i>"] {
        assert_eq!(ok(kept), kept);
    }
}

/// Attributes outside the subset are removed (as DOMPurify removes what it
/// does not allow), links the policy refuses too.
#[test]
fn removes_attributes_outside_the_subset() {
    for (dirty, clean) in [
        ("<img src=x onerror=alert(1)>", "<img src=\"x\">"),
        ("<b onclick='alert(1)' ONMOUSEOVER=x>x</b>", "<b>x</b>"),
        ("<span srcdoc='<script>x</script>'>x</span>", "<span>x</span>"),
        ("<span xlink:href='javascript:x'>x</span>", "<span>x</span>"),
        ("<span href='javascript:x' src='x' formaction='x'>x</span>", "<span>x</span>"),
        ("<s mssk-yfag-sd-deei='10,0' is='x'>z</s>", "<s>z</s>"),
        ("<a href='javascript:alert(1)'>x</a>", "<a>x</a>"),
        ("<a href='JaVaScRiPt&colon;alert(1)'>x</a>", "<a>x</a>"),
        ("<a href='java&#x09;script:alert(1)'>x</a>", "<a>x</a>"),
        ("<a href='&#106;avascript:alert(1)'>x</a>", "<a>x</a>"),
        ("<a href='%6A%61vascript:alert(1)'>x</a>", "<a>x</a>"),
        ("<a href='data:text/html,<script>x</script>'>x</a>", "<a>x</a>"),
        ("<a href='vbscript:msgbox(1)'>x</a>", "<a>x</a>"),
        ("<img src='javascript:alert(1)'>", "<img>"),
        ("<img src='data:image/svg+xml,<svg onload=alert(1)>'>", "<img>"),
        ("<img src='DATA:IMAGE/SVG+XML,<svg onload=alert(1)>'>", "<img>"),
        // The URL parser removes tabs and line breaks: still SVG.
        ("<img src='data:image/s\tvg+xml,<svg onload=alert(1)>'>", "<img>"),
        ("<img src='data:image/s&#10;vg+xml,<svg/>'>", "<img>"),
        ("<img src='data:\rimage/svg+xml,<svg/>'>", "<img>"),
        // Only the raster allowlist: other or missing types are refused.
        ("<img src='data:image/x-svg,<svg/>'>", "<img>"),
        ("<img src='data:image/;base64,AAAA'>", "<img>"),
        ("<img src='data:image/pngx;base64,AAAA'>", "<img>"),
        ("<img src='data:text/html,<script>x</script>'>", "<img>"),
        // DOMPurify keeps `data:` URIs on images: raster types stay (no SVG).
        ("<img src='data:image/png;base64,AAAA'>", "<img src=\"data:image/png;base64,AAAA\">"),
        ("<img src=' DATA:image/jpeg;base64,AAAA'>", "<img src=\"DATA:image/jpeg;base64,AAAA\">"),
    ] {
        assert_eq!(ok(dirty), clean, "{dirty}");
    }
}

/// Elements of unknown names are unwrapped as DOMPurify unwraps them: the
/// element and its attributes go, its children stay (checked as usual) in
/// the formatting context the HTML parser gives them.
#[test]
fn unwraps_unknown_elements() {
    for (dirty, clean) in [
        // Mermaid's huge1 dev diagram.
        ("p 7<atbsuf>3 0 wsikuib", "p 73 0 wsikuib"),
        ("a<foo>b</foo>c", "abc"),
        // Unclosed: it extends to the end of its parent.
        ("<b>a<foo>b</b>c", "<b>ab</b>c"),
        ("a<foo>b", "ab"),
        // A stray end tag is ignored.
        ("a</foo>b", "ab"),
        // Nested and misnested.
        ("<foo><bar>a</bar>b</foo>", "ab"),
        ("<foo>a<bar>b</foo>c</bar>d", "abcd"),
        ("<foo><foo>a</foo>b</foo>c", "abc"),
        // Inside and around formatting elements.
        ("<b><foo>a</foo></b>", "<b>a</b>"),
        ("<foo><b>a</b></foo>", "<b>a</b>"),
        ("<b>a<foo>b</b>c</foo>d", "<b>ab</b>cd"),
        ("<i><foo>a<b>b</i>c</b>", "<i>a<b>b</b></i><b>c</b>"),
        ("<foo><p>a</p>b</foo>", "<p>a</p>b"),
        ("<p>a<foo>b<p>c", "<p>ab</p><p>c</p>"),
        // Attributes go with the element, whatever their values.
        (
            "<foo onclick=alert(1) style='background:url(javascript:x)' href=javascript:x>a</foo>",
            "a",
        ),
        ("<foo title='<script>x</script>'>a</foo>", "a"),
        ("<foo><img src=x onerror=alert(1)></foo>", "<img src=\"x\">"),
        // Custom-element-like names and other names the tokenizer accepts.
        ("<x-custom is=x>a</x-custom>", "a"),
        ("<my-element-2>a</my-element-2>", "a"),
        ("<a:b>a</a:b>", "a"),
        ("<atbsuf/>a", "a"),
        // Case-insensitive, as tag names are.
        ("<FoO>a</fOo>", "a"),
        ("<ATBSUF>a", "a"),
        // Text stays text: escaped markup and references.
        ("<foo>&lt;script&gt;</foo>", "&lt;script&gt;"),
        ("<foo>&amp;</foo>", "&amp;"),
        ("<foo></foo>", ""),
        // Controls pass: the SVG output writes them as U+FFFD.
        ("<foo>&#1;</foo>", "\u{1}"),
    ] {
        assert_eq!(ok(dirty), clean, "{dirty}");
    }
    // The children of unwrapped elements are still checked.
    for bad in ["<foo><div>x</div></foo>", "<foo><script>x</script></foo>", "<foo><!-- c --></foo>"] {
        assert!(sanitize_markup(bad).is_err(), "{bad}");
    }
    // Unwrapped elements count against the tag and node limits, not the
    // depth limit (they are not in the output).
    assert!(sanitize_markup(&"<foo>".repeat(MAX_TAGS + 1)).is_err());
    let deep = format!("{}x", "<foo>".repeat(MAX_DEPTH + 1));
    assert_eq!(ok(&deep), "x");
    let mixed = format!("{}x", "<foo><span>".repeat(MAX_DEPTH));
    assert!(sanitize_markup(&mixed).is_ok());
    let mixed = format!("{}x", "<foo><span>".repeat(MAX_DEPTH + 1));
    assert!(sanitize_markup(&mixed).is_err());
    // Idempotent: the sanitized markup sanitizes to itself.
    for dirty in ["<b>a<foo>b</b>c</foo>d", "<foo>&lt;b&gt;</foo>"] {
        let once = ok(dirty);
        assert_eq!(ok(&once), once);
    }
}

/// Every name of DOMPurify's element lists is known, and
/// `FORBID_CONTENTS` is DOMPurify's (fixture extracted by
/// `fixtures/dompurify-elements.cjs`).
#[test]
fn known_elements_cover_dompurify_lists() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("../../fixtures/dompurify-elements.json")).expect("the fixture is JSON");
    assert_eq!(fixture["version"], "3.4.17");
    let names = |key: &str| -> Vec<String> {
        fixture[key]
            .as_array()
            .unwrap_or_else(|| panic!("{key} is a list"))
            .iter()
            .map(|n| n.as_str().expect("a name").to_ascii_lowercase())
            .collect()
    };
    for key in ["html", "svg", "svgFilters", "svgDisallowed", "mathMl", "mathMlDisallowed"] {
        let list = names(key);
        assert!(list.len() > 10, "{key}");
        for name in list {
            assert!(!is_unknown_element(&name), "{key}: {name}");
        }
    }
    let mut forbid = names("FORBID_CONTENTS");
    forbid.sort();
    assert_eq!(forbid, FORBID_CONTENTS);
}

/// Character references are checked where the tree keeps them decoded
/// (text, attribute values of kept elements), not in names or in the
/// attributes of unwrapped elements, which are dropped.
#[test]
fn checks_references_only_where_they_are_kept() {
    for (dirty, clean) in [
        ("<b title='&semi;'>First&semi; second</b>", "<b title=\";\">First; second</b>"),
        ("<foo title='&copy'>x</foo>", "x"),
        ("<foo title='&notanentity;'>x</foo>", "x"),
        ("<foo&copy>x</foo&copy>", "x"),
        ("<foo a&copy=1>x</foo>", "x"),
        ("<b>x</b title='&copy'>", "<b>x</b>"),
        ("<b title='&amp;' title='&copy'>x</b>", "<b title=\"&amp;\">x</b>"),
        ("<foo title='&copy'>&amp;</foo>", "&amp;"),
        // Duplicates are those of the source (names compared with `&`).
        ("<b a&foo=ok a&foo='&copy'>x</b>", "<b>x</b>"),
        ("<b title=ok TITLE='&copy'>x</b>", "<b title=\"ok\">x</b>"),
    ] {
        assert_eq!(ok(dirty), clean, "{dirty}");
    }
    for bad in [
        "<b>&semi</b>",
        "<b>&alpha</b>",
        "<foo title='&copy'>&copy</foo>",
        "<foo>&notanentity;</foo>",
        "<b title='&copy'>x</b>",
        "<foo><b title='&copy'>x</b></foo>",
        "<span onclick='&copy'>x</span>",
        "<foo title='&copy'><b>x &copy</b></foo>",
    ] {
        assert!(sanitize_markup(bad).is_err(), "{bad}");
    }
    // The markers never collide with private-use characters of the source.
    assert_eq!(
        ok("\u{e000}0\u{e000}<foo title='&copy'>&amp;\u{e000}</foo>"),
        "\u{e000}0\u{e000}&amp;\u{e000}"
    );
    assert!(sanitize_markup("\u{e000}0\u{e000}<b title='&copy'>x</b>").is_err());
}

/// Known element names outside the subset (HTML, obsolete HTML, SVG,
/// MathML, DOMPurify's `FORBID_CONTENTS`) fail, in any case; the list is
/// sorted lower case, and every subset and `FORBID_CONTENTS` name is known.
#[test]
fn known_elements_outside_the_subset_fail() {
    assert!(KNOWN_ELEMENTS.windows(2).all(|w| w[0] < w[1]));
    assert!(KNOWN_ELEMENTS.iter().all(|n| !n.chars().any(|c| c.is_ascii_uppercase())));
    for name in ELEMENTS.iter().chain(FORBID_CONTENTS) {
        assert!(!is_unknown_element(name), "{name}");
    }
    for name in KNOWN_ELEMENTS.iter().filter(|n| !ELEMENTS.contains(n)) {
        for dirty in [format!("<{name}>x</{name}>"), format!("x</{name}>")] {
            assert!(sanitize_markup(&dirty).is_err(), "{dirty}");
        }
        let upper = format!("<{}>x", name.to_ascii_uppercase());
        assert!(sanitize_markup(&upper).is_err(), "{upper}");
    }
    for bad in [
        "<image src=x>",
        "<isindex>",
        "<listing>x</listing>",
        "<foreignObject>x</foreignObject>",
        "<annotation-xml>x</annotation-xml>",
        "<font-face>x</font-face>",
        "<selectedcontent>x</selectedcontent>",
        "<foo><svg><foo>x</foo></svg></foo>",
    ] {
        assert!(sanitize_markup(bad).is_err(), "{bad}");
    }
}

/// Everything else outside the subset fails explicitly: known elements
/// (raw text, foreign content, embedding, forms, tables), comments
/// and comment-like tricks, presentational attributes, subset attributes
/// with values outside their rules, active CSS, deep nesting.
#[test]
fn rejects_markup_outside_the_subset() {
    for bad in [
        "<script>alert(1)</script>",
        "<SCRIPT SRC=//x.test/a.js></SCRIPT>",
        "x</script>",
        "<style>*{color:red}</style>",
        "<iframe srcdoc='<script>x</script>'></iframe>",
        "<object data=x></object>",
        "<embed src=x>",
        "<svg onload=alert(1)>",
        "<svg><script>alert(1)</script></svg>",
        "<math><mi xlink:href='javascript:x'>x</mi></math>",
        "<b><svg><a xlink:href='javascript:x'>x</a></svg></b>",
        "<template><script>x</script></template>",
        "<noscript><p title='</noscript><img src=x onerror=alert(1)>'></noscript>",
        "<textarea><b>x</b></textarea>",
        "<xmp><b>x</b></xmp>",
        "<plaintext><b>x",
        "<title>x</title>",
        "<form><button formaction=javascript:x>x</button></form>",
        "<input onfocus=alert(1) autofocus>",
        "<table><td>x</td></table>",
        "<div>x</div>",
        "<!-- c -->",
        "<b><!--</b><img src=x onerror=alert(1)>--></b>",
        "<![CDATA[<script>x</script>]]>",
        "<?xml version='1.0'?><b>x</b>",
        "<!DOCTYPE html><b>x</b>",
        "<b>x\0</b>",
        "a &notanentity; b<br>",
    ] {
        assert!(sanitize_markup(bad).is_err(), "{bad}: {:?}", sanitize_markup(bad));
    }
    // Attribute values outside their rules are dropped, never a failure
    // (Mermaid 13 reads past a drawn tag's attributes).
    for (dirty, clean) in [
        ("<b title='&#1;'>x</b>", "<b>x</b>"),
        ("<span hidden>x</span>", "<span>x</span>"),
        ("<p align=right>x</p>", "<p>x</p>"),
        ("<span width=10 class='a.b'>x</span>", "<span>x</span>"),
        ("<span id='a b' dir='sideways'>x</span>", "<span>x</span>"),
        ("<a href=x target=frame>x</a>", "<a href=\"x\">x</a>"),
        ("<img width=-1 height=1e9>", "<img>"),
        ("<span style='background: url(javascript:alert(1))'>x</span>", "<span>x</span>"),
        ("<span style='color: expression(alert(1))'>x</span>", "<span>x</span>"),
        ("<span style='color: var(--x)'>x</span>", "<span>x</span>"),
        ("<span style='font-size: 99px'>x</span>", "<span>x</span>"),
        ("<span style='color: red; } body { color: blue'>x</span>", "<span>x</span>"),
    ] {
        assert_eq!(ok(dirty), clean, "{dirty}");
    }
    let deep = format!("{}x", "<span>".repeat(MAX_DEPTH + 1));
    assert!(sanitize_markup(&deep).is_err());
    let fine = format!("{}x", "<span>".repeat(MAX_DEPTH));
    assert!(sanitize_markup(&fine).is_ok());
    // Deep nesting fails without overflowing the stack.
    assert!(sanitize_markup(&"<b>".repeat(100_000)).is_err());
}

/// Whether `run(n)` takes about linear time: the fastest of three runs at
/// `16 * n` takes less than 40 times the fastest of three at `n` (linear:
/// 16 times, quadratic: 256). The sizes interleave, so machine load slows
/// both alike; no wall-clock limit applies.
fn assert_linear(what: &str, n: usize, run: impl Fn(usize)) {
    let time = |n| {
        let start = std::time::Instant::now();
        run(n);
        start.elapsed()
    };
    let (mut small, mut large) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        small = small.min(time(n));
        large = large.min(time(16 * n));
    }
    let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-6);
    assert!(ratio < 40.0, "{what}: 16x the input took {ratio:.1}x ({small:?} -> {large:?})");
}

/// Input size, tag count and tree size are bounded before and during
/// parsing: inputs whose trees would outgrow their source (formatting
/// elements reconstructed in every paragraph) fail on a count (the work
/// before a count fails is bounded by it).
#[test]
fn bounds_resources_before_and_during_parsing() {
    // Each fails as a bound, not as unsupported markup.
    let check = |dirty: &str, why: &str| {
        let error = sanitize_markup(dirty).expect_err(why);
        assert!(matches!(&error, SanitizeError::Bound(m) if m.contains(why)), "{error:?}");
    };
    check(&"x<".repeat(MAX_MARKUP_BYTES), "exceeds the limit");
    check(&"<br>".repeat(MAX_TAGS + 1), "tags, more than");
    // Formatting elements a paragraph closes (distinct, so none is dropped
    // as a duplicate) are reconstructed in each later paragraph: within the
    // depth limit, the tree grows like elements × paragraphs.
    let open: String = (0..30).map(|i| format!("<b id=b{i}>")).collect();
    check(&format!("<p>{open}</p>{}", "<p>x".repeat(1500)), "nodes");
    // Formatting elements left open in paragraphs pile up: each paragraph
    // reconstructs all earlier ones.
    let piled: String = (0..600).map(|i| format!("<p><b id=b{i}>x</p>")).collect();
    check(&piled, "nodes");
    // A reference outside what the tree keeps, among many, is placed in
    // about linear time.
    assert_linear("references in an unknown element", 1 << 14, |n| {
        let many = format!("<foo title='&copy'>{}</foo>", "&amp;".repeat(n));
        assert!(sanitize_markup(&many).is_ok());
    });
    // A long unknown tag name with many references in its attribute is
    // placed without copying the name per reference (quadratic before).
    assert_linear("references after a long tag name", 1 << 13, |n| {
        let name = "x".repeat(n);
        let long = format!("<{name} title='&copy{}'>x</{name}>", "&".repeat(n));
        assert_eq!(sanitize_markup(&long).as_deref(), Ok("x"));
    });
    // Markup outside the subset is unsupported, not a bound.
    assert!(matches!(sanitize_markup("<table>x</table>"), Err(SanitizeError::Unsupported(_))));
    // Within the bounds, many tags are fine.
    assert!(sanitize_markup(&"<b>x</b>".repeat(MAX_TAGS / 2)).is_ok());
}

/// Colour function arguments follow their grammar.
#[test]
fn checks_colour_function_arguments() {
    let style = |value: &str| sanitize_markup(&format!("<span style='color: {value}'>x</span>"));
    for good in [
        "rgb(1, 2, 3)",
        "RGBA(1,2,3,0.5)",
        "rgb(10%, 20%, 30%, 50%)",
        "rgb(1 2 3)",
        "rgb(1 20% 3 / 50%)",
        "rgba(1 2 3 / .5)",
        "hsl(120, 50%, 50%)",
        "hsla(120deg, 50%, 50%, 0.3)",
        "hsl(0.5turn 50% 50%)",
        "hsl(1rad 50 50 / 1)",
        "hsl(100grad 5% 5%)",
        "rgb(none 2 3)",
        "rgb(from red r g b)",
        "lab(1 2 3)",
        "color(srgb 1 2 3)",
        "color-mix(in oklch, red 30%, oklch(0.5 0.1 200))",
    ] {
        assert!(style(good).is_ok(), "{good}: {:?}", style(good));
    }
    for bad in [
        "rgb()",
        "rgb(1, 2)",
        "rgb(1, 2, 3, 4, 5)",
        "rgb(1, 20%, 3)",
        "rgb(1, 2 3)",
        "rgb(1,, 2, 3)",
        "rgb(1 2 3 4)",
        "rgb(1 2 3 / 4 / 5)",
        "rgb(1, 2, 3 / 4)",
        "rgb(1 2 / 3)",
        "rgb(1px 2 3)",
        "rgb(var(--x) 2 3)",
        "rgb(url(x) 2 3)",
        "rgb(url(javascript:x))",
        "rgb(\"1\" 2 3)",
        "rgb([1] 2 3)",
        "rgb({1} 2 3)",
        "rgb(calc(1) 2 3)",
        "rgb(rgb(1 2 3) 2 3)",
        "rgb(1 2 3 / \"a\")",
        "rgb(1 2 3) )",
        "rgb(from foo r g b)",
        "color-mix(in srgb, red, url(x))",
        "hsl(1, 2, 3)",
        "hsl(1px 50% 50%)",
        "hsl(1% 50% 50%)",
        "hsl(1deg 50% 50% / 1deg)",
    ] {
        assert_eq!(style(bad).as_deref(), Ok("<span>x</span>"), "{bad}");
    }
}

#[test]
fn a_plain_paragraph_is_what_the_parser_writes() {
    for text in [
        "",
        "Hello",
        " two  spaces ",
        "tab\tand\nline",
        "quotes \" and ' and = / #",
        "\u{85} \u{feff} \u{2028} \u{1f600} é",
        "a:b;c{d}e[f]",
    ] {
        let dirty = format!("<p>{text}</p>");
        assert!(plain_text(text), "{text:?}");
        assert_eq!(parsed_markup(&dirty).unwrap(), dirty);
        assert_eq!(sanitize_markup(&dirty).unwrap(), dirty);
    }
    for text in ["a&amp;b", "a>b", "a\u{a0}b", "a\rb", "a\u{c}b", "a\u{7f}b", "a\u{fffe}b"] {
        assert!(!plain_text(text), "{text:?}");
    }
}

#[test]
fn the_markup_memo_returns_what_the_sanitizer_does() {
    let inputs = [
        "<b>bold</b> <i>it",
        "<span onclick=\"x()\">a</span>",
        "<script>x</script>",
        "<b>bold</b> <i>it",
        // Sanitizes differently again (a carriage return parses as a line
        // feed): the memo keeps results by input only.
        "<p>java\rscript:x</p>",
    ];
    let plain: Vec<_> = inputs.iter().map(|m| sanitize_markup(m)).collect();
    let memoized: Vec<_> = markup_memo(|| {
        // Each input twice, the second time from the memo.
        inputs
            .iter()
            .map(|m| {
                let first = sanitize_markup(m);
                assert_eq!(sanitize_markup(m), first);
                first
            })
            .collect()
    });
    assert_eq!(memoized, plain);
    // The memo ends with its render.
    MEMO.with(|memo| assert!(memo.borrow().is_none()));
}

#[test]
fn plain_breaks_serialize_as_the_parser_does() {
    let inputs = [
        "<br>",
        "<br/>",
        "a<br>b",
        "a<br/>b<br/>c",
        " \n\ta<br/> b ",
        "  <br>b",
        "a<br><br/>",
        "\u{1f464} ZOVUWJV<br/>(Jggmc Oinhselb)",
        "YAS /wplokopf<br/>vrfjf: vqns, smlwl<br/>200: yaklm \u{2265} tvtk",
        "a\nb<br>c\td",
    ];
    for input in inputs {
        let fast = plain_breaks(input).expect("plain breaks");
        assert_eq!(Ok(fast), parsed_markup(input), "{input:?}");
    }
    let many = "a<br>".repeat(MAX_TAGS + 1);
    for other in [
        "a<br />b",
        "a<BR>b",
        "a</br>b",
        "a<br>&amp;",
        "a<br>b>c",
        "a<b>b</b>",
        "a<br>\u{a0}",
        "a\r<br>b",
        many.as_str(),
    ] {
        assert_eq!(plain_breaks(other), None, "{other:?}");
    }
}

/// [`parsed_markup`] as it was before the gate read the parse's tokens:
/// the whole gate first, then the parse.
fn parsed_markup_gate_first(dirty: &str) -> Result<String, SanitizeError> {
    let fail = |why| failure(why, dirty);
    gate(dirty).map_err(fail)?;
    let leading = dirty.find(|c| !matches!(c, '\r' | '\n' | '\t' | ' ')).unwrap_or(dirty.len());
    let mut tree = Tree::parse_document_bounded(dirty, MAX_NODES).map_err(|why| fail(SanitizeError::Bound(why)))?;
    let body = tree.body().ok_or_else(|| fail("a document without a body".to_owned().into()))?;
    clean(&mut tree, body, &Value::Null).map_err(|why| fail(why.into()))?;
    Ok(format!("{}{}", &dirty[..leading], tree.inner_html(body)))
}

/// The gate reading the parse's tokens decides (and fails with the same
/// message) as the gate before the parse: random markup of the subset,
/// raw-text and foreign elements (which change the tokenizer's state in a
/// parse), comments, references and NULs, and markup at the bounds.
#[test]
fn the_gate_on_the_parse_tokens_decides_as_the_gate_before_it() {
    let pieces = [
        "<b>",
        "</b>",
        "<p>",
        "</p>",
        "<span style=\"color: red\">",
        "</span>",
        "<br>",
        "<a href=\"x\">",
        "</a>",
        "<x-y>",
        "</foo>",
        "<script>",
        "</script>",
        "<style>",
        "</style>",
        "<textarea>",
        "<title>",
        "<plaintext>",
        "<xmp>",
        "<noscript>",
        "<iframe>",
        "<svg>",
        "<math>",
        "<mi>",
        "<![CDATA[",
        "]]>",
        "<!--",
        "-->",
        "<!doctype html>",
        "<?x>",
        "\0",
        "&amp;",
        "&notin",
        "&notanentity;",
        "&lt",
        "a",
        " ",
        "\n",
        "<",
        ">",
        "\"",
        "'",
        "=",
        "<img src=\"data:x\" onclick=\"&notin\">",
        "<b title='&amp'>",
        "<div>",
        "<table>",
        "<td>",
    ];
    let mut state = 0x51_7cc1_b727_220au64;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let mut texts: Vec<String> = (0..20_000)
        .map(|_| {
            let len = 1 + next(12);
            (0..len).map(|_| pieces[next(pieces.len())]).collect()
        })
        .collect();
    for n in [MAX_TAGS - 1, MAX_TAGS, MAX_TAGS + 1] {
        texts.push("<b>".repeat(n));
        texts.push(format!("<script>{}", "<b>".repeat(n)));
        texts.push(format!("{}<style>", "<i>".repeat(n)));
        texts.push(format!("<textarea>{}</textarea><svg>", "</b>".repeat(n)));
    }
    texts.push("<b><i>".repeat(MAX_NODES));
    texts.push(format!("{}<script>", "<b><i>x</b>".repeat(MAX_NODES / 2)));
    for text in texts {
        assert_eq!(parsed_markup(&text), parsed_markup_gate_first(&text), "{text:?}");
    }
}

use super::*;

const REFUSED: &str = "(refused)";

/// [`check_link`], a refused link spelled [`REFUSED`].
fn link(url: &str) -> String {
    check_link(url).unwrap_or_else(|| REFUSED.into())
}
use serde_json::json;

#[test]
fn sanitizes_text_per_security_level() {
    let strict = json!({"securityLevel": "strict"});
    assert_eq!(sanitize_text("a<br/>b", &strict).unwrap(), "a<br>b");
    let other = json!({"securityLevel": "other"});
    assert_eq!(sanitize_text("<\u{20ac}", &other).unwrap(), "&lt;\u{20ac}");
    let other = json!({"securityLevel": "other"});
    assert_eq!(sanitize_text("a<br/>b=c<x>", &other).unwrap(), "a<br>b=c&lt;x&gt;");
    // Markup outside the subset shows as text under an unknown level,
    // unknown elements included.
    assert_eq!(sanitize_text("<script>x</script>", &other).unwrap(), "&lt;script&gt;x&lt;/script&gt;");
    assert_eq!(sanitize_text("7<atbsuf>3", &other).unwrap(), "7&lt;atbsuf&gt;3");
    // Every known level goes through the subset sanitizer (`loose` lets
    // no more through than `strict`). (Without a level, the fallback
    // escapes as for an unknown one; the configuration defaults to
    // `strict`.)
    // Every known level reads Mermaid 13's drawn tags (`loose` lets no
    // more through than `strict`); every other tag is text.
    for config in [
        json!({"securityLevel": "strict"}),
        json!({"securityLevel": "stricter"}),
        json!({"securityLevel": "antiscript"}),
        json!({"securityLevel": "sandbox"}),
        json!({"securityLevel": "loose"}),
    ] {
        assert_eq!(sanitize_text("<b onclick=x>a</b><br>", &config).unwrap(), "<b>a</b><br>", "{config}");
        assert_eq!(
            sanitize_text("<script>x</script>", &config).unwrap(),
            "&lt;script>x&lt;/script>",
            "{config}"
        );
        assert_eq!(
            sanitize_text("<img src=x><div>x</div>", &config).unwrap(),
            "&lt;img src=x>&lt;div>x&lt;/div>"
        );
        assert_eq!(sanitize_text("<!--x-->", &config).unwrap(), "&lt;!--x-->");
        assert_eq!(
            sanitize_text("<b>p 7<atbsuf onclick=x>3</b> 0", &config).unwrap(),
            "<b>p 7&lt;atbsuf onclick=x&gt;3</b> 0"
        );
        let (_, literal) = sanitize_label("List<T>", &config, Markup::Label).unwrap();
        assert!(literal.tags);
    }
    // Images with the integrator's `imageLabels` only.
    let images = json!({"securityLevel": "strict", "imageLabels": true});
    assert_eq!(sanitize_text("<img src=x>", &images).unwrap(), "<img src=\"x\">");
    // `dompurifyConfig` is gone in Mermaid 13: ignored.
    assert_eq!(sanitize_text("x", &json!({"dompurifyConfig": {}})).unwrap(), "x");
}

/// Mermaid 13 refuses network paths and markup characters under every
/// level, and anything but relative links under `stricter`.
#[test]
fn refuses_network_paths_and_keeps_stricter_relative() {
    for url in [
        "//evil.example/x",
        "\\\\server\\share",
        "/\\evil.example",
        "/\t/evil.example",
        "%2F%2Fevil.example",
        "a<b",
        "x?%3Cscript%3E",
    ] {
        assert_eq!(link(url), REFUSED, "{url:?}");
    }
    let config = json!({"securityLevel": "stricter"});
    let stricter = LinkPolicy::of(&config);
    assert_eq!(stricter, LinkPolicy::RelativeOnly);
    assert_eq!(LinkPolicy::of(&json!({"securityLevel": "loose"})), LinkPolicy::Schemes);
    for url in ["https://x.org", "mailto:a@b.c"] {
        assert!(check_link_under(url, LinkPolicy::Schemes).is_some(), "{url}");
        assert_eq!(check_link_under(url, stricter), None, "{url}");
    }
    for url in ["./a", "#frag", "/abs?q=1", "page.html"] {
        assert_eq!(check_link_under(url, stricter).as_deref(), Some(url));
    }
}

/// `linkSchemes` replaces the default schemes (Mermaid 13's `checkUrl`);
/// `stricter` overrides it.
#[test]
fn link_schemes_replace_the_default_list() {
    let config = json!({"securityLevel": "strict", "linkSchemes": ["tel", "https", "vscode", "Sms", "ftp:", 5]});
    let policy = LinkPolicy::of(&config);
    for url in ["tel:+1", "TEL:+1", "https://x.org", "HTTPS://x.org", "vscode://file/x", "./a", "#f"] {
        assert_eq!(check_link_under(url, policy).as_deref(), Some(url));
    }
    for url in ["http://x.org", "mailto:a@b.c", "sms:1", "ftp:x", "//host", "tel:<b>"] {
        assert_eq!(check_link_under(url, policy), None, "{url}");
    }
    let none = json!({"linkSchemes": []});
    assert_eq!(check_link_under("https://x.org", LinkPolicy::of(&none)), None);
    assert_eq!(check_link_under("a.html", LinkPolicy::of(&none)).as_deref(), Some("a.html"));
    let stricter = json!({"securityLevel": "stricter", "linkSchemes": ["https"]});
    assert_eq!(LinkPolicy::of(&stricter), LinkPolicy::RelativeOnly);
    // No list: the default schemes.
    assert_eq!(LinkPolicy::of(&json!({"linkSchemes": "tel"})), LinkPolicy::Schemes);
    // Label anchors follow the list, images do not.
    let label = |url: &str| sanitize_text(&format!("<a href=\"{url}\">x</a>"), &config).unwrap();
    assert_eq!(label("tel:+1"), "<a href=\"tel:+1\">x</a>");
    assert_eq!(label("mailto:a@b.c"), "<a>x</a>");
    let images = json!({"linkSchemes": ["tel"], "imageLabels": true, "securityLevel": "strict"});
    assert_eq!(
        sanitize_text("<img src='tel:1'><img src='https://x.org/a.png'>", &images).unwrap(),
        "<img><img src=\"https://x.org/a.png\">"
    );
}

/// Script and local file schemes stay refused when `linkSchemes` lists
/// them, however they are written.
#[test]
fn link_schemes_never_allow_script() {
    let config = json!({"linkSchemes": ["javascript", "vbscript", "data", "file", "https", "tel"]});
    let obfuscated = [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        " \u{1}javascript:alert(1)",
        "java\tscript:alert(1)",
        "java\nscript:alert(1)",
        "java\u{a0}script:alert(1)",
        "java\u{200b}script:alert(1)",
        "javascript&colon;alert(1)",
        "javascript&#58;alert(1)",
        "javascript&#x3A;alert(1)",
        "&#106;avascript:alert(1)",
        "&#x6A;avascript:alert(1)",
        "java&Tab;script:alert(1)",
        "java&NewLine;script:alert(1)",
        "javascript%3Aalert(1)",
        "%6Aavascript:alert(1)",
        "%256Aavascript:alert(1)",
        "java\\nscript:alert(1)",
        "-javascript:alert(1)",
        "vbscript:x",
        "VBScript&#58;x",
        "data:text/html,x",
        "DATA:text/html;base64,eA==",
        "da&#116;a:text/html,x",
        "data:image/svg+xml,x",
        "file:///etc/passwd",
        "File%3A///etc/passwd",
    ];
    for policy in [LinkPolicy::Schemes, LinkPolicy::of(&config), LinkPolicy::RelativeOnly] {
        for url in obfuscated {
            assert_eq!(check_link_under(url, policy), None, "{url:?} under {policy:?}");
        }
    }
}

#[test]
fn formats_urls_by_trimming() {
    assert_eq!(format_url("  "), None);
    assert_eq!(format_url(" javascript:x ").unwrap(), "javascript:x");
}

/// Only `http:`, `https:`, `mailto:` and scheme-less URLs pass (Mermaid 13), on
/// the written and the decoded value; schemes follow the URL grammar
/// (`ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ) ":"`), case-insensitively,
/// after what browsers strip.
#[test]
fn allows_only_the_link_policy_schemes() {
    let allowed = [
        "http://x/",
        "HTTP://x/",
        "https://x/a:b",
        "HtTpS://x",
        "mailto:a@b.c",
        "MAILTO:a@b.c",
        "#frag",
        "#a:b",
        "/a:b",
        "./a:b",
        "../a",
        "a/b:c",
        "a?b:c",
        "a#b:c",
        "?q=a:b",
        "1a:b",
        "+a:b",
        "-a:b",
        ".a:b",
        "_a:b",
        "%6Aavascript:x",
        "\u{e9}t\u{e9}:x",
        "",
    ];
    for url in allowed {
        assert!(link_scheme_allowed(url, LinkPolicy::Schemes), "{url:?}");
    }
    let refused = [
        "tel:+49-30-1234",
        "TEL:123",
        "ftp://x/",
        "ftps://x/",
        "sms:123",
        "callto:x",
        "cid:x",
        "xmpp:x",
        "matrix:x",
        "about:blank",
        "file:///etc/passwd",
        "notes://x",
        "web3:x",
        "a1:x",
        "x2y:z",
        "a+b:x",
        "a.b:x",
        "a-b:x",
        "docs:page",
        "a:",
        "javascript:x",
        "data:text/html,x",
        "vbscript:x",
        "blob:https://x/",
        "\u{0}\u{1f} ftp:x",
        "s\tm\ns:x",
        "web\r3:x",
        "f\tt\np:x",
        "  web3:x",
    ];
    for url in refused {
        assert!(!link_scheme_allowed(url, LinkPolicy::Schemes), "{url:?}");
        assert_eq!(link(url), REFUSED, "{url:?}");
    }
    // Refused on the decoded value too, although written without a scheme.
    for url in ["ftp&#58;//x", "web3%3Ax", "&#102;tp://x", "%66tp://x", "a%0A1:x"] {
        assert_eq!(link(url), REFUSED, "{url:?}");
    }
    // Whitespace other than C0 and space is no part of a scheme to a
    // browser, so it leaves a relative URL there.
    assert!(link_scheme_allowed("\u{a0}ftp:x", LinkPolicy::Schemes));
}

#[test]
fn checks_links_on_their_decoded_value() {
    let cases = [
        ("https://mermaid-js.github.io/mermaid/#/", "https://mermaid-js.github.io/mermaid/#/"),
        // Written as given: no normalization, decoding or punycode.
        ("HTTPS://EXAMPLE.com/A", "HTTPS://EXAMPLE.com/A"),
        ("https://example.com", "https://example.com"),
        ("https://example.com/a%20b", "https://example.com/a%20b"),
        ("https://de.wikipedia.org/wiki/Stra\u{df}e", "https://de.wikipedia.org/wiki/Stra\u{df}e"),
        ("https://x/?q=caf%C3%A9", "https://x/?q=caf%C3%A9"),
        ("https://b\u{fc}cher.example/", "https://b\u{fc}cher.example/"),
        ("https:example.com", "https:example.com"),
        ("index.html#link-clicked", "index.html#link-clicked"),
        ("#link-clicked", "#link-clicked"),
        ("mailto:user@user.user", "mailto:user@user.user"),
        ("mailto:a%40b.c", "mailto:a%40b.c"),
        // Other schemes are refused (the link policy, unlike upstream).
        ("notes://do-your-thing/id", REFUSED),
        ("javascript:alert('test')", REFUSED),
        // Hexadecimal references decode as in HTML (upstream's
        // `Number("x61")` is NaN, a NUL it removes).
        ("jav&#x61;script:alert(1)", REFUSED),
        // HTML reads `&#0` (U+FFFD), then the text `x6A;avascript:x`: no
        // scheme (upstream's `Number("0x6A")` is `j`).
        ("&#0x6A;avascript:x", "&#0x6A;avascript:x"),
        ("&#x6A;avascript:x", REFUSED),
        ("&#xD800;x", "&#xD800;x"),
        // `ab:` is a scheme once the line feed is removed.
        ("a\nb:c", REFUSED),
        // Named references decode too: `x:` is a refused scheme.
        ("x&colon;y", REFUSED),
        ("./x&colon;y", "./x&colon;y"),
        ("&#106;avascript:x", REFUSED),
        ("java\tscript:x", REFUSED),
        ("java%0Ascript:x", REFUSED),
        ("java%09script:x", REFUSED),
        ("%6Aavascript:x", REFUSED),
        ("%6A%61vascript:x", REFUSED),
        ("JaVaScRiPt:x", REFUSED),
        ("\u{1}\u{20}\u{200b}javascript:x", REFUSED),
        ("\u{feff}vbscript:x", REFUSED),
        ("java&Tab;script:x", REFUSED),
        ("java\\nscript:x", REFUSED),
        ("data:text/html,x", REFUSED),
        ("DaTa:text/html,x", REFUSED),
        ("./a", "./a"),
        ("", REFUSED),
        ("\u{200b}", REFUSED),
        ("%E0%A4%A", "%E0%A4%A"),
        ("tel:123\\n", REFUSED),
        ("./?q=&a\u{1F600}", "./?q=&a\u{1F600}"),
        // HTML has no `&COLON;` reference (upstream's scheme regex matches it
        // case-insensitively): a browser reads a relative path.
        ("javascript&COLON;alert(1)", "javascript&COLON;alert(1)"),
        ("./%+A", "./%+A"),
        ("%2Fjavascript:x", "%2Fjavascript:x"),
        // Relative paths and fragments that start with a refused scheme's
        // letters and have a later colon: no scheme to a browser (upstream
        // refuses them).
        ("javascripts/a:b", "javascripts/a:b"),
        ("data/x:y", "data/x:y"),
        ("vbscript_notes/a:b", "vbscript_notes/a:b"),
        ("#javascript:x", "#javascript:x"),
        ("#data:x", "#data:x"),
        ("?q=javascript:x", "?q=javascript:x"),
        // A scheme behind leading characters that start no URL part is
        // refused (upstream too), though a browser reads a relative path.
        ("-javascript:x", REFUSED),
        ("\u{fffd}ftp:x", REFUSED),
        ("_javascript:x", "_javascript:x"),
        // A scheme-less written value whose decoded value is `http(s):` is
        // a relative link to the browser: kept, not parsed as absolute.
        ("%2568ttp://x", "%2568ttp://x"),
        ("%68ttps://x/a", "%68ttps://x/a"),
        ("&#x68;ttp://x", "&#x68;ttp://x"),
        // The host of an `http(s):` URL is not checked.
        ("http://a b", "http://a b"),
        ("HTTPS://", "HTTPS://"),
        // Non-ASCII white space inside a scheme.
        ("java\u{a0}script:x", REFUSED),
        ("java\u{2028}script:x", REFUSED),
        ("java&nbsp;script:x", REFUSED),
        ("java\u{3000}script:x", REFUSED),
        ("-java\u{a0}script:x", REFUSED),
        ("./a\u{a0}b", "./a\u{a0}b"),
        // A link that could end a comment or a raw-text element.
        ("https://x/-->", REFUSED),
        ("./a</style>", REFUSED),
    ];
    for (input, want) in cases {
        assert_eq!(link(input), want, "{input}");
    }
}

/// `depth` layers of `&#38` before a reference to `first`: each decoding
/// round resolves one layer, the last round `first`.
fn nested(depth: usize, first: char, rest: &str) -> String {
    format!("&{}#{};{rest}", "#38".repeat(depth), u32::from(first))
}

#[test]
fn bounds_the_url_decoding_rounds() {
    // `depth + 1` rounds decode the URL.
    let deepest = MAX_DECODE_ROUNDS - 1;
    let mailto = nested(deepest, 'm', "ailto:a@b");
    assert_eq!(link(&mailto), mailto);
    // A URL still encoded after the last round is rejected, safe or not.
    let too_deep = nested(deepest + 1, 'm', "ailto:a@b");
    assert_eq!(link(&too_deep), REFUSED);
    for depth in [0, deepest, deepest + 1, deepest + 2, 1000] {
        let script = nested(depth, 'j', "avascript:alert(1)");
        assert_eq!(link(&script), REFUSED, "{depth}");
    }
}

/// Hexadecimal references (`&#x..;`, `&#X..;`, any case of digits, with or
/// without `;` and leading zeros), also percent-encoded, decode to the
/// letter they stand for at the scheme's start.
#[test]
fn decodes_hexadecimal_references_in_the_check() {
    let check = |url: &str| decoded_for_check(url).unwrap();
    assert_eq!(check("&#x6A;avascript:x"), "javascript:x");
    assert_eq!(check("&#X6A;avascript:x"), "javascript:x");
    assert_eq!(check("&#x6a;avascript:x"), "javascript:x");
    assert_eq!(check("&#x0006A;avascript:x"), "javascript:x");
    assert_eq!(check("&#x6A avascript:x"), "j avascript:x");
    assert_eq!(check("%26%23x6A%3Bavascript:x"), "javascript:x");
    assert_eq!(check("%26%23X6A%3Bavascript:x"), "javascript:x");
    assert_eq!(check("%2526%2523x6A%253Bavascript:x"), "javascript:x");
    assert_eq!(check("javascript&#x3A;x"), "javascript:x");
    assert_eq!(check("&#x26;#x6A;avascript:x"), "javascript:x");
    // Numeric references to NUL, surrogates or beyond U+10FFFF are U+FFFD.
    assert_eq!(check("&#x0;a"), "\u{fffd}a");
    assert_eq!(check("&#xD800;a"), "\u{fffd}a");
    assert_eq!(check("&#x110000;a"), "\u{fffd}a");
    // `&#x` without hexadecimal digits is text.
    assert_eq!(check("./&#xG;"), "./&#xG;");
    for url in [
        "&#x6A;avascript:alert(1)",
        "&#X6A;avascript:alert(1)",
        "&#x6a;AVASCRIPT:alert(1)",
        "%26%23x6A%3Bavascript:alert(1)",
        "%26%23X6A%3Bavascript:alert(1)",
        "%26%23x6A;avascript:alert(1)",
        "&#x25;6Aavascript:alert(1)",
        "javascript&#x3A;alert(1)",
        "javascript%26%23x3A%3Balert(1)",
        "javascript%26%23X3a%3Balert(1)",
        "&#x64;ata:text/html,x",
        "&#X76;bscript:x",
        "&#x66;tp://x",
        "%26%23X66%3Btp://x",
    ] {
        assert_eq!(link(url), REFUSED, "{url}");
    }
    // Benign links with hexadecimal references are written as given.
    for url in ["&#x6D;ailto:a@b", "https://x/?a=1&#x26;b=2", "./&#x41;"] {
        assert_eq!(link(url), url, "{url}");
    }
}

/// `depth` layers of percent-encoding of `first`: `%6A`, `%256A`,
/// `%25256A`, ...; each decoding round removes one layer.
fn percent_nested(depth: usize, first: char, rest: &str) -> String {
    format!("%{}{:02X}{rest}", "25".repeat(depth - 1), u32::from(first))
}

#[test]
fn decodes_percent_only_nesting_until_the_bound() {
    for depth in [1, 2, 3, MAX_DECODE_ROUNDS] {
        let mailto = percent_nested(depth, 'm', "ailto:a@b");
        assert_eq!(link(&mailto), mailto, "{depth}");
        let script = percent_nested(depth, 'j', "avascript:alert(1)");
        assert_eq!(link(&script), REFUSED, "{depth}");
        let ftp = percent_nested(depth, 'f', "tp://x");
        assert_eq!(link(&ftp), REFUSED, "{depth}");
    }
    // Still encoded after the last round: rejected, safe or not.
    for depth in [MAX_DECODE_ROUNDS + 1, 1000] {
        let mailto = percent_nested(depth, 'm', "ailto:a@b");
        assert_eq!(link(&mailto), REFUSED, "{depth}");
        let script = percent_nested(depth, 'j', "avascript:alert(1)");
        assert_eq!(link(&script), REFUSED, "{depth}");
    }
    // The colon encoded as well.
    for depth in [1, 2, 3, MAX_DECODE_ROUNDS] {
        let colon = format!("javascript%{}3Ax", "25".repeat(depth - 1));
        assert_eq!(link(&colon), REFUSED, "{depth}");
    }
    // Text that only looks encoded (`%` without two hex digits) is left as
    // it is, as `decodeURIComponent` throws on it.
    assert_eq!(link("./100%"), "./100%");
    assert_eq!(link("./%2525zz"), "./%2525zz");
}

#[test]
fn checks_deeply_nested_urls_in_linear_time() {
    // About 1 MiB of nesting; decoding it without a bound takes hours.
    let url = nested(350_000, 'j', "avascript:alert(1)");
    let start = std::time::Instant::now();
    assert_eq!(link(&url), REFUSED);
    let elapsed = start.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn strips_control_characters_from_attribute_values() {
    assert_eq!(purified_attribute_value("title", "a\u{1}b\u{7f}\tc").unwrap().as_deref(), Some("ab\tc"));
}

#[test]
fn allowed_uri_mirrors_dompurify_regexp() {
    for kept in [
        "red",
        "#f00",
        "rgb(1, 2, 3)",
        "url(#m)",
        "translate(1, 2)",
        "M0,0 L1,1",
        "1:2",
        "-x:y",
        "a1:b",
        "a_b:c",
        "https://x",
        "HTTP:x",
        "ftps:x",
        "mailto:a",
        "tel:1",
        "callto:x",
        "sms:x",
        "cid:x",
        "xmpp:x",
        "matrix:x",
        "a b",
    ] {
        assert!(allowed_uri(kept), "{kept:?}");
    }
    for removed in [
        "foo:bar",
        "stroke:x",
        "javascript:x",
        "java script:x",
        "java\u{a0}script:x",
        "a+b.c-d:x",
        "data:x",
        "",
        " \t",
    ] {
        assert!(!allowed_uri(removed), "{removed:?}");
    }
}

#[test]
fn uri_check_skips_safe_names_and_keeps_data_uris_on_media() {
    // Checked attributes lose a value outside the regexp.
    assert!(!uri_check_keeps("path", "stroke", "foo:bar"));
    assert!(!uri_check_keeps("path", "fill", " foo : bar "));
    assert!(uri_check_keeps("path", "fill", "  "));
    assert!(uri_check_keeps("path", "fill", ""));
    // `URI_SAFE_ATTRIBUTES`, `data-*` and `aria-*` names are not checked.
    for name in ["style", "class", "id", "title", "Alt", "xmlns", "data-x", "data-a.b\u{d7}", "aria-label"] {
        assert!(uri_check_keeps("g", name, "foo:bar"), "{name}");
    }
    // Names outside `DATA_ATTR` and `ARIA_ATTR` are checked.
    for name in ["data-", "aria-", "aria-a.b", "aria-\u{d7}"] {
        assert!(!uri_check_keeps("g", name, "foo:bar"), "{name}");
    }
    // `data:` only on `src`/`href`/`xlink:href` of `DATA_URI_TAGS`, as
    // written (no white space removed inside, case-sensitive).
    assert!(uri_check_keeps("image", "href", "data:image/png;base64,AA"));
    assert!(uri_check_keeps("IMG", "src", " data:x"));
    assert!(uri_check_keeps("image", "xlink:href", "data:x"));
    assert!(!uri_check_keeps("image", "href", "DATA:x"));
    assert!(!uri_check_keeps("image", "href", "da ta:x"));
    assert!(!uri_check_keeps("a", "href", "data:x"));
    assert!(!uri_check_keeps("image", "fill", "data:x"));
}

#[test]
fn stricter_links_are_relative_only() {
    for url in ["page.html", "/docs/a", "#top", "?q=1", "../up", "a:b/../c"] {
        let want = if url == "a:b/../c" { None } else { Some(url.to_owned()) };
        assert_eq!(check_link_under(url, LinkPolicy::RelativeOnly), want, "{url}");
    }
    for url in [
        "https://example.com",
        "HTTP://x",
        "mailto:a@b.c",
        "tel:123",
        "//example.com/a",
        "\\\\host\\a",
        "/\\host",
        " //x",
        "/\t/x",
        "https&#58;//x",
        "&#104;ttps://x",
        "javascript:alert(1)",
        "%2F%2Fhost",
    ] {
        assert_eq!(check_link_under(url, LinkPolicy::RelativeOnly), None, "{url}");
    }
}

/// An entity code left in the URL is a relative URL to a browser; the check
/// also reads it as the character it stands for (Mermaid 13).
#[test]
fn entity_codes_are_decoded_in_the_check() {
    for refused in [
        "java#Tab;script:x",
        "#NewLine;javascript:x",
        "javascript#58;x",
        "java%23Tab;script:x",
        "java#num;Tab;script:x",
        "&#lt;script:x",
        "#sol;/host.example",
        "java&#38#35;Tab;script:x",
    ] {
        assert_eq!(super::check_link(refused), None, "{refused}");
    }
    for kept in ["https://a.example/p#sec;q", "p#bogus;q:r", "#a;b", "/x?a=1;b#c;", "#", "#;"] {
        assert_eq!(super::check_link(kept).as_deref(), Some(kept));
    }
}

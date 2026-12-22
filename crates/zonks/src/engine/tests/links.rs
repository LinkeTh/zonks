//! Links are sanitized on the characters they stand for: entity
//! placeholders are resolved before `sanitizeUrl` and the DOMPurify checks,
//! and the result is written without a later decoding.
use super::*;

const XLINK: &str = "http://www.w3.org/1999/xlink";

/// The `xlink:href` values of the SVG's `<a>` elements, as a parser reads
/// them (references decoded); `None` for an `<a>` without one.
fn hrefs(config: &serde_json::Value, source: &str) -> Vec<Option<String>> {
    try_hrefs(config, source).unwrap_or_else(|e| panic!("{source}: {e}"))
}

/// [`hrefs`], or the render error's message.
fn try_hrefs(config: &serde_json::Value, source: &str) -> Result<Vec<Option<String>>, String> {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(config));
    let svg = s.render_svg(source, "l").map_err(|e| e.message)?;
    let doc = roxmltree::Document::parse(&svg).unwrap_or_else(|e| panic!("{source}: {e}\n{svg}"));
    Ok(doc
        .descendants()
        .filter(|n| n.tag_name().name() == "a")
        .map(|n| n.attribute((XLINK, "href")).map(str::to_owned))
        .collect())
}

/// Whether a browser would read `url` with a scheme outside the link
/// policy (`http:`, `https:`, `mailto:`, or none): the WHATWG URL
/// parser strips leading C0 controls and spaces and removes tabs and line
/// breaks anywhere; a scheme is `ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )`
/// before a `:`, case-insensitive.
pub(super) fn dangerous(url: &str) -> bool {
    let url: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    let is_scheme =
        scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    is_scheme && !["http", "https", "mailto"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
}

const A: &str = "\u{fb02}\u{b0}";
const N: &str = "\u{fb02}\u{b0}\u{b0}";
const S: &str = "\u{b6}\u{df}";

/// Spellings of script and data URLs through Mermaid's entity syntax
/// (`#106;`, `#colon;`), literal placeholder characters, case and
/// whitespace or control obfuscation.
fn payloads() -> Vec<String> {
    let mut p: Vec<String> = [
        "#106;avascript#58;alert(1)",
        "javascript#colon;alert(1)",
        "javascript#58;alert(1)",
        "#74;ava#83;cript#58;alert(1)",
        "JaVaScRiPt#58;alert(1)",
        "java#9;script#58;alert(1)",
        "java#10;script#58;alert(1)",
        "java#13;script#colon;alert(1)",
        "#32;#9;javascript#58;alert(1)",
        "java#Tab;script#colon;alert(1)",
        "java#NewLine;script#colon;alert(1)",
        "#1;javascript#58;alert(1)",
        "#0;javascript#58;alert(1)",
        "data#58;text/html#59;base64#44;PHNjcmlwdD4=",
        "#100;ata#colon;text/html#44;x",
        "vbscript#58;msgbox(1)",
        "VBScript#colon;msgbox(1)",
        "javascript:alert(1)",
        "  JavaScript:alert(1)",
        "DATA:text/html#44;x",
        "vbscript:msgbox(1)",
        // Percent-encoding, HTML references and controls in the scheme.
        "%6A%61vascript:alert(1)",
        "%6Aavascript%3Aalert(1)",
        "java%0Ascript:alert(1)",
        "java%09script:alert(1)",
        "java%5Cnscript:alert(1)",
        "&#x6A;avascript:alert(1)",
        "&#106;avascript&#58;alert(1)",
        "java&#9;script:alert(1)",
        "#1;#31;#32;javascript:alert(1)",
        "\u{200b}\u{feff}javascript:alert(1)",
        "\u{7f}\u{85}JaVaScRiPt:alert(1)",
        "JaVaScRiPt:alert(1)",
        "dAtA:text/html,x",
        // Schemes outside the link policy: other standard and custom ones,
        // with digits, `+`, `.` or `-`, after stripped characters.
        "ftp://example.com/f",
        "FTP#58;//example.com/f",
        "ftps://example.com/f",
        "sms:123",
        "callto:x",
        "xmpp:a@b",
        "matrix:u/x",
        "file:///etc/passwd",
        "notes://do-your-thing/id",
        "web3:x",
        "a1+b.c-d:x",
        "x2#colon;y",
        "docs:page",
        "#32;#9;ftp:x",
        "f#9;t#10;p:x",
        "%66tp://x",
        "ftp%3A//x",
        "&#102;tp://x",
        "#102;tp://x",
        // Percent-only nesting (`%25` layers before `%6A`).
        "%256Aavascript:alert(1)",
        "%25256Aavascript:alert(1)",
        "%2525252525252525252525252525256Aavascript:alert(1)",
        "javascript%25253Aalert(1)",
        "%2566tp://x",
        // Hexadecimal references, percent-encoded (a literal `&` is
        // written as text), at the scheme's first letter and the colon.
        "%26%23x6A%3Bavascript:alert(1)",
        "%26%23X6A%3Bavascript:alert(1)",
        "%2526%2523x6A%253Bavascript:alert(1)",
        "javascript%26%23x3A%3Balert(1)",
        "javascript%26%23X3a%3Balert(1)",
        "%26%23x66%3Btp://x",
        "#38;#35;x6A#59;avascript:alert(1)",
    ]
    .map(str::to_owned)
    .into();
    // Literal placeholder characters in the source.
    p.push(format!("{N}106{S}avascript{N}58{S}alert(1)"));
    p.push(format!("{A}#x6A{S}avascript{A}colon{S}alert(1)"));
    p.push(format!("{A}#X6A{S}avascript:alert(1)"));
    p.push(format!("java{N}9{S}script:alert(1)"));
    // Placeholders that resolve to placeholder characters: decoded once.
    p.push("#64258;#176;#176;106#182;#223;avascript:alert(1)".into());
    p.push("#fllig;#deg;#deg;106#para;#szlig;avascript#58;alert(1)".into());
    p
}

/// The kanban ticket is drawn too, and its text fails on controls (as shape
/// data, or as U+FFFD and DEL, which have no font here): not a link check.
fn kanban_text_fails(url: &str) -> bool {
    url.contains(|c: char| c.is_control()) || ["#0;", "#1;", "#127;"].iter().any(|r| url.contains(r))
}

/// Payloads whose literal `&` or placeholder characters (or placeholders
/// resolving to placeholder characters) are written as text: a relative
/// URL to a browser, which may be kept.
fn stays_relative(url: &str) -> bool {
    url.contains(['&', '\u{fb02}']) || url.starts_with("#64258;") || url.starts_with("#fllig;")
}

fn config(level: &str) -> serde_json::Value {
    json!({"securityLevel": level, "fontSize": "16px"})
}

const LEVELS: [&str; 3] = ["strict", "antiscript", "loose"];

type Source = fn(&str) -> String;

/// Every family that writes a link from the diagram source, with the
/// config it needs.
fn families() -> [(&'static str, Source, serde_json::Value); 5] {
    [
        ("flowchart", |u| format!("flowchart TD\nA[a]\nclick A \"{u}\"\n"), json!({})),
        ("class", |u| format!("classDiagram\nclass A\nclick A href \"{u}\"\n"), json!({})),
        ("state", |u| format!("stateDiagram-v2\nA --> B\nclick A href \"{u}\"\n"), json!({})),
        (
            "kanban",
            |u| format!("kanban\n todo[Todo]\n  t1[Task]@{{ ticket: '{u}' }}\n"),
            json!({"kanban": {"ticketBaseUrl": "#TICKET#"}}),
        ),
        ("sequence", |u| format!("sequenceDiagram\nparticipant A\nlink A: Go @ {u}\n"), json!({})),
    ]
}

fn with(level: &str, extra: &serde_json::Value) -> serde_json::Value {
    let mut c = config(level);
    if let (Some(c), Some(extra)) = (c.as_object_mut(), extra.as_object()) {
        c.extend(extra.clone());
    }
    c
}

/// No script or data URL reaches the SVG, whatever the family and the
/// security level (`loose` included: the output is safe for untrusted
/// input).
#[test]
fn links_are_checked_after_placeholders_resolve_at_every_level() {
    for (family, source, extra) in &families() {
        for url in payloads() {
            if *family == "kanban" && kanban_text_fails(&url) {
                continue;
            }
            for level in LEVELS {
                // Every family runs the same checks (controls included,
                // which are removed rather than failing). The link element
                // stays; its href goes, unless a literal `&` or placeholder
                // character leaves a relative URL (`&&x6A;avascript:...`).
                let got = hrefs(&with(level, extra), &source(&url));
                assert_eq!(got.len(), 1, "{family} {level} {url}");
                if !stays_relative(&url) {
                    assert_eq!(got, [None], "{family} {level} {url}");
                }
                assert!(got.iter().flatten().all(|h| !dangerous(h)), "{family} {level} {url}: {got:?}");
            }
        }
    }
}

/// Ordinary links survive with their exact characters (decoded once), so
/// the checks above cannot pass by dropping every link.
#[test]
fn benign_links_survive_at_every_level() {
    let benign = [
        ("https://example.com/docs", "https://example.com/docs"),
        ("https://example.com/?a=1#38;b=2", "https://example.com/?a=1&b=2"),
        ("https#colon;//example.com/x", "https://example.com/x"),
        ("/docs/page", "/docs/page"),
        ("/docs#35;top", "/docs#top"),
        ("/#64258;#176;#176;106#182;#223;x", "/\u{fb02}\u{b0}\u{b0}106\u{b6}\u{df}x"),
        // Written as given: percent-encoding, non-ASCII paths and hosts,
        // other schemes, fragments and relative paths.
        ("https://example.com", "https://example.com"),
        ("https://example.com/a%20b", "https://example.com/a%20b"),
        ("https://de.wikipedia.org/wiki/Stra\u{df}e", "https://de.wikipedia.org/wiki/Stra\u{df}e"),
        ("https://x/?q=caf%C3%A9", "https://x/?q=caf%C3%A9"),
        ("https://b\u{fc}cher.example/", "https://b\u{fc}cher.example/"),
        ("http://example.com:8080/a", "http://example.com:8080/a"),
        ("mailto:a@b.c", "mailto:a@b.c"),
        ("MAILTO:a@b.c", "MAILTO:a@b.c"),
        ("/a:b", "/a:b"),
        // Controls are removed in every family (no failure).
        ("https://example.com/#127;x", "https://example.com/x"),
        // `#` starts a sequence comment: `#35;` stands for it.
        ("#35;anchor", "#anchor"),
        ("docs/page.html", "docs/page.html"),
        ("a/../up", "a/../up"),
        // Relative paths and fragments that start with a refused scheme's
        // letters and have a later colon: no scheme to a browser.
        ("javascripts/a:b", "javascripts/a:b"),
        ("data/x:y", "data/x:y"),
        ("vbscript_notes/a:b", "vbscript_notes/a:b"),
        ("Data-sets/2024:q1", "Data-sets/2024:q1"),
        ("#35;javascript:x", "#javascript:x"),
        ("#35;data:x", "#data:x"),
        ("?q=javascript:x", "?q=javascript:x"),
        // Scheme-less as written, `http(s):` only once decoded: a relative
        // link to the browser, kept as written.
        ("%2568ttp://example.com/", "%2568ttp://example.com/"),
        ("%68ttps://example.com/a", "%68ttps://example.com/a"),
        ("%25%36%38ttp://example.com/", "%25%36%38ttp://example.com/"),
    ];
    for (family, source, extra) in &families() {
        for (url, want) in benign {
            if *family == "kanban" && kanban_text_fails(url) {
                continue;
            }
            for level in LEVELS {
                assert_eq!(
                    hrefs(&with(level, extra), &source(url)),
                    [Some(want.to_owned())],
                    "{family} {level} {url}"
                );
            }
        }
    }
    // `encodeEntities` also takes `#106;` after a literal `&`.
    for level in LEVELS {
        assert_eq!(
            hrefs(&config(level), "sequenceDiagram\nparticipant A\nlink A: Go @ /a&#106;\n"),
            [Some("/a&j".to_owned())],
            "{level}"
        );
    }
}

/// `loose` renders the same SVG as `strict` (no level skips the final
/// DOMPurify pass's trimming or its dropped attributes), and a script link
/// is dropped there as under `strict`.
#[test]
fn loose_renders_like_strict_and_drops_script_links() {
    let svg = |level: &str, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&with(level, &json!({"kanban": {"ticketBaseUrl": "https://x/#TICKET#"}}))));
        s.render_svg(source, "l").unwrap_or_else(|e| panic!("{source}: {}", e.message))
    };
    let sources = [
        "flowchart TD\nsubgraph S\nA[(db)]\nend\nA --> B\nclick A \"https://example.com\" \"  tip  \" _self\n",
        "---\nconfig:\n  look: handDrawn\n---\nflowchart LR\nA[(db)] --> B\n",
        "stateDiagram-v2\nA --> B\nclick A \"https://a.test\" \"tip\"\n",
        "kanban\n  a[A]\n    b[B]@{ ticket: 'MC-1 ' }\n",
        "sequenceDiagram\nparticipant A\nlink A: Go @ https://a.test\nA->>A: hi\n",
        "gantt\ndateFormat YYYY-MM-DD\nsection S\nTask :a, 2024-01-01, 3d\n",
        "architecture-beta\nservice a(server)[A]\nservice b(server)[B]\na:R -- L:b\n",
        "mindmap\nroot\n  child\n",
        "usecase-beta\nA(Alpha) <<primary>>\nB(Beta)",
        "pie\n\"a\" : 1\n",
    ];
    for source in sources {
        assert_eq!(svg("loose", source), svg("strict", source), "{source}");
    }
    let out = svg("loose", "flowchart TD\nA[a]\nclick A \"#106;avascript#58;alert(1)\" _self\n");
    assert!(!out.contains("xlink:href"), "{out}");
    for (family, source, extra) in &families() {
        let got = hrefs(&with("loose", extra), &source("#106;avascript#58;alert(1)"));
        assert!(got.iter().all(Option::is_none), "{family}: {got:?}");
    }
}

/// A label's link inside a linked node is drawn as its text (Mermaid 13's
/// `NESTED_LINK`); a node link that was refused is none.
#[test]
fn links_do_not_nest() {
    let outer = "https://a.example";
    let inner = "https://b.example";
    let html = format!("see <a href='{inner}'>in</a>");
    for source in [
        format!("flowchart LR\n A[\"{html}\"]\n click A \"{outer}\""),
        format!("flowchart LR\n A[\"`see [in]({inner})`\"]\n click A \"{outer}\""),
        format!("classDiagram\n class A[\"{html}\"]\n link A \"{outer}\""),
    ] {
        let mut s = EngineSession::new(crate::fonts::default());
        let svg = s.render_svg(&source, "l").unwrap();
        assert_eq!(hrefs(&json!({}), &source), [Some(outer.to_owned())], "{source}");
        assert!(svg.contains(">see in</tspan>"), "{source}: {svg}");
        let kinds: Vec<_> = s.warnings().iter().map(|w| w.kind).collect();
        assert_eq!(kinds, [crate::engine::WarningKind::UnsupportedMarkup], "{source}");
    }
    for source in [
        format!("flowchart LR\n A[\"{html}\"]"),
        format!("flowchart LR\n A[\"{html}\"]\n click A \"javascript:alert(1)\""),
    ] {
        let links: Vec<_> = hrefs(&json!({}), &source).into_iter().flatten().collect();
        assert_eq!(links, [inner], "{source}");
    }
}

/// `#name;` with a name Mermaid 13 does not decode stays as written, in
/// labels, plain texts and link targets.
#[test]
fn unknown_entities_stay_as_written() {
    let mut s = EngineSession::new(crate::fonts::default());
    for source in [
        "flowchart LR\n A[\"#bogus; #alpha; #amp;\"]",
        "flowchart LR\n A[\"`#bogus; #alpha; #amp;`\"]",
        "flowchart LR\n A -- \"#bogus; #alpha; #amp;\" --> B",
        "sequenceDiagram\n A->>B: #bogus; #alpha; #amp;",
        "classDiagram\n class A[\"#bogus; #alpha; #amp;\"]",
        "pie title #bogus; #alpha; #amp;\n \"a\" : 1",
        "kanban\n a[#bogus; #alpha; #amp;]",
    ] {
        let svg = s.render_svg(source, "e").unwrap();
        assert!(svg.contains("#bogus; #alpha; &amp;"), "{source}: {svg}");
    }
    let link = "flowchart LR\n A[x]\n click A \"https://a.example/p#sec;q\"";
    assert_eq!(hrefs(&json!({}), link), [Some("https://a.example/p#sec;q".to_owned())]);
    // A gantt task's link holds its bar and its label, after the others
    // (Mermaid 13); the last `click` counts, a link in the label is its text.
    let gantt = |tail: &str| format!("gantt\n dateFormat YYYY-MM-DD\n A :a, 2024-01-01, 5d\n <a href='/l'>B</a> :b, 2024-01-02, 5d\n{tail}");
    let source = gantt(" click a,b href \"https://x.example\"\n click a call f() href \"https://a.example/?q=1&r=2\"\n");
    let links = [Some("https://a.example/?q=1&r=2".to_owned()), Some("https://x.example".to_owned())];
    assert_eq!(hrefs(&json!({}), &source), links);
    let mut s = EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(&source, "l").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    for a in doc.descendants().filter(|n| n.tag_name().name() == "a") {
        let tags: Vec<_> = a.descendants().map(|n| n.tag_name().name()).collect();
        assert!(tags.contains(&"rect") && tags.contains(&"text"), "{tags:?}");
    }
    assert_eq!(hrefs(&json!({}), &gantt(" click b call f()\n")), [Some("/l".to_owned())]);
    // The link check reads the code as the character it could stand for,
    // in a label's link too.
    for url in [
        "java#Tab;script:alert(1)",
        "#Tab;javascript:alert(1)",
        "javascript#NewLine;:alert(1)",
        "java%23Tab;script:alert(1)",
    ] {
        for source in [
            format!("flowchart LR\n A[x]\n click A \"{url}\""),
            format!("flowchart LR\n A[\"<a href='{url}'>x</a>\"]"),
            format!("gantt\n dateFormat YYYY-MM-DD\n A :a, 2024-01-01, 5d\n click a href \"{url}\""),
        ] {
            assert!(hrefs(&json!({}), &source).iter().all(Option::is_none), "{source}");
        }
    }
}

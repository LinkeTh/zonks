//! HTML labels against script and out-of-subset markup: whatever the
//! family and the security level, a label either fails
//! explicitly or reaches the SVG as subset text, with nothing executable
//! (no script or foreign elements, event handlers, script or data URLs, or
//! active CSS).
use super::*;

/// Label payloads (no `"`, which ends the label in the sources below).
const PAYLOADS: &[&str] = &[
    "<script>alert(1)</script>",
    "<SCRIPT SRC=//x.test/a.js></SCRIPT>",
    "<style>*{fill:red}</style>x",
    "<iframe srcdoc='<script>alert(1)</script>'></iframe>",
    "<object data='javascript:alert(1)'></object>",
    "<embed src='javascript:alert(1)'>",
    "<svg onload=alert(1)>",
    "<svg><script>alert(1)</script></svg>",
    "<math><mi xlink:href='javascript:alert(1)'>x</mi></math>",
    "<b><svg><a xlink:href='javascript:alert(1)'>x</a></svg></b>",
    "<foreignObject><div>x</div></foreignObject>",
    "<template><script>alert(1)</script></template>",
    "<noscript><p title='</noscript><img src=x onerror=alert(1)>'></noscript>",
    "<textarea><b>x</b></textarea>",
    "<form><button formaction='javascript:alert(1)'>x</button></form>",
    "<div onclick='alert(1)'>x</div>",
    "<b onclick='alert(1)' onmouseover=alert(1)>x</b>",
    "<img src=x onerror=alert(1)>",
    "<img src='javascript:alert(1)'>",
    "<img src='data:image/svg+xml,<svg onload=alert(1)>'>",
    "<span srcdoc='<script>alert(1)</script>'>x</span>",
    "<span xlink:href='javascript:alert(1)'>x</span>",
    "<a href='javascript:alert(1)'>x</a>",
    "<a href='JaVaScRiPt&colon;alert(1)'>x</a>",
    "<a href='&#106;avascript:alert(1)'>x</a>",
    "<a href='data:text/html,<script>alert(1)</script>'>x</a>",
    "<span style='background: url(javascript:alert(1))'>x</span>",
    "<span style='background: u\\72l(x)'>x</span>",
    "<span style='color: expression(alert(1))'>x</span>",
    "<span style='--x: url(x)'>x</span>",
    "<span style='color: red; } svg { fill: red'>x</span>",
    "<!-- x --><b>x</b>",
    "<b><!--</b><img src=x onerror=alert(1)>--></b>",
    "<![CDATA[<script>alert(1)</script>]]>",
    "<?xml version='1.0'?><b>x</b>",
    "<!DOCTYPE html><b>x</b>",
    "<b><i>x</b></i></p></span><script>alert(1)",
    "<<script>script>alert(1)<</script>/script>",
    "<scr<script>ipt>alert(1)</script>",
    "<b title='x' title='<script>'>x</b>",
    // Unknown elements are unwrapped: their attributes go, their content is
    // checked as usual.
    "<atbsuf onclick='alert(1)' style='background:url(javascript:alert(1))'>x</atbsuf>",
    "<x-y href='javascript:alert(1)'><script>alert(1)</script></x-y>",
    "<foo><img src=x onerror=alert(1)></foo>",
    "<b><foo>x</b><svg onload=alert(1)></foo>",
    "<foo><title>x</title></foo>",
];

type Source = fn(&str) -> String;

/// Families whose labels take HTML, each with a source for a label, and an
/// event model's data, which is drawn as written.
const FAMILIES: [(&str, Source); 5] = [
    ("flowchart node", |l| format!("flowchart TD\nA[\"{l}\"] --> B\n")),
    ("flowchart edge", |l| format!("flowchart TD\nA -->|\"{l}\"| B\n")),
    ("state", |l| format!("stateDiagram-v2\nstate \"{l}\" as A\nA --> B\n")),
    ("mindmap", |l| format!("mindmap\n  root[\"{l}\"]\n    child\n")),
    ("eventmodeling", |l| {
        format!("eventmodeling\ntf 01 cmd Shop.Place {{ {l} }}\ntf 02 evt Orders.Placed ->> 01\n")
    }),
];

fn configs() -> Vec<serde_json::Value> {
    // `unknown` takes Mermaid's fallback for other levels (markup escaped).
    ["strict", "antiscript", "sandbox", "loose", "unknown"]
        .map(|level| json!({ "securityLevel": level }))
        .into()
}

/// What a browser would run or fetch from an SVG: script and foreign
/// elements, event handlers, URLs outside the link policy, active CSS.
fn executable(svg: &str) -> Vec<String> {
    const ELEMENTS: &[&str] = &[
        "script",
        "foreignObject",
        "iframe",
        "object",
        "embed",
        "img",
        "div",
        "math",
        "template",
        "form",
        "button",
        "input",
        "textarea",
        "noscript",
        "animate",
        "set",
        "handler",
        "listener",
    ];
    let doc = roxmltree::Document::parse(svg).unwrap_or_else(|e| panic!("{e}\n{svg}"));
    let root = doc.root_element();
    let mut found = vec![];
    for n in doc.descendants().filter(|n| n.is_element()) {
        let name = n.tag_name().name();
        if ELEMENTS.contains(&name) || (name == "svg" && n != root) {
            found.push(format!("element {name}"));
        }
        // One stylesheet, Mermaid's, as the root's child.
        if name == "style" && n.parent() != Some(root) {
            found.push("nested style".into());
        }
        for a in n.attributes() {
            let (key, value) = (a.name().to_ascii_lowercase(), a.value().to_ascii_lowercase());
            let compact: String = value.chars().filter(|c| !c.is_whitespace()).collect();
            if key.starts_with("on") {
                found.push(format!("handler {key}"));
            }
            if matches!(key.as_str(), "href" | "src") && super::links::dangerous(a.value()) {
                found.push(format!("{key}={value}"));
            }
            if ["javascript:", "vbscript:", "data:text"].iter().any(|s| compact.contains(s)) {
                found.push(format!("{key}={value}"));
            }
            if key == "style" && ["url(", "expression(", "\\"].iter().any(|s| compact.contains(s)) {
                found.push(format!("style={value}"));
            }
        }
    }
    found
}

#[test]
fn html_labels_never_carry_executable_markup() {
    let mut rendered = 0;
    for (family, source) in FAMILIES {
        for config in configs() {
            let mut s = EngineSession::new(crate::fonts::default());
            s.initialize(Some(&config));
            for payload in PAYLOADS {
                let Ok(svg) = s.render_svg(&source(payload), "h") else {
                    continue;
                };
                rendered += 1;
                let found = executable(&svg);
                assert!(found.is_empty(), "{family} {config} {payload}: {found:?}");
            }
        }
    }
    // Labels with removed attributes (event handlers, refused links)
    // render, so the check above does not pass by failing every render.
    assert!(rendered > 20, "{rendered} renders");
}

/// Under every security level the engine renders (`strict`, `antiscript`,
/// `loose`, and `sandbox` as `strict`): tags outside Mermaid 13's drawn
/// set, of known names or not, are drawn as written text, never a failure
/// and never markup. (The escaping fallback of other levels is covered by
/// `zonks_html::sanitize`.)
#[test]
fn tags_outside_the_drawn_set_are_text_per_security_level() {
    let unknown = "p 7<atbsuf title=qzpayload onclick=alert(1)>3 0 <x-y>wsikuib</x-y>";
    for (family, source) in FAMILIES {
        for config in configs().into_iter().filter(|c| c["securityLevel"] != "unknown") {
            let mut s = EngineSession::new(crate::fonts::default());
            s.initialize(Some(&config));
            for label in [unknown, "<div>x</div>", "<x-y><title>x</title></x-y>", "<foo><table>"] {
                let svg = s
                    .render_svg(&source(label), "h")
                    .unwrap_or_else(|e| panic!("{family} {config} {label}: {}", e.message));
                assert!(executable(&svg).is_empty(), "{family} {config} {label}");
            }
            let svg = s.render_svg(&source(unknown), "h").unwrap();
            assert!(svg.contains("wsikuib") && svg.contains("&lt;atbsuf"), "{family} {config}");
        }
    }
}

/// The subset itself renders in every family that reads it, so the payload matrix runs
/// through the label path.
#[test]
fn subset_labels_render_in_every_family() {
    for (family, source) in FAMILIES.into_iter().filter(|(family, _)| *family != "eventmodeling") {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&json!({"securityLevel": "strict"})));
        let svg = s
            .render_svg(&source("<b>bold</b> <i>it</i><br>next"), "h")
            .unwrap_or_else(|e| panic!("{family}: {}", e.message));
        assert!(executable(&svg).is_empty(), "{family}");
        assert!(svg.contains("bold") && svg.contains("next"), "{family}");
        let removed = s
            .render_svg(&source("<b onclick='alert(1)'>bold</b>"), "h")
            .unwrap_or_else(|e| panic!("{family}: {}", e.message));
        assert!(executable(&removed).is_empty(), "{family}");
        assert!(!removed.contains("alert"), "{family}");
    }
}

/// Mermaid 13 draws tags outside its set as written with one warning per
/// render, and decodes only its own entity names.
#[test]
fn literal_tags_warn_once_and_unknown_entities_stay_text() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(None);
    let svg = s
        .render_svg(
            "flowchart LR\n  A[List<T> <div>d</div>] --> B[<code>c</code> &alpha; &copy; <ins>u</ins>]\n",
            "h",
        )
        .unwrap();
    assert!(svg.contains("List&lt;T&gt;") && svg.contains("&lt;div&gt;d&lt;/div&gt;"), "{svg}");
    assert!(svg.contains("&amp;alpha;") && svg.contains('\u{a9}'), "{svg}");
    assert!(svg.contains("<tspan text-decoration=\"underline\">u<"), "{svg}");
    let literal: Vec<_> = s.warnings().iter().filter(|w| w.message == crate::text::sanitize::LITERAL_TAGS).collect();
    assert_eq!(literal.len(), 1, "{:?}", s.warnings());
    // Drawn tags alone warn nothing.
    s.render_svg("flowchart LR\n  A[<b>b</b> a < b]\n", "h").unwrap();
    assert!(s.warnings().is_empty(), "{:?}", s.warnings());
}

/// A written `\n` breaks the line in every label (Mermaid 13), also where
/// Mermaid 12 drew it as text, except inside `$$…$$` math.
#[test]
fn written_line_breaks_break_in_every_label() {
    for source in [
        "sequenceDiagram\n  A->>B: one\\ntwo\n  Note right of B: one\\ntwo\n",
        "classDiagram\n  class T\n  note for T \"one\\ntwo\"\n",
        "flowchart LR\n  A[\"`one\\ntwo`\"]\n",
        "stateDiagram-v2\n  a --> b: one\\Ntwo\n",
    ] {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(None);
        let svg = s.render_svg(source, "h").unwrap_or_else(|e| panic!("{source}: {e}"));
        assert!(!svg.contains("one\\ntwo") && !svg.contains("one\\Ntwo"), "{source}: {svg}");
        assert!(svg.contains(">one<") && svg.contains(">two<"), "{source}: {svg}");
    }
}

/// Mermaid 13's `markdownAlwaysOn`: on by default for state (and er,
/// requirement, kanban, architecture, mindmap), off for class and
/// flowchart; a section's own value wins over the top-level one.
#[test]
fn markdown_always_on_follows_mermaid_13_defaults() {
    let render = |config: serde_json::Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        s.render_svg(source, "h").unwrap_or_else(|e| panic!("{source}: {e}"))
    };
    let bold = "<tspan font-weight=\"700\">";
    let class = "classDiagram\n  class A {\n    -String id\n  }\n  note for A \"**x**\"\n";
    let svg = render(json!({}), class);
    let bold_x = "<tspan font-weight=\"700\">x<";
    assert!(svg.contains("**x**") && !svg.contains(bold_x) && svg.contains(">-String id<"), "{svg}");
    assert!(render(json!({"class": {"markdownAlwaysOn": true}}), class).contains(bold_x));
    let state = "stateDiagram-v2\n  s1: a **b** `c`\n";
    let svg = render(json!({}), state);
    assert!(
        svg.contains(bold) && svg.contains("<tspan font-family=\"monospace\">c<") && !svg.contains('`'),
        "{svg}"
    );
    let svg = render(json!({"markdownAlwaysOn": false}), state);
    assert!(svg.contains("**b**") && !svg.contains(bold), "{svg}");
    let svg = render(json!({"markdownAlwaysOn": false, "state": {"markdownAlwaysOn": true}}), state);
    assert!(svg.contains(bold), "{svg}");
    let flowchart = "flowchart LR\n  A[**a** `c`\\n- one\\n- two]\n";
    assert!(render(json!({}), flowchart).contains("**a**"));
    let svg = render(json!({"flowchart": {"markdownAlwaysOn": true}}), flowchart);
    assert!(
        svg.contains(bold) && svg.contains("\u{2022} one") && svg.contains("\u{2022} two"),
        "{svg}"
    );
}

/// `markdownAlwaysOn` by layer (Mermaid 13): the diagram's text before
/// `initialize`, in each the section's value before the top-level one; a
/// type built on another reads that one's section too.
#[test]
fn markdown_always_on_resolves_by_layer() {
    let read = |config: serde_json::Value, source: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "h").unwrap_or_else(|e| panic!("{source}: {e}"));
        let warned = s.warnings().iter().any(|w| w.message.contains("Markdown is read only"));
        assert_eq!(warned, svg.contains("**a**"), "{svg}");
        !warned
    };
    let off = json!({"flowchart": {"markdownAlwaysOn": false}});
    let on = json!({"flowchart": {"markdownAlwaysOn": true}});
    let init = |value: &str| format!("%%{{init: {value}}}%%\nflowchart LR\n  A[**a**]\n");
    assert!(read(off.clone(), &init("{'markdownAlwaysOn': true}")));
    assert!(!read(on.clone(), &init("{'markdownAlwaysOn': false}")));
    assert!(read(off, &init("{'flowchart': {'markdownAlwaysOn': true}, 'markdownAlwaysOn': false}")));
    assert!(read(on.clone(), &init("{'markdownAlwaysOn': 'no'}")));
    let lanes = "swimlane\n  subgraph s\n  A[**a**]\n  end\n";
    assert!(read(on, lanes) && !read(json!({}), lanes));
    assert!(read(
        json!({"swimlane": {"markdownAlwaysOn": true}, "flowchart": {"markdownAlwaysOn": false}}),
        lanes
    ));
}

/// Markdown in a plain label is drawn as written and warns once (Mermaid
/// 13's `MARKDOWN_NOT_READ`), in every label of a type that does not read
/// it; Markdown strings and `markdownAlwaysOn` types do not warn.
#[test]
fn unread_markdown_warns() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(None);
    let mut warnings = |source: &str| {
        s.render_svg(source, "h").unwrap_or_else(|e| panic!("{source}: {e}"));
        let warnings = s.warnings().iter().filter(|w| w.message == crate::text::not_read::MARKDOWN_NOT_READ);
        assert!(warnings.clone().all(|w| w.kind == crate::WarningKind::UnsupportedMarkup));
        warnings.count()
    };
    for source in [
        "flowchart LR\n  A[\"x *y*\"] --> B[\"**z**\"]\n",
        "flowchart LR\n  A -->|\"_y_\"| B\n",
        "flowchart LR\n  A[\"[docs](https://x.org)\"]\n",
        "flowchart LR\n  subgraph s[\"*x*\"]\n  A\n  end\n",
        "---\ntitle: a *b*\n---\nflowchart LR\n  A\n",
        "classDiagram\n  class A {\n    +f(*x*) int\n  }\n",
        "classDiagram\n  A --> B : *x*\n",
        "block\n  a[\"*x*\"]\n",
        "sequenceDiagram\n  A->>B: *x*\n",
        "sequenceDiagram\n  participant A as *x*\n  A->>A: y\n",
        "sequenceDiagram\n  box *x*\n  participant A\n  end\n  A->>A: y\n",
        "sequenceDiagram\n  title *x*\n  A->>A: y\n",
        "zenuml\n  A->B: *x*\n",
    ] {
        assert_eq!(warnings(source), 1, "{source}");
    }
    for source in [
        "flowchart LR\n  A[\"`x *y*`\"] --> snake_case_id[\"my_file_name.ts 2*3*4\"]\n",
        "classDiagram\n  class A {\n    +f()* int\n    +snake_case_name() int\n  }\n",
        "sequenceDiagram\n  A->>B: \"`*x*`\"\n",
        "stateDiagram-v2\n  a : *x*\n",
        "---\ntitle: a *b*\n---\nmindmap\n  a[*x*]\n",
        "erDiagram\n  A ||--o{ B : \"*x*\"\n",
        "json\n  {\"a\": \"*x*\"}\n",
        "gitGraph\n  commit id: \"*x*\"\n",
    ] {
        assert_eq!(warnings(source), 0, "{source}");
    }
    s.initialize(Some(&json!({"markdownAlwaysOn": true})));
    s.render_svg("sequenceDiagram\n  A->>B: *x*\n", "h").unwrap();
    assert!(s.warnings().is_empty(), "{:?}", s.warnings());
}

/// Markdown links (`[text](url "title")`) are SVG links (Mermaid 13).
#[test]
fn markdown_links_are_svg_links() {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(None);
    let svg = s
        .render_svg("flowchart LR\n  A[\"`see [docs](https://x.org 'Tip') now`\"]\n", "h")
        .unwrap();
    assert!(
        svg.contains(r#"<a xlink:href="https://x.org" target="_blank" rel="noopener noreferrer">"#),
        "{svg}"
    );
    assert!(svg.contains("<title>Tip</title>docs"), "{svg}");
}

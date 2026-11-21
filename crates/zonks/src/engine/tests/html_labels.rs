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

/// Families whose labels take HTML, each with a source for a label.
const FAMILIES: [(&str, Source); 5] = [
    ("flowchart node", |l| format!("flowchart TD\nA[\"{l}\"] --> B\n")),
    ("flowchart edge", |l| format!("flowchart TD\nA -->|\"{l}\"| B\n")),
    ("state", |l| format!("stateDiagram-v2\nstate \"{l}\" as A\nA --> B\n")),
    ("mindmap", |l| format!("mindmap\n  root[\"{l}\"]\n    child\n")),
    // An inline data block (a frame's quoted text is not drawn).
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
/// `loose`; `sandbox` and other values fail explicitly): unknown elements
/// are unwrapped (their text kept, the
/// element and its attributes dropped), while known elements outside the
/// subset and DOMPurify's `FORBID_CONTENTS` keep failing. (The escaping
/// fallback of other levels is covered by `zonks_html::sanitize`.)
#[test]
fn unknown_elements_are_unwrapped_per_security_level() {
    let unknown = "p 7<atbsuf title=qzpayload onclick=alert(1)>3 0 <x-y>wsikuib</x-y>";
    for (family, source) in FAMILIES {
        for config in configs()
            .into_iter()
            .filter(|c| !matches!(c["securityLevel"].as_str(), Some("sandbox" | "unknown")))
        {
            let mut s = EngineSession::new(crate::fonts::default());
            s.initialize(Some(&config));
            let svg = s
                .render_svg(&source(unknown), "h")
                .unwrap_or_else(|e| panic!("{family} {config}: {}", e.message));
            assert!(executable(&svg).is_empty(), "{family} {config}");
            assert!(svg.contains("wsikuib"), "{family} {config}");
            assert!(!svg.contains("atbsuf"), "{family} {config}");
            assert!(!svg.contains("qzpayload"), "{family} {config}");
            for known in ["<div>x</div>", "<x-y><title>x</title></x-y>", "<foo><table>"] {
                let result = s.render_svg(&source(known), "h");
                assert!(result.is_err(), "{family} {config} {known}");
            }
        }
    }
}

/// The subset itself renders in every family, so the payload matrix runs
/// through the label path.
#[test]
fn subset_labels_render_in_every_family() {
    for (family, source) in FAMILIES {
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

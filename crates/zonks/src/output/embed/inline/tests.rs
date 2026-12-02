use super::*;

fn style_of(svg: &str, id: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(svg).unwrap();
    let node = doc.descendants().find(|n| n.attribute("id") == Some(id))?;
    node.attribute("style").map(str::to_owned)
}

#[test]
fn rules_land_in_style_attributes_by_specificity_and_the_sheet_goes() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" id="s"><style>#s .c rect{fill:red;stroke:blue}#s .c:not(.lane) rect{fill:green}rect{stroke-width:2px}</style><g class="c"><rect id="a" width="1" height="1"/></g><g class="c lane"><rect id="b" width="1" height="1"/></g></svg>"#;
    let out = inline_styles(svg).unwrap();
    assert!(!out.contains("<style>"), "{out}");
    // `:not()` matches, and its extra class outranks the plain rule.
    assert_eq!(style_of(&out, "a").unwrap(), "fill: green; stroke: blue; stroke-width: 2px");
    assert_eq!(style_of(&out, "b").unwrap(), "fill: red; stroke: blue; stroke-width: 2px");
}

#[test]
fn the_inline_style_wins_unless_a_rule_is_important_and_vars_resolve() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>g{--ink:#123456}rect{fill:red !important;stroke:var(--ink)}text{fill:var(--none)}</style><g><rect id="r" style="fill:blue;stroke-width:3" width="1" height="1"/><text id="t">x</text></g></svg>"#;
    let out = inline_styles(svg).unwrap();
    assert_eq!(style_of(&out, "r").unwrap(), "fill: red; stroke: #123456; stroke-width: 3");
    // An undefined var() with no fallback makes the declaration invalid.
    assert_eq!(style_of(&out, "t").unwrap(), "");
}

#[test]
fn untouched_elements_keep_their_text() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>.x{fill:red}</style><rect id="r" width="1" height="1" fill="blue"/><text id="t" xml:space="preserve">a &amp; b</text></svg>"#;
    let out = inline_styles(svg).unwrap();
    assert!(out.contains(r#"<rect id="r" width="1" height="1" fill="blue"/>"#), "{out}");
    assert!(out.contains(r#"<text id="t" xml:space="preserve">a &amp; b</text>"#), "{out}");
}

#[test]
fn quotes_in_values_are_escaped() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>text{font-family:"Recursive Variable",arial}</style><text id="t">x</text></svg>"#;
    let out = inline_styles(svg).unwrap();
    assert!(out.contains(r#"style="font-family: &quot;Recursive Variable&quot;,arial""#), "{out}");
    assert_eq!(style_of(&out, "t").unwrap(), r#"font-family: "Recursive Variable",arial"#);
    // A single-quoted `style` keeps its quotes and stays well-formed.
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>text{font-family:'A B'}</style><text id="t" style='fill:red'>x</text></svg>"#;
    let out = inline_styles(svg).unwrap();
    assert_eq!(style_of(&out, "t").unwrap(), "fill: red; font-family: 'A B'");
}

#[test]
fn a_selector_outside_the_subset_fails_and_names_it() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>:is(rect){fill:red}</style><rect/></svg>"#;
    let InlineStylesError::Css(message) = inline_styles(svg).unwrap_err() else {
        panic!("a CSS error");
    };
    assert!(message.contains(":is(rect)"), "{message}");
    assert!(matches!(inline_styles("<svg"), Err(InlineStylesError::Xml(_))));
}

#[test]
fn deep_documents_do_not_overflow_the_stack() {
    let depth = 100_000;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg"><style>g{{fill:red}}</style>{}<rect id="r"/>{}</svg>"#,
        "<g>".repeat(depth),
        "</g>".repeat(depth)
    );
    let out = inline_styles(&svg).unwrap();
    assert_eq!(out.matches(r#"<g style="fill: red">"#).count(), depth);
}

#[test]
fn rewritten_styles_keep_character_references_for_white_space() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>rect{fill:red}</style><rect id="r" style="stroke-dasharray:1&#10;&#9;2"/></svg>"#;
    let out = inline_styles(svg).unwrap();
    assert_eq!(style_of(&out, "r").unwrap(), "fill: red; stroke-dasharray: 1\n\t2");
}

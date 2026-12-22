//! `c4-beta`: the grammar's accept/reject cases and the content drawn, from
//! Mermaid 13's `beta/parse.spec.ts`, `recovery.spec.ts`, `c4beta.spec.ts`
//! and the `e2e/diagrams/c4beta` fixtures.
use super::parser::{DiagramKind, ElementKind, Statement, parse};
use crate::engine::{EngineSession, WarningKind};

/// The SVG and the warnings of `source`.
fn render(source: &str) -> (String, Vec<(WarningKind, String)>) {
    let mut s = EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap_or_else(|e| panic!("{source}: {e}"));
    (svg, s.warnings().iter().map(|w| (w.kind, w.message.clone())).collect())
}

/// Every `<text>`'s characters, its `<tspan>`s joined, its rows (a label's
/// lines) on lines of their own.
fn texts(svg: &str) -> Vec<String> {
    let xml = roxmltree::Document::parse(svg).unwrap();
    let chars = |n: roxmltree::Node<'_, '_>| -> String { n.descendants().filter(|d| d.is_text()).map(|d| d.text().unwrap()).collect() };
    xml.descendants()
        .filter(|n| n.has_tag_name("text"))
        .map(|n| {
            let rows: Vec<String> = n
                .children()
                .filter(|c| c.attribute("class").is_some_and(|c| c.contains("row")))
                .map(chars)
                .collect();
            if rows.is_empty() { chars(n) } else { rows.join("\n") }
        })
        .collect()
}

/// The legend's texts.
fn legend(svg: &str) -> Vec<String> {
    let xml = roxmltree::Document::parse(svg).unwrap();
    let g = xml.descendants().find(|n| n.attribute("class") == Some("c4-legend")).expect("a legend");
    g.children()
        .filter(|n| n.has_tag_name("text"))
        .map(|n| n.text().unwrap_or("").to_owned())
        .collect()
}

fn fails(source: &str) -> String {
    let mut s = EngineSession::new(crate::fonts::default());
    match s.render_svg(source, "m") {
        Ok(_) => panic!("{source}: rendered"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn reads_elements_nesting_relations_and_statements() {
    let doc = parse(
        "c4-beta container\ntitle Payments %% not part of it\naccTitle: Payments view\naccDescr {\n  Two systems\n  that talk\n}\ndirection LR\nlegend off\nperson p \"Payer\" \"Pays bills.\" :::external\nsoftwareSystem s \"Shop\" {\n  container api \"API\" \"Serves.\" \"Kotlin\" :::team :::async\n}\np --> api : \"Buys \\\"stuff\\\"\" \"HTTPS\" :::sync\nstyle team shape:cylinder, fill:#1f2937",
    )
    .unwrap();
    assert_eq!(doc.kind, DiagramKind::Container);
    let s = &doc.statements;
    assert_eq!(s[0], Statement::Title("Payments".into()));
    assert_eq!(s[1], Statement::AccTitle("Payments view".into()));
    assert_eq!(s[2], Statement::AccDescr("Two systems\nthat talk".into()));
    let Statement::Element(shop) = &s[6] else { panic!("{:?}", s[6]) };
    assert_eq!((shop.kind, shop.children.len()), (ElementKind::SoftwareSystem, 1));
    assert_eq!(shop.children[0].technology.as_deref(), Some("Kotlin"));
    assert_eq!(shop.children[0].tags, ["team", "async"]);
    let Statement::Relation(r) = &s[7] else { panic!() };
    assert_eq!(r.description.as_deref(), Some("Buys \"stuff\""));
    assert_eq!((r.start, r.end, r.tags.as_slice()), (false, true, ["sync".to_owned()].as_slice()));
    let Statement::Style(st) = &s[8] else { panic!() };
    assert_eq!(st.entries, [("shape".into(), "cylinder".into()), ("fill".into(), "#1f2937".into())]);
}

#[test]
fn arrows_set_direction_and_heads() {
    let doc = parse("c4-beta\na <-- c : \"x\"\nb <--> a\na-b---c\nd---a-b\nc-->d").unwrap();
    let rels: Vec<_> = doc
        .statements
        .iter()
        .map(|s| match s {
            Statement::Relation(r) => (r.from.as_str(), r.to.as_str(), r.start, r.end),
            _ => panic!(),
        })
        .collect();
    assert_eq!(
        rels,
        [
            ("c", "a", false, true),
            ("b", "a", true, true),
            ("a-b", "c", false, false),
            ("d", "a-b", false, false),
            ("c", "d", false, true)
        ]
    );
}

#[test]
fn any_word_but_the_six_is_an_id() {
    let doc = parse(
        "c4-beta\nsoftwareSystem softwareSystem \"System\"\nperson on \"On\"\ncontainer 3ds \"3-D\"\nperson c4-beta \"H\"\nperson legend-svc \"L\"\ncontainer --> softwareSystem",
    )
    .unwrap();
    assert_eq!(doc.statements.len(), 6);
    assert!(matches!(&doc.statements[5], Statement::Relation(r) if r.from == "container"));
}

#[test]
fn steps_comments_crlf_and_empty_bodies() {
    let doc = parse("c4-beta dynamic %% h\r\ngroup g \"G\" {}\r\nsoftwareSystem s \"S\" {\r\n}\r\nperson p \"P %% not a comment\" %% c\r\n2: p --> s\r\n3:p-->3\r\n").unwrap();
    assert_eq!(doc.kind, DiagramKind::Dynamic);
    assert!(matches!(&doc.statements[2], Statement::Element(e) if e.name == "P %% not a comment"));
    assert!(matches!(&doc.statements[3], Statement::Relation(r) if r.step == Some(2)));
    assert!(matches!(&doc.statements[4], Statement::Relation(r) if r.step == Some(3) && r.to == "3"));
}

/// `recovery.spec.ts`'s sources: each has an error.
#[test]
fn rejects_what_mermaid_13_rejects() {
    for body in [
        "person",
        "person a",
        "person \"no id\"",
        "person b \"B\" extra",
        "a --> ",
        "--> a",
        "2:",
        "direction",
        "direction XY",
        "legend maybe",
        "style a",
        "style a fill",
        "style a fill:",
        "}",
        "{",
        "person a \"A\" {\n  person b \"B\"",
        "softwareSystem s \"S\"\n{\n}",
        "person a \"A\" {\n  a --> a\n}",
        "accDescr { never closed",
        "accTitle Payments",
        "person a \"never closed",
        "person a \"A\" ;",
        "person a \"A\" \"b\" \"c\" \"d\"",
        "a ---> b",
        "a ---- b",
        "a b c",
        "Person a \"A\"",
    ] {
        assert!(parse(&format!("c4-beta container\n{body}")).is_err(), "{body:?}");
    }
    assert!(parse("c4-beta landscape\n").unwrap_err().message.contains("unknown diagram kind"));
    assert!(parse("person a \"A\"").is_err());
}

#[test]
fn an_unreadable_style_value_drops_its_line() {
    let doc = parse("c4-beta\nstyle bad fill:#12\nstyle worse fill:rgb(1, 2\nstyle ok fill:#123").unwrap();
    assert_eq!(doc.unreadable, ["fill:#12", "fill:rgb(1, 2"]);
    assert_eq!(doc.statements.len(), 1);
}

#[test]
fn detection_is_word_bounded() {
    assert_eq!(crate::config::detect_type("c4-beta\n"), Some("c4beta"));
    assert_eq!(crate::config::detect_type("  c4-beta container"), Some("c4beta"));
    assert_eq!(crate::config::detect_type("c4-betax\n"), None);
    assert_eq!(crate::config::detect_type("c4-beta-x\n"), None);
    assert_eq!(crate::config::detect_type("C4Context\n"), Some("c4"));
}

const NESTED: &str = "---
title: ignored
---
c4-beta container
title Internet Banking - Containers
person customer \"Personal Customer\" \"A customer of the bank.\"
softwareSystem banking \"Internet Banking\" {
  group web \"Web tier\" {
    container spa \"Single-Page App\" \"Delivers the UI.\" \"TypeScript\"
  }
  container api \"API Application\" \"Serves JSON.\" \"Kotlin\"
  container db \"Database\" \"Stores accounts.\" \"PostgreSQL\" :::store
}
softwareSystem mainframe \"Mainframe Banking\" :::external
deploymentNode dc \"Data centre\" \"Racks.\" \"Linux\" instances \"2..4\" {
  infrastructureNode lb \"Load balancer\" \"\" \"nginx\"
}
customer --> spa : \"Uses\" \"HTTPS\"
spa --> api : \"Calls\"
api --> db : \"Reads and writes\" \"SQL\"
api <-- mainframe : \"Reads accounts from\"
style store shape:cylinder
";

#[test]
fn draws_every_name_header_type_line_and_label() {
    let (svg, warnings) = render(NESTED);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(svg.contains("aria-roledescription=\"c4beta\""));
    let all = texts(&svg).join("\n");
    for part in [
        "Internet Banking - Containers",
        "Personal Customer",
        "[Person]",
        "A customer of the bank.",
        "Single-Page App",
        "[Container: TypeScript]",
        "Internet Banking",
        "Web tier",
        "Mainframe Banking",
        "[Software System]",
        "Data centre",
        "[Linux] x2..4",
        "Load balancer",
        "[Infrastructure Node: nginx]",
        "Uses",
        "[HTTPS]",
        "Reads accounts from",
        "Legend",
        "External Software System",
        "Infrastructure Node",
    ] {
        assert!(all.contains(part), "{part}: {all}");
    }
    assert!(!all.contains("ignored"));
    // The store is a cylinder; the boundary frames are drawn.
    assert!(svg.contains("c4-shape c4-container"));
    assert_eq!(svg.matches("class=\"c4-legend\"").count(), 1);
}

#[test]
fn numbers_the_steps_of_a_dynamic_diagram_only() {
    let body = "person u \"User\"\nsoftwareSystem s \"Shop\"\n1: u --> s : \"Enters credentials\"\n2: s --> u : \"Returns a token\" \"JSON\"\n";
    let (svg, warnings) = render(&format!("c4-beta dynamic\n{body}"));
    assert!(warnings.is_empty());
    let all = texts(&svg);
    assert!(all.iter().any(|t| t == "1. Enters credentials"), "{all:?}");
    assert!(all.iter().any(|t| t == "2. Returns a token"));
    let (svg, warnings) = render(&format!("c4-beta context\n{body}"));
    assert!(texts(&svg).iter().any(|t| t == "Enters credentials"));
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].0, WarningKind::InvalidValue);
    assert!(warnings[0].1.contains("`1:`, `2:`"), "{warnings:?}");
}

#[test]
fn drops_fields_mermaid_13_drops_with_a_warning() {
    let (svg, warnings) = render(
        "c4-beta context\nperson p \"Payer\" \"Pays bills.\" \"Browser\"\nsoftwareSystem s \"Shop\" \"Sells things.\" \"Java\"\ncontainer c \"Web\" \"\" \"JS\" instances \"3\"\np --> s : \"Buys from\"\nstyle odd foo:bar\n",
    );
    let all = texts(&svg).join("\n");
    assert!(!all.contains("Browser") && !all.contains("Java") && all.contains("[Container: JS]"));
    let messages: Vec<&str> = warnings.iter().map(|w| w.1.as_str()).collect();
    assert_eq!(messages.len(), 3, "{messages:?}");
    assert!(messages[0].contains("`p`, `s`"));
    assert!(messages[1].contains("`c`"));
    assert!(messages[2].contains("`foo:bar`"));
}

#[test]
fn unknown_ends_and_duplicate_ids_fail() {
    assert!(fails("c4-beta\nperson a \"A\"\na --> b\n").contains("names `b`"));
    assert!(fails("c4-beta\nsoftwareSystem s \"First\"\nsoftwareSystem s \"Second\"\n").contains("already declared"));
    // Ends resolve after the whole text.
    render("c4-beta\na --> b : \"Uses\"\nperson a \"A\"\nperson b \"B\"\n");
}

#[test]
fn styles_paint_elements_relations_and_the_legend() {
    let (svg, warnings) = render(
        "c4-beta container\ncontainer api \"API\" :::critical\ncontainer db \"Store\" :::store\nperson p \"P\"\napi --> db : \"Writes to\" :::async\np --- api : \"Uses\"\nstyle store shape:cylinder, fill:#1f2937, stroke:red\nstyle critical fill:hotpink, color:#fff\nstyle async line:dashed, stroke:#00f\nstyle person fill:notacolour\nstyle unused fill:#abc\n",
    );
    assert!(
        svg.contains("fill=\"#1f2937\"") && svg.contains("stroke=\"red\"") && svg.contains("fill=\"hotpink\""),
        "{svg}"
    );
    assert!(svg.contains("stroke-dasharray=\"3\""));
    assert!(svg.contains("stroke=\"#00f\""));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].1.contains("`fill:notacolour` in `style person`"));
    assert_eq!(legend(&svg), ["Legend", "Container", "Person", "store", "critical", "async"]);
    // `---` draws no arrowhead.
    let lines = svg.matches("<g class=\"marker").count();
    assert_eq!(lines, 1, "{svg}");
}

#[test]
fn stereotype_settings_and_legend_off() {
    let body = "c4-beta container\nlegend off\nperson p \"Clerk\"\nsoftwareSystem s \"Sys\"\ncontainer c \"C\" \"\" \"Rust\"\n";
    let hidden = |config: &str| texts(&render(&format!("---\nconfig:\n  c4beta:\n    {config}\n---\n{body}")).0);
    let all = hidden("hideStereotypes: [person]");
    assert!(!all.contains(&"[Person]".to_owned()) && all.contains(&"[Software System]".to_owned()));
    let all = hidden("showStereotypes: false");
    assert!(
        all.contains(&"[Rust]".to_owned()) && !all.contains(&"[Software System]".to_owned()),
        "{all:?}"
    );
    let (svg, _) = render(body);
    assert!(!svg.contains("c4-legend"));
    let (svg, _) = render(&format!("---\nconfig:\n  c4beta:\n    useMaxWidth: false\n---\n{body}"));
    assert!(!svg.contains("max-width"));
}

#[test]
fn line_breaks_escapes_and_boundaries_as_ends() {
    let (svg, _) = render(
        "c4-beta container\nsoftwareSystem s1 'Shop' \"Has \\\"escaped\\\" quotes\" {\n    container a \"A\" \"line one\\nline two\"\n}\nsoftwareSystem s2 \"Back\\\\slash\" {\n    container b \"B\"\n}\ns1 --> s2 : \"Settles with\"\n",
    );
    let all = texts(&svg);
    for part in ["Shop", "Has \"escaped\" quotes", "line one\nline two", "Back\\slash", "Settles with"] {
        assert!(all.iter().any(|t| t == part), "{part}: {all:?}");
    }
}

#[test]
fn legacy_c4_is_unchanged_by_a_c4beta_section() {
    let legacy = "C4Context\nPerson(a, \"A\")\n";
    let set = format!("---\nconfig:\n  c4beta:\n    useMaxWidth: false\n---\n{legacy}");
    assert_eq!(render(legacy).0, render(&set).0);
}

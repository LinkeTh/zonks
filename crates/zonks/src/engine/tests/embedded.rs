//! Embedded diagram blocks (Mermaid 13, ADR-15): `mermaid <id>["Title"] {…}`
//! in flowchart and state diagrams.
use super::*;

/// Mermaid 13.0.0's end-to-end cases of embedded blocks (`fixtures/embedded`).
const CASES: &[(&str, &str)] = &[
    (
        "flowchart-class-untitled",
        include_str!("../../../fixtures/embedded/flowchart-class-untitled.mmd"),
    ),
    (
        "flowchart-eventmodeling-data-indented",
        include_str!("../../../fixtures/embedded/flowchart-eventmodeling-data-indented.mmd"),
    ),
    (
        "flowchart-folded-in-subgraph",
        include_str!("../../../fixtures/embedded/flowchart-folded-in-subgraph.mmd"),
    ),
    ("flowchart-folded", include_str!("../../../fixtures/embedded/flowchart-folded.mmd")),
    (
        "flowchart-in-subgraph",
        include_str!("../../../fixtures/embedded/flowchart-in-subgraph.mmd"),
    ),
    (
        "flowchart-mindmap-and-pie",
        include_str!("../../../fixtures/embedded/flowchart-mindmap-and-pie.mmd"),
    ),
    (
        "flowchart-nested-four-deep",
        include_str!("../../../fixtures/embedded/flowchart-nested-four-deep.mmd"),
    ),
    (
        "flowchart-nested-three-levels",
        include_str!("../../../fixtures/embedded/flowchart-nested-three-levels.mmd"),
    ),
    (
        "flowchart-sequence-titled",
        include_str!("../../../fixtures/embedded/flowchart-sequence-titled.mmd"),
    ),
    (
        "flowchart-state-braces",
        include_str!("../../../fixtures/embedded/flowchart-state-braces.mmd"),
    ),
    (
        "flowchart-987-unmentioned-node",
        include_str!("../../../fixtures/embedded/flowchart-987-unmentioned-node.mmd"),
    ),
    (
        "state-eventmodeling-data-indented",
        include_str!("../../../fixtures/embedded/state-eventmodeling-data-indented.mmd"),
    ),
    (
        "state-flowchart-nested",
        include_str!("../../../fixtures/embedded/state-flowchart-nested.mmd"),
    ),
    (
        "state-folded-in-composite",
        include_str!("../../../fixtures/embedded/state-folded-in-composite.mmd"),
    ),
    ("state-folded", include_str!("../../../fixtures/embedded/state-folded.mmd")),
    ("state-in-composite", include_str!("../../../fixtures/embedded/state-in-composite.mmd")),
    (
        "state-sequence-titled",
        include_str!("../../../fixtures/embedded/state-sequence-titled.mmd"),
    ),
];

fn session() -> EngineSession {
    EngineSession::new(crate::fonts::default())
}

fn render(source: &str) -> std::result::Result<String, RenderError> {
    session().render_svg(source, "x")
}

/// The text the SVG draws (its text nodes, joined).
fn drawn_text(svg: &str) -> String {
    let doc = roxmltree::Document::parse(svg).expect("well-formed SVG");
    doc.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every element id is unique in the document.
fn assert_unique_ids(svg: &str) {
    let doc = roxmltree::Document::parse(svg).expect("well-formed SVG");
    let mut seen = std::collections::HashSet::new();
    for id in doc.descendants().filter_map(|n| n.attribute("id")) {
        assert!(seen.insert(id), "duplicate id {id}");
    }
}

#[test]
fn mermaid_13_cases_render_with_their_content() {
    for (name, source) in CASES {
        let svg = render(source).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_unique_ids(&svg);
        let text = drawn_text(&svg);
        let expect: &[&str] = match *name {
            "flowchart-sequence-titled" | "state-sequence-titled" => &["Login flow", "credentials", "token"],
            "flowchart-class-untitled" => &["User", "Order", "login()"],
            "flowchart-folded" => &["Login flow", "SEQUENCE", "CLASS", "Ideas", "leaf", "Later", "NOTADIAGRAMYET"],
            "flowchart-folded-in-subgraph" => &["Checkout flow", "SEQUENCE"],
            "flowchart-in-subgraph" => &["Data model", "USER", "ORDER", "places"],
            "flowchart-mindmap-and-pie" => &["Launch", "Docs", "Blog", "Share"],
            "flowchart-nested-four-deep" => &["Level 1", "Level 4", "Deepest"],
            "flowchart-nested-three-levels" => &["Checkout", "Payment", "charge", "approved", "Receipt"],
            "flowchart-state-braces" => &["Worker", "Fetching", "Lexing"],
            "state-flowchart-nested" => &["Review process", "Publishing", "Queued", "natural size"],
            "state-folded-in-composite" => &["Cart", "FLOWCHART", "Payment", "Card"],
            "state-folded" => &["Login flow", "SEQUENCE", "sign in"],
            "state-in-composite" => &["Order", "LineItem"],
            _ => &[],
        };
        for e in expect {
            assert!(text.contains(e), "{name}: {e} not drawn");
        }
    }
}

/// The examples of Mermaid 13's `embedded-diagrams.md`.
#[test]
fn the_documented_examples_render() {
    let examples = [
        "flowchart LR\n  Start --> login\n  mermaid login[\"Login flow\"] {\n    sequenceDiagram\n      User->>Server: credentials\n      Server-->>User: token\n  }\n  login --> Dashboard\n",
        "flowchart TD\n  subgraph Backend\n    mermaid model[\"Data model\"] {\n      erDiagram\n        USER ||--o{ ORDER : places\n    }\n  end\n  classDef embedded stroke:#888,stroke-dasharray:4\n  class model embedded\n",
        "stateDiagram-v2\n  [*] --> Idle\n  Idle --> checkout\n  mermaid checkout[\"Checkout\"] {\n    flowchart LR\n      Cart --> Pay --> Done\n  }\n  checkout --> [*]\n",
        "flowchart LR\n  A --> login\n  mermaid login[\"Login flow\"] {\n    sequenceDiagram\n      User->>Server: credentials\n  }\n  login@{ view: collapsed }\n",
        "flowchart LR\n  mermaid login[\"Login flow\"] {\n    ---\n    config:\n      sequence:\n        mirrorActors: false\n    ---\n    sequenceDiagram\n      User->>Server: credentials\n  }\n",
    ];
    for source in examples {
        render(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    }
    // `class` styles the block's frame.
    let svg = render(examples[1]).unwrap();
    assert!(svg.contains("embed-frame"), "{svg}");
}

#[test]
fn a_block_is_a_nested_svg_with_prefixed_ids() {
    let source = "flowchart LR\n  mermaid a_b[\"One\"] {\n    flowchart LR\n      n --> m\n  }\n  mermaid a.b {\n    flowchart LR\n      n --> m\n  }\n  a_b --> a.b\n";
    let svg = render(source).unwrap();
    // A nested root keeps its prefix in `data-id` (Mermaid 13 gives it no `id`).
    assert!(svg.contains("<svg data-id=\"a__b\""), "{svg}");
    assert!(svg.contains("<svg data-id=\"a_2e_b\""), "{svg}");
    assert_unique_ids(&svg);
}

#[test]
fn mermaid_without_a_block_stays_a_node() {
    for source in [
        "flowchart LR\n  mermaid --> B\n",
        "flowchart LR\n  mermaid[\"T\"] --> B\n",
        "stateDiagram-v2\n  mermaid --> B\n",
    ] {
        let svg = render(source).unwrap_or_else(|e| panic!("{source}: {e}"));
        assert!(!svg.contains("embed-frame"), "{source}");
    }
}

#[test]
fn block_config_starts_from_the_host() {
    let mirrored = |svg: &str| svg.matches("actor-bottom").count();
    let block = "  mermaid s {\n    sequenceDiagram\n      A->>B: hi\n  }\n";
    let plain = render(&format!("flowchart LR\n{block}")).unwrap();
    assert!(mirrored(&plain) > 0);
    // The host's front matter reaches the block.
    let host = render(&format!("---\nconfig:\n  sequence:\n    mirrorActors: false\n---\nflowchart LR\n{block}")).unwrap();
    assert_eq!(mirrored(&host), 0);
    // The block's own diagram section applies; its theme is ignored with a
    // warning.
    let mut s = session();
    let own = "flowchart LR\n  mermaid s {\n    ---\n    config:\n      theme: dark\n      sequence:\n        mirrorActors: false\n    ---\n    sequenceDiagram\n      A->>B: hi\n  }\n";
    let svg = s.render_svg(own, "x").unwrap();
    assert_eq!(mirrored(&svg), 0);
    let ignored: Vec<_> = s.warnings().iter().filter(|w| w.kind == WarningKind::IgnoredSetting).collect();
    assert_eq!(ignored.len(), 1, "{:?}", s.warnings());
    assert!(ignored[0].message.contains("`theme`"), "{}", ignored[0].message);
}

#[test]
fn a_folded_block_is_never_parsed() {
    let svg = render("flowchart LR\n  mermaid f[\"F\"] {\n    sequenceDiagram\n      ->> not a message\n  }\n  f@{ view: collapsed }\n").unwrap();
    assert!(drawn_text(&svg).contains("SEQUENCE"));
    let svg = render("stateDiagram-v2\n  f@{ view: collapsed }\n  mermaid f {\n    nothing\n  }\n").unwrap();
    assert!(drawn_text(&svg).contains("NOTHING"));
}

#[test]
fn block_errors_fail_the_render_at_the_authors_position() {
    let error = |source: &str| render(source).expect_err(source);
    // A parse error inside the block: the author's line and column.
    let e = error("flowchart LR\n  A --> s\n  mermaid s {\n    flowchart LR\n      a --> -->\n  }\n");
    assert_eq!(e.category, ErrorCategory::Parse, "{e}");
    assert_eq!(e.location.map(|l| l.line), Some(5), "{e}");
    assert!(e.message.contains("`mermaid s` block"), "{e}");
    // No closing line.
    let e = error("flowchart LR\n  mermaid s {\n    pie\n");
    assert_eq!(e.category, ErrorCategory::Parse, "{e}");
    assert_eq!(e.location, Some(Location { line: 2, column: 3 }), "{e}");
    assert!(e.message.contains("Unclosed block"), "{e}");
    // No diagram type.
    let e = error("flowchart LR\n  mermaid s {\n    not a diagram\n  }\n");
    assert_eq!(e.category, ErrorCategory::UnknownDiagram, "{e}");
    // Duplicate ids.
    for source in [
        "flowchart LR\n  mermaid s {\n    pie\n  }\n  mermaid s {\n    pie\n  }\n",
        "flowchart LR\n  s[Label]\n  mermaid s {\n    pie\n  }\n",
        "flowchart LR\n  mermaid s {\n    pie\n  }\n  s((circle))\n",
        "flowchart LR\n  subgraph s\n    a\n  end\n  mermaid s {\n    pie\n  }\n",
        "stateDiagram-v2\n  mermaid s {\n    pie\n  }\n  mermaid s {\n    pie\n  }\n",
        "stateDiagram-v2\n  s : described\n  mermaid s {\n    pie\n  }\n",
        "stateDiagram-v2\n  state s {\n    a\n  }\n  mermaid s {\n    pie\n  }\n",
    ] {
        let e = error(source);
        assert!(e.message.contains("Duplicate"), "{source}: {e}");
    }
    // State folds: only `view: collapsed`, only on a block.
    assert!(error("stateDiagram-v2\n  a@{ view: collapsed }\n").message.contains("is not one"));
    assert!(
        error("stateDiagram-v2\n  mermaid a {\n    pie\n  }\n  a@{ shape: circle }\n")
            .message
            .contains("view: collapsed")
    );
}

#[test]
fn blocks_nest_four_deep() {
    let nest = |depth: usize| {
        let mut body = "pie\n  \"a\" : 1\n".to_owned();
        for level in (1..=depth).rev() {
            let inner: String = body.lines().map(|l| format!("  {l}\n")).collect();
            body = format!("flowchart LR\n  mermaid l{level} {{\n{inner}  }}\n");
        }
        body
    };
    render(&nest(4)).expect("four levels");
    let e = render(&nest(5)).expect_err("five levels");
    assert_eq!(e.category, ErrorCategory::LimitExceeded, "{e}");
    assert!(e.message.contains("nested more than 4 deep"), "{e}");
}

#[test]
fn diagrams_without_blocks_keep_their_bytes() {
    // The extraction is skipped without a `mermaid` opener line.
    assert!(crate::diagrams::graph::embed::extract("flowchart LR\n  A --> B\n").unwrap().is_none());
    assert!(
        crate::diagrams::graph::embed::extract("flowchart LR\n  mermaid --> B\n")
            .unwrap()
            .is_none()
    );
}

/// A small diagram per family.
pub(super) const FAMILIES: &[&str] = &[
    "sequenceDiagram\n  participant A\n  actor B\n  A->>+B: hi\n  B--x-A: no\n  A-)A: self\n  Note over A,B: both\n  loop Often\n    A->>B: again\n  end\n",
    "flowchart LR\n  a[A] -->|yes| b((B))\n  subgraph s[Sub]\n    c{C} -.-x d[/D/]\n  end\n  b ==> c\n",
    "swimlane LR\n  subgraph one\n    a --> b\n  end\n  subgraph two\n    c\n  end\n  b --> c\n",
    "agentflow-beta\n  a[A] --> b[B]\n",
    "stateDiagram-v2\n  [*] --> A\n  A --> B: go\n  state B {\n    c --> [*]\n  }\n  note right of A: noted\n",
    "classDiagram\n  class A {\n    +int x\n    +run()\n  }\n  A <|-- B: is\n  A *-- C\n  A ..> D\n",
    "erDiagram\n  USER ||--o{ ORDER : places\n  USER {\n    string name PK\n  }\n",
    "requirementDiagram\n  requirement r {\n    id: 1\n    text: must\n    risk: high\n    verifymethod: test\n  }\n  element e {\n    type: sim\n  }\n  e - satisfies -> r\n",
    "usecase\n  actor U\n  U --> Buy\n",
    "mindmap\n  root((R))\n    a\n      b\n    c\n",
    "block\n  columns 2\n  a[\"A\"] b((\"B\"))\n  a --> b\n",
    "kanban\n  todo[Todo]\n    t1[Task]\n",
    "gantt\n  dateFormat YYYY-MM-DD\n  title T\n  section S\n  one :a, 2024-01-01, 3d\n  two :crit, after a, 2d\n  m :milestone, 2024-01-03, 0d\n",
    "pie showData\n  title P\n  \"a\" : 1\n  \"b\" : 2\n",
    "journey\n  title J\n  section S\n    Make tea: 5: Me, You\n    Work: 1: Me\n",
    "gitGraph\n  commit\n  branch dev\n  commit tag: \"v1\"\n  checkout main\n  merge dev\n",
    "timeline\n  title T\n  2002 : a : b\n  2004 : c\n",
    "quadrantChart\n  x-axis Low --> High\n  y-axis Low --> High\n  quadrant-1 One\n  A: [0.3, 0.6]\n",
    "xychart\n  x-axis [a, b, c]\n  bar [1, 2, 3]\n  line [3, 1, 2]\n",
    "sankey\n\na,b,3\na,c,2\n",
    "packet\n0-7: \"a\"\n8-15: \"b\"\n",
    "architecture\n  group g(cloud)[G]\n  service a(server)[A] in g\n  service b(database)[B] in g\n  a:R --> L:b\n",
    "C4Context\n  Person(a, \"A\")\n  System(b, \"B\")\n  Rel(a, b, \"uses\")\n",
    "radar\n  axis a[\"A\"], b[\"B\"], c[\"C\"]\n  curve x{1, 2, 3}\n",
    "treemap\n\"R\"\n  \"a\": 3\n  \"b\": 2\n",
    "treeView\n  root\n    child\n",
    "venn\n  set A\n  set B\n  union A,B[\"both\"]\n",
    "ishikawa\n  Problem\n    Cause\n      Detail\n",
    "wardley\ntitle W\nanchor U [0.9, 0.6]\ncomponent T [0.6, 0.5]\nU->T\n",
    "cynefin\n  complex\n    \"probe\"\n  clear\n    \"do\"\n",
    "eventmodeling\n\ntf 01 ui A\ntf 02 cmd B\ntf 03 evt C\n",
    "railroad-ebnf\na = \"x\" | b ;\nb = { \"y\" } ;\n",
    "zenuml\n  A.run() {\n    B.go()\n  }\n",
    "json\n{\"a\": 1, \"b\": {\"c\": [1, 2]}}\n",
    "info\n",
];

/// What an element draws with: its value of each presentation property, an
/// inherited one from its ancestors up to `scope` (above it the initial
/// value).
fn drawn_with<'a>(node: roxmltree::Node<'a, 'a>, scope: roxmltree::Node<'a, 'a>) -> Vec<(&'static str, &'a str)> {
    crate::output::paint::PROPERTIES
        .iter()
        .filter_map(|&(name, inherits)| {
            let initial = match name {
                "fill" => "black",
                "stroke" | "stroke-dasharray" => "none",
                "stroke-width" | "fill-opacity" | "stroke-opacity" | "opacity" => "1",
                "stroke-dashoffset" => "0",
                "stroke-linecap" => "butt",
                "stroke-linejoin" => "miter",
                "font-weight" => "400",
                "font-size" => "medium",
                "font-style" | "paint-order" => "normal",
                "text-anchor" => "start",
                "dominant-baseline" | "cursor" => "auto",
                "filter" | "text-decoration" => "none",
                // No initial value a document can state.
                _ => "",
            };
            let mut at = node;
            let value = loop {
                match at.attribute(name) {
                    Some(value) => break value,
                    None if !inherits || at == scope => break initial,
                    None => at = at.parent_element().expect("an element below its scope"),
                }
            };
            (!value.is_empty()).then_some((name, value))
        })
        .collect()
}

/// The host's rules (its nodes' paint, look, classes and styles) reach the
/// block's frame and title only, as in Mermaid 13.
#[test]
fn an_embedded_diagram_draws_with_its_own_paint() {
    let hosts = [
        "flowchart LR\n{block}  id --> X\n  classDef loud fill:#f00,stroke:#0f0,stroke-width:9px,color:#00f,font-weight:900,opacity:0.5,stroke-dasharray:3\n  class id loud\n",
        "flowchart LR\n{block}  X --> id --> Y --> Z\n  style id fill:#f00,stroke:#0f0,stroke-width:9px,color:#00f\n",
        "swimlane LR\n  subgraph lane\n{block}  end\n  id --> X\n",
        "stateDiagram-v2\n  [*] --> id\n{block}  classDef loud fill:#f00,stroke:#0f0,stroke-width:9px,color:#00f,font-weight:900\n  class id loud\n",
    ];
    for theme in ["zonks", "default"] {
        let front = format!("---\nconfig:\n  theme: {theme}\n---\n");
        for body in FAMILIES {
            let alone = session()
                .render_svg(&format!("{front}{body}"), "x-id")
                .unwrap_or_else(|e| panic!("{body}: {e}"));
            let alone = roxmltree::Document::parse(&alone).expect("well-formed SVG");
            let alone = alone.root_element();
            let block: String = body.lines().map(|l| format!("    {l}\n")).collect();
            for host in hosts {
                let source = format!("{front}{}", host.replace("{block}", &format!("  mermaid id[\"T\"] {{\n{block}  }}\n")));
                let svg = render(&source).unwrap_or_else(|e| panic!("{source}: {e}"));
                let svg = roxmltree::Document::parse(&svg).expect("well-formed SVG");
                let group = svg
                    .descendants()
                    .find(|n| n.attribute("class") == Some("embedded-diagram"))
                    .expect("the block's group");
                let inner = group.first_element_child().expect("the nested svg");
                let panel = svg
                    .descendants()
                    .find(|n| n.attribute("class") == Some("embed-panel"))
                    .expect("the panel");
                assert_eq!(panel.attribute("stroke"), Some("none"), "{source}");
                assert!(!matches!(panel.attribute("fill"), None | Some("#f00")), "{source}");
                assert_eq!(panel.attribute("filter"), None, "{source}");
                // The document's embedded fonts are on the outer root.
                let elements = |n| roxmltree::Node::descendants(&n).filter(|n| n.is_element() && !n.has_tag_name("style"));
                assert_eq!(elements(inner).count(), elements(alone).count(), "{source}");
                for (nested, own) in elements(inner).zip(elements(alone)) {
                    assert_eq!(nested.tag_name(), own.tag_name(), "{source}");
                    assert_eq!(drawn_with(nested, svg.root_element()), drawn_with(own, alone), "{own:?} in {source}");
                }
            }
        }
    }
}

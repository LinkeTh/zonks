//! Class styles Mermaid splits at every comma, also inside a colour
//! (jdi #296): treemap diagrams render, write Mermaid's broken
//! declarations where they mirror its markup, keep the theme colour and
//! warn naming the dropped declaration. State, class, block and flowchart
//! join the pieces back as Mermaid 13 does (D706).
use super::*;

/// The render's SVG and warnings.
fn render(source: &str) -> (String, Vec<String>) {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "Noto Sans"})));
    let svg = s.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e}"));
    (svg, s.warnings().iter().map(ToString::to_string).collect())
}

fn has_class(node: roxmltree::Node<'_, '_>, class: &str) -> bool {
    node.attribute("class").is_some_and(|c| c.split_whitespace().any(|c| c == class))
}

/// The element `pick` finds under the node whose `data-id` is `id`.
fn under_node<'a>(doc: &'a roxmltree::Document<'a>, id: &str, pick: impl Fn(roxmltree::Node<'_, '_>) -> bool) -> roxmltree::Node<'a, 'a> {
    let node = doc
        .descendants()
        .find(|n| n.attribute("data-id") == Some(id))
        .unwrap_or_else(|| panic!("no node {id}"));
    node.descendants()
        .find(|n| n.is_element() && pick(*n))
        .unwrap_or_else(|| panic!("nothing picked under {id}"))
}

/// The drawn shape of the node whose `data-id` is `id`: its first element
/// with a `fill`.
fn shape<'a>(doc: &'a roxmltree::Document<'a>, id: &str) -> roxmltree::Node<'a, 'a> {
    under_node(doc, id, |n| n.has_attribute("fill"))
}

/// The leaf rectangle of the treemap leaf of class `hot`.
fn hot_leaf<'a>(doc: &'a roxmltree::Document<'a>) -> roxmltree::Node<'a, 'a> {
    doc.descendants()
        .find(|n| has_class(*n, "treemapLeaf") && n.parent().is_some_and(|p| has_class(p, "hot")))
        .expect("the hot leaf")
}

fn parse(svg: &str) -> roxmltree::Document<'_> {
    roxmltree::Document::parse(svg).unwrap_or_else(|e| panic!("{e}\n{svg}"))
}

/// The theme's leaf colour.
const LEAF: &str = "hsl(240, 100%, 76.2745098039%)";

fn warns(warnings: &[String], declaration: &str) -> bool {
    warnings
        .iter()
        .any(|w| w.contains(&format!("the declaration `{declaration}` is invalid")) && w.contains("unsupported-style"))
}

#[test]
fn treemap_class_colours_split_at_commas_keep_the_theme_colour() {
    let leaf = "treemap-beta\n\"Fruit\"\n    \"Apple\": 12:::hot\n    \"Pear\": 5\n";
    for (classes, declaration) in [
        ("classDef hot fill:rgb(11, 222, 33)\n", "fill:rgb(11, 222, 33)"),
        ("classDef hot fill:rgba(11,222,33,0.5)\n", "fill:rgba(11, 222, 33, 0.5)"),
        ("classDef hot stroke:hsl(10, 20%, 30%)\n", "stroke:hsl(10, 20%, 30%)"),
    ] {
        let (svg, warnings) = render(&format!("{leaf}{classes}"));
        assert!(warns(&warnings, declaration), "{classes}: {warnings:?}");
        let doc = parse(&svg);
        let rect = hot_leaf(&doc);
        assert_eq!((rect.attribute("fill"), rect.attribute("stroke")), (Some(LEAF), Some(LEAF)), "{classes}");
        assert!(
            !doc.descendants().any(|n| n
                .attributes()
                .any(|a| a.name() != "style" && (a.value().contains("(11") || a.value().contains("hsl(10")))),
            "{classes}\n{svg}"
        );
    }
    // Mermaid 12.4.1's leaf style parses as no colour: CSS drops it, and so
    // does the shipped output.
    let (svg, _) = render(&format!("{leaf}classDef hot fill:rgb(11, 222, 33)\n"));
    assert_eq!(hot_leaf(&parse(&svg)).attribute("style"), None, "{svg}");
    // On a section, and unused.
    for source in [
        "treemap-beta\n\"Fruit\":::hot\n    \"Apple\": 12\nclassDef hot fill:rgb(11, 222, 33)\n",
        "treemap-beta\n\"Fruit\"\n    \"Apple\": 12\nclassDef hot fill:rgb(11, 222, 33)\n",
    ] {
        let (_, warnings) = render(source);
        assert!(warns(&warnings, "fill:rgb(11, 222, 33)"), "{source}: {warnings:?}");
    }
    // `\,` and the space-separated form stay colours.
    for (value, fill) in [("rgb(11\\, 222\\, 33)", "rgb(11, 222, 33)"), ("rgb(11 222 33)", "rgb(11 222 33)")] {
        let (svg, warnings) = render(&format!("{leaf}classDef hot fill:{value}\n"));
        assert!(warnings.is_empty(), "{value}: {warnings:?}");
        assert_eq!(hot_leaf(&parse(&svg)).attribute("fill"), Some(fill), "{value}\n{svg}");
    }
}

/// A label colour left open swallows the label styles after it in the
/// leaf's inline style (Mermaid 12.4.1 in Chromium): the label keeps the
/// theme's black, and it fits from the base 38px, so this long one is
/// hidden. The class rule's `font-size` still reaches it, as in Chromium.
#[test]
fn treemap_label_styles_after_a_split_colour_are_dropped() {
    let (svg, warnings) = render(
        "treemap-beta\n\"Fruit\"\n    \"A very very long apple label that does not fit at all in the box\": 12:::hot\n    \"Pear\": 500\nclassDef hot color:hsl(10, 20%, 30%),font-size:30px\n",
    );
    assert!(warns(&warnings, "color:hsl(10, 20%, 30%)"), "{warnings:?}");
    let doc = parse(&svg);
    let label = doc
        .descendants()
        .find(|n| has_class(*n, "treemapLabel") && n.parent().is_some_and(|p| has_class(p, "hot")))
        .expect("the hot label");
    let attributes = |name| label.attribute(name);
    assert_eq!(
        ["fill", "display", "text-anchor", "dominant-baseline", "font-size", "style"].map(attributes),
        [Some("black"), Some("none"), Some("middle"), Some("middle"), Some("30px"), None],
        "{svg}"
    );
    assert!(!svg.contains("hsl(10"), "{svg}");
}

/// Mermaid 13 joins a value the comma split cut (D706): state keeps
/// `rgb(…, …)` and font lists whole, without a warning.
#[test]
fn state_styles_keep_commas_inside_values() {
    for (source, [fill, stroke, font]) in [
        (
            "stateDiagram-v2\nclassDef hot fill:rgb(11, 222, 33)\n[*] --> Run\nclass Run hot\n",
            [Some("rgb(11, 222, 33)"), Some("#28253D"), None],
        ),
        (
            "stateDiagram\nclassDef hot fill:rgb(11, 222, 33),stroke:red\n[*] --> Run:::hot\n",
            [Some("rgb(11, 222, 33)"), Some("red"), None],
        ),
        (
            "stateDiagram-v2\nclassDef hot font-family:Georgia, Times New Roman, serif\n[*] --> Run:::hot\n",
            [Some("#ffffff"), Some("#28253D"), Some("Georgia,Times New Roman,serif")],
        ),
    ] {
        let (svg, warnings) = render(source);
        let doc = parse(&svg);
        let rect = shape(&doc, "state-Run-0");
        assert_eq!(
            [rect.attribute("fill"), rect.attribute("stroke"), rect.attribute("font-family")],
            [fill, stroke, font],
            "{source}\n{svg}"
        );
        assert!(warnings.is_empty(), "{source}: {warnings:?}");
    }
    let (svg, warnings) = render("stateDiagram-v2\nA\nstyle A stroke:hsl(210, 60%, 40%)\n");
    assert_eq!(shape(&parse(&svg), "state-A-0").attribute("stroke"), Some("hsl(210, 60%, 40%)"), "{svg}");
    assert!(warnings.is_empty(), "{warnings:?}");
    // A declaration left invalid is dropped alone, with a warning; the others stay.
    for source in [
        "stateDiagram-v2\nclassDef hot fill:rgb(1,2,stroke:red\n[*] --> Run:::hot\n",
        "stateDiagram-v2\nclassDef hot fill:rgb(11\\, 222\\, 33),stroke:red\n[*] --> Run:::hot\n",
    ] {
        let (svg, warnings) = render(source);
        let doc = parse(&svg);
        let rect = shape(&doc, "state-Run-0");
        assert_eq!(
            (rect.attribute("fill"), rect.attribute("stroke")),
            (Some("#ffffff"), Some("red")),
            "{source}\n{svg}"
        );
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("class hot: the declaration `fill:rgb(1") && w.contains("unsupported-style")),
            "{source}: {warnings:?}"
        );
    }
    let (svg, warnings) = render("stateDiagram-v2\nA\nstyle A fill:rgb(1,2,stroke:red\n");
    let doc = parse(&svg);
    let rect = shape(&doc, "state-A-0");
    assert_eq!(
        (rect.attribute("fill"), rect.attribute("stroke")),
        (Some("#ffffff"), Some("red")),
        "{svg}"
    );
    assert!(
        warnings.iter().any(|w| w.contains("style A: the declaration `fill:rgb(1, 2`")),
        "{warnings:?}"
    );
}

/// Mermaid 13 joins a value the comma split cut (D706) in block diagrams.
#[test]
fn block_styles_keep_commas_inside_values() {
    for (source, paint) in [
        (
            "block-beta\nA B\nclassDef hot fill:rgb(11, 222, 33),stroke:red\nclass A hot\n",
            [Some("rgb(11, 222, 33)"), Some("red")],
        ),
        (
            "block-beta\nA B\nstyle A stroke:hsl(1, 2%, 3%)\n",
            [Some("#ECECFF"), Some("hsl(1, 2%, 3%)")],
        ),
    ] {
        let (svg, warnings) = render(source);
        let doc = parse(&svg);
        let rect = shape(&doc, "A");
        assert_eq!([rect.attribute("fill"), rect.attribute("stroke")], paint, "{source}\n{svg}");
        assert!(warnings.is_empty(), "{source}: {warnings:?}");
    }
    let (svg, warnings) = render("block-beta\nA B\nclassDef hot fill:rgb(11\\, 222\\, 33)\nclass A hot\n");
    assert!(!svg.contains("(11"), "{svg}");
    assert!(
        warnings.iter().any(|w| w.contains("class hot: the declaration `fill:rgb(11")),
        "{warnings:?}"
    );
    let (svg, _) = render("block-beta\nA\nclassDef hot color:rgb(1, 2, 3)\nclass A hot\n");
    let doc = parse(&svg);
    assert_eq!(
        under_node(&doc, "A", |n| has_class(n, "nodeLabel")).attribute("fill"),
        Some("rgb(1, 2, 3)"),
        "{svg}"
    );
    render("block-beta\nA\nclassDef hot fill:rgb(11, 222, 33)\n");
}

/// Mermaid 13 joins a value the comma split cut (D706) in class diagrams.
#[test]
fn class_styles_keep_commas_inside_values() {
    for source in [
        "classDiagram\nclass Animal:::hot\nclassDef hot fill:rgb(11, 222, 33)\n",
        "classDiagram\nclass Animal\nstyle Animal fill:rgb(11, 222, 33)\n",
    ] {
        let (svg, warnings) = render(source);
        assert_eq!(
            shape(&parse(&svg), "classId-Animal-0").attribute("fill"),
            Some("rgb(11, 222, 33)"),
            "{source}\n{svg}"
        );
        assert!(warnings.is_empty(), "{source}: {warnings:?}");
    }
    let (svg, _) = render("classDiagram\nclass Animal\nstyle Animal fill:#fff,stroke:hsl(1, 2%, 3%)\n");
    let doc = parse(&svg);
    let path = shape(&doc, "classId-Animal-0");
    assert_eq!(
        (path.attribute("fill"), path.attribute("stroke")),
        (Some("#fff"), Some("hsl(1, 2%, 3%)")),
        "{svg}"
    );
    let (svg, warnings) = render("classDiagram\nclass Animal:::hot\nclassDef hot fill:rgb(11\\, 222\\, 33)\n");
    assert!(!svg.contains("(11"), "{svg}");
    assert!(
        warnings.iter().any(|w| w.contains("classDef hot: the declaration `fill:rgb(11")),
        "{warnings:?}"
    );
    let (svg, warnings) = render("classDiagram\nclass Animal\nstyle Animal color:rgb(1, 2, 3)\n");
    let doc = parse(&svg);
    let label = under_node(&doc, "classId-Animal-0", |n| has_class(n, "nodeLabel"));
    assert_eq!(label.attribute("fill"), Some("rgb(1, 2, 3)"), "{svg}");
    assert!(warnings.is_empty(), "{warnings:?}");
    render("classDiagram\nclass Animal\nclassDef hot fill:rgb(11, 222, 33)\n");
}

/// Mermaid 13 keeps a flowchart font list whole (D706).
#[test]
fn flowchart_font_lists_stay_whole() {
    let (svg, warnings) = render(
        "flowchart LR\nclassDef c font-family:Georgia, Times New Roman, serif\nA:::c --> B\nstyle B font-family:Courier New, monospace\nlinkStyle 0 stroke:red,font-family:Courier New, monospace\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let doc = parse(&svg);
    // The class rule's list on A's label, the inline lists on B's label and the edge.
    let a_label = under_node(&doc, "flowchart-A-0", |n| has_class(n, "nodeLabel"));
    assert_eq!(
        crate::tests::effective(a_label, "font-family"),
        Some("Georgia, Times New Roman, serif"),
        "{svg}"
    );
    let b_label = under_node(&doc, "flowchart-B-1", |n| has_class(n, "nodeLabel"));
    assert_eq!(crate::tests::effective(b_label, "font-family"), Some("Courier New, monospace"), "{svg}");
    let edge = doc.descendants().find(|n| n.attribute("data-id") == Some("L_A_B_0")).expect("the edge");
    assert_eq!(
        (edge.attribute("stroke"), edge.attribute("font-family")),
        (Some("red"), Some("Courier New, monospace")),
        "{svg}"
    );
}

/// Class declarations outside the supported subset are left out with a
/// warning, the others kept (Mermaid 13's `STYLE_PROPERTY_DROPPED` and
/// `STYLE_VALUE_DROPPED`).
#[test]
fn unsupported_class_declarations_are_left_out() {
    for (source, dropped) in [
        ("flowchart LR\nA:::cc\nclassDef cc fill:notacolor,stroke:red\n", "fill:notacolor"),
        ("flowchart LR\nA:::cc\nclassDef cc fill:re\\d,stroke:red\n", "fill:re\\d"),
        ("graph TD\nA:::cc\nclassDef cc stroke:red,font-style:bold\n", "font-style:bold"),
        ("graph TD\nA:::cc\nclassDef cc stroke:red,font-size:50%\n", "font-size:50%"),
        (
            "flowchart LR\nA:::cc\nclassDef cc stroke:red,stroke-dashoffset: 900\n",
            "stroke-dashoffset: 900",
        ),
        ("flowchart LR\nA:::cc\nclassDef cc stroke:red,fill:#f00\u{2029}x\n", "fill:#f00\u{2029}x"),
    ] {
        let (svg, warnings) = render(source);
        // The kept stroke paints the shape, whose fill stays the theme's.
        let doc = parse(&svg);
        let paint = |doc: &roxmltree::Document, name: &str| {
            let rect = under_node(doc, "flowchart-A-0", |n| has_class(n, "label-container"));
            crate::tests::effective(rect, name).map(str::to_owned)
        };
        assert_eq!(paint(&doc, "stroke").as_deref(), Some("red"), "{source}\n{svg}");
        let plain = render("flowchart LR\nA\n").0;
        assert_eq!(paint(&doc, "fill"), paint(&parse(&plain), "fill"), "{source}\n{svg}");
        assert!(doc.descendants().all(|n| n.attribute("fill") != Some("#f00")), "{source}\n{svg}");
        assert!(
            warnings
                .iter()
                .any(|w| w.contains(&format!("class cc: the declaration `{dropped}` is not drawn"))),
            "{source}: {warnings:?}"
        );
    }
}

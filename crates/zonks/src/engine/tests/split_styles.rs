//! Class styles Mermaid splits at every comma, also inside a colour
//! (jdi #296): treemap, state, block and class diagrams render, write
//! Mermaid's broken declarations where they mirror its markup, keep the
//! theme colour and warn naming the dropped declaration.
use super::*;

/// The render's SVG and warnings.
fn render(source: &str) -> (String, Vec<String>) {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&json!({"fontFamily": "Noto Sans"})));
    let svg = s.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e}"));
    (svg, s.warnings().iter().map(ToString::to_string).collect())
}

/// The `<style>` element's text.
fn stylesheet(svg: &str) -> &str {
    // The last one: font embedding writes its own first.
    let start = svg.rfind("<style>").unwrap();
    &svg[start..svg[start..].find("</style>").unwrap() + start]
}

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
        assert!(!stylesheet(&svg).contains("(11") && !stylesheet(&svg).contains("hsl"), "{classes}");
    }
    // Mermaid 12.4.1's leaf style.
    let (svg, _) = render(&format!("{leaf}classDef hot fill:rgb(11, 222, 33)\n"));
    assert!(svg.contains("style=\"fill:rgb(11 !important;222: !important;33): !important\""), "{svg}");
    // On a section, and unused.
    for source in [
        "treemap-beta\n\"Fruit\":::hot\n    \"Apple\": 12\nclassDef hot fill:rgb(11, 222, 33)\n",
        "treemap-beta\n\"Fruit\"\n    \"Apple\": 12\nclassDef hot fill:rgb(11, 222, 33)\n",
    ] {
        let (_, warnings) = render(source);
        assert!(warns(&warnings, "fill:rgb(11, 222, 33)"), "{source}: {warnings:?}");
    }
    // `\,` and the space-separated form stay colours.
    for value in ["rgb(11\\, 222\\, 33)", "rgb(11 222 33)"] {
        let (svg, warnings) = render(&format!("{leaf}classDef hot fill:{value}\n"));
        assert!(warnings.is_empty(), "{value}: {warnings:?}");
        assert!(stylesheet(&svg).contains("fill:rgb(11"), "{value}");
    }
}

/// A label colour left open swallows the label styles after it in the
/// leaf's inline style (Mermaid 12.4.1 in Chromium): the class
/// `font-size` is lost, the label fits from the base 38px.
#[test]
fn treemap_label_styles_after_a_split_colour_are_dropped() {
    let (svg, warnings) = render(
        "treemap-beta\n\"Fruit\"\n    \"A very very long apple label that does not fit at all in the box\": 12:::hot\n    \"Pear\": 500\nclassDef hot color:hsl(10, 20%, 30%),font-size:30px\n",
    );
    assert!(warns(&warnings, "color:hsl(10, 20%, 30%)"), "{warnings:?}");
    assert!(
        svg.contains("style=\"text-anchor: middle; dominant-baseline: middle; font-size: 38px; fill: black; display: none;\""),
        "{svg}"
    );
}

#[test]
fn state_class_colours_split_at_commas_keep_the_theme_colour() {
    for (source, inline) in [
        (
            "stateDiagram-v2\nclassDef hot fill:rgb(11, 222, 33)\n[*] --> Run\nclass Run hot\n",
            "fill:rgb(11 !important;222: !important;33): !important",
        ),
        (
            "stateDiagram\nclassDef hot fill:rgb(11, 222, 33),stroke:red\n[*] --> Run:::hot\n",
            "fill:rgb(11 !important;222: !important;33): !important;stroke:red !important",
        ),
        (
            "stateDiagram-v2\nclassDef hot fill:rgb(11\\, 222\\, 33)\n[*] --> Run:::hot\n",
            "fill:rgb(11\\ !important;222\\: !important;33): !important",
        ),
    ] {
        let (svg, warnings) = render(source);
        assert!(svg.contains(&format!("style=\"{inline}\"")), "{source}\n{svg}");
        assert!(!stylesheet(&svg).contains("(11"), "{source}");
        assert!(
            warnings.iter().any(|w| w.contains("class hot: the declaration `fill:rgb(11")),
            "{source}: {warnings:?}"
        );
    }
    // The declaration after the closing parenthesis stays.
    let (svg, _) = render("stateDiagram\nclassDef hot fill:rgb(11, 222, 33),stroke:red\n[*] --> Run:::hot\n");
    assert!(stylesheet(&svg).contains(".hot&gt;*{stroke:red!important;}"), "{svg}");
    // Unused, and as a label colour.
    for source in [
        "stateDiagram-v2\nclassDef hot fill:hsl(1, 2%, 3%)\n[*] --> Run\n",
        "stateDiagram-v2\nclassDef hot color:rgb(1, 2, 3)\n[*] --> Run:::hot\n",
        "stateDiagram-v2\nA\nstyle A color:rgb(1, 2, 3)\n",
    ] {
        render(source);
    }
}

#[test]
fn block_class_colours_split_at_commas_keep_the_theme_colour() {
    for (source, inline) in [
        (
            "block-beta\nA B\nclassDef hot fill:rgb(11, 222, 33)\nclass A hot\n",
            "fill:rgb(11 !important;222: !important;33): !important",
        ),
        (
            "block-beta\nA B\nclassDef hot fill:rgb(11\\, 222\\, 33)\nclass A hot\n",
            "fill:rgb(11\\ !important;222\\: !important;33): !important",
        ),
    ] {
        let (svg, warnings) = render(source);
        assert!(svg.contains(&format!("style=\"{inline}\"")), "{source}\n{svg}");
        assert!(!stylesheet(&svg).contains("(11"), "{source}");
        assert!(
            warnings.iter().any(|w| w.contains("class hot: the declaration `fill:rgb(11")),
            "{source}: {warnings:?}"
        );
    }
    let (_, warnings) = render("block-beta\nA\nclassDef hot color:rgb(1, 2, 3)\nclass A hot\n");
    assert!(warns(&warnings, "color:rgb(1, 2, 3)"), "{warnings:?}");
    render("block-beta\nA\nclassDef hot fill:rgb(11, 222, 33)\n");
}

#[test]
fn class_diagram_colours_split_at_commas_keep_the_theme_colour() {
    for (source, inline) in [
        (
            "classDiagram\nclass Animal:::hot\nclassDef hot fill:rgb(11, 222, 33)\n",
            "fill:rgb(11; 222; 33)",
        ),
        (
            "classDiagram\nclass Animal\nstyle Animal fill:rgb(11, 222, 33)\n",
            "fill:rgb(11; 222; 33)",
        ),
        (
            "classDiagram\nclass Animal:::hot\nclassDef hot fill:rgb(11\\, 222\\, 33)\n",
            "fill:rgb(11\\; 222\\; 33)",
        ),
    ] {
        let (svg, warnings) = render(source);
        assert!(svg.contains(&format!("style=\"{inline}\"")), "{source}\n{svg}");
        assert!(!stylesheet(&svg).contains("(11"), "{source}");
        assert!(
            warnings.iter().any(|w| w.contains("class Animal: the declaration `fill:rgb(11")),
            "{source}: {warnings:?}"
        );
    }
    let (_, warnings) = render("classDiagram\nclass Animal\nstyle Animal color:rgb(1, 2, 3)\n");
    assert!(
        warnings.iter().any(|w| w.contains("the label color `rgb(1; 2; 3)` is invalid")),
        "{warnings:?}"
    );
    render("classDiagram\nclass Animal\nclassDef hot fill:rgb(11, 222, 33)\n");
}

/// Families that do not split at commas keep failing on values outside the
/// supported subset.
#[test]
fn unsupported_class_values_still_fail_elsewhere() {
    let mut s = EngineSession::new(crate::fonts::default());
    let e = s.render_svg("flowchart LR\nA:::cc\nclassDef cc fill:notacolor\n", "a").unwrap_err();
    assert!(e.to_string().contains("unsupported fill value \"notacolor\""), "{e}");
    // A `\` outside a split value still fails.
    assert!(
        s.render_svg("stateDiagram-v2\nclassDef hot fill:re\\d\n[*] --> Run:::hot\n", "a")
            .is_err()
    );
}

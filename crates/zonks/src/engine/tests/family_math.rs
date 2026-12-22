//! `$$…$$` formulas and Font Awesome icons in the labels of the families
//! that draw their own text (`text::inline`), as Mermaid 13 (max) draws
//! them: typeset, measured, and without a warning.
use super::*;

/// A session with a made-up `fa7-solid` pack of squares (`car`).
fn engine() -> EngineSession {
    let mut engine = EngineSession::new(crate::fonts::default());
    engine.initialize(None);
    let pack: RegisteredIconPack = serde_json::from_value(json!({
        "name": "fa7-solid",
        "data": {"prefix": "fa7-solid", "width": 640, "height": 640,
                 "icons": {"car": {"body": "<path fill=\"currentColor\" d=\"M64 64h512v512H64z\"/>"}}}
    }))
    .unwrap();
    engine.register_icon_pack(pack).unwrap();
    engine
}

/// The numbers of the root's `viewBox`.
pub(super) fn view_box(svg: &str) -> Vec<f64> {
    let at = svg.find("viewBox=\"").expect("a viewBox") + 9;
    svg[at..at + svg[at..].find('"').unwrap()]
        .split_ascii_whitespace()
        .map(|v| v.parse().unwrap())
        .collect()
}

/// Renders `source`, checks that it draws `formulas` formulas (named
/// `x^2`) and `icons` icons without a warning, and returns the SVG.
pub(super) fn drawn(source: &str, formulas: usize, icons: usize) -> String {
    let mut engine = engine();
    let svg = engine.render_svg(source, "m").unwrap_or_else(|e| panic!("{source}: {e}"));
    let warnings: Vec<_> = engine.warnings().iter().map(ToString::to_string).collect();
    assert!(warnings.is_empty(), "{source}: {warnings:?}");
    assert_eq!(svg.matches(r#"<g role="math" aria-label="x^2">"#).count(), formulas, "{source}: {svg}");
    assert_eq!(svg.matches(r#"<svg class="label-icon""#).count(), icons, "{source}: {svg}");
    // The accessible title holds the source.
    let title = svg.find("<title").map_or(0..0, |at| at..svg.find("</title>").unwrap());
    let shown = [&svg[..title.start], &svg[title.end..]].concat();
    assert!(!shown.contains("$$") && !shown.contains("fa:fa-"), "{source}: {svg}");
    svg
}

/// The `fill` of each formula's first text run.
fn math_fills(svg: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(svg).unwrap();
    doc.descendants()
        .filter(|n| n.attribute("role") == Some("math"))
        .filter_map(|g| g.descendants().find(|n| n.has_tag_name("text")))
        .filter_map(|t| t.attribute("fill").map(str::to_owned))
        .collect()
}

/// Renders `source` with the session's packs.
pub(super) fn plain(source: &str) -> String {
    engine().render_svg(source, "m").unwrap_or_else(|e| panic!("{source}: {e}"))
}

#[test]
fn pie_titles_and_legends_draw_math_and_icons() {
    let svg = drawn(
        "pie showData title Area $$x^2$$\n  \"Dogs $$x^2$$\" : 386\n  \"Cats fa:fa-car\" : 85\n",
        2,
        1,
    );
    // The legend's width counts the formula: the chart is wider than with
    // the TeX's letters.
    let text = plain("pie showData title Area x\n  \"Dogs x\" : 386\n  \"Cats\" : 85\n");
    assert!(view_box(&svg)[2] > view_box(&text)[2], "{svg}");
    // The legend entry keeps the theme's legend colour.
    assert!(math_fills(&svg).iter().any(|f| f == "black"), "{svg}");
}

/// Git graphs, railroad diagrams and tree view names are plain text in
/// Mermaid 13 too: formulas and icons stay as written, without a warning.
#[test]
fn plain_text_families_keep_math_and_icons_as_written() {
    let mut engine = engine();
    for source in [
        "gitGraph\n  commit id: \"$$x^2$$ fa:fa-car\"\n",
        "railroad\nrule = terminal(\"$$x^2$$ fa:fa-car\");\n",
        "treeView\n  \"$$x^2$$ fa:fa-car\"\n",
    ] {
        let svg = engine.render_svg(source, "m").unwrap_or_else(|e| panic!("{source}: {e}"));
        assert!(engine.warnings().is_empty(), "{source}: {:?}", engine.warnings());
        assert!(svg.contains("$$x^2$$ fa:fa-car") && !svg.contains("role=\"math\""), "{source}: {svg}");
    }
}

#[test]
fn packet_fields_and_titles_draw_math_and_icons() {
    let svg = drawn(
        "packet\n  title $$x^2$$ header\n  0-1: \"$$x^2$$ fa:fa-car fa:fa-car fa:fa-car\"\n  2-31: \"b\"\n",
        2,
        3,
    );
    // The unset bit width grows so the field's boxes fit its two bits.
    let text = plain("packet\n  title x header\n  0-1: \"x\"\n  2-31: \"b\"\n");
    assert!(view_box(&svg)[2] > view_box(&text)[2], "{svg}");
    assert!(
        svg.contains("class=\"packetLabel\"") && math_fills(&svg).iter().any(|f| f == "black"),
        "{svg}"
    );
}

#[test]
fn ishikawa_effects_and_causes_draw_math_and_icons() {
    let svg = drawn("ishikawa\n  Effect $$x^2$$\n    Cause fa:fa-car\n      Sub $$x^2$$\n", 2, 1);
    // The boxes count in the label boxes: the drawing grows.
    let text = plain("ishikawa\n  Effect x\n    Cause\n      Sub x\n");
    assert!(view_box(&svg)[2] > view_box(&text)[2], "{svg}");
    assert!(svg.contains("class=\"ishikawa-label cause\""), "{svg}");
}

#[test]
fn cynefin_items_transitions_and_titles_draw_math_and_icons() {
    let svg = drawn(
        "cynefin\ntitle Map $$x^2$$\ncomplex\n  \"Probe fa:fa-car $$x^2$$\"\nclear --> chaotic : \"go $$x^2$$\"\n",
        3,
        1,
    );
    // The badge is as wide as its boxes.
    let width = |svg: &str| -> f64 {
        let at = svg.find("class=\"cynefinItem\"").unwrap();
        let tag = &svg[at..at + svg[at..].find('>').unwrap()];
        let w = tag.find("width=\"").unwrap() + 7;
        tag[w..w + tag[w..].find('"').unwrap()].parse().unwrap()
    };
    let text = plain("cynefin\ntitle Map x\ncomplex\n  \"Probe x\"\nclear --> chaotic : \"go x\"\n");
    assert!(width(&svg) > width(&text) + 20.0, "{svg}");
    // Domain names stay text.
    assert!(svg.contains(">Complex</text>"), "{svg}");
}

#[test]
fn architecture_services_groups_edges_and_icon_texts_draw_math_and_icons() {
    let svg = drawn(
        "architecture-beta\n  group api(cloud)[API $$x^2$$]\n  service db(database)[DB fa:fa-car] in api\n  service s \"$$x^2$$ fa:fa-car\" [S] in api\n  db:L -[go $$x^2$$]- R:s\n",
        3,
        2,
    );
    // The edge label's box counts in the layout: the services move apart.
    let text = plain(
        "architecture-beta\n  group api(cloud)[API x]\n  service db(database)[DB c] in api\n  service s \"x c\" [S] in api\n  db:L -[go x]- R:s\n",
    );
    assert_ne!(view_box(&svg), view_box(&text), "{svg}");
}

#[test]
fn radar_axes_legend_and_title_draw_math_and_icons() {
    let source = |power: &str| {
        format!(
            "radar-beta\n  title Skills $$x^2$$\n  axis a[\"Speed $$x^2$$\"], b[\"{power}\"], c[\"Range\"]\n  curve k[\"Kit fa:fa-car\"]{{1,2,3}}\n  curve m[\"Max $$x^2$$\"]{{3,2,1}}\n"
        )
    };
    let svg = drawn(&source("Power fa:fa-car fa:fa-car fa:fa-car"), 3, 4);
    // The unset margins grow to the measured labels, icons included.
    let text = plain(&source("Power"));
    assert!(view_box(&svg)[2] > view_box(&text)[2], "{svg}");
}

#[test]
fn quadrant_titles_axes_and_points_draw_math_and_icons() {
    let source = |point: &str| {
        format!(
            "quadrantChart\n  title Reach $$x^2$$\n  x-axis \"Low $$x^2$$\" --> \"High fa:fa-car\"\n  y-axis \"Low fa:fa-car\" --> \"High $$x^2$$\"\n  quadrant-1 \"Expand $$x^2$$\"\n  quadrant-2 \"Promote fa:fa-car\"\n  \"Campaign $$x^2$$\": [0.3, 0.6]\n  \"{point}\": [0.99, 0.5]\n"
        )
    };
    let svg = drawn(&source("B fa:fa-car fa:fa-car fa:fa-car fa:fa-car"), 5, 7);
    // The view box grows to the measured point label, icons included.
    let text = plain(&source("B"));
    assert!(view_box(&svg)[2] > view_box(&text)[2], "{svg}");
}

#[test]
fn venn_titles_sets_and_text_nodes_draw_math_and_icons() {
    let svg = drawn(
        "venn-beta\n  title Sets $$x^2$$\n  set A[\"Alpha $$x^2$$\"]: 20\n  set B[\"Beta fa:fa-car\"]: 12\n  union A,B[\"AB $$x^2$$\"]: 3\n    text A[\"note fa:fa-car $$x^2$$\"]\n",
        4,
        2,
    );
    // The title is centred on its measured width (the chart is 800 wide).
    let needle = "class=\"venn-title\" transform=\"translate(";
    let at = svg.find(needle).unwrap() + needle.len();
    let x: f64 = svg[at..at + svg[at..].find(',').unwrap()].parse().unwrap();
    assert!(x < 400.0 - 20.0, "{svg}");
}

#[test]
fn xychart_titles_and_categories_draw_math_and_icons() {
    drawn(
        "xychart\n  title \"Sales $$x^2$$\"\n  x-axis \"Month fa:fa-car\" [\"jan $$x^2$$\", \"feb fa:fa-car\", mar]\n  y-axis \"Revenue $$x^2$$\" 4000 --> 11000\n  bar [5000, 6000, 7500]\n",
        3,
        2,
    );
    // A tall formula in the x axis title takes room from the plot.
    let bar_top = |title: &str| {
        let svg = plain(&format!("xychart\n  x-axis \"{title}\" [a, b]\n  bar [5000, 6000]\n"));
        let at = svg.find("<g class=\"bar-plot-0\"><rect").unwrap();
        let at = at + svg[at..].find(" y=\"").unwrap() + 4;
        svg[at..at + svg[at..].find('"').unwrap()].parse::<f64>().unwrap()
    };
    assert!(bar_top("$$\\frac{\\frac{a}{b}}{\\frac{c}{d}}$$") < bar_top("abcd"));
}

#[test]
fn sankey_node_names_draw_math_and_icons() {
    let svg = drawn("sankey\n  Area $$x^2$$,fa:fa-car Cars,10\n  Area $$x^2$$,Bikes,5\n", 1, 1);
    // The right label ends 6px before its node (at 584): its box counts
    // the icon's 17.5px besides the text and the value.
    let at = svg.find("<svg class=\"label-icon\"").unwrap();
    let group = svg[..at].rfind("translate(").unwrap() + 10;
    let x: f64 = svg[group..group + svg[group..].find(',').unwrap()].parse().unwrap();
    let text = plain("sankey\n  Area x,Cars,10\n");
    assert!(text.contains(">Cars\n10</text>"), "{text}");
    assert!(x < 584.0 - 17.5 - 40.0, "{x}: {svg}");
    // Values stay text beside the name; the outlined style draws the
    // label once, in the text colour.
    let svg = drawn("---\nconfig:\n  sankey:\n    labelStyle: outlined\n---\nsankey\n  $$x^2$$,B,10\n", 1, 0);
    assert!(svg.contains(" 10</tspan>") && svg.contains("<text fill=\"#333\""), "{svg}");
}

#[test]
fn wardley_texts_draw_math_and_icons() {
    let svg = drawn(
        "wardley-beta\ntitle Tea $$x^2$$\nanchor User [0.9, 0.5]\ncomponent Cup [0.8, 0.6]\nUser -> Cup ; serves fa:fa-car\nnote \"a note $$x^2$$\" [0.3, 0.3]\naccelerator \"fast fa:fa-car\" [0.4, 0.8]\nannotation 1,[0.5, 0.5] \"first $$x^2$$\"\nannotations [0.05, 0.3]\n",
        3,
        2,
    );
    // The rotated link label keeps its rotation.
    assert!(svg.contains("<g transform=\"rotate("), "{svg}");
    // The annotations box is as wide as its line with the formula.
    let width = |svg: &str| -> f64 {
        let at = svg.find("wardley-annotations-box\"><rect").unwrap();
        let w = at + svg[at..].find("width=\"").unwrap() + 7;
        svg[w..w + svg[w..].find('"').unwrap()].parse().unwrap()
    };
    let text = plain("wardley-beta\nannotation 1,[0.5, 0.5] \"first x\"\nannotations [0.05, 0.3]\n");
    assert!(width(&svg) > width(&text), "{svg}");
}

#[test]
fn treemap_titles_sections_and_leaves_draw_math_and_icons() {
    let svg = drawn(
        "treemap\ntitle Budget $$x^2$$\n\"Section fa:fa-car\"\n  \"Leaf $$x^2$$\": 30\n  \"fa:fa-car Cars\": 20\n\"Other\"\n  \"Plain\": 25\n",
        2,
        2,
    );
    // Labels with boxes stay clipped to their section or leaf; values stay
    // text.
    assert!(svg.contains("<g clip-path=\"url(#m-clip-m-0)\">"), "{svg}");
    assert!(svg.contains(">30</text>"), "{svg}");
    // A leaf's font shrinks until its label with the formula fits: a narrow
    // leaf draws the formula smaller than a wide one.
    let size = |svg: &str| -> f64 {
        let at = svg.find("aria-label=\"x^2\"").unwrap();
        let s = at + svg[at..].find("font-size=\"").unwrap() + 11;
        svg[s..s + svg[s..].find("px").unwrap()].parse().unwrap()
    };
    let wide = drawn("treemap\n\"A\"\n  \"Leaf long name $$x^2$$\": 50\n  \"B\": 50\n", 1, 0);
    let narrow = drawn("treemap\n\"A\"\n  \"Leaf long name $$x^2$$\": 15\n  \"B\": 85\n", 1, 0);
    assert!(size(&narrow) < size(&wide), "{narrow}");
}

#[test]
fn journey_titles_tasks_sections_and_legends_draw_math_and_icons() {
    drawn(
        "journey\n  title Day $$x^2$$ fa:fa-car\n  section Go $$x^2$$\n    Tea $$x^2$$: 5: Me\n",
        3,
        1,
    );
    // The legend (the actor circle's tooltip keeps the name as written).
    let legend = plain("journey\n  section S\n    Tea: 5: Me $$x^2$$\n");
    assert_eq!(legend.matches(r#"<g role="math" aria-label="x^2">"#).count(), 1, "{legend}");
    // A tall formula grows the task boxes, which moves the rows below.
    let tall = drawn("journey\n  section S\n    Tea $$x^2$$: 5: Me\n", 1, 0);
    let formula = drawn(
        "journey\n  section S\n    Tea $$\\frac{\\frac{\\frac{a}{b}}{c}}{\\frac{d}{\\frac{e}{f}}}$$: 5: Me\n",
        0,
        0,
    );
    assert!(view_box(&formula)[3] > view_box(&tall)[3], "{formula}");
}

#[test]
fn timeline_titles_sections_periods_and_events_draw_math_and_icons() {
    for direction in ["", " TD"] {
        drawn(
            &format!("timeline{direction}\n  title History $$x^2$$ fa:fa-car\n  section S $$x^2$$\n    2002 $$x^2$$ : Event $$x^2$$\n"),
            4,
            1,
        );
    }
    // A tall formula grows its node, which moves the events below.
    let short = drawn("timeline\n  2002 : $$x^2$$\n", 1, 0);
    let tall = plain("timeline\n  2002 : $$\\frac{\\frac{\\frac{a}{b}}{c}}{\\frac{d}{\\frac{e}{f}}}$$\n");
    assert!(view_box(&tall)[3] > view_box(&short)[3], "{tall}");
}

#[test]
fn gantt_titles_sections_and_tasks_draw_math_and_icons() {
    let head = "gantt\n  dateFormat YYYY-MM-DD\n";
    let svg = drawn(
        &format!("{head}  title Plan $$x^2$$ fa:fa-car\n  section Build $$x^2$$\n    Design $$x^2$$ :a1, 2024-01-01, 30d\n"),
        3,
        1,
    );
    // The task label keeps its id, and its text the class that fills it.
    assert!(svg.contains(r#"data-id="a1-text"><g role="math""#), "{svg}");
    assert!(svg.contains(r#"<text class="taskText taskText0 "#), "{svg}");
    // The label's measured width (its class's `width-…`) counts the formula.
    let width = |svg: &str| -> f64 {
        let at = svg.find("width-").expect("a task label") + 6;
        svg[at..at + svg[at..].find(['"', ' ']).unwrap()].parse().unwrap()
    };
    let task = |label: &str| format!("{head}  section S\n    {label} :a1, 2024-01-01, 30d\n");
    let boxed = drawn(&task("B $$\\frac{a}{b}$$"), 0, 0);
    assert!(width(&boxed) > width(&plain(&task("B"))) + 5.0, "{boxed}");
}

#[test]
fn c4_titles_elements_boundaries_and_relations_draw_math_and_icons() {
    let svg = drawn(
        "C4Context\n  title T $$x^2$$\n  Boundary(b0, \"B $$x^2$$ fa:fa-car\") {\n    Person(a, \"A $$x^2$$\", \"Does $$x^2$$\")\n    System(s, \"S\")\n  }\n  Rel(a, s, \"Uses $$x^2$$\", \"HTTP $$x^2$$\")\n",
        6,
        1,
    );
    // The element's name keeps the element's text colour.
    assert!(math_fills(&svg).iter().any(|f| f == "#FFFFFF"), "{svg}");
    // A tall formula in a description makes the element taller.
    let element = |descr: &str| format!("C4Context\n  Person(a, \"A\", \"{descr}\")\n");
    let tall = plain(&element("$$\\frac{\\frac{a}{b}}{\\frac{c}{d}}$$"));
    assert!(view_box(&tall)[3] > view_box(&plain(&element("abcd")))[3], "{tall}");
}

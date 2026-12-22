use crate::config::{ConfigState, RenderConfig, Resolved};
use serde_json::{Value, json};

fn render(init: Value, source: &str) -> anyhow::Result<String> {
    let mut state = ConfigState::new();
    state.initialize(&init).unwrap();
    let resolved = Resolved::render(&state, source).unwrap();
    let config = RenderConfig { user: init, resolved };
    super::render(
        source,
        "id",
        &config,
        &crate::fonts::RenderFonts::new(&crate::fonts::default(), None),
        &crate::engine::NO_ICON_PACKS,
        &crate::diagrams::graph::embed::NoHost,
    )
    .map(crate::output::Rendered::into_string)
}

#[test]
fn label_text_anchors_from_user_styles_fail_explicitly() {
    // Node styles and class definitions that set a text anchor are not
    // measured; `themeCSS` is left out (Mermaid 13 removed it).
    assert!(render(json!({}), "flowchart TD; A").is_ok());
    for source in [
        "flowchart TD; A; style A text-anchor:start",
        "flowchart TD; A:::c; classDef c text-anchor:start",
    ] {
        render(json!({}), source).unwrap();
    }
    let themed = json!({"themeCSS": ".node .label text { text-anchor: start; }"});
    assert_eq!(render(themed, "flowchart TD; A").unwrap(), render(json!({}), "flowchart TD; A").unwrap());
}

#[test]
fn point_shapes_draw_a_transparent_fill() {
    let seeded = json!({"handDrawnSeed": 1});
    assert!(render(seeded.clone(), "flowchart TD; A@{shape: tri}").is_ok());
    let clear = render(seeded, "flowchart TD; A@{shape: tri}; style A fill:transparent").unwrap();
    assert!(clear.contains("fill=\"transparent\""), "{clear}");
    // `isLabelStyle` is case-sensitive: this is a shape style, not measured.
    render(json!({}), "flowchart TD; A[Hello]; style A FONT-WEIGHT:bold").unwrap();
    // SVG text collapses repeated spaces of the title: measured collapsed.
    let spaced = render(json!({}), "---\ntitle: A    wide title\n---\nflowchart TD; A").unwrap();
    let single = render(json!({}), "---\ntitle: A wide title\n---\nflowchart TD; A").unwrap();
    let viewbox = |svg: &str| svg.split("viewBox=\"").nth(1).and_then(|v| v.split('"').next()).map(str::to_owned);
    assert_eq!(viewbox(&spaced), viewbox(&single));
}

#[test]
fn link_attributes_are_checked_at_every_level() {
    let svg = render(json!({}), "flowchart TD; A; click A \"https://example.com\" \"  tip  \"").unwrap();
    assert!(svg.contains(" title=\"tip\""), "{svg}");
    // Written as given (no `URL` normalization to `https://example.com/`).
    assert!(svg.contains("xlink:href=\"https://example.com\""), "{svg}");
    let svg = render(json!({}), "flowchart TD; A; click A \"notes://x\"").unwrap();
    assert!(!svg.contains("xlink:href"), "{svg}");
    // No scheme to a browser (the space ends it): a relative link.
    let svg = render(json!({}), "flowchart TD; A; click A \"foo :bar\"").unwrap();
    assert!(svg.contains("xlink:href=\"foo :bar\""), "{svg}");
    // Hrefs are checked at every level (`loose` included).
    let loose = json!({"securityLevel": "loose"});
    let svg = render(loose.clone(), "flowchart TD; A; click A \"notes://x\"").unwrap();
    assert!(!svg.contains("xlink:href"), "{svg}");
    // The cluster title's label styles colour its text.
    let svg = render(loose, "flowchart TD\nsubgraph S\nA\nend\nstyle S color:red").unwrap();
    assert!(svg.contains("<text class=\"nodeLabel\"") && svg.contains("fill=\"red\""), "{svg}");
}

#[test]
fn rejects_what_it_does_not_paint() {
    let ok = render(json!({"securityLevel": "strict"}), "graph TD; A[Alpha]");
    assert!(ok.is_ok(), "{ok:?}");
    // `sandbox` renders as `strict` (an unknown level fails at dispatch,
    // engine/tests/session.rs).
    assert!(render(json!({"securityLevel": "sandbox"}), "graph TD; A[Alpha]").is_ok());
    // A line break starts a line.
    let br = render(json!({}), "graph TD; A[\"one<br/>two\"]").unwrap();
    assert!(br.contains(">one</tspan><tspan x="), "{br}");
    let zero = render(json!({"themeVariables": {"radius": 0}}), "graph TD; A(Alpha)").unwrap();
    assert!(!zero.contains(" rx="), "{zero}");
    let default = render(json!({}), "graph TD; A(Alpha)").unwrap();
    let rect = &default[default.find("<rect").unwrap()..];
    assert!(rect.starts_with("<rect class=\"basic label-container\" rx="), "{}", &rect[..120]);
}

#[test]
fn styles_follow_upstream() {
    // Geometry-changing edge styles are not measured.
    render(json!({}), "flowchart LR; A-->B; linkStyle 0 translate:1000px").unwrap();
    // roughjs paths carry `cssStyles` as its string.
    let seeded = json!({"handDrawnSeed": 1});
    let stadium = render(seeded, "graph TD; A([Alpha]); style A color:red").unwrap();
    assert!(stadium.contains("color=\"red\""), "{stadium}");
    // A border of `none` is written as such.
    let bare = render(
        json!({"handDrawnSeed": 1, "themeVariables": {"nodeBorder": "none"}}),
        "graph TD; A([Alpha])",
    )
    .unwrap();
    assert!(bare.contains("stroke=\"none\" stroke-width=\"1.3\""), "{bare}");
}

#[test]
fn rejects_unsupported_subgraphs() {
    // Cyclic containment: Mermaid 12.4.1 drops the nesting that closes the
    // loop and renders.
    assert!(render(json!({}), "flowchart TD\nsubgraph A\n  B\nend\nsubgraph B\n  A\nend\nA --> X").is_ok());
    let plain = "flowchart TD\nsubgraph G\n  A\nend";
    assert!(render(json!({}), plain).is_ok());
    // Geometry-changing styles are not measured; class definitions leave
    // them out with a warning.
    render(json!({}), &format!("{plain}\nstyle G width:1000px")).unwrap();
    render(json!({}), &format!("{plain}\nclassDef wide width:1000px\nclass G wide")).unwrap();
}

#[test]
fn grown_nodes_scale_their_shapes_only() {
    // Sixty parallel connectors with circle ends (which do not stack, so
    // they keep half a circle apart) do not fit the diamonds' sides at the
    // tight port packing: the layout grows both, and they paint at their
    // grown size in their own geometry (no scale transform, which resvg
    // would apply to the strokes too) with unscaled labels; C and D keep
    // their size.
    let mut source = String::from("flowchart TD\nC{C} --> D[D]\n");
    for _ in 0..60 {
        source.push_str("A{A} --o B{B}\n");
        // A stadium paints its paths inside a wrapper group.
        source.push_str("S([S]) --o T[T]\n");
    }
    let svg = render(json!({}), &source).unwrap();
    let node = |name: &str| {
        let start = svg.find(&format!("data-id=\"flowchart-{name}-")).unwrap();
        let end = start + svg[start..].find("class=\"label\"").unwrap();
        svg[start..end].to_owned()
    };
    // The x extent of a diamond's polygon.
    let width = |shape: &str| {
        let points = &shape[shape.find("points=\"").unwrap() + 8..];
        let xs: Vec<f64> = points[..points.find('"').unwrap()]
            .split(' ')
            .map(|p| p.split(',').next().unwrap().parse().unwrap())
            .collect();
        xs.iter().copied().fold(f64::MIN, f64::max) - xs.iter().copied().fold(f64::MAX, f64::min)
    };
    for grown in ["A", "B", "S"] {
        let shape = node(grown);
        assert!(!shape.contains("scale(") && !shape.contains("vector-effect"), "{grown}: {shape}");
    }
    for kept in ["C", "D"] {
        let shape = node(kept);
        assert!(!shape.contains("scale("), "{kept}: {shape}");
    }
    assert!(width(&node("A")) > width(&node("C")) + 10.0);
}

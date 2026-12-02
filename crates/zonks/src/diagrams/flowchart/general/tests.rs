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
    )
}

#[test]
fn label_text_anchors_from_user_styles_fail_explicitly() {
    // Node styles, class definitions and `themeCSS` that set a text
    // anchor are rejected.
    assert!(render(json!({}), "flowchart TD; A").is_ok());
    for source in [
        "flowchart TD; A; style A text-anchor:start",
        "flowchart TD; A:::c; classDef c text-anchor:start",
    ] {
        let e = render(json!({}), source).unwrap_err();
        assert!(format!("{e:#}").contains("text-anchor"), "{source}: {e:#}");
    }
    let themed = json!({"themeCSS": ".node .label text { text-anchor: start; }"});
    let e = render(themed, "flowchart TD; A").unwrap_err();
    assert!(format!("{e:#}").contains("themeCSS"), "{e:#}");
}

#[test]
fn hand_drawn_rejects_what_roughjs_spells_differently() {
    let hand = json!({"look": "handDrawn", "handDrawnSeed": 1});
    assert!(render(hand.clone(), "flowchart TD; A --> B").is_ok());
    assert!(render(hand.clone(), "flowchart TD; A; style A stroke-width:2px").is_ok());
    // roughjs writes the option string: `2.0` stays `2.0`.
    let spelled = render(hand.clone(), "flowchart TD; A; style A stroke-width:2.0px");
    assert!(spelled.is_err(), "{spelled:?}");
    // An empty fill is falsy for roughjs (no hachure).
    let empty = render(
        json!({"look": "handDrawn", "handDrawnSeed": 1, "themeVariables": {"clusterBkg": ""}}),
        "flowchart TD\nsubgraph S\nA\nend",
    );
    assert!(empty.is_err(), "{empty:?}");
}

#[test]
fn point_shapes_reject_what_they_would_render_differently() {
    let seeded = json!({"handDrawnSeed": 1});
    assert!(render(seeded.clone(), "flowchart TD; A@{shape: tri}").is_ok());
    // `generator.path` drops a transparent fill path.
    let clear = render(seeded.clone(), "flowchart TD; A@{shape: tri}; style A fill:transparent");
    assert!(clear.is_err(), "{clear:?}");
    // A zero-width wave is NaN geometry, not a panic.
    let flat = render(
        json!({"handDrawnSeed": 1, "look": "classic", "flowchart": {"padding": -60, "minNodeWidth": 120}}),
        "flowchart TD; A@{shape: doc, label: \"\"}",
    );
    assert!(flat.is_err(), "{flat:?}");
    // `isLabelStyle` is case-sensitive: this is a shape style.
    let upper = render(json!({}), "flowchart TD; A[Hello]; style A FONT-WEIGHT:bold");
    assert!(upper.is_err(), "{upper:?}");
    // SVG text collapses repeated spaces of the title.
    let spaced = render(json!({}), "---\ntitle: A    wide title\n---\nflowchart TD; A");
    assert!(spaced.is_err(), "{spaced:?}");
    assert!(render(json!({}), "---\ntitle: A wide title\n---\nflowchart TD; A").is_ok());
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
    assert!(svg.contains("<text class=\"nodeLabel\"") && svg.contains("fill: red;"), "{svg}");
}

#[test]
fn rejects_what_it_does_not_paint() {
    let ok = render(json!({"securityLevel": "strict"}), "graph TD; A[Alpha]");
    assert!(ok.is_ok(), "{ok:?}");
    assert!(render(json!({"securityLevel": "sandbox"}), "graph TD; A[Alpha]").is_err());
    // A line break starts a line.
    let br = render(json!({}), "graph TD; A[\"one<br/>two\"]").unwrap();
    assert!(br.contains(">one</tspan><tspan x="), "{br}");
    let zero = render(json!({"themeVariables": {"radius": 0}}), "graph TD; A(Alpha)").unwrap();
    assert!(!zero.contains(" rx="), "{zero}");
    let default = render(json!({}), "graph TD; A(Alpha)").unwrap();
    let rect = &default[default.find("<rect").unwrap()..];
    assert!(
        rect.starts_with("<rect class=\"basic label-container\" style=\"\" rx="),
        "{}",
        &rect[..120]
    );
}

#[test]
fn styles_follow_upstream_or_fail() {
    // Geometry-changing edge styles are not supported.
    assert!(render(json!({}), "flowchart LR; A-->B; linkStyle 0 translate:1000px").is_err());
    // roughjs paths carry `cssStyles` as its string.
    let seeded = json!({"handDrawnSeed": 1});
    let stadium = render(seeded.clone(), "graph TD; A([Alpha]); style A color:red").unwrap();
    assert!(stadium.contains("style=\"color:red\""), "{stadium}");
    // roughjs omits a `none` path.
    assert!(
        render(
            json!({"handDrawnSeed": 1, "themeVariables": {"nodeBorder": "none"}}),
            "graph TD; A([Alpha])"
        )
        .is_err()
    );
}

#[test]
fn rejects_unsupported_subgraphs() {
    // Cyclic containment: Mermaid 12.4.1 drops the nesting that closes the
    // loop and renders.
    assert!(render(json!({}), "flowchart TD\nsubgraph A\n  B\nend\nsubgraph B\n  A\nend\nA --> X").is_ok());
    let plain = "flowchart TD\nsubgraph G\n  A\nend";
    assert!(render(json!({}), plain).is_ok());
    assert!(render(json!({}), &format!("{plain}\nstyle G width:1000px")).is_err());
    assert!(render(json!({}), &format!("{plain}\nclassDef wide width:1000px\nclass G wide")).is_err());
}

#[test]
fn grown_nodes_scale_their_shapes_only() {
    // Sixty parallel connectors with circle ends (which do not stack, so
    // they keep half a circle apart) do not fit the diamonds' sides at the
    // tight port packing: the layout grows both, and they paint at their
    // grown size with unscaled strokes and labels; C and D keep their size.
    let mut source = String::from("flowchart TD\nC{C} --> D[D]\n");
    for _ in 0..60 {
        source.push_str("A{A} --o B{B}\n");
        // A stadium paints its paths inside a wrapper group.
        source.push_str("S([S]) --o T[T]\n");
    }
    let svg = render(json!({}), &source).unwrap();
    let node = |name: &str| {
        let start = svg.find(&format!("id=\"id-flowchart-{name}-")).unwrap();
        let end = start + svg[start..].find("class=\"label\"").unwrap();
        svg[start..end].to_owned()
    };
    for grown in ["A", "B", "S"] {
        let shape = node(grown);
        assert!(shape.contains("<g transform=\"scale("), "{grown}: {shape}");
        // `vector-effect` is not inherited: on every stroked element.
        for tag in ["<path", "<polygon", "<circle"] {
            for part in shape.split(tag).skip(1) {
                let element = &part[..part.find('>').unwrap()];
                assert!(element.contains("vector-effect=\"non-scaling-stroke\""), "{grown}: {tag}{element}");
            }
        }
    }
    for kept in ["C", "D"] {
        let shape = node(kept);
        assert!(!shape.contains("scale("), "{kept}: {shape}");
    }
}

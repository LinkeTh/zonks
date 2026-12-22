use serde_json::json;

#[test]
fn the_default_look_comes_first_and_is_plain() {
    let default = super::of(&json!({}));
    assert_eq!(default.name, "default");
    assert!(default.rules.is_empty() && default.symbols.is_empty() && default.css.is_empty());
    assert_eq!(super::of(&json!({"look": "handDrawn"})).name, "default");
    assert_eq!(super::of(&json!({"look": 3})).name, "default");
}

#[test]
fn symbols_are_sorted_for_lookup() {
    for look in super::generated::LOOKS {
        assert!(look.symbols.windows(2).all(|w| w[0].0 < w[1].0), "{}", look.name);
        for (handler, _) in look.symbols {
            assert!(look.symbol(handler).is_some(), "{} {handler}", look.name);
        }
    }
}

fn render(look: &str, source: &str) -> String {
    let options = crate::Options {
        config: json!({ "look": look }),
        ..Default::default()
    };
    options.render(source).unwrap_or_else(|e| panic!("{look}: {e:#}"))
}

/// Every look draws a flowchart of the default look's shapes.
#[test]
fn every_look_draws_the_default_shapes() {
    let source = "flowchart LR\n  a[A] --> b{B} --> c([C]) --> d[(D)] --> e((E)) --> f>F] --> g{{G}}\n  g --> h@{ shape: doc } --> i@{ shape: bolt } --> j@{ shape: fork } --> k@{ shape: cloud }\n";
    for look in super::generated::LOOKS {
        let svg = render(look.name, source);
        assert!(svg.contains(&format!("data-look=\"{}\"", look.name)), "{}", look.name);
    }
}

#[test]
fn rules_reshape_the_drawn_shapes() {
    let source = "flowchart LR\n  a[A] --> b{B}\n";
    let fillet = render("fillet", source);
    assert!(!fillet.contains("<rect class=\"basic label-container"), "the rect is a path");
    let pixel = render("pixel", source);
    let diamond = &pixel[pixel.find("flowchart-b-").unwrap()..];
    let diamond = &diamond[..diamond.find("class=\"label\"").unwrap()];
    assert!(
        !diamond.contains("<polygon") && diamond.contains("<path"),
        "the diamond is stepped: {diamond}"
    );
    let inline = render("inline", source);
    assert_eq!(inline.matches("class=\"look-inline\"").count(), 2, "one channel per body");
    let askew = render("askew", source);
    assert_eq!(askew.matches("class=\"look-skew\"").count(), 2, "each shape slanted");
    // The look's stylesheet rules follow the shared ones: they win on the node's rect.
    let comic = render("comic", source);
    let doc = roxmltree::Document::parse(&comic).unwrap();
    let rect = doc
        .descendants()
        .find(|n| n.has_tag_name("rect") && n.attribute("class") == Some("basic label-container"))
        .expect("a's rect");
    assert_eq!(
        [
            crate::tests::effective(rect, "stroke-width"),
            crate::tests::effective(rect, "stroke-linejoin"),
            rect.attribute("filter")
        ],
        [Some("4.4px"), Some("round"), Some("url(#mermaid-look-shadow)")],
        "{comic}"
    );
}

/// A slanted node is measured wider: it makes room for its slant.
#[test]
fn a_slanted_shape_takes_its_room() {
    let width = |svg: &str| -> f64 {
        let at = svg.find("viewBox=\"").unwrap() + 9;
        svg[at..].split([' ', '"']).nth(2).unwrap().parse().unwrap()
    };
    let source = "flowchart TB\n  a[A tall label<br>on two lines<br>and three]\n";
    assert!(width(&render("askew", source)) > width(&render("default", source)));
}

/// A reshaped state keeps the paint its tag's rules gave it.
#[test]
fn reshaped_shapes_keep_their_paint() {
    let source = "stateDiagram-v2\n  [*] --> Idle\n";
    let paint = |svg: &str, tag: &str| {
        let doc = roxmltree::Document::parse(svg).unwrap();
        let state = doc.descendants().find(|n| n.attribute("data-id") == Some("state-Idle-0")).unwrap();
        let shape = state
            .descendants()
            .find(|n| n.has_tag_name(tag) && n.attribute("class") == Some("basic label-container"))
            .unwrap_or_else(|| panic!("no {tag}: {svg}"));
        if tag == "path" {
            assert_eq!(shape.attribute("data-shape"), Some("rect"), "the state's rect is a path");
        }
        ["fill", "stroke", "stroke-width"].map(|name| shape.attribute(name).map(str::to_owned))
    };
    let pixel = paint(&render("pixel", source), "path");
    assert!(pixel.iter().all(Option::is_some), "{pixel:?}");
    assert_eq!(pixel, paint(&render("default", source), "rect"), "with its rules");
}

/// A look's shadow is an SVG filter (WebKit ignores CSS `drop-shadow()` on
/// SVG shapes in a transformed page), coloured by the stylesheet.
#[test]
fn shadows_are_svg_filters() {
    let source = "flowchart LR\n  a[A] --> b{B}\n";
    for look in super::generated::LOOKS {
        let svg = render(look.name, source);
        assert!(!svg.contains("drop-shadow("), "{}: no CSS drop shadow", look.name);
        assert_eq!(svg.contains("<filter id=\"mermaid-look-shadow\""), look.shadow.is_some(), "{}", look.name);
    }
    let comic = render("comic", source);
    assert!(comic.contains("filter=\"url(#mermaid-look-shadow)\""), "{comic}");
    let doc = roxmltree::Document::parse(&comic).unwrap();
    let filter = doc.descendants().find(|n| n.attribute("id") == Some("mermaid-look-shadow")).unwrap();
    let shadow = filter.children().find(|n| n.has_tag_name("feDropShadow")).unwrap();
    assert_eq!(shadow.attribute("flood-color"), Some("#28253D"), "coloured by the stylesheet");
}

/// The theme's CSS shadow is a filter where the renderer defines one, and
/// stays CSS in the families that draw none.
#[test]
fn theme_shadows_are_svg_filters_where_defined() {
    let render = |source: &str| {
        let options = crate::Options {
            config: json!({ "theme": "default" }),
            ..Default::default()
        };
        options.render(source).unwrap()
    };
    let flowchart = render("flowchart LR\n  a --> b\n");
    assert!(
        flowchart.contains("filter=\"url(#mermaid-theme-shadow)\"") && flowchart.contains("<filter id=\"mermaid-theme-shadow\""),
        "{flowchart}"
    );
    assert!(!flowchart.contains("drop-shadow("));
    let kanban = render("kanban\n  todo[Todo]\n    a[Write]\n");
    assert!(kanban.contains("<filter id=\"mermaid-theme-shadow\""));
    let pie = render("pie\n  \"a\" : 1\n");
    assert!(!pie.contains("theme-shadow"));
}

/// Nested blocks cost the pixel look work in proportion to their number,
/// though each is larger than the last (jdi #736: cubic, and unmetered).
#[test]
fn nested_blocks_take_linear_work_in_the_pixel_look() {
    use crate::engine::WorkBudget;
    let session = |look: &str| {
        let mut session = crate::engine::EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({ "look": look })));
        session
    };
    let source = |depth: usize| format!("block-beta\n{}a[\"x\"]\n{}", "block\n".repeat(depth), "end\n".repeat(depth));
    let work = |look: &str, depth: usize| {
        let mut session = session(look);
        session.render_svg(&source(depth), "m").unwrap();
        session.last_render_work()
    };
    let (shallow, deep) = (work("pixel", 50), work("pixel", 400));
    assert!(deep < 10 * shallow, "{shallow} {deep}");
    let mut limited = session("pixel");
    limited.set_work_budget(WorkBudget::Units(deep - 1));
    let error = limited.render_svg(&source(400), "m").unwrap_err();
    assert_eq!(error.category, crate::engine::ErrorCategory::LimitExceeded, "{error}");
}

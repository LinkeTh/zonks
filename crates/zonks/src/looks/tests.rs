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
    // The look's stylesheet rules follow the shared ones.
    assert!(render("comic", source).contains("[data-look=&quot;comic&quot;].node rect"));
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
    let svg = render("pixel", "stateDiagram-v2\n  [*] --> Idle\n");
    assert!(svg.contains("data-shape=\"rect\""), "the state's rect is a path");
    assert!(svg.contains("path[data-shape=&quot;rect&quot;]"), "with its rules");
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
    assert!(comic.contains("filter:url(#mermaid-look-shadow)"));
    assert!(comic.contains("#mermaid-look-shadow feDropShadow{flood-color:"));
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
    assert!(flowchart.contains("filter:url(#mermaid-theme-shadow)") && flowchart.contains("<filter id=\"mermaid-theme-shadow\""));
    assert!(!flowchart.contains("filter:drop-shadow("));
    let kanban = render("kanban\n  todo[Todo]\n    a[Write]\n");
    assert!(kanban.contains("<filter id=\"mermaid-theme-shadow\""));
    let pie = render("pie\n  \"a\" : 1\n");
    assert!(!pie.contains("theme-shadow"));
}

use super::super::SHAPE_MAP;
use serde_json::json;

/// Every look with symbols draws every flowchart shape name and icon form.
#[test]
fn symbol_looks_cover_every_flowchart_shape() {
    for name in ["cutwork", "softform"] {
        let look = crate::looks::find(name).unwrap();
        for &(shape, handler) in SHAPE_MAP {
            let flowchart_name = shape.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
            if flowchart_name || matches!(handler, "iconSquare" | "iconRounded" | "iconCircle") {
                assert!(look.symbol(handler).is_some(), "{name}: no symbol for {shape} ({handler})");
            }
        }
    }
}

fn render(look: &str, source: &str) -> String {
    let options = crate::Options {
        config: json!({ "look": look }),
        ..Default::default()
    };
    options.render(source).unwrap_or_else(|e| panic!("{look}: {e:#}\n{source}"))
}

/// Every flowchart shape renders in the Cutwork look, from its symbol.
#[test]
fn every_shape_renders_from_its_symbol() {
    let mut source = String::from("flowchart LR\n");
    let mut count = 0;
    // Icon shapes need an icon (`icon_forms_draw_inside_their_frame`).
    for &(shape, handler) in SHAPE_MAP {
        if shape.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') && !handler.starts_with("icon") {
            source.push_str(&format!("  n{count}@{{ shape: {shape}, label: \"N {count}\" }}\n"));
            count += 1;
        }
    }
    for look in ["cutwork", "softform"] {
        let svg = render(look, &source);
        assert!(svg.contains(&format!("data-look=\"{look}\"")), "the nodes carry the look");
        assert!(svg.matches("symbol-body").count() > count / 2, "{look}: drawn from symbols");
    }
    let default = render("default", "flowchart LR\n  a[A] --> b{B} --> c([C]) --> d[(D)]\n");
    assert!(!default.contains("symbol-"), "the default look keeps its own shapes");
}

/// Icon shapes draw their artwork inside the symbol frame, the caption below.
#[test]
fn icon_forms_draw_inside_their_frame() {
    let svg = render(
        "cutwork",
        "flowchart LR\n  a@{ icon: \"fa:user\", form: square, label: Owner }\n  b@{ icon: \"fa:user\", label: Bare }\n",
    );
    assert_eq!(svg.matches("class=\"icon-shape").count(), 2, "{svg}");
    assert!(svg.contains("symbol-body symbol-rect"), "the square form is framed");
}

/// Authored rectangle paint reaches the rectangle symbols.
#[test]
fn rectangle_css_reaches_rectangle_symbols() {
    let options = crate::Options {
        config: json!({ "look": "cutwork" }),
        ..Default::default()
    };
    let svg = options.render("flowchart LR; A[Pack]:::hot\nclassDef hot fill:#f0a").unwrap();
    // The class rule (`.hot > *`) paints the symbol body.
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let body = xml
        .descendants()
        .find(|e| e.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == "symbol-rect")))
        .unwrap_or_else(|| panic!("{svg}"));
    assert!(!body.has_tag_name("rect"), "the symbol body is not itself a rect: {svg}");
    assert_eq!(body.attribute("fill"), Some("#f0a"), "{svg}");
}

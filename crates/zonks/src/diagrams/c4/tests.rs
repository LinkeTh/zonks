const COMPONENT: &str = "C4Component\nComponent(a, \"Accounts Controller\", \"Rust\", \"Provides account summaries to signed-in customers\")\n";

/// The rendered description's lines and the element's width.
fn description(source: &str) -> (usize, f64) {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    let descr = &svg[svg.find("class=\"c4-descr\"").expect("a description")..];
    let descr = &descr[..descr.find("</text>").unwrap()];
    let rect = &svg[svg.find("<rect").unwrap()..];
    let at = rect.find(" width=\"").unwrap() + 8;
    let width = rect[at..at + rect[at..].find('"').unwrap()].parse().unwrap();
    (descr.matches("text-outer-tspan").count(), width)
}

#[test]
fn elements_grow_before_their_text_wraps() {
    let (lines, width) = description(COMPONENT);
    assert_eq!(lines, 1);
    assert!(width > 216.0 && width <= 324.0, "{width}");
}

#[test]
fn an_explicit_width_or_padding_keeps_mermaids_wrapping() {
    for config in ["width: 216", "c4ShapePadding: 20"] {
        let (lines, width) = description(&format!("---\nconfig:\n  c4:\n    {config}\n---\n{COMPONENT}"));
        assert!(lines > 1, "{config}: {lines}");
        assert_eq!(width, 216.0, "{config}");
    }
}

/// Each element's centre, by its `data-id`.
fn centres(source: &str) -> Vec<(String, f64, f64)> {
    let svg = crate::render(source, "m").unwrap();
    let xml = roxmltree::Document::parse(&svg).unwrap();
    xml.descendants()
        .filter(|n| n.attribute("class").is_some_and(|c| c.contains("c4-shape")) && n.attribute("data-id").is_some())
        .map(|n| {
            let t = n.parent().unwrap().attribute("transform").unwrap();
            let (x, y) = t.trim_start_matches("translate(").trim_end_matches(')').split_once(", ").unwrap();
            (n.attribute("data-id").unwrap().to_owned(), x.parse().unwrap(), y.parse().unwrap())
        })
        .collect()
}

/// Mermaid 13 (#730): `direction` sets the grid's fill order. TB fills rows
/// of `c4ShapeInRow` downwards; LR makes a line a column, going right; BT
/// and RL put the lines in the opposite order.
#[test]
fn direction_sets_the_fill_order() {
    let body = "UpdateLayoutConfig($c4ShapeInRow=\"2\")\nPerson(a, \"A\")\nPerson(b, \"B\")\nPerson(c, \"C\")\n";
    let at = |direction: &str| {
        let c = centres(&format!("C4Context\n{direction}{body}"));
        let get = |id: &str| c.iter().find(|e| e.0 == id).map(|e| (e.1, e.2)).unwrap();
        (get("a"), get("b"), get("c"))
    };
    let (a, b, c) = at("");
    assert!(a.1 == b.1 && a.0 < b.0 && c.1 > a.1 && c.0 == a.0, "TB {a:?} {b:?} {c:?}");
    let (a, b, c) = at("direction LR\n");
    assert!(a.0 == b.0 && a.1 < b.1 && c.0 > a.0 && c.1 == a.1, "LR {a:?} {b:?} {c:?}");
    let (a, b, c) = at("direction RL\n");
    assert!(a.0 == b.0 && a.1 < b.1 && c.0 < a.0, "RL {a:?} {b:?} {c:?}");
    let (a, b, c) = at("direction BT\n");
    assert!(a.1 == b.1 && a.0 < b.0 && c.1 < a.1, "BT {a:?} {b:?} {c:?}");
    // A boundary without its own takes its parent's.
    let c = centres(&format!("C4Context\ndirection LR\nBoundary(x, \"X\") {{\n{body}}}\n"));
    assert_eq!(c[0].1, c[1].1, "{c:?}");
}

/// Mermaid 13 (D453, D454): `accTitle` is the accessible title, not the
/// drawn one; the front-matter title is drawn; `Boundary(global, …)` draws.
#[test]
fn titles_and_the_global_alias_draw() {
    let svg = crate::render(
        "---\ntitle: FM\n---\nC4Context\naccTitle: AT\nBoundary(global, \"G\") {\nPerson(a, \"A\")\n}\n",
        "m",
    )
    .unwrap();
    assert!(
        svg.contains("<title id=\"m-title\">AT</title>") && svg.contains("aria-labelledby=\"m-title\""),
        "{svg}"
    );
    assert!(svg.contains(">FM</text>") && !svg.contains(">AT</text>"), "{svg}");
    assert!(svg.contains(">G<") && svg.contains("stroke-dasharray=\"7.0,7.0\""), "{svg}");
}

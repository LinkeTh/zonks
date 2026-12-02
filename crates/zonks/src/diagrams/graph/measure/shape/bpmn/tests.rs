use serde_json::{Value, json};

/// `source` rendered with `config` (SVG labels: a blank label measures
/// empty), and the zonks-flow layout it recorded.
fn render(config: Value, source: &str) -> (String, crate::inspect::Layout) {
    let mut config = config;
    if config.get("htmlLabels").is_none() {
        config["htmlLabels"] = json!(false);
    }
    let options = crate::Options {
        config,
        ..crate::Options::default()
    };
    let (svg, mut inspection) = crate::inspect::capture(|| crate::render_with(source, &options));
    (svg.unwrap(), inspection.layouts.pop().unwrap())
}

/// The node group of `id`: its opening tag and its content up to the label.
fn node<'a>(svg: &'a str, id: &str) -> (&'a str, &'a str) {
    let at = svg.find(&format!("id=\"mermaid-flowchart-{id}-")).unwrap();
    let open = svg[..at].rfind("<g ").unwrap();
    let start = at + svg[at..].find('>').unwrap() + 1;
    let end = start + svg[start..].find("<g class=\"label\"").unwrap();
    (&svg[open..start], &svg[start..end])
}

/// The numeric attribute `name` of the first `tag` element in `markup`.
fn attr(markup: &str, tag: &str, name: &str) -> f64 {
    let at = markup.find(&format!("<{tag} ")).unwrap();
    let el = &markup[at..at + markup[at..].find('>').unwrap()];
    let key = format!(" {name}=\"");
    let s = el.find(&key).unwrap() + key.len();
    el[s..s + el[s..].find('"').unwrap()].parse().unwrap()
}

/// The reserved box (`rect.bpmn-bounds`): its size.
fn reserved(markup: &str) -> (f64, f64) {
    (attr(markup, "rect", "width"), attr(markup, "rect", "height"))
}

/// The ends every edge of `layout` docks at on node `id`, relative to its
/// centre.
fn docks(layout: &crate::inspect::Layout, id: &str) -> Vec<(f64, f64)> {
    let i = layout.nodes.iter().position(|n| n.id == id).unwrap();
    let (x, y) = (layout.nodes[i].x, layout.nodes[i].y);
    let ends: Vec<_> = layout
        .edges
        .iter()
        .flat_map(|e| {
            let from = (e.from == Some(i)).then(|| e.points[0]);
            let to = (e.to == Some(i)).then(|| *e.points.last().unwrap());
            from.into_iter().chain(to)
        })
        .map(|(px, py)| (px - x, py - y))
        .collect();
    assert!(!ends.is_empty(), "{id} has edges");
    ends
}

const ALL: &str = "s@{ shape: bpmn-start }\n  i@{ shape: bpmn-intermediate }\n  b@{ shape: bpmn-boundary }\n  e@{ shape: bpmn-end }\n  g@{ shape: bpmn-gateway }\n  a@{ shape: bpmn-activity }\n  d@{ shape: bpmn-data }\n  st@{ shape: bpmn-data-store }\n  n@{ shape: bpmn-annotation }\n  s --> i --> b --> g --> a --> e\n  g --> d\n  g --> st\n  n --- a\n";

#[test]
fn events_draw_their_rings_with_the_caption_below() {
    let (svg, _) = render(json!({}), &format!("flowchart LR\n  {ALL}"));
    for (id, position, rings, width) in [
        ("s", "start", 1, "1.6"),
        ("i", "intermediate", 2, "1.4"),
        ("b", "boundary", 2, "1.4"),
        ("e", "end", 1, "3.4"),
    ] {
        let (group, body) = node(&svg, id);
        assert!(
            group.contains(&format!("class=\"node default  bpmn-event bpmn-event-{position}\"")),
            "{group}"
        );
        assert!(body.contains("<rect class=\"bpmn-bounds\""), "{body}");
        assert!(body.contains("opacity=\"0\" aria-hidden=\"true\""), "{body}");
        assert!(
            body.contains("<g class=\"bpmn-event-body\" style=\"\"><circle class=\"bpmn-event-ring\" r=\"18\""),
            "{body}"
        );
        assert_eq!(body.matches("<circle").count(), rings, "{body}");
        assert_eq!(body.matches(&format!("style=\"stroke-width: {width}px;\"")).count(), rings, "{body}");
        if rings == 2 {
            assert!(body.contains("class=\"bpmn-event-ring bpmn-event-ring-inner\" r=\"15\""), "{body}");
        }
        // A caption band below and an empty one above: 36 + 2 × (6 + h).
        let (w, h) = reserved(body);
        assert!(w >= 36.0 && h > 36.0 + 12.0, "{w} × {h}");
    }
}

#[test]
fn a_blank_label_reserves_only_the_drawn_body() {
    let source = "flowchart LR\n  s[\" \"]@{ shape: bpmn-start }\n  g[\" \"]@{ shape: bpmn-gateway }\n  d[\" \"]@{ shape: bpmn-data }\n  st[\" \"]@{ shape: bpmn-data-store }\n  a[\" \"]@{ shape: bpmn-activity }\n  s --> g --> d --> st --> a\n";
    let (svg, layout) = render(json!({}), source);
    for (id, size) in [("s", (36.0, 36.0)), ("g", (50.0, 50.0)), ("d", (36.0, 50.0)), ("st", (50.0, 50.0))] {
        assert_eq!(reserved(node(&svg, id).1), size, "{id}");
        let placed = layout.nodes.iter().find(|n| n.id == id).unwrap();
        assert_eq!((placed.width, placed.height), size, "{id}");
    }
    // The activity's minimum size, without a bounds rect.
    let (_, body) = node(&svg, "a");
    assert!(!body.contains("bpmn-bounds"), "{body}");
    assert_eq!((attr(body, "rect", "width"), attr(body, "rect", "height")), (100.0, 80.0));
}

#[test]
fn gateways_data_and_annotations_draw_mermaids_markup() {
    let (svg, _) = render(json!({}), &format!("flowchart TB\n  {ALL}"));
    let (group, body) = node(&svg, "g");
    assert!(group.contains("class=\"node default  bpmn-gateway\""), "{group}");
    assert!(
        body.contains("<g class=\"bpmn-gateway-body\"><polygon class=\"bpmn-gateway-diamond\" points=\"0,-25 25,0 0,25 -25,0\" style=\"\">"),
        "{body}"
    );
    let (group, body) = node(&svg, "a");
    assert!(group.contains("class=\"node default  bpmn-activity\""), "{group}");
    // 16 wider than its label (120: `minNodeWidth`).
    assert!(
        body.starts_with("<g class=\"bpmn-activity-body\"><rect class=\"bpmn-activity-rect\" x=\"-68\" y=\"-40\" width=\"136\" height=\"80\" rx=\"10\" ry=\"10\" style=\"\">"),
        "{body}"
    );
    let (group, body) = node(&svg, "d");
    assert!(group.contains("class=\"node default  bpmn-data-object\""), "{group}");
    assert!(
        body.contains("<path class=\"bpmn-data-page\" d=\"M-18,-25 H8 L18,-15 V25 H-18 Z\" style=\"\">"),
        "{body}"
    );
    assert!(body.contains("<path class=\"bpmn-data-fold\" d=\"M8,-25 V-15 H18\">"), "{body}");
    let (group, body) = node(&svg, "st");
    assert!(group.contains("class=\"node default  bpmn-data-store\""), "{group}");
    assert!(
        body.contains("<path class=\"bpmn-store-body\" d=\"M-25,-19 a25,6 0 0 1 50,0 V19 a25,6 0 0 1 -50,0 Z\" style=\"\">"),
        "{body}"
    );
    for y in ["-19", "-14", "-9"] {
        assert!(
            body.contains(&format!("<path class=\"bpmn-store-rings\" d=\"M-25,{y} a25,6 0 0 0 50,0\">")),
            "{body}"
        );
    }
    let (group, body) = node(&svg, "n");
    assert!(group.contains("class=\"node default  bpmn-annotation\""), "{group}");
    // The bracket on the left of a box 22 wider than the label, at least 28 high.
    let (w, h) = reserved(body);
    assert!(h >= 28.0, "{h}");
    let d = format!("M{},{} h-6 V{} h6", -w / 2.0 + 6.0, -h / 2.0, h / 2.0);
    assert!(body.contains(&format!("<path class=\"bpmn-annotation-bracket\" d=\"{d}\">")), "{body}");
}

#[test]
fn annotations_wrap_at_160() {
    let long = "a long annotation that wraps at one hundred and sixty pixels";
    let (svg, _) = render(json!({}), &format!("flowchart LR\n  n@{{ shape: bpmn-annotation, label: \"{long}\" }}\n"));
    let (w, h) = reserved(node(&svg, "n").1);
    assert!(w <= 160.0 + 22.0, "{w}");
    assert!(h > 40.0, "wrapped: {h}");
}

#[test]
fn edges_dock_on_the_drawn_body() {
    for dir in ["LR", "TB"] {
        let (_, layout) = render(json!({}), &format!("flowchart {dir}\n  {ALL}"));
        let close = |a: f64, b: f64| (a - b).abs() < 0.5;
        for id in ["s", "i", "b", "e"] {
            for (x, y) in docks(&layout, id) {
                assert!(close((x * x + y * y).sqrt(), 18.0), "{dir} {id}: ({x}, {y})");
            }
        }
        for (x, y) in docks(&layout, "g") {
            assert!(close(x.abs() + y.abs(), 25.0), "{dir} g: ({x}, {y})");
        }
        for (id, hw, hh) in [("d", 18.0, 25.0), ("st", 25.0, 25.0)] {
            for (x, y) in docks(&layout, id) {
                assert!(x.abs() <= hw + 0.5 && y.abs() <= hh + 0.5, "{dir} {id}: ({x}, {y})");
                assert!(close(x.abs(), hw) || close(y.abs(), hh), "{dir} {id}: ({x}, {y})");
            }
        }
        // Annotations take an edge on whichever face of their box it
        // reaches, as Mermaid 12.4.1 draws them, not only on the bracket.
        let a = layout.nodes.iter().find(|n| n.id == "n").unwrap();
        let (hw, hh) = (a.width / 2.0, a.height / 2.0);
        let n = docks(&layout, "n");
        assert!(!n.is_empty(), "{dir}");
        for (x, y) in n {
            assert!(x.abs() <= hw + 0.5 && y.abs() <= hh + 0.5, "{dir} n: ({x}, {y})");
            assert!(close(x.abs(), hw) || close(y.abs(), hh), "{dir} n: ({x}, {y})");
        }
    }
}

#[test]
fn every_look_draws_the_same_shapes() {
    let source = format!("flowchart LR\n  {ALL}");
    let strip = |svg: &str| {
        let mut bodies: Vec<String> = ["s", "i", "b", "e", "g", "a", "d", "st", "n"]
            .iter()
            .map(|id| node(svg, id).1.to_owned())
            .collect();
        bodies.sort();
        bodies
    };
    let (classic, _) = render(json!({"look": "classic"}), &source);
    for look in ["handDrawn", "neo"] {
        let (svg, _) = render(json!({"look": look, "handDrawnSeed": 1}), &source);
        assert_eq!(strip(&svg), strip(&classic), "{look}");
        let class = if look == "handDrawn" { "rough-node" } else { "node" };
        assert!(svg.contains(&format!("class=\"{class} default  bpmn-gateway\"")), "{look}");
    }
}

#[test]
fn an_icon_makes_the_vertex_an_icon_shape() {
    // `getTypeFromVertex`: the icon wins over the shape, and `bpmn` is no
    // registered pack (the unknown icon).
    let (svg, _) = render(
        json!({"htmlLabels": true}),
        "flowchart LR\n  b@{ shape: bpmn-start, icon: \"bpmn:message\" }\n",
    );
    assert!(!svg.contains("bpmn-event"), "{svg}");
    assert!(svg.contains("icon-shape default"), "{svg}");
}

#[test]
fn agentflow_replaces_bpmn_shapes_with_its_default() {
    let svg = crate::render("agentflow LR\n  a@{ shape: bpmn-gateway }\n", "af").unwrap();
    assert!(!svg.contains("bpmn-gateway"), "{svg}");
}

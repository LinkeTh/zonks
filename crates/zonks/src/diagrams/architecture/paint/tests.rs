use super::icon_name;

#[test]
fn icon_names_follow_iconify() {
    for (name, expected) in [
        ("database", Some(("mermaid-architecture", "database"))),
        ("mermaid-architecture:disk", Some(("mermaid-architecture", "disk"))),
        ("p:mermaid-architecture:cloud", Some(("mermaid-architecture", "cloud"))),
        ("@p:mermaid-architecture:cloud", Some(("mermaid-architecture", "cloud"))),
        ("logos-aws", Some(("logos", "aws"))),
        ("@p:server", None),
        ("-x", None),
        ("a:b:c:d", None),
        (":x", None),
    ] {
        assert_eq!(icon_name(name), expected, "{name}");
    }
}

#[test]
fn service_docks_clear_the_caption_and_keep_the_icon_centered() {
    let (svg, inspection) = crate::inspect::capture(|| {
        crate::render(
            "architecture-beta\nservice a[Several words long enough to wrap]\nservice b\na:B <-- T:b\n",
            "arch",
        )
        .unwrap()
    });
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let service = xml.descendants().find(|e| e.attribute("data-id") == Some("service-a")).unwrap();
    let placed = &inspection.layouts[0].nodes[0];
    let edge = &inspection.layouts[0].edges[0];
    assert!(placed.width > 80.0 && placed.height > 100.0);
    let icon_x = super::n(placed.x - 40.0);
    let icon_y = super::n(placed.y - placed.height / 2.0);
    assert_eq!(service.attribute("transform").unwrap(), format!("translate({icon_x},{icon_y})"));
    let &(x, y) = edge.points.first().unwrap();
    assert!((x - placed.x).abs() < 1e-6);
    assert!((y - placed.y - placed.height / 2.0).abs() < 1e-6);
    let arrow = xml.descendants().find(|e| e.attribute("class") == Some("arrow")).unwrap();
    let arrow_y = arrow
        .attribute("transform")
        .unwrap()
        .trim_end_matches(')')
        .split_once(',')
        .unwrap()
        .1
        .parse::<f64>()
        .unwrap();
    // A bottom end points up: the tip is on the top edge of its polygon.
    assert!((arrow_y - y).abs() < 1e-6);
}

#[test]
fn junction_and_group_end_dock_on_their_own_geometry() {
    let (_, inspection) = crate::inspect::capture(|| {
        crate::render(
            "architecture-beta\ngroup g\nservice member in g\njunction j\nservice a\nmember{group}:R -- L:j\nj:R -- L:a\n",
            "arch",
        )
        .unwrap()
    });
    let layout = &inspection.layouts[0];
    let inbound = &layout.edges[0];
    let boundary = &layout.nodes[inbound.from.unwrap()];
    assert_eq!(boundary.id, "g");
    assert!((inbound.points[0].0 - boundary.x - boundary.width / 2.0).abs() < 1e-6);
    let junction = &layout.nodes[inbound.to.unwrap()];
    assert_eq!((junction.width, junction.height), (1.0, 1.0));
    let center = (junction.x, junction.y);
    assert_eq!(inbound.points.last(), Some(&center));
    assert_eq!(layout.edges[1].points.first(), Some(&center));
}

#[test]
fn routes_stay_orthogonal_at_a_junction_with_two_ends_on_one_side() {
    let (_, inspection) =
        crate::inspect::capture(|| crate::render("architecture-beta\nservice a\nservice b\njunction j\nj:L -- R:b\na:R -- L:j\n", "arch").unwrap());
    let layout = &inspection.layouts[0];
    let junction = &layout.nodes[layout.edges[0].from.unwrap()];
    let center = (junction.x, junction.y);
    assert_eq!(layout.edges[0].points.first(), Some(&center));
    assert_eq!(layout.edges[1].points.last(), Some(&center));
    for edge in &layout.edges {
        for pair in edge.points.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            assert!((a.0 - b.0).abs() < 1e-8 || (a.1 - b.1).abs() < 1e-8);
        }
    }
}

#[test]
fn arrow_at_an_ancestor_border_points_from_the_child_to_its_dock() {
    let (svg, inspection) = crate::inspect::capture(|| {
        crate::render(
            "architecture-beta\ngroup outer\ngroup inner in outer\nservice a in outer\nservice b in inner\na{group}:R <-- L:b\n",
            "arch",
        )
        .unwrap()
    });
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let arrow = xml.descendants().find(|e| e.attribute("class") == Some("arrow")).unwrap();
    let points = &inspection.layouts[0].edges[0].points;
    assert!(points[1].0 < points[0].0);
    let size = 80.0 / 6.0;
    let (dock_x, dock_y) = points[0];
    assert_eq!(arrow.attribute("points").unwrap(), super::arrow_points(super::super::db::Dir::L, size));
    assert_eq!(
        arrow.attribute("transform").unwrap(),
        format!("translate({},{})", super::n(dock_x - size), super::n(dock_y - size / 2.0))
    );
}

#[test]
fn horizontal_edges_meet_the_icon_on_both_sides_of_a_tall_caption() {
    let caption = "Some fairly wide words ".repeat(10);
    let source =
        format!("architecture-beta\nservice left\nservice center(server)[{caption}]\nservice right\nleft:R -- L:center\ncenter:R -- L:right\n");
    let (svg, inspection) = crate::inspect::capture(|| crate::render(&source, "arch").unwrap());
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let center = xml.descendants().find(|e| e.attribute("data-id") == Some("service-center")).unwrap();
    let translated = center
        .attribute("transform")
        .unwrap()
        .strip_prefix("translate(")
        .unwrap()
        .strip_suffix(')')
        .unwrap()
        .split_once(',')
        .unwrap();
    let (x, y) = (translated.0.parse::<f64>().unwrap(), translated.1.parse::<f64>().unwrap());
    let layout = &inspection.layouts[0];
    let bounds = layout.nodes.iter().find(|n| n.id == "center").unwrap();
    // Both margins extend beyond the icon, and the complete box center falls below it.
    assert!(bounds.x - bounds.width / 2.0 < x && x + 80.0 < bounds.x + bounds.width / 2.0);
    assert!(bounds.y > y + 80.0);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let left = *layout.edges[0].points.last().unwrap();
    let right = layout.edges[1].points[0];
    assert!(near(left.0, x) && near(right.0, x + 80.0));
    assert!(near(left.1, y + 40.0) && near(right.1, y + 40.0));
}

#[test]
fn inspection_resolves_nested_group_ends_and_each_drawn_element() {
    let (svg, inspection) = crate::inspect::capture(|| {
        crate::render(
            "architecture-beta\ngroup outer\ngroup left in outer\ngroup right in outer\njunction j in left\nservice c in right\nj{group}:R -- L:c{group}\n",
            "arch",
        ).unwrap()
    });
    let graph = &inspection.graphs[0];
    let xml = roxmltree::Document::parse(&svg).unwrap();
    for (id, parent, group, kind) in [
        ("outer", None, true, "group"),
        ("left", Some("outer"), true, "group"),
        ("right", Some("outer"), true, "group"),
        ("j", Some("left"), false, "junction"),
        ("c", Some("right"), false, "service"),
    ] {
        let n = graph.nodes.iter().find(|n| n.id == id).unwrap();
        assert_eq!((n.parent.as_deref(), n.is_group, n.shape.as_str()), (parent, group, kind));
        let dom_id = n.dom_id.as_deref().unwrap();
        assert!(xml.descendants().any(|e| e.attribute("data-id") == Some(dom_id)), "{dom_id}");
    }
    assert_eq!((&*graph.edges[0].start, &*graph.edges[0].end), ("left", "right"));
}

#[test]
fn labelled_parallel_routes_have_distinct_paths_and_label_ids() {
    for (source, expected) in [
        (
            "architecture-beta\ngroup outer\ngroup left in outer\ngroup right in outer\nservice a_b in left\njunction a in left\nservice c in right\nservice b_c in right\na_b{group}:R -[first]- L:c{group}\na{group}:R -[second]- L:b_c{group}\n",
            [("L_a_b_c_0", "left", "right"), ("L_a_b_c_1", "left", "right")],
        ),
        (
            "architecture-beta\nservice a\nservice b\na:R -[first]- L:b\nb:L -[second]- R:a\n",
            [("L_a_b_0", "a", "b"), ("L_b_a_0", "b", "a")],
        ),
    ] {
        let (svg, inspection) = crate::inspect::capture(|| crate::render(source, "arch").unwrap());
        let xml = roxmltree::Document::parse(&svg).unwrap();
        let graph = &inspection.graphs[0];
        assert_eq!(graph.edges.len(), 2);
        for ((e, (id, start, end)), text) in graph.edges.iter().zip(expected).zip(["first", "second"]) {
            assert_eq!((e.id.as_str(), e.start.as_str(), e.end.as_str()), (id, start, end));
            let paths = xml.descendants().filter(|n| n.has_tag_name("path") && n.attribute("data-id") == Some(id));
            assert_eq!(paths.count(), 1);
            let mut labels = xml.descendants().filter(|n| n.has_tag_name("g") && n.attribute("data-id") == Some(id));
            let label = labels.next().unwrap();
            assert!(labels.next().is_none());
            assert!(label.has_tag_name("g"));
            assert!(label.descendants().any(|n| n.is_text() && n.text() == Some(text)));
        }
    }
}

#[test]
fn icon_size_and_padding_follow_the_configuration() {
    let mut session = crate::EngineSession::new(crate::fonts::default());
    session.initialize(Some(&serde_json::json!({"architecture": {"iconSize": 50.5, "padding": 25}})));
    let svg = session.render_svg("architecture-beta\n  service a(server)\n", "a").unwrap();
    assert!(svg.contains("width=\"50.5\" height=\"50.5\" viewBox=\"0 0 80 80\""), "{svg}");
    // `setupGraphViewbox`: the painted box plus the padding on each side.
    assert!(svg.contains("viewBox=\"-17 -17 100.5 100.5\""), "{svg}");
}

#[test]
fn edge_labels_wrap_at_the_ideal_edge_length() {
    let lines = |config: serde_json::Value, sides: &str| {
        let mut session = crate::EngineSession::new(crate::fonts::default());
        session.initialize(Some(&config));
        let source = format!("architecture-beta\n  service a\n  service b\n  a:{sides}\n");
        session.render_svg(&source, "a").unwrap().matches("text-outer-tspan").count()
    };
    let label = "-[a fairly long label that should wrap somewhere]-";
    let default = serde_json::json!({});
    let x = lines(default.clone(), &format!("R {label} L:b"));
    // Between vertical sides Mermaid divides the length by 1.5.
    assert!(lines(default.clone(), &format!("B {label} T:b")) > x);
    // The length is `idealEdgeLengthMultiplier * iconSize`.
    assert!(lines(serde_json::json!({"architecture": {"iconSize": 40}}), &format!("R {label} L:b")) > x);
    let long = serde_json::json!({"architecture": {"idealEdgeLengthMultiplier": 10}});
    assert_eq!(lines(long, &format!("R {label} L:b")), 1);
}

#[test]
fn icon_text_is_clamped_to_the_icon_box_with_an_ellipsis() {
    let svg = crate::render(
        "architecture-beta\n  service a\"Some <b>bold</b> text that is rather long and goes on and on\"\n",
        "arch",
    )
    .unwrap();
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let text = xml.descendants().find(|e| e.attribute("class") == Some("node-icon-text")).unwrap();
    let lines: Vec<String> = text
        .children()
        .map(|l| l.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect())
        .collect();
    // `floor((80 - 2) / 16)` lines, the last cut to fit its ellipsis.
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[0], "Some");
    assert!(lines[3].ends_with('…') && lines[3].len() < "rather long…".len(), "{lines:?}");
}

#[test]
fn a_loop_runs_from_its_ports_to_cytoscapes_loop_midpoint() {
    let svg = crate::render("architecture-beta\n  service a\n  service b\n  a:R --> T:a\n  a:B -- T:b\n", "arch").unwrap();
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let service = xml.descendants().find(|e| e.attribute("data-id") == Some("service-a")).unwrap();
    let (x, y) = service.attribute("transform").unwrap()["translate(".len()..]
        .trim_end_matches(')')
        .split_once(',')
        .unwrap();
    let (x, y): (f64, f64) = (x.parse().unwrap(), y.parse().unwrap());
    let path = xml
        .descendants()
        .find(|e| e.has_tag_name("path") && e.attribute("data-id") == Some("L_a_a_0"))
        .unwrap();
    let n = super::n;
    let expected = format!(
        "M {},{} L {},{} L{},{}",
        n(x + 80.0),
        n(y + 40.0),
        n(x - 28.0),
        n(y - 28.0),
        n(x + 40.0),
        n(y)
    );
    assert_eq!(path.attribute("d").unwrap(), expected);
    // The arrow keeps the declared top side: it points down into the icon.
    let arrow = path.next_sibling_element().unwrap();
    assert_eq!(
        arrow.attribute("points").unwrap(),
        super::geometry::arrow_points(super::super::db::Dir::T, 80.0 / 6.0)
    );
}

#[test]
fn group_titles_start_at_the_group_corner_beside_the_icon() {
    let svg = crate::render("architecture-beta\n  group g(cloud)[Group G]\n  service a in g\n", "arch").unwrap();
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let rect = xml.descendants().find(|e| e.attribute("data-id") == Some("group-g")).unwrap();
    let at = |k| rect.attribute(k).unwrap().parse::<f64>().unwrap();
    let title = xml.descendants().find(|e| e.attribute("text-anchor") == Some("start")).unwrap();
    // `drawGroups`: the corner plus the group icon (0.75 padding) and 4; down by fontSize / 2 - 3 + 2.
    let n = super::n;
    let expected = format!("translate({}, {})", n(at("x") + 30.0 + 4.0), n(at("y") + 5.0 + 2.0));
    assert_eq!(title.attribute("transform").unwrap(), expected);
}

#[test]
fn edge_labels_turn_as_draw_edges_turns_them() {
    let turn = |sides: &str| {
        let svg = crate::render(&format!("architecture-beta\n  service a\n  service b\n  a:{sides}\n"), "arch").unwrap();
        let xml = roxmltree::Document::parse(&svg).unwrap();
        let g = xml
            .descendants()
            .find(|e| e.has_tag_name("g") && e.attribute("data-id") == Some("L_a_b_0"))
            .unwrap();
        let tf = g.attribute("transform").unwrap();
        (
            tf[tf.find(')').unwrap() + 1..].to_owned(),
            g.attribute("dominant-baseline").unwrap().to_owned(),
        )
    };
    let pair = |r: &str, b: &str| (r.to_owned(), b.to_owned());
    assert_eq!(turn("R -[x]- L:b"), pair("", "middle"));
    assert_eq!(turn("B -[x]- T:b"), pair(" rotate(-90)", "middle"));
    // `-x * y * 45` with x = 1 for an L side, y = 1 for a T side, else -1.
    assert_eq!(turn("B -[x]- L:b"), pair(" rotate(45)", "auto"));
    assert_eq!(turn("L -[x]- T:b"), pair(" rotate(-45)", "auto"));
    assert_eq!(turn("R -[x]- B:b"), pair(" rotate(-45)", "auto"));
}

#[test]
fn a_turned_label_wider_than_its_column_keeps_its_edge_straight() {
    // In Noto Sans the turned labels have seven, six, five and five lines.
    // The first three are 79.104 px long, a length whose reserved row gap
    // summed a rounding error short of the label's carrier: the label moved
    // below c and the edge detoured around it (jdi #311).
    for label in [
        "a fairly long label that should wrap somewhere",
        "a long label that should wrap somewhere",
        "label that should wrap somewhere",
        "a fairly long label that should wrap",
    ] {
        let source = format!("architecture-beta\n  service a\n  service b\n  service c\n  a:R -[{label}]- L:b\n  a:B -[{label}]- T:c\n");
        let svg = crate::engine::EngineSession::new(crate::fonts::default())
            .render_svg(&source, "arch")
            .unwrap();
        let xml = roxmltree::Document::parse(&svg).unwrap();
        let path = xml
            .descendants()
            .find(|e| e.has_tag_name("path") && e.attribute("data-id") == Some("L_a_c_0"))
            .unwrap();
        // The turned label is wider than the column: the frame makes room beside it.
        assert_eq!(path.attribute("d").unwrap().matches('L').count(), 1, "{label}: {svg}");
    }
}

#[test]
fn code_span_titles_render_monospace() {
    // Mermaid 13 reads architecture labels as Markdown (`markdownAlwaysOn`)
    // and draws a code span monospace (Mermaid 12's `markdownToLines`
    // dropped it).
    let (svg, inspection) = crate::inspect::capture(|| {
        crate::render(
            "architecture-beta\ngroup g(cloud)[`x`]\nservice a(database)[`plain`] in g\nservice b(server)[\"`a`\"] in g\nservice c(disk) in g\nservice d(disk)[\"a<br/>`b`<br/>c\"]\na:R -- L:b\nb:R -- L:c\nc:R -- L:d\n",
            "arch",
        )
        .unwrap()
    });
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let rows = |id: &str| -> Vec<(String, usize)> {
        let service = xml.descendants().find(|e| e.attribute("data-id") == Some(id)).unwrap();
        service
            .descendants()
            .filter(|e| e.attribute("class") == Some("text-outer-tspan row"))
            .map(|e| (e.attribute("y").unwrap().to_owned(), e.children().filter(|c| c.is_element()).count()))
            .collect()
    };
    assert_eq!(rows("service-a"), [("-0.1em".to_owned(), 1)]);
    // A quoted markdown string has no code span inside (its backticks are
    // the quotes): its text through the label path, not monospace.
    assert_eq!(rows("service-b"), []);
    let mono = |id: &str, text: &str| {
        let service = xml.descendants().find(|e| e.attribute("data-id") == Some(id)).unwrap();
        let run = service.descendants().find(|e| e.is_text() && e.text() == Some(text)).expect("the title");
        run.ancestors().any(|e| e.attribute("font-family").is_some_and(|f| f.contains("mono")))
    };
    assert!(!mono("service-b", "a"), "{svg}");
    // Tags go through the label path as well.
    assert!(!mono("service-d", "a") && mono("service-d", "b") && !mono("service-d", "c"), "{svg}");
    let nodes = &inspection.layouts[0].nodes;
    let size = |id: &str| {
        let n = nodes.iter().find(|n| n.id == id).unwrap();
        (n.width, n.height)
    };
    // A title now adds its line to the service's box.
    assert!(size("a").1 > size("c").1);
    assert!(size("b").1 > size("c").1);
}

#[test]
fn edge_labels_sit_where_draw_edges_puts_them() {
    let at = |sides: &str| {
        let svg = crate::render(&format!("architecture-beta\n  service a\n  service b\n  a:{sides}\n"), "arch").unwrap();
        let xml = roxmltree::Document::parse(&svg).unwrap();
        let path = xml
            .descendants()
            .find(|e| e.has_tag_name("path") && e.attribute("data-id") == Some("L_a_b_0"))
            .unwrap();
        let points: Vec<(f64, f64)> = path
            .attribute("d")
            .unwrap()
            .split(['M', 'L'])
            .filter_map(|p| p.trim().split_once(','))
            .map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap()))
            .collect();
        let tf = xml
            .descendants()
            .find(|e| e.has_tag_name("g") && e.attribute("data-id") == Some("L_a_b_0"))
            .unwrap()
            .attribute("transform")
            .unwrap();
        let (x, y) = tf["translate(".len()..tf.find(')').unwrap()].split_once(", ").unwrap();
        (points, (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap()))
    };
    // `translate(midX, midY)` on a straight edge.
    let (points, (x, y)) = at("R -[x]- L:b");
    let (a, b) = (points[0], points[points.len() - 1]);
    assert!((x - (a.0 + b.0) / 2.0).abs() < 1e-6 && (y - a.1).abs() < 1e-6, "{points:?} {x},{y}");
    // A mixed-side label sits inside its corner, towards both legs.
    let (points, (x, y)) = at("B -[x]- L:b");
    let corner = points[points.len() - 2];
    assert!(x > corner.0 && y < corner.1, "{points:?} {x},{y}");
}

/// An `iconText` word wider than the icon starts at the flex item's left
/// edge and is clipped there (`overflow: hidden`); fitting text needs no
/// clip.
#[test]
fn wide_icon_text_words_are_clipped() {
    let svg = crate::render("architecture-beta\nservice a \"Supercalifragilistic short\"[A]\n", "arch").unwrap();
    assert!(
        svg.contains(
            "<clipPath id=\"arch-icon-text-clip-0\"><rect width=\"78\" height=\"80\"></rect></clipPath><g clip-path=\"url(#arch-icon-text-clip-0)\">"
        ),
        "{svg}"
    );
    assert!(svg.contains("<tspan x=\"0\" y=\"36\">Supercalifragilistic</tspan>"), "{svg}");
    let svg = crate::render("architecture-beta\nservice a \"Short\"[A]\n", "arch").unwrap();
    assert!(!svg.contains("clipPath"), "{svg}");
}

/// Service captions wrap at zonks' 200 px unless `iconSize` is set, then
/// at Mermaid's `iconSize × 1.5` (jdi #317); group titles wrap at 300 px.
#[test]
fn captions_wrap_at_the_zonks_width_unless_icon_size_is_set() {
    let rows = |config: serde_json::Value, source: &str, class_of: &str| {
        let mut s = crate::EngineSession::new(crate::fonts::default());
        s.initialize(Some(&config));
        let svg = s.render_svg(source, "arch").unwrap();
        let xml = roxmltree::Document::parse(&svg).unwrap();
        let g = xml.descendants().find(|e| e.attribute("class") == Some(class_of)).unwrap();
        g.descendants().filter(|e| e.attribute("class") == Some("text-outer-tspan row")).count()
    };
    let caption = "architecture-beta\nservice a(server)[Thumbnail worker]\n";
    let services = "architecture-services";
    assert_eq!(rows(serde_json::json!({}), caption, services), 1);
    assert_eq!(rows(serde_json::json!({"architecture": {"iconSize": 80}}), caption, services), 2);
    let long = "architecture-beta\nservice a(server)[A caption longer than two hundred pixels]\n";
    assert_eq!(rows(serde_json::json!({}), long, services), 2);
    let group = "architecture-beta\ngroup g(cloud)[Platform engineering organisation]\nservice a(server)[A] in g\n";
    assert_eq!(rows(serde_json::json!({}), group, "architecture-groups"), 1);
}

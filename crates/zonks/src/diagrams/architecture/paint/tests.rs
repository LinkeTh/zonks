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
    let service = xml.descendants().find(|e| e.attribute("id") == Some("arch-service-a")).unwrap();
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
    let center = xml.descendants().find(|e| e.attribute("id") == Some("arch-service-center")).unwrap();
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
        let dom_id = format!("arch-{}", n.dom_id.as_deref().unwrap());
        assert!(xml.descendants().any(|e| e.attribute("id") == Some(&dom_id)));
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
            let path_id = format!("arch-{id}");
            let paths = xml.descendants().filter(|n| n.attribute("id") == Some(path_id.as_str()));
            assert_eq!(paths.count(), 1);
            let mut labels = xml.descendants().filter(|n| n.attribute("data-id") == Some(id));
            let label = labels.next().unwrap();
            assert!(labels.next().is_none());
            assert!(label.has_tag_name("g"));
            assert!(label.descendants().any(|n| n.is_text() && n.text() == Some(text)));
        }
    }
}

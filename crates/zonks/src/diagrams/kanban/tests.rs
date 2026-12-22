/// The `width` attributes of the section frames and the item boxes.
fn widths(source: &str) -> (Vec<f64>, Vec<f64>) {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    let width = |part: &str| -> f64 {
        let at = part.find(" width=\"").expect("a width") + 8;
        part[at..at + part[at..].find('"').unwrap()].parse().unwrap()
    };
    let sections = svg.split("<g class=\"cluster ").skip(1).map(width).collect();
    let items = svg.split("class=\"basic label-container").skip(1).map(width).collect();
    (sections, items)
}

const BOARD: &str = "kanban\n  todo[Todo]\n    a[Arial item with metadata]@{ ticket: MC-7, assigned: 'knsv' }\n  done[Done]\n    b[Short]\n";

#[test]
fn columns_grow_alike_with_their_widest_item() {
    let (sections, items) = widths(BOARD);
    // One width for every column, past Mermaid's 200 so the title does not
    // wrap, and the items follow it.
    assert!(sections[0] > 200.0 && sections[0] < 300.0, "{sections:?}");
    assert_eq!(sections[0], sections[1]);
    assert!(items.iter().all(|w| *w == sections[0] - 15.0), "{items:?}");
}

#[test]
fn short_content_keeps_mermaids_width() {
    let (sections, items) = widths("kanban\n  todo[Todo]\n    a[Tea]\n");
    assert_eq!((sections[0], items[0]), (200.0, 185.0));
}

#[test]
fn long_content_stops_at_the_cap() {
    let long = "word ".repeat(40);
    let (sections, _) = widths(&format!("kanban\n  todo[Todo]\n    a[{long}]\n"));
    assert_eq!(sections[0], 300.0);
}

#[test]
fn an_explicit_section_width_keeps_mermaids_meaning() {
    for (value, expected) in [("200", 200.0), ("0", 200.0), ("150", 150.0)] {
        let (sections, items) = widths(&format!("---\nconfig:\n  kanban:\n    sectionWidth: {value}\n---\n{BOARD}"));
        assert_eq!(sections, [expected, expected], "{value}");
        assert_eq!(items, [expected - 15.0, expected - 15.0], "{value}");
    }
}

/// A board without columns renders (Mermaid 13 draws it empty); the
/// accessible title and description are written; only the four priorities
/// with a colour draw a bar.
#[test]
fn empty_boards_accessibility_and_priority_bars() {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("kanban\n", "m").unwrap();
    assert!(svg.contains("viewBox="), "{svg}");
    let svg = s
        .render_svg(
            "kanban\n  accTitle: Board\n  accDescr: All work\n  todo[Todo]\n    a[A]@{ priority: 'Medium' }\n    b[B]@{ priority: 'Very High' }\n",
            "m",
        )
        .unwrap();
    assert!(svg.contains("<title id=\"m-title\">Board</title>"), "{svg}");
    assert!(svg.contains("<desc id=\"m-desc\">All work</desc>"), "{svg}");
    assert_eq!(svg.matches("<line").count(), 1, "{svg}");
    assert!(svg.contains("stroke=\"red\""));
}

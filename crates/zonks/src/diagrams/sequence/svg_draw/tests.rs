/// The widths of the block label tabs (`labelBox` polygons), in drawing
/// order.
fn tab_widths(source: &str) -> Vec<f64> {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    svg.split("<polygon points=\"")
        .skip(1)
        .filter(|p| p[..p.find('>').unwrap()].contains("class=\"labelBox\""))
        .map(|p| {
            let xs: Vec<f64> = p[..p.find('"').unwrap()]
                .split(' ')
                .map(|xy| xy.split(',').next().unwrap().parse().unwrap())
                .collect();
            xs[1] - xs[0]
        })
        .collect()
}

const BLOCKS: &str = "sequenceDiagram
  loop every minute
    A->>B: ping
  end
  critical connect
    A->>B: connect
  end
";

#[test]
fn an_unset_label_tab_grows_with_its_label() {
    let widths = tab_widths(BLOCKS);
    // "loop" fits Mermaid's 50 px; "critical" does not in Noto.
    assert_eq!(widths[0], 50.0, "{widths:?}");
    assert!(widths[1] > 50.0 && widths[1] < 75.0, "{widths:?}");
    assert_eq!(widths[1], widths[1].round(), "{widths:?}");
}

#[test]
fn a_label_tab_stops_at_the_cap() {
    let widths = tab_widths(&format!("---\nconfig:\n  fontSize: 40\n---\n{BLOCKS}"));
    assert_eq!(widths, [75.0, 75.0]);
}

#[test]
fn an_explicit_label_box_width_keeps_mermaids_meaning() {
    // `Math.max(labelBoxWidth ?? 0, 50)`, the default value written included.
    for (value, expected) in [("50", 50.0), ("30", 50.0), ("60", 60.0)] {
        let widths = tab_widths(&format!("---\nconfig:\n  sequence:\n    labelBoxWidth: {value}\n---\n{BLOCKS}"));
        assert_eq!(widths, [expected, expected], "{value}");
    }
}

#[test]
fn the_block_title_moves_with_the_tab() {
    // The title is centred in the room right of the tab: half the tab's
    // growth further right than at Mermaid's 50 px.
    let title_x = |source: &str| -> f64 {
        let mut s = crate::engine::EngineSession::new(crate::fonts::default());
        let svg = s.render_svg(source, "m").unwrap();
        let at = svg.find("class=\"loopText\"").unwrap();
        let text = &svg[svg[..at].rfind("<text").unwrap()..at];
        let x = text.find(" x=\"").unwrap() + 4;
        text[x..x + text[x..].find('"').unwrap()].parse().unwrap()
    };
    let source = "sequenceDiagram\n  critical connect\n    A->>B: connect\n  end\n";
    let fixed = format!("---\nconfig:\n  sequence:\n    labelBoxWidth: 50\n---\n{source}");
    let tab = tab_widths(source)[0];
    assert_eq!(title_x(source) - title_x(&fixed), (tab - 50.0) / 2.0);
}

/// The x of each column's dashed line and the number of drawn lines of
/// text (`tspan`s).
fn columns(source: &str) -> (Vec<f64>, usize) {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    let xs = svg
        .split("<line x1=\"")
        .skip(1)
        .filter(|l| l.contains("stroke-dasharray"))
        .map(|l| l[..l.find('"').unwrap()].parse().unwrap())
        .collect();
    (xs, svg.matches("<tspan").count())
}

#[test]
fn short_texts_keep_mermaids_columns() {
    let (xs, _) = columns("timeline\n  2020 : a\n  2021 : b\n");
    assert_eq!(xs[1] - xs[0], 200.0);
}

#[test]
fn columns_grow_alike_with_the_widest_text() {
    // Wider than 150 px in Noto: one line, and both columns widen alike.
    let (xs, tspans) = columns("timeline\n  2020 : Artworks arrive for inspection\n  2021 : b\n");
    assert_eq!(tspans, 4);
    assert!(xs[1] - xs[0] > 200.0 && xs[1] - xs[0] <= 275.0, "{xs:?}");
}

#[test]
fn long_texts_stop_at_the_cap() {
    let long = "word ".repeat(40);
    let (xs, _) = columns(&format!("timeline\n  2020 : {long}\n  2021 : b\n"));
    assert_eq!(xs[1] - xs[0], 225.0 + 50.0);
}

#[test]
fn timeline_width_is_not_read() {
    // Mermaid's renderer never reads `timeline.width`: setting it changes
    // nothing.
    let source = "timeline\n  2020 : Artworks arrive for inspection\n  2021 : b\n";
    assert_eq!(
        columns(source),
        columns(&format!("---\nconfig:\n  timeline:\n    width: 150\n---\n{source}"))
    );
}

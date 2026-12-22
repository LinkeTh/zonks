use super::*;

fn db_of(input: &str) -> Result<Db> {
    let ast = parse(input).map_err(|e| anyhow::anyhow!("{} at {:?}", e.message, e.offset))?;
    db(ast, None, &serde_json::json!({}))
}

#[test]
fn statements() {
    let d = db_of(
        "radar-beta: title T\naxis a[\"Alpha\"], b, max2\ncurve c{a: 1, b 2,\n max2: 3}, d[\"D\"]{\n4, 5.5, 6\n}\nticks 40, graticule polygon\nshowLegend false\n",
    )
    .unwrap();
    assert_eq!(d.common.title, "T");
    assert_eq!(d.axes[0].label, "Alpha");
    assert_eq!(d.axes[2].name, "max2");
    assert_eq!(d.curves[0].entries, [1.0, 2.0, 3.0]);
    assert_eq!(d.curves[1].label, "D");
    assert_eq!(d.curves[1].entries, [4.0, 5.5, 6.0]);
    assert_eq!(d.options.ticks, 32.0);
    assert_eq!(d.options.graticule, "polygon");
    assert!(!d.options.show_legend);
}

#[test]
fn bare_header() {
    for input in [
        "radar\naxis radar, b\n",
        "\n radar: title T\naxis radar, b\n",
        "radar%% c\naxis radar, b\n",
    ] {
        let ast = parse(input).unwrap_or_else(|e| panic!("{input:?}: {}", e.message));
        let d = db(ast, None, &serde_json::json!({})).unwrap();
        assert_eq!(d.axes[0].name, "radar", "{input:?}");
    }
}

#[test]
fn errors() {
    // Keywords split identifiers that start with them, as in Mermaid.
    for (input, offset) in [
        ("radar-beta\naxis circleX\n", 16),
        ("radar-beta\naxis a\ncurve c{1, 2\n", 31),
        ("radar-beta\nticks x\n", 17),
        ("radar-beta\naxis a-\n", 17),
        ("radarx\n", 0),
        ("radar-x\n", 0),
        ("radar-beta\nradar\n", 11),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
    let e = db_of("radar-beta\naxis a, b\ncurve c{a: 1}\n").unwrap_err();
    assert_eq!(e.to_string(), "Missing entry for axis b");
}

/// The SVG and the warning messages of a render.
fn render(source: &str) -> (String, Vec<String>) {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap_or_else(|e| panic!("{source}: {e:?}"));
    (svg, s.warnings().iter().map(|w| w.message.clone()).collect())
}

#[test]
fn a_scale_without_range_draws_the_curves_at_the_centre() {
    // Mermaid 13 (D356); 12.4.1 wrote NaN.
    for source in [
        "radar-beta\naxis a,b,c\ncurve x{0,0,0}\n",
        "radar-beta\naxis a,b,c\ncurve x{1,2,3}\nmin 3\n",
    ] {
        let (svg, warnings) = render(source);
        assert!(!svg.contains("NaN") && svg.contains("class=\"radarCurve-0\""), "{svg}");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].ends_with("every curve is drawn at the centre."), "{warnings:?}");
    }
    // A curve of the wrong length is not drawn, with a warning; nothing needs a scale.
    let (svg, warnings) = render("radar-beta\naxis a,b,c\ncurve x{2,2}\nmin 2\n");
    assert!(!svg.contains("radarCurve-0\""), "{svg}");
    assert_eq!(
        warnings,
        ["The curve `x` has 2 values for 3 axes: it is not drawn. Give it one value per axis."]
    );
    // `ticks` above 32 draws 32 rings, with a warning.
    let (svg, warnings) = render("radar-beta\naxis a,b,c\ncurve x{1,2,3}\nticks 40\n");
    assert_eq!(svg.matches("class=\"radarGraticule\"").count(), 32, "{svg}");
    assert_eq!(warnings, ["`ticks 40` is more than 32: the chart draws 32 rings."]);
}

#[test]
fn curve_colours_cycle_through_twelve_slots() {
    // Mermaid 13 (D353): the 13th curve takes slot 0; 12.4.1 had no rule for it.
    let curves: String = (0..13).map(|i| format!("curve c{i}{{1,2,3}}\n")).collect();
    let (svg, _) = render(&format!("radar-beta\naxis a,b,c\n{curves}"));
    assert_eq!(svg.matches("class=\"radarCurve-0\"").count(), 2, "{svg}");
    assert!(!svg.contains("radarCurve-12\""), "{svg}");
    assert!(svg.contains("class=\"radarLegendBox-0\"") && !svg.contains("radarLegendBox-12"), "{svg}");
}

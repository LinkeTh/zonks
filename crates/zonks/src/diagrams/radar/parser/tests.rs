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
fn errors() {
    // Keywords split identifiers that start with them, as in Mermaid.
    for (input, offset) in [
        ("radar-beta\naxis circleX\n", 16),
        ("radar-beta\naxis a\ncurve c{1, 2\n", 31),
        ("radar-beta\nticks x\n", 17),
        ("radar-beta\naxis a-\n", 17),
        ("radar\n", 0),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
    let e = db_of("radar-beta\naxis a, b\ncurve c{a: 1}\n").unwrap_err();
    assert_eq!(e.to_string(), "Missing entry for axis b");
}

#[test]
fn a_scale_without_range_fails() {
    for source in [
        "radar-beta\naxis a,b,c\ncurve x{0,0,0}\n",
        "radar-beta\naxis a,b,c\ncurve x{1,2,3}\nmin 3\n",
    ] {
        let mut s = crate::engine::EngineSession::new(crate::fonts::default());
        let e = s.render_svg(source, "m").unwrap_err();
        assert!(format!("{e:?}").contains("max equals its min"), "{e:?}");
    }
    // A curve of the wrong length is not drawn, so nothing needs a scale.
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    s.render_svg("radar-beta\naxis a,b,c\ncurve x{2,2}\nmin 2\n", "m").unwrap();
}

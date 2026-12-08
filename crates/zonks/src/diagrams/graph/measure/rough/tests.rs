use super::{Paint, circle};

/// rough.js 4.6.6's zero-roughness circle, as the vendored rough-rs drew it
/// (`d` to two decimals, its box).
#[test]
fn circles_follow_roughjs_at_roughness_zero() {
    let paint = Paint {
        fill: "#fff".into(),
        stroke: "#000".into(),
        width: 2.0,
        stroke_line_dash: vec![0.0, 0.0],
    };
    let (paths, b) = circle(5.0, &paint).unwrap();
    assert_eq!(paths.len(), 2);
    let d = &paths[1].attrs[0].1;
    assert!(
        d.starts_with("M2.5 0 C2.5 0.14, 2.49 0.29, 2.46 0.43 C2.44 0.58, 2.4 0.72, 2.35 0.86 C"),
        "{d}"
    );
    assert!(d.ends_with(" C2.49 -0.29, 2.49 -0.07, 2.5 0 C2.51 0.07, 2.51 -0.07, 2.5 0"), "{d}");
    assert_eq!(paths[0].attrs[0].1, *d);
    assert_eq!([b.x, b.y, b.w, b.h], [-2.5, -2.5, 5.0075, 5.0]);
    let names: Vec<&str> = paths[1].attrs.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["d", "stroke", "stroke-width", "fill", "stroke-dasharray"]);
    // `stroke: none` draws the fill path only.
    let unstroked = Paint {
        stroke: "none".into(),
        ..paint
    };
    assert_eq!(circle(2.0, &unstroked).unwrap().0.len(), 1);
}

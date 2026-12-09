use super::*;

/// Checks the layout boxes against Chromium's MathML layout (`capture`,
/// captured once): the same boxes in the same order, horizontally within
/// `TOLERANCE` px (native advances). Vertically the native layout uses
/// outline bounds where Chromium used hinted ink and font line metrics, so
/// only the extents' sanity is checked.
fn check_capture(capture: &str) {
    const TOLERANCE: f64 = 1.0;
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let capture: serde_json::Value = serde_json::from_str(capture).unwrap();
    for case in capture["cases"].as_array().unwrap() {
        let expected = &case["measurement"];
        let actual = measure(case["tex"].as_str().unwrap(), &fonts)
            .with_context(|| format!("{}", case["name"]))
            .unwrap();
        fn check(node: &Box, x: f64, y: f64, expected: &mut std::slice::Iter<'_, serde_json::Value>, tolerance: f64) {
            let e = expected.next().unwrap();
            assert_eq!(node.tag, e["tag"]);
            let wanted = ["x", "width"].map(|k| e[k].as_f64().unwrap());
            assert!(
                (x - wanted[0]).abs() <= tolerance && (node.width - wanted[1]).abs() <= tolerance && y.is_finite() && node.height() >= 0.0,
                "{} {}: {:?} vs {wanted:?}",
                node.tag,
                e["text"],
                (x, y, node.width, node.height())
            );
            for (cx, cy, child) in &node.children {
                check(child, x + cx, y + cy, expected, tolerance);
            }
        }
        let mut nodes = expected["nodes"].as_array().unwrap().iter();
        check(&actual, 0.0, 0.0, &mut nodes, TOLERANCE);
        assert!(nodes.next().is_none());
    }
    assert!(measure(r"\root 3 \of{x}", &fonts).is_err());
}

#[test]
fn independent_mathml_rows_and_fractions() {
    check_capture(include_str!("../../../fixtures/mathml-metrics.json"));
}
#[test]
fn independent_extended_mathml_geometry() {
    check_capture(include_str!("../../../fixtures/mathml-extended.json"));
}

#[test]
fn independent_deep_mathml_geometry() {
    check_capture(include_str!("../../../fixtures/mathml-depth.json"));
}

#[test]
fn short_table_rows_keep_the_table_width() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // `\\\\` is two row breaks: an empty one-cell row between the two.
    let full = measure(r"\begin{cases}a&b\\c&d\end{cases}", &fonts).unwrap();
    let ragged = measure(r"\begin{cases}a&b\\\\c&d\end{cases}", &fonts).unwrap();
    assert!((ragged.width - full.width).abs() < 1e-9, "{} vs {}", ragged.width, full.width);
    assert!(ragged.height() > full.height());
}

#[test]
fn tilde_accents_sit_above_their_base_like_hats() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // The accent keeps its natural size, as `\hat` does.
    let tilde = measure(r"\tilde{x}", &fonts).unwrap();
    let hat = measure(r"\hat{x}", &fonts).unwrap();
    let x = measure("x", &fonts).unwrap();
    assert!(tilde.height() > x.height() && (tilde.width - hat.width).abs() < 2.0, "{tilde:?}");
}

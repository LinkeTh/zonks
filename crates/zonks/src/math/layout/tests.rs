use super::*;

/// Capture cases zonks lays out differently on purpose or by a known bug:
/// each must still differ from the capture (fixed: remove it here).
const KNOWN_DEVIATIONS: &[(&str, &str)] = &[
    // jdi #312: Noto Serif has no `√`; Chromium gives the radical no room
    // (it takes the glyph from the first font only), zonks draws it from a
    // fallback face.
    ("radical", "jdi #312"),
    ("scaled-fraction", "jdi #312"),
];

/// Checks the layout boxes against Chromium's MathML layout (`capture`,
/// `tools/chromium-captures`): the same boxes in the same order,
/// horizontally within `TOLERANCE` px (native advances). Vertically the
/// native layout uses outline bounds where Chromium used rasterized ink
/// and font line metrics, so only the extents' sanity is checked.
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
        /// The first box outside the tolerance, if any.
        fn check(node: &Box, x: f64, y: f64, expected: &mut std::slice::Iter<'_, serde_json::Value>, tolerance: f64) -> Option<String> {
            let e = expected.next().unwrap();
            assert_eq!(node.tag, e["tag"]);
            let wanted = ["x", "width"].map(|k| e[k].as_f64().unwrap());
            assert!(y.is_finite() && node.height() >= 0.0, "{} {}: {y} {}", node.tag, e["text"], node.height());
            let mut first = ((x - wanted[0]).abs() > tolerance || (node.width - wanted[1]).abs() > tolerance)
                .then(|| format!("{} {}: {:?} vs {wanted:?}", node.tag, e["text"], (x, y, node.width, node.height())));
            for (cx, cy, child) in &node.children {
                let inner = check(child, x + cx, y + cy, expected, tolerance);
                first = first.or(inner);
            }
            first
        }
        let mut nodes = expected["nodes"].as_array().unwrap().iter();
        let deviation = check(&actual, 0.0, 0.0, &mut nodes, TOLERANCE);
        assert!(nodes.next().is_none());
        let name = case["name"].as_str().unwrap();
        match KNOWN_DEVIATIONS.iter().find(|(known, _)| *known == name) {
            Some((_, why)) => assert!(
                deviation.is_some(),
                "{name} now matches Chromium: remove it from KNOWN_DEVIATIONS ({why})"
            ),
            None => assert!(deviation.is_none(), "{name}: {}", deviation.unwrap_or_default()),
        }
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

#[test]
fn inline_axis_arrows_keep_their_glyph_in_a_row() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    assert!(INLINE_AXIS.is_sorted());
    let to = measure(r"\to", &fonts).unwrap();
    let gets = measure(r"\gets", &fonts).unwrap();
    assert!(to.width > 0.0 && (gets.width - to.width).abs() < 1.0, "{gets:?}");
    measure(r"a\mapsto b\implies c\impliedby d\leftrightarrow e\iff f", &fonts).unwrap();
}

#[test]
fn block_axis_fences_keep_their_natural_size() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // Stretchy (`\left`) and plain fences are the same glyph at the same size.
    let stretchy = measure(r"\left\langle x \right\rangle", &fonts).unwrap();
    let plain = measure(r"\langle x \rangle", &fonts).unwrap();
    assert!((stretchy.width - plain.width).abs() < 1e-9 && (stretchy.height() - plain.height()).abs() < 1e-9);
    measure(
        r"\left\lVert\frac{a}{b}\right\| \left\lfloor y \right\rceil \left/ z \right\backslash",
        &fonts,
    )
    .unwrap();
    measure(
        r"\left\uparrow a \right\Downarrow \left\updownarrow b \right\Updownarrow \left\lgroup c \right\rmoustache",
        &fonts,
    )
    .unwrap();
}

#[test]
fn bars_and_braces_are_drawn_across_their_base() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    for tex in [r"\overline{abcdef}", r"\underline{abcdef}"] {
        let bar = draw(tex, &fonts, 14.0).unwrap();
        let rule = bar.marks.iter().find_map(|m| match m {
            Mark::Rule { x, width, height, .. } => Some((*x, *width, *height)),
            Mark::Glyphs { .. } => None,
        });
        assert!(
            rule.is_some_and(|(x, w, h)| x.abs() < 1e-9 && (w - bar.width).abs() < 1e-9 && h > 0.0 && h < 2.0),
            "{tex}: {bar:?}"
        );
    }
    let brace = draw(r"\underbrace{abcdef}_{c}", &fonts, 14.0).unwrap();
    assert!(
        brace
            .marks
            .iter()
            .any(|m| matches!(m, Mark::Glyphs { text, scale, .. } if text == "⏟" && scale.0 > 2.0)),
        "{brace:?}"
    );
}
#[test]
fn extensible_arrows_pad_their_label_and_stretch_over_wide_bases() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // KaTeX's `<mpadded width="+0.6em" lspace="0.3em">`: a CSS width of 0.6em at the script size (Chromium: 5.95 px).
    let arrow = measure(r"\xrightarrow{abc}", &fonts).unwrap();
    let mover = &arrow.children[0].2.children[0].2.children[0].2;
    let (x, _, label) = &mover.children[1];
    assert_eq!(label.tag, "mpadded");
    assert!((label.width - 0.6 * 14.0 * 0.71).abs() < 1e-9 && (x - 2.89).abs() < 0.1, "{x} {label:?}");
    assert!((label.children[0].0 - 0.3 * 14.0 * 0.71).abs() < 1e-9);
    // An over-arrow is drawn scaled across its base, from the left edge.
    let over = draw(r"\overrightarrow{abcdef}", &fonts, 14.0).unwrap();
    let stretched = over.marks.iter().find_map(|m| match m {
        Mark::Glyphs { text, x, scale, .. } if text == "→" => Some((*x, scale.0)),
        _ => None,
    });
    assert!(stretched.is_some_and(|(x, s)| x.abs() < 1e-9 && s > 2.0), "{over:?}");
}

#[test]
fn sanitized_operator_wrappers_leave_an_empty_operator() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // `\overset` wraps its `<mover>` in an `<mo>`; Mermaid's DOMPurify drops it (HTML-parsed there), leaving an
    // empty operator with the default spacing (Chromium: 25.08 vs 17.33 px).
    let over = measure(r"a \overset{f}{\longrightarrow} b", &fonts).unwrap();
    let plain = measure("a b", &fonts).unwrap();
    assert!((over.width - plain.width - 2.0 * 5.0 * 14.0 / 18.0).abs() < 1e-9, "{over:?}");
}

#[test]
fn sanitized_ordinary_wrappers_leave_an_empty_box() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // Over an ordinary base `\overset`/`\underset` wrap their `<mover>`/`<munder>` in an `<mi>`; with it dropped the
    // empty identifier takes no room and no spacing.
    let alone = measure(r"\overset{a}{b}", &fonts).unwrap();
    assert_eq!((alone.width, alone.height()), (0.0, 0.0), "{alone:?}");
    let between = measure(r"x \underset{a}{b} y", &fonts).unwrap();
    let plain = measure("x y", &fonts).unwrap();
    assert!((between.width - plain.width).abs() < 1e-9, "{between:?}");
    assert!((between.height() - plain.height()).abs() < 1e-9, "{between:?}");
}

#[test]
fn a_solidus_operator_is_spaced_four_eighteenths_on_each_side() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let w = |tex: &str| measure(tex, &fonts).unwrap().width;
    // `\left/` is an `<mo>` (KaTeX writes `a/b`'s solidus as an unspaced
    // `<mi>`): 4/18 em (14 px) on each side, as Chromium spaces it, where a
    // `(` fence takes none.
    let spacing = (w(r"\left/ x \right.") - w(r"\text{/}")) - (w(r"\left( x \right.") - w(r"\text{(}"));
    assert!((spacing - 8.0 / 18.0 * 14.0).abs() < 1e-6, "{spacing}");
    // `a/b` keeps the identifier's width.
    assert!((w("a/b") - w("ab") - w(r"\text{/}")).abs() < 1e-6);
}

#[test]
fn scripts_shrink_below_one_pixel_and_deep_trees_lay_out() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // 42 nested scripts end at 14 * 0.71^42 px, far below 1 px, as in
    // Chromium; their widths form a geometric series (`x` is 7.9 px wide).
    let scripts = measure(&format!("{}y{}", "x^{".repeat(42), "}".repeat(42)), &fonts).unwrap();
    let two = measure("x^{x^{y}}", &fonts).unwrap();
    assert!(scripts.width > two.width && scripts.width < 7.9 / (1.0 - 0.71) + 7.0, "{}", scripts.width);
    // The deepest trees the parser accepts: 63 nested matrices (257 levels)
    // and 126 combining accents.
    let matrices = format!("{}x{}", r"\begin{matrix}".repeat(63), r"\end{matrix}".repeat(63));
    measure(&matrices, &fonts).unwrap();
    measure(&format!("a{}", "\u{301}".repeat(126)), &fonts).unwrap();
}

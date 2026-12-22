use super::*;

/// Capture cases zonks lays out differently on purpose or by a known bug:
/// each must still differ from the capture (fixed: remove it here).
const KNOWN_DEVIATIONS: &[(&str, &str)] = &[
    // jdi #312: Noto Serif has no `√`; Chromium gives the radical no room
    // (it takes the glyph from the first font only), zonks draws it from a
    // fallback face.
    ("radical", "jdi #312"),
    ("scaled-fraction", "jdi #312"),
    // jdi #460: a signed `mpadded` size is an increment over the content (Chromium: an absolute 6pt box).
    ("colorbox", "jdi #460"),
    ("fcolorbox", "jdi #460"),
    // jdi #557: MathML 3 pseudo-units (Chromium ignores them: no overlap).
    ("llap", "jdi #557"),
    ("clap", "jdi #557"),
    ("mathllap", "jdi #557"),
    ("mathclap", "jdi #557"),
    // jdi #460 (the arrow labels' `width="+0.6em"`) and #557 (a left label's `lspace="-1width"`).
    ("cd-row", "jdi #460"),
    ("cd-square", "jdi #460, #557"),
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

/// Boxes, laps, phantoms, commutative diagrams and `scriptlevel` (jdi #556, #557, #580, #581).
#[test]
fn independent_padded_mathml_geometry() {
    check_capture(include_str!("../../../fixtures/mathml-padded.json"));
}

/// Operator forms beside space-like siblings (jdi #583): Chromium (Mermaid's
/// reference) counts `mtext` and `mspace` when it takes an operator's form
/// from its position, so `\ -x` spaces the minus as infix, unlike MathML
/// Core's rule that skips them.
#[test]
fn independent_operator_form_mathml_geometry() {
    check_capture(include_str!("../../../fixtures/mathml-forms.json"));
}

/// `\raisebox` in `ex` (the primary face's x-height at the box's size), CSS and TeX-only units (jdi #585): the
/// content's offset in its `mpadded` against Chromium's (the capture's vertical positions, to its 1/64 px).
#[test]
fn independent_unit_mathml_geometry() {
    let capture = include_str!("../../../fixtures/mathml-units.json");
    check_capture(capture);
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let capture: serde_json::Value = serde_json::from_str(capture).unwrap();
    for case in capture["cases"].as_array().unwrap() {
        let (name, tex) = (case["name"].as_str().unwrap(), case["tex"].as_str().unwrap());
        let nodes = case["measurement"]["nodes"].as_array().unwrap();
        let y = |tag: &str| nodes.iter().find(|n| n["tag"] == tag).unwrap()["y"].as_f64().unwrap();
        let expected = y("mtext") - y("mpadded");
        let formula = measure(tex, &fonts).unwrap();
        let (px, py, padded) = find(&formula, "mpadded", 0.0, 0.0).unwrap();
        let (_, ty, _) = find(padded, "mtext", px, py).unwrap();
        assert!((ty - py - expected).abs() < 0.05, "{name}: {} vs {expected}", ty - py);
    }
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
    // KaTeX's `<mpadded width="+0.6em" lspace="0.3em">`: 0.6em at the script size more than the label (deliberate
    // deviation, jdi #460: Chromium reads it as a CSS width of 0.6em, 5.95 px), the label 0.3em in.
    let arrow = measure(r"\xrightarrow{abc}", &fonts).unwrap();
    let mover = &arrow.children[0].2.children[0].2.children[0].2;
    let (x, _, label) = &mover.children[1];
    assert_eq!(label.tag, "mpadded");
    let text = &label.children[0].2;
    assert!(
        x.abs() < 1e-9 && (label.width - text.width - 0.6 * 14.0 * 0.71).abs() < 1e-9,
        "{x} {label:?}"
    );
    assert!((label.children[0].0 - 0.3 * 14.0 * 0.71).abs() < 1e-9);
    // An over-arrow is drawn scaled across its base (`stretched_accents_span_their_base_with_their_ink`).
    let over = draw(r"\overrightarrow{abcdef}", &fonts, 14.0).unwrap();
    assert!(
        over.marks
            .iter()
            .any(|m| matches!(m, Mark::Glyphs { text, scale, .. } if text == "→" && scale.0 > 2.0))
    );
}

#[test]
fn stretched_accents_span_their_base_with_their_ink() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // Arrows (Noto Sans Math) and hat/tilde (Noto Serif) have side bearings: scaled by their advance, their ink fell
    // 4.5-9.8 % of the width short on each side (jdi #11). Their ink now runs from edge to edge of the base; the box
    // keeps the base's size.
    for (tex, accent) in [
        (r"\overrightarrow{abcdefghij}", "→"),
        (r"\overleftarrow{abcdefghij}", "←"),
        (r"\overleftrightarrow{abcdefghij}", "↔"),
        (r"\underrightarrow{abcdefghij}", "→"),
        (r"\widehat{abcdefghij}", "^"),
        (r"\widetilde{abcdefghij}", "~"),
    ] {
        let base = draw("abcdefghij", &fonts, 14.0).unwrap();
        let drawing = draw(tex, &fonts, 14.0).unwrap();
        assert!((drawing.width - base.width).abs() < 1e-9, "{tex}: {drawing:?}");
        let (x, scale, size) = drawing
            .marks
            .iter()
            .find_map(|m| match m {
                Mark::Glyphs { text, x, scale, size, .. } if text == accent => Some((*x, scale.0, *size)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{tex}: {drawing:?}"));
        let token = fonts.operator(accent, size).unwrap();
        let (left, right) = fonts.ink_x(&token, size).unwrap().unwrap();
        assert!(left > 0.0 && right < token.width, "{tex}: {left} {right} {}", token.width);
        let ink = (x + left * scale, x + right * scale);
        assert!(
            ink.0.abs() < 1e-9 && (ink.1 - drawing.width).abs() < 1e-9,
            "{tex}: {ink:?} of {}",
            drawing.width
        );
    }
    // A rule has no bearings: `\overline` still spans its base with its box.
    let line = draw(r"\overline{abcdefghij}", &fonts, 14.0).unwrap();
    assert!(
        line.marks
            .iter()
            .any(|m| matches!(m, Mark::Rule { x, width, .. } if x.abs() < 1e-9 && (width - line.width).abs() < 1e-9))
    );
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

#[test]
fn italic_identifiers_are_measured_with_the_ink_they_are_drawn_with() {
    // The bundled serif faces: Noto Serif Italic's f has a descender (yMin -240, 3.84 px at 16 px) that the upright f
    // the box was measured with lacks (jdi #12).
    let files = [
        &include_bytes!("../../../assets/fonts/core/NotoSerif-Regular.ttf")[..],
        include_bytes!("../../../assets/fonts/core/NotoSerif-Italic.ttf"),
    ]
    .map(crate::text::fonts::FontFile::Static);
    let faces = crate::text::fonts::FaceSet::new(&files).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let f = fonts.token("mi", "f", false, 16.0).unwrap();
    let (upright_ascent, upright_descent) = fonts.ink("f", 16.0).unwrap();
    assert!(f.runs.iter().all(|run| fonts.style(run.face).unwrap().2), "{f:?}");
    assert!(
        (f.descent - 3.84).abs() < 1e-9 && upright_descent == 0.0 && f.ascent >= upright_ascent,
        "{f:?}"
    );
    // The baseline of the f and the rules of a drawing.
    let parts = |tex: &str| {
        let drawing = draw(tex, &fonts, 16.0).unwrap();
        let baseline = drawing.marks.iter().find_map(|m| match m {
            Mark::Glyphs { text, y, .. } if text == "f" => Some(*y),
            _ => None,
        });
        let rule = drawing.marks.iter().find_map(|m| match m {
            Mark::Rule { y, .. } => Some(*y),
            Mark::Glyphs { .. } => None,
        });
        (drawing, baseline.unwrap(), rule)
    };
    // `$$f$$`: the label holds the descender (12.32 px high before).
    let (alone, baseline, _) = parts("f");
    assert!(
        (alone.height - (f.ascent + f.descent)).abs() < 1e-9 && baseline + f.descent <= alone.height + 1e-9,
        "{alone:?}"
    );
    // `\frac{f}{y}`: the descender ends above the bar (it reached 1.44 px below the bar's bottom).
    let (_, baseline, bar) = parts(r"\frac{f}{y}");
    assert!(baseline + f.descent < bar.unwrap(), "{baseline} {bar:?}");
    // `\frac{y}{f}`: the descender ends inside the box (3.25 px below it before).
    let (below, baseline, _) = parts(r"\frac{y}{f}");
    assert!(baseline + f.descent <= below.height + 1e-9, "{baseline} {below:?}");
    // `\underline{f}`: the rule starts where the descender ends, as under a y (it struck through it).
    let (_, baseline, rule) = parts(r"\underline{f}");
    assert!(baseline + f.descent <= rule.unwrap() + 1e-9, "{baseline} {rule:?}");
}

/// The row holding the first extensible arrow of `node` (at `x`): its x and the row.
fn arrow_row(node: &Box, x: f64) -> Option<(f64, &Box)> {
    if node
        .children
        .iter()
        .any(|(_, _, c)| c.tag.starts_with("mover") || c.tag.starts_with("munder"))
    {
        return Some((x, node));
    }
    node.children.iter().find_map(|(cx, _, c)| arrow_row(c, x + cx))
}

#[test]
fn extensible_arrows_stretch_under_their_labels() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // jdi #460 (deliberate deviation): KaTeX pads an arrow's labels with `width="+0.6em"`, which Chromium reads as
    // an absolute width, so a wide label overflowed its arrow and the next symbol. Read as an increment, the arrow's
    // ink spans the label and the next symbol starts after it.
    for tex in [
        r"X \xrightarrow{\text{hydrolysis at 80 degrees}} Y",
        r"X \xleftarrow{\text{hydrolysis at 80 degrees}} Y",
        r"X \xrightarrow[\text{a long label below}]{above} Y",
        r"X \xrightarrow[below]{\text{a long label above}} Y",
    ] {
        let formula = measure(tex, &fonts).unwrap();
        let (row_x, row) = arrow_row(&formula, 0.0).unwrap_or_else(|| panic!("{tex}"));
        let i = row
            .children
            .iter()
            .position(|(_, _, c)| c.tag.starts_with("mover") || c.tag.starts_with("munder"))
            .unwrap();
        let (arrow_x, _, arrow) = &row.children[i];
        let (ink_left, ink_right) = arrow.operator.as_ref().and_then(|op| op.ink).unwrap_or_else(|| panic!("{tex}"));
        let next_x = row_x + row.children[i + 1].0;
        for (label_x, _, label) in &arrow.children[1..] {
            assert_eq!(label.tag, "mpadded");
            let (text_x, _, text) = &label.children[0];
            let left = row_x + arrow_x + label_x + text_x;
            let right = left + text.width;
            assert!(
                row_x + arrow_x + ink_left <= left && right <= row_x + arrow_x + ink_right,
                "{tex}: ink {ink_left}..{ink_right} vs label {left}..{right}"
            );
            assert!(next_x >= right, "{tex}: next symbol at {next_x}, label ends at {right}");
        }
    }
    // An empty or short label keeps the arrow's own width as its minimum.
    for tex in [r"\xrightarrow{}", r"\xleftarrow{}", r"\xrightarrow{a}"] {
        let formula = measure(tex, &fonts).unwrap();
        let (_, row) = arrow_row(&formula, 0.0).unwrap();
        let arrow = &row.children[0].2;
        let (glyph, label) = (&arrow.children[0].2, &arrow.children[1].2);
        assert!((arrow.width - glyph.width.max(label.width)).abs() < 1e-9, "{tex}: {arrow:?}");
        assert!(glyph.width > 11.0 && glyph.width < 12.0, "{tex}: {glyph:?}");
    }
}

/// The first box tagged `tag` in `node` (depth first) with its position from `node`'s top left.
fn find<'a>(node: &'a Box, tag: &str, x: f64, y: f64) -> Option<(f64, f64, &'a Box)> {
    if node.tag == tag {
        return Some((x, y, node));
    }
    node.children.iter().find_map(|(cx, cy, c)| find(c, tag, x + cx, y + cy))
}

#[test]
fn absolute_length_units_are_css_pixels() {
    // jdi #556: CSS absolute units, 96 px to the inch.
    for (value, px) in [
        ("3pt", 4.0),
        ("1pc", 16.0),
        ("1in", 96.0),
        ("2.54cm", 96.0),
        ("25.4mm", 96.0),
        ("101.6Q", 96.0),
        ("-1.5PT", -2.0),
        ("0.5em", 7.0),
    ] {
        let got = length(value, 14.0, 7.0).unwrap().unwrap();
        assert!((got - px).abs() < 1e-9, "{value}: {got}");
    }
    assert!(length("1width", 14.0, 7.0).is_err());
    // jdi #585: `ex` is the x-height given; `\raisebox`'s TeX-only units are invalid CSS, ignored as in Chromium;
    // CSS units KaTeX never writes still fail.
    assert_eq!(length("-0.5EX", 14.0, 7.5).unwrap(), Some(-3.75));
    for unit in ["mu", "bp", "dd", "cc", "nd", "nc", "sp"] {
        assert_eq!(length(&format!("3{unit}"), 14.0, 7.0).unwrap(), None, "{unit}");
    }
    for unit in ["ch", "rem", "vw"] {
        assert!(length(&format!("1{unit}"), 14.0, 7.0).is_err(), "{unit}");
    }
}

#[test]
fn colour_boxes_pad_and_fill_their_content() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let x = find(&measure(r"\text{x}", &fonts).unwrap(), "mtext", 0.0, 0.0).unwrap().2.width;
    // KaTeX's `<mpadded width="+6pt" height="+6pt" lspace="3pt" voffset="3pt" mathbackground="red">`: 6pt (8 px) more
    // than the content (jdi #460; Chromium draws a fixed 8 px box), the content 3pt in, the box filled.
    let formula = measure(r"\colorbox{red}{x}", &fonts).unwrap();
    let (_, _, padded) = find(&formula, "mpadded", 0.0, 0.0).unwrap();
    assert!((padded.width - x - 8.0).abs() < 1e-9, "{padded:?}");
    let (tx, ty, text) = find(padded, "mtext", 0.0, 0.0).unwrap();
    assert!(
        (tx - 4.0).abs() < 1e-9 && (padded.ascent - (ty + text.ascent) - 4.0).abs() < 1e-9,
        "{padded:?}"
    );
    assert!(
        matches!(&padded.marks[..], [Mark::Rule { x, y, width, height, color: Some(c) }]
            if *x == 0.0 && *y == 0.0 && *width == padded.width && *height == padded.height() && c == "red"),
        "{:?}",
        padded.marks
    );
    // `\fcolorbox` adds `style="border: 0.04em solid blue"`: 0.56 px, snapped to 1 px as Chromium does, around the
    // filled box (Chromium: 10 px wide, the content 5 px in).
    let framed = measure(r"\fcolorbox{blue}{red}{x}", &fonts).unwrap();
    let (_, _, padded) = find(&framed, "mpadded", 0.0, 0.0).unwrap();
    assert!((padded.width - x - 10.0).abs() < 1e-9, "{padded:?}");
    assert!((find(padded, "mtext", 0.0, 0.0).unwrap().0 - 5.0).abs() < 1e-9);
    let rules: Vec<_> = padded
        .marks
        .iter()
        .filter_map(|m| match m {
            Mark::Rule { width, height, color, .. } => Some((*width, *height, color.as_deref())),
            Mark::Glyphs { .. } => None,
        })
        .collect();
    assert_eq!(rules.len(), 5, "{rules:?}");
    assert_eq!(rules[0], (padded.width, padded.height(), Some("red")));
    assert!(
        rules[1..].iter().all(|(w, h, c)| (*w == 1.0 || *h == 1.0) && *c == Some("blue")),
        "{rules:?}"
    );
}

#[test]
fn raised_boxes_move_their_content_up() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // `<mpadded voffset="2pt">`: the content 2pt (2.67 px) up, the box keeps its size (Chromium: the same).
    let plain = measure(r"\text{x}", &fonts).unwrap();
    let raised = measure(r"\raisebox{2pt}{x}", &fonts).unwrap();
    let (_, _, padded) = find(&raised, "mpadded", 0.0, 0.0).unwrap();
    let (_, y, text) = find(padded, "mtext", 0.0, 0.0).unwrap();
    assert!((padded.ascent - (y + text.ascent) - 8.0 / 3.0).abs() < 1e-9, "{padded:?}");
    assert!((raised.width - plain.width).abs() < 1e-9);
    for tex in [r"a\raisebox{-1in}{b}", r"a\raisebox{0.5cm}{b}", r"\colorbox{#f80}{\text{abc}}"] {
        measure(tex, &fonts).unwrap_or_else(|e| panic!("{tex}: {e}"));
    }
}

/// The display-mode layout of a MathML `<math>` element's markup at 14 px.
fn measure_mathml(markup: &str, fonts: &MathFonts<'_>) -> Result<Box> {
    let html = Tree::parse_fragment_scripting(markup, "body");
    let root = html
        .node(html.fragment_root())
        .descendants()
        .filter_map(|n| n.element())
        .find(|e| e.name() == "math")
        .context("native MathML root")?;
    let style = Style {
        size: 14.0,
        display: true,
        level: 0,
    };
    layout(root, style, Form::Infix, fonts, 0)
}

#[test]
fn laps_overlap_by_the_pseudo_unit_width_of_their_content() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // jdi #557 (deliberate deviation, MathML 3): `lspace="-1width"` moves the content left by its own width,
    // `-0.5width` by half; the zero-width box takes no room. Chromium ignores the pseudo-unit (b right of a).
    for (tex, tag, shift) in [
        (r"a\llap{b}c", "mtext", -1.0),
        (r"a\mathllap{b}c", "mi", -1.0),
        (r"a\rlap{b}c", "mtext", 0.0),
        (r"a\mathrlap{b}c", "mi", 0.0),
        (r"a\clap{b}c", "mtext", -0.5),
        (r"a\mathclap{b}c", "mi", -0.5),
    ] {
        let formula = measure(tex, &fonts).unwrap();
        let (px, _, padded) = find(&formula, "mpadded", 0.0, 0.0).unwrap_or_else(|| panic!("{tex}"));
        let (bx, _, b) = find(padded, tag, px, 0.0).unwrap();
        let row = &formula.children[0].2.children[0].2;
        let (a, c) = (&row.children[0], &row.children[2]);
        assert!(padded.width == 0.0 && (px - a.2.width).abs() < 1e-9, "{tex}: {px} {padded:?}");
        assert!((bx - (px + shift * b.width)).abs() < 1e-9, "{tex}: b at {bx}");
        assert!((c.0 - a.2.width).abs() < 1e-9, "{tex}: c at {}", c.0);
    }
    // The other pseudo-units, signed and unsigned; a negative CSS `lspace` still clamps to 0 (Chromium).
    let markup = |attrs: &str| format!("<math><mpadded {attrs}><mi>x</mi></mpadded></math>");
    let x = measure_mathml(&markup(""), &fonts).unwrap();
    let doubled = measure_mathml(&markup(r#"width="2width" height="+1height" depth="0.5depth""#), &fonts).unwrap();
    assert!((doubled.width - 2.0 * x.width).abs() < 1e-9);
    assert!((doubled.ascent - 2.0 * x.ascent).abs() < 1e-9 && (doubled.descent - 0.5 * x.descent).abs() < 1e-9);
    let raised = measure_mathml(&markup(r#"voffset="1depth" lspace="-3px""#), &fonts).unwrap();
    let (cx, cy, _) = find(&raised, "mi", 0.0, 0.0).unwrap();
    assert!(cx == 0.0 && (cy + x.descent).abs() < 1e-9, "{cx} {cy}");
    // A lap at the start overlaps out of the formula's box; it still lays out (`draw` widens to it).
    measure(r"\llap{b}a", &fonts).unwrap();
}

/// The leftmost x of the glyphs and rules of `drawing`.
fn leftmost(drawing: &Drawing) -> f64 {
    drawing
        .marks
        .iter()
        .map(|m| match m {
            Mark::Glyphs { x, .. } | Mark::Rule { x, .. } => *x,
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn a_left_overhang_widens_the_drawing() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // jdi #584: a leading `\llap` (all of `b` left of the box) or `\clap` (half of it) widens the drawing by the
    // overhang and moves its origin there, so the label holds the ink.
    let b = find(&measure(r"\text{b}", &fonts).unwrap(), "mtext", 0.0, 0.0).unwrap().2.width;
    for (tex, overhang) in [(r"\llap{b}a", b), (r"\clap{b}a", b / 2.0), (r"\mathllap{\text{b}}a", b)] {
        let formula = measure(tex, &fonts).unwrap();
        let drawing = draw(tex, &fonts, 14.0).unwrap();
        assert!(
            (drawing.width - formula.width - overhang).abs() < 1e-9,
            "{tex}: {} vs {}",
            drawing.width,
            formula.width
        );
        assert!(leftmost(&drawing).abs() < 1e-9, "{tex}: {}", leftmost(&drawing));
    }
    // A `CD` left label (`@VgVV`, `lspace="-1width"`) reaching past the first column: 0.76 px.
    let cd = r"\begin{CD} A @>f>> B \\ @VgVV @AAhA \\ C @>>> D \end{CD}";
    let drawing = draw(cd, &fonts, 14.0).unwrap();
    let overhang = drawing.width - measure(cd, &fonts).unwrap().width;
    assert!((overhang - 0.76).abs() < 0.01 && leftmost(&drawing) >= -1e-9, "{overhang}");
    // Without a left overhang the drawing is the formula's box and marks, unmoved; content past the right edge
    // (`\rlap`) overflows, as in Chromium.
    for tex in [
        r"a\rlap{b}",
        r"a\llap{a}",
        r"\frac{a}{b}",
        r"\xrightarrow{abc}",
        r"\overrightarrow{AB}",
        r"\sqrt{x}",
    ] {
        let formula = measure(tex, &fonts).unwrap();
        let drawing = draw(tex, &fonts, 14.0).unwrap();
        assert_eq!(drawing.width, formula.width, "{tex}");
    }
}

/// Every mark of the subtree of `node`.
fn draw_marks(node: &Box) -> Vec<&Mark> {
    node.marks
        .iter()
        .chain(node.children.iter().flat_map(|(_, _, c)| draw_marks(c)))
        .collect()
}

#[test]
fn phantoms_keep_their_box_and_draw_nothing() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let glyphs = |tex: &str| {
        let drawing = draw(tex, &fonts, 14.0).unwrap();
        let texts: Vec<String> = drawing
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Glyphs { text, .. } => Some(text.clone()),
                Mark::Rule { .. } => None,
            })
            .collect();
        (drawing.width, texts)
    };
    let (x, y) = (measure("x", &fonts).unwrap(), measure("y", &fonts).unwrap());
    // jdi #580, Chromium: `\phantom{x}y` 16.81 px wide (x and y), `\hphantom{x}y` too, with the phantom 0 high;
    // `\vphantom{x}y` 8.41 (y alone).
    for (tex, width, visible) in [
        (r"\phantom{x}y", x.width + y.width, "y"),
        (r"\hphantom{x}y", x.width + y.width, "y"),
        (r"\vphantom{x}y", y.width, "y"),
        (r"\phantom{\frac{a}{b}}c", measure(r"\frac{a}{b}c", &fonts).unwrap().width, "c"),
    ] {
        let (w, texts) = glyphs(tex);
        assert!((w - width).abs() < 1e-9, "{tex}: {w} vs {width}");
        assert_eq!(texts, glyphs(visible).1, "{tex}");
    }
    let formula = measure(r"\hphantom{x}y", &fonts).unwrap();
    let (_, _, padded) = find(&formula, "mpadded", 0.0, 0.0).unwrap();
    assert!(padded.height() == 0.0 && (padded.width - x.width).abs() < 1e-9, "{padded:?}");
    // A phantom's own background is hidden too.
    let hidden = measure_mathml(r#"<math><mphantom mathbackground="red"><mi>x</mi></mphantom></math>"#, &fonts).unwrap();
    assert!((hidden.width - x.width).abs() < 1e-9 && draw_marks(&hidden).is_empty());
}

#[test]
fn commutative_diagrams_lay_out_their_arrows() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // jdi #581: KaTeX ends `CD` with an empty `<mtr/>`, 0 high as in Chromium (`mathml-padded.json`: `cd-row`
    // 65.72 px wide, `cd-square` 84.27).
    let row = measure(r"\begin{CD} A @>f>> B \end{CD}", &fonts).unwrap();
    let (_, _, table) = find(&row, "mtable", 0.0, 0.0).unwrap();
    assert_eq!(table.children.len(), 2);
    assert!(table.children[1].2.height() == 0.0 && (table.children[1].1 - table.height()).abs() < 1e-9);
    // A vertical arrow's labels are one script level down (`scriptlevel="1"`, 0.71 times the size).
    let square = measure(r"\begin{CD} A @>f>> B \\ @VgVV @AAhA \\ C @>>> D \end{CD}", &fonts).unwrap();
    let (_, _, table) = find(&square, "mtable", 0.0, 0.0).unwrap();
    assert_eq!(table.children.len(), 4);
    let (cell_x, _, cell) = &table.children[1].2.children[0];
    let g = find(cell, "mi", *cell_x, 0.0).unwrap().2;
    let plain_g = find(&measure("g", &fonts).unwrap(), "mi", 0.0, 0.0).unwrap().2.width;
    assert!((g.width - plain_g * 0.71).abs() < 0.2, "{} vs {plain_g}", g.width);
    // Without labels the row around the arrow (empty, space-like labels) is an embellished operator: no operator
    // spacing inside its cell (Chromium: the arrow 0.4em in, at the cell padding).
    let plain = measure(r"\begin{CD} A \\ @VVV \\ B \end{CD}", &fonts).unwrap();
    let (_, _, table) = find(&plain, "mtable", 0.0, 0.0).unwrap();
    let (cell_x, _, cell) = &table.children[1].2.children[0];
    let arrow = find(cell, "mo", *cell_x, 0.0).unwrap();
    assert!((arrow.0 - 0.4 * 14.0).abs() < 1e-9, "{arrow:?}");
}

#[test]
fn script_levels_set_the_math_depth() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let width = |markup: &str| find(&measure_mathml(markup, &fonts).unwrap(), "mstyle", 0.0, 0.0).unwrap().2.width;
    let a = width("<math><mstyle><mi>a</mi></mstyle></math>");
    // `scriptlevel` is absolute, `+n`/`-n` relative: a level is 0.71 times the size (Chromium, MathML Core);
    // KaTeX's `\displaystyle` in a superscript (`scriptlevel="0"`) returns to the full size.
    let script = |level: &str| {
        width(&format!(
            r#"<math><msup><mi>x</mi><mstyle scriptlevel="{level}"><mi>a</mi></mstyle></msup></math>"#
        ))
    };
    assert!((script("0") - a).abs() < 1e-9);
    assert!((script("+1") - width("<math><mstyle scriptlevel=\"2\"><mi>a</mi></mstyle></math>")).abs() < 1e-9);
    assert!((script("-1") - a).abs() < 1e-9);
    assert!((script("x") - width("<math><msup><mi>x</mi><mstyle><mi>a</mi></mstyle></msup></math>")).abs() < 1e-9);
    assert!(width("<math><mstyle scriptlevel=\"1\"><mi>a</mi></mstyle></math>") < a);
}

#[test]
fn negative_spaces_keep_their_tex_meaning() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // jdi #586 (deliberate deviation, maintainer 2026-12-20): a negative `mspace` keeps TeX's meaning and moves what
    // follows left (Chromium clamps it to 0). KaTeX writes every form as `width="-1em"` (`\kern-10pt`: 10pt is 1em).
    const EM: f64 = 14.0;
    let width = |tex: &str| measure(tex, &fonts).unwrap().width;
    let (a, b) = (width("a"), width("b"));
    for space in [
        r"\kern-1em",
        r"\hspace{-1em}",
        r"\mkern-18mu",
        r"\mskip-18mu",
        r"\hskip-1em",
        r"\kern-10pt",
    ] {
        let tex = format!("{space} a");
        let formula = measure(&tex, &fonts).unwrap();
        assert!((formula.width - (a - EM)).abs() < 1e-9, "{tex}: {}", formula.width);
        let (x, _, _) = find(&formula, "mi", 0.0, 0.0).unwrap();
        assert!((x + EM).abs() < 1e-9, "{tex}: {x}");
        // The drawing holds `a`, moved left by 1em, and starts at its ink.
        let drawing = draw(&tex, &fonts, EM).unwrap();
        assert!((drawing.width - a).abs() < 1e-9 && leftmost(&drawing).abs() < 1e-9, "{tex}: {drawing:?}");
    }
    // `b` overlaps `a` (the formula is 1em narrower than `ab`): the drawing reaches from `b` to `a`'s right edge.
    assert!((width(r"a\kern-1em b") - (a + b - EM)).abs() < 1e-9);
    let drawing = draw(r"a\kern-1em b", &fonts, EM).unwrap();
    assert!((drawing.width - ((a - EM + b).max(a) - (a - EM).min(0.0))).abs() < 1e-9, "{drawing:?}");
    assert!(leftmost(&drawing).abs() < 1e-9);
    // A trailing negative space leaves `a` past the formula's (negative) right edge: the drawing still holds it, and
    // a lone negative space draws nothing in no room.
    assert!(width(r"a\kern-2em") < 0.0);
    assert!((draw(r"a\kern-2em", &fonts, EM).unwrap().width - a).abs() < 1e-9);
    assert_eq!(draw(r"\kern-1em", &fonts, EM).unwrap().width, 0.0);
    // In a script: the subscript reaches left of the formula, the drawing widens by that much.
    let drawing = draw(r"x_{\kern-1em a}", &fonts, EM).unwrap();
    let formula = measure(r"x_{\kern-1em a}", &fonts).unwrap();
    assert!(drawing.width > formula.width && leftmost(&drawing) >= 0.0, "{drawing:?}");
}

#[test]
fn negative_space_macros_keep_their_tex_meaning() {
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    // jdi #597 (deliberate deviation, maintainer 2026-12-21): KaTeX writes these as an `mtext` of a space and U+2063,
    // which Chromium draws as a positive space; zonks gives them their TeX widths in mu (18mu = 1em in text style).
    const EM: f64 = 14.0;
    let width = |tex: &str| measure(tex, &fonts).unwrap().width;
    let (a, b) = (width("a"), width("b"));
    for (space, mu) in [
        (r"\!", 3.0),
        (r"\negthinspace", 3.0),
        (r"\negmedspace", 4.0),
        (r"\negthickspace", 5.0),
        (r"\mkern-1mu", 1.0),
        (r"\mkern-3mu", 3.0),
        (r"\mskip-4mu", 4.0),
        (r"\mkern-5mu", 5.0),
        ("\u{2009}\u{2063}", 3.0),
    ] {
        let space_em = -mu / 18.0;
        let tex = format!("a{space}{{}}b");
        assert!((width(&tex) - (a + b + space_em * EM)).abs() < 1e-9, "{tex}: {}", width(&tex));
        // Leading: `a` moves left of the formula, the drawing holds it and starts at its ink.
        let tex = format!("{space}{{}}a");
        let formula = measure(&tex, &fonts).unwrap();
        assert!((formula.width - (a + space_em * EM)).abs() < 1e-9, "{tex}: {}", formula.width);
        let (x, _, _) = find(&formula, "mi", 0.0, 0.0).unwrap();
        assert!((x - space_em * EM).abs() < 1e-9, "{tex}: {x}");
        let drawing = draw(&tex, &fonts, EM).unwrap();
        assert!((drawing.width - a).abs() < 1e-9 && leftmost(&drawing).abs() < 1e-9, "{tex}: {drawing:?}");
        // The space draws nothing.
        assert!(drawing.marks.len() == draw("a", &fonts, EM).unwrap().marks.len(), "{tex}: {drawing:?}");
    }
    // Repeated: `\!\!\!a` is three thin spaces narrower than `a` (Chromium: wider); the label still holds `a`.
    let formula = measure(r"\!\!\!a", &fonts).unwrap();
    assert!((formula.width - (a - 9.0 / 18.0 * EM)).abs() < 1e-9, "{}", formula.width);
    let drawing = draw(r"\!\!\!a", &fonts, EM).unwrap();
    assert!((drawing.width - a).abs() < 1e-9 && leftmost(&drawing).abs() < 1e-9, "{drawing:?}");
    // Trailing: `a` stays inside the drawing past the formula's right edge.
    assert!((draw(r"a\negthickspace", &fonts, EM).unwrap().width - a).abs() < 1e-9);
    // `\!` cancels `\,` (within the font's thin space advance, 2.324 px against 3mu = 2.333 px).
    assert!((width(r"a\,\!b") - (a + b)).abs() < 0.05, "{}", width(r"a\,\!b"));
    // Positive spaces keep their glyphs' widths in the fixture fonts (KaTeX's characters, not TeX's mu: `\:` and
    // `\>` are U+2005, a quarter em), `\quad` its `mspace`.
    for (space, px) in [(r"\,", 2.324), (r"\:", 3.5), (r"\>", 3.5), (r"\;", 4.9), (r"\quad", EM)] {
        let tex = format!("a{space}{{}}b");
        let gap = width(&tex) - a - b;
        assert!((gap - px).abs() < 1e-9, "{tex}: {gap}");
    }
    // `\ ` (U+00A0) and a lone U+2009 are positive.
    assert!(width(r"a\ b") > a + b && width("a\u{2009}b") > a + b);
    // A user's U+2009 U+2063 among other text is one `mtext` and keeps its glyphs.
    assert!(width("\\text{a\u{2009}\u{2063}b}") > width(r"\text{ab}"));
}

use super::*;

#[test]
fn independent_mathml_token_metrics() {
    // Chromium's MathML measurements, captured once.
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let capture: serde_json::Value = serde_json::from_str(include_str!("../../../fixtures/mathml-metrics.json")).unwrap();
    let mut checked = 0;
    for case in capture["cases"].as_array().unwrap() {
        let measurement = &case["measurement"];
        for token in measurement["tokens"].as_array().unwrap() {
            let tag = token["tag"].as_str().unwrap();
            if tag == "mo" {
                continue;
            }
            let text = token["text"].as_str().unwrap();
            let size = token["fontSize"].as_str().unwrap().strip_suffix("px").unwrap().parse().unwrap();
            let actual = fonts.token(tag, text, token["attributes"]["mathvariant"] == "normal", size).unwrap();
            // Native advances and unhinted ink stay near Chromium's.
            let (width, height) = (token["width"].as_f64().unwrap(), token["height"].as_f64().unwrap());
            assert!(
                (actual.width - width).abs() <= 0.5 && (actual.ascent + actual.descent - height).abs() <= 2.0,
                "{} {text:?}: {actual:?} vs {width} x {height}",
                case["name"]
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 65);
    let (ascent, descent) = fonts.ink("+", 14.0).unwrap();
    assert!(ascent > 7.0 && ascent < 8.0 && descent < -1.0, "{ascent} {descent}");
    assert!(fonts.token("mo", "+", false, 14.0).is_err());
    assert!(fonts.token("mi", "", false, 14.0).is_err());
    assert!(fonts.token("mi", "x", false, f64::NAN).is_err());
    // No supplied face covers it: the serif face's missing glyph.
    let missing = fonts.token("mi", "\u{10ffff}", false, 14.0).unwrap();
    assert!(missing.width > 0.0 && missing.runs[0].face == fonts.upright, "{missing:?}");
    let rest = crate::text::fonts::FaceSet::new(&bytes[1..]).unwrap();
    assert!(MathFonts::new(&crate::text::fonts::FontBook::new(&rest, None)).is_err());
}

#[test]
fn independent_mathml_ink() {
    // Chromium's MathML measurements, captured once.
    let bytes = crate::math::fixture_fonts();
    let faces = crate::text::fonts::FaceSet::new(&bytes).unwrap();
    let book = crate::text::fonts::FontBook::new(&faces, None);
    let fonts = MathFonts::new(&book).unwrap();
    let capture: serde_json::Value = serde_json::from_str(include_str!("../../../fixtures/mathml-ink.json")).unwrap();
    let mut checked = 0;
    for case in capture["cases"].as_array().unwrap() {
        let expected = &case["measurement"];
        for token in expected["tokens"].as_array().unwrap() {
            let size = token["fontSize"].as_str().unwrap().strip_suffix("px").unwrap().parse().unwrap();
            let text = token["text"].as_str().unwrap();
            let (ascent, descent) = fonts.ink(text, size).unwrap();
            let wanted = (token["canvas"]["ascent"].as_f64().unwrap(), token["canvas"]["descent"].as_f64().unwrap());
            // Hinted, pixel-rounded ink there; outline bounds here.
            assert!(
                (ascent - wanted.0).abs() <= 1.0 && (descent - wanted.1).abs() <= 1.0,
                "{} {text:?}: {:?} vs {wanted:?}",
                case["name"],
                (ascent, descent)
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 95);
}

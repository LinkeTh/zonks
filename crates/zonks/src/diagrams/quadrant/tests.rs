use crate::engine::{EngineSession, WarningKind};

/// The SVG and the warnings of a render.
fn render(source: &str) -> (String, Vec<(WarningKind, String)>) {
    let mut engine = EngineSession::new(crate::fonts::default());
    let svg = engine.render_svg(source, "q").unwrap_or_else(|e| panic!("{source}: {}", e.message));
    let warnings = engine.warnings().iter().map(|w| (w.kind, w.message.clone())).collect();
    (svg, warnings)
}

#[test]
fn a_point_with_invalid_coordinates_is_left_out_with_a_warning() {
    // Mermaid 13 (D226): `0x5`, `0a5` and `0 5` lex as coordinates but are no numbers.
    let (svg, warnings) = render("quadrantChart\n hex: [0x5, 0.5]\n both: [0a5, 0a5]\n ok: [0.25, 0.75]\n gap: [0.5, 0 5]\n");
    assert_eq!(svg.matches("<circle").count(), 1, "{svg}");
    assert!(svg.contains(">ok<") && !svg.contains(">hex<"), "{svg}");
    assert!(!svg.contains("=\"NaN"), "{svg}");
    let invalid: Vec<_> = warnings.iter().filter(|w| w.0 == WarningKind::InvalidValue).collect();
    assert_eq!(invalid.len(), 3, "{warnings:?}");
    assert_eq!(
        invalid[0].1,
        "Left out point \"hex\": its coordinates [0x5, 0.5] are not numbers from 0 to 1"
    );
}

#[test]
fn points_are_filled_with_quadrant_point_fill() {
    // Mermaid 13 (D231): `textColor` when unset; 12.4.1 wrote `hsl(…, NaN%)`.
    let (svg, _) = render("quadrantChart\n a: [0.25, 0.75]\n b: [0.5, 0.5] color: #ff0000, stroke-color: #00ff00\n");
    assert!(!svg.contains("NaN"), "{svg}");
    assert!(svg.contains("fill=\"#333\" stroke-width=\"0px\""), "{svg}");
    // A stroke only where a style sets one.
    assert!(svg.contains("fill=\"#ff0000\" stroke=\"#00ff00\""), "{svg}");
    assert_eq!(svg.matches("<circle").count(), 2);
    let (svg, _) = render("%%{init: {\"themeVariables\": {\"quadrantPointFill\": \"#123456\"}}}%%\nquadrantChart\n a: [0.25, 0.75]\n");
    assert!(svg.contains("fill=\"#123456\""), "{svg}");
    let (svg, _) = render("%%{init: {\"theme\": \"dark\"}}%%\nquadrantChart\n a: [0.25, 0.75]\n");
    assert!(!svg.contains("NaN"), "{svg}");
}

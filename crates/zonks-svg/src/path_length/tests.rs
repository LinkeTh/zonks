use super::*;
#[test]
fn independent_browser_path_lengths() {
    // Chromium's `getTotalLength()`, captured once (float32).
    let capture: serde_json::Value = serde_json::from_str(include_str!("../../fixtures/svg-path-length.json")).unwrap();
    for c in capture["samples"].as_array().unwrap() {
        let mut measure = Measure::default();
        for segment in c["segments"].as_array().unwrap() {
            let p = segment[1].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
            match segment[0].as_str().unwrap() {
                "M" => measure.move_to(p[0], p[1]),
                "L" => measure.line_to(p[0], p[1]),
                "Q" => measure.quadratic_to(p[0], p[1], p[2], p[3]),
                "C" => measure.cubic_to(p.try_into().unwrap()),
                _ => panic!("unsupported probe command"),
            }
        }
        // Chromium measures in float32 with its own subdivision.
        let expected = c["length"].as_f64().unwrap();
        let error = (measure.length() - expected).abs();
        assert!(error <= 1e-4 * expected.max(1.0), "{}: {} vs {expected}", c["name"], measure.length());
    }
}

#[test]
fn quadrature_matches_closed_forms() {
    // A parabola y = x^2 on [0, 1] as a quadratic: (2√5 + asinh 2) / 4.
    let mut m = Measure::default();
    m.quadratic_to(0.5, 0.0, 1.0, 1.0);
    let expected = (2.0 * 5f64.sqrt() + 1.443_635_475_178_810_3) / 4.0;
    assert!((m.length() - expected).abs() < 1e-12, "{}", m.length());
    // Degenerate curves: straight cubics and a cusp.
    let mut m = Measure::default();
    m.cubic_to([1.0, 0.0, 2.0, 0.0, 3.0, 0.0]);
    assert!((m.length() - 3.0).abs() < 1e-12);
    let mut m = Measure::default();
    m.cubic_to([10.0, 0.0, 0.0, 0.0, 10.0, 0.0]);
    // x(t) = 30t - 60t^2 + 40t^3: x'(t) = 30(1 - 2t)^2 stops at t = 1/2.
    let expected = 10.0;
    assert!((m.length() - expected).abs() < 1e-9, "{}", m.length());
}

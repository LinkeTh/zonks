use super::*;

/// Checks the path bounds of a Rough.js capture against Chromium's
/// `getBBox()` (float32, captured once) to within float32 precision.
fn close(b: Bounds, expected: &serde_json::Value, name: &str) {
    let actual = [b.x, b.y, b.w, b.h];
    let expected = ["x", "y", "width", "height"].map(|k| expected[k].as_f64().unwrap());
    for (a, e) in actual.into_iter().zip(expected) {
        assert!((a - e).abs() <= 1e-4 * e.abs().max(1.0), "{name}: {actual:?} vs {expected:?}");
    }
}

fn check_capture(capture: &str) -> usize {
    let capture: serde_json::Value = serde_json::from_str(capture).unwrap();
    let mut checked = 0;
    for case in capture["cases"].as_array().unwrap() {
        let value = &case["expected"];
        let mut bounds: Option<Bounds> = None;
        for p in value["paths"].as_array().unwrap() {
            let b = path(p["d"].as_str().unwrap()).unwrap();
            close(b, &p["bounds"], &format!("path {}", case["name"]));
            if let Some(bounds) = &mut bounds {
                *bounds = union(*bounds, b);
            } else {
                bounds = Some(b);
            }
        }
        let b = bounds.unwrap();
        close(b, &value["bounds"], &case["name"].to_string());
        checked += 1;
    }
    assert_eq!(checked, capture["cases"].as_array().unwrap().len());
    assert!(path("M nope").is_err());
    assert!(path("M0,0 A1,1 0 0 0 2,2").is_err());
    assert!(path("M1e30,0 L2,2").is_err());
    assert!(path(&"M0,0 ".repeat(MAX_SEGMENTS + 1)).is_err());
    checked
}

#[test]
fn independent_sketch_path_bounds() {
    assert_eq!(check_capture(include_str!("../../fixtures/rough-path-bounds.json")), 9);
}
#[test]
fn independent_sketch_fill_bounds() {
    assert_eq!(check_capture(include_str!("../../fixtures/rough-fill-options.json")), 13);
}

fn exact(d: &str) -> [f64; 4] {
    let b = bounding_box(d);
    [b.x, b.y, b.w, b.h]
}

#[test]
fn curve_extrema_and_relative_commands() {
    // A cubic's x extreme lies between its ends: 0.75 at t = 1/2.
    assert_eq!(exact("M0,0 C1,0 1,1 0,1"), [0.0, 0.0, 0.75, 1.0]);
    // A quadratic peaks at half its control's offset.
    assert_eq!(exact("M0,0 Q1,2 2,0"), [0.0, 0.0, 2.0, 1.0]);
    // Relative, horizontal/vertical, smooth (reflected) and closed subpaths.
    assert_eq!(exact("m1,1 h2 v3 H0 z m1,1 l-2,0"), [0.0, 1.0, 3.0, 3.0]);
    assert_eq!(exact("M0,0 C0,1 1,1 1,0 S2,-1 2,0"), [0.0, -0.75, 2.0, 1.5]);
    assert_eq!(exact("M0,0 Q1,1 2,0 T4,0"), [0.0, -0.5, 4.0, 1.0]);
    // Every point counts, a lone move too; errors end the data.
    assert_eq!(exact("M0,0 L1,1 M5,5"), [0.0, 0.0, 5.0, 5.0]);
    assert_eq!(exact("M0,0 L1,1 L nope 9,9"), [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(exact(""), [0.0; 4]);
}

#[test]
fn arc_extrema() {
    let near = |a: [f64; 4], e: [f64; 4]| {
        assert!(a.iter().zip(e).all(|(a, e)| (a - e).abs() < 1e-5), "{a:?} vs {e:?}");
    };
    // Upper half circle of radius 1 around (1, 0), swept through y = -1.
    near(exact("M0,0 A1,1 0 0 1 2,0"), [0.0, -1.0, 2.0, 1.0]);
    // The other half, and a large arc (centre (1, 1)) through x = 2 and y = 2.
    near(exact("M0,0 A1,1 0 0 0 2,0"), [0.0, 0.0, 2.0, 1.0]);
    near(exact("M1,0 A1,1 0 1 1 0,1"), [0.0, 0.0, 2.0, 2.0]);
    // A 2:1 ellipse rotated by 90 degrees is a 1:2 one.
    near(exact("M0,0 A2,1 90 0 1 0,4"), [0.0, 0.0, 1.0, 4.0]);
    // Radii too small scale up; zero radii are a line.
    near(exact("M0,0 A0.1,0.1 0 0 1 2,0"), [0.0, -1.0, 2.0, 1.0]);
    near(exact("M0,0 A0,1 0 0 1 2,2"), [0.0, 0.0, 2.0, 2.0]);
    assert!(path_with_arcs("M0,0 A1,1 0 0 1 2,0").is_ok());
}

#[test]
fn measured_path_bounds() {
    assert!(path("M-1000000,0 L1000000,1000000").is_ok());
    assert!(path("M-1000000.001,0 L1,1").is_err());
    let segments = |n: usize| format!("M0 0{}", " L1 1".repeat(n - 1));
    assert!(path(&segments(MAX_SEGMENTS)).is_ok());
    assert!(path(&segments(MAX_SEGMENTS + 1)).is_err());
    let padded = |n: usize| format!("M0 0 L1 1{}", " ".repeat(n - 9));
    assert!(path(&padded(MAX_LEN)).is_ok());
    assert!(path(&padded(MAX_LEN + 1)).is_err());
}

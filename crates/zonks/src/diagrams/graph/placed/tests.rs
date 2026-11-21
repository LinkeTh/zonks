use super::intersect::{intersect_polygon, intersect_rect};
use super::*;

#[test]
fn hypot_matches_v8() {
    // V8 normalizes by the larger magnitude before the compensated sum.
    assert_eq!(hypot(3.0, 4.0), 5.0);
    assert_eq!(hypot(0.0, -0.0), 0.0);
    assert!(hypot(f64::NAN, 1.0).is_nan());
    assert_eq!(hypot(f64::NAN, f64::INFINITY), f64::INFINITY);
}

#[test]
fn polygon_without_crossing_returns_the_centre() {
    let square = [(0.0, 0.0), (10.0, 0.0), (10.0, -10.0), (0.0, -10.0)];
    // `intersectLine` bounds only the polygon side, so a probe inside
    // still hits the side its ray reaches; a probe at the centre gives a
    // degenerate line, no crossing, and the node itself.
    assert_eq!(intersect_polygon(5.0, 5.0, 10.0, 10.0, &square, p(6.0, 6.0)), p(10.0, 10.0));
    assert_eq!(intersect_polygon(5.0, 5.0, 10.0, 10.0, &square, p(5.0, 5.0)), p(5.0, 5.0));
    assert_eq!(intersect_rect(0.0, 0.0, 10.0, 4.0, p(10.0, 0.0)), p(5.0, 0.0));
}

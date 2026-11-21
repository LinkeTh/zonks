use super::*;

#[test]
fn a_cubic_bounds_its_extrema() {
    // A symmetric bump: its top lies between the ends at t = 0.5.
    let b = cubic_bounds([P::new(0.0, 0.0), P::new(0.0, -4.0), P::new(4.0, -4.0), P::new(4.0, 0.0)]);
    assert_eq!((b.x0, b.y0, b.x1, b.y1), (0.0, -3.0, 4.0, 0.0));
}

#[test]
fn a_quad_bounds_its_extremum() {
    let b = quad_bounds([P::new(0.0, 0.0), P::new(2.0, 4.0), P::new(4.0, 0.0)]);
    assert_eq!((b.x0, b.y0, b.x1, b.y1), (0.0, 0.0, 4.0, 2.0));
}

#[test]
fn a_half_circle_arc_has_its_centre_and_sweep() {
    let arc = svg_arc(P::new(0.0, 0.0), P::new(2.0, 0.0), P::new(1.0, 1.0), 0.0, false, true).unwrap();
    assert!((arc.center.x - 1.0).abs() < 1e-12 && arc.center.y.abs() < 1e-12);
    assert!((arc.sweep_angle - std::f64::consts::PI).abs() < 1e-12);
    // Zero radii or coincident ends are a straight line.
    assert!(svg_arc(P::new(0.0, 0.0), P::new(2.0, 0.0), P::new(0.0, 1.0), 0.0, false, true).is_none());
    assert!(svg_arc(P::new(1.0, 1.0), P::new(1.0, 1.0), P::new(1.0, 1.0), 0.0, false, true).is_none());
}

#[test]
fn arc_lengths_of_straight_and_curved_beziers() {
    // Straight curves measure their chord.
    let line = cubic_arclen([P::new(0.0, 0.0), P::new(1.0, 0.0), P::new(2.0, 0.0), P::new(3.0, 0.0)], 1e-9);
    assert!((line - 3.0).abs() < 1e-9, "{line}");
    let q = quad_arclen([P::new(0.0, 0.0), P::new(1.0, 0.0), P::new(2.0, 0.0)]);
    assert!((q - 2.0).abs() < 1e-12, "{q}");
    // A quarter circle's cubic approximation: about π/2 · r.
    let k = 0.5522847498;
    let quarter = cubic_arclen([P::new(1.0, 0.0), P::new(1.0, k), P::new(k, 1.0), P::new(0.0, 1.0)], 1e-9);
    assert!((quarter - std::f64::consts::FRAC_PI_2).abs() < 1e-3, "{quarter}");
    // A quadratic's closed form against its cubic elevation.
    let (a, b, c) = (P::new(0.0, 0.0), P::new(5.0, 10.0), P::new(10.0, 0.0));
    let elevated = [a, a.add(b.sub(a).mul(2.0 / 3.0)), c.add(b.sub(c).mul(2.0 / 3.0)), c];
    let (quad, cubic) = (quad_arclen([a, b, c]), cubic_arclen(elevated, 1e-12));
    assert!((quad - cubic).abs() < 1e-9, "{quad} vs {cubic}");
}

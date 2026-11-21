use super::*;
#[test]
fn crossings_are_proper_and_counted_once() {
    let p = Point::new;
    // A horizontal and a vertical segment through each other.
    assert!(segments_cross(p(0.0, 5.0), p(10.0, 5.0), p(5.0, 0.0), p(5.0, 10.0)));
    // Touching at an end, along a line, or within EPSILON: no crossing.
    assert!(!segments_cross(p(0.0, 5.0), p(10.0, 5.0), p(5.0, 5.0), p(5.0, 10.0)));
    assert!(!segments_cross(p(0.0, 5.0), p(10.0, 5.0), p(2.0, 5.0), p(8.0, 5.0)));
    assert!(!segments_cross(
        p(0.0, 5.0),
        p(10.0, 5.0),
        p(10.0 - EPSILON / 2.0, 0.0),
        p(10.0 - EPSILON / 2.0, 10.0)
    ));
    // Diagonals count too.
    assert!(segments_cross(p(0.0, 0.0), p(10.0, 10.0), p(0.0, 10.0), p(10.0, 0.0)));
    // A crossing at a straight continuation's joint counts once.
    let a = [p(0.0, 5.0), p(5.0, 5.0), p(10.0, 5.0)];
    let b = [p(5.0, 0.0), p(5.0, 10.0)];
    assert_eq!(route_crossings(&a, &b), 1);
}

#[test]
fn a_waypoint_on_a_slanted_run_does_not_hide_a_crossing() {
    let p = Point::new;
    let diagonal = [p(0.0, 0.0), p(5.0, 5.0), p(10.0, 10.0)];
    let other = [p(0.0, 10.0), p(10.0, 0.0)];
    assert_eq!(route_crossings(&diagonal, &other), 1);
    let routes = SimplifiedRoutes::new([&diagonal[..], &other[..]]);
    assert_eq!(routes.crossings_tested(0, 1, &mut 0), 1);
    // A real bend touching the diagonal at its tip is still only a touch.
    assert_eq!(route_crossings(&[p(0.0, 6.0), p(5.0, 5.0), p(6.0, 10.0)], &diagonal), 0);
    assert_eq!(route_crossings(&[diagonal[0], diagonal[2], diagonal[0]], &other), 2);

    // Each half passes the router's orthogonality tolerance, the full run does not.
    let drift = EPSILON * 0.75;
    let mut almost_horizontal = vec![p(0.0, 0.0), p(5.0, drift), p(10.0, 2.0 * drift)];
    simplify(&mut almost_horizontal);
    assert_eq!(almost_horizontal.len(), 3);
    assert_eq!(route_crossings(&almost_horizontal, &[p(5.0, -1.0), p(5.0, 1.0)]), 1);
}

/// The pairwise counter agrees with `route_crossings` on every pair:
/// orthogonal routes on a coarse grid (so that segments touch, overlap and
/// end on each other), some corners moved by half an EPSILON or slanted.
#[test]
fn routes_by_direction_count_what_route_crossings_counts() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    let routes: Vec<Vec<Point>> = (0..60)
        .map(|_| {
            let mut at = Point::new(next(8) as f64 * 10.0, next(8) as f64 * 10.0);
            let mut points = vec![at];
            for k in 0..2 + next(5) {
                let step = (next(7) as f64 - 3.0) * 10.0;
                match next(12) {
                    // A slanted segment, or a corner just off the grid.
                    0 => at = Point::new(at.x + step, at.y + 10.0),
                    1 => at = Point::new(at.x + step + EPSILON / 2.0, at.y),
                    2 => at = Point::new(at.x, at.y + step + EPSILON / 2.0),
                    _ if k % 2 == 0 => at = Point::new(at.x + step, at.y),
                    _ => at = Point::new(at.x, at.y + step),
                }
                points.push(at);
            }
            points
        })
        .collect();
    let simplified = SimplifiedRoutes::new(routes.iter().map(|r| &r[..]));
    let mut crossings = 0;
    for i in 0..routes.len() {
        for j in i + 1..routes.len() {
            let mut tests = 0;
            let counted = simplified.crossings_tested(i, j, &mut tests);
            // The meter's share: every segment pair of two routes whose
            // bounds overlap, none otherwise.
            let segments = |r: &[Point]| crossing_points(r).len().saturating_sub(1) as u64;
            assert!(tests == 0 || tests == segments(&routes[i]) * segments(&routes[j]));
            assert!(counted == 0 || tests > 0);
            assert_eq!(counted, route_crossings(&routes[i], &routes[j]), "{:?} and {:?}", routes[i], routes[j]);
            crossings += counted;
        }
    }
    // The routes do cross.
    assert!(crossings > 50, "{crossings}");
    // Split as `engine::measure` counts them, with the same tests.
    let (mut split, mut all_tests, mut split_tests) = (0, 0, 0);
    for i in 0..routes.len() {
        for j in i + 1..routes.len() {
            simplified.crossings_tested(i, j, &mut all_tests);
            split += simplified.slanted_tested(i, j, &mut split_tests);
        }
    }
    assert_eq!(split + simplified.straight_crossings(), crossings);
    assert_eq!(split_tests, all_tests);
}

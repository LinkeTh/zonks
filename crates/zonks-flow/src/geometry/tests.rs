use super::*;
#[test]
fn simplification_keeps_u_turns_and_the_route_buffer() {
    let p = Point::new;
    let mut route = vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 0.0), p(2.0, 0.0), p(0.0, 0.0), p(0.0, 1.0)];
    let buffer = route.as_ptr();
    simplify(&mut route);
    assert_eq!(route, [p(0.0, 0.0), p(2.0, 0.0), p(0.0, 0.0), p(0.0, 1.0)]);
    assert_eq!(route.as_ptr(), buffer);
}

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
    let mut doubles = 0;
    let mut work = crate::meter::pair_units(routes.len());
    for i in 0..routes.len() {
        let mut row_tests = 0;
        for j in i + 1..routes.len() {
            let mut tests = 0;
            let counted = simplified.crossings_tested(i, j, &mut tests);
            // The meter's share: every segment pair of two routes whose
            // bounds overlap, none otherwise.
            let segments = |r: &[Point]| crossing_points(r).len().saturating_sub(1) as u64;
            assert!(tests == 0 || tests == segments(&routes[i]) * segments(&routes[j]));
            assert!(counted == 0 || tests > 0);
            assert_eq!(counted, route_crossings(&routes[i], &routes[j]), "{:?} and {:?}", routes[i], routes[j]);
            row_tests += tests;
            crossings += counted;
            doubles += usize::from(route_crossings(&routes[i], &routes[j]) >= 2);
        }
        work += row_tests / crate::meter::SEGMENT_TESTS_PER_UNIT;
    }
    assert!(doubles > 0);
    let at_limit = |limit| {
        let meter = std::sync::Arc::new(crate::meter::Meter::new(Some(limit)));
        let result = crate::meter::scope(Some(meter.clone()), || simplified.double_pairs());
        (result, meter.spent())
    };
    let (result, spent) = at_limit(work);
    assert_eq!(result.unwrap(), doubles);
    assert_eq!(spent, work);
    assert!(matches!(at_limit(work - 1).0, Err(crate::LayoutError::WorkLimit(_))));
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

#[test]
fn distant_serpentines_exhaust_a_range_scan_and_keep_every_actual_double() {
    let p = Point::new;
    // One orthogonal and one slanted crossing make a single repeated pair.
    // The same x range then holds many segments whose owners are far away in y.
    let mut routes = vec![
        vec![p(0.0, 5.0), p(10.0, 5.0)],
        vec![p(2.0, 0.0), p(2.0, 10.0), p(4.0, 10.0), p(4.5, 0.0)],
    ];
    let pair = SimplifiedRoutes::new(routes.iter().map(Vec::as_slice).chain(std::iter::repeat_n(&[][..], 32)));
    assert_eq!(pair.slanted_tested(0, 1, &mut 0), 1);
    assert_eq!(pair.double_pairs().unwrap(), 1);
    for i in 0..20 {
        let y = 100.0 + 100.0 * i as f64;
        routes.push(
            (0..20)
                .flat_map(|j| {
                    let x = 5.0 + j as f64 * 0.2;
                    let (a, b) = if j % 2 == 0 { (y, y + 10.0) } else { (y + 10.0, y) };
                    [p(x, a), p(x, b)]
                })
                .collect(),
        );
    }
    // The few overlapping routes do too little work to need an index.
    let few = SimplifiedRoutes::new(routes.iter().map(Vec::as_slice));
    assert_eq!(few.double_pairs().unwrap(), 1);
    // When earlier rows have already built an index, visiting every distant
    // segment would exceed this row's budget. Its pairwise recount still wins.
    routes.resize_with(140, Vec::new);
    let many = SimplifiedRoutes::new(routes.iter().map(Vec::as_slice));
    let vertical = many.ordered_segments(|r| &r.vertical);
    let horizontal = many.ordered_segments(|r| &r.horizontal);
    let mut counts = vec![0; routes.len()];
    let mut tests = 0;
    assert_eq!(many.indexed_doubles(0, &vertical, &horizontal, &mut counts, &mut tests), 1);
    let first = &many.routes[0];
    assert!(!many.scan_crossings(
        first,
        &first.horizontal,
        &vertical,
        |j| j > 0,
        |_| {},
        Some(&mut (tests + routes.len() as u64))
    ));
    assert_eq!(many.double_pairs().unwrap(), 1);
    let mut disjoint = 0;
    assert_eq!(many.indexed_doubles(2, &vertical, &horizontal, &mut counts, &mut disjoint), 0);
    assert_eq!(disjoint, 0);
}

/// A loop turning back across its own first leg crosses itself once (the
/// route of fuzz-elk-random-452's `n10` loop before jdi #104); a plain U and
/// a straight continuation do not.
#[test]
fn a_route_counts_its_own_crossings() {
    let p = |x: f64, y: f64| Point::new(x, y);
    let crossing = [
        p(942.5, 306.1),
        p(942.5, 290.1),
        p(990.4, 290.1),
        p(990.4, 214.6),
        p(977.5, 214.6),
        p(977.5, 306.1),
    ];
    assert_eq!(self_crossings(&crossing), 1);
    assert_eq!(self_crossings(&[p(942.5, 306.1), p(942.5, 214.6), p(977.5, 214.6), p(977.5, 306.1)]), 0);
    assert_eq!(self_crossings(&[p(0.0, 0.0), p(5.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)]), 0);
}

#[test]
fn shared_track_length_counts_each_interval_once() {
    let p = |x: f64, y: f64| Point::new(x, y);
    // Two routes along y = 0 from 0..10 and 4..20: 6 shared; a third along
    // 5..8 adds no length (the interval counts once); a route on y = 1 shares
    // nothing; a route's own overlap does not count.
    let a = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 30.0)];
    let b = [p(4.0, 0.0), p(20.0, 0.0)];
    let c = [p(5.0, 0.0), p(8.0, 0.0)];
    let d = [p(0.0, 1.0), p(20.0, 1.0)];
    let e = [p(30.0, 0.0), p(40.0, 0.0), p(40.0, 5.0), p(35.0, 5.0), p(35.0, 0.0), p(45.0, 0.0)];
    let routes: [&[Point]; 5] = [&a, &b, &c, &d, &e];
    assert_eq!(shared_track_length(routes, 1e-7), 6.0);
    // Two routes leaving one dock along one line share their departure.
    let f = [p(0.0, 0.0), p(0.0, 16.0), p(-20.0, 16.0)];
    let g = [p(0.0, 0.0), p(0.0, 16.0), p(20.0, 16.0)];
    assert_eq!(shared_track_length([&f[..], &g[..]], 1e-7), 16.0);
}

use super::*;
#[test]
fn fewest_bends_bound_the_corridor_probe() {
    let p = Point::new;
    // Down, then down again on the same line: straight.
    assert_eq!(fewest_bends(p(0.0, 0.0), p(0.0, 10.0), p(0.0, 90.0), p(0.0, 100.0)), 0);
    // Down, then down beside it: a jog.
    assert_eq!(fewest_bends(p(0.0, 0.0), p(0.0, 10.0), p(50.0, 90.0), p(50.0, 100.0)), 2);
    // Down, then right: one corner at least.
    assert_eq!(fewest_bends(p(0.0, 0.0), p(0.0, 10.0), p(40.0, 90.0), p(50.0, 90.0)), 1);
    // Down, then up (a feedback loop): two at least.
    assert_eq!(fewest_bends(p(0.0, 0.0), p(0.0, 10.0), p(0.0, 10.0), p(0.0, 0.0)), 2);
}

/// A region of `size` whose full Hanan grid is sealed where the bands are
/// not: a wall across it (past its borders) with a gap 6 px wide whose
/// borders carry committed tracks. Moves along the tracks are blocked, and
/// their lanes (track ± the 8 px clearance) all miss the gap, so no grid
/// line passes it; a banded route's waypoint, interpolated between the
/// ends, does.
fn gap(size: f64, mut obstacles: Vec<Rect>) -> RoutingSpace {
    obstacles.extend([Rect::new(-10.0, 190.0, 150.0, 20.0), Rect::new(146.0, 190.0, size - 136.0, 20.0)]);
    let mut space = RoutingSpace::new(Rect::new(0.0, 0.0, size, size), obstacles.into_iter().map(|r| (r, None)).collect());
    space.commit(&[Point::new(140.0, 190.0), Point::new(140.0, 210.0)]);
    space.commit(&[Point::new(146.0, 190.0), Point::new(146.0, 210.0)]);
    space
}
const DOWN: Option<Point> = Some(Point::new(0.0, 1.0));
const GAP_ENDS: (Point, Point) = (Point::new(100.0, 10.0), Point::new(300.0, 390.0));

/// The gap with tiny obstacles above the wall: they add states on the
/// source's side only, so the target probe finds the grid sealed.
fn gap_with_field() -> RoutingSpace {
    let obstacles: Vec<_> = (0..80).map(|i| Rect::new(20.0, 20.0 + 2.0 * f64::from(i), 0.5, 0.5)).collect();
    gap(400.0, obstacles)
}

/// A route that runs between the gap's tracks, unblocked, end to end.
fn through_the_gap(space: &RoutingSpace, path: &[Point], (start, end): (Point, Point)) {
    assert_eq!((path[0], *path.last().unwrap()), (start, end));
    assert!(path.iter().any(|p| p.x > 140.0 && p.x < 146.0), "{path:?}");
    let mut tests = 0;
    assert!(path.windows(2).all(|w| !space.blocked(None, w[0], w[1], &mut tests)));
}

/// A search's error code, or "ok".
fn code(result: Result<Vec<Point>, LayoutError>) -> String {
    match result {
        Ok(_) => "ok".to_owned(),
        Err(LayoutError::SearchExhausted(d) | LayoutError::BudgetExhausted(d)) => d.code,
        Err(e) => panic!("{e:?}"),
    }
}

/// The target probe finds the gap's grid sealed (after 4,095 expansions),
/// and the long search still routes, band by band.
#[test]
fn a_sealed_grid_still_routes_through_the_bands() {
    let space = gap_with_field();
    let (start, end) = GAP_ENDS;
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let searched = router.limited(FALLBACK_EXPANSIONS, |r| r.path(&space, None, start, end, DOWN, DOWN));
    let Err(LayoutError::SearchExhausted(d)) = searched else {
        panic!("the full grid is sealed: {searched:?}");
    };
    assert_eq!((d.code.as_str(), router.expanded), (route::PROBE_UNREACHABLE, 4095));
    assert!(takes_fallback(&d));
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let path = long_search(&mut router, &space, None, start, end, DOWN, DOWN).unwrap();
    through_the_gap(&space, &path, GAP_ENDS);
    // When every fallback fails, routing reports the probe's verdict as a
    // search that exhausted its grid does.
    let failed = super::super::with_edge(LayoutError::SearchExhausted(d), EdgeId(0), ScopeId(0), SpaceTarget::Scope);
    let LayoutError::SearchExhausted(reported) = failed else {
        panic!("{failed:?}");
    };
    assert_eq!(reported.code, "no-visibility-path");
    assert_eq!(reported.edge, Some(EdgeId(0)));
}

/// The gap in a 1600 px region with obstacles on both sides: the two
/// narrow windows end in the target probe, the whole region (with more
/// states on the target's side) exhausts its grid after 87,532 expansions.
/// The narrow windows' probe failure stays the search's result, so the long
/// search still takes the bands (without the probe, the 200,000-expansion
/// cap led there).
#[test]
fn a_wider_window_keeps_the_probe_failure() {
    let mut obstacles: Vec<_> = (0..80)
        .map(|i| Rect::new(20.0 + f64::from(i % 55), 20.0 + 2.0 * f64::from(i), 0.5, 0.5))
        .collect();
    obstacles.extend((0..80).map(|i| Rect::new(20.0, 1200.0 + 2.0 * f64::from(i), 0.5, 0.5)));
    let space = gap(1600.0, obstacles);
    let (start, end) = GAP_ENDS;
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let searched = router.limited(FALLBACK_EXPANSIONS, |r| r.path(&space, None, start, end, DOWN, DOWN));
    let Err(LayoutError::SearchExhausted(d)) = searched else {
        panic!("the grid is sealed: {searched:?}");
    };
    assert_eq!((d.code.as_str(), router.expanded), (route::PROBE_UNREACHABLE, 86_451));
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let path = long_search(&mut router, &space, None, start, end, DOWN, DOWN).unwrap();
    through_the_gap(&space, &path, GAP_ENDS);
}

#[test]
fn a_full_grid_that_misses_the_gap_can_still_route_in_bands() {
    let mut space = gap_with_field();
    for i in 0..20 {
        let (x, y) = (340.0 + f64::from(i % 7), 230.0 + 2.0 * f64::from(i));
        space.commit(&[Point::new(x, y), Point::new(x + 1.0, y)]);
    }
    let (start, end) = GAP_ENDS;
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let path = long_search(&mut router, &space, None, start, end, DOWN, DOWN).unwrap();
    through_the_gap(&space, &path, GAP_ENDS);
}

/// A corridor leg the probe ends takes the staircase, then the bands.
#[test]
fn a_corridor_leg_after_the_probe_takes_the_fallbacks() {
    let space = gap_with_field();
    let (start, end) = GAP_ENDS;
    let a = route::Dock {
        point: Point::new(start.x, 0.0),
        stub: start,
    };
    let b = route::Dock {
        point: Point::new(end.x, 400.0),
        stub: end,
    };
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let path = corridor_legs(&mut router, &space, None, a, b, &[end])
        .unwrap()
        .expect("the leg takes the fallbacks");
    through_the_gap(&space, &path, GAP_ENDS);
}

/// Where the target probe never fires, routing behaves as without it, caps
/// included: in this corridor the first leg's narrow window meets the
/// state cap and the whole region then exhausts its grid. That cap is not
/// carried to the fallbacks, so the corridor gives up (931 expansions) and
/// the unrestricted long search still has the 7 expansions it needs
/// (carrying the cap would let the banded fallback spend them, and the
/// route would fail).
#[test]
fn a_cap_without_the_probe_is_not_carried() {
    let obstacles: Vec<_> = (0..5)
        .map(|i| Rect::new(240.0 + f64::from(i), 130.0 + f64::from(i), 0.5, 0.5))
        .chain(corridor_walls())
        .collect();
    let space = gap(400.0, obstacles);
    let budget = WorkBudget {
        grid_vertices: 600,
        search_expansions: 1000,
        ..Default::default()
    };
    let (a, b) = corridor_docks();
    let mut router = Router::new(budget, 8.0);
    let legs = corridor_legs(&mut router, &space, None, a, b, &[Point::new(207.0, 100.0)]);
    assert!(matches!(legs, Ok(None)), "{legs:?}");
    assert_eq!(router.expanded, 931);
    let entry = Some(route::delta(a.point, a.stub));
    let exit = Some(route::delta(b.stub, b.point));
    let long = long_search(&mut router, &space, None, a.stub, b.stub, entry, exit);
    assert_eq!(code(long), "ok");
    assert_eq!(router.expanded, 938);
}

/// The walls of the corridor fixtures: a box around the waypoint and a post
/// beside the target.
fn corridor_walls() -> [Rect; 5] {
    [
        Rect::new(190.0, 70.0, 40.0, 10.0),
        Rect::new(190.0, 120.0, 40.0, 10.0),
        Rect::new(190.0, 70.0, 10.0, 60.0),
        Rect::new(220.0, 70.0, 10.0, 60.0),
        Rect::new(250.0, 280.0, 10.0, 40.0),
    ]
}
/// The corridor fixtures' docks: leaving (207, 300) down, entering
/// (320, 300) from below.
fn corridor_docks() -> (route::Dock, route::Dock) {
    (
        route::Dock {
            point: Point::new(207.0, 290.0),
            stub: Point::new(207.0, 300.0),
        },
        route::Dock {
            point: Point::new(320.0, 290.0),
            stub: Point::new(320.0, 300.0),
        },
    )
}

/// An accepted edge of the target probe: with the budget nearly spent, the
/// probe changes which fallback or later search gets the last of it. The
/// corridor fixture with a denser field and 6,200 expansions: without the
/// probe the first leg's searches exhaust their grid (6,160 expansions), the
/// corridor gives up and the unrestricted long search routes with its last 9.
/// With it, the probe and the full window take 4,932, the probe's failure
/// sends the leg to the banded fallback, which spends the remaining 1,268,
/// and routing fails on the budget. Real inputs, the harness and the fuzz
/// runs do not starve so.
#[test]
fn a_starved_corridor_spends_its_last_budget_on_the_bands() {
    let obstacles: Vec<_> = (0..25)
        .map(|i| Rect::new(240.0 + 0.5 * f64::from(i), 130.0 + 0.5 * f64::from(i), 0.5, 0.5))
        .chain(corridor_walls())
        .collect();
    let space = gap(400.0, obstacles);
    let budget = WorkBudget {
        grid_vertices: 500_000,
        search_expansions: 6200,
        ..Default::default()
    };
    let (a, b) = corridor_docks();
    let mut router = Router::new(budget, 8.0);
    let legs = corridor_legs(&mut router, &space, None, a, b, &[Point::new(207.0, 100.0)]);
    let Err(LayoutError::BudgetExhausted(d)) = legs else {
        panic!("the bands spend the last budget: {legs:?}");
    };
    assert_eq!((d.code.as_str(), router.expanded), ("route-search-budget", 6200));
}

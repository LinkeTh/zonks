use super::search::TrackLines;
use super::*;
fn space(obstacles: Vec<Rect>) -> RoutingSpace {
    RoutingSpace::new(Rect::new(0.0, 0.0, 400.0, 400.0), obstacles.into_iter().map(|r| (r, None)).collect())
}
#[test]
fn a_direct_route_checks_both_ends_before_collapsing_them() {
    let space = space(vec![]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let inside = Point::new(-0.75 * EPSILON, 50.0);
    let outside = Point::new(-1.25 * EPSILON, 50.0);
    let mut direct = |a, b| router.direct(&space, None, a, b, None, None);
    assert_eq!(direct(inside, inside), Some(vec![inside]));
    assert_eq!(direct(outside, outside), None);
    assert_eq!(direct(inside, outside), None);
    assert_eq!(direct(outside, inside), None);
}
#[test]
fn a_direct_route_keeps_off_another_ends_stub() {
    // Another end docks at (100, 50) with its stub at (100, 66): an L
    // along y = 66 runs through that stub, the other L stays clear of it.
    let mut space = space(vec![]);
    space.set_stubs(vec![
        (Point::new(100.0, 50.0), Point::new(100.0, 66.0)),
        (Point::new(60.0, 50.0), Point::new(60.0, 66.0)),
    ]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let (start, end) = (Point::new(60.0, 66.0), Point::new(140.0, 120.0));
    let path = router.direct(&space, None, start, end, None, None);
    assert_eq!(path, Some(vec![start, Point::new(60.0, 120.0), end]));
}
#[test]
fn a_direct_route_keeps_off_another_connectors_pending_run() {
    // Connector 5's planned carrier runs down x = 100 across the straight
    // route along y = 50: the direct route refuses it, except for 5 itself
    // and once 5 has taken its turn.
    let mut space = space(vec![]);
    space.set_pending(vec![(EdgeId(5), Point::new(100.0, 20.0), Point::new(100.0, 80.0))]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let (start, end) = (Point::new(40.0, 50.0), Point::new(160.0, 50.0));
    assert_eq!(router.direct(&space, Some(EdgeId(1)), start, end, None, None), None);
    assert_eq!(router.direct(&space, Some(EdgeId(5)), start, end, None, None), Some(vec![start, end]));
    space.retire(EdgeId(5));
    assert_eq!(router.direct(&space, Some(EdgeId(1)), start, end, None, None), Some(vec![start, end]));
}
#[test]
fn a_search_keeps_off_another_ends_stub() {
    // Another end docks at (200, 100) with its stub at (200, 120): the
    // search's shortest route turns down x = 200 at y = 110, along that run;
    // a wall left of x = 150 keeps it from turning down sooner for free.
    let mut space = space(vec![Rect::new(90.0, 130.0, 60.0, 200.0)]);
    space.set_stubs(vec![(Point::new(200.0, 100.0), Point::new(200.0, 120.0))]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let (start, end) = (Point::new(100.0, 110.0), Point::new(200.0, 300.0));
    let path = router.search(&space, None, space.region, start, end, None, None).unwrap();
    let along: f64 = path
        .windows(2)
        .map(|w| shared_length(w[0], w[1], space.stubs[0].0, space.stubs[0].1))
        .sum();
    assert!(along <= EPSILON, "{path:?}");
}
#[test]
fn a_search_keeps_off_the_line_of_a_port_still_to_route() {
    // A port docks at (300, 100) on the left of an item, its stub at
    // (280, 100): its route leaves left along y = 100. Of the two L-shaped
    // routes from (100, 103) to (200, 250), the one along y = 103 would run
    // 3 apart beside that line; the search turns down first. Once a track
    // covers the stub (its route is committed), the line is free again.
    let item = Rect::new(300.0, 80.0, 60.0, 40.0);
    let mut space = space(vec![item]);
    let (dock, stub) = (Point::new(300.0, 100.0), Point::new(280.0, 100.0));
    space.set_stubs(vec![(dock, stub)]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let (start, end) = (Point::new(100.0, 103.0), Point::new(200.0, 250.0));
    let beside = |path: &[Point]| -> f64 {
        path.windows(2)
            .filter(|w| (w[0].y - w[1].y).abs() < EPSILON && (w[0].y - 100.0).abs() < 8.0)
            .map(|w| (w[0].x - w[1].x).abs())
            .sum()
    };
    let path = router.search(&space, None, space.region, start, end, None, None).unwrap();
    assert_eq!(path, vec![start, Point::new(100.0, 250.0), end]);
    assert!(beside(&path) <= EPSILON, "{path:?}");
    space.commit(&[dock, stub, Point::new(240.0, 100.0)]);
    let path = router.search(&space, None, space.region, start, end, None, None).unwrap();
    assert_eq!(path, vec![start, Point::new(200.0, 103.0), end], "the port's own route is committed");
}
#[test]
fn a_port_line_ends_at_the_first_item() {
    // The port's line from (280, 100) leftwards meets an item at x = 200:
    // beyond it, along y = 103 from x = 40 to 100, no route of that port
    // can run, and the search takes that L as it would without the port.
    let item = Rect::new(300.0, 80.0, 60.0, 40.0);
    let between = Rect::new(150.0, 80.0, 50.0, 40.0);
    let mut space = space(vec![item, between]);
    space.set_stubs(vec![(Point::new(300.0, 100.0), Point::new(280.0, 100.0))]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let (start, end) = (Point::new(40.0, 103.0), Point::new(100.0, 250.0));
    let path = router.search(&space, None, space.region, start, end, None, None).unwrap();
    assert_eq!(path, vec![start, Point::new(100.0, 103.0), end]);
}
#[test]
fn probes_share_a_tenth_of_the_budget() {
    let space = space(vec![Rect::new(150.0, -10.0, 20.0, 390.0)]);
    let mut router = Router::new(
        WorkBudget {
            search_expansions: 50,
            ..Default::default()
        },
        8.0,
    );
    assert_eq!(router.probes, 5);
    let probe = |r: &mut Router| r.path(&space, None, Point::new(100.0, 40.0), Point::new(220.0, 40.0), None, None);
    assert!(router.capped(20_000, probe).is_err());
    assert_eq!((router.probes, router.remaining), (0, 45));
    let Err(LayoutError::SearchExhausted(d)) = router.capped(20_000, probe) else {
        panic!("a spent probe pool skips the probe");
    };
    assert_eq!(d.code, "probe-budget");
    assert_eq!(router.remaining, 45);
}
#[test]
fn a_limited_search_tells_its_cap_from_the_budget() {
    let space = space(vec![Rect::new(150.0, -10.0, 20.0, 390.0)]);
    let search = |r: &mut Router| r.path(&space, None, Point::new(100.0, 40.0), Point::new(220.0, 40.0), None, None);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let Err(LayoutError::SearchExhausted(d)) = router.limited(3, search) else {
        panic!("running out of the cap is a search failure");
    };
    assert_eq!(d.code, "expansion-cap");
    let mut poor = Router::new(
        WorkBudget {
            search_expansions: 3,
            ..Default::default()
        },
        8.0,
    );
    assert!(matches!(poor.limited(50, search), Err(LayoutError::BudgetExhausted(_))));
}
#[test]
fn banded_routes_cross_rows_and_keep_budget_failures() {
    // Two rows of blocks between (40, 10) and (360, 390), each with a
    // gap; the bands lie between and around the rows.
    let space = space(vec![Rect::new(0.0, 100.0, 300.0, 40.0), Rect::new(100.0, 250.0, 300.0, 40.0)]);
    let down = Some(Point::new(0.0, 1.0));
    let (start, end) = (Point::new(40.0, 10.0), Point::new(360.0, 390.0));
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let path = router.banded(&space, None, start, end, down, down, 50_000).unwrap();
    assert_eq!((path[0], *path.last().unwrap()), (start, end));
    let mut tests = 0;
    assert!(path.windows(2).all(|w| !space.blocked(None, w[0], w[1], &mut tests)));
    let mut poor = Router::new(
        WorkBudget {
            search_expansions: 2,
            ..Default::default()
        },
        8.0,
    );
    assert!(matches!(
        poor.banded(&space, None, start, end, down, down, 50_000),
        Err(LayoutError::BudgetExhausted(_))
    ));
    // A waypoint is never nudged out of the region: the interpolated
    // band point near the left border stays inside it.
    let mut space = space;
    space.commit(&[Point::new(0.0, 195.0), Point::new(10.0, 195.0)]);
    let path = router.banded(&space, None, Point::new(4.0, 10.0), Point::new(4.0, 390.0), down, down, 50_000);
    if let Ok(path) = path {
        assert!(path.iter().all(|p| space.region.contains(*p)));
    }
}
#[test]
fn track_lines_visit_every_track_the_index_does() {
    // Pseudo-random orthogonal tracks and moves (fixed seed): for every
    // move, the lines visit a superset of what the spatial index visits.
    let mut seed = 7u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % n) as f64
    };
    let mut space = space(vec![]);
    let mut lines = TrackLines::default();
    for _ in 0..300 {
        let (x, y, len) = (next(400), next(400), next(120));
        let (a, b) = if next(2) == 0.0 {
            (Point::new(x, y), Point::new((x + len).min(400.0), y))
        } else {
            (Point::new(x, y), Point::new(x, (y + len).min(400.0)))
        };
        space.commit(&[a, b]);
        lines.add(a, b);
    }
    lines.sort();
    // Every coordinate is a whole number up to 400: one grid line each.
    let grid: Vec<f64> = (0..=400).map(f64::from).collect();
    lines.index(&grid, &grid);
    for _ in 0..2_000 {
        let (x, y, len) = (next(400), next(400), next(40));
        let (a, b) = if next(2) == 0.0 {
            (Point::new(x, y), Point::new((x + len).min(400.0), y))
        } else {
            (Point::new(x, y), Point::new(x, (y + len).min(400.0)))
        };
        let key = |p: Point, q: Point| (p.x.to_bits(), p.y.to_bits(), q.x.to_bits(), q.y.to_bits());
        let mut indexed = std::collections::BTreeSet::new();
        space.tracks_near(segment_bounds(a, b), |_, p, q| {
            indexed.insert(key(p, q));
            false
        });
        let mut seen = std::collections::BTreeSet::new();
        let low = (a.x.min(b.x) as usize, a.y.min(b.y) as usize);
        lines.near(a, b, low, |p, q| {
            seen.insert(key(p, q));
            false
        });
        assert!(indexed.is_subset(&seen), "{a:?} {b:?}");
    }
}
#[test]
fn moves_on_a_window_edge_see_tracks_just_outside_it() {
    // An obstacle border a fraction of EPSILON above the window keeps a
    // grid line there; a committed track slightly further out still
    // overlaps moves on that line, so the search may not run along it.
    let y = 100.0 - 0.75 * EPSILON;
    let space_with = |track: bool| {
        let mut s = space(vec![Rect::new(150.0, y - 40.0, 20.0, 40.0)]);
        if track {
            let t = 100.0 - 1.5 * EPSILON;
            s.commit(&[Point::new(0.0, t), Point::new(400.0, t)]);
        }
        s
    };
    let window = Rect::new(0.0, 100.0, 400.0, 100.0);
    let (start, end) = (Point::new(100.0, y), Point::new(200.0, y));
    for track in [false, true] {
        let space = space_with(track);
        let mut router = Router::new(WorkBudget::default(), 8.0);
        let path = router.search(&space, None, window, start, end, None, None);
        if let Ok(path) = &path {
            let mut shared = 0.0;
            space.tracks_near(space.region, |_, p, q| {
                for w in path.windows(2) {
                    shared += shared_length(w[0], w[1], p, q);
                }
                false
            });
            assert!(shared <= EPSILON, "{track} {path:?}");
        }
    }
}
#[test]
fn a_search_joins_the_trunk_of_its_merged_port() {
    // Three connectors already arrive at the port on the node's left side:
    // one along the port's line, two into its stub from above and below.
    // Every move into the stub runs along one of their tracks.
    let node = Rect::new(300.0, 180.0, 60.0, 40.0);
    let (port, stub) = (Point::new(300.0, 200.0), Point::new(284.0, 200.0));
    let mut space = space(vec![node]);
    let arrivals = [
        vec![Point::new(100.0, 200.0), port],
        vec![Point::new(284.0, 150.0), stub, port],
        vec![Point::new(284.0, 250.0), stub, port],
    ];
    for (k, path) in arrivals.iter().enumerate() {
        space.commit_owned(path, Some(EdgeId(k as u32 + 1)));
    }
    let (edge, start) = (Some(EdgeId(9)), Point::new(40.0, 40.0));
    let exit = Some(delta(stub, port));
    let docks = [
        Dock {
            point: Point::new(40.0, 32.0),
            stub: start,
        },
        Dock { point: port, stub },
    ];
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let sealed = router.path(&space, edge, start, stub, None, exit);
    assert!(
        matches!(&sealed, Err(LayoutError::SearchExhausted(d))
            if d.code == "no-visibility-path" || d.code == PROBE_UNREACHABLE),
        "{sealed:?}"
    );
    // Within its docks, a search to another point of the trunk's line (a
    // corridor's waypoint) still may not run along it.
    let waypoint = Point::new(200.0, 200.0);
    let docked = |r: &mut Router, end: Point| r.at_docks(docks, |r| r.path(&space, edge, start, end, None, None));
    let p = docked(&mut router, waypoint).expect("the waypoint is reached across the line");
    let along = p.windows(2).any(|w| shared_length(w[0], w[1], Point::new(100.0, 200.0), port) > EPSILON);
    assert!(!along, "{p:?}");
    // At its own ports the route may run along their runs into the port
    // (the tracks that end there), never along the stubs' other runs.
    let path = router
        .at_docks(docks, |r| r.path(&space, edge, start, stub, None, exit))
        .expect("the trunk is open to the port's own connectors");
    let n = path.len();
    assert_eq!(path[n - 1], stub);
    assert!((path[n - 2].y - 200.0).abs() < EPSILON && path[n - 2].x < stub.x);
    assert!(router.docks.iter().all(Option::is_none));
}
#[test]
fn a_limited_search_charges_only_its_one_allowance() {
    let space = space(vec![Rect::new(150.0, -10.0, 20.0, 390.0)]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let total = router.remaining;
    let result = router.limited(3, |r| r.path(&space, None, Point::new(100.0, 40.0), Point::new(220.0, 40.0), None, None));
    let Err(LayoutError::SearchExhausted(d)) = result else {
        panic!("a local allowance is a search failure");
    };
    assert_eq!(d.code, "expansion-cap");
    assert_eq!(router.remaining, total - 3);
}
#[test]
fn a_staircase_crosses_on_a_free_track() {
    // Down from (40, 20) to (360, 380), with a block straddling the
    // middle track and a committed track at y = 260 on the left half:
    // a track below it would cross it on the way down.
    let mut space = space(vec![Rect::new(150.0, 180.0, 100.0, 40.0)]);
    space.commit(&[Point::new(0.0, 260.0), Point::new(200.0, 260.0)]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let down = Point::new(0.0, 1.0);
    let path = router
        .staircase(&space, None, Point::new(40.0, 20.0), Point::new(360.0, 380.0), Some(down), Some(down))
        .unwrap();
    assert_eq!(path.len(), 4);
    let y = path[1].y;
    assert!(!(180.0 - 8.0 + EPSILON..=220.0 + 8.0 - EPSILON).contains(&y), "{path:?}");
    assert!((y - 260.0).abs() >= 8.0 - EPSILON, "{path:?}");
    assert!(y < 260.0 && space.crossings(&path) == 0, "{path:?}");
    // Arriving heading away (rightwards to a target on the left), the
    // first move turns (a vertical one) instead of reversing the entry.
    let path = router
        .staircase(
            &space,
            None,
            Point::new(300.0, 20.0),
            Point::new(40.0, 120.0),
            Some(Point::new(1.0, 0.0)),
            None,
        )
        .unwrap();
    assert_eq!(path[1].x, 300.0, "{path:?}");
}
#[test]
fn a_capped_probe_never_fails_the_layout() {
    // A wall with its only gap far away: the detour needs many
    // expansions. Capped at 3, the probe reports no improvement (not an
    // exhausted budget) and returns what it did not use.
    let space = space(vec![Rect::new(150.0, -10.0, 20.0, 390.0)]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let total = router.remaining;
    let result = router.capped(3, |r| r.path(&space, None, Point::new(100.0, 40.0), Point::new(220.0, 40.0), None, None));
    assert!(matches!(result, Err(LayoutError::SearchExhausted(_))));
    assert_eq!(router.remaining, total - 3);
}
#[test]
fn only_the_trunk_sibling_may_share_a_trunk() {
    // Edge 1 and edge 2 leave one port at (10, 10) on a common trunk to
    // (50, 40); edge 3 runs along its first segment from elsewhere.
    let p = |x: f64, y: f64| Point::new(x, y);
    let trunk = [(EdgeId(1), (p(10.0, 10.0), p(50.0, 10.0))), (EdgeId(1), (p(50.0, 10.0), p(50.0, 40.0)))];
    let path = [p(10.0, 10.0), p(50.0, 10.0), p(50.0, 90.0)];
    let mut sibling = space(vec![]);
    sibling.commit_owned(&[p(10.0, 10.0), p(50.0, 10.0), p(50.0, 40.0)], Some(EdgeId(1)));
    let n = sibling.committed_len();
    assert!(sibling.clear_sharing(EdgeId(2), n, &path, &trunk));
    assert!(!sibling.clear(EdgeId(2), n, &path));
    let mut unrelated = space(vec![]);
    unrelated.commit_owned(&[p(0.0, 10.0), p(60.0, 10.0)], Some(EdgeId(3)));
    let n = unrelated.committed_len();
    assert!(!unrelated.clear_sharing(EdgeId(2), n, &path, &trunk));
}
#[test]
fn windowed_search_widens_to_the_whole_scope_for_far_detours() {
    // A wall with its only gap far from the endpoints.
    let space = space(vec![Rect::new(150.0, -10.0, 20.0, 390.0)]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let path = router
        .path(&space, None, Point::new(100.0, 40.0), Point::new(220.0, 40.0), None, None)
        .unwrap();
    assert_eq!(router.work.complete_searches, 1);
    assert!(path.iter().any(|p| p.y >= 380.0 - EPSILON));
    let mut tests = 0;
    assert!(path.windows(2).all(|p| !space.blocked(None, p[0], p[1], &mut tests)));
}
#[test]
fn search_detours_never_reverses_and_distinguishes_budgets() {
    let space = space(vec![Rect::new(80.0, 20.0, 40.0, 80.0)]);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let points = router
        .path(
            &space,
            None,
            Point::new(10.0, 60.0),
            Point::new(190.0, 60.0),
            Some(Point::new(1.0, 0.0)),
            Some(Point::new(1.0, 0.0)),
        )
        .unwrap();
    assert!(points.len() >= 4);
    assert!(points.windows(3).all(|w| !opposite(delta(w[0], w[1]), delta(w[1], w[2]))));
    let mut limited = Router::new(
        WorkBudget {
            grid_vertices: 4,
            ..Default::default()
        },
        8.0,
    );
    assert!(matches!(
        limited.path(&space, None, Point::new(10.0, 60.0), Point::new(190.0, 60.0), None, None),
        Err(LayoutError::SearchExhausted(_))
    ));
    router.remaining = 0;
    assert!(matches!(
        router.path(&space, None, Point::new(10.0, 60.0), Point::new(190.0, 60.0), None, None),
        Err(LayoutError::BudgetExhausted(_))
    ));
}
#[test]
fn an_edge_passes_its_own_marker_but_not_others() {
    let marker = Rect::new(90.0, 50.0, 20.0, 20.0);
    let space = RoutingSpace::new(Rect::new(0.0, 0.0, 200.0, 120.0), vec![(marker, Some(EdgeId(1)))]);
    let mut tests = 0;
    let (a, b) = (Point::new(10.0, 60.0), Point::new(190.0, 60.0));
    assert!(!space.blocked(Some(EdgeId(1)), a, b, &mut tests));
    assert!(space.blocked(Some(EdgeId(2)), a, b, &mut tests));
}
#[test]
fn an_edge_inside_an_open_group_never_touches_its_border() {
    // Edge 1 has both ends inside open group 0, whose box is r: like the
    // validator's boundary hits, the router keeps it off the border (it
    // once ran along a box's bottom, medium3's candidate 0).
    let r = Rect::new(50.0, 20.0, 100.0, 60.0);
    let mut inside = BTreeMap::new();
    inside.insert(
        (EdgeId(1), GroupId(0)),
        Ends {
            source: true,
            target: true,
            docked: false,
        },
    );
    let space = RoutingSpace::tagged(Rect::new(0.0, 0.0, 200.0, 120.0), vec![(r, Tag::Border(GroupId(0)))], inside);
    let mut tests = 0;
    let blocked = |a: (f64, f64), b: (f64, f64), tests: &mut usize| space.blocked(Some(EdgeId(1)), Point::new(a.0, a.1), Point::new(b.0, b.1), tests);
    // Reaching the bottom border (so a route can run along it) is blocked.
    assert!(blocked((100.0, 50.0), (100.0, 80.0), &mut tests));
    assert!(blocked((40.0, 50.0), (60.0, 50.0), &mut tests));
    // Inside, clear of the border: free.
    assert!(!blocked((100.0, 30.0), (100.0, 70.0), &mut tests));
}

#[test]
fn a_probe_failure_outlives_later_attempts() {
    use super::search::{eligible, keep_eligible};
    let failure = |code: &str| -> Result<(), LayoutError> { Err(LayoutError::SearchExhausted(Diagnostic::new(code, ""))) };
    let code = |r: Result<(), LayoutError>| match r {
        Ok(()) => "ok".to_owned(),
        Err(LayoutError::SearchExhausted(d) | LayoutError::BudgetExhausted(d)) => d.code,
        Err(e) => panic!("{e:?}"),
    };
    let probe = eligible(&failure(PROBE_UNREACHABLE));
    assert!(probe.is_some());
    // Only the probe's failure is carried: caps behave as without it.
    for other in ["no-visibility-path", "search-state-cap", "expansion-cap"] {
        assert!(eligible(&failure(other)).is_none(), "{other}");
    }
    assert!(eligible::<()>(&Ok(())).is_none());
    // A later exhausted grid reports the earlier eligible failure.
    assert_eq!(code(keep_eligible(probe.clone(), failure("no-visibility-path"))), PROBE_UNREACHABLE);
    // Successes, eligible failures and budget errors stand.
    assert_eq!(code(keep_eligible(probe.clone(), Ok(()))), "ok");
    assert_eq!(code(keep_eligible(probe.clone(), failure("search-state-cap"))), "search-state-cap");
    let budget = Err(LayoutError::BudgetExhausted(Diagnostic::new("route-search-budget", "")));
    assert_eq!(code(keep_eligible(probe, budget)), "route-search-budget");
    // Without an earlier eligible failure nothing changes.
    assert_eq!(code(keep_eligible(None, failure("no-visibility-path"))), "no-visibility-path");
}

/// A target sealed by four walls in a field of small obstacles (each adds
/// grid lines), and the same field with one wall open.
fn sealed_and_open() -> (RoutingSpace, RoutingSpace) {
    let mut obstacles: Vec<_> = (0..60)
        .map(|i| Rect::new(10.0 + 3.0 * f64::from(i), 300.0 + f64::from(i), 0.5, 0.5))
        .collect();
    obstacles.extend([
        Rect::new(280.0, 100.0, 80.0, 10.0),
        Rect::new(280.0, 190.0, 80.0, 10.0),
        Rect::new(280.0, 100.0, 10.0, 100.0),
        Rect::new(350.0, 100.0, 10.0, 100.0),
    ]);
    let closed = space(obstacles.clone());
    obstacles.pop();
    (closed, space(obstacles))
}

/// The target probe ends the search of a sealed target after 4,095
/// expansions, before an expansion cap, the state cap, the meter or the
/// grid's exhaustion (65,266 expansions without it) would. Its failure has
/// its own code (`PROBE_UNREACHABLE`), which callers answer like a cap; the
/// expansions it saves stay with later searches sharing the router.
#[test]
fn the_target_probe_ends_a_sealed_search_before_its_limits() {
    let (start, end) = (Point::new(25.0, 25.0), Point::new(320.0, 150.0));
    let (closed, open) = sealed_and_open();
    let wide = WorkBudget {
        search_expansions: 10_000_000,
        grid_vertices: 100_000_000,
        ..Default::default()
    };
    // Each search's error code (or path length), with the router's expanded
    // and remaining counts after it.
    let run = |budget: WorkBudget, meter: Option<u64>, spaces: &[&RoutingSpace]| {
        let mut router = Router::new(budget, 8.0);
        let meter = meter.map(|l| std::sync::Arc::new(crate::meter::Meter::new(Some(l))));
        crate::meter::scope(meter, || {
            spaces
                .iter()
                .map(|s| {
                    let outcome = match router.search(s, None, s.region, start, end, None, None) {
                        Ok(path) => format!("path of {}", path.len()),
                        Err(LayoutError::BudgetExhausted(d) | LayoutError::SearchExhausted(d) | LayoutError::WorkLimit(d)) => d.code,
                        Err(e) => panic!("unexpected {e:?}"),
                    };
                    (outcome, router.expanded, router.remaining)
                })
                .collect::<Vec<_>>()
        })
    };
    let one = |code: &str, expanded: usize, remaining: usize| (code.to_owned(), expanded, remaining);
    let limited = |search_expansions| WorkBudget { search_expansions, ..wide };
    let probed = |remaining| one(PROBE_UNREACHABLE, 4095, remaining);
    // Without the probe: route-search-budget after 5,000 expansions.
    assert_eq!(run(limited(5000), None, &[&closed]), [probed(905)]);
    let capped = WorkBudget {
        grid_vertices: 15_000,
        ..wide
    };
    // Without the probe: search-state-cap after 9,735.
    assert_eq!(run(capped, None, &[&closed]), [probed(9_995_905)]);
    // Without the probe: work-limit after 4,096 (the meter is charged per
    // 256 expansions at routing's weight of 3, 3,840 by the probe).
    assert_eq!(run(wide, Some(12_000), &[&closed]), [probed(9_995_905)]);
    // An open search after it needs 1,336 expansions, which a 66,000
    // budget still has (without the probe, the sealed search would have
    // left it too few and it failed).
    assert_eq!(
        run(wide, None, &[&closed, &open]),
        [probed(9_995_905), one("path of 4", 5_431, 9_994_569)]
    );
    assert_eq!(
        run(limited(66_000), None, &[&closed, &open]),
        [probed(61_905), one("path of 4", 5_431, 60_569)]
    );
}
#[test]
fn a_released_router_keeps_its_counters_and_searches_alike() {
    let space = space(vec![Rect::new(80.0, 20.0, 40.0, 80.0)]);
    let search = |r: &mut Router| r.path(&space, None, Point::new(10.0, 60.0), Point::new(190.0, 60.0), None, None);
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let first = search(&mut router).unwrap();
    assert!(router.scratch_capacity() > 0);
    let counters = |r: &Router| {
        (
            r.remaining,
            r.probes,
            r.expanded,
            r.work.sparse_searches + r.work.complete_searches,
            r.work.obstacle_tests,
            r.work.peak_grid_vertices,
        )
    };
    let before = counters(&router);
    assert!(before.2 > 0);
    router.release_scratch();
    assert_eq!(router.scratch_capacity(), 0);
    assert_eq!(counters(&router), before);
    // A later search allocates its tables anew and finds the same path.
    assert_eq!(search(&mut router).unwrap(), first);
}

/// A corner between two long runs is no reversal (`opposite`): the first
/// run's ends differ across its axis by a rounding step, which a dot product
/// weighs with the second run's length. The corner is one of `huge2`'s, in a
/// drawing 33,000 px high. Going back along either run is a reversal.
#[test]
fn a_corner_between_long_runs_is_no_reversal() {
    let a = Point::new(16265.8916015625, 33172.63603896107);
    let b = Point::new(20293.97957710598, 33172.63603896108);
    let c = Point::new(20293.97957710598, 15503.73027435063);
    assert!(delta(a, b).y * delta(b, c).y < -EPSILON);
    assert!(!opposite(delta(a, b), delta(b, c)));
    assert!(!opposite(delta(c, b), delta(b, a)));
    assert!(opposite(delta(a, b), delta(b, a)));
    assert!(opposite(delta(b, c), delta(c, b)));
    // A unit direction against a step, as the search asks.
    assert!(opposite(Point::new(1.0, 0.0), Point::new(-8.0, 0.0)));
    assert!(!opposite(Point::new(1.0, 0.0), Point::new(0.0, -8.0)));
    assert!(!opposite(Point::new(1.0, 0.0), Point::new(8.0, 0.0)));
}

#[test]
fn crossings_by_owner_skip_a_hidden_route() {
    let mut space = space(vec![]);
    let p = Point::new;
    // A zigzag that crosses the vertical line at x = 100 twice.
    space.commit_owned(&[p(50.0, 10.0), p(150.0, 10.0), p(150.0, 30.0), p(50.0, 30.0)], Some(EdgeId(1)));
    space.commit_owned(&[p(10.0, 50.0), p(200.0, 50.0)], Some(EdgeId(2)));
    let probe = [p(100.0, 0.0), p(100.0, 60.0)];
    let crossed = space.crossed(&probe);
    assert_eq!((crossed[&Some(EdgeId(1))], crossed[&Some(EdgeId(2))]), (2, 1));
    let hidden = space.hide_owned(EdgeId(1));
    assert_eq!(space.crossed(&probe).into_iter().collect::<Vec<_>>(), [(Some(EdgeId(2)), 1)]);
    assert_eq!(space.crossings(&probe), 1);
    space.unhide(&hidden);
    assert_eq!(space.crossings(&probe), 3);
}

#[test]
fn a_hidden_route_stays_hidden_in_the_index_and_after_a_second_hide() {
    let mut space = space(vec![]);
    let p = Point::new;
    // Enough tracks that queries go through the index, not the tail scan.
    for k in 0..40 {
        let y = 100.0 + f64::from(k);
        space.commit_owned(&[p(300.0, y), p(310.0, y)], Some(EdgeId(3)));
    }
    space.commit_owned(&[p(50.0, 10.0), p(150.0, 10.0)], Some(EdgeId(1)));
    let probe = [p(100.0, 0.0), p(100.0, 60.0)];
    let along = [p(60.0, 10.0), p(140.0, 10.0)];
    for _ in 0..2 {
        assert_eq!(space.crossings(&probe), 1);
    }
    let old = space.hide_owned(EdgeId(1));
    assert_eq!(space.crossings(&probe), 0);
    assert!(space.clear(EdgeId(2), space.committed_len(), &along));
    // A reroute taken: its new tracks, then a second attempt that fails
    // must bring back the new tracks only.
    space.commit_owned(&[p(50.0, 30.0), p(150.0, 30.0)], Some(EdgeId(1)));
    let new = space.hide_owned(EdgeId(1));
    assert_eq!(new.len(), 1);
    space.unhide(&new);
    assert_eq!(space.crossings(&probe), 1);
    assert!(space.clear(EdgeId(2), space.committed_len(), &along));
    space.unhide(&old);
    assert_eq!(space.crossings(&probe), 2);
}

/// A greedy search (a grid of more than `GREEDY_CELLS`) that may not
/// reopen states (`Router::reopen`, the grid placement's) expands fewer of
/// them than one that does, and still finds a clear route: cells on a
/// lattice with routes along its gaps, which the route must cross.
#[test]
fn a_greedy_search_without_reopening_expands_less() {
    let mut obstacles = vec![];
    for i in 0..5 {
        for j in 0..5 {
            obstacles.push((Rect::new(40.0 + 200.0 * f64::from(i), 40.0 + 200.0 * f64::from(j), 120.0, 120.0), None));
        }
    }
    let mut space = RoutingSpace::new(Rect::new(0.0, 0.0, 1040.0, 1040.0), obstacles);
    // A fixed pseudo-random sequence of runs in the gaps.
    let mut s = 7_u64;
    let mut next = |m: f64| {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (s >> 11) as f64 / (1_u64 << 53) as f64 * m
    };
    for _ in 0..80 {
        let off = 170.0 + 200.0 * f64::from(next(5.0) as u8) + next(60.0) - 200.0;
        let off = if off < 0.0 { off + 200.0 } else { off };
        let (a, len) = (next(1040.0), 200.0 + next(600.0));
        if next(1.0) < 0.5 {
            space.commit(&[Point::new(off, a), Point::new(off, (a + len).min(1039.0))]);
        } else {
            space.commit(&[Point::new(a, off), Point::new((a + len).min(1039.0), off)]);
        }
    }
    let (start, end) = (Point::new(100.0, 165.0), Point::new(900.0, 835.0));
    let run = |reopen| {
        let mut router = Router::new(WorkBudget::default(), 8.0);
        router.reopen = reopen;
        let path = router.search(&space, Some(EdgeId(0)), space.region, start, end, None, None).unwrap();
        assert!(space.clear(EdgeId(0), space.committed_len(), &path), "{path:?}");
        (router.expanded, router.work.peak_grid_vertices)
    };
    let (open, closed) = (run(true), run(false));
    assert!(open.1 > 10_000, "a greedy search: {open:?}");
    assert!(closed.0 < open.0, "{closed:?} against {open:?}");
}
#[test]
fn a_search_keeps_a_separation_beside_another_routes_track() {
    // The two L-shaped routes from (60, 20) to (140, 380) are equally long
    // and bend once. Another route's track 0.8 beside one of their
    // verticals (from y = 50 to 350) decides the tie: the search takes the
    // other L, whichever side the track is on. The searched edge's own
    // track does not count.
    let p = |x: f64, y: f64| Point::new(x, y);
    let (start, end) = (p(60.0, 20.0), p(140.0, 380.0));
    let (left, right) = (vec![start, p(60.0, 380.0), end], vec![start, p(140.0, 20.0), end]);
    for (x, other) in [(60.8, &right), (139.2, &left)] {
        let mut space = space(vec![]);
        space.commit_owned(&[p(x, 50.0), p(x, 350.0)], Some(EdgeId(1)));
        let mut router = Router::new(WorkBudget::default(), 8.0);
        let path = router.search(&space, Some(EdgeId(2)), space.region, start, end, None, None).unwrap();
        assert_eq!(&path, other, "track at x = {x}");
    }
}
#[test]
fn a_direct_route_keeps_a_separation_beside_another_routes_track() {
    // Edge 1's track runs down x = 100. With a separation of 4, a run of
    // edge 2 1 beside it crowds it; 4 beside it, edge 1's own run, a run of
    // a trunk's owner, a track past the first `committed` and any run
    // without a separation do not. The direct route refuses a crowding run.
    let p = |x: f64, y: f64| Point::new(x, y);
    let mut space = space(vec![]);
    space.commit_owned(&[p(100.0, 50.0), p(100.0, 350.0)], Some(EdgeId(1)));
    let n = space.committed_len();
    let crowds = |space: &RoutingSpace, edge: u32, x: f64, committed: usize, trunks: &[(EdgeId, (Point, Point))]| {
        space.crowds(Some(EdgeId(edge)), committed, p(x, 0.0), p(x, 400.0), trunks)
    };
    let mut router = Router::new(WorkBudget::default(), 8.0);
    let (start, end) = (p(101.0, 0.0), p(101.0, 400.0));
    assert!(!crowds(&space, 2, 101.0, n, &[]));
    assert_eq!(router.direct(&space, Some(EdgeId(2)), start, end, None, None), Some(vec![start, end]));
    space.separation = 4.0;
    assert!(crowds(&space, 2, 101.0, n, &[]));
    assert!(crowds(&space, 2, 97.0, n, &[]));
    assert_eq!(router.direct(&space, Some(EdgeId(2)), start, end, None, None), None);
    assert!(!crowds(&space, 2, 104.0, n, &[]));
    assert!(!crowds(&space, 1, 101.0, n, &[]));
    assert!(!crowds(&space, 2, 101.0, 0, &[]));
    assert!(!crowds(&space, 2, 101.0, n, &[(EdgeId(1), (p(100.0, 50.0), p(100.0, 60.0)))]));
}

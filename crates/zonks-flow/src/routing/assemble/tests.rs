use super::replaces;
#[test]
fn planned_pieces_veto_only_crossing_trades() {
    // Saves a committed crossing but crosses three planned pieces.
    assert!(!replaces((1, (0, 0), 4), (0, (3, 0), 2)));
    // Saves it counting the planned pieces too.
    assert!(replaces((2, (1, 0), 4), (0, (1, 0), 4)));
    // Trades a committed crossing for a pending one: no saving.
    assert!(!replaces((1, (0, 0), 4), (0, (1, 0), 2)));
    // Only saves bends: at as many planned crossings, never at more.
    assert!(replaces((2, (2, 0), 4), (2, (2, 0), 2)));
    assert!(!replaces((2, (0, 0), 4), (2, (2, 0), 2)));
    // Never more committed crossings, never equal without fewer bends.
    assert!(!replaces((0, (0, 0), 4), (1, (0, 0), 0)));
    assert!(!replaces((1, (0, 0), 2), (1, (0, 0), 2)));
}

#[test]
fn saving_bends_preserves_the_order_of_a_port_fan() {
    assert!(!replaces((0, (2, 0), 4), (0, (2, 2), 2)));
    assert!(replaces((0, (2, 0), 4), (0, (2, 0), 2)));
}

#[test]
fn a_partial_lane_is_pending_as_its_planned_pieces_and_their_runs() {
    use super::*;
    let p = Point::new;
    let piece = |a: Point, b: Point| Some(vec![a, b]);
    let slots = Slots {
        pieces: vec![
            (p(0.0, 0.0), p(10.0, 10.0), piece(p(0.0, 0.0), p(10.0, 10.0))),
            (p(10.0, 20.0), p(20.0, 30.0), piece(p(10.0, 20.0), p(20.0, 30.0))),
            (p(20.0, 40.0), p(30.0, 50.0), None),
            (p(30.0, 60.0), p(40.0, 70.0), piece(p(30.0, 60.0), p(40.0, 70.0))),
        ],
        reversed: false,
        direction: Direction::Down,
        carrier: None,
    };
    // The first two pieces joined by their run; the missing one splits.
    assert_eq!(
        slots.planned(),
        vec![
            vec![p(0.0, 0.0), p(10.0, 10.0), p(10.0, 20.0), p(20.0, 30.0)],
            vec![p(30.0, 60.0), p(40.0, 70.0)]
        ]
    );
}

#[test]
fn a_label_chain_keeps_its_planned_lane_without_searching() {
    use super::*;
    let edge = EdgeId(0);
    let scope = ScopeId(0);
    let p = Point::new;
    let label = LabelReservation::new(edge, scope, Rect::new(45.0, 55.0, 20.0, 10.0), 5.0);
    let a = route::Dock {
        point: p(5.0, 60.0),
        stub: p(10.0, 60.0),
    };
    let b = route::Dock {
        point: p(190.0, 60.0),
        stub: p(185.0, 60.0),
    };
    // The leg to the carrier is straight; the leg from it goes around a box.
    let lane = LabelParts {
        parts: vec![
            vec![a.stub, label.carrier_start],
            vec![label.carrier_end, p(80.0, 60.0), p(80.0, 25.0), p(160.0, 25.0), p(160.0, 60.0), b.stub],
        ],
        trunks: vec![],
        chain: true,
        slots: None,
    };
    let mut space = RoutingSpace::new(Rect::new(0.0, 0.0, 200.0, 120.0), vec![(Rect::new(100.0, 40.0, 40.0, 40.0), None)]);
    let mut router = Router::new(
        WorkBudget {
            search_expansions: 10,
            ..Default::default()
        },
        5.0,
    );
    let mut methods = RoutingMethods::default();
    let path = labeled(&mut router, &mut space, edge, scope, 0, a, b, &label, Some(&lane), &mut methods).unwrap();
    assert_eq!(path, lane.parts.concat());
    assert_eq!(methods.label_chain, 1);
    assert_eq!(space.committed_len(), 0);
    assert_eq!(router.expanded, 0);
}

#[test]
fn a_partial_lane_keeps_its_planned_piece_and_searches_the_missing_one() {
    use super::*;
    let p = Point::new;
    // Flow down; the first piece jogs from column 10 to 50 above a box,
    // the second (missing) must go around the box from 50 to 90.
    let planned = vec![p(10.0, 0.0), p(10.0, 10.0), p(50.0, 10.0), p(50.0, 20.0)];
    let slots = Slots {
        pieces: vec![
            (p(10.0, 0.0), p(50.0, 20.0), Some(planned.clone())),
            (p(50.0, 60.0), p(90.0, 100.0), None),
        ],
        reversed: false,
        direction: Direction::Down,
        carrier: None,
    };
    let space = RoutingSpace::new(Rect::new(0.0, 0.0, 120.0, 120.0), vec![(Rect::new(60.0, 70.0, 20.0, 10.0), None)]);
    let mut router = Router::new(WorkBudget::default(), 5.0);
    let parts = slots.parts(&mut router, &space, EdgeId(0)).unwrap().unwrap();
    let [path] = &parts[..] else { panic!() };
    assert_eq!(path[..3], planned[..3]);
    assert_eq!((path[0], *path.last().unwrap()), (p(10.0, 0.0), p(90.0, 100.0)));
    assert!(space.clear(EdgeId(0), 0, path));
    // The run between the pieces stays on the planned column.
    assert!(path.iter().any(|q| q.x == 50.0 && q.y >= 60.0));
    // A search that exhausts the whole budget fails the lane with it (like
    // `corridor_legs`), never as a lane rejected for its geometry. A bar
    // across the missing piece's way leaves it no direct route.
    let space = RoutingSpace::new(Rect::new(0.0, 0.0, 120.0, 120.0), vec![(Rect::new(30.0, 75.0, 80.0, 10.0), None)]);
    let mut router = Router::new(
        WorkBudget {
            search_expansions: 1,
            ..WorkBudget::default()
        },
        5.0,
    );
    let result = slots.parts(&mut router, &space, EdgeId(0));
    assert!(matches!(result, Err(LayoutError::BudgetExhausted(_))), "{result:?}");
    // A search that fails for its geometry (here an end inside a box)
    // still only rejects the lane.
    let space = RoutingSpace::new(Rect::new(0.0, 0.0, 120.0, 120.0), vec![(Rect::new(80.0, 90.0, 20.0, 20.0), None)]);
    let mut router = Router::new(WorkBudget::default(), 5.0);
    assert!(matches!(slots.parts(&mut router, &space, EdgeId(0)), Ok(None)));
}

/// `reroute_crossed_twice` on two hand-made routes.
mod reroute {
    use super::super::*;

    /// Edge 1 runs straight down at x = 100; edge 2 leaves and enters on the
    /// left of it and loops around it, crossing it twice.
    fn crossed_twice(obstacles: Vec<(Rect, Option<EdgeId>)>) -> (RoutingSpace, Vec<Routed>) {
        let p = Point::new;
        let dock = |point, stub| route::Dock { point, stub };
        let a = vec![p(100.0, 5.0), p(100.0, 195.0)];
        let b = vec![p(10.0, 50.0), p(150.0, 50.0), p(150.0, 150.0), p(10.0, 150.0)];
        let mut space = RoutingSpace::new(Rect::new(0.0, 0.0, 200.0, 200.0), obstacles);
        space.commit_owned(&a, Some(EdgeId(1)));
        space.commit_owned(&b, Some(EdgeId(2)));
        let routed = vec![
            (
                EdgeId(1),
                vec![(ScopeId(0), [dock(a[0], p(100.0, 10.0)), dock(a[1], p(100.0, 190.0))], a)],
            ),
            (EdgeId(2), vec![(ScopeId(0), [dock(b[0], p(20.0, 50.0)), dock(b[3], p(20.0, 150.0))], b)]),
        ];
        (space, routed)
    }

    fn reroute(space: RoutingSpace, routed: &mut [Routed], reservations: &BTreeMap<EdgeId, LabelReservation>) -> (RoutingSpace, RoutingMethods) {
        reroute_in(Placement::Layered, space, routed, reservations)
    }

    fn reroute_in(
        placement: Placement,
        space: RoutingSpace,
        routed: &mut [Routed],
        reservations: &BTreeMap<EdgeId, LabelReservation>,
    ) -> (RoutingSpace, RoutingMethods) {
        let mut spaces = BTreeMap::from([(ScopeId(0), space)]);
        let mut router = Router::new(WorkBudget::default(), 5.0);
        let mut methods = RoutingMethods::default();
        reroute_crossed_twice(reservations, placement, &mut spaces, &mut router, routed, &mut methods);
        (spaces.remove(&ScopeId(0)).unwrap(), methods)
    }

    #[test]
    fn a_route_crossing_another_twice_is_rerouted() {
        let (space, mut routed) = crossed_twice(vec![]);
        let (space, methods) = reroute(space, &mut routed, &BTreeMap::new());
        assert_eq!(methods.rerouted, 1);
        let b = &routed[1].1[0].2;
        assert_eq!((b[0], *b.last().unwrap()), (Point::new(10.0, 50.0), Point::new(10.0, 150.0)));
        assert_eq!(space.crossings(b), 0);
        // The old loop's tracks are gone: a line through its far side meets
        // only the new route's (none there).
        let probe = [Point::new(140.0, 100.0), Point::new(160.0, 100.0)];
        assert_eq!(space.crossings(&probe), 0);
    }

    /// A box left of edge 2's loop between its ends, and one right of the
    /// loop: searched alone, each route takes the way along the box and
    /// crosses the other twice again.
    fn boxed() -> (RoutingSpace, Vec<Routed>) {
        crossed_twice(vec![
            (Rect::new(-10.0, 60.0, 140.0, 80.0), None),
            (Rect::new(165.0, -10.0, 45.0, 220.0), None),
        ])
    }

    #[test]
    fn a_pair_that_single_reroutes_leave_crossed_is_parted_jointly() {
        let (space, mut routed) = boxed();
        let probe = [Point::new(140.0, 100.0), Point::new(160.0, 100.0)];
        assert_eq!(space.crossings(&probe), 1);
        let (space, methods) = reroute(space, &mut routed, &BTreeMap::new());
        // Edge 2 alone hugs the box; edge 1 then passes outside its loop.
        assert_eq!(methods.rerouted, 2);
        for (_, parts) in &routed {
            assert_eq!(space.crossings(&parts[0].2), 0, "{:?}", parts[0].2);
        }
        assert!(routed[1].1[0].2.iter().all(|q| q.x <= 130.0), "{:?}", routed[1].1[0].2);
        // The old loop's tracks are gone.
        assert_eq!(space.crossings(&probe), 0);
    }

    #[test]
    fn a_pair_without_new_routes_keeps_its_routes_and_tracks() {
        // A probe budget too small for any search.
        let (space, mut routed) = boxed();
        let before: Vec<_> = routed.iter().map(|r| r.1[0].2.clone()).collect();
        let mut spaces = BTreeMap::from([(ScopeId(0), space)]);
        let mut router = Router::new(
            WorkBudget {
                search_expansions: 50,
                ..WorkBudget::default()
            },
            5.0,
        );
        let mut methods = RoutingMethods::default();
        reroute_crossed_twice(&BTreeMap::new(), Placement::Layered, &mut spaces, &mut router, &mut routed, &mut methods);
        let space = &spaces[&ScopeId(0)];
        assert_eq!(methods.rerouted, 0);
        assert_eq!(routed.iter().map(|r| r.1[0].2.clone()).collect::<Vec<_>>(), before);
        assert_eq!(space.crossings(&[Point::new(140.0, 100.0), Point::new(160.0, 100.0)]), 1);
        assert_eq!(space.crossed(&routed[1].1[0].2)[&Some(EdgeId(1))], 2);
    }

    #[test]
    fn a_labeled_segment_keeps_its_route() {
        // Edge 2's carrier on its loop's far side: only edge 1 is searched
        // again alone, and the pair jointly through that carrier; every
        // search crosses the other route twice again.
        let envelope = Rect::new(140.0, 90.0, 20.0, 20.0);
        let label = LabelReservation::new(EdgeId(2), ScopeId(0), envelope, 5.0).directed(Direction::Down, 5.0);
        let (space, mut routed) = crossed_twice(vec![(envelope.inflate(5.0), None)]);
        let before = routed[1].1[0].2.clone();
        let (space, methods) = reroute(space, &mut routed, &BTreeMap::from([(EdgeId(2), label)]));
        assert_eq!(methods.rerouted, 0);
        assert_eq!(routed[1].1[0].2, before);
        assert_eq!(space.crossed(&before)[&Some(EdgeId(1))], 2);
    }

    /// Edges 1 and 2 leave at the top (x = 100 and 140) and arrive at the
    /// bottom further left (x = 20 and 60), labeled or not. Edge 1 turns low
    /// (at its target stub or carrier), edge 2 high (at its source stub):
    /// each crosses the other once. Searched alone, each meets the other's
    /// turn where it is: only the opposite order, 1 high and 2 low, parts
    /// them.
    fn jogs_crossed(labeled: bool) -> (RoutingSpace, Vec<Routed>, BTreeMap<EdgeId, LabelReservation>) {
        let p = Point::new;
        let dock = |point, stub| route::Dock { point, stub };
        let c = 5.0;
        let envelopes = [
            (EdgeId(1), Rect::new(10.0, 150.0, 20.0, 20.0)),
            (EdgeId(2), Rect::new(50.0, 150.0, 20.0, 20.0)),
        ];
        let reservations: BTreeMap<_, _> = (envelopes.iter())
            .filter(|_| labeled)
            .map(|&(e, r)| (e, LabelReservation::new(e, ScopeId(0), r, c).directed(Direction::Down, c)))
            .collect();
        let low = reservations.get(&EdgeId(1)).map_or(190.0, |l| l.carrier_start.y);
        let a = vec![p(100.0, 0.0), p(100.0, low), p(20.0, low), p(20.0, 200.0)];
        let b = vec![p(140.0, 0.0), p(140.0, 10.0), p(60.0, 10.0), p(60.0, 200.0)];
        // The nodes' sides: no route passes above the sources or below the
        // targets.
        let sides = [Rect::new(-10.0, -10.0, 220.0, 15.0), Rect::new(-10.0, 195.0, 220.0, 15.0)];
        let labels = reservations.values().map(|l| l.envelope.inflate(c));
        let obstacles = sides.into_iter().chain(labels).map(|r| (r, None)).collect();
        let mut space = RoutingSpace::new(Rect::new(0.0, 0.0, 200.0, 200.0), obstacles);
        space.commit_owned(&a, Some(EdgeId(1)));
        space.commit_owned(&b, Some(EdgeId(2)));
        let routed = vec![
            (
                EdgeId(1),
                vec![(ScopeId(0), [dock(a[0], p(100.0, 10.0)), dock(p(20.0, 200.0), p(20.0, 190.0))], a)],
            ),
            (
                EdgeId(2),
                vec![(ScopeId(0), [dock(b[0], p(140.0, 10.0)), dock(p(60.0, 200.0), p(60.0, 190.0))], b)],
            ),
        ];
        (space, routed, reservations)
    }

    /// Authored cells make only the joint reroute's first attempt (the
    /// crossed stretches, the later segment first); this pair parts only in
    /// a later one, so it keeps its routes there.
    #[test]
    fn authored_cells_try_only_the_first_joint_reroute() {
        let (space, mut routed, reservations) = jogs_crossed(false);
        let old: Vec<Vec<Point>> = routed.iter().map(|r| r.1[0].2.clone()).collect();
        let (space, methods) = reroute_in(Placement::Cells, space, &mut routed, &reservations);
        assert_eq!(methods.rerouted, 0);
        assert!(routed.iter().zip(&old).all(|(r, o)| r.1[0].2 == *o));
        assert_eq!(space.crossed(&routed[1].1[0].2)[&Some(EdgeId(1))], 2);
    }

    #[test]
    fn a_pair_whose_single_reroutes_fail_is_searched_again_jointly() {
        let (space, mut routed, reservations) = jogs_crossed(false);
        assert_eq!(space.crossed(&routed[1].1[0].2)[&Some(EdgeId(1))], 2);
        let (space, methods) = reroute(space, &mut routed, &reservations);
        // Both routes replaced, in one consistent order: 1 high, 2 low.
        assert_eq!(methods.rerouted, 2);
        let (a, b) = (&routed[0].1[0].2, &routed[1].1[0].2);
        assert_eq!(space.crossings(a), 0);
        assert_eq!(space.crossings(b), 0);
        assert!(a.iter().any(|q| q.x == 20.0 && q.y == 10.0), "{a:?}");
        assert!(b.iter().any(|q| q.x == 140.0 && q.y == 190.0), "{b:?}");
        // The old routes' tracks are gone.
        let probe = [Point::new(110.0, 150.0), Point::new(90.0, 150.0)];
        assert_eq!(space.crossings(&probe), 0);
    }

    #[test]
    fn a_labeled_pair_is_searched_again_jointly_through_its_carriers() {
        let (space, mut routed, reservations) = jogs_crossed(true);
        assert_eq!(space.crossed(&routed[1].1[0].2)[&Some(EdgeId(1))], 2);
        let (space, methods) = reroute(space, &mut routed, &reservations);
        assert_eq!(methods.rerouted, 2);
        for (edge, parts) in &routed {
            let path = &parts[0].2;
            assert_eq!(space.crossings(path), 0, "{path:?}");
            // Each still runs down through its carrier.
            let label = &reservations[edge];
            let through = |w: &[Point]| {
                let x = label.carrier_start.x;
                w[0].x == x && w[1].x == x && w[0].y <= label.carrier_start.y && w[1].y >= label.carrier_end.y
            };
            assert!(path.windows(2).any(through), "{path:?}");
        }
        assert!(routed[0].1[0].2.iter().any(|q| q.x == 20.0 && q.y == 10.0));
    }
}

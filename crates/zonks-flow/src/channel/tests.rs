use super::*;
fn connector(key: usize, s: f64, t: f64) -> Connector<usize> {
    Connector {
        key,
        start: Point::new(s, 0.0),
        end: Point::new(t, 100.0),
    }
}
fn crossings(paths: &BTreeMap<usize, Vec<Point>>) -> usize {
    let all: Vec<_> = paths.values().collect();
    let mut total = 0;
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            for p in a.windows(2) {
                for q in b.windows(2) {
                    total += usize::from(crate::route::proper_crossing(p[0], p[1], q[0], q[1]));
                    assert!(crate::route::shared_length(p[0], p[1], q[0], q[1]) <= EPSILON);
                }
            }
        }
    }
    total
}
#[test]
fn fan_in_and_fan_out_tracks_do_not_cross() {
    let fan_in: Vec<_> = (0..12).map(|i| connector(i, i as f64 * 100.0, 500.0 + i as f64 * 10.0)).collect();
    let paths = plan(Direction::Down, &fan_in, (0.0, 100.0), &[], 8.0);
    assert_eq!(paths.len(), 12);
    assert_eq!(crossings(&paths), 0);
    let fan_out: Vec<_> = (0..5).map(|i| connector(i, 200.0 + i as f64 * 10.0, i as f64 * 100.0)).collect();
    let paths = plan(Direction::Down, &fan_out, (0.0, 100.0), &[], 8.0);
    assert_eq!(crossings(&paths), 0);
}
#[test]
fn short_pieces_at_a_carrier_turn_at_its_end() {
    // Captures 95 and 487: a label's carrier off its link's line, one
    // clearance from the band's edge. The exit piece leaves the carrier
    // end (100, 32) for the stub (60, 40) and turns right at the
    // carrier's end; the entry piece reaches the carrier end (110, 8)
    // from the stub (100, 0), whose line runs into its own label beyond
    // that end, and turns at the carrier's end too.
    let label = |y: f64| Rect::new(95.0, y, 30.0, 16.0);
    let exit = Connector {
        key: 0,
        start: Point::new(100.0, 32.0),
        end: Point::new(60.0, 40.0),
    };
    let paths = plan(Direction::Down, &[exit], (0.0, 40.0), &[label(16.0)], 8.0);
    assert_eq!(paths[&0], vec![Point::new(100.0, 32.0), Point::new(60.0, 32.0), Point::new(60.0, 40.0)]);
    let entry = Connector {
        key: 1,
        start: Point::new(100.0, 0.0),
        end: Point::new(110.0, 8.0),
    };
    let paths = plan(Direction::Down, &[entry], (0.0, 50.0), &[label(8.0)], 8.0);
    assert_eq!(paths[&1], vec![Point::new(100.0, 0.0), Point::new(100.0, 8.0), Point::new(110.0, 8.0)]);
}
#[test]
fn the_tight_plan_counts_connectors_after_the_shared_line_check() {
    // Settled at half a clearance, three hyper-segments keep a track
    // where two (of two connectors each) did at a clearance, but the
    // shared-line check then leaves three connectors against four.
    let connectors = connectors(&[
        [110.0, 0.0, 80.0, 24.0],
        [120.0, 0.0, 90.0, 24.0],
        [120.0, 0.0, 60.0, 60.0],
        [20.0, 0.0, 40.0, 60.0],
        [80.0, 0.0, 40.0, 36.0],
        [110.0, 0.0, 0.0, 60.0],
    ]);
    let labels = [Rect::new(65.0, 24.0, 10.0, 12.0), Rect::new(75.0, 36.0, 10.0, 12.0)];
    let paths = plan(Direction::Down, &connectors, (0.0, 60.0), &labels, 8.0);
    let keys: Vec<_> = paths.keys().copied().collect();
    assert_eq!(keys, [0, 1, 2, 5], "{paths:?}");
}
#[test]
fn plans_compare_by_connectors_not_hyper_segments() {
    // One merged departure of three connectors against two planned
    // alone: the plan with more connectors wins, crossings equal.
    let path = |x: f64| vec![Point::new(x, 0.0), Point::new(x, 10.0)];
    let merged: BTreeMap<usize, Vec<Point>> = (0..3).map(|k| (k, path(0.0))).collect();
    let apart: BTreeMap<usize, Vec<Point>> = (3..5).map(|k| (k, path(k as f64 * 20.0))).collect();
    assert!(improves(&merged, &apart));
    assert!(!improves(&apart, &merged));
}
#[test]
fn a_narrow_range_holds_its_levels_at_the_least_spacing() {
    // Capture 487: three entry pieces reach the near ends of three
    // labels (along 24 to 44) from above the band. Their range (8 to 16)
    // holds two tracks a clearance apart, but the middle piece overlaps
    // both others: its neighbours keep half a clearance from it.
    let pieces = [(89.0, 160.0), (129.0, 249.0), (169.0, 335.0)];
    let connectors: Vec<_> = pieces
        .iter()
        .enumerate()
        .map(|(key, &(s, t))| Connector {
            key,
            start: Point::new(s, -12.0),
            end: Point::new(t, 24.0),
        })
        .collect();
    let labels: Vec<_> = pieces.iter().map(|&(_, t)| Rect::new(t - 10.0, 24.0, 20.0, 20.0)).collect();
    let paths = plan(Direction::Down, &connectors, (0.0, 60.0), &labels, 8.0);
    assert_eq!(paths.len(), 3, "{paths:?}");
    crossings(&paths);
    for path in paths.values() {
        assert!(path[1].y >= 8.0 - EPSILON && path[1].y <= 16.0 + EPSILON, "{paths:?}");
    }
}
/// Connectors from `[sx, sy, tx, ty]`, keyed by index.
fn connectors(pieces: &[[f64; 4]]) -> Vec<Connector<usize>> {
    pieces
        .iter()
        .enumerate()
        .map(|(key, &[sx, sy, tx, ty])| Connector {
            key,
            start: Point::new(sx, sy),
            end: Point::new(tx, ty),
        })
        .collect()
}
#[test]
fn a_staircase_demands_a_level_per_step() {
    // Capture 344: four connectors into one node's side, each
    // overlapping only its neighbours (clique number 2), each ordered
    // after the last; a straight one needs no level.
    let ports = [(509.5, 553.6), (412.0, 503.2), (250.0, 452.8), (48.0, 402.4), (600.0, 600.0)];
    assert_eq!(demand(&ports, 8.0), 4);
    let connectors: Vec<_> = ports.iter().enumerate().map(|(key, &(s, t))| connector(key, s, t)).collect();
    let band = (0.0, (4 + 1) as f64 * 8.0 * TRACK_SPACING);
    let paths = plan(Direction::Down, &connectors, band, &[], 8.0);
    assert_eq!(paths.len(), 5, "{paths:?}");
}
#[test]
fn disjoint_ranges_order_tracks_chained_between_them() {
    // A's upper vertical (cross 0) and B's lower one (cross 300) pass
    // labels at along 40 to 60: A's track must run above them, B's
    // below. C overlaps both (B within a clearance), and ties order B,
    // C, A: the chain puts B before A. The exact orders keep A before B.
    let connectors = connectors(&[[190.0, 0.0, 300.0, 100.0], [-50.0, 0.0, 185.0, 100.0], [0.0, 0.0, 100.0, 100.0]]);
    let labels = [Rect::new(-5.0, 40.0, 10.0, 20.0), Rect::new(295.0, 40.0, 10.0, 20.0)];
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &labels, 8.0);
    assert_eq!(paths.len(), 3, "{paths:?}");
    crossings(&paths);
    assert!(paths[&2][1].y < 40.0 && paths[&0][1].y > 60.0, "{paths:?}");
}
#[test]
fn a_carrier_end_on_a_ports_line_orders_the_tracks() {
    // An exit piece leaves a carrier's far end (50, 48) on the line of
    // another connector's lower port (50, 100), whose vertical passes
    // the label only below it: the exit piece's track must run first.
    let connectors = connectors(&[[0.0, 0.0, 50.0, 100.0], [50.0, 48.0, 150.0, 100.0]]);
    let label = Rect::new(40.0, 20.0, 20.0, 20.0);
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &[label], 8.0);
    assert_eq!(paths.len(), 2, "{paths:?}");
    crossings(&paths);
    assert!(paths[&1][1].y < paths[&0][1].y, "{paths:?}");
}
#[test]
fn a_label_straddling_a_pieces_end_bounds_it() {
    // The label (along 15 to 35) reaches 5 past the entry piece's
    // carrier end at 20 and lies across both of its verticals: no
    // range, so the general router takes the piece.
    let entry = Connector {
        key: 0,
        start: Point::new(100.0, 0.0),
        end: Point::new(110.0, 20.0),
    };
    let label = Rect::new(95.0, 15.0, 30.0, 20.0);
    let paths = plan(Direction::Down, &[entry], (0.0, 50.0), &[label], 8.0);
    assert!(paths.is_empty());
}
#[test]
fn pieces_ending_at_a_carrier_keep_their_tracks_before_it() {
    // A label occupies along 40 to 60 at cross 40 to 60. The entry piece
    // ends at its near carrier end (50, 40), the exit piece starts at its
    // far end (50, 60) on the same line: those ends are no ports, so
    // they force no order. A whole connector whose upper vertical (cross
    // 45) would run into the label must also pass before it.
    let connectors = vec![
        Connector {
            key: 0,
            start: Point::new(0.0, 0.0),
            end: Point::new(50.0, 40.0),
        },
        Connector {
            key: 1,
            start: Point::new(50.0, 60.0),
            end: Point::new(100.0, 100.0),
        },
        Connector {
            key: 2,
            start: Point::new(45.0, 0.0),
            end: Point::new(-20.0, 100.0),
        },
    ];
    let label = Rect::new(40.0, 40.0, 20.0, 20.0);
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &[label], 8.0);
    assert_eq!(paths.len(), 3, "{paths:?}");
    crossings(&paths);
    let track = |key: usize| paths[&key][1].y;
    assert!(track(0) <= 40.0 - 8.0 + EPSILON, "{paths:?}");
    assert!(track(1) >= 60.0 + 8.0 - EPSILON, "{paths:?}");
    assert!(track(2) <= 40.0, "{paths:?}");
    assert!((track(0) - track(2)).abs() >= 8.0 - EPSILON, "{paths:?}");
}
#[test]
fn a_piece_leaving_a_carrier_runs_after_a_piece_reaching_a_lower_row() {
    // Labels in two rows: the exit piece leaves the upper row's carrier
    // (100, 120) and must run a clearance below it; the entry piece
    // reaches the lower row's carrier (200, 136) and must run a clearance
    // above that: both ranges meet at 128. Counting both ends as ports,
    // the crossings prefer the exit piece's track first, which no range
    // holds: the entry piece's track runs first, both planned.
    let connectors = connectors(&[[100.0, 120.0, 300.0, 200.0], [0.0, 0.0, 200.0, 136.0]]);
    let labels = [Rect::new(90.0, 100.0, 20.0, 20.0), Rect::new(190.0, 136.0, 20.0, 20.0)];
    let paths = plan(Direction::Down, &connectors, (0.0, 200.0), &labels, 8.0);
    assert_eq!(paths.len(), 2, "{paths:?}");
    crossings(&paths);
    assert!(paths[&1][1].y < paths[&0][1].y, "{paths:?}");
}
#[test]
fn carrier_ends_are_no_shared_ports() {
    // A whole connector and an exit piece start on the same line, one at
    // its stub and one at a carrier's far end: they are not merged, and
    // both are planned.
    let pieces = [((50.0, 0.0), (100.0, 200.0)), ((50.0, 60.0), (0.0, 200.0))];
    let connectors: Vec<_> = pieces
        .iter()
        .enumerate()
        .map(|(key, &((sx, sy), (tx, ty)))| Connector {
            key,
            start: Point::new(sx, sy),
            end: Point::new(tx, ty),
        })
        .collect();
    let label = Rect::new(40.0, 40.0, 20.0, 20.0);
    let paths = plan(Direction::Down, &connectors, (0.0, 200.0), &[label], 8.0);
    crossings(&paths);
    assert!(paths.contains_key(&1), "{paths:?}");
}
#[test]
fn pieces_on_one_line_do_not_share_a_run() {
    // An entry piece ends at the second label's near end (50, 140), an
    // exit piece starts at the first label's far end (50, 60): their
    // verticals on x = 50 must not run along each other.
    let pieces = [((0.0, 0.0), (50.0, 140.0)), ((50.0, 60.0), (100.0, 200.0))];
    let connectors: Vec<_> = pieces
        .iter()
        .enumerate()
        .map(|(key, &((sx, sy), (tx, ty)))| Connector {
            key,
            start: Point::new(sx, sy),
            end: Point::new(tx, ty),
        })
        .collect();
    let labels = [Rect::new(40.0, 40.0, 20.0, 20.0), Rect::new(40.0, 140.0, 20.0, 20.0)];
    let paths = plan(Direction::Down, &connectors, (0.0, 200.0), &labels, 8.0);
    crossings(&paths);
}
#[test]
fn moved_tracks_never_share_a_line() {
    // Both default tracks fall on a label their verticals pass; moving
    // each within its neighbours' default positions would land both on
    // the same line.
    let connectors = vec![connector(0, 0.0, 100.0), connector(1, 20.0, 80.0)];
    let labels = [Rect::new(90.0, 22.0, 20.0, 20.0), Rect::new(10.0, 58.0, 20.0, 20.0)];
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &labels, 8.0);
    crossings(&paths);
}
#[test]
fn moved_tracks_keep_their_level_order() {
    // B's track must run above A's (A's lower port is B's upper port);
    // the labels would push A up and B down past each other.
    let connectors: Vec<_> = [(0, 0.0, 100.0), (1, 100.0, 200.0)]
        .into_iter()
        .map(|(key, s, t)| Connector {
            key,
            start: Point::new(s, 0.0),
            end: Point::new(t, 200.0),
        })
        .collect();
    let labels = [Rect::new(190.0, 105.0, 20.0, 20.0), Rect::new(-10.0, 75.0, 20.0, 20.0)];
    let paths = plan(Direction::Down, &connectors, (0.0, 200.0), &labels, 8.0);
    crossings(&paths);
}
#[test]
fn verticals_pass_labels_on_their_side() {
    // One connector from 0 to 100 whose upper vertical (cross 0) would
    // reach a label at cross -10..10, along 40..60: its track stays above.
    let connectors = vec![connector(0, 0.0, 100.0)];
    let label = Rect::new(-10.0, 40.0, 20.0, 20.0);
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &[label], 8.0);
    let path = &paths[&0];
    assert!(path.iter().all(|p| !(p.x.abs() < 10.0 && p.y > 40.0 && p.y < 60.0)));
    assert!(path[1].y < 40.0, "{path:?}");
}
#[test]
fn tracks_avoid_label_bands_in_every_direction() {
    for direction in [Direction::Down, Direction::Up, Direction::Right, Direction::Left] {
        let make = |s: f64, a: f64| from_frame(direction, s, a);
        let connectors = vec![
            Connector {
                key: 0,
                start: make(0.0, 0.0),
                end: make(50.0, 100.0),
            },
            Connector {
                key: 1,
                start: make(20.0, 0.0),
                end: make(80.0, 100.0),
            },
        ];
        // A label between the verticals (cross 25 to 45), which every
        // track would cross unless it stays out of along 30 to 90.
        let (a, b) = (make(25.0, 30.0), make(45.0, 90.0));
        let label = Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
        let paths = plan(direction, &connectors, (0.0, 100.0), &[label], 8.0);
        assert_eq!(paths.len(), 2);
        for path in paths.values() {
            for p in path {
                let (_, along) = to_frame(direction, *p);
                assert!(!(along > 30.0 + EPSILON && along < 90.0 - EPSILON));
            }
        }
    }
}
#[test]
fn tracks_order_by_their_members_crossings() {
    // A merged departure at 400 and a merged arrival at 200: the hypers'
    // whole spans put the arrival's track first (5 crossings, not 3).
    // Counted per pair of connectors, as `geometry::route_crossings` counts
    // them: a shared trunk across another track counts once per member.
    let connectors = vec![
        connector(0, 400.0, 500.0),
        connector(1, 400.0, 0.0),
        connector(2, 300.0, 200.0),
        connector(3, 600.0, 200.0),
        connector(4, 100.0, 200.0),
    ];
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &[], 8.0);
    assert_eq!(paths.len(), 5);
    // Members of one hyper share their trunk; count only proper crossings.
    let (top, bottom): (Vec<_>, Vec<_>) = paths.iter().partition(|&(&k, _)| k < 2);
    let mut n = 0;
    for (_, a) in &top {
        for (_, b) in &bottom {
            for p in a.windows(2) {
                for q in b.windows(2) {
                    n += usize::from(crate::route::proper_crossing(p[0], p[1], q[0], q[1]));
                }
            }
        }
    }
    assert_eq!(n, 3);
}
#[test]
fn a_cycle_through_ties_keeps_the_preferred_orders() {
    // The shared line at 150 forces 3's track before 0's. Breaking the
    // cycles of all orders at once reversed the preference of 1 over 2
    // through a tie (1 double crossing, 5 in all); among the preferences
    // alone there is no cycle.
    let connectors = vec![
        connector(0, 0.0, 150.0),
        connector(1, 50.0, 350.0),
        connector(2, 550.0, 100.0),
        connector(3, 150.0, 550.0),
    ];
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &[], 8.0);
    assert_eq!(paths.len(), 4);
    assert_eq!(crossings(&paths), 3, "{paths:?}");
}
#[test]
fn the_first_orders_weigh_a_carrier_on_a_ports_line() {
    // 0 leaves a carrier end (50, 48) on the line of 1's lower port (50,
    // 100): 0's track must run first, or 1's vertical runs along 0's.
    // Crossings alone prefer 1 first (1's upper port lies in 0's span).
    let frame = [(50.0, 48.0, 150.0, 100.0), (100.0, 0.0, 50.0, 100.0)];
    let band = (0.0, 100.0);
    let hypers = group(&frame, band, &[0, 1]);
    assert_eq!(hypers.len(), 2);
    let ranges = vec![band; 2];
    let (levels, dropped) = levels(&hypers, &ranges, 8.0, Orders::Weighed, &TrackOrders::new()).unwrap();
    assert_eq!(dropped, vec![false, false]);
    assert!(levels[0] < levels[1], "{levels:?}");
}
#[test]
fn breaking_ties_with_their_cycle_can_cost_fewer_crossings() {
    // Here the preferences alone break their cycles at 2 crossings more
    // than breaking them together with the ties (15 against 13). 0 and 3
    // share their arrival's trunk, so the plain proper count.
    let ends = [
        (150.0, 450.0),
        (250.0, 550.0),
        (550.0, 350.0),
        (50.0, 450.0),
        (400.0, 200.0),
        (350.0, 50.0),
    ];
    let connectors: Vec<_> = (ends.iter().enumerate()).map(|(k, &(s, t))| connector(k, s, t)).collect();
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &[], 8.0);
    assert_eq!(paths.len(), 6);
    assert_eq!(super::crossings(&paths), 13, "{paths:?}");
}
/// Which paths of `levels_before` the inputs took.
#[derive(Default, Debug)]
struct Seen {
    /// The preferences alone formed a cycle.
    cyclic: usize,
    /// Only with the ties a cycle, which the together variant broke.
    ties_reversed: usize,
    /// The together variant lost fewer crossings and won.
    together: usize,
}
/// `levels` without the acyclic preferences' skipping of the feedback
/// selections, counting in `seen` which of its paths an input took.
fn levels_before(hypers: &[Hyper], ranges: &[(f64, f64)], clearance: f64, orders: Orders, seen: &mut Seen) -> Option<(Vec<i64>, Vec<bool>)> {
    let exact = orders == Orders::Exact;
    // Whether `top`'s track must run before `bottom`'s: an upper end of
    // `top` and a lower end of `bottom` share a line, the lower end beyond
    // the upper one (ports on the band's edges always are; with `carriers`
    // also a piece's end at a carrier).
    let shares_line = |carriers: bool, top: &Hyper, bottom: &Hyper| {
        bottom.ends.1.iter().any(|&(x, below)| {
            top.ends.0.iter().any(|&(u, above)| {
                same(u, x)
                    && match (above, below) {
                        (None, None) => true,
                        _ if !carriers => false,
                        _ => below.unwrap_or(f64::INFINITY) > above.unwrap_or(f64::NEG_INFINITY) + EPSILON,
                    }
            })
        })
    };
    let over = |top: &Hyper, bottom: &Hyper| shares_line(exact, top, bottom);
    // Strictly inside a member's span between its upper and lower end.
    let within = |x: f64, (u, l): (f64, f64)| x > u.min(l) + EPSILON && x < u.max(l) - EPSILON;
    let mut arcs = Vec::new();
    // Orders that disjoint ranges force (one track must lie before the
    // other's label layer); kept hard unless they close a cycle.
    let mut ranged = Vec::new();
    let mut dropped = vec![false; hypers.len()];
    for a in 0..hypers.len() {
        for b in a + 1..hypers.len() {
            let (ha, hb) = (&hypers[a], &hypers[b]);
            let hard = |source: usize, target: usize, span: i64| rank::Arc {
                edge: None,
                source,
                target,
                span,
                weight: 0,
                reversed: false,
            };
            if ha.low >= hb.high + clearance || hb.low >= ha.high + clearance {
                // Apart, their tracks may share a level; in the exact orders
                // disjoint ranges still order them, since tracks between
                // them that overlap both chain them.
                if exact && ranges[a].0 > ranges[b].1 + EPSILON {
                    ranged.push(hard(b, a, 0));
                } else if exact && ranges[b].0 > ranges[a].1 + EPSILON {
                    ranged.push(hard(a, b, 0));
                }
                continue;
            }
            let (a_over_b, b_over_a) = (over(ha, hb), over(hb, ha));
            match (a_over_b, b_over_a) {
                (true, true) => {
                    dropped[a] = true;
                    dropped[b] = true;
                }
                (true, false) => arcs.push(hard(a, b, 1)),
                (false, true) => arcs.push(hard(b, a, 1)),
                (false, false) if ranges[a].0 > ranges[b].1 + EPSILON => {
                    ranged.push(hard(b, a, 1));
                }
                (false, false) if ranges[b].0 > ranges[a].1 + EPSILON => {
                    ranged.push(hard(a, b, 1));
                }
                (false, false) => {
                    // The member routes' crossings with `top`'s track
                    // first: a member of `bottom` crosses a member of `top`
                    // where its upper end lies inside the other's span, and
                    // again where the other's lower end lies inside its own.
                    // An end at a label carrier inside the band counts as one
                    // on the band's edge (it overcounts where the carrier lies
                    // beyond the other track): no track has its place yet.
                    let cost = |top: &Hyper, bottom: &Hyper| {
                        let mut n = 0;
                        for (tu, tl) in top.ends.0.iter().zip(&top.ends.1) {
                            for (bu, bl) in bottom.ends.0.iter().zip(&bottom.ends.1) {
                                n += usize::from(within(bu.0, (tu.0, tl.0))) + usize::from(within(tl.0, (bu.0, bl.0)));
                            }
                        }
                        n
                    };
                    // Verticals on one line at a carrier: the first orders
                    // leave them soft, but a plan that runs them along each
                    // other loses the hyper to the general router.
                    let forced = |top: &Hyper, bottom: &Hyper| {
                        cost(top, bottom) + usize::from(orders == Orders::Weighed && shares_line(true, bottom, top)) * FORCED
                    };
                    let (ab, ba) = (forced(ha, hb), forced(hb, ha));
                    let (source, target, weight) = if ab <= ba { (a, b, ba - ab) } else { (b, a, ab - ba) };
                    arcs.push(rank::Arc {
                        edge: Some(EdgeId(0)),
                        source,
                        target,
                        span: 1,
                        weight: weight as i64 + 1,
                        reversed: false,
                    });
                }
            }
        }
    }
    let mut hard: Vec<_> = arcs.iter().filter(|a| a.edge.is_none()).cloned().collect();
    if rank::longest_path(hypers.len(), &hard).is_err() {
        return None;
    }
    hard.extend(ranged.iter().cloned());
    let soft = rank::longest_path(hypers.len(), &hard).is_err();
    arcs.extend(ranged.into_iter().map(|mut arc| {
        if soft {
            arc.edge = Some(EdgeId(0));
            arc.weight = FORCED as i64;
        }
        arc
    }));
    let order: Vec<usize> = (0..hypers.len()).collect();
    // Where the preferences themselves form cycles, breaking them together
    // with the ties can cost less; the orientation that gives up fewer
    // crossings wins (a reversed arc gives up its weight less one).
    let mut together = arcs.clone();
    rank::acyclic(hypers.len(), &mut together, &order);
    // A tie's weight is 1 (no crossing saved either way).
    let (ties, mut arcs): (Vec<_>, Vec<_>) = arcs.into_iter().partition(|a| a.edge.is_some() && a.weight == 1);
    let cyclic = rank::longest_path(hypers.len(), &arcs).is_err();
    rank::acyclic(hypers.len(), &mut arcs, &order);
    seen.cyclic += usize::from(cyclic);
    seen.ties_reversed += usize::from(!cyclic && together.iter().any(|a| a.reversed));
    // Every preferred order a level apart, so that none (not even one of
    // span 0) runs against the ties' order.
    let lifted: Vec<_> = (arcs.iter())
        .map(|a| rank::Arc {
            span: a.span.max(1),
            ..a.clone()
        })
        .collect();
    let preferred = rank::longest_path(hypers.len(), &lifted).ok()?;
    arcs.extend(ties.into_iter().map(|mut tie| {
        if (preferred[tie.source], tie.source) > (preferred[tie.target], tie.target) {
            std::mem::swap(&mut tie.source, &mut tie.target);
        }
        tie
    }));
    let lost = |arcs: &[rank::Arc]| -> i64 { (arcs.iter().filter(|a| a.reversed)).map(|a| a.weight - 1).sum() };
    if lost(&together) < lost(&arcs) {
        seen.together += 1;
        arcs = together;
    }
    let levels = rank::longest_path(hypers.len(), &arcs).ok()?;
    Some((levels, dropped))
}
#[test]
fn levels_match_the_two_selections_on_random_hypers() {
    // Seeded random hypers on a coarse grid, so that ends share lines, spans
    // nest and pairs tie often; some ranges are disjoint.
    let state = std::cell::Cell::new(0x9e37_79b9_7f4a_7c15u64);
    let below = |n: u64| {
        let mut x = state.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        state.set(x);
        x % n
    };
    let mut seen = Seen::default();
    for _ in 0..5_000 {
        let n = 2 + below(7) as usize;
        let mut hypers = Vec::new();
        let mut ranges = Vec::new();
        for _ in 0..n {
            let end = || {
                let along = [None, None, Some(20.0), Some(48.0), Some(80.0)][below(5) as usize];
                (50.0 * below(9) as f64, along)
            };
            let members = 1 + below(3) as usize;
            let ends: (Ends, Ends) = (0..members).map(|_| (end(), end())).unzip();
            let xs = || ends.0.iter().chain(&ends.1).map(|e| e.0);
            let (low, high) = (xs().fold(f64::INFINITY, f64::min), xs().fold(f64::NEG_INFINITY, f64::max));
            hypers.push(Hyper {
                members: (0..members).collect(),
                low,
                high,
                ends,
            });
            ranges.push([(0.0, 100.0), (0.0, 100.0), (0.0, 40.0), (60.0, 100.0), (30.0, 70.0)][below(5) as usize]);
        }
        for orders in [Orders::Weighed, Orders::Loose, Orders::Exact] {
            let before = levels_before(&hypers, &ranges, 8.0, orders, &mut seen);
            assert_eq!(levels(&hypers, &ranges, 8.0, orders, &TrackOrders::new()), before);
        }
    }
    // Every path of `levels_before` ran, the together variant also won.
    assert!(seen.cyclic > 0 && seen.ties_reversed > 0 && seen.together > 0, "{seen:?}");
}

#[test]
fn leaning_ties_stay_bounded_on_random_close_hypers() {
    // Ends a few px off a coarse grid, so that ends of different hypers fall
    // within a clearance of each other and ties lean.
    let state = std::cell::Cell::new(0x2545_f491_4f6c_dd1du64);
    let below = |n: u64| {
        let mut x = state.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        state.set(x);
        x % n
    };
    let (mut deep, mut moved) = (0, 0);
    for _ in 0..5_000 {
        let n = 2 + below(6) as usize;
        let mut hypers = Vec::new();
        let mut ranges = Vec::new();
        for _ in 0..n {
            let end = || {
                let along = [None, Some(20.0), Some(48.0), Some(80.0)][below(4) as usize];
                (30.0 * below(5) as f64 + [0.0, 2.0, 5.0][below(3) as usize], along)
            };
            let members = 1 + below(2) as usize;
            let ends: (Ends, Ends) = (0..members).map(|_| (end(), end())).unzip();
            let xs = || ends.0.iter().chain(&ends.1).map(|e| e.0);
            let (low, high) = (xs().fold(f64::INFINITY, f64::min), xs().fold(f64::NEG_INFINITY, f64::max));
            hypers.push(Hyper {
                members: (0..members).collect(),
                low,
                high,
                ends,
            });
            ranges.push([(0.0, 100.0), (0.0, 40.0), (60.0, 100.0)][below(3) as usize]);
        }
        let depth = |levels: &[i64]| levels.iter().copied().max().unwrap_or(-1);
        for orders in [Orders::Weighed, Orders::Loose, Orders::Exact] {
            let none = TrackOrders::new();
            let flat = levels_with(&hypers, &ranges, 8.0, orders, &none, false);
            assert_eq!(levels_with(&hypers, &ranges, 8.0, orders, &none, false), flat, "deterministic");
            let deeper = levels_with(&hypers, &ranges, 8.0, orders, &none, true);
            let (Some((flat, flat_dropped, wants)), Some((levels, dropped, again))) = (flat, deeper) else {
                continue;
            };
            // One extra level at most, asked for once only, nothing lost.
            assert!(!again);
            assert_eq!((levels.len(), dropped.len()), (flat.len(), flat_dropped.len()));
            assert!(depth(&levels) <= depth(&flat) + 1);
            if !wants {
                assert_eq!(levels, flat);
            }
            deep += usize::from(wants);
            moved += usize::from(levels != flat);
        }
    }
    assert!(deep > 0 && moved > 0, "{deep} {moved}");
}

#[test]
fn a_track_stays_on_one_side_of_both_label_arms() {
    // Reduced from medium3. The first two pieces of 131 meet its fixed
    // carrier. The next three connectors are 57, 98 and 129 in upstream
    // order, including the reversed connector 129.
    let connectors = connectors(&[
        [280.0, 0.0, 220.0, 100.0],
        [220.0, 140.0, 400.0, 240.0],
        [0.0, 0.0, 380.0, 240.0],
        [140.0, 0.0, 360.0, 240.0],
        [260.0, 0.0, 320.0, 240.0],
        [100.0, 0.0, 40.0, 240.0],
        [120.0, 0.0, 60.0, 100.0],
        [300.0, 0.0, 340.0, 240.0],
        [180.0, 0.0, 240.0, 240.0],
        [80.0, 0.0, 20.0, 240.0],
    ]);
    let labels = [Rect::new(160.0, 100.0, 40.0, 40.0), Rect::new(212.0, 100.0, 16.0, 40.0)];
    let band = (0., 240.);
    let count = |paths: &BTreeMap<usize, Vec<Point>>| {
        let labeled = [&paths[&0][..], &paths[&1]].concat();
        [2, 3, 4].map(|key| {
            labeled
                .windows(2)
                .flat_map(|a| {
                    paths[&key]
                        .windows(2)
                        .filter(move |b| crate::route::proper_crossing(a[0], a[1], b[0], b[1]))
                })
                .count()
        })
    };
    let mut paths = plan(Direction::Down, &connectors, band, &labels, 8.);
    // The existing plan leaves 131's exit to a general search. Edge 57
    // turns before the fixed carrier, crossing to the wrong side of it.
    assert!(!paths.contains_key(&1));
    assert!(paths[&2][1].y < connectors[0].end.y);
    let initial = paths.clone();
    // One unit can inspect the peer tracks, but cannot replan the band.
    let meter = std::sync::Arc::new(meter::Meter::new(Some(1)));
    meter::scope(Some(meter.clone()), || {
        coordinate_labels(Direction::Down, &connectors, band, &labels, 8., &[(0, 1)], &mut paths).unwrap();
    });
    assert!(!meter.exceeded());
    assert_eq!(paths, initial);

    coordinate_labels(Direction::Down, &connectors, band, &labels, 8., &[(0, 1)], &mut paths).unwrap();
    assert_eq!(count(&paths), [0, 0, 2]);
}

#[test]
fn a_label_arm_the_weighed_orders_cannot_place_is_planned_by_the_exact_ones() {
    // Reduced from fuzz-elk-random-493 with the Noto fonts (scope 0's first
    // band, along the flow from 0). 9 and 10 are the arms of a labeled
    // connector (carrier 161 to 327 at 613), 7 and 8 those of another
    // (label 136 to 352). 5 starts above 9 and ends above 10; its
    // preferred orders 10 < 5 < 7 chain 10's range (beyond the labels)
    // before 7's (short of them): the weighed orders leave 10 to the
    // general router and 5's track runs left of 9's carrier. With the label
    // orders the exact orders plan every piece; the pair's two crossings
    // are then the router's to remove, not a general search's to make.
    let connectors = connectors(&[
        [451.0, 0.0, 686.0, 424.0],
        [285.0, 0.0, 473.0, 424.0],
        [195.0, 0.0, 386.0, 424.0],
        [255.0, 0.0, 454.0, 424.0],
        [308.0, 0.0, 519.0, 424.0],
        [376.0, 0.0, 640.0, 424.0],
        [225.0, 0.0, 435.0, 424.0],
        [346.0, 0.0, 530.0, 136.0],
        [530.0, 352.0, 568.0, 424.0],
        [406.0, 0.0, 613.0, 161.0],
        [613.0, 327.0, 663.0, 424.0],
        [165.0, 0.0, 165.0, 424.0],
    ]);
    let labels = [Rect::new(500.0, 136.0, 58.0, 216.0), Rect::new(594.0, 161.0, 38.0, 166.0)];
    let band = (0.0, 424.0);
    let mut paths = plan(Direction::Down, &connectors, band, &labels, 8.0);
    assert!(!paths.contains_key(&10), "{paths:?}");
    assert!(paths[&5][1].y < labels[1].y, "{paths:?}");
    coordinate_labels(Direction::Down, &connectors, band, &labels, 8.0, &[(7, 8), (9, 10)], &mut paths).unwrap();
    assert_eq!(paths.len(), connectors.len(), "{paths:?}");
    // 10's track lies beyond its carrier, a clearance off the band's edge.
    let track = paths[&10][1].y;
    assert!(track > 327.0 && track < 424.0 - 8.0 + EPSILON, "{paths:?}");
}

#[test]
fn a_peer_crossing_the_carrier_beyond_its_entry_track_goes_first() {
    // The peer starts between the label and the carrier's start and ends on
    // the same side as the exit. Its track below the entry's turn orders it
    // before both arms; a track above that turn needs no order. Mirrored
    // across the flow, the peer lies on the right.
    for mirror in [false, true] {
        let x = |x: f64| if mirror { 400.0 - x } else { x };
        let p = |a: f64, b: f64| Point::new(x(a), b);
        let connectors = connectors(&[
            [x(280.0), 0.0, x(220.0), 100.0],
            [x(220.0), 140.0, x(400.0), 240.0],
            [x(240.0), 0.0, x(100.0), 240.0],
        ]);
        for (peer, expected) in [(80.0, TrackOrders::from([(2, 0), (2, 1)])), (30.0, TrackOrders::new())] {
            let paths = BTreeMap::from([
                (0, vec![p(280.0, 0.0), p(280.0, 50.0), p(220.0, 50.0), p(220.0, 100.0)]),
                (2, vec![p(240.0, 0.0), p(240.0, peer), p(100.0, peer), p(100.0, 240.0)]),
            ]);
            assert_eq!(
                label_orders(Direction::Down, &connectors, &[(0, 1)], &paths),
                expected,
                "mirror {mirror}, track {peer}"
            );
        }
    }
}

#[test]
fn a_tie_leans_away_from_a_grazed_corner() {
    // Reduced from relay-cluster-pods: 1 runs from 202 down to 234, 0 from
    // 267 up to 208; either order crosses once. With 0's track first its
    // arrival (208) would pass 6 short of 1's departure corner (202); with
    // 1's first the crossing lies on 1's arrival run, away from the ports.
    // The band holds the two tracks a clearance apart, not a third of it.
    let connectors = [connector(0, 267.0, 208.0), connector(1, 202.0, 234.0)];
    let paths = plan(Direction::Down, &connectors, (0.0, 16.0), &[], 8.0);
    assert_eq!(paths.len(), 2, "{paths:?}");
    assert_eq!(crossings(&paths), 1, "{paths:?}");
    let (first, second) = (paths[&1][1].y, paths[&0][1].y);
    assert!(first < second, "{paths:?}");
    assert!(second - first >= 8.0 - EPSILON, "{paths:?}");
}

#[test]
fn a_tie_leans_off_a_port_beside_another_even_for_a_level() {
    // Reduced from relay-cluster-fanout-classic: a nested fan of
    // connectors up from a column of transits orders 3 last (each other
    // order crosses). 4 arrives (647) a pixel past 3's departure (646) and
    // crosses nothing either way: before 3 its arrival run would pass along
    // 3's departure run, so it takes a level of its own after 3.
    let ends = [
        (448.0, 185.0),
        (514.0, 223.0),
        (580.0, 395.0),
        (646.0, 515.0),
        (712.0, 647.0),
        (778.0, 803.0),
    ];
    let connectors: Vec<_> = (ends.iter().enumerate()).map(|(k, &(s, t))| connector(k, s, t)).collect();
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &[], 8.0);
    assert_eq!(paths.len(), 6, "{paths:?}");
    assert_eq!(crossings(&paths), 0, "{paths:?}");
    assert!(paths[&4][1].y > paths[&3][1].y, "{paths:?}");
}
#[test]
fn verticals_closer_than_the_separation_order_like_verticals_on_one_line() {
    // 2's upper port (100) lies 2 beside 0's lower port (102): with 0's
    // track first, 0's lower vertical would run 2 beside 2's upper one
    // from 0's track down to 2's. The first orders weigh that like two
    // verticals on one line, so 2's track runs first.
    let connectors: Vec<_> = [(0.0, 102.0), (140.0, 20.0), (100.0, 40.0)]
        .iter()
        .enumerate()
        .map(|(k, &(s, t))| connector(k, s, t))
        .collect();
    let paths = plan(Direction::Down, &connectors, (0.0, 100.0), &[], 8.0);
    assert_eq!(paths.len(), 3);
    let track = |k: usize| paths[&k][1].y;
    assert!(track(2) < track(0), "{paths:?}");
    for (k, a) in &paths {
        for (l, b) in paths.range(k + 1..) {
            for p in a.windows(2) {
                for q in b.windows(2) {
                    let beside = crate::route::beside_length(p[0], p[1], q[0], q[1], 8.0 * crate::route::SEPARATION);
                    assert!(beside <= EPSILON, "{k} and {l} run beside each other: {paths:?}");
                }
            }
        }
    }
}

/// A hyper of band-edge ports `(upper, lower)`.
fn edge_hyper(ends: &[(f64, f64)]) -> Hyper {
    let xs = || ends.iter().flat_map(|&(u, l)| [u, l]);
    Hyper {
        members: (0..ends.len()).collect(),
        low: xs().fold(f64::INFINITY, f64::min),
        high: xs().fold(f64::NEG_INFINITY, f64::max),
        ends: ends.iter().map(|&(u, l)| ((u, None), (l, None))).unzip(),
    }
}

#[test]
fn many_crossings_never_outweigh_a_forced_order() {
    // jdi #549. A fans out from 100 to the right of 300, B fans in from
    // left of 100 to 200: every pair crosses twice with B's track first and
    // never with A's, so the crossings prefer A first, by 2·n² of them.
    // But A's lower end at -100 lies 2 px from B's upper end at -98 (closer
    // than the routes' separation): with A first the two verticals would
    // run a hair beside each other, which the first orders weigh `FORCED`.
    for n in [10, 30] {
        let mut a: Vec<(f64, f64)> = (0..n).map(|i| (100.0, 300.0 + 10.0 * i as f64)).collect();
        a.push((100.0, -100.0));
        let mut b: Vec<(f64, f64)> = (0..n).map(|i| (2.0 * i as f64, 200.0)).collect();
        b.push((-98.0, 200.0));
        let hypers = [edge_hyper(&a), edge_hyper(&b)];
        let ranges = [(0.0, 100.0); 2];
        let (levels, dropped) = levels(&hypers, &ranges, 8.0, Orders::Weighed, &TrackOrders::new()).unwrap();
        assert_eq!(dropped, [false, false]);
        // B's track runs first however many crossings A first would save.
        assert!(levels[1] < levels[0], "n = {n}: {levels:?}");
        // Without the weighed orders the crossings decide.
        let (levels, _) = levels_with(&hypers, &ranges, 8.0, Orders::Loose, &TrackOrders::new(), false)
            .map(|(l, d, _)| (l, d))
            .unwrap();
        assert!(levels[0] < levels[1], "n = {n}: {levels:?}");
    }
}

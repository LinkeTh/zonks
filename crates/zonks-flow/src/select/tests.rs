use super::*;
fn internal(code: &str) -> Diagnostic {
    Diagnostic::new(code, "engine invariant")
}
#[test]
fn a_round_reports_internal_failures_only_without_others() {
    let search = LayoutError::SearchExhausted(Diagnostic::new("blocked-terminal", ""));
    let mut round = RoundErrors::default();
    round.note(LayoutError::Internal(internal("open-group-order")));
    round.note(search.clone());
    round.note(LayoutError::Internal(internal("rank-feasibility")));
    assert_eq!(round.error(), Some(search));
    let mut round = RoundErrors::default();
    round.note(LayoutError::Internal(internal("open-group-order")));
    round.note(LayoutError::Internal(internal("rank-feasibility")));
    assert_eq!(round.error(), Some(LayoutError::Internal(internal("open-group-order"))));
    assert_eq!(RoundErrors::default().error(), None);
}
#[test]
fn a_failed_layout_relates_its_internal_failures() {
    let both = [internal("open-group-order"), internal("rank-feasibility")];
    let error = report(LayoutError::SearchExhausted(Diagnostic::new("blocked-terminal", "")), &both);
    assert_eq!(error.diagnostic().unwrap().code, "blocked-terminal");
    assert_eq!(error.diagnostic().unwrap().related(), &both[..]);
    // An internal error relates only the others.
    let error = report(LayoutError::Internal(both[0].clone()), &both);
    assert_eq!(error.diagnostic().unwrap().related(), &both[1..]);
}
#[test]
fn routed_quality_uses_only_the_four_priorities_and_keeps_ties() {
    let m = |double_pairs, crossings, bends, area| Measures {
        double_pairs,
        crossings,
        bends,
        area,
    };
    let best = m(1, 3, 10, 100.0);
    assert!(best < m(2, 4, 0, 1.0));
    assert!(m(1, 2, 200, 1e9) < best);
    assert!(m(1, 3, 9, 1e9) < best);
    assert!(m(1, 3, 10, 99.0) < best);
    assert!(best.partial_cmp(&best).is_some_and(|o| o.is_eq()));
}

#[test]
fn three_crossings_of_one_pair_lose_to_three_single_crossings() {
    use crate::geometry::{Point, Rect};
    let route = |id, coords: &[(f64, f64)]| EdgeRoute {
        id: EdgeId(id),
        points: coords.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        source_marker: None,
        target_marker: None,
    };
    let single = LayoutScene {
        bounds: Rect::new(0.0, 0.0, 8.0, 4.0),
        edges: vec![
            route(0, &[(0., 2.), (8., 2.)]),
            route(1, &[(1., 0.), (1., 4.)]),
            route(2, &[(4., 0.), (4., 4.)]),
            route(3, &[(6., 0.), (6., 4.)]),
        ],
        ..Default::default()
    };
    // Two axis-aligned crossings and one diagonal, all from the same
    // semantic pair. A straight-continuation waypoint lies on the first.
    let mut repeated = single.clone();
    repeated.edges = vec![
        route(0, &[(0., 2.), (1., 2.), (8., 2.)]),
        route(1, &[(1., 0.), (1., 4.), (3., 4.), (5., 0.), (6., 0.), (6., 4.)]),
    ];
    let (mut ma, mut mb) = (QualityMetrics::default(), QualityMetrics::default());
    crate::engine::measure(&single, &mut ma).unwrap();
    crate::engine::measure(&repeated, &mut mb).unwrap();
    assert_eq!((ma.crossings, mb.crossings), (3, 3));
    assert_eq!(Measures::of(&repeated, &mb, true).unwrap().double_pairs, 1);
    assert_eq!(compare(&single, &ma, &repeated, &mb).unwrap(), std::cmp::Ordering::Less);
    // A round takes the drawing without the repeated pair too, whichever comes first.
    let graph = MeasuredGraph::default();
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    let unchecked = |scene: &LayoutScene, metrics: &QualityMetrics| {
        let candidate = Candidate {
            scene: scene.clone(),
            metrics: metrics.clone(),
            diagnostics: vec![],
            record: Default::default(),
        };
        Ok(Unchecked::new(candidate, true))
    };
    for outcomes in [
        vec![unchecked(&repeated, &mb), unchecked(&single, &ma)],
        vec![unchecked(&single, &ma), unchecked(&repeated, &mb)],
    ] {
        let mut selection = Selection::new(&request);
        assert!(selection.initial_round(outcomes, false).unwrap().is_empty());
        assert_eq!(selection.winner.unwrap().scene.edges.len(), single.edges.len());
    }
    // Equal in the order, the shorter routes are the better drawing, by more than `EPSILON`.
    let mut longer = ma.clone();
    longer.route_length += 1.0;
    assert_eq!(compare(&single, &ma, &single, &longer).unwrap(), std::cmp::Ordering::Less);
    assert_eq!(compare(&single, &longer, &single, &ma).unwrap(), std::cmp::Ordering::Greater);
    longer.route_length = ma.route_length + crate::geometry::EPSILON / 2.0;
    assert_eq!(compare(&single, &longer, &single, &ma).unwrap(), std::cmp::Ordering::Equal);
}

/// Seven routes cost at least one pair unit to compare. The length of the
/// horizontal route sets its number of intersections with the six uprights.
#[test]
fn a_zero_or_one_crossing_solve_avoids_pair_charges_for_discarded_alignments() {
    use crate::geometry::{Point, Rect};
    use crate::meter::{Meter, scope};
    use std::sync::Arc;
    let candidate = |n: usize| {
        let line = |id, a, b| EdgeRoute {
            id: EdgeId(id),
            points: vec![a, b],
            source_marker: None,
            target_marker: None,
        };
        let mut edges = vec![line(0, Point::new(0., 0.), Point::new(n as f64 + 0.5, 0.))];
        for i in 1..=6 {
            edges.push(line(i, Point::new(i as f64, -1.), Point::new(i as f64, 1.)));
        }
        let scene = LayoutScene {
            bounds: Rect::new(0., -1., 7., 2.),
            edges,
            ..Default::default()
        };
        let mut metrics = QualityMetrics::default();
        crate::engine::measure(&scene, &mut metrics).unwrap();
        assert_eq!(metrics.crossings, n);
        Unchecked::new(
            Candidate {
                scene,
                metrics,
                diagnostics: vec![],
                record: Default::default(),
            },
            true,
        )
    };
    let graph = MeasuredGraph::default();
    let options = LayoutOptions::default();
    let request = LayoutRequest::new(&graph, &options);
    for exact in [false, true] {
        for lower in [0, 1, 2] {
            let mut selection = Selection::new(&request);
            let outcomes = [5, lower, 4].map(|n| Ok(candidate(n))).into();
            let result = scope(Some(Arc::new(Meter::new(Some(0)))), || selection.initial_round(outcomes, exact));
            if lower < 2 {
                assert!(result.unwrap().is_empty());
                assert_eq!(selection.winner.unwrap().metrics.crossings, lower);
            } else {
                assert!(matches!(result, Err(LayoutError::WorkLimit(_))));
            }
        }
    }
}

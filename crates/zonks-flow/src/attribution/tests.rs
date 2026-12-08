use super::*;

fn events(pairs: &[(u32, u32)]) -> Vec<Event> {
    (pairs.iter())
        .map(|&(a, b)| Event {
            a: EdgeId(a),
            b: EdgeId(b),
            ..Event::default()
        })
        .collect()
}

/// A routed record of connectors 0 to 3, the `modeled` ones with an order
/// segment, with these crossing pairs after order, placement, channels and
/// routing.
fn record(stages: [&[(u32, u32)]; 4], modeled: &[u32]) -> CandidateRecord {
    CandidateRecord {
        stages: ["order", "placement", "channels", "routed"]
            .into_iter()
            .zip(stages)
            .map(|(name, pairs)| (name.into(), events(pairs)))
            .collect(),
        edges: (0..4)
            .map(|id| EdgeRecord {
                edge: EdgeId(id),
                order_segments: if modeled.contains(&id) {
                    vec![OrderSegment {
                        ranks: [0, 2],
                        positions: [0.5, 0.5],
                    }]
                } else {
                    vec![]
                },
                ..EdgeRecord::default()
            })
            .collect(),
        ..CandidateRecord::default()
    }
}

#[test]
fn a_mismatch_names_the_stage_that_introduces_the_lasting_excess() {
    const X: &[(u32, u32)] = &[(0, 1)];
    const N: &[(u32, u32)] = &[];
    for (stages, name) in [
        ([N, X, X, X], "placement"),
        ([N, N, X, X], "channels"),
        // Gone again after channels: routing brings it back.
        ([N, X, N, X], "routed"),
        ([N, N, N, N], "improvement"),
    ] {
        let record = record(stages, &[0, 1]);
        let found = record.mismatch(&events(X)).expect("a mismatch");
        assert_eq!((found.pair, found.stage.as_str()), ([EdgeId(0), EdgeId(1)], name));
        assert_eq!(found.crossings, [0, stages[1].len(), stages[2].len(), stages[3].len(), 1]);
    }
}

#[test]
fn a_mismatch_prefers_repeated_pairs_and_skips_what_the_order_predicts_or_does_not_model() {
    let all = [0, 1, 2, 3];
    // (2, 3) crosses twice: ahead of (0, 1), which crosses once.
    let finished = events(&[(0, 1), (2, 3), (2, 3)]);
    let found = record([&[], &[], &[], &[]], &all).mismatch(&finished).expect("a mismatch");
    assert_eq!((found.pair, found.crossings), ([EdgeId(2), EdgeId(3)], [0, 0, 0, 0, 2]));
    // The order predicts both crossings of (2, 3): (0, 1) is the first excess.
    let found = record([&[(2, 3), (2, 3)], &[], &[], &[]], &all).mismatch(&finished).expect("a mismatch");
    assert_eq!(found.pair, [EdgeId(0), EdgeId(1)]);
    // Connector 3 has no order segment (a loop, a grid's connector): no order to exceed.
    let found = record([&[], &[], &[], &[]], &[0, 1, 2]).mismatch(&finished).expect("a mismatch");
    assert_eq!(found.pair, [EdgeId(0), EdgeId(1)]);
    assert_eq!(record([&[], &[], &[], &[]], &[2, 3]).mismatch(&events(&[(0, 1)])), None);
    // A failed candidate's record ends before its routes.
    let mut failed = record([&[], &[], &[], &[]], &all);
    failed.stages.remove("channels");
    assert_eq!(failed.mismatch(&finished), None);
}

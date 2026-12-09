use super::{Validation, layout, layout_unmetered, limited};
use crate::meter::{self, Meter};
use crate::{diagnostics::*, model::*};
use std::sync::Arc;

/// A layout and the units its meter (limited to `limit`) spent: `layout`
/// (`Validation::Deferred`), or validating each scene, or, with `None`, the
/// deferred attempt alone, which `layout` reruns on a failure.
fn run(
    graph: &MeasuredGraph,
    options: &LayoutOptions,
    budget: WorkBudget,
    limit: Option<u64>,
    validation: Option<Validation>,
) -> (Result<LayoutResult, LayoutError>, u64) {
    let meter = Arc::new(Meter::new(limit));
    let request = LayoutRequest {
        budget,
        meter: Some(meter.clone()),
        ..LayoutRequest::new(graph, options)
    };
    let result = match validation {
        Some(Validation::Deferred) => layout(request),
        Some(v) => meter::scope(Some(meter.clone()), || limited(Some(meter.clone()), layout_unmetered(request, v))),
        None => meter::scope(Some(meter.clone()), || {
            limited(Some(meter.clone()), layout_unmetered(request, Validation::Deferred))
        }),
    };
    (result, meter.spent())
}
const DEFERRED: Option<Validation> = Some(Validation::Deferred);
const EACH: Option<Validation> = Some(Validation::Each);

/// Fuzz seed 3562, shrunk (a group's edge to a diamond, its stacked
/// arrowhead): a scene the deferred validation takes as valid is not, and
/// the assembled scene built from it fails (`marker-node`; seeds 443 and
/// 7076 no longer fail since searches keep off other ends' dock-to-stub
/// runs, 6633 since the shelf row clears the labels beside docks).
#[cfg(all(debug_assertions, not(feature = "attribution")))]
fn failing() -> (MeasuredGraph, LayoutOptions, WorkBudget) {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/deferral/fuzz-3562.json"
    )))
    .unwrap()
}

/// Only a debug build checks the deferred layout's assembled scene
/// (`layout_sized`), so only its attempt fails here. With `attribution`
/// every solve is validated, so the deferred attempt never fails.
#[cfg(all(debug_assertions, not(feature = "attribution")))]
#[test]
fn a_failed_deferred_validation_lays_out_as_validating_each() {
    let (graph, options, budget) = failing();
    // The deferred attempt fails: the layout reruns.
    let request = LayoutRequest {
        budget,
        ..LayoutRequest::new(&graph, &options)
    };
    assert!(layout_unmetered(request, Validation::Deferred).is_err());
    let exact = run(&graph, &options, budget, None, EACH);
    assert!(exact.0.is_ok());
    assert_eq!(run(&graph, &options, budget, None, DEFERRED), exact);
    // Under every limit the layout is the attempt's when the attempt
    // lays out or crosses the limit (no rerun: the attempt's units), and
    // otherwise validating each's, rerun from the budget the layout had.
    let attempt = run(&graph, &options, budget, None, None).1;
    let (mut crossed, mut rerun) = (0, 0);
    // About two hundred limits across the range, every fifth unit at
    // most, and the boundaries exactly: each limit lays out up to four times.
    let top = exact.1.max(attempt) + 1;
    let limits = (0..=top)
        .step_by((top / 200).max(5) as usize)
        .chain([attempt - 1, attempt, exact.1 - 1, exact.1]);
    for limit in limits {
        let limited = |v| run(&graph, &options, budget, Some(limit), v);
        let alone = limited(None);
        let expected = match alone.0 {
            Ok(_) => alone,
            Err(LayoutError::WorkLimit(_)) => {
                crossed += 1;
                alone
            }
            Err(_) => {
                rerun += 1;
                limited(EACH)
            }
        };
        assert_eq!(limited(DEFERRED), expected, "limit {limit}");
    }
    assert!(crossed > 0 && rerun > 0);
}

#[test]
fn a_deferred_validation_charges_as_validating_each() {
    // K(3,3) beside a lone node: candidates, two components.
    let mut graph = MeasuredGraph::default();
    for n in 0..7 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
    }
    for s in 0..3u32 {
        for t in 3..6u32 {
            let id = s * 3 + t - 3;
            graph.add_edge(
                Edge::new(id, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
                EdgeMeasurement::new(id),
            );
        }
    }
    let options = LayoutOptions::default();
    let budget = WorkBudget::default();
    let exact = run(&graph, &options, budget, None, EACH);
    assert!(exact.0.is_ok());
    // No fallback: the deferred attempt itself succeeds.
    let request = LayoutRequest::new(&graph, &options);
    assert_eq!(layout_unmetered(request, Validation::Deferred).as_ref().ok(), exact.0.as_ref().ok());
    assert_eq!(run(&graph, &options, budget, None, DEFERRED), exact);
    let spent = exact.1;
    for limit in [spent / 2, spent - 1, spent] {
        let limited = |v| run(&graph, &options, budget, Some(limit), v);
        assert_eq!(limited(DEFERRED), limited(EACH), "limit {limit}");
    }
    // Charges taken before the layout stay, and the layout adds its own.
    let meter = Arc::new(Meter::new(None));
    meter::scope(Some(meter.clone()), || meter::charge(5, meter::Stage::Output)).unwrap();
    let request = LayoutRequest {
        meter: Some(meter.clone()),
        ..LayoutRequest::new(&graph, &options)
    };
    layout(request).unwrap();
    assert_eq!(meter.spent(), 5 + spent);
}

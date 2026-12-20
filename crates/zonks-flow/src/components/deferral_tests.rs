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

/// `FUZZ_SIDES` seed 6222, shrunk (a group's edge requested on the right
/// side of a flat parallelogram with four loops): a scene the deferred
/// validation takes as valid is not, and the assembled scene built from it
/// fails (`route-marker`; seeds 443 and 7076 no longer fail since searches
/// keep off other ends' dock-to-stub runs, 6633 since the shelf row clears
/// the labels beside docks, 3562 since placement keeps an arrowhead's
/// overhang past its node's corner).
#[cfg(all(debug_assertions, not(feature = "attribution")))]
fn failing() -> (MeasuredGraph, LayoutOptions, WorkBudget) {
    fixture("fuzz-sides-6222")
}
fn fixture(name: &str) -> (MeasuredGraph, LayoutOptions, WorkBudget) {
    let path = format!("{}/tests/fixtures/deferral/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// Fuzz seed 3562, shrunk (a group's edge to a flat diamond, its stacked
/// arrowhead on the outermost port of the diamond's incoming side, nodes
/// 0.87 apart): the deferred attempt's scene is valid, the arrowhead's
/// overhang past the diamond's corner kept off the node beside it
/// (`marker-node`).
#[test]
fn an_arrowhead_overhang_keeps_off_the_node_beside_in_the_deferred_attempt() {
    let (graph, options, budget) = fixture("fuzz-3562");
    let request = LayoutRequest {
        budget,
        ..LayoutRequest::new(&graph, &options)
    };
    let result = layout_unmetered(request, Validation::Deferred).expect("the deferred attempt lays out");
    crate::validate::scene(&graph, &options, &result.scene).unwrap();
}

/// Fuzz seed 5797 (`FUZZ_BASE`; it shrinks in the default layout too):
/// four loops on an ellipse inside nested groups, and an edge from a group
/// to its parent that a loop crossed twice. The joint reroute
/// (`routing::assemble::reroute_pair`) searched the loop with both routes
/// set aside, the edge's parts outside its crossed stretch too, which the
/// edge's own search then kept: the loop ran along the edge's jog
/// (`shared-track`), and the deferred attempt took the first candidate as
/// valid.
#[test]
fn a_joint_reroute_keeps_off_the_other_routes_kept_parts() {
    let (graph, options, budget) = fixture("fuzz-5797");
    let request = LayoutRequest {
        budget,
        ..LayoutRequest::new(&graph, &options)
    };
    let result = layout_unmetered(request, Validation::Deferred).expect("the deferred attempt lays out");
    crate::validate::scene(&graph, &options, &result.scene).unwrap();
}

/// `FUZZ_CELLS` seed 2952, shrunk: three root groups, a diamond and three
/// parallel edges, one labelled with two stacked markers. The same joint
/// reroute as in `a_joint_reroute_keeps_off_the_other_routes_kept_parts`
/// shared a track on authored cells.
#[test]
fn a_joint_reroute_on_authored_cells_keeps_off_the_other_routes_kept_parts() {
    let (graph, options, budget) = fixture("fuzz-cells-2952");
    let request = LayoutRequest {
        budget,
        ..LayoutRequest::new(&graph, &options)
    };
    let result = layout_unmetered(request, Validation::Deferred).expect("the deferred attempt lays out");
    crate::validate::scene(&graph, &options, &result.scene).unwrap();
}

/// `FUZZ_CELLS` seed 9057, shrunk: the first candidate routes one edge
/// along another end's stub (`shared-track`). The deferred attempt took it
/// as valid, so only a debug build retried (from its rerun); it checks the
/// tracks of the solves it chooses (`validate::tracks`), retries with the
/// stubs protected (`Repairs::protect_stubs`) in every build and lays out
/// as validating each.
#[test]
fn a_deferred_grid_layout_retries_a_shared_track() {
    let (graph, options, budget) = fixture("fuzz-cells-9057");
    let request = LayoutRequest {
        budget,
        ..LayoutRequest::new(&graph, &options)
    };
    let deferred = layout_unmetered(request, Validation::Deferred).expect("the deferred attempt lays out");
    crate::validate::scene(&graph, &options, &deferred.scene).unwrap();
    let exact = run(&graph, &options, budget, None, EACH).0.unwrap();
    assert_eq!(deferred.scene, exact.scene);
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

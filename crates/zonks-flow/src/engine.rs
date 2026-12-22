//! Layout of one component: one attempt, repaired and attempted again
//! while it fails.
//!
//! An attempt orders the component and places one layering (`ordering`),
//! routes the order in its first alignment and, where that gives no valid
//! solve, in the others (`finish`), and judges the complete candidates by their
//! routed geometry (`judge`). A component of one candidate
//! (`WorkBudget::candidates`, as a lone node gets) places and routes just
//! that candidate. A round without a winner applies a space or topology
//! repair (`repair.rs`) and the attempt runs again (`rounds`).
use crate::{
    diagnostics::*,
    docks::{Docks, EdgeFacts, SceneIndex},
    geometry::*,
    hierarchy::*,
    model::*,
    order::OrderTrace,
    repair::Repairs,
    route::Router,
    scope::{ScopeGeometry, Variant},
    select::{Candidate, CandidateSpec, RoundErrors, Selection, Work},
    validate,
};
use std::collections::BTreeMap;

mod attribute;
mod finish;
mod ordering;
mod solve;

use attribute::{add_scope_records, attribute, placement_routes};
use ordering::Ordering;
#[cfg(test)]
use solve::solve;
use solve::solve_unchecked;
pub(crate) use solve::sort_declared;

/// A component's fixed inputs: the request and its hierarchy.
pub(crate) struct Component<'a> {
    pub request: &'a LayoutRequest<'a>,
    pub orders: &'a crate::scope::Orders,
    pub h: &'a Hierarchy,
    /// Which of its scenes it validates (`Validation::Deferred`: a solve
    /// is taken as valid).
    pub validation: crate::components::Validation,
    /// Search tables released by routed candidates, for later routers.
    pub scratch: std::cell::RefCell<Vec<crate::route::Scratch>>,
}
impl Component<'_> {
    /// A router with `share` search expansions.
    fn router(&self, share: usize) -> Router {
        let mut budget = self.request.budget;
        budget.search_expansions = share;
        let mut router = Router::new(budget, self.request.options.edge_clearance);
        router.reopen = false;
        if let Some(scratch) = self.scratch.borrow_mut().pop() {
            router.reuse_scratch(scratch);
        }
        router
    }
}

/// Lay out a validated graph using its checked hierarchy. Exhausted searches never leak partial scenes.
/// Also returns the work spent, failed or not; the component charges its
/// `Work::searched` against the components after it.
pub(crate) fn layout_component(
    request: LayoutRequest<'_>,
    hierarchy: &Hierarchy,
    validation: crate::components::Validation,
) -> (Result<LayoutResult, LayoutError>, Work) {
    let mut work = Work::default();
    let result = component(request, hierarchy, validation, &mut work);
    (result, work)
}
fn component(
    request: LayoutRequest<'_>,
    hierarchy: &Hierarchy,
    validation: crate::components::Validation,
    work: &mut Work,
) -> Result<LayoutResult, LayoutError> {
    if request.budget.candidates == 0 {
        return Err(LayoutError::BudgetExhausted(Diagnostic::new(
            "candidate-budget",
            "At least one candidate is required",
        )));
    }
    let orders = crate::scope::Orders::default();
    let cx = Component {
        request: &request,
        orders: &orders,
        h: hierarchy,
        validation,
        scratch: Default::default(),
    };
    let mut selection = Selection::new(&request);
    let mut feedback = Vec::new();
    let last_error = match rounds(&cx, &mut selection, &mut feedback) {
        Ok(last_error) => last_error,
        Err(error) => {
            *work = selection.work;
            return Err(error);
        }
    };
    let internal = selection.internal().to_vec();
    *work = selection.work;
    let (best, records) = selection.finish();
    let Some(mut best) = best else {
        let error = last_error.unwrap_or_else(|| LayoutError::SearchExhausted(Diagnostic::new("no-candidate", "No complete layout candidate")));
        return Err(crate::select::report(error, &internal));
    };
    // A candidate of the winning round that ran out of its budget: the
    // winner may be worse than it would have been.
    if let Some(LayoutError::BudgetExhausted(d)) = last_error {
        best.diagnostics.push(d);
    }
    Ok(LayoutResult::new(best.scene, best.metrics, best.diagnostics, feedback, records))
}

/// The attempt in rounds until one has a winner in `selection`:
/// a round without one applies a space or topology
/// repair (`repair.rs`) for the next, at most `WorkBudget::refinement_rounds`
/// times; a later pass puts loops back on their documented sides, and a
/// grid with labels runs its passes once more with flow-side label
/// carriers (`Repairs::flow_carriers`). Returns
/// the last round's error (`RoundErrors::error`), which the layout fails
/// with when no round has a winner, and whose exhausted budget it reports
/// otherwise.
fn rounds(cx: &Component<'_>, selection: &mut Selection<'_>, feedback: &mut Vec<LayoutFeedback>) -> Result<Option<LayoutError>, LayoutError> {
    let request = cx.request;
    let grid = request.options.placement.is_grid();
    let single = grid || request.budget.candidates == 1;
    let mut repairs = Repairs::new(request.options.placement);
    let mut last_error = None;
    let mut spilled_error = None;
    // The single candidate's placed scopes, reused by its later rounds
    // where no repair touched them.
    let mut cache = BTreeMap::new();
    loop {
        for round in 0..=request.budget.refinement_rounds as usize {
            let searched = selection.work.searched;
            if searched >= request.budget.search_expansions && request.graph.semantic.edges.iter().any(|e| e.visible) {
                last_error = Some(LayoutError::BudgetExhausted(Diagnostic::new(
                    "route-search-budget",
                    "All candidate search expansions consumed",
                )));
                break;
            }
            // Every candidate of a round gets an equal share of what is left, so
            // candidates are independent and are judged in candidate order.
            let routed = if single { 1 } else { finish::alignments(request) };
            let share = request.budget.search_expansions.saturating_sub(searched) / routed;
            let errors = if single {
                let spec = CandidateSpec {
                    align_attachments: grid,
                    ..CandidateSpec::initial(0)
                };
                let mut router = cx.router(share);
                let result = solve_unchecked(cx, &repairs, Some(&mut cache), spec, None, None, &mut router);
                let errors = judge(selection, vec![(spec, result, router)], round)?;
                // Without a relaxed retry to come, the last round's stubs
                // that still meet a neighbour route as they lie: a drawing
                // the repairs could not part, not a failed layout
                // (`Repairs::loose_stubs`).
                if !request.budget.retry_relaxed && round == request.budget.refinement_rounds as usize && errors.iter().any(crate::routing::stub_met)
                {
                    repairs.loose_stubs = true;
                    let mut router = cx.router(share);
                    let result = solve_unchecked(cx, &repairs, Some(&mut cache), spec, None, None, &mut router);
                    repairs.loose_stubs = false;
                    judge(selection, vec![(spec, result, router)], round)?
                } else {
                    errors
                }
            } else {
                match ordering::order(cx, selection, &repairs)? {
                    Ordering::Ordered(chosen) => {
                        let results = finish::route(cx, &repairs, &[&chosen], share);
                        judge(selection, results, round)?
                    }
                    // The order could not be placed: its failures are the
                    // round's (`ordering::order` kept the invariant ones).
                    Ordering::Unplaced(errors) => errors,
                }
            };
            // This round's exhausted budget makes its last error what the
            // layout reports: then every solve is validated (`judge`). An
            // earlier round's cannot: a round whose last error is an
            // exhausted budget ends the rounds, and the error is taken
            // before they start again.
            debug_assert!(
                !matches!(last_error, Some(LayoutError::BudgetExhausted(_))),
                "a round after an exhausted budget"
            );
            let mut failures = RoundErrors::default();
            let mut scene_repair = None;
            let mut demand = None;
            for error in errors {
                match &error {
                    // A spent work meter ends the layout.
                    LayoutError::WorkLimit(_) => return Err(error),
                    LayoutError::BudgetExhausted(_) => {
                        feedback.push(LayoutFeedback::BudgetExhausted);
                    }
                    _ => {}
                }
                // A failed scene (an input limit, or an engine invariant of
                // the scene: `validate::scene_failures`) asks for a topology
                // revision at its first failure, whatever its kind, so a
                // misclassified check cannot change a layout.
                if let Some(d) = crate::validate::scene_failures(&error).map(|ds| &ds[0]) {
                    if grid && d.code == "shared-track" {
                        repairs.protect_stubs = true;
                    }
                    scene_repair.get_or_insert(LayoutFeedback::NeedTopologyRevision(TopologyDemand {
                        scope: d.scope.unwrap_or(ScopeId(0)),
                        edge: d.edge,
                        reason: d.message.clone(),
                    }));
                } else {
                    match &error {
                        // Input errors failed the layout before (`judge`,
                        // `ordering::order`).
                        LayoutError::InvalidInput(_) | LayoutError::ConstraintConflict(_) => {
                            if cfg!(debug_assertions) {
                                unreachable!("an input error after the round's input check");
                            }
                        }
                        // An engine invariant failure outside the scene
                        // discards only this candidate.
                        LayoutError::Internal(_) | LayoutError::BudgetExhausted(_) => {}
                        LayoutError::WorkLimit(_) => unreachable!("returned above"),
                        LayoutError::SearchExhausted(d) if round.is_multiple_of(2) => {
                            // From the second space repair on, a grid's label
                            // carriers also keep room off their stubs; a
                            // topology repair takes it back, so a round
                            // without it can still succeed where only the
                            // space repairs help. A round failing on scene
                            // checks alone keeps it (measured: deciding it
                            // per round instead broke a forced-grid input).
                            repairs.carrier_room = grid && round >= 2;
                            demand.get_or_insert(LayoutFeedback::NeedSpace(SpaceDemand {
                                scope: d.scope.unwrap_or(ScopeId(0)),
                                additional: request.options.rank_spacing.max(request.options.edge_clearance * 4.0),
                                target: d.space.unwrap_or_default(),
                                reason: d.message.clone(),
                            }));
                        }
                        LayoutError::SearchExhausted(d) => {
                            repairs.carrier_room = false;
                            demand.get_or_insert(LayoutFeedback::NeedTopologyRevision(TopologyDemand {
                                scope: d.scope.unwrap_or(ScopeId(0)),
                                edge: d.edge,
                                reason: d.message.clone(),
                            }));
                        }
                        // Every scene failure is handled above.
                        LayoutError::InvalidGeometry(_) => {}
                    }
                }
                failures.note(error);
            }
            if let Some(error) = failures.error() {
                last_error = Some(error);
            }
            if selection.winner.is_some() {
                crate::meter::check(crate::meter::Stage::Improvement)?;
                return Ok(last_error);
            }
            // Without a demand (only exhausted budgets or internal failures)
            // another round would repeat this one.
            // A completed alignment identifies what broke in the drawing. Use
            // its repair before the search failure of an unfinished alignment.
            let Some(demand) = scene_repair.or(demand) else {
                break;
            };
            repairs.apply(cx.h, &demand);
            feedback.push(demand);
            if matches!(last_error, Some(LayoutError::BudgetExhausted(_))) {
                break;
            }
        }
        // Authored cells whose gaps were widened for several label carriers
        // (`authored::Carriers`) try once more without that room, as their
        // gaps were sized before it: a geometry the widening disturbed
        // can leave a route no way (a forced-grid input). A failure
        // reports the first pass's error.
        if request.options.placement == Placement::Cells && !repairs.lone_carriers && several_labels(request.graph) {
            if spilled_error.is_none() {
                spilled_error = last_error.take();
            }
            last_error = None;
            let flow_carriers = repairs.flow_carriers;
            repairs = Repairs::new(request.options.placement);
            repairs.lone_carriers = true;
            repairs.flow_carriers = flow_carriers;
            cache.clear();
            continue;
        }
        // A failure reports the first pass's error.
        if spilled_error.is_none() {
            spilled_error = last_error.take();
        }
        last_error = None;
        // Then loops back on their documented sides, where spilling them
        // to other sides left no route (several loops on a small outline).
        if !repairs.documented_loops && has_node_loops(request.graph) {
            // The layout's placement stays: this pass turns a grid's borders by
            // `documented_loops` (`Repairs::apply`), not as a layered layout.
            let (lone_carriers, flow_carriers) = (repairs.lone_carriers, repairs.flow_carriers);
            repairs = Repairs::new(request.options.placement);
            repairs.documented_loops = true;
            repairs.lone_carriers = lone_carriers;
            repairs.flow_carriers = flow_carriers;
            cache.clear();
            continue;
        }
        // The last: a derived grid's passes once more with its label
        // carriers predicted on their ends' flow sides. The planned sides
        // keep carriers off loops and turned ends, but where they leave a
        // carrier no leg (or one that blocks another connector), the flow
        // sides' prediction can route: neither lays out every layout the
        // other does (jdi #599). Authored cells gained no layout from it
        // (measured), only work.
        if request.options.placement != Placement::Grid || repairs.flow_carriers || !any_label(request.graph) {
            break;
        }
        repairs = Repairs::new(request.options.placement);
        repairs.flow_carriers = true;
        cache.clear();
    }
    Ok(spilled_error.or(last_error))
}

/// A round's routed candidates judged in candidate order
/// (`Selection::initial_round`). Input errors fail the layout at once; with an exhausted
/// budget among them, every solve is validated, so the round's errors are
/// exact. Returns the round's errors in candidate order.
fn judge(selection: &mut Selection<'_>, results: Vec<finish::Routed>, round: usize) -> Result<Vec<LayoutError>, LayoutError> {
    let mut outcomes = vec![];
    for (spec, result, mut router) in results {
        match selection.consider(&spec, result, &mut router, round) {
            Err(error @ (LayoutError::InvalidInput(_) | LayoutError::ConstraintConflict(_))) => {
                return Err(error);
            }
            outcome => outcomes.push(outcome),
        }
    }
    let exact = outcomes.iter().any(|o| matches!(o, Err(LayoutError::BudgetExhausted(_))));
    selection.initial_round(outcomes, exact)
}

/// Whether two visible edges carry a measured label (`authored::Carriers`
/// widens no gap otherwise).
fn several_labels(graph: &MeasuredGraph) -> bool {
    let labelled = |e: &&Edge| e.visible && graph.edge(e.id).label.is_some_and(|s| s.width > 0.0 && s.height > 0.0);
    graph.semantic.edges.iter().filter(labelled).nth(1).is_some()
}

/// Whether a visible edge carries a measured label.
fn any_label(graph: &MeasuredGraph) -> bool {
    (graph.semantic.edges.iter()).any(|e| e.visible && graph.edge(e.id).label.is_some_and(|s| s.width > 0.0 && s.height > 0.0))
}

/// Whether a visible edge connects a node to itself.
fn has_node_loops(graph: &MeasuredGraph) -> bool {
    graph
        .semantic
        .edges
        .iter()
        .any(|e| e.visible && e.source == e.target && matches!(e.source, Endpoint::Node(_)))
}

pub(crate) fn measure(scene: &LayoutScene, metrics: &mut QualityMetrics) -> Result<(), LayoutError> {
    metrics.area = scene.bounds.width * scene.bounds.height;
    for e in &scene.edges {
        metrics.bends += e.points.len().saturating_sub(2);
        metrics.route_length += e.points.windows(2).map(|p| p[0].distance(p[1])).sum::<f64>();
    }
    if !scene.bounds.valid() || !metrics.area.is_finite() || !metrics.route_length.is_finite() {
        return Err(LayoutError::ConstraintConflict(Diagnostic::new(
            "metric-overflow",
            "Layout extents exceed the finite numerical range",
        )));
    }
    let routes = crate::geometry::SimplifiedRoutes::new(scene.edges.iter().map(|e| &e.points[..]));
    let n = scene.edges.len();
    // Every pair of routes, charged before the comparisons.
    crate::meter::charge(crate::meter::pair_units(n), crate::meter::Stage::Measurement)?;
    for i in 0..n {
        // The row's segment pairs (of routes whose bounds overlap, as all
        // of a hub's do), charged per row.
        let mut tests = 0;
        for j in i + 1..n {
            metrics.crossings += routes.slanted_tested(i, j, &mut tests);
        }
        crate::meter::charge(tests / crate::meter::SEGMENT_TESTS_PER_UNIT, crate::meter::Stage::Measurement)?;
    }
    metrics.crossings += routes.straight_crossings();
    // A route crossing itself counts like a crossing with another one.
    metrics.crossings += scene.edges.iter().map(|e| crate::geometry::self_crossings(&e.points)).sum::<usize>();
    metrics.shared_track = crate::geometry::shared_track_length(scene.edges.iter().map(|e| &e.points[..]), crate::geometry::EPSILON);
    Ok(())
}
#[cfg(test)]
mod tests;

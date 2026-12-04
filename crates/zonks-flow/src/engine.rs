//! Layout of one component: one attempt, repaired and attempted again
//! while it fails, then the compaction and balance of its winner.
//!
//! An attempt orders the component in every ordering option, judged in
//! order space (`ordering`), routes the chosen order in its first
//! alignment and, where that misjudged it, in a second (`finish`), judges
//! those candidates (`judge`) and improves the winner (`finish::improve`:
//! the trade rule over the round). A component of one candidate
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
    select::{Candidate, CandidateSpec, Phase, RoundErrors, Selection, Structure, Work},
    validate,
};
use std::collections::BTreeMap;

mod attribute;
mod compact;
mod finish;
mod ordering;
mod solve;

use attribute::{add_scope_records, attribute, placement_routes};
use ordering::Ordering;
#[cfg(test)]
use solve::solve;
use solve::solve_unchecked;
pub(crate) use solve::sort_declared;

/// A component's fixed inputs: the request, its hierarchy and its layout
/// structure.
pub(crate) struct Component<'a> {
    pub request: &'a LayoutRequest<'a>,
    pub orders: &'a crate::scope::Orders,
    pub h: &'a Hierarchy,
    pub structure: Structure,
    /// Search tables released by routed candidates, for later routers.
    pub scratch: std::cell::RefCell<Vec<crate::route::Scratch>>,
}
impl Component<'_> {
    /// A router with `share` search expansions.
    fn router(&self, share: usize) -> Router {
        let mut budget = self.request.budget;
        budget.search_expansions = share;
        let mut router = Router::new(budget, self.request.options.edge_clearance);
        if let Some(scratch) = self.scratch.borrow_mut().pop() {
            router.reuse_scratch(scratch);
        }
        router
    }
}

/// Lay out a validated graph using its checked hierarchy. Exhausted searches never leak partial scenes.
/// Also returns the work spent, failed or not; the component charges its
/// `Work::searched` against the components after it.
pub(crate) fn layout_component(request: LayoutRequest<'_>, hierarchy: &Hierarchy) -> (Result<LayoutResult, LayoutError>, Work) {
    let mut work = Work::default();
    let result = component(request, hierarchy, &mut work);
    (result, work)
}
fn component(request: LayoutRequest<'_>, hierarchy: &Hierarchy, work: &mut Work) -> Result<LayoutResult, LayoutError> {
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
        structure: match request.options.placement {
            Placement::Layered => Structure::of(&request, hierarchy),
            Placement::Grid | Placement::Cells => Structure::Sparse,
        },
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
    let (best, records) = selection.finish(|candidate, reserve| {
        if request.options.placement.is_grid() {
            return Ok(());
        }
        compact::compact(request.graph, request.options, candidate, reserve)?;
        compact::balance::balance(request.graph, request.options, candidate, reserve)
    })?;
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

/// The attempt in rounds until one has a winner (in `selection`, improved
/// by `finish::improve`): a round without one applies a space or topology
/// repair (`repair.rs`) for the next, at most `WorkBudget::refinement_rounds`
/// times; the last pass puts loops back on their documented sides. Returns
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
            let mut ordered = false;
            let errors = if single {
                let spec = CandidateSpec {
                    align_attachments: grid,
                    ..CandidateSpec::initial(0)
                };
                let mut router = cx.router(share);
                let result = solve_unchecked(cx, &repairs, Some(&mut cache), spec, None, None, &mut router);
                judge(selection, vec![(spec, result, router)], Phase::Initial, round)?
            } else {
                match ordering::order(cx, selection, &repairs)? {
                    Ordering::Ordered(orders) => {
                        let results = finish::route(cx, &repairs, &[&orders.chosen], share);
                        let errors = judge(selection, results, Phase::Initial, round)?;
                        if let Some(i) = (errors.iter()).position(|e| matches!(e, LayoutError::WorkLimit(_))) {
                            return Err(errors.into_iter().nth(i).expect("the spent meter"));
                        }
                        // The chosen order failed in every alignment: the
                        // other orders run as its runners-up (exploring
                        // beyond the budgeted search), judged by `quality`.
                        // Their failures are not the round's: the chosen
                        // order's decide its repair. Failures alignments
                        // rarely avoid skip them (`alignment_independent`).
                        let independent = !errors.is_empty() && errors.iter().all(finish::alignment_independent);
                        if selection.winner.is_none() && !independent {
                            let next = finish::next_orders(&orders);
                            let results = finish::route(cx, &repairs, &next, share);
                            let phase = Phase::RunnerUp;
                            for error in judge(selection, results, phase, round)? {
                                if let LayoutError::WorkLimit(_) = error {
                                    return Err(error);
                                }
                            }
                        }
                        ordered = true;
                        errors
                    }
                    // No ordering option could be placed: their failures
                    // are the round's.
                    Ordering::Unplaced(errors) => {
                        ordering::discard(selection, &errors);
                        errors
                    }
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
                if ordered {
                    finish::improve(selection)?;
                }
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
        // The last: loops back on their documented sides, where spilling
        // them to other sides left no route (several loops on a small
        // outline). A failure still reports the spilled layout's error.
        if repairs.documented_loops || !has_node_loops(request.graph) {
            break;
        }
        spilled_error = last_error.take();
        repairs = Repairs::default();
        repairs.documented_loops = true;
        cache.clear();
    }
    Ok(spilled_error.or(last_error))
}

/// A round's routed candidates judged in candidate order
/// (`Selection::initial_round`), counted in `phase`: `quality` picks the
/// round's winner. Input errors fail the layout at once; with an exhausted
/// budget among them, every solve is validated, so the round's errors are
/// exact. Returns the round's errors in candidate order.
fn judge(selection: &mut Selection<'_>, results: Vec<finish::Routed>, phase: Phase, round: usize) -> Result<Vec<LayoutError>, LayoutError> {
    let mut outcomes = vec![];
    for (spec, result, mut router) in results {
        match selection.consider(&spec, result, &mut router, phase, round) {
            Err(error @ (LayoutError::InvalidInput(_) | LayoutError::ConstraintConflict(_))) => {
                return Err(error);
            }
            outcome => outcomes.push(outcome),
        }
    }
    let exact = outcomes.iter().any(|o| matches!(o, Err(LayoutError::BudgetExhausted(_))));
    Ok(selection.initial_round(outcomes, exact))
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
    Ok(())
}
#[cfg(test)]
mod tests;

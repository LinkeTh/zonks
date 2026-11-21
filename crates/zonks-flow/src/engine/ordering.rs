//! The attempt's ordering stage: the component is ranked and ordered in
//! each ordering option, each judged in order space only (the crossings of
//! its layer orders and its placed area, placed as the finish routes its
//! first alignment), before anything is routed.
//!
//! The options are the layerings: dense links (every visible long connector a
//! vertex per rank) and, with labeled connectors, dense links with
//! label ranks (ELK's label dummies on a layer of their own). Each orders
//! by the full crossing reduction (`order::reduce`: barycenter sweeps with
//! restarts, greedy switching); the best (`choose`) goes to the finish.
use super::*;
use crate::select::TrackFloor;
use solve::{Placed, place};

/// An ordering stage's result: the chosen order and every placed option,
/// or the options' failures when none of them could be placed.
pub(super) enum Ordering {
    Ordered(Box<Orders>),
    Unplaced(Vec<LayoutError>),
}

/// The chosen order and the other options, for the other orders of a
/// round whose chosen order fails (`finish::next_orders`).
pub(super) struct Orders {
    pub chosen: Placed,
    /// The remaining placed options in option order.
    pub options: Vec<Placed>,
}

/// The ordering stage: every option (`options`) placed, the best chosen
/// (`choose`). A failed option is left out (an engine invariant failure is
/// kept for the result: `discard`); a spent work meter fails the layout, and
/// so do input errors.
pub(super) fn order(cx: &Component<'_>, selection: &mut Selection<'_>, repairs: &Repairs) -> Result<Ordering, LayoutError> {
    let specs = options(cx.request.graph, cx.request.options, cx.h, repairs);
    let (mut placed, errors) = sort_out(place_all(cx, repairs, specs))?;
    discard(selection, &errors);
    let Some(chosen) = choose(&placed) else {
        return Ok(Ordering::Unplaced(errors));
    };
    Ok(Ordering::Ordered(Box::new(Orders {
        chosen: placed.remove(chosen),
        options: placed,
    })))
}

/// The ordering options: the default layering (dense links) and, with a
/// visible labeled connector, also with label ranks
/// (`Variant::label_ranks`, which changes no layering without one). Each
/// is placed as the finish routes its first alignment (`finishing`), so
/// `choose` judges the area the finish routes, and the finish routes the
/// chosen placement as placed; unless a scope reads its closed children's
/// placements (`reads_children`), which the finishing spec changes: then
/// the options are placed with the spanning floor and the finish replays
/// the chosen order.
pub(super) fn options(graph: &MeasuredGraph, options: &LayoutOptions, h: &Hierarchy, repairs: &Repairs) -> Vec<CandidateSpec> {
    let sized = reads_children(options, h, repairs);
    let initial = CandidateSpec::initial(0);
    let base = if sized { initial } else { finishing(initial, 0) };
    let labeled = (graph.semantic.edges.iter()).any(|e| e.visible && graph.edge(e.id).label.is_some());
    if !labeled {
        return vec![base];
    }
    vec![
        base,
        CandidateSpec {
            variant: Variant { label_ranks: true },
            ..base
        },
    ]
}

/// Whether a scope with a child group reads its children's placed sizes or
/// ports while it is ranked or ordered: a wrapping scope's rows read their
/// sizes (`scope::ranking::wrap_isolated`); without a hierarchy sweep
/// (`scope::hierarchy_sweep`) every scope orders itself when placed,
/// against the placed ports of its closed children with a portal (links
/// reach a child only through its portals: `layering::link_ports`), and
/// so does a hierarchy with a transit a repair turned (`Repairs::turned`,
/// as `scope::hierarchy_traces` takes such a hierarchy out of the sweep).
pub(super) fn reads_children(options: &LayoutOptions, h: &Hierarchy, repairs: &Repairs) -> bool {
    let swept = crate::scope::hierarchy_sweep(options);
    let wraps = |s: &ScopePlan| s.items.iter().any(|i| matches!(i, Endpoint::Group(_)));
    let ported = |g: GroupId| !h.is_open(g) && h.portals.iter().any(|p| p.group == g);
    let ported_child = |s: &ScopePlan| (s.items.iter()).any(|i| matches!(*i, Endpoint::Group(g) if ported(g)));
    (h.scopes.iter()).any(|s| s.wraps && wraps(s))
        || (!swept && h.scopes.iter().any(ported_child))
        || (swept && (h.portals.iter()).any(|p| p.kind == PortalKind::Transit && repairs.turned(p.id)))
}

/// `specs` placed in order, up to a spent work meter (which fails the
/// layout: the options after it are not placed).
fn place_all(cx: &Component<'_>, repairs: &Repairs, specs: Vec<CandidateSpec>) -> Vec<Result<Placed, LayoutError>> {
    let mut placed = vec![];
    for spec in specs {
        let result = place(cx, repairs, None, spec, None);
        let spent = matches!(result, Err(LayoutError::WorkLimit(_)));
        placed.push(result);
        if spent {
            break;
        }
    }
    placed
}

/// Placed options in order, with the failures of those that could not be
/// placed. A spent work meter or an input error fails the layout.
fn sort_out(results: Vec<Result<Placed, LayoutError>>) -> Result<(Vec<Placed>, Vec<LayoutError>), LayoutError> {
    let (mut placed, mut errors) = (vec![], vec![]);
    for result in results {
        match result {
            Ok(p) => placed.push(p),
            Err(e) if matches!(e, LayoutError::WorkLimit(_)) || input_error(&e) => {
                return Err(e);
            }
            Err(e) => errors.push(e),
        }
    }
    Ok((placed, errors))
}

/// The engine invariant failures among the failures of left-out options,
/// kept for the result like a discarded candidate's (and failing debug
/// builds): `Selection::discarded`.
pub(super) fn discard(selection: &mut Selection<'_>, errors: &[LayoutError]) {
    for error in errors {
        if matches!(error, LayoutError::Internal(_)) && crate::validate::scene_failures(error).is_none() {
            selection.discarded(error);
        }
    }
}

/// Errors of the input itself.
fn input_error(error: &LayoutError) -> bool {
    matches!(error, LayoutError::InvalidInput(_) | LayoutError::ConstraintConflict(_))
}

/// Whether two placements share every scope's layering and layer orders,
/// whatever specs placed them (a layering a trace does not keep is told
/// apart by the spec's flags that shape it).
pub(super) fn same_orders(a: &Placed, b: &Placed) -> bool {
    let flags = |p: &Placed| p.spec.variant.label_ranks;
    a.traces.len() == b.traces.len()
        && a.traces.iter().zip(&b.traces).all(|((i, x), (j, y))| {
            i == j
                && x.layers == y.layers
                && match (&x.graph, &y.graph) {
                    (Some(p), Some(q)) => crate::scope::same_layered(p, q),
                    _ => flags(a) == flags(b),
                }
        })
}

/// The finalist with the fewest settled order crossings. A tie keeps the
/// better sweep order, then option order. An area trade can override it
/// as in the selection (`select::admitted`): a finalist `k` ≥ 1 steps
/// of `AREA_TRADE` below its placed area (`select::trade_steps_of`) with at
/// most `k` steps' more order crossings (`select::traded_crossings`; none
/// more than none); the smallest such.
fn choose(finalists: &[Placed]) -> Option<usize> {
    let sweep = |p: &Placed| p.geometries.values().map(|g| g.sweep_crossings).sum::<usize>();
    let (best_index, best) = finalists
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.order_crossings.cmp(&b.order_crossings).then_with(|| sweep(a).cmp(&sweep(b))))?;
    // None more than none.
    let allowance = |steps| match best.order_crossings {
        0 => 0,
        crossings => crate::select::traded_crossings(crossings, steps),
    };
    finalists
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            let steps = crate::select::trade_steps_of(p.area, best.area);
            steps > 0 && p.order_crossings <= best.order_crossings + allowance(steps)
        })
        .min_by(|(_, a), (_, b)| a.area.total_cmp(&b.area))
        .map(|(i, _)| i)
        .or(Some(best_index))
}

/// `spec` in alignment `k` with the bending track floor and aligned
/// attachments, as the finish routes an order.
pub(super) fn finishing(spec: CandidateSpec, k: usize) -> CandidateSpec {
    CandidateSpec {
        alignment: k,
        align_attachments: true,
        track_floor: TrackFloor::Bending,
        ..spec
    }
}

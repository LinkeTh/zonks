//! The attempt's ordering stage: the component is ranked and ordered, and
//! one layering is placed as the finish routes its first alignment, before
//! anything is routed.
//!
//! The layering is dense links (every visible long connector a vertex per
//! rank), with label ranks (ELK's label dummies on a layer of their own)
//! where a visible connector has a label. It orders by the full crossing
//! reduction (`order::reduce`: barycenter sweeps with restarts, greedy
//! switching). In the default layout the dense layering is the label-ranked
//! one's fallback where that cannot be placed (`order`).
use super::*;
use crate::select::TrackFloor;
use solve::{Placed, place};

/// An ordering stage's result: the placed order, or its failure when it
/// could not be placed.
pub(super) enum Ordering {
    Ordered(Box<Placed>),
    Unplaced(Vec<LayoutError>),
}

/// The ordering stage: the layering (`option`) placed. Where the
/// label-ranked layering cannot be placed, the default layout places the
/// dense one instead. A failure is kept for the
/// result when it is an engine invariant failure (`discard`); a spent work
/// meter fails the layout, and so do input errors.
pub(super) fn order(cx: &Component<'_>, selection: &mut Selection<'_>, repairs: &Repairs) -> Result<Ordering, LayoutError> {
    let spec = option(cx.request.graph, cx.request.options, cx.h, repairs);
    let fallback = spec.variant.label_ranks && cx.request.options.refinement;
    let error = match placed(cx, selection, repairs, spec)? {
        Ok(p) => return Ok(Ordering::Ordered(Box::new(p))),
        Err(e) => e,
    };
    if !fallback {
        return Ok(Ordering::Unplaced(vec![error]));
    }
    Ok(match placed(cx, selection, repairs, dense(spec))? {
        Ok(p) => Ordering::Ordered(Box::new(p)),
        Err(e) => Ordering::Unplaced(vec![error, e]),
    })
}

/// `spec` in the dense layering.
fn dense(spec: CandidateSpec) -> CandidateSpec {
    CandidateSpec {
        variant: Variant::default(),
        ..spec
    }
}

/// The ordering option: the layering with label ranks
/// (`Variant::label_ranks`) where a visible connector has a label, else the
/// dense one. It is placed as the finish routes its first alignment
/// (`finishing`), so the finish routes it as placed; unless a scope reads
/// its closed children's placements (`reads_children`), which the
/// finishing spec changes: then it is placed with the spanning floor and
/// the finish replays its order.
pub(super) fn option(graph: &MeasuredGraph, options: &LayoutOptions, h: &Hierarchy, repairs: &Repairs) -> CandidateSpec {
    let sized = reads_children(options, h, repairs);
    let initial = CandidateSpec::initial(0);
    let base = if sized { initial } else { finishing(initial, 0) };
    let labeled = (graph.semantic.edges.iter()).any(|e| e.visible && graph.edge(e.id).label.is_some());
    CandidateSpec {
        variant: Variant { label_ranks: labeled },
        ..base
    }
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

/// `spec` placed, or its failure (an engine invariant failure kept for the
/// result: `discard`). A spent work meter or an input error fails the
/// layout.
fn placed(
    cx: &Component<'_>,
    selection: &mut Selection<'_>,
    repairs: &Repairs,
    spec: CandidateSpec,
) -> Result<Result<Placed, LayoutError>, LayoutError> {
    match place(cx, repairs, None, spec, None) {
        Err(e) if matches!(e, LayoutError::WorkLimit(_)) || input_error(&e) => Err(e),
        Err(e) => {
            discard(selection, std::slice::from_ref(&e));
            Ok(Err(e))
        }
        ok => Ok(ok),
    }
}

/// The engine invariant failures among the failures of left-out options,
/// kept for the result like a discarded candidate's (and failing debug
/// builds): `Selection::discarded`.
fn discard(selection: &mut Selection<'_>, errors: &[LayoutError]) {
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

//! The attempt's finish: the chosen order routed in its first alignment as
//! the ordering stage placed it (with the bending track floor; replayed
//! with it where a scope reads its children's placements, which the
//! ordering stage then placed with the spanning floor), the other
//! alignments, replaying the order, only where no alignment so far gave a
//! valid solve (`escalates`). The first alignment already is the
//! straightest of the four (`place::straightest`).
use super::ordering::finishing;
use super::*;
use crate::select::Unchecked;
use solve::Placed;

/// The alignments the finish may route an order in: the first
/// `WorkBudget::candidates`, at most all four (`route` routes only the
/// first of them unless it gives no valid solve). The round's
/// search budget is shared equally among them (`engine::rounds`), so a
/// round never searches beyond it.
pub(super) fn alignments(request: &LayoutRequest<'_>) -> usize {
    (request.budget.candidates as usize).min(4)
}
/// The alignment routed second (`route`): alignment 1 (rightward
/// upper).
const SECOND: usize = 1;

/// A routed solve as the selection judges it.
pub(super) type Routed = (CandidateSpec, Result<Unchecked, LayoutError>, Router);

/// Each of `orders` routed with the bending track floor
/// (`ordering::finishing`; in the alignment it was placed in as placed, in
/// the others replayed) with `share` search expansions, unchecked, in
/// candidate order: in its first alignment; where that gave no valid solve
/// (`escalates`) and did not fail in a way the alignment rarely changes
/// (`alignment_independent`), in the others of the first
/// `WorkBudget::candidates` (at most four) until one does.
pub(super) fn route(cx: &Component<'_>, repairs: &Repairs, orders: &[&Placed], share: usize) -> Vec<Routed> {
    let all = alignments(cx.request);
    let mut out = vec![];
    for &order in orders {
        let one = |k: usize| {
            let spec = finishing(order.spec, k);
            let mut router = cx.router(share);
            // An order placed as this alignment places it is routed as placed.
            let result = if spec == order.spec {
                solve::route(cx, repairs, order, &mut router)
            } else {
                solve_unchecked(cx, repairs, None, spec, Some(&order.traces), None, &mut router)
            };
            (spec, result, router)
        };
        // A spent work meter fails the layout: nothing after it is routed.
        let spent = |routed: &[Routed]| (routed.iter()).any(|(_, r, _)| matches!(r, Err(LayoutError::WorkLimit(_))));
        let mut routed = vec![one(0)];
        if all > SECOND && !spent(&routed) && !routed[0].1.as_ref().is_err_and(alignment_independent) && escalates(cx, &mut routed) {
            routed.push(one(SECOND));
            let mut k = SECOND + 1;
            while k < all && !spent(&routed) && !has_valid(cx, &mut routed) {
                routed.push(one(k));
                k += 1;
            }
        }
        let stop = spent(&routed);
        out.extend(routed);
        if stop {
            break;
        }
    }
    out
}

/// Whether `error` is one another alignment of its order rarely avoids: no
/// visibility path in the scope's geometry (or none in the search window),
/// which a repair changes. Its round goes straight to that repair, without
/// the other alignments.
pub(super) fn alignment_independent(error: &LayoutError) -> bool {
    matches!(error, LayoutError::SearchExhausted(d) if d.code == "no-visibility-path")
}

/// The routed crossings and order crossings of the valid solve with the
/// fewest routed crossings among `routed`, if any. The complete solves are
/// validated in that order up to the first valid one (`Unchecked`; the
/// selection validates in its own order); an invalid one becomes its
/// validation error.
fn has_valid(cx: &Component<'_>, routed: &mut [Routed]) -> bool {
    let mut complete: Vec<&mut Result<Unchecked, LayoutError>> =
        (routed.iter_mut()).map(|(_, result, _)| result).filter(|result| result.is_ok()).collect();
    // Stable: candidate order on ties.
    complete.sort_by_key(|result| result.as_ref().map_or(usize::MAX, |u| u.get().metrics.crossings));
    for result in complete {
        let Ok(u) = result else {
            continue;
        };
        match u.validate(cx.request) {
            Ok(()) => return true,
            Err(error) => *result = Err(error),
        }
    }
    false
}

/// Whether the routed alignments of an order failed it (`route`): none is
/// a complete and valid solve. More routed crossings than the layer orders
/// no longer route another alignment: the first is the straightest
/// (maintainer, 2026-12-06: about 8 % of a layout for about 1 % more
/// crossings).
fn escalates(cx: &Component<'_>, routed: &mut [Routed]) -> bool {
    !has_valid(cx, routed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chain 0 -> 1 -> 2 and a long edge 0 -> 2 beside 1, its order routed
    /// in alignment 1: the component and that route.
    fn with_route(test: impl FnOnce(&Component<'_>, &Candidate, CandidateSpec)) {
        let mut graph = MeasuredGraph::default();
        for n in 0..3 {
            graph.add_node(Node::new(n), NodeMeasurement::new(n, 60.0, 30.0));
        }
        for (i, (s, t)) in [(0, 1), (1, 2), (0, 2)].into_iter().enumerate() {
            graph.add_edge(
                Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
                EdgeMeasurement::new(i as u32),
            );
        }
        let options = LayoutOptions::default();
        let request = LayoutRequest::new(&graph, &options);
        let h = Hierarchy::build(&graph, &options).unwrap();
        let cx = Component {
            request: &request,
            orders: &crate::scope::Orders::default(),
            h: &h,
            validation: crate::components::Validation::Each,
            scratch: Default::default(),
        };
        let repairs = Repairs::default();
        let order = solve::place(&cx, &repairs, None, CandidateSpec::initial(1), None).unwrap();
        let spec = finishing(order.spec, 1);
        let placed = solve::place(&cx, &repairs, None, spec, Some(&order.traces)).unwrap();
        let mut router = cx.router(usize::MAX);
        let routed = solve::route(&cx, &repairs, &placed, &mut router).unwrap().check(cx.request).unwrap();
        test(&cx, &routed, spec);
    }

    /// `routed` with `crossings` (none: a failed route) and a router that
    /// spent `expanded` search expansions.
    fn alignment(cx: &Component<'_>, routed: &Candidate, spec: CandidateSpec, crossings: Option<usize>, expanded: usize) -> Routed {
        let result = crossings
            .map(|c| {
                let mut candidate = routed.clone();
                candidate.metrics.crossings = c;
                Unchecked::new(candidate, true)
            })
            .ok_or_else(|| LayoutError::SearchExhausted(Diagnostic::new("test", "no route")));
        let mut router = cx.router(0);
        router.expanded = expanded;
        (spec, result, router)
    }

    #[test]
    fn only_a_missing_valid_solve_escalates() {
        with_route(|cx, routed, spec| {
            let order = routed.metrics.crossings;
            let escalated = |crossings: &[Option<usize>]| {
                let mut near: Vec<Routed> = (crossings.iter()).map(|&c| alignment(cx, routed, spec, c, 0)).collect();
                escalates(cx, &mut near)
            };
            assert!(!escalated(&[Some(order)]));
            // More routed crossings than the order: no other alignment.
            assert!(!escalated(&[Some(order + 1)]));
            assert!(!escalated(&[Some(order + 2), Some(order)]));
            // Without a complete solve, every alignment is judged.
            assert!(escalated(&[None]));
            assert!(escalated(&[]));
            // A best solve that reached its crossings by rerouting routes
            // that crossed twice does not escalate.
            let mut rerouted = routed.clone();
            rerouted.metrics.crossings = order;
            rerouted.metrics.routing.rerouted = 1;
            let mut near = [(spec, Ok(Unchecked::new(rerouted, true)), cx.router(0))];
            assert!(!escalates(cx, &mut near));
            // An invalid solve (validated here) is none: its validation
            // error replaces it.
            let mut broken = routed.clone();
            broken.scene.edges[0].points.truncate(1);
            let mut near = [(spec, Ok(Unchecked::new(broken, false)), cx.router(0))];
            assert!(escalates(cx, &mut near));
            assert!(near[0].1.is_err());
        });
    }
}

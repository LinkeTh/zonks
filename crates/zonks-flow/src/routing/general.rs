//! The general router for segments no plan covers: a clear straight or
//! L-shaped route, the long-edge corridor in legs (with a staircase and a
//! band-by-band fallback), or an unrestricted search; labeled segments are
//! searched through their carrier.
use super::Inputs;
use crate::{
    diagnostics::*,
    geometry::*,
    hierarchy::*,
    labels::LabelReservation,
    model::*,
    route::{self, Router, RoutingSpace},
};

/// The expansions a long edge's search may use after its corridor failed.
const FALLBACK_EXPANSIONS: usize = 200_000;
/// The expansions one corridor leg may use before it takes a staircase.
pub(super) const LEG_EXPANSIONS: usize = 50_000;
/// The expansions an improvement probe may use: it only tries to beat a
/// feasible lane or corridor route, so it must not consume the budget the
/// remaining connectors need.
pub(super) const PROBE_EXPANSIONS: usize = 20_000;

/// Whether a failed search leads to the staircase and banded fallbacks
/// (`route::fallback_eligible`): it met a cap or the target probe proved its
/// window sealed, which a full search might only have concluded after a cap.
fn takes_fallback(d: &Diagnostic) -> bool {
    route::fallback_eligible(&d.code)
}

/// An unlabeled segment's route from its source stub to its target stub
/// (the source stub excluded).
#[expect(clippy::too_many_arguments)]
pub(super) fn route(
    cx: &Inputs<'_>,
    router: &mut Router,
    space: &mut RoutingSpace,
    edge: EdgeId,
    segment: &ScopeSegment,
    a: route::Dock,
    b: route::Dock,
    lane: Option<&super::LabelParts>,
    methods: &mut RoutingMethods,
) -> Result<Vec<Point>, LayoutError> {
    let id = Some(edge);
    // The ordered long-edge corridor is a preference, not a feasibility
    // claim: a clear straight or L-shaped route that crosses nothing is
    // never worse.
    let entry = Some(route::delta(a.point, a.stub));
    let exit = Some(route::delta(b.stub, b.point));
    if let Some(path) = router.direct(space, id, a.stub, b.stub, entry, exit) {
        methods.direct += 1;
        return Ok(path);
    }
    let corridor = cx.corridors.get(&(segment.scope, edge));
    let normal = |p: &[Point]| {
        let mut p = [&[a.point][..], p, &[b.point]].concat();
        simplify(&mut p);
        (space.crossings(&p), p.len().saturating_sub(2))
    };
    let legs = match corridor {
        Some(waypoints) => corridor_legs(router, space, id, a, b, waypoints)?,
        None => None,
    };
    // A lane whose channels left pieces unplanned: its planned pieces with
    // the missing ones searched, when the route they make is clear. It
    // replaces the corridor's legs only when it saves crossings (its
    // searched pieces may bend more than the legs), so it is searched only
    // where the legs failed or cross something.
    let crossed = legs.as_ref().map(|l| normal(l).0);
    let lane = lane
        .and_then(|l| Some((l.slots.as_ref()?, &l.trunks)))
        .filter(|_| crossed.is_none_or(|c| c > 0));
    let partial = match lane {
        Some((slots, trunks)) => (slots.parts(router, space, edge)?)
            .and_then(|mut parts| parts.pop())
            .filter(|path| space.clear_sharing(edge, space.committed_len(), path, trunks)),
        None => None,
    };
    if lane.is_some() && partial.is_none() {
        methods.lane_rejected += 1;
        router.probe.flag(edge, segment.scope, "lane_rejected");
    }
    let (legs, from_lane) = match (partial, legs) {
        (Some(lane), Some(legs)) if crossed.is_some_and(|c| c <= normal(&lane).0) => (Some(legs), false),
        (Some(lane), _) => (Some(lane), true),
        (None, legs) => (legs, false),
    };
    if let Some(result) = legs {
        // The corridor follows the order the layers were given, but its
        // dummies may sit far off the connector's way (a loop through
        // empty space); an unrestricted search replaces it when strictly
        // better in crossings, then bends.
        let incumbent = normal(&result);
        // A route without crossings at the fewest bends its docks allow
        // cannot be beaten: no probe.
        let unbeatable = incumbent.0 == 0 && incumbent.1 <= fewest_bends(a.point, a.stub, b.stub, b.point);
        let searched = if unbeatable {
            Err(LayoutError::SearchExhausted(Diagnostic::new(
                "probe-skipped",
                "The corridor route cannot be improved",
            )))
        } else {
            router.capped(PROBE_EXPANSIONS, |r| r.path(space, id, a.stub, b.stub, entry, exit))
        };
        match searched {
            Ok(p) if normal(&[vec![a.stub], p.clone()].concat()) < incumbent => {
                methods.search += 1;
                return Ok(p);
            }
            Err(error @ LayoutError::BudgetExhausted(_)) => return Err(error),
            _ => {}
        }
        if from_lane {
            methods.lane += 1;
        } else {
            methods.corridor += 1;
        }
        return Ok(result);
    }
    methods.search += 1;
    // Without a corridor there is no fallback: a sealed target fails. The
    // target probe ends such a search before the budget
    // (`route-search-budget`) or the meter does, and the failure leaves
    // routing as `no-visibility-path`, a `SearchExhausted`: the engine then
    // asks for space or a topology revision and runs a repair round instead
    // of discarding the candidate (a failure that may then succeed).
    if corridor.is_none() {
        return router.path(space, id, a.stub, b.stub, entry, exit);
    }
    long_search(router, space, id, a.stub, b.stub, entry, exit)
}

/// A long edge whose corridor failed: a search across its whole reach may
/// use FALLBACK_EXPANSIONS; beyond that, or when the target probe finds the
/// grid sealed, it crosses the rows between its ends band by band.
fn long_search(
    router: &mut Router,
    space: &RoutingSpace,
    id: Option<EdgeId>,
    start: Point,
    end: Point,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Result<Vec<Point>, LayoutError> {
    match router.limited(FALLBACK_EXPANSIONS, |r| r.path(space, id, start, end, entry, exit)) {
        // A full grid can exhaust its coordinate lines while the narrower
        // bands expose a path. This is the last attempt for this corridor.
        Err(LayoutError::SearchExhausted(d)) if takes_fallback(&d) || d.code == "no-visibility-path" => {
            banded_or(router.banded(space, id, start, end, entry, exit, LEG_EXPANSIONS), d)
        }
        other => other,
    }
}

/// A route through the corridor's waypoints in legs, from the source stub
/// (included) to the target stub; `None` when a leg fails. An exhausted
/// budget stays an error.
fn corridor_legs(
    router: &mut Router,
    space: &RoutingSpace,
    id: Option<EdgeId>,
    a: route::Dock,
    b: route::Dock,
    waypoints: &[Point],
) -> Result<Option<Vec<Point>>, LayoutError> {
    let mut waypoints = waypoints.to_vec();
    let first = waypoints.first().unwrap();
    let last = waypoints.last().unwrap();
    if a.stub.distance(*last) < a.stub.distance(*first) {
        waypoints.reverse();
    }
    let mut result = vec![a.stub];
    let count = waypoints.len();
    for (i, p) in waypoints.into_iter().chain([b.stub]).enumerate() {
        // Legs repeat their start point; use the last real move.
        let entry = result
            .windows(2)
            .rev()
            .map(|w| route::delta(w[0], w[1]))
            .find(|d| d.x.abs() + d.y.abs() > EPSILON)
            .or(Some(route::delta(a.point, a.stub)));
        let exit = (i == count).then(|| route::delta(b.stub, b.point));
        let from = *result.last().unwrap();
        let leg = match router.limited(LEG_EXPANSIONS, |r| r.path(space, id, from, p, entry, exit)) {
            // A leg too long for the search grid (a dummy placed far
            // across the layout) takes a staircase instead of failing the
            // corridor.
            Err(LayoutError::SearchExhausted(d)) if takes_fallback(&d) => match router.staircase(space, id, from, p, entry, exit) {
                Some(stairs) => Ok(stairs),
                None => banded_or(router.banded(space, id, from, p, entry, exit, LEG_EXPANSIONS), d),
            },
            other => other,
        };
        match leg {
            Ok(part) => result.extend(part),
            Err(LayoutError::BudgetExhausted(d)) => return Err(LayoutError::BudgetExhausted(d)),
            Err(_) => return Ok(None),
        }
    }
    Ok(Some(result))
}

/// A lower bound on the bends of an orthogonal route that leaves `start`
/// towards `stub` and arrives at `end` from `last`: none when both run along
/// one line in one direction, one when they are perpendicular, otherwise two.
fn fewest_bends(start: Point, stub: Point, last: Point, end: Point) -> usize {
    let (d, e) = (route::delta(start, stub), route::delta(last, end));
    if (d.x * e.y - d.y * e.x).abs() > EPSILON {
        return 1;
    }
    let along = d.x * e.x + d.y * e.y > 0.0;
    let gap = route::delta(start, end);
    let aligned = (d.x * gap.y - d.y * gap.x).abs() <= EPSILON * (d.x.abs() + d.y.abs()).max(1.0);
    if along && aligned { 0 } else { 2 }
}
/// A banded route, or the search failure it replaced (an exhausted budget
/// stays a budget failure).
fn banded_or(banded: Result<Vec<Point>, LayoutError>, replaced: Diagnostic) -> Result<Vec<Point>, LayoutError> {
    match banded {
        Err(error @ LayoutError::BudgetExhausted(_)) => Err(error),
        Err(_) => Err(LayoutError::SearchExhausted(replaced)),
        ok => ok,
    }
}
/// A labeled segment's route from its source stub to its target stub (the
/// source stub excluded), searched in two legs through the label's carrier.
/// Only the explicit carrier may enter its label envelope. The first leg is
/// left committed so that the second does not run along it.
pub(super) fn label_route(
    router: &mut Router,
    space: &mut RoutingSpace,
    edge: EdgeId,
    a: route::Dock,
    b: route::Dock,
    label: &LabelReservation,
) -> Result<Vec<Point>, LayoutError> {
    let id = Some(edge);
    let carrier = route::delta(label.carrier_start, label.carrier_end);
    let mut p = router.path(space, id, a.stub, label.carrier_start, Some(route::delta(a.point, a.stub)), Some(carrier))?;
    p.push(label.carrier_end);
    space.commit(&p);
    p.extend(router.path(space, id, label.carrier_end, b.stub, Some(carrier), Some(route::delta(b.stub, b.point)))?);
    Ok(p)
}

#[cfg(test)]
mod tests;

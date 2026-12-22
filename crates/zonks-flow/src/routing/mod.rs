//! Routing a placed candidate: the routing spaces (`space`), the planned
//! channels and lanes of each scope (`plan`), the routes assembled in
//! declaration order (`assemble`) and the general router for everything no
//! plan covers (`general`).
mod assemble;
mod general;
mod plan;
mod space;
pub(crate) mod stairs;

use crate::{
    attach,
    diagnostics::*,
    docks::{Docks, EdgeFacts, SceneIndex},
    geometry::*,
    hierarchy::*,
    labels::LabelReservation,
    model::*,
    route::Router,
};
use std::collections::{BTreeMap, BTreeSet};

/// The message of a grid end whose stub meets a neighbour
/// (`assemble::routes`): a `blocked-terminal` the repairs may not part.
const STUB_MEETS: &str = "A terminal's stub meets a neighbouring item, label or arrowhead";

/// Whether `error` is a grid stub meeting a neighbour (`Inputs::check_stubs`).
pub(crate) fn stub_met(error: &LayoutError) -> bool {
    matches!(error, LayoutError::SearchExhausted(d) if d.code == "blocked-terminal" && d.message == STUB_MEETS)
}

/// What routing reads: the placed candidate and its attachments.
pub(crate) struct Inputs<'a> {
    /// A retry keeps other routes off the immovable stubs (portals and items).
    pub protect_stubs: bool,
    /// A grid end whose stub meets a neighbour fails its route with a
    /// space demand (`Repairs::loose_stubs` turns it off).
    pub check_stubs: bool,
    pub request: &'a LayoutRequest<'a>,
    pub h: &'a Hierarchy,
    pub regions: &'a BTreeMap<ScopeId, Rect>,
    pub reservations: &'a BTreeMap<EdgeId, LabelReservation>,
    pub corridors: &'a BTreeMap<(ScopeId, EdgeId), Vec<Point>>,
    pub docks: &'a Docks,
    pub index: &'a SceneIndex,
    pub facts: &'a EdgeFacts<'a>,
    /// The portals whose place a border port fixed in their group's
    /// layering (`ScopeGeometry::border_ports`): their corridors are
    /// planned (`plan::border_end`).
    pub border_ports: &'a BTreeSet<PortalId>,
    /// Every semantic endpoint's marker envelope (`attach::marker_envelopes`).
    pub markers: &'a [(EdgeId, Rect)],
}

/// Segments routed before the general router, dock to dock, and how.
type PlannedRoutes = BTreeMap<(EdgeId, ScopeId), (Vec<Point>, assemble::Planned)>;
/// A labeled corridor, chosen at its connector's turn.
struct LabelParts {
    /// Its parts before and after the carrier.
    parts: Vec<Vec<Point>>,
    /// The merged trunks they may share.
    trunks: Vec<(EdgeId, (Point, Point))>,
    /// Whether its column changes between layers.
    chain: bool,
    /// A lane whose gap channels left pieces unplanned (`parts` empty, and
    /// unlabeled lanes too): its pieces, routed at the connector's turn.
    slots: Option<assemble::Slots>,
}

/// Route every visible connector of a placed candidate into `scene`.
pub(crate) fn route_scene(cx: &Inputs<'_>, scene: &mut LayoutScene, router: &mut Router) -> Result<RoutingMethods, LayoutError> {
    let h = cx.h;
    let mut methods = RoutingMethods::default();
    // Reserve *all* marker envelopes before routing the first connector, so
    // an early route cannot steal clearance from a later edge's arrowhead.
    let mut spaces = space::build(cx, cx.markers);
    let mut planned = PlannedRoutes::new();
    let mut label_lanes = BTreeMap::<(EdgeId, ScopeId), LabelParts>::new();
    for scope in h.scopes.iter().filter(|s| !s.open) {
        plan::scope(cx, scope, &mut spaces, router, &mut methods, &mut planned, &mut label_lanes)?;
    }
    // The labeled lanes' parts and carriers and the lanes' planned pieces
    // with the runs between, until their connectors' turn.
    let mut pending = BTreeMap::<ScopeId, Vec<(EdgeId, Point, Point)>>::new();
    for (&(edge, scope), lane) in &label_lanes {
        let runs: Vec<Vec<Point>> = match &lane.slots {
            Some(slots) => slots.planned(),
            None => vec![lane.parts.concat()],
        };
        let runs = runs.iter().flat_map(|r| r.windows(2).map(|w| (edge, w[0], w[1])));
        pending.entry(scope).or_default().extend(runs);
    }
    for (scope, runs) in pending {
        spaces.get_mut(&scope).expect("a planned scope's space").set_pending(runs);
    }
    router.probe.with(|probe| {
        probe.planned = planned.iter().map(|(&k, v)| (k, v.0.clone())).collect();
        probe.planned_done = true;
        // Assembled labeled lanes, dock to dock (their carriers between).
        for (&(edge, scope), lane) in label_lanes.iter().filter(|(_, l)| l.slots.is_none()) {
            let Some(segment) = h[scope].segments.iter().find(|s| s.edge == edge) else {
                continue;
            };
            let mut path = vec![cx.docks.dock(segment, true).point];
            path.extend(lane.parts.concat());
            path.push(cx.docks.dock(segment, false).point);
            simplify(&mut path);
            probe.planned.insert((edge, scope), path);
        }
    });
    assemble::routes(cx, scene, &mut spaces, planned, &label_lanes, router, &mut methods)?;
    attach::record_open_portals(cx.request, h, scene, cx.index)?;
    Ok(methods)
}

/// Where a segment's failed route needs more space: the side of a boundary
/// of its own scope it ends on, the rank gap between its ends, or the scope.
/// `end` names the end whose stub was blocked (the source: true), if known:
/// only a blocked boundary end asks for its boundary side.
fn failure_target(cx: &Inputs<'_>, segment: &ScopeSegment, end: Option<bool>) -> SpaceTarget {
    let h = cx.h;
    [(segment.source, true), (segment.target, false)]
        .iter()
        .filter(|&&(_, source)| end.is_none_or(|end| end == source))
        .map(|&(term, _)| term)
        .find_map(|term| {
            if let Terminal::Boundary(id) = &term
                && h[segment.scope].group == Some(h.portals[id.0 as usize].group)
            {
                Some(SpaceTarget::BoundarySide {
                    side: cx.index.portals[id].side,
                })
            } else {
                None
            }
        })
        .unwrap_or_else(|| {
            let rank = |term| {
                h.project(segment.scope, term)
                    .and_then(|item| cx.index.items.get(&item))
                    .map(|item| item.rank)
            };
            rank(segment.source)
                .zip(rank(segment.target))
                .filter(|(a, b)| a != b)
                .map_or(SpaceTarget::Scope, |(a, b)| {
                    // A blocked end needs the gap beside it (the ends may lie
                    // several gaps apart, beyond a label's layer).
                    let after_rank = match end {
                        Some(source) => {
                            let (at, other) = if source { (a, b) } else { (b, a) };
                            if at > other { at - 1 } else { at }
                        }
                        None => a.min(b),
                    };
                    SpaceTarget::RankGap { after_rank }
                })
        })
}

pub(super) fn with_edge(error: LayoutError, edge: EdgeId, scope: ScopeId, target: SpaceTarget) -> LayoutError {
    match error {
        LayoutError::SearchExhausted(mut d) => {
            // A route the target probe proved impossible reports what a
            // search that exhausts its grid reports.
            if d.code == crate::route::PROBE_UNREACHABLE {
                d = Diagnostic::new(
                    "no-visibility-path",
                    "No route in the current scope geometry; revise space or attachment sides",
                );
            }
            d.edge = Some(edge);
            d.scope = Some(scope);
            d.space = Some(target);
            LayoutError::SearchExhausted(d)
        }
        LayoutError::BudgetExhausted(mut d) => {
            d.edge = Some(edge);
            d.scope = Some(scope);
            d.space = Some(target);
            LayoutError::BudgetExhausted(d)
        }
        other => other,
    }
}

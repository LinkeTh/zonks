//! Scoped repair state. Ancestors repack changed boxes; siblings retain geometry.
use crate::{diagnostics::*, geometry::*, hierarchy::Hierarchy, model::*};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(crate) struct Repairs {
    /// A previous grid candidate routed one edge over another's stub.
    pub protect_stubs: bool,
    /// The last round of a pass, once more after its stubs met their
    /// neighbours (`routing::stub_met`): a grid end whose stub meets one
    /// no longer asks for room, so a drawing the repairs could not part
    /// routes as before instead of failing.
    pub loose_stubs: bool,
    /// A grid round after a failed route search (every other one, from the
    /// second space repair on): label carriers on a connector's first or last
    /// leg keep room for a jog off its stub.
    pub carrier_room: bool,
    pub dirty: BTreeSet<ScopeId>,
    gaps: BTreeMap<(ScopeId, i64), f64>,
    boundaries: BTreeMap<(ScopeId, Side), f64>,
    scopes: BTreeMap<ScopeId, f64>,
    edges: BTreeMap<(ScopeId, EdgeId), usize>,
    portals: BTreeMap<PortalId, usize>,
    placement: Placement,
    /// Every loop on its documented side (`spacing::end_sides` without
    /// spilling): the engine's last repair when no candidate succeeds.
    /// This pass also turns the grid borders that topology repairs name
    /// (`apply`), but none on a face the input requests.
    pub documented_loops: bool,
    /// Authored cells without `Carriers::room` (jdi #358): the pass after
    /// every round failed with a gap widened for several label carriers.
    /// Its gaps are sized as before that widening, so a layout that routed
    /// without it does not fail because of it.
    pub lone_carriers: bool,
    /// Grid label carriers predict every item end on its flow side, not
    /// on its planned one (`scope::grid::labels::place`): the passes once
    /// more after every pass with the planned sides failed (jdi #599).
    pub flow_carriers: bool,
    /// The layout's outline searches (no repair state): the repairs reach
    /// every question of a node side's room (`spacing::end_sides`).
    pub diagonals: crate::docks::Diagonals,
}
impl Repairs {
    pub fn new(placement: Placement) -> Self {
        Self {
            placement,
            ..Self::default()
        }
    }
    pub fn placement(&self) -> Placement {
        self.placement
    }
    /// A carrier-room round (`carrier_room`) of a pass after the first
    /// (`lone_carriers`, `documented_loops`): label carriers of a grid
    /// also keep turning room beyond the stub tips
    /// (`scope::grid::labels::place`). Only there: a layout the first
    /// pass routes stays as it was (measured: from the first pass's
    /// carrier-room rounds on, forced-grid layouts that routed in later
    /// rounds routed earlier, with more crossings).
    pub fn turning_room(&self) -> bool {
        self.carrier_room && (self.lone_carriers || self.documented_loops)
    }
    fn invalidate(&mut self, h: &Hierarchy, mut scope: ScopeId) {
        loop {
            self.dirty.insert(scope);
            let Some(parent) = h[scope].parent else {
                break;
            };
            scope = parent;
        }
    }
    pub fn apply(&mut self, h: &Hierarchy, feedback: &LayoutFeedback) {
        self.dirty.clear();
        match feedback {
            LayoutFeedback::NeedSpace(d) => {
                match d.target {
                    SpaceTarget::RankGap { after_rank } => *self.gaps.entry((d.scope, after_rank)).or_default() += d.additional,
                    SpaceTarget::BoundarySide { side } => *self.boundaries.entry((d.scope, side)).or_default() += d.additional,
                    SpaceTarget::Scope => *self.scopes.entry(d.scope).or_default() += d.additional,
                }
                self.invalidate(h, d.scope);
            }
            LayoutFeedback::NeedTopologyRevision(d) => {
                if let Some(edge) = d.edge {
                    // Terminals are keyed by the segment's (layout) scope; a
                    // demand may name an open group, whose edges its nearest
                    // closed ancestor lays out (the validator reports the
                    // containment owner).
                    let scope = h[d.scope].layout;
                    *self.edges.entry((scope, edge)).or_default() += 1;
                    for p in h.portals.iter().filter(|p| p.edge == edge) {
                        // A grid border follows its connector's requested side,
                        // except in the last pass (`documented_loops`), where
                        // the border turns too: a failure there reports the
                        // spilled layout's error, so turning cannot cost a layout
                        // (measured: authored cells fail without it). Not one
                        // on a face the input requests: that end fails
                        // `requested-side` on any other face, so the pass's
                        // candidate failed whatever else it repaired (jdi
                        // #553). A face authored cells derive (FUZZ_CELLS seed
                        // 9697 routes only with it turned) still turns.
                        if self.placement == Placement::Layered || (self.documented_loops && p.requested.is_none()) {
                            *self.portals.entry(p.id).or_default() += 1;
                        }
                        self.invalidate(h, h.scope(Some(p.group)));
                    }
                }
                self.invalidate(h, d.scope);
            }
            _ => {}
        }
    }
    pub fn gap(&self, scope: ScopeId, rank: i64) -> f64 {
        self.gaps.get(&(scope, rank)).copied().unwrap_or(0.0) + self.extra(scope)
    }
    /// Every rank gap repair of `scope`, summed (authored cells widen all
    /// their gaps by it: their ranks are no tracks of their own).
    pub fn rank_gaps(&self, scope: ScopeId) -> f64 {
        self.gaps.range((scope, i64::MIN)..=(scope, i64::MAX)).map(|(_, g)| g).sum()
    }
    pub fn extra(&self, scope: ScopeId) -> f64 {
        self.scopes.get(&scope).copied().unwrap_or(0.0)
    }
    pub fn boundary(&self, scope: ScopeId, mut insets: Insets) -> Insets {
        for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
            let value = crate::spacing::get(insets, side) + self.boundaries.get(&(scope, side)).copied().unwrap_or(0.0) + self.extra(scope);
            crate::spacing::set_max(&mut insets, side, value);
        }
        insets
    }
    pub fn terminal_side(&self, scope: ScopeId, edge: EdgeId, side: Side) -> Side {
        rotate(side, self.edges.get(&(scope, edge)).copied().unwrap_or(0))
    }
    pub fn portal_side(&self, portal: PortalId, side: Side) -> Side {
        rotate(side, self.portals.get(&portal).copied().unwrap_or(0))
    }
    /// Whether a repair turned `portal` off whichever side it faces
    /// (`portal_side` moves every side or none).
    pub fn turned(&self, portal: PortalId) -> bool {
        self.portals.get(&portal).is_some_and(|times| times % 4 != 0)
    }
    /// A repair that rotates `portal`'s side `times` steps (tests).
    #[cfg(test)]
    pub fn rotate_portal(&mut self, portal: PortalId, times: usize) {
        *self.portals.entry(portal).or_default() += times;
    }
}
fn rotate(mut side: Side, times: usize) -> Side {
    for _ in 0..times % 4 {
        side = match side {
            Side::Left => Side::Right,
            Side::Right => Side::Bottom,
            Side::Bottom => Side::Top,
            Side::Top => Side::Left,
        };
    }
    side
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A topology repair turns a grid's border only in the last pass
    /// (`documented_loops`), whose `Repairs` keep the layout's placement.
    #[test]
    fn a_grid_border_turns_only_in_the_documented_loops_pass() {
        let mut g = MeasuredGraph::default();
        g.add_group(Group::new(100), GroupMeasurement::new(100));
        let mut inner = Node::new(1);
        inner.parent = Some(GroupId(100));
        g.add_node(inner, NodeMeasurement::new(1, 60.0, 30.0));
        g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
        g.add_edge(
            Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
            EdgeMeasurement::new(0),
        );
        let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
        let portal = h.portals.iter().find(|p| p.edge == EdgeId(0)).unwrap().id;
        let demand = LayoutFeedback::NeedTopologyRevision(TopologyDemand {
            scope: ScopeId(0),
            edge: Some(EdgeId(0)),
            reason: String::new(),
        });
        let turned = |placement: Placement, documented_loops: bool| {
            let mut repairs = Repairs::new(placement);
            repairs.documented_loops = documented_loops;
            repairs.apply(&h, &demand);
            assert_eq!(repairs.placement(), placement);
            repairs.turned(portal)
        };
        assert!(turned(Placement::Layered, false));
        assert!(!turned(Placement::Cells, false));
        assert!(turned(Placement::Cells, true));
        assert!(!turned(Placement::Grid, false));
        assert!(turned(Placement::Grid, true));
    }

    /// The documented-loops pass turns no group endpoint's border on a face
    /// the input requests, which would fail `requested-side` (jdi #553), but
    /// one on a face authored cells derive (`scope::grid::sided`): the input
    /// does not request it (FUZZ_CELLS seed 9697 routes only with it turned).
    #[test]
    fn the_documented_loops_pass_turns_only_unrequested_group_ends() {
        let options = LayoutOptions {
            placement: Placement::Cells,
            ..LayoutOptions::default()
        };
        let demand = LayoutFeedback::NeedTopologyRevision(TopologyDemand {
            scope: ScopeId(0),
            edge: Some(EdgeId(0)),
            reason: String::new(),
        });
        for requested in [None, Some(Side::Left)] {
            let mut g = MeasuredGraph::default();
            g.add_group(Group::new(100), GroupMeasurement::new(100));
            let mut inner = Node::new(1);
            inner.parent = Some(GroupId(100));
            g.add_node(inner, NodeMeasurement::new(1, 60.0, 30.0));
            g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
            let mut edge = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Group(GroupId(100)));
            edge.target_side = requested;
            g.add_edge(edge, EdgeMeasurement::new(0));
            for item in [Endpoint::Node(NodeId(0)), Endpoint::Group(GroupId(100)), Endpoint::Node(NodeId(1))] {
                g.semantic.cells.push(CellPlacement::new(item));
            }
            let h = Hierarchy::build(&g, &options).unwrap();
            // The cells give the group end a side the input leaves open.
            let sided = crate::scope::grid::sided(&g, &options, &h).unwrap().expect("a derived side");
            assert_eq!(sided.semantic.edges[0].target_side, Some(Side::Left));
            let portal = h.portals.iter().find(|p| p.edge == EdgeId(0)).unwrap();
            assert_eq!(portal.requested, requested);
            let mut repairs = Repairs::new(Placement::Cells);
            repairs.documented_loops = true;
            repairs.apply(&h, &demand);
            assert_eq!(repairs.turned(portal.id), requested.is_none(), "{requested:?}");
        }
    }
}

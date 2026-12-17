//! Endpoint and channel-local reservations, all in physical axes.
use crate::{
    docks::{Diagonals, PortSpec},
    geometry::*,
    hierarchy::*,
    model::*,
    repair::Repairs,
};
use std::collections::{BTreeMap, BTreeSet};

/// Mermaid's `orderedSelfLoopSides` for a node's next loop under authored
/// grid placement: left, right, top, bottom, the side with the fewest ends
/// (`count`: connector ends and earlier loops, one each) first, ties in
/// that order; the first of them with room for it (`load` up to 1, as in
/// `end_sides`), else the least loaded.
pub(crate) fn grid_loop_side(count: &dyn Fn(Side) -> usize, load: &dyn Fn(Side) -> f64) -> Side {
    let mut order = [Side::Left, Side::Right, Side::Top, Side::Bottom];
    order.sort_by_key(|&at| count(at));
    (order.into_iter().find(|&at| load(at) <= 1.0))
        .unwrap_or_else(|| order.into_iter().min_by(|&x, &y| load(x).total_cmp(&load(y))).expect("four sides"))
}

/// What a node side's ends (`specs`) and one more loop (`pair`) need of the
/// side's room, as a share of it (`end_sides`: room is a share up to 1).
/// With `alone_fits`, a loop alone on a side always fits (a route never
/// clears its own arrowheads); without it, its two ports still need room
/// (Mermaid's grid order tries an empty short side first).
#[expect(clippy::too_many_arguments)]
pub(crate) fn side_load(
    shape: &Shape,
    size: Size,
    at: Side,
    specs: &[PortSpec],
    pair: &[PortSpec; 2],
    clearance: f64,
    alone_fits: bool,
    diagonals: &Diagonals,
) -> f64 {
    if specs.is_empty() && alone_fits {
        return 0.0;
    }
    let outline = Rect::new(0.0, 0.0, size.width, size.height);
    let widest = crate::docks::pitch(specs.iter().chain(pair).map(|p| &p.marker), clearance);
    let need = (specs.len().max(1) + 1) as f64 * widest;
    need / (0.9 * own_part(shape, outline, at, diagonals)).max(EPSILON)
}

pub(crate) fn set_max(insets: &mut Insets, side: Side, value: f64) {
    let slot = match side {
        Side::Top => &mut insets.top,
        Side::Right => &mut insets.right,
        Side::Bottom => &mut insets.bottom,
        Side::Left => &mut insets.left,
    };
    *slot = slot.max(value);
}
pub(crate) fn get(insets: Insets, side: Side) -> f64 {
    match side {
        Side::Top => insets.top,
        Side::Right => insets.right,
        Side::Bottom => insets.bottom,
        Side::Left => insets.left,
    }
}
/// The single side rule for item ends, shared by reservations, coordinate
/// assignment and docking. A loop leaves and returns on one side across the
/// flow (right in vertical flows, top in horizontal ones), away from the busy
/// flow sides, unless that side is full (`end_sides`); a connector leaves
/// along the flow and arrives against it, and a feedback edge is the same
/// connector reversed (it leaves its source's incoming side and enters its
/// target's outgoing side), unless its side is too short for its marker
/// (`end_sides` spills it to an adjacent side).
pub(crate) fn side(direction: Direction, feedback: bool, same: bool, source: bool) -> Side {
    if same {
        if direction.horizontal() { Side::Top } else { Side::Right }
    } else if source != feedback {
        direction.outgoing()
    } else {
        direction.incoming()
    }
}
/// Where a closed group's portal docks on its group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PortalFace {
    /// On this side, decided before placement.
    Side(Side),
    /// Beside the group, toward `other`, an item of the parent scope on the
    /// group's rank (without a flat edge's order): one of `sides`, the first
    /// toward lower coordinates across the parent's flow (left, or top in
    /// horizontal flows), the second toward higher ones, both as repairs
    /// rotated them (after a rotation, no longer across the flow). The
    /// parent's layer order decides which (`ordering::port_offsets`, also
    /// for an open group by its place in the group's layer), and docking
    /// takes that choice (`ScopeGeometry::portal_sides`,
    /// `attach::assign_portals`); the reservations and the group's border
    /// count it on both.
    Beside { sides: [Side; 2], other: Endpoint },
}
impl PortalFace {
    /// The sides the portal may dock on: one, or both beside the group.
    pub fn sides(self) -> impl Iterator<Item = Side> {
        let (a, b) = match self {
            PortalFace::Side(side) => (side, None),
            PortalFace::Beside { sides: [a, b], .. } => (a, Some(b)),
        };
        std::iter::once(a).chain(b)
    }
}
/// A closed group's portal's edge part in the group's parent scope:
/// whether it leaves the group there, and its other end as an item of that
/// scope (`None` on the parent's own border). `None` without such a part
/// (an edge to the group itself).
pub(crate) fn portal_end(h: &Hierarchy, portal: &Portal) -> Option<(bool, Option<Endpoint>)> {
    let parent = h.outer(portal.group);
    let boundary = Terminal::Boundary(portal.id);
    let segment = h[parent].segments.iter().find(|s| s.source == boundary || s.target == boundary)?;
    let leaving = segment.source == boundary;
    Some((leaving, h.project(parent, segment.terminal(!leaving))))
}
/// The one rule for the side a closed group's portal faces, read by the
/// parent's reservations (`plan`), its port order
/// (`ordering::port_offsets`), the beside-label sides (`finish`), the
/// group's own border capacity (`scope::finish`) and docking
/// (`attach::assign_portals`). On the portal's edge in the parent scope
/// (`portal_end`): a loop on the group docks on the loop side (`side`, as
/// `end_sides` records it); else the side its layout scope's ranks decide
/// (`scope::portal_faces`: along the flow, toward the other end); else,
/// for an other end on the parent's own border, the flow rule (the edge
/// leaves along the flow and arrives against it); else, for an other end
/// on the group's rank, `PortalFace::Beside` (never a flat edge's side:
/// same-rank constraints name nodes only). A portal without a segment in the parent (an edge
/// to the group itself) faces along the group's own flow.
/// `Repairs::portal_side` rotates every side.
///
/// The parent's port order (`ordering::port_offsets`) starts from
/// `scope::portal_side_key` and can place direct group endpoints among
/// the transits by their outside approaches. `attach::assign_portals`
/// takes that order wherever it is exact.
/// A gap that remains: `scope::portal_faces` runs with empty `faces`, so
/// there every portal but a loop's takes the flow rule or `Beside`.
pub(crate) fn portal_face(h: &Hierarchy, repairs: &Repairs, faces: &BTreeMap<PortalId, Side>, portal: &Portal) -> PortalFace {
    let repaired = |side: Side| repairs.portal_side(portal.id, side);
    if let Some(&side) = faces.get(&portal.id) {
        return PortalFace::Side(repaired(side));
    }
    let Some((leaving, other)) = portal_end(h, portal) else {
        let e = h.edge_plan(portal.edge).unwrap();
        let direction = h[h.scope(Some(portal.group))].direction;
        let boundary = Terminal::Boundary(portal.id);
        return PortalFace::Side(repaired(if e.segments[0].source == boundary {
            direction.incoming()
        } else {
            direction.outgoing()
        }));
    };
    let direction = h[h.outer(portal.group)].direction;
    let own = Endpoint::Group(portal.group);
    if other == Some(own) {
        return PortalFace::Side(repaired(side(direction, false, true, leaving)));
    }
    let Some(other) = other else {
        return PortalFace::Side(repaired(side(direction, false, false, leaving)));
    };
    let (low, high) = if direction.horizontal() {
        (Side::Top, Side::Bottom)
    } else {
        (Side::Left, Side::Right)
    };
    PortalFace::Beside {
        sides: [repaired(low), repaired(high)],
        other,
    }
}
/// Whether `segment`, an edge part from `scope`'s own border to an item
/// inside it, runs against `scope`'s flow: its portal faces the scope's
/// incoming side while the item is the edge's source (it leaves upstream),
/// or the outgoing side while the item is its target (`portal_face`; a
/// portal beside the group runs across the flow, never against it). Its
/// end on the item then docks like a feedback edge's, toward the portal.
pub(crate) fn inward(h: &Hierarchy, faces: &BTreeMap<PortalId, Side>, repairs: &Repairs, scope: ScopeId, segment: &ScopeSegment) -> bool {
    let direction = h[scope].direction;
    [true, false].into_iter().any(|portal_is_source| {
        let end = segment.terminal(portal_is_source);
        let Terminal::Boundary(portal) = end else {
            return false;
        };
        if h.project(scope, end).is_some() {
            return false;
        }
        let PortalFace::Side(side) = portal_face(h, repairs, faces, &h.portals[portal.0 as usize]) else {
            return false;
        };
        side == if portal_is_source { direction.outgoing() } else { direction.incoming() }
    })
}
/// The side each loop of a scope uses, by edge, with its item, and the
/// connector ends that leave a side too short for them (`spill`).
#[derive(Clone, Debug, Default)]
pub(crate) struct EndSides {
    loops: BTreeMap<EdgeId, (Endpoint, Side)>,
    /// The edges whose part in this scope runs against its flow from its
    /// own border (`inward`): their inner end docks like a feedback edge's.
    inward: BTreeSet<EdgeId>,
    /// The facing sides of flat edges' ends (`flat::sides`).
    flat: BTreeMap<(EdgeId, bool), Side>,
    /// The requested sides of node ends (`Edge::source_side`,
    /// `Edge::target_side`): never spilled, never rotated by repairs.
    requested: BTreeMap<(EdgeId, bool), Side>,
    spilled: Spilled,
    /// How far the stubs of the ends spilled onto an item's side reach
    /// beyond it (arrowhead and two clearances), with the clearance of the
    /// route turning there.
    reach: Reach,
}
impl EndSides {
    /// Whether `edge`'s part in this scope runs against its flow from the
    /// scope's own border (`inward`).
    pub fn inward(&self, edge: EdgeId) -> bool {
        self.inward.contains(&edge)
    }
    pub fn side(&self, edge: EdgeId) -> Option<Side> {
        self.loops.get(&edge).map(|&(_, side)| side)
    }
    /// The loops docked on `item`'s `side`.
    pub fn loops_on(&self, item: Endpoint, side: Side) -> impl Iterator<Item = EdgeId> + '_ {
        self.loops.iter().filter(move |(_, at)| **at == (item, side)).map(|(&edge, _)| edge)
    }
    /// The side a connector end moved to off a side too short for it
    /// (`spill`).
    pub fn spilled(&self, edge: EdgeId, source: bool) -> Option<Side> {
        self.spilled.get(&(edge, source)).copied()
    }
    /// How far the stubs of ends spilled onto `item`'s `side` reach beyond
    /// it: across the flow, placement's open-group borders and boxes keep
    /// them inside (`scope::build_layers`, `scope::content`); a flow side
    /// (an opposite spill) records it unread, its inset being the marker as
    /// for any end.
    pub fn reach(&self, item: Endpoint, side: Side) -> f64 {
        self.reach.get(&(item, side)).copied().unwrap_or(0.0)
    }
    /// Whether a segment end is a node end with a requested side.
    pub fn requested(&self, edge: EdgeId, source: bool) -> bool {
        self.requested.contains_key(&(edge, source))
    }
    /// The side decided here for a segment end, a requested one, a loop's,
    /// a spilled connector end's or a flat edge's; others keep the flow side rule
    /// (`side`). Reservations,
    /// placement's port order and docking all read it.
    pub fn end(&self, edge: EdgeId, source: bool) -> Option<Side> {
        self.requested
            .get(&(edge, source))
            .copied()
            .or_else(|| self.side(edge))
            .or_else(|| self.spilled(edge, source))
            .or_else(|| self.flat.get(&(edge, source)).copied())
    }
    /// How far the loops on `item`'s `side` reach beyond it: their stubs
    /// (longest arrowhead and two clearances) and a clearance for the route
    /// turning there; nothing without a loop there.
    pub fn loop_reach(&self, graph: &MeasuredGraph, item: Endpoint, side: Side, clearance: f64) -> f64 {
        self.loops
            .iter()
            .filter(|(_, at)| **at == (item, side))
            .map(|(&edge, _)| {
                let m = graph.edge(edge);
                m.source_marker.length.max(m.target_marker.length) + 3.0 * clearance
            })
            .fold(0.0, f64::max)
    }
}

/// Where a scope's connector ends leave a side too short for them
/// (`spill`, decided first) and where its loops dock (one side for both
/// ends of a loop). A loop
/// keeps its documented side across the flow (`side`) while that side has
/// room for it next to the side's other ends; otherwise it moves to the
/// next side with room: the opposite side across the flow, then the flow
/// side with fewer ends (the outgoing one on a tie), then the other. Room
/// means distinct ports packed as tightly as `docks::allocate` packs a
/// crowded side (conservatively, every neighbour pair the side's
/// `docks::pitch` apart) within 0.9 of the side's own part of
/// a node's outline (between the diagonals toward its bounding box's
/// corners); a loop alone on a side always has room, since a route never
/// clears its own arrowheads. A labeled loop first takes a side across the
/// flow with room and no other labeled loop's label, else (on an item with
/// loops only) a flow side no loop uses yet, and every loop one
/// without a flat edge's end (its neighbour's stub comes in there). Loops are placed in
/// segment order; when no
/// side has room, a loop takes the least crowded one. A loop on a group
/// keeps its documented side, and so does every loop under
/// `Repairs::documented_loops`. Repairs rotate the chosen side. `feedback`
/// orients a connector between two items as the caller ranks them.
/// Under authored grid placement a node's loop takes Mermaid's side order
/// instead (`grid_loop_side`), still only a side with room.
pub(crate) fn end_sides(
    graph: &MeasuredGraph,
    h: &Hierarchy,
    scope: ScopeId,
    clearance: f64,
    repairs: &Repairs,
    faces: &BTreeMap<PortalId, Side>,
    feedback: &dyn Fn(Endpoint, Endpoint) -> bool,
) -> EndSides {
    let s = &h[scope];
    let inward: BTreeSet<EdgeId> = s
        .segments
        .iter()
        .filter(|segment| self::inward(h, faces, repairs, scope, segment))
        .map(|segment| segment.edge)
        .collect();
    let direction = s.direction;
    // Edge identities are unique (validated): the lookups find what maps
    // over all edges would.
    let visible = |edge: EdgeId| graph.semantic_edge(edge).is_some_and(|e| e.visible);
    // Requested sides by edge, for ends on the requesting node itself (not
    // on a closed group around it, whose inner scope docks the node).
    let request = |edge: EdgeId, source: bool, item: Endpoint| {
        let e = graph.semantic_edge(edge).filter(|e| e.source_side.is_some() || e.target_side.is_some())?;
        let end = if source { e.source } else { e.target };
        (end == item && matches!(item, Endpoint::Node(_)))
            .then(|| e.requested_side(source))
            .flatten()
    };
    let mut requested = BTreeMap::new();
    let mut reach = Reach::new();
    let mut fix = |edge: EdgeId, source: bool, item: Endpoint, side: Side, marker: Marker| {
        requested.insert((edge, source), side);
        // Its stub, and a clearance for the route turning at its end, as
        // for a spilled end.
        let at: &mut f64 = reach.entry((item, side)).or_insert(0.0);
        *at = at.max(marker.length + 3.0 * clearance);
    };
    let mut ends = BTreeMap::<(Endpoint, Side), Vec<PortSpec>>::new();
    let mut members = Members::new();
    let mut loops = Vec::new();
    let mut flat = BTreeMap::new();
    let mut flat_sides = BTreeSet::new();
    let same_rank = crate::flat::SameRank::new(&graph.semantic);
    for segment in &s.segments {
        if !visible(segment.edge) {
            continue;
        }
        let a = h.project(scope, segment.source);
        let b = h.project(scope, segment.target);
        if let Some(item) = a.filter(|_| a == b) {
            loops.push((segment.edge, item, segment.source));
            continue;
        }
        let m = graph.edge(segment.edge);
        // A flat edge docks on the facing sides of its ends.
        if let Some(((x, y), sides)) = a
            .zip(b)
            .and_then(|(x, y)| crate::flat::sides(&graph.semantic, &same_rank, direction, x, y).map(|s| ((x, y), s)))
        {
            for (item, source, marker, at) in [(x, true, m.source_marker, sides.0), (y, false, m.target_marker, sides.1)] {
                if let Some(side) = request(segment.edge, source, item) {
                    fix(segment.edge, source, item, side, marker);
                    ends.entry((item, side)).or_default().push(PortSpec {
                        source,
                        marker,
                        joined: false,
                    });
                    continue;
                }
                let at = repairs.terminal_side(scope, segment.edge, at);
                flat.insert((segment.edge, source), at);
                flat_sides.insert((item, at));
                // Like a connector end, it can spill off a side too short.
                members.entry((item, at)).or_default().push((
                    segment.edge,
                    source,
                    PortSpec {
                        source,
                        marker,
                        joined: false,
                    },
                ));
            }
            continue;
        }
        let reversed = a.zip(b).is_some_and(|(x, y)| feedback(x, y)) || inward.contains(&segment.edge);
        for (end, source, marker) in [(a, true, m.source_marker), (b, false, m.target_marker)] {
            let Some(item) = end else {
                continue;
            };
            if let Some(side) = request(segment.edge, source, item) {
                fix(segment.edge, source, item, side, marker);
                ends.entry((item, side)).or_default().push(PortSpec {
                    source,
                    marker,
                    joined: false,
                });
                continue;
            }
            let at = repairs.terminal_side(scope, segment.edge, side(direction, reversed, false, source));
            let spec = PortSpec {
                source,
                marker,
                joined: false,
            };
            // An end hosting its label beside its dock keeps its side.
            let fixed = !matches!(item, Endpoint::Node(_)) || beside_label(h, scope, segment, source, m).is_some();
            if fixed {
                ends.entry((item, at)).or_default().push(spec);
            } else {
                members.entry((item, at)).or_default().push((segment.edge, source, spec));
            }
        }
    }
    let documented = side(direction, false, true, true);
    // A loop's side as repairs rotate it: on a closed group, by its
    // portal's rotation, as the portal rule docks it (`portal_face`; a
    // repair naming the group's own scope rotates the portal, not this
    // scope's terminal).
    let rotate = |edge: EdgeId, end: Terminal, at: Side| match end {
        Terminal::Boundary(p) => repairs.portal_side(p, at),
        Terminal::Item(_) => repairs.terminal_side(scope, edge, at),
    };
    // Sides spilled ends keep off: beside a labeled loop's documented side
    // sits its label, and in a horizontal flow the title band of an open
    // group lies above its members (placement leaves only the padding
    // between them, no stub).
    let mut blocked: std::collections::BTreeSet<_> = loops
        .iter()
        .filter(|&&(edge, _, _)| graph.edge(edge).label.is_some())
        .map(|&(edge, item, end)| (item, rotate(edge, end, documented)))
        .collect();
    if direction.horizontal() {
        for &(item, _) in members.keys() {
            if under_title(graph, s.group, item) {
                blocked.insert((item, Side::Top));
            }
        }
    }
    let documented_loops: std::collections::BTreeSet<_> = loops.iter().map(|&(edge, item, end)| (item, rotate(edge, end, documented))).collect();
    let (spilled, spilled_reach) = spill(graph, clearance, &mut members, &mut ends, &blocked, &documented_loops, &repairs.diagonals);
    for (key, value) in spilled_reach {
        let at: &mut f64 = reach.entry(key).or_insert(0.0);
        *at = at.max(value);
    }
    for ((item, at), list) in members {
        ends.entry((item, at)).or_default().extend(list.into_iter().map(|(_, _, spec)| spec));
    }
    // Items with a connector end: their flow sides face the neighbouring
    // ranks, whose gap leaves no room for a loop's label.
    let connected: BTreeSet<Endpoint> = ends.keys().map(|&(item, _)| item).collect();
    let mut result = BTreeMap::new();
    // The sides hosting a labeled loop's label, by item.
    let mut labels = std::collections::BTreeSet::new();
    // The loops docked so far by item and (rotated) side.
    let mut grid_loops = BTreeMap::<(Endpoint, Side), usize>::new();
    for (edge, item, end) in loops {
        let m = graph.edge(edge);
        let pair = [
            PortSpec {
                source: true,
                marker: m.source_marker,
                joined: true,
            },
            PortSpec {
                source: false,
                marker: m.target_marker,
                joined: false,
            },
        ];
        let chosen = match item {
            Endpoint::Node(_) if repairs.documented_loops => documented,
            Endpoint::Node(id) => {
                let node = graph.node(id);
                // Candidates name sides before repairs rotate them; the
                // ends, labels and outline are those of the rotated side.
                let rotated = |at: Side| repairs.terminal_side(scope, edge, at);
                // What the side's ends with this loop need of its room.
                let load = |at: Side, alone_fits: bool| {
                    let specs = ends.get(&(item, rotated(at))).map_or(&[][..], Vec::as_slice);
                    side_load(
                        &node.shape,
                        node.size,
                        rotated(at),
                        specs,
                        &pair,
                        clearance,
                        alone_fits,
                        &repairs.diagonals,
                    )
                };
                if repairs.placement() == Placement::Cells && m.label.is_some() {
                    // Authored grid cells dock a loop as Mermaid's grid
                    // does, counting a loop (two specs in `ends`) once; each
                    // docked loop adds one to `grid_loops`, so no underflow.
                    let count = |at: Side| {
                        let at = rotated(at);
                        ends.get(&(item, at)).map_or(0, Vec::len) - grid_loops.get(&(item, at)).copied().unwrap_or(0)
                    };
                    grid_loop_side(&count, &|at| load(at, false))
                } else {
                    // The flow side with fewer ends first (the outgoing one on
                    // a tie).
                    let count = |at: Side| ends.get(&(item, rotated(at))).map_or(0, Vec::len);
                    let mut flow = [direction.outgoing(), direction.incoming()];
                    if count(flow[1]) < count(flow[0]) {
                        flow.swap(0, 1);
                    }
                    let order = [documented, documented.opposite(), flow[0], flow[1]];
                    // A labeled loop's label sits beside its side, centered on
                    // its port: two there would overlap, so a labeled loop
                    // first looks across the flow for a side with room and
                    // without one, then, on an item with loops only, at a
                    // flow side no loop uses yet; sharing a side would leave
                    // its label to the shelf.
                    let labeled = m.label.is_some();
                    // A flat edge's end faces its neighbour's stub across one
                    // node gap, which the loop's legs would share.
                    let free = |at: Side| (!labeled || !labels.contains(&(item, rotated(at)))) && !flat_sides.contains(&(item, rotated(at)));
                    order
                        .iter()
                        .copied()
                        .take(2)
                        .find(|&at| free(at) && load(at, true) <= 1.0)
                        .or_else(|| {
                            (order[2..].iter().copied())
                                .filter(|_| labeled && !connected.contains(&item))
                                .find(|&at| count(at) == 0 && free(at) && load(at, true) <= 1.0)
                        })
                        .or_else(|| order.iter().copied().find(|&at| load(at, true) <= 1.0))
                        .unwrap_or_else(|| order.iter().copied().min_by(|&x, &y| load(x, true).total_cmp(&load(y, true))).unwrap())
                }
            }
            Endpoint::Group(_) => documented,
        };
        let at = rotate(edge, end, chosen);
        *grid_loops.entry((item, at)).or_default() += 1;
        if m.label.is_some() {
            labels.insert((item, at));
        }
        ends.entry((item, at)).or_default().extend(pair);
        result.insert(edge, (item, at));
    }
    EndSides {
        loops: result,
        inward,
        flat,
        requested,
        spilled,
        reach,
    }
}

/// Whether a node lies in a titled group below the scope group `scope`
/// (an open group of that scope).
fn under_title(graph: &MeasuredGraph, scope: Option<GroupId>, item: Endpoint) -> bool {
    let Endpoint::Node(id) = item else {
        return false;
    };
    let parent = |g: GroupId| graph.semantic.groups.iter().find(|x| x.id == g)?.parent;
    let mut at = graph.semantic.nodes.iter().find(|n| n.id == id).and_then(|n| n.parent);
    while let Some(g) = at.filter(|&g| Some(g) != scope) {
        if graph.group(g).title.is_some() {
            return true;
        }
        at = parent(g);
    }
    false
}

/// The adjacent side of `from` at the low (left or top) or high end of its
/// axis.
pub(crate) fn spill_side(from: Side, low: bool) -> Side {
    match (from, low) {
        (Side::Top | Side::Bottom, true) => Side::Left,
        (Side::Top | Side::Bottom, false) => Side::Right,
        (Side::Left | Side::Right, true) => Side::Top,
        (Side::Left | Side::Right, false) => Side::Bottom,
    }
}

/// What a side's ends need of its room, conservatively: one port per role
/// and marker (`docks::allocate` merges equal ends last), every neighbour
/// pair the side's `docks::pitch` apart.
fn need(specs: &[PortSpec], clearance: f64) -> f64 {
    let mut classes: Vec<&PortSpec> = Vec::new();
    for spec in specs {
        if !classes.contains(&spec) {
            classes.push(spec);
        }
    }
    let widest = crate::docks::pitch(classes.iter().map(|p| &p.marker), clearance);
    classes.len().saturating_sub(1) as f64 * widest
}

/// The side each spilled connector end takes, by edge and end.
type Spilled = BTreeMap<(EdgeId, bool), Side>;
/// How far spilled stubs reach beyond their item's side.
type Reach = BTreeMap<(Endpoint, Side), f64>;
/// The connector ends that may spill, by item side: edge, source end, port.
type Members = BTreeMap<(Endpoint, Side), Vec<(EdgeId, bool, PortSpec)>>;

/// Connector ends on a node side too short for their markers: while a
/// side's ends do not fit (`need` within 0.9 of its own part of the
/// outline, the part `docks::allocate` packs a crowded side into), the ends
/// with the widest marker that an adjacent side has room for leave it, for
/// the side away from the item's loops' documented side (`loops`), then the one with
/// more room left, then the low (left or top) one; without room beside, for
/// the opposite side. The side is decided here
/// once, before the loops and placement, which all see it. A `blocked`
/// side takes none. Ends of other items, and ends hosting their label
/// beside the dock, keep their side (`ends`, which also receives the
/// spilled ends on their new side).
fn spill(
    graph: &MeasuredGraph,
    clearance: f64,
    members: &mut Members,
    ends: &mut BTreeMap<(Endpoint, Side), Vec<PortSpec>>,
    blocked: &std::collections::BTreeSet<(Endpoint, Side)>,
    loops: &std::collections::BTreeSet<(Endpoint, Side)>,
    diagonals: &Diagonals,
) -> (Spilled, Reach) {
    let (mut spilled, mut reach) = (BTreeMap::new(), BTreeMap::new());
    let keys: Vec<_> = members.keys().copied().collect();
    for (item, at) in keys {
        let Endpoint::Node(id) = item else {
            continue;
        };
        let node = graph.node(id);
        let outline = Rect::new(0.0, 0.0, node.size.width, node.size.height);
        let room = |side: Side| 0.9 * own_part(&node.shape, outline, side, diagonals);
        // What surely fits needs no outline search (`own_part_floor`).
        let floor = |side: Side| 0.9 * own_part_floor(&node.shape, outline, side);
        let specs = |members: &Members, ends: &BTreeMap<_, Vec<PortSpec>>, side: Side| {
            let mut all: Vec<PortSpec> = ends.get(&(item, side)).cloned().unwrap_or_default();
            if let Some(list) = members.get(&(item, side)) {
                all.extend(list.iter().map(|m| m.2));
            }
            all
        };
        while {
            let need = need(&specs(members, ends, at), clearance);
            need > floor(at) && need > room(at) + EPSILON
        } {
            let list = &members[&(item, at)];
            // The widest marker that an adjacent side has room for leaves
            // first (one role and marker at a time).
            let mut classes: Vec<PortSpec> = Vec::new();
            for m in list {
                if !classes.contains(&m.2) {
                    classes.push(m.2);
                }
            }
            classes.sort_by(|a, b| b.marker.width.total_cmp(&a.marker.width));
            let destination = |class: PortSpec| {
                let moved = list.iter().filter(|m| m.2 == class).map(|m| m.2);
                let moved: Vec<_> = moved.collect();
                // (side, room left with the moved ends)
                let fitting = |sides: &[Side]| {
                    sides
                        .iter()
                        .copied()
                        .filter(|&side| !blocked.contains(&(item, side)))
                        .map(|side| {
                            let mut all = specs(members, ends, side);
                            all.extend(moved.iter().copied());
                            (side, room(side) - need(&all, clearance))
                        })
                        .filter(|&(_, left)| left >= -EPSILON)
                        .min_by(|a, b| loops.contains(&(item, a.0)).cmp(&loops.contains(&(item, b.0))).then(b.1.total_cmp(&a.1)))
                };
                fitting(&[spill_side(at, true), spill_side(at, false)]).or_else(|| fitting(&[at.opposite()]))
            };
            let Some((widest, to)) = classes.iter().find_map(|&class| destination(class).map(|(to, _)| (class, to))) else {
                break;
            };
            let moved: Vec<_> = list.iter().filter(|m| m.2 == widest).copied().collect();
            members.get_mut(&(item, at)).expect("listed side").retain(|m| m.2 != widest);
            ends.entry((item, to)).or_default().extend(moved.iter().map(|m| m.2));
            for (edge, source, spec) in moved {
                spilled.insert((edge, source), to);
                // The stub, and a clearance for the route turning at its
                // end (as an open group reserves along the flow).
                let stub = spec.marker.length + 3.0 * clearance;
                let at: &mut f64 = reach.entry((item, to)).or_insert(0.0);
                *at = at.max(stub);
            }
        }
    }
    (spilled, reach)
}

/// A length a side's own part (`own_part`) never falls below, short of the
/// diagonals' exact places: a rectangle's side is all its own, a diamond's
/// half, an ellipse's 1/sqrt(2); nothing is known of the others, nor of an
/// outline with a dimension below the normalization tolerance (`EPSILON`),
/// whose diagonals the outline search resolves only within it.
fn own_part_floor(shape: &Shape, outline: Rect, side: Side) -> f64 {
    if outline.width.min(outline.height) < EPSILON {
        return 0.0;
    }
    let fraction = match shape {
        Shape::Rectangle | Shape::CaptionedRectangle { .. } => 0.999,
        Shape::Diamond => 0.49,
        Shape::Ellipse => 0.7,
        Shape::Polygon(_) | Shape::Cylinder { .. } | Shape::HorizontalCylinder { .. } => 0.0,
    };
    let length = if matches!(side, Side::Top | Side::Bottom) {
        outline.width
    } else {
        outline.height
    };
    fraction * length
}

/// The length of a side's own part of an outline at the origin: between
/// the diagonals from its center toward the bounding box's corners at the
/// side's ends (all of a rectangle's side).
fn own_part(shape: &Shape, outline: Rect, at: Side, diagonals: &Diagonals) -> f64 {
    let diagonal = |vertical, horizontal| diagonals.get(shape, outline, vertical, horizontal);
    match at {
        Side::Top | Side::Bottom => (diagonal(at, Side::Right).0 - diagonal(at, Side::Left).0) * outline.width,
        Side::Left | Side::Right => (diagonal(Side::Bottom, at).1 - diagonal(Side::Top, at).1) * outline.height,
    }
}

#[derive(Clone)]
pub(crate) struct Reservations {
    pub terminals: Vec<Insets>,
    /// The longest arrowhead docking on each side of a terminal (connectors'
    /// and loops'): a label beside a dock there, a loop's too, clears every
    /// stub of the side. A side hosting such a label adds a clearance per
    /// other end there, the lanes their routes turn in before the label.
    pub arrowheads: Vec<Insets>,
    /// Every visible end docking on a terminal item: its index, edge,
    /// source flag, side and marker width (an arrowhead wider than a short
    /// side reaches past the corner, beside the side across). A portal's
    /// end is listed on each candidate side, with width zero.
    pub ends: Vec<(usize, EdgeId, bool, Side, f64)>,
    pub perimeter: Insets,
    /// The side of every loop here and the spilled connector ends
    /// (`end_sides`).
    pub loops: EndSides,
}
#[expect(clippy::too_many_arguments)]
pub(crate) fn plan(
    graph: &MeasuredGraph,
    h: &Hierarchy,
    scope: ScopeId,
    terms: &[Terminal],
    ranks: &[i64],
    open: &BTreeMap<GroupId, i64>,
    clearance: f64,
    repairs: &Repairs,
    faces: &BTreeMap<PortalId, Side>,
) -> Reservations {
    let s = &h[scope];
    // Most root-scope node IDs are already term indexes. Build a lookup
    // once if a large scope contains sparse IDs, nested items or portals.
    let positions = std::cell::OnceCell::new();
    let index = |item: Endpoint| {
        if let Endpoint::Node(id) = item
            && terms.get(id.0 as usize) == Some(&Terminal::Item(item))
        {
            return Some(id.0 as usize);
        }
        if terms.len() <= 8 {
            return terms.iter().position(|&t| t == Terminal::Item(item));
        }
        let positions = positions.get_or_init(|| {
            terms
                .iter()
                .enumerate()
                .filter_map(|(i, t)| match t {
                    Terminal::Item(e) => Some((*e, i)),
                    Terminal::Boundary(_) => None,
                })
                .collect::<BTreeMap<_, _>>()
        });
        positions.get(&item).copied()
    };
    // An open group's members rank here; its first rank orders it against
    // the other end of an edge to the group itself.
    let rank = |item: Endpoint| match item {
        Endpoint::Group(g) if open.contains_key(&g) => open[&g],
        _ => ranks[index(item).expect("projected item is a scope item")],
    };
    let mut result = Reservations {
        terminals: vec![Insets::default(); terms.len()],
        arrowheads: vec![Insets::default(); terms.len()],
        ends: Vec::new(),
        perimeter: Insets::uniform(clearance * 3.0),
        loops: end_sides(graph, h, scope, clearance, repairs, faces, &|a, b| a != b && rank(a) > rank(b)),
    };
    let mut beside = Vec::new();
    for segment in &s.segments {
        if !graph.semantic_edge(segment.edge).expect("a validated edge").visible {
            continue;
        }
        let a = h.project(scope, segment.source);
        let b = h.project(scope, segment.target);
        let same = a == b;
        // A part from this scope's own border that runs against its flow
        // docks its inner end like a feedback end (`inward`), as reserved.
        let feedback = a.zip(b).is_some_and(|(a, b)| a != b && rank(a) > rank(b)) || result.loops.inward(segment.edge);
        let measurement = graph.edge(segment.edge);
        for (terminal, source, marker) in [
            (segment.source, true, measurement.source_marker),
            (segment.target, false, measurement.target_marker),
        ] {
            // The scope's own boundary does not dock on a child; its portal
            // side belongs to the parent's interface. An open group's end
            // docks on its derived box.
            let Some(item) = h.project(scope, terminal) else {
                continue;
            };
            let Some(index) = index(item) else {
                continue;
            };
            let (port_side, length) = match terminal {
                Terminal::Item(_) => (
                    result
                        .loops
                        .end(segment.edge, source)
                        .unwrap_or_else(|| repairs.terminal_side(scope, segment.edge, side(s.direction, feedback, same, source))),
                    marker.length,
                ),
                Terminal::Boundary(p) => {
                    let portal = &h.portals[p.0 as usize];
                    let face = portal_face(h, repairs, faces, portal);
                    let length = if portal.kind == PortalKind::GroupEndpoint { marker.length } else { 0.0 };
                    // Beside the group, both candidate sides reserve it.
                    for side in face.sides() {
                        set_max(&mut result.terminals[index], side, length);
                        set_max(&mut result.arrowheads[index], side, length);
                        set_max(&mut result.perimeter, side, clearance * 3.0 + length);
                        // Its side counts; no marker overhang is claimed for it.
                        result.ends.push((index, segment.edge, source, side, 0.0));
                    }
                    (face.sides().next().unwrap(), length)
                }
            };
            set_max(&mut result.terminals[index], port_side, length);
            set_max(&mut result.arrowheads[index], port_side, length);
            set_max(&mut result.perimeter, port_side, clearance * 3.0 + length);
            if matches!(terminal, Terminal::Item(_)) {
                result.ends.push((index, segment.edge, source, port_side, marker.width));
            }
            // A terminal label sits beside its dock's stub, just past the
            // node: the gap there keeps its extent along the side's normal.
            let end = if source { EdgeEnd::Source } else { EdgeEnd::Target };
            if let (Terminal::Item(_), Some(size)) = (terminal, measurement.terminal_label(end)) {
                let extent = if matches!(port_side, Side::Left | Side::Right) {
                    size.width
                } else {
                    size.height
                };
                let reach = extent + clearance * 3.0;
                set_max(&mut result.terminals[index], port_side, reach);
                set_max(&mut result.perimeter, port_side, clearance * 3.0 + reach);
            }
            if let Some(size) = beside_label(h, scope, segment, source, measurement) {
                beside.push((index, port_side, size, segment.edge, source));
            }
        }
        if same {
            let side = result.loops.side(segment.edge).unwrap_or_else(|| side(s.direction, feedback, same, true));
            let value = get(result.perimeter, side) + clearance;
            set_max(&mut result.perimeter, side, value);
            // A loop's terminal labels sit beside its stubs, both on its
            // side, so on a short side past the node's ends: the two sides
            // across reserve the longest label's extent along the loop's
            // side, as for a label docking there.
            let vertical = matches!(side, Side::Left | Side::Right);
            let along = [measurement.source_label, measurement.target_label]
                .iter()
                .flatten()
                .map(|s| if vertical { s.height } else { s.width })
                .fold(0.0, f64::max);
            if let Some(at) = a.and_then(index).filter(|_| along > 0.0) {
                let across = if vertical {
                    [Side::Top, Side::Bottom]
                } else {
                    [Side::Left, Side::Right]
                };
                for across in across {
                    set_max(&mut result.terminals[at], across, along + clearance * 3.0);
                }
            }
        }
    }
    // A label without an inter-rank gap here (a loop, or a segment to this
    // scope's own boundary) sits just beyond this dock, past the stubs of
    // the side.
    // The side's other ends (a loop's arrival too) turn between their stubs
    // and such a label: a lane each, a clearance apart.
    let mut lanes = BTreeMap::new();
    for &(index, port_side, _, edge, source) in beside.iter().filter(|_| repairs.placement() == Placement::Layered) {
        let on_side = || (result.ends.iter()).filter(|&&(at, _, _, side, _)| at == index && side == port_side);
        // A loop's return needs a lane of its own only beside other ends.
        let others = on_side().filter(|&&(_, e, _, _, _)| e != edge).count();
        let returns = on_side().any(|&(_, e, s, _, _)| e == edge && s != source);
        let others = others + usize::from(others > 0 && returns);
        let at = lanes.entry((index, port_side)).or_insert(0);
        *at = others.max(*at);
    }
    for ((index, port_side), others) in lanes {
        let reach = get(result.arrowheads[index], port_side) + clearance * others as f64;
        set_max(&mut result.arrowheads[index], port_side, reach);
    }
    for (index, port_side, size, _, _) in beside {
        let extent = if matches!(port_side, Side::Left | Side::Right) {
            size.width
        } else {
            size.height
        };
        // Every label beside a dock, a loop's too, clears every arrowhead of
        // its side.
        let reach = get(result.arrowheads[index], port_side) + extent + clearance * 5.0;
        set_max(&mut result.terminals[index], port_side, reach);
        set_max(&mut result.perimeter, port_side, clearance * 3.0 + reach);
    }
    result
}

/// The label size if this segment end hosts its edge's label beside its dock:
/// the departure end of a loop, or the child end of a segment that reaches
/// this scope's own boundary, in the label's owning scope.
pub(crate) fn beside_label(
    h: &Hierarchy,
    scope: ScopeId,
    segment: &ScopeSegment,
    source: bool,
    measurement: &EdgeMeasurement,
) -> Option<crate::geometry::Size> {
    let label = measurement.label?;
    let owner = h.layout_owner(h.edge_plan(segment.edge)?);
    if owner != scope {
        return None;
    }
    let a = h.project(scope, segment.source);
    let b = h.project(scope, segment.target);
    let hosts = if a == b {
        source
    } else {
        match (a, b) {
            (Some(_), None) => source,
            (None, Some(_)) => !source,
            _ => false,
        }
    };
    hosts.then_some(label)
}
/// Horizontal distance a top portal keeps from the title on either side.
pub(crate) fn title_margin(clearance: f64, marker_width: Option<f64>) -> f64 {
    clearance * 2.0 + marker_width.unwrap_or(0.0) / 2.0
}

#[cfg(test)]
mod tests;

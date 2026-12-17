//! One authoritative attachment for every visible segment end, computed once
//! per candidate from the placed scene.
//!
//! Ports sharing a side are ordered by the position of their opposite end, so
//! a fan-out or fan-in does not cross itself at the shared node. The same side
//! rule is used by spacing reservations and by the coordinate assignment.
use crate::{attach::Attach, geometry::*, hierarchy::*, model::*, repair::Repairs, route::Dock, spacing};
use std::collections::{BTreeMap, BTreeSet};

mod ports;
mod sides;

use ports::{Peer, tight};
pub(crate) use ports::{PortAxis, PortSpec, allocate, crowded, fractions, nest_loops, packed_envelope, packed_gap, packs, pitch, port_fraction};
pub(crate) use sides::Diagonals;
use sides::{SidePorts, align_facing, separate_corners};

#[derive(Clone, Copy, Debug)]
pub(crate) struct End {
    pub dock: Dock,
    pub side: Side,
    /// The scope child carrying this end; `None` for the scope's own boundary.
    pub item: Option<Endpoint>,
}

/// Scene lookups keyed by identity, built once instead of scanning vectors.
pub(crate) struct SceneIndex {
    /// Looked up only, never iterated: hashed.
    pub items: rustc_hash::FxHashMap<Endpoint, Item>,
    pub portals: BTreeMap<PortalId, PortalPlacement>,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Item {
    pub bounds: Rect,
    pub outline: Rect,
    pub rank: i64,
    pub title: Option<Rect>,
}
impl SceneIndex {
    pub fn new(scene: &LayoutScene) -> Self {
        let mut items = rustc_hash::FxHashMap::default();
        items.reserve(scene.nodes.len() + scene.groups.len());
        for n in &scene.nodes {
            items.insert(
                Endpoint::Node(n.id),
                Item {
                    bounds: n.bounds,
                    outline: n.outline,
                    rank: n.rank,
                    title: None,
                },
            );
        }
        for g in &scene.groups {
            items.insert(
                Endpoint::Group(g.id),
                Item {
                    bounds: g.bounds,
                    outline: g.bounds,
                    rank: g.rank,
                    title: g.title,
                },
            );
        }
        Self {
            items,
            portals: scene.portals.iter().map(|p| (p.id, p.clone())).collect(),
        }
    }
    pub fn rect(&self, item: Endpoint) -> Rect {
        self.items[&item].bounds
    }
}

/// Edge-level facts that the hot routing loops would otherwise look up
/// linearly: the graph's identity lookups (unique, usually dense).
pub(crate) struct EdgeFacts<'a> {
    graph: &'a MeasuredGraph,
}
impl<'a> EdgeFacts<'a> {
    pub fn new(graph: &'a MeasuredGraph) -> Self {
        Self { graph }
    }
    pub fn visible(&self, edge: EdgeId) -> bool {
        self.graph.semantic_edge(edge).expect("a laid out edge is a semantic edge").visible
    }
    pub fn measured(&self, edge: EdgeId) -> &'a EdgeMeasurement {
        self.graph.edge(edge)
    }
    pub fn marker(&self, edge: EdgeId, source: bool) -> Marker {
        let m = self.measured(edge);
        if source { m.source_marker } else { m.target_marker }
    }
}

/// Per layout scope, item and side, the port order coordinate assignment
/// aligned (`ScopeGeometry::port_order`).
pub(crate) type PortOrders = BTreeMap<(ScopeId, Endpoint, Side), Vec<(EdgeId, bool)>>;
pub(crate) struct Docks {
    /// Every end by key, in key order (`in_scope`).
    ends: Vec<((EdgeId, ScopeId, bool), End)>,
    /// Where each key's end is in `ends`: routing looks ends up throughout.
    at: rustc_hash::FxHashMap<(EdgeId, ScopeId, bool), usize>,
}
impl Docks {
    /// Attach every visible segment end. Ends on unplaced portals are omitted,
    /// which lets portal assignment query interior docks before it finishes.
    pub fn build(attach: &Attach<'_>, scene: &SceneIndex, corridors: &BTreeMap<(ScopeId, EdgeId), Vec<Point>>, orders: &PortOrders) -> Self {
        let crate::attach::Attach {
            request, h, facts, repairs, ..
        } = *attach;
        let (graph, options) = (request.graph, request.options);
        let c = options.edge_clearance;
        let mut ends = BTreeMap::new();
        // (scope, item, side) -> peers sorted later by their opposite end.
        let mut peers = BTreeMap::<(ScopeId, Endpoint, Side), Vec<Peer>>::new();
        // The item sides holding a requested end.
        let mut requested = BTreeSet::new();
        for scope in &h.scopes {
            let loops = spacing::end_sides(graph, h, scope.id, c, repairs, attach.faces, &|a, b| {
                scene.items[&a].rank > scene.items[&b].rank
            });
            for (order, segment) in scope.segments.iter().enumerate() {
                if !facts.visible(segment.edge) {
                    continue;
                }
                for source in [true, false] {
                    match segment.terminal(source) {
                        Terminal::Boundary(id) => {
                            let Some(portal) = scene.portals.get(&id) else {
                                continue;
                            };
                            let inward = scope.group == Some(portal.group);
                            let endpoint_marker = if h.portals[id.0 as usize].kind == PortalKind::GroupEndpoint {
                                facts.marker(segment.edge, source).length
                            } else {
                                0.0
                            };
                            let normal = portal.side.normal();
                            let sign = if inward { -1.0 } else { 1.0 };
                            let distance = c * 2.0 + endpoint_marker;
                            ends.insert(
                                (segment.edge, scope.id, source),
                                End {
                                    dock: Dock {
                                        point: portal.position,
                                        stub: portal
                                            .position
                                            .translated(Point::new(normal.x * sign * distance, normal.y * sign * distance)),
                                    },
                                    side: portal.side,
                                    item: (!inward).then_some(Endpoint::Group(portal.group)),
                                },
                            );
                        }
                        Terminal::Item(item) => {
                            let side = item_side(h, scene, segment, source, repairs, &loops);
                            if loops.requested(segment.edge, source) {
                                requested.insert((scope.id, item, side));
                            }
                            let key = opposite_key(h, scene, corridors, segment, source, side, repairs, &loops);
                            peers.entry((scope.id, item, side)).or_default().push(Peer {
                                key,
                                order,
                                source,
                                edge: segment.edge,
                            });
                        }
                    }
                }
            }
        }
        let mut sides = Vec::new();
        for ((scope, item, side), mut list) in peers {
            list.sort_by(|a, b| a.key.total_cmp(&b.key).then(a.order.cmp(&b.order)).then(b.source.cmp(&a.source)));
            nest_loops(&mut list, |p| p.key, |p| (p.edge, p.source), |e| facts.measured(e).label.is_some());
            // Placement aligned these ports in its order (exact where it
            // knew every opposite end, `scope::ports`): the real positions
            // can only differ by heuristics, and leaving the order would
            // move ports off the offsets alignment gave them.
            if let Some(placed) = orders.get(&(scope, item, side))
                && placed.len() == list.len()
            {
                let rank: BTreeMap<_, _> = placed.iter().enumerate().map(|(i, &e)| (e, i)).collect();
                if list.iter().all(|p| rank.contains_key(&(p.edge, p.source))) {
                    list.sort_by_key(|p| rank[&(p.edge, p.source)]);
                }
            }
            // A node's ports lie on its outline (`item_dock`), which may be
            // narrower than its bounds (padding around a drawn shape): its
            // ends are spaced over the outline's length.
            let placed = scene.items[&item];
            let along = match item {
                Endpoint::Node(_) => placed.outline,
                Endpoint::Group(_) => placed.bounds,
            };
            let length = if matches!(side, Side::Top | Side::Bottom) {
                along.width
            } else {
                along.height
            };
            let specs: Vec<_> = list
                .iter()
                .enumerate()
                .map(|(i, p)| PortSpec {
                    source: p.source,
                    marker: facts.marker(p.edge, p.source),
                    joined: list.get(i + 1).is_some_and(|q| q.edge == p.edge),
                })
                .collect();
            // Within the part of the side the outline spans; with a
            // requested end, within the part it faces the side
            // (`Shape::facing_extent`).
            let extent = match item {
                Endpoint::Node(id) if requested.contains(&(scope, item, side)) => graph.node(id).shape.facing_extent(side),
                Endpoint::Node(id) => graph.node(id).shape.extent(side),
                Endpoint::Group(_) => (0.0, 1.0),
            };
            let (lo, hi) = extent;
            let slots = allocate(&specs, (hi - lo) * length, c);
            sides.push(SidePorts {
                scope,
                item,
                side,
                ends: list.iter().zip(slots).map(|(p, f)| (p.edge, p.source, lo + f * (hi - lo))).collect(),
                span: extent,
                extent,
                cuts: (None, None),
                pointed: match item {
                    Endpoint::Node(id) => sides::pointed(&graph.node(id).shape, scene.items[&item].outline, side),
                    Endpoint::Group(_) => false,
                },
            });
        }
        separate_corners(graph, scene, facts, &mut sides, c);
        align_facing(h, scene, facts, &mut sides, c);
        separate_corners(graph, scene, facts, &mut sides, c);
        for SidePorts {
            scope,
            item,
            side,
            ends: list,
            ..
        } in sides
        {
            for (edge, source, fraction) in list {
                let dock = item_dock(graph, scene, item, side, fraction, facts.marker(edge, source), c);
                ends.insert(
                    (edge, scope, source),
                    End {
                        dock,
                        side,
                        item: Some(item),
                    },
                );
            }
        }
        // Ends facing each other closer than their stubs reach: a grid
        // group's padding, or neighbours across the flow at a tight
        // `node_spacing` (a flat edge).
        meet_facing_stubs(&mut ends, c);
        part_facing_stubs(&mut ends, c);
        let ends: Vec<_> = ends.into_iter().collect();
        let at = ends.iter().enumerate().map(|(i, &(key, _))| (key, i)).collect();
        Self { ends, at }
    }
    pub fn get(&self, segment: &ScopeSegment, source: bool) -> Option<&End> {
        let &i = self.at.get(&(segment.edge, segment.scope, source))?;
        Some(&self.ends[i].1)
    }
    pub fn dock(&self, segment: &ScopeSegment, source: bool) -> Dock {
        self.get(segment, source).expect("visible segment end is docked").dock
    }
    pub fn in_scope(&self, scope: ScopeId) -> impl Iterator<Item = &End> {
        self.ends.iter().filter(move |((_, s, _), _)| *s == scope).map(|(_, end)| end)
    }
}
/// The physical side of an item end: flow sides for connectors (reversed for
/// feedback edges) unless they spilled off a side too short for them, and
/// the loop sides for loops (both `spacing::end_sides`).
pub(crate) fn item_side(
    h: &Hierarchy,
    scene: &SceneIndex,
    segment: &ScopeSegment,
    source: bool,
    repairs: &Repairs,
    loops: &spacing::EndSides,
) -> Side {
    if let Some(side) = loops.end(segment.edge, source) {
        return side;
    }
    let scope = &h[segment.scope];
    let a = h.project(segment.scope, segment.source);
    let b = h.project(segment.scope, segment.target);
    let same = a == b;
    let feedback = a.zip(b).is_some_and(|(a, b)| a != b && scene.items[&a].rank > scene.items[&b].rank) || loops.inward(segment.edge);
    repairs.terminal_side(segment.scope, segment.edge, spacing::side(scope.direction, feedback, same, source))
}

/// Sorting key along the side's axis: the opposite end's position, a long
/// edge's nearest corridor waypoint, or a far value for a loop's other side.
#[expect(clippy::too_many_arguments)]
fn opposite_key(
    h: &Hierarchy,
    scene: &SceneIndex,
    corridors: &BTreeMap<(ScopeId, EdgeId), Vec<Point>>,
    segment: &ScopeSegment,
    source: bool,
    side: Side,
    repairs: &Repairs,
    loops: &spacing::EndSides,
) -> f64 {
    let axis_x = matches!(side, Side::Top | Side::Bottom);
    let along = |p: Point| if axis_x { p.x } else { p.y };
    let own = h.project(segment.scope, segment.terminal(source));
    let own_center = own.map_or(Point::default(), |item| scene.rect(item).center());
    let other_term = segment.terminal(!source);
    let other = h.project(segment.scope, other_term);
    if own.is_some() && own == other {
        let other_side = item_side(h, scene, segment, !source, repairs, loops);
        let n = other_side.normal();
        return along(own_center) + along(n) * 1e12;
    }
    if let Some(points) = corridors.get(&(segment.scope, segment.edge))
        && let Some(nearest) = points.iter().min_by(|a, b| a.distance(own_center).total_cmp(&b.distance(own_center)))
    {
        return along(*nearest);
    }
    match other_term {
        Terminal::Boundary(id) if scene.portals.contains_key(&id) => along(scene.portals[&id].position),
        _ => other.map_or(along(own_center), |item| along(scene.rect(item).center())),
    }
}

/// A segment whose two ends face each other, closer along their stubs' axis
/// than the stubs reach (a grid group's padding between a border and its
/// member, or a flat edge between neighbours at a tight `node_spacing`):
/// the shorter stub ends where the longer one does along that axis, so the
/// route runs straight (or jogs across, where the ends' lines differ)
/// instead of turning back over its own run. The longer stub keeps its
/// arrowhead's room; nothing changes when the shorter one would vanish, or
/// give up more than a clearance across a jog.
fn meet_facing_stubs(ends: &mut BTreeMap<(EdgeId, ScopeId, bool), End>, c: f64) {
    // The axis-aligned direction from `a` to `b`, if it is one.
    let heading = |a: Point, b: Point| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        match (dx.abs() > EPSILON, dy.abs() > EPSILON) {
            (true, false) => Some((dx.signum() as i8, 0)),
            (false, true) => Some((0, dy.signum() as i8)),
            _ => None,
        }
    };
    let keys: Vec<_> = ends.keys().filter(|k| k.2).copied().collect();
    for (edge, scope, _) in keys {
        let (Some(a), Some(b)) = (ends.get(&(edge, scope, true)), ends.get(&(edge, scope, false))) else {
            continue;
        };
        let (a, b) = (a.dock, b.dock);
        // Facing: the stubs point at each other along one axis, the other
        // end ahead of each (its line may differ: a portal kept apart from
        // its member's dock by the two sides' port bounds).
        let (Some(u), Some(v)) = (heading(a.point, a.stub), heading(b.point, b.stub)) else {
            continue;
        };
        if (u.0 + v.0, u.1 + v.1) != (0, 0) {
            continue;
        }
        let gap = (b.point.x - a.point.x) * f64::from(u.0) + (b.point.y - a.point.y) * f64::from(u.1);
        let (sa, sb) = (a.point.distance(a.stub), b.point.distance(b.stub));
        if gap <= EPSILON || sa + sb <= gap + EPSILON {
            continue;
        }
        let (short, own, base, long) = if sa <= sb {
            (true, u, a.point, b.stub)
        } else {
            (false, v, b.point, a.stub)
        };
        // The longer stub's reach, on the shorter one's line.
        let tip = if own.0 != 0 {
            Point::new(long.x, base.y)
        } else {
            Point::new(base.x, long.y)
        };
        // Across a jog the shorter stub ends in a corner: it gives up at
        // most a clearance, so its own arrowhead keeps its room.
        let jog = tip.distance(long) > EPSILON;
        if heading(base, tip) == Some(own) && (!jog || base.distance(tip) + c >= sa.min(sb) - EPSILON) {
            ends.get_mut(&(edge, scope, short)).expect("both ends exist").dock.stub = tip;
        }
    }
}

/// Ends of different connectors facing each other on one line in one
/// scope, their stubs reaching each other (a group's own portal on a
/// member's dock line across a thin padding, flat ends across a tight
/// `node_spacing`): each stub keeps its arrowhead's room and a clearance
/// plus half the room left beyond a clearance between them, so neither
/// route runs along the other's. Nothing changes where that room is
/// missing.
fn part_facing_stubs(ends: &mut BTreeMap<(EdgeId, ScopeId, bool), End>, c: f64) {
    // Every end with an axis-aligned stub by scope, axis, line and place.
    let mut lines: Vec<_> = ends
        .iter()
        .filter_map(|(&key, end)| {
            let (p, q) = (end.dock.point, end.dock.stub);
            let (dx, dy) = ((q.x - p.x).abs() > EPSILON, (q.y - p.y).abs() > EPSILON);
            match (dx, dy) {
                (true, false) => Some((key.1, true, p.y, p.x, key)),
                (false, true) => Some((key.1, false, p.x, p.y, key)),
                _ => None,
            }
        })
        .collect();
    // A line is equal within `EPSILON` (docks on one line may differ in the
    // last bits): its ends sort by place even where those bits disagree.
    lines.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
    for line in lines.chunk_by_mut(|a, b| (a.0, a.1) == (b.0, b.1) && (a.2 - b.2).abs() <= EPSILON) {
        line.sort_by(|a, b| a.3.total_cmp(&b.3));
    }
    for pair in lines.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if (a.0, a.1) != (b.0, b.1) || (a.2 - b.2).abs() > EPSILON || a.4.0 == b.4.0 {
            continue;
        }
        let along = |p: Point| if a.1 { p.x } else { p.y };
        let (da, db) = (ends[&a.4].dock, ends[&b.4].dock);
        // The first end's stub heads to the second, the second's back.
        let (sa, sb) = (along(da.stub) - along(da.point), along(db.point) - along(db.stub));
        let room = along(db.point) - along(da.point);
        if sa <= EPSILON || sb <= EPSILON || sa + sb < room - EPSILON {
            continue;
        }
        // A stub is its arrowhead and two clearances (or longer, from a
        // curved outline): one clearance of each may go, and a clearance
        // stays between them.
        let spare = room + c - sa - sb;
        if spare <= EPSILON {
            continue;
        }
        for (key, dock, length, sign) in [(a.4, da, sa - c, 1.0), (b.4, db, sb - c, -1.0)] {
            let reach = sign * (length + spare / 2.0);
            let stub = if a.1 {
                Point::new(dock.point.x + reach, dock.point.y)
            } else {
                Point::new(dock.point.x, dock.point.y + reach)
            };
            ends.get_mut(&key).expect("a listed end").dock.stub = stub;
        }
    }
}

fn item_dock(graph: &MeasuredGraph, scene: &SceneIndex, item: Endpoint, side: Side, fraction: f64, marker: Marker, clearance: f64) -> Dock {
    let placed = scene.items[&item];
    let bounds = placed.bounds;
    let point = match item {
        // A port on a slanted edge faces outward too (the validator checks
        // the outline's normal at the dock).
        Endpoint::Node(id) => graph.node(id).shape.attachment(placed.outline, side, fraction),
        // Group endpoints are portals; an item group end is never produced by
        // the hierarchy, but keep a well-defined rectangular attachment.
        Endpoint::Group(_) => {
            let mut usable = bounds;
            let top = placed.title.map_or(0.0, |t| t.bottom() - bounds.y + 2.0 * clearance);
            usable.y += top;
            usable.height -= top;
            side.point(usable, fraction)
        }
    };
    let length = marker.length + 2.0 * clearance;
    let stub = match side {
        Side::Top => Point::new(point.x, bounds.y - length),
        Side::Right => Point::new(bounds.right() + length, point.y),
        Side::Bottom => Point::new(point.x, bounds.bottom() + length),
        Side::Left => Point::new(bounds.x - length, point.y),
    };
    Dock { point, stub }
}

#[cfg(test)]
mod tests;

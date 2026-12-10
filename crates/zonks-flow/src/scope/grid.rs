//! A component-wide grid of measured tracks. Every group uses the same track
//! centres as its descendants and neighbours, including across portal chains.
use super::*;

mod authored;
pub(crate) mod cells;
mod labels;
mod tracks;

pub(crate) use authored::{GROUP_GUTTER, MAX_COORDINATE, sided};

type Cells = BTreeMap<Endpoint, (i64, i64)>;

/// A group endpoint is semantic; the boundary a transit crosses is chosen
/// from the positions of the group and its outside endpoint.
pub(crate) fn requested_face(edge: &Edge, portal: &Portal, plan: &EdgePlan) -> Option<Side> {
    (portal.kind == PortalKind::GroupEndpoint)
        .then(|| edge.requested_side(plan.segments[0].source == Terminal::Boundary(portal.id)))
        .flatten()
}

#[derive(Clone, Copy)]
struct Bounds {
    x: (i64, i64),
    y: (i64, i64),
}
impl Bounds {
    fn cell((x, y): (i64, i64)) -> Self {
        Self { x: (x, x), y: (y, y) }
    }
    fn union(self, b: Self) -> Self {
        Self {
            x: (self.x.0.min(b.x.0), self.x.1.max(b.x.1)),
            y: (self.y.0.min(b.y.0), self.y.1.max(b.y.1)),
        }
    }
    fn facing(self, other: Self, preferred: Side) -> Side {
        let a = if other.x.1 < self.x.0 {
            Some(Side::Left)
        } else if other.x.0 > self.x.1 {
            Some(Side::Right)
        } else {
            None
        };
        let b = if other.y.1 < self.y.0 {
            Some(Side::Top)
        } else if other.y.0 > self.y.1 {
            Some(Side::Bottom)
        } else {
            None
        };
        match (a, b) {
            (Some(side), None) | (None, Some(side)) => side,
            _ => preferred,
        }
    }
}

fn faces(graph: &MeasuredGraph, h: &Hierarchy, cells: &Cells, repairs: &Repairs) -> BTreeMap<PortalId, Side> {
    let mut bounds: BTreeMap<_, _> = cells.iter().map(|(&e, &p)| (e, Bounds::cell(p))).collect();
    for id in h.postorder() {
        let s = &h[id];
        if let Some(g) = s.group
            && let Some(area) = s.children.iter().map(|e| bounds[e]).reduce(Bounds::union)
        {
            bounds.insert(Endpoint::Group(g), area);
        }
    }
    let mut faces = BTreeMap::new();
    for (plan, edge) in h.edges.iter().zip(&graph.semantic.edges) {
        for seg in &plan.segments {
            for source in [true, false] {
                let Terminal::Boundary(id) = seg.terminal(source) else {
                    continue;
                };
                let p = &h.portals[id.0 as usize];
                let inner_source = match p.kind {
                    PortalKind::Transit if h[seg.scope].group == Some(p.group) => !source,
                    PortalKind::Transit => continue,
                    PortalKind::GroupEndpoint => source,
                };
                let d = h[h.scope(Some(p.group))].direction;
                let preferred = edge
                    .requested_side(inner_source)
                    .unwrap_or_else(|| if inner_source { d.outgoing() } else { d.incoming() });
                let side = if p.kind == PortalKind::Transit {
                    let outside = if inner_source { edge.target } else { edge.source };
                    {
                        let selected = bounds[&Endpoint::Group(p.group)].facing(bounds[&outside], preferred);
                        // A repair of either incident scope may ask for another
                        // transit face. The two semantic docking faces stay fixed.
                        let inside = repairs.terminal_side(seg.scope, edge.id, selected);
                        repairs.terminal_side(h.outer(p.group), edge.id, inside)
                    }
                } else {
                    preferred
                };
                faces.insert(id, side);
            }
        }
    }
    faces
}

/// One semantic anchor for every border a connector crosses. A group endpoint
/// has no inner connector; it aligns to its outside partner instead.
fn anchors(graph: &MeasuredGraph, h: &Hierarchy) -> BTreeMap<PortalId, Endpoint> {
    let mut result = BTreeMap::new();
    for (plan, edge) in h.edges.iter().zip(&graph.semantic.edges) {
        for s in &plan.segments {
            for source in [true, false] {
                let Terminal::Boundary(id) = s.terminal(source) else {
                    continue;
                };
                let p = &h.portals[id.0 as usize];
                if p.kind == PortalKind::GroupEndpoint || h[s.scope].group == Some(p.group) {
                    result.insert(id, if source { edge.target } else { edge.source });
                }
            }
        }
    }
    result
}

/// Each side of `group` that portals face: the length it needs for them
/// (`count + 2` pitches of two clearances and its widest marker, at 70 %
/// use) and that marker's width.
fn port_room(graph: &MeasuredGraph, h: &Hierarchy, faces: &BTreeMap<PortalId, Side>, group: GroupId, clear: f64) -> BTreeMap<Side, (f64, f64)> {
    let mut sides = BTreeMap::<Side, (usize, f64)>::new();
    for p in h
        .portals
        .iter()
        .filter(|p| p.group == group && graph.semantic_edge(p.edge).is_some_and(|e| e.visible))
    {
        let entry = sides.entry(faces[&p.id]).or_default();
        entry.0 += 1;
        let m = graph.edge(p.edge);
        entry.1 = entry.1.max(m.source_marker.width.max(m.target_marker.width));
    }
    (sides.into_iter())
        .map(|(side, (count, marker))| (side, ((count + 2) as f64 * (2.0 * clear + marker) / 0.7, marker)))
        .collect()
}

fn on_border(frame: Rect, side: Side, anchor: Point) -> Point {
    let part = if matches!(side, Side::Top | Side::Bottom) {
        (anchor.x - frame.x) / frame.width
    } else {
        (anchor.y - frame.y) / frame.height
    };
    side.point(frame, part.clamp(0.0, 1.0))
}

struct Grid<'a> {
    req: &'a LayoutRequest<'a>,
    h: &'a Hierarchy,
    repairs: &'a Repairs,
    cells: Cells,
    anchors: BTreeMap<PortalId, Endpoint>,
    faces: &'a BTreeMap<PortalId, Side>,
    portals: BTreeMap<GroupId, Vec<PortalId>>,
    labelled: BTreeMap<ScopeId, Vec<&'a ScopeSegment>>,
}

pub(crate) fn place(
    req: &LayoutRequest<'_>,
    h: &Hierarchy,
    repairs: &Repairs,
) -> Result<(BTreeMap<ScopeId, ScopeGeometry>, PortalSides), LayoutError> {
    // Authored cells are placed boxes; their first placement gives the
    // portal faces.
    let mut placed = None;
    let cells = if req.options.placement == Placement::Cells {
        let (cells, tracks) = authored::place(req, h, repairs, &BTreeSet::new(), None)?;
        placed = Some(tracks);
        cells
    } else {
        cells::derive(req.graph, h, req.budget.grid_vertices)?
    };
    let faces = faces(req.graph, h, &cells, repairs);
    // Placed again with the faces where a group side is shorter than its
    // portals need (`port_room`): the side grows to hold them.
    let clear = req.options.edge_clearance;
    let short = |tracks: &tracks::Tracks| {
        req.graph.semantic.groups.iter().any(|g| {
            let frame = tracks.item(Endpoint::Group(g.id));
            let title = req.graph.group(g.id).title.map_or(0.0, |t| t.width);
            port_room(req.graph, h, &faces, g.id, clear)
                .into_iter()
                .any(|(side, (cap, _))| match side {
                    Side::Top => frame.width < cap + title,
                    Side::Bottom => frame.width < cap,
                    Side::Left | Side::Right => frame.height < cap,
                })
        })
    };
    if placed.as_ref().is_some_and(short) {
        placed = None;
    }
    let mut portals = BTreeMap::<_, Vec<_>>::new();
    for p in &h.portals {
        if req.graph.semantic_edge(p.edge).is_some_and(|e| e.visible) {
            portals.entry(p.group).or_default().push(p.id);
        }
    }
    let mut labelled = BTreeMap::<_, Vec<_>>::new();
    for (p, e) in h.edges.iter().zip(&req.graph.semantic.edges) {
        if req.graph.edge(e.id).label.is_some() {
            let owner = h.layout_owner(p);
            let seg = p.segments.iter().find(|s| s.scope == owner).expect("edge's owner segment");
            labelled.entry(owner).or_default().push(seg);
        }
    }
    let mut grid = Grid {
        req,
        h,
        repairs,
        cells,
        anchors: anchors(req.graph, h),
        faces: &faces,
        portals,
        labelled,
    };
    let mut shelves = BTreeSet::new();
    loop {
        let before = shelves.len();
        let tracks = match placed.take() {
            Some(tracks) => tracks,
            None if req.options.placement == Placement::Cells => {
                let (cells, tracks) = authored::place(req, h, repairs, &shelves, Some(&faces))?;
                grid.cells = cells;
                tracks
            }
            None => tracks::build(&grid, repairs, &shelves)?,
        };
        let placed = grid.geometry(&tracks, &mut shelves)?;
        if before == shelves.len() {
            return Ok((placed, faces));
        }
        // A measured label that lacks a free approach to its docks gets a
        // row inside its owning scope. Re-size the shared tracks so the row
        // in a nested group also clears its neighbours. Each retry reserves
        // a shelf in at least one additional scope.
    }
}

impl Grid<'_> {
    fn ports(&self, group: Option<GroupId>) -> &[PortalId] {
        group.and_then(|g| self.portals.get(&g)).map_or(&[], Vec::as_slice)
    }

    fn portal_point(&self, tracks: &tracks::Tracks, id: PortalId) -> Point {
        let portal = &self.h.portals[id.0 as usize];
        let frame = tracks.item(Endpoint::Group(portal.group));
        let side = self.faces[&id];
        let other = self.anchors[&id];
        let mut anchor = tracks.centre(self.cells[&other]);
        let edge = self.req.graph.semantic_edge(portal.edge).expect("validated edge");
        let m = self.req.graph.edge(portal.edge);
        let c = self.req.options.edge_clearance;
        if portal.kind == PortalKind::Transit
            && let Endpoint::Node(n) = other
        {
            let source = other == edge.source;
            if let Some(dock) = edge.requested_side(source)
                && matches!(side, Side::Top | Side::Bottom) != matches!(dock, Side::Top | Side::Bottom)
            {
                // Entering a different face from the inner endpoint's dock:
                // put the crossing on the stub's line so the route clears
                // the body before it turns toward the border.
                let node = self.req.graph.node(n);
                let outline = tracks.item(other).inset(node.margins);
                let tip = on_border(outline, dock, node.shape.dock_center(outline));
                let marker = if source { m.source_marker.length } else { m.target_marker.length };
                let reach = 2.0 * c + marker;
                let normal = dock.normal();
                anchor = tip.translated(Point::new(normal.x * reach, normal.y * reach));
            }
        }
        if portal.kind == PortalKind::GroupEndpoint
            && let Endpoint::Group(peer) = other
            && peer != portal.group
        {
            let other_side = edge.requested_side(edge.source == other);
            if let Some(partner) = other_side
                && matches!(side, Side::Top | Side::Bottom) != matches!(partner, Side::Top | Side::Bottom)
            {
                let peer_frame = tracks.item(other);
                let toward = if peer_frame.contains_rect(frame) { partner.opposite() } else { partner };
                let normal = toward.normal();
                let marker = if edge.source == other {
                    m.source_marker.length
                } else {
                    m.target_marker.length
                };
                let reach = 2.0 * c + marker;
                anchor = partner.point(peer_frame, 0.5).translated(Point::new(reach * normal.x, reach * normal.y));
            }
            if edge.source_side == Some(side.opposite()) || edge.target_side == Some(side.opposite()) {
                // Neither endpoint has an inner segment. When their requested
                // sides face each other, both borders can use the midpoint of
                // their common usable stretch.
                let horizontal = matches!(side, Side::Top | Side::Bottom);
                let interval = |g: GroupId| {
                    let r = tracks.item(Endpoint::Group(g));
                    let m = self.req.graph.group(g);
                    let inset = self.req.options.edge_clearance;
                    if horizontal {
                        (r.x + inset, r.right() - inset)
                    } else {
                        (
                            r.y + m.title.map_or(inset, |s| m.padding.top + s.height + 2.0 * inset),
                            r.bottom() - inset,
                        )
                    }
                };
                let (a, b) = interval(portal.group);
                let (c, d) = interval(peer);
                let (lo, hi) = (a.max(c), b.min(d));
                if lo <= hi {
                    let shared = (lo + hi) / 2.0;
                    if horizontal {
                        anchor.x = shared;
                    } else {
                        anchor.y = shared;
                    }
                }
            }
        }
        // A corner has no room for a turn inside the border, or for a
        // marker outside it. Leave at least a dock pitch at either end.
        let clearance = 2.0 * c + m.source_marker.width.max(m.target_marker.width) / 2.0;
        let measure = self.req.graph.group(portal.group);
        let horizontal = matches!(side, Side::Top | Side::Bottom);
        let (low, high) = if horizontal {
            (frame.x + clearance, frame.right() - clearance)
        } else {
            (
                frame.y + measure.title.map_or(0.0, |t| measure.padding.top + t.height) + clearance,
                frame.bottom() - clearance,
            )
        };
        if low <= high {
            if horizontal {
                anchor.x = anchor.x.clamp(low, high);
            } else {
                anchor.y = anchor.y.clamp(low, high);
            }
        }
        on_border(frame, side, anchor)
    }

    fn geometry(&self, tracks: &tracks::Tracks, shelves: &mut BTreeSet<ScopeId>) -> Result<BTreeMap<ScopeId, ScopeGeometry>, LayoutError> {
        let mut result = BTreeMap::new();
        let clear = self.req.options.edge_clearance;
        for scope in &self.h.scopes {
            let id = scope.id;
            let frame = tracks.scope(id);
            let shift = Point::new(-frame.x, -frame.y);
            let children: Vec<_> = scope
                .children
                .iter()
                .map(|&item| {
                    let (col, row) = self.cells[&item];
                    PlacedChild {
                        item,
                        bounds: tracks.item(item).translated(shift),
                        rank: tracks.cols[&col].0 as i64,
                        order: tracks.rows[&row].0,
                    }
                })
                .collect();
            let mut ports = BTreeMap::new();
            let mut top = Vec::new();
            let mut top_marker: f64 = 0.0;
            for &p in self.ports(scope.group) {
                let side = self.faces[&p];
                let pt = self.portal_point(tracks, p).translated(shift);
                ports.insert(p, Point::new(pt.x / frame.width, pt.y / frame.height));
                if side == Side::Top {
                    top.push(pt.x);
                    let m = self.req.graph.edge(self.h.portals[p.0 as usize].edge);
                    top_marker = top_marker.max(m.source_marker.width.max(m.target_marker.width));
                }
            }
            let title = scope.group.and_then(|g| {
                let m = self.req.graph.group(g);
                let size = m.title?;
                // Mermaid's architecture title sits in the group's top-left
                // corner (`drawGroups`); authored cells centre theirs.
                let corner = self.req.options.placement == Placement::Grid;
                let (left, centre, y) = if corner {
                    (0.0, size.width / 2.0, 0.0)
                } else {
                    (m.padding.left, frame.width / 2.0, m.padding.top)
                };
                let x = position::floated_title(
                    centre,
                    (left, frame.width - m.padding.right),
                    size.width,
                    title_margin(clear, Some(top_marker)),
                    &top,
                )
                .unwrap_or(centre);
                Some(Rect::new(x - size.width / 2.0, y, size.width, size.height))
            });
            let labels = labels::place(
                self,
                tracks,
                id,
                frame,
                title.map(|r| r.translated(Point::new(frame.x, frame.y))),
                shelves,
            )?
            .into_iter()
            .map(|l| l.translated(shift))
            .collect();
            let record = Recorded::new(|| {
                let ranks: Vec<_> = children.iter().map(|c| c.rank).collect();
                let orders: Vec<_> = children.iter().map(|c| c.order).collect();
                let layers: BTreeMap<_, _> = children
                    .iter()
                    .map(|c| {
                        let p = tracks.centre(self.cells[&c.item]).translated(shift);
                        (c.rank * 2, crate::channel::to_frame(scope.direction, p).1)
                    })
                    .collect();
                crate::attribution::ScopeRecord {
                    rank_hash: crate::attribution::hash(ranks),
                    order_hash: crate::attribution::hash(orders),
                    layers: layers.into_iter().collect(),
                    ..Default::default()
                }
            });
            result.insert(
                id,
                ScopeGeometry {
                    size: frame.size(),
                    children,
                    labels,
                    title,
                    corridors: BTreeMap::new(),
                    groups: Vec::new(),
                    endpoints: Vec::new(),
                    port_order: PortOrder::new(),
                    portal_sides: BTreeMap::new(),
                    outer_order: OuterOrder::new(),
                    box_links: BTreeSet::new(),
                    border_ports: ports.clone(),
                    ports,
                    order_crossings: 0,
                    swept_root: None,
                    record,
                },
            );
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests;

//! Phase 6a: items, open groups, their endpoints and the long-edge corridors.
use super::*;

/// Phase 6a: items, open groups, their endpoints and the long-edge
/// corridors, at the scope's origin.
pub(super) fn content(cx: &Scope<'_>, l: &Layering, x: &IxVec<VertexIx, f64>, a: &Along) -> Result<Content, LayoutError> {
    let Scope {
        h,
        id,
        scope,
        graph,
        direction,
        clearance,
        repairs,
        ..
    } = *cx;
    let Layering {
        terms,
        clusters,
        ranks,
        sizes,
        layered,
        anchors,
        reservations,
        ..
    } = l;
    let Along {
        spans,
        depth,
        pads,
        along,
        tops,
        bottoms,
        extent: cursor,
    } = a;
    let cursor = *cursor;
    let positions = layered.semantic_positions();
    let nesting = layered.nesting();
    let anchored: BTreeSet<(VertexIx, ClusterIx)> = anchors.iter().map(|a| (a.vertex, a.cluster)).collect();
    let group_of = |c: ClusterIx| h.group_of(clusters.scopes[c.index()]);
    let pad = scope.group.map_or(Insets::uniform(0.0), |g| graph.group(g).padding);
    let title = scope.group.and_then(|g| graph.group(g).title);
    let lanes = repairs.boundary(id, reservations.perimeter);
    let origin = Point::new(pad.left + lanes.left, pad.top + lanes.top + title.map_or(0.0, |s| s.height + clearance));
    let mut children = vec![];
    let mut width = 0.0f64;
    let mut height = 0.0f64;
    for (i, term) in terms.iter().enumerate() {
        // The first vertices are the terms, in order.
        let v = VertexIx::new(i);
        let rect = place::physical(x[v], along[v], sizes[i], direction, cursor).translated(origin);
        width = width.max(rect.right());
        height = height.max(rect.bottom());
        if let Terminal::Item(item) = term {
            children.push(PlacedChild {
                item: *item,
                bounds: rect,
                rank: ranks[i] / 2,
                order: positions[v].unwrap(),
            });
        }
    }
    // An open group's box spans its border blocks across the flow and its
    // layers plus reservations along it.
    // Along the flow a box hugs its content too: a tall neighbour in one of
    // its layers must not stretch it. Nested boxes are fitted first; a box
    // spans its direct members (and the anchors of edges to it) and its
    // children's boxes plus its own reservations, never beyond its layers.
    // A horizontal flow's title runs along the flow and keeps the layers'
    // extent.
    let mut ranges: Vec<(f64, f64)> = spans
        .iter()
        .enumerate()
        .map(|(c, &(first, last))| (tops[first] - depth[c].0, bottoms[last] + depth[c].1))
        .collect();
    let Membership {
        layer_of,
        kids,
        members,
        sides,
        first_borders,
    } = membership(layered, clusters, spans);
    // Every vertex has a layer, a cluster's layers lie within its parent's
    // and its first layer holds both its borders (all read below: extents
    // are taken bottom-up).
    let internal = |code: &str, message: &str| {
        let mut d = Diagnostic::new(code, message);
        d.scope = Some(id);
        Err(LayoutError::Internal(d))
    };
    if layer_of.iter().any(|&l| l == NO_LAYER) {
        return internal("unlayered-vertex", "A working vertex is in no layer");
    }
    if (0..spans.len()).any(|c| clusters.parent[c].is_some_and(|p| spans[c].0 < spans[p.index()].0 || spans[p.index()].1 < spans[c].1)) {
        return internal("cluster-span", "A cluster's layers exceed its parent's");
    }
    if first_borders.iter().any(|&(s, e)| s == NO_VERTEX || e == NO_VERTEX) {
        return internal("cluster-borders", "A cluster has no border vertices in its first layer");
    }
    let in_span = |v: VertexIx, c: ClusterIx| (spans[c.index()].0..=spans[c.index()].1).contains(&layer_of[v]);
    let lane = |c: ClusterIx| clusters.lanes[c.index()].is_some();
    for c in (0..spans.len()).rev().map(ClusterIx::new) {
        // Lanes span the whole layout along the flow.
        if (direction.horizontal() && graph.group(group_of(c)).title.is_some()) || lane(c) {
            continue;
        }
        let direct = members[c]
            .iter()
            .filter(|&&v| in_span(v, c) && (layered.nodes[v].size.width > EPSILON || anchored.contains(&(v, c))))
            .map(|&v| {
                let half = layered.nodes[v].size.height / 2.0;
                (along[v] - half, along[v] + half)
            });
        let children = kids[c].iter().map(|&k| ranges[k.index()]);
        if let Some((lo, hi)) = direct.chain(children).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
            let layers = ranges[c.index()];
            ranges[c.index()] = (layers.0.max(lo - pads[c.index()].0), layers.1.min(hi + pads[c.index()].1));
        }
    }
    // The room a visible loop's label on vertex `v`'s item takes beside it,
    // before and after it across the flow (on its loop's side): its reach
    // beyond the dock (`labels`), the label, and the loop's turn a clearance
    // beyond the carrier's end, as `spacing::reservations` reserves it.
    let loops = self_loops(graph);
    let loop_label = |v: VertexIx| -> (f64, f64) {
        match layered.nodes[v].original.and_then(|i| Some((i, terms.get(i)?))) {
            Some((index, Terminal::Item(item))) => loop_label_room(cx, reservations, &loops, index, *item),
            _ => (0.0, 0.0),
        }
    };
    let borders = |c: ClusterIx| first_borders[c];
    // The stubs of ends spilled across the flow stay inside the box.
    let reach = |v: VertexIx| {
        let Some(Terminal::Item(item)) = layered.nodes[v].original.and_then(|i| terms.get(i)) else {
            return (0.0, 0.0);
        };
        let (before, after) = if direction.horizontal() {
            (Side::Top, Side::Bottom)
        } else {
            (Side::Left, Side::Right)
        };
        let loops = &reservations.loops;
        let reach = |side: Side| loops.reach(*item, side).max(loops.loop_reach(graph, *item, side, clearance));
        (reach(before), reach(after))
    };
    let extent = |v: VertexIx| {
        let half = layered.nodes[v].size.width / 2.0;
        let (before, after) = reach(v);
        (x[v] - half - before, x[v] + half + after)
    };
    let hull = |a: Option<(f64, f64)>, b: (f64, f64)| Some(a.map_or(b, |a: (f64, f64)| (a.0.min(b.0), a.1.max(b.1))));
    // The extent of each cluster's content that is not zero-size: every
    // vertex inside it (its own borders aside) in its layers. Spans nest,
    // so a vertex counts for the clusters from the deepest one around it
    // whose layers hold it outward: each is taken there and the clusters
    // take their children's.
    let mut wide: Vec<Option<(f64, f64)>> = vec![None; spans.len()];
    for v in layered.nodes.indices() {
        if layered.nodes[v].size.width <= EPSILON {
            continue;
        }
        let mut around = match layered.border[v] {
            Some(b) => clusters.parent[b.cluster.index()],
            None => layered.cluster[v],
        };
        while let Some(c) = around.filter(|&c| !in_span(v, c)) {
            around = clusters.parent[c.index()];
        }
        if let Some(c) = around {
            wide[c.index()] = hull(wide[c.index()], extent(v));
        }
    }
    for c in (0..spans.len()).rev().map(ClusterIx::new) {
        if let (Some(p), Some(e)) = (clusters.parent[c.index()], wide[c.index()]) {
            wide[p.index()] = hull(wide[p.index()], e);
        }
    }
    // Zero-size anchors of edges to a cluster count for it.
    let mut narrow: Vec<Vec<VertexIx>> = vec![Vec::new(); spans.len()];
    for &(v, c) in &anchored {
        if layered.nodes[v].size.width <= EPSILON
            && nesting.within(layered, v, c)
            && layered.border[v].is_none_or(|b| b.cluster != c)
            && in_span(v, c)
        {
            narrow[c.index()].push(v);
        }
    }
    // Members with a loop label beside them, in layer order (only the
    // clusters read them).
    let labeled: Vec<(VertexIx, (f64, f64))> = (layered.layers.iter())
        .filter(|_| !spans.is_empty())
        .flatten()
        .filter(|&&v| layered.border[v].is_none())
        .map(|&v| (v, loop_label(v)))
        .filter(|&(_, room)| room != (0.0, 0.0))
        .collect();
    // Across the flow, nested boxes first: a box grows over its children's.
    let mut crosses = vec![(0.0, 0.0); spans.len()];
    for c in (0..spans.len()).rev().map(ClusterIx::new) {
        let (s, e) = borders(c);
        // The outermost borders over all of the group's layers (their blocks
        // need not line up when the group stacks against others).
        let mut cross = (f64::INFINITY, f64::NEG_INFINITY);
        for &v in sides[c].iter().filter(|&&v| in_span(v, c)) {
            match layered.border[v] {
                Some(Border { start: true, .. }) => {
                    cross.0 = cross.0.min(x[v] - layered.nodes[v].size.width / 2.0);
                }
                _ => {
                    cross.1 = cross.1.max(x[v] + layered.nodes[v].size.width / 2.0);
                }
            }
        }
        // The borders keep every outsider out, but compaction may leave them
        // short of an outsider rather than at the content: the box hugs its
        // content (members, labels, nested boxes and the anchors of edges to
        // it; not the zero-size dummies of connectors leaving it, which may
        // cross its border) plus the border blocks' padding, never beyond the
        // borders. A vertical flow's title was given its width and position
        // against the borders; such a box keeps them.
        let titled = !direction.horizontal() && graph.group(group_of(c)).title.is_some();
        // Lanes keep their borders: neighbouring lanes share them.
        let content = narrow[c.index()]
            .iter()
            .fold(wide[c.index()], |a, &v| hull(a, extent(v)))
            .filter(|_| !titled && !lane(c));
        if let Some((lo, hi)) = content {
            cross = (
                cross.0.max(lo - layered.nodes[s].size.width),
                cross.1.min(hi + layered.nodes[e].size.width),
            );
        }
        // Placement reserves no room for a loop label between a member and
        // the border: the box grows over it.
        for &(v, room) in &labeled {
            if in_span(v, c) && nesting.within(layered, v, c) {
                let half = layered.nodes[v].size.width / 2.0;
                cross = (
                    cross.0.min(x[v] - half - room.0 - layered.nodes[s].size.width),
                    cross.1.max(x[v] + half + room.1 + layered.nodes[e].size.width),
                );
            }
        }
        // A child's box may have grown over a loop label: it stays inside,
        // by this box's padding.
        for &k in &kids[c] {
            cross = (
                cross.0.min(crosses[k.index()].0 - layered.nodes[s].size.width),
                cross.1.max(crosses[k.index()].1 + layered.nodes[e].size.width),
            );
        }
        crosses[c.index()] = cross;
    }
    // Every lane spans the layout's whole extent along the flow.
    if let Some(whole) = (0..spans.len())
        .map(ClusterIx::new)
        .filter(|&c| lane(c))
        .map(|c| ranges[c.index()])
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    {
        for c in (0..spans.len()).map(ClusterIx::new).filter(|&c| lane(c)) {
            ranges[c.index()] = whole;
        }
    }
    let mut groups = Vec::with_capacity(spans.len());
    for (c, &cross) in crosses.iter().enumerate() {
        let c = ClusterIx::new(c);
        let layer = &layered.layers[spans[c.index()].0];
        let (s, _) = borders(c);
        let range = ranges[c.index()];
        let bounds = crate::clusters::physical_span(cross, range, direction, cursor).translated(origin);
        let g = group_of(c);
        let measured = graph.group(g);
        // A horizontal flow's lane title stands at the lane's left, centred.
        let mut title = crate::clusters::title_rect(bounds, measured, lane(c) && direction.horizontal());
        // A vertical flow's title stands centred unless a connector entering
        // the box's top layer stands in its band: then it floats to the
        // clear place nearest the centre.
        if let Some(t) = title.as_mut().filter(|_| !direction.horizontal() && !lane(c)) {
            let (s, e) = borders(c);
            let down = direction == Direction::Down;
            let top = spans[c.index()];
            let layer = &layered.layers[if down { top.0 } else { top.1 }];
            let entries: Vec<f64> = super::position::title_entries(layered, layer, c, x, down)
                .into_iter()
                .map(|(_, p)| p)
                .collect();
            let centre = (cross.0 + cross.1) / 2.0;
            let inner = (cross.0 + layered.nodes[s].size.width, cross.1 - layered.nodes[e].size.width);
            let half = t.width / 2.0 + clearance;
            let blocked = entries.iter().any(|&p| p > centre - half + EPSILON && p < centre + half - EPSILON);
            if blocked && let Some(p) = super::position::floated_title(centre, inner, t.width, clearance, &entries) {
                t.x = bounds.x + (p - cross.0) - t.width / 2.0;
            }
        }
        let order = layer
            .iter()
            .take_while(|&&v| v != s)
            .filter(|&&v| layered.nodes[v].original.is_some_and(|i| i < layered.semantic_count))
            .count();
        width = width.max(bounds.right());
        height = height.max(bounds.bottom());
        groups.push(OpenGroup {
            id: g,
            bounds,
            title,
            rank: clusters.spans[c.index()].0 / 2,
            order,
        });
    }
    let endpoints = open_endpoints(l, x, &ranges, direction, cursor, origin);
    let mut corridors = corridor_points(l, x, along, direction, cursor, origin);
    // A border port's place across the flow, on the layers' first or last
    // edge along it (only the place across the flow is read), and the
    // side it lies on. The scope ends at its border ports along the flow
    // (`position::along` gives them their room); across it the content
    // spans them (placement can fan them out beyond every member).
    let ports: BTreeMap<PortalId, (Point, Side)> = l
        .ports
        .iter()
        .map(|port| {
            let (along, side) = if port.start {
                (0.0, direction.incoming())
            } else {
                (cursor, direction.outgoing())
            };
            let p = place::physical(x[port.vertex], along, Size::default(), direction, cursor);
            (port.portal, (p.center().translated(origin), side))
        })
        .collect();
    for (p, _) in ports.values() {
        width = width.max(p.x);
        height = height.max(p.y);
    }
    // A long connector's lane beyond everything placed across the flow (the
    // members with their spilled stubs and loops, the open groups' borders,
    // the border ports and the labels on a vertex) lies in the scope too:
    // outside its region the corridor cannot be routed. Such lanes close up
    // to what is placed, the first a clearance beyond it and each next one
    // two clearances further, and the scope ends at the last; a lane
    // between a label and the members keeps its place.
    let horizontal = direction.horizontal();
    let across = |p: &Point| if horizontal { p.y } else { p.x };
    // A working vertex's place across the flow is never mirrored.
    let start = if horizontal { origin.y } else { origin.x };
    let placed = (layered.nodes.indices())
        .filter(|&v| layered.nodes[v].size.width > EPSILON)
        .map(|v| start + extent(v).1)
        .fold(if horizontal { height } else { width }, f64::max);
    let mut outer: Vec<f64> = (corridors.values().flatten()).map(across).filter(|&at| at > placed + EPSILON).collect();
    outer.sort_by(f64::total_cmp);
    outer.dedup_by(|a, b| (*a - *b).abs() < EPSILON);
    for p in corridors.values_mut().flatten() {
        let at = across(p);
        let closed = if at > placed + EPSILON {
            let before = outer.partition_point(|&o| o < at - EPSILON);
            at.min(placed + clearance * (2 * before + 1) as f64)
        } else {
            at
        };
        if horizontal {
            p.y = closed;
            height = height.max(closed);
        } else {
            p.x = closed;
            width = width.max(closed);
        }
    }
    Ok(Content {
        pad,
        title,
        lanes,
        origin,
        children,
        groups,
        endpoints,
        corridors,
        ports,
        labels: vec![],
        width,
        height,
    })
}

/// The visible loops, in edge order (`loop_label_room` reads them).
pub(super) fn self_loops(graph: &MeasuredGraph) -> Vec<&Edge> {
    graph.semantic.edges.iter().filter(|e| e.visible && e.source == e.target).collect()
}

/// The room a visible loop's label on item `item` (term `index`) takes
/// beside it, before and after it across the flow (on its loop's side): its
/// reach beyond the dock (`labels`), the label, and the loop's turn a
/// clearance beyond the carrier's end, as `spacing::reservations` reserves
/// it.
pub(super) fn loop_label_room(cx: &Scope<'_>, reservations: &spacing::Reservations, loops: &[&Edge], index: usize, item: Endpoint) -> (f64, f64) {
    let Scope {
        id,
        graph,
        direction,
        clearance,
        repairs,
        ..
    } = *cx;
    let mut room = (0.0f64, 0.0f64);
    for e in loops.iter().filter(|e| e.source == item) {
        let m = graph.edge(e.id);
        let Some(label) = m.label else { continue };
        let side = reservations
            .loops
            .side(e.id)
            .unwrap_or_else(|| repairs.terminal_side(id, e.id, spacing::side(direction, false, true, true)));
        let (across, before, after) = if direction.horizontal() {
            (label.height, side == Side::Top, side == Side::Bottom)
        } else {
            (label.width, side == Side::Left, side == Side::Right)
        };
        let extent = spacing::get(reservations.arrowheads[index], side) + across + clearance * 5.0;
        if before {
            room.0 = room.0.max(extent);
        }
        if after {
            room.1 = room.1.max(extent);
        }
    }
    room
}

/// No vertex or layer (an unset entry).
const NO_VERTEX: VertexIx = VertexIx::new(usize::MAX);
const NO_LAYER: LayerIx = LayerIx::new(usize::MAX);

/// Each vertex's layer; each cluster's children, direct members and border
/// vertices (in layer order), and its borders in its first layer.
struct Membership {
    layer_of: IxVec<VertexIx, LayerIx>,
    kids: IxVec<ClusterIx, Vec<ClusterIx>>,
    members: IxVec<ClusterIx, Vec<VertexIx>>,
    sides: IxVec<ClusterIx, Vec<VertexIx>>,
    first_borders: IxVec<ClusterIx, (VertexIx, VertexIx)>,
}

fn membership(layered: &Layered, clusters: &crate::clusters::Clusters, spans: &[(LayerIx, LayerIx)]) -> Membership {
    let mut layer_of = IxVec::filled(layered.nodes.len(), NO_LAYER);
    let mut kids = IxVec::filled(spans.len(), Vec::new());
    let mut members = IxVec::filled(spans.len(), Vec::new());
    let mut sides = IxVec::filled(spans.len(), Vec::new());
    let mut first_borders = IxVec::filled(spans.len(), (NO_VERTEX, NO_VERTEX));
    for (k, parent) in clusters.parent.iter().enumerate() {
        if let Some(p) = *parent {
            kids[p].push(ClusterIx::new(k));
        }
    }
    for (li, layer) in layered.layers.iter_enumerated() {
        for &v in layer {
            layer_of[v] = li;
            match (layered.border[v], layered.cluster[v]) {
                (Some(Border { cluster: c, start }), _) => {
                    sides[c].push(v);
                    let first = &mut first_borders[c];
                    let slot = if start { &mut first.0 } else { &mut first.1 };
                    if spans[c.index()].0 == li && *slot == NO_VERTEX {
                        *slot = v;
                    }
                }
                (None, Some(c)) => members[c].push(v),
                (None, None) => {}
            }
        }
    }
    Membership {
        layer_of,
        kids,
        members,
        sides,
        first_borders,
    }
}

/// An edge to an open group docks on the box border next to its anchor.
fn open_endpoints(l: &Layering, x: &IxVec<VertexIx, f64>, ranges: &[(f64, f64)], direction: Direction, cursor: f64, origin: Point) -> Vec<PortalEnd> {
    l.anchors
        .iter()
        .map(
            |&Anchor {
                 vertex: v,
                 cluster: c,
                 top,
                 portal,
                 ..
             }| {
                let (along, side) = if top {
                    (ranges[c.index()].0, direction.incoming())
                } else {
                    (ranges[c.index()].1, direction.outgoing())
                };
                let point = place::physical(x[v], along, Size::default(), direction, cursor)
                    .center()
                    .translated(origin);
                PortalEnd { portal, side, point }
            },
        )
        .collect()
}

/// The long-edge corridors: each edge's working vertices that are neither
/// items nor anchors, in link order.
fn corridor_points(
    l: &Layering,
    x: &IxVec<VertexIx, f64>,
    along: &IxVec<VertexIx, f64>,
    direction: Direction,
    cursor: f64,
    origin: Point,
) -> BTreeMap<EdgeId, Vec<Point>> {
    let mut corridors = BTreeMap::<EdgeId, Vec<Point>>::new();
    let mut anchored = IxVec::filled(l.layered.nodes.len(), false);
    for anchor in l.anchors.iter() {
        anchored[anchor.vertex] = true;
    }
    for a in &l.layered.links {
        // An anchor orders an edge to an open group among the group's
        // members, inside its box; the edge docks on the border, so the
        // anchor is no waypoint of its route.
        // A border port is the portal's own place, no waypoint either.
        let port = l.layered.ports.get(a.target).copied().unwrap_or(false);
        if l.layered.nodes[a.target].original.is_none() && !anchored[a.target] && !port {
            let p = place::physical(x[a.target], along[a.target], Size::default(), direction, cursor)
                .center()
                .translated(origin);
            corridors.entry(a.edge).or_default().push(p);
        }
    }
    corridors
}

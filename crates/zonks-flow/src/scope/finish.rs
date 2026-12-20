//! Phases 6b and 6c: edge labels and the scope's size and final geometry.
use super::*;

/// Phase 6b: edge labels, on their label vertex, beside their dock, or on the
/// shelf below the scope as the last resort.
pub(super) fn labels(
    cx: &Scope<'_>,
    l: &Layering,
    x: &IxVec<VertexIx, f64>,
    a: &Along,
    ports: &BTreeMap<(usize, EdgeId, bool), f64>,
    content: &mut Content,
) {
    let Scope {
        h,
        id,
        scope,
        graph,
        o,
        direction,
        clearance,
        gap,
        repairs,
        ..
    } = *cx;
    let Layering {
        terms,
        arcs,
        segment_arc,
        label_vertex,
        ..
    } = l;
    let (along, cursor) = (&a.along, a.extent);
    let rank_gap = o.rank_spacing + clearance * 2.0;
    let Content {
        origin,
        children,
        groups,
        endpoints,
        labels,
        width,
        height,
        ..
    } = content;
    let origin = *origin;
    let mut label_x = origin.x;
    // The labels on label vertices, where placement put them: a label
    // beside a dock keeps clear of them too, whichever edge comes first.
    let hosted: Vec<Rect> = (h.edges.iter())
        .filter(|edge| h.layout_owner(edge) == id)
        .filter_map(|edge| {
            let size = graph.edge(edge.edge).label?;
            let order = scope.segments.iter().position(|s| s.edge == edge.edge)?;
            let v = segment_arc[order]
                .and_then(|k| label_vertex[k])
                .or_else(|| l.hidden_labels.get(&edge.edge).copied())?;
            Some(place::physical(x[v], along[v], size, direction, cursor).translated(origin))
        })
        .collect();
    // Each node child with the stubs docked on its sides (their reservation,
    // the stub's two clearances and a label's one): a label beside another
    // item keeps off them. Built for the first label beside a dock.
    let stubbed = std::cell::OnceCell::new();
    let stubbed = |children: &[PlacedChild]| {
        stubbed.get_or_init(|| {
            let at: BTreeMap<Endpoint, usize> = children.iter().enumerate().map(|(i, c)| (c.item, i)).collect();
            let mut stubbed: Vec<Rect> = children.iter().map(|c| c.bounds.inflate(clearance * 2.0)).collect();
            for &(index, _, _, side, _) in &l.reservations.ends {
                let Terminal::Item(item @ Endpoint::Node(_)) = terms[index] else {
                    continue;
                };
                let Some(&i) = at.get(&item) else {
                    continue;
                };
                let reach = spacing::get(l.reservations.terminals[index], side) + clearance * 3.0;
                let r = children[i].bounds;
                let grown = match side {
                    Side::Top => Rect::new(r.x, r.y - reach, r.width, reach),
                    Side::Bottom => Rect::new(r.x, r.bottom(), r.width, reach),
                    Side::Left => Rect::new(r.x - reach, r.y, reach, r.height),
                    Side::Right => Rect::new(r.right(), r.y, reach, r.height),
                };
                stubbed[i] = stubbed[i].union(grown);
            }
            stubbed
        })
    };
    // The shelf: below the items, the labels placed on label vertices and
    // the labels beside docks placed before its first label.
    let mut label_y = None;
    for edge in &h.edges {
        if h.layout_owner(edge) != id {
            continue;
        }
        if let Some(size) = graph.edge(edge.edge).label {
            let mut host_direction = direction;
            // A label vertex places the label on its connector's line; the
            // carrier runs along the edge, against the flow for feedback.
            let gap_host = scope
                .segments
                .iter()
                .position(|s| s.edge == edge.edge)
                .and_then(|order| segment_arc[order])
                .and_then(|k| label_vertex[k].map(|v| (k, v)))
                .map(|(k, v)| {
                    host_direction = if arcs[k].reversed { direction.opposite() } else { direction };
                    v
                })
                .or_else(|| l.hidden_labels.get(&edge.edge).copied())
                .map(|v| place::physical(x[v], along[v], size, direction, cursor).translated(origin));
            // Without a label vertex (a loop, or a segment to this scope's
            // own boundary) the label sits just beyond its child's dock, with
            // the carrier along the dock normal. The shelf below the scope is
            // only the last resort.
            let beside = gap_host.is_none().then(|| {
                let segment = edge.segments.iter().find(|s| s.scope == id)?;
                let measured = graph.edge(edge.edge);
                let source = [true, false]
                    .into_iter()
                    .find(|&source| spacing::beside_label(h, id, segment, source, measured).is_some())?;
                let item = h.project(id, segment.terminal(source))?;
                let r = children.iter().find(|c| c.item == item)?.bounds;
                let a = h.project(id, segment.source);
                let b = h.project(id, segment.target);
                // A closed child's portal faces by the portal rule (its
                // other end is this scope's own border: never beside it).
                let side = match segment.terminal(source) {
                    Terminal::Boundary(p) => {
                        let portal = &h.portals[p.0 as usize];
                        spacing::portal_face(h, repairs, cx.faces, portal)
                            .sides()
                            .next()
                            .expect("a portal face has a side")
                    }
                    Terminal::Item(_) => l
                        .reservations
                        .loops
                        .end(edge.edge, source)
                        .unwrap_or_else(|| repairs.terminal_side(id, edge.edge, spacing::side(direction, false, a == b, source))),
                };
                // Every end on the side docks there (a loop's other end,
                // the side's other loops and connectors): their stubs and
                // arrowheads must stay outside the label too.
                let index = terms
                    .iter()
                    .position(|t| *t == Terminal::Item(item))
                    .expect("a child item is a terminal of its scope");
                let reach = spacing::get(l.reservations.arrowheads[index], side) + clearance * 3.0;
                // Center the label on its port's line, as docked after placement.
                let fraction = terms
                    .iter()
                    .position(|t| *t == Terminal::Item(item))
                    .and_then(|v| ports.get(&(v, edge.edge, source)))
                    .copied()
                    .unwrap_or(0.5);
                let line_x = r.x + fraction * r.width;
                let line_y = r.y + fraction * r.height;
                // An arrowhead on a side across, wider than its port's
                // distance from this side's corner, reaches past this side:
                // the label clears it too.
                let overhang = (l.reservations.ends.iter())
                    .filter(|&&(v, _, _, s, _)| v == index && s != side && s != side.opposite())
                    .filter_map(|&(_, e, source, _, width)| {
                        let f = *ports.get(&(index, e, source))?;
                        let along = if matches!(side, Side::Top | Side::Bottom) { r.height } else { r.width };
                        let before = if matches!(side, Side::Top | Side::Left) { f } else { 1.0 - f };
                        Some(width / 2.0 - before * along)
                    })
                    .fold(0.0, f64::max);
                let reach = reach.max(overhang + clearance * 3.0);
                // A loop's arrival port, on the same side.
                let arrival = (a == b)
                    .then(|| {
                        terms
                            .iter()
                            .position(|t| *t == Terminal::Item(item))
                            .and_then(|v| ports.get(&(v, edge.edge, !source)))
                            .copied()
                            .unwrap_or(0.5)
                    })
                    .map(|f| (r.x + f * r.width, r.y + f * r.height));
                // Labels stay in their edge's owning group, clear of every
                // other box. An open box around the child that is not the
                // owner's (the edge leaves it on its way to the owner's
                // boundary: a group to its descendant) is the child here:
                // the label goes beyond its outermost one, on the dock's line.
                let hosts = crate::border::LabelHosts::new(h, edge.owner);
                let r = groups
                    .iter()
                    .filter(|o| !hosts.admits(o.id) && o.bounds.contains_rect(r))
                    .map(|o| o.bounds)
                    .fold(r, Rect::union);
                // The label beside the item on `side`, `extra` further out than
                // the item's reach and `shift` along the side from its port's
                // line.
                let at = |extra: f64, shift: f64| match side {
                    Side::Right => Rect::new(r.right() + reach + extra, line_y - size.height / 2.0 + shift, size.width, size.height),
                    Side::Left => Rect::new(
                        r.x - reach - extra - size.width,
                        line_y - size.height / 2.0 + shift,
                        size.width,
                        size.height,
                    ),
                    Side::Bottom => Rect::new(line_x - size.width / 2.0 + shift, r.bottom() + reach + extra, size.width, size.height),
                    Side::Top => Rect::new(
                        line_x - size.width / 2.0 + shift,
                        r.y - reach - extra - size.height,
                        size.width,
                        size.height,
                    ),
                };
                let away = match side {
                    Side::Right => Direction::Right,
                    Side::Left => Direction::Left,
                    Side::Bottom => Direction::Down,
                    Side::Top => Direction::Up,
                };
                // The labels placed so far that `rect` comes too close to.
                let blockers = |rect: Rect| {
                    (labels.iter().map(|l: &LabelReservation| l.envelope))
                        .chain(hosted.iter().copied())
                        .filter(move |e| e.inflate(clearance * 2.0).overlaps(rect))
                };
                // An open owner's box grows over the label (`enclose_open`),
                // past its title band, and each open box around it over the
                // grown one: no grown box may take in another label, an item
                // or another box that lay outside it.
                let owner = h[edge.owner].group.filter(|_| h[edge.owner].open);
                let engulfs = |rect: Rect| {
                    let Some(owner) = owner else {
                        return false;
                    };
                    let mut inner: Option<Rect> = None;
                    for id in groups_around(h).up_from(owner) {
                        let Some(open) = groups.iter().find(|o| o.id == id) else {
                            break;
                        };
                        let room = inner.map_or_else(
                            || title_room(groups, owner, rect, rect.inflate(clearance * 2.0), direction, h, clearance),
                            |r| outset(r, around(h, graph, id, direction.horizontal())),
                        );
                        let old = open.bounds;
                        let grown = old.union(room);
                        if grown.approx_eq(old) {
                            break;
                        }
                        let taken = |e: Rect| !old.overlaps(e) && grown.overlaps(e);
                        let labels = (labels.iter().map(|l| l.envelope)).chain(hosted.iter().copied());
                        if labels.into_iter().any(taken)
                            || children.iter().any(|c| taken(c.bounds))
                            || groups.iter().any(|o| o.id != id && taken(o.bounds))
                        {
                            return true;
                        }
                        inner = Some(grown);
                    }
                    false
                };
                // Clear of the scope's items and of the boxes the label may
                // not enter.
                let free = |rect: Rect| {
                    !children.iter().zip(stubbed(children)).any(|(c, stubbed)| match c.item {
                        Endpoint::Node(_) if c.item != item => stubbed.overlaps(rect),
                        Endpoint::Node(_) => c.bounds.overlaps(rect.inflate(clearance * 2.0)),
                        // A closed child is a box like the open ones.
                        Endpoint::Group(g) => hosts.excludes(g, c.bounds, rect, clearance),
                    }) && !groups.iter().any(|o| hosts.excludes(o.id, o.bounds, rect, clearance))
                        && !engulfs(rect)
                };
                // A label in the way pushes this one out along `side` past
                // its far edge, a few times at most, when its loop is the
                // only labeled one on that side; an item or a box in the way,
                // or another labeled loop on the side, leaves the label to
                // the scope's shelf (labels of other loops on the side would
                // nest those loops around this one).
                let alone = (l.reservations.loops.loops_on(item, side)).all(|e| e == edge.edge || graph.edge(e).label.is_none());
                // Centred on its port's line, or else flush with either end
                // of the item along the side where that is clear: a label
                // reaching past the item's end into a neighbouring box
                // would leave its loop to the shelf, far from its node.
                let shift = {
                    let (start, end, centre, length) = if matches!(side, Side::Top | Side::Bottom) {
                        (r.x, r.right(), line_x, size.width)
                    } else {
                        (r.y, r.bottom(), line_y, size.height)
                    };
                    let origin = centre - length / 2.0;
                    // A loop's route touches its label at the label's middle:
                    // that stays between the loop's two ports, or the route
                    // would turn back across its own first leg.
                    let other = arrival.map(|(x, y)| if matches!(side, Side::Top | Side::Bottom) { x } else { y });
                    let between = |shift: f64| {
                        other.is_none_or(|other| {
                            let middle = centre + shift;
                            middle >= centre.min(other) - EPSILON && middle <= centre.max(other) + EPSILON
                        })
                    };
                    // Flush with either end, or else as far as the other port.
                    [Some(0.0), Some(start - origin), Some(end - length - origin), other.map(|o| o - centre)]
                        .into_iter()
                        .flatten()
                        .find(|&shift| between(shift) && free(at(0.0, shift)))
                        .unwrap_or(0.0)
                };
                let mut extra = 0.0;
                let mut rect = at(extra, shift);
                let mut clear = false;
                for _ in 0..4 {
                    if !free(rect) {
                        break;
                    }
                    let beyond = |e: Rect| match side {
                        Side::Right => e.right() - (r.right() + reach),
                        Side::Left => (r.x - reach) - e.x,
                        Side::Bottom => e.bottom() - (r.bottom() + reach),
                        Side::Top => (r.y - reach) - e.y,
                    };
                    let Some(far) = blockers(rect).map(beyond).reduce(f64::max) else {
                        clear = true;
                        break;
                    };
                    if !alone {
                        break;
                    }
                    // Four clearances past it: the inner route turns at its
                    // carrier's end, the outer one arrives at its own, a
                    // clearance beyond each envelope and two apart.
                    extra = far.max(extra) + clearance * 4.0;
                    rect = at(extra, shift);
                }
                // A loop arriving beneath its label returns around the
                // label's end on the arrival's side: room for its line there.
                let c2 = clearance * 2.0;
                let mut room = rect;
                if let Some((x, y)) = arrival {
                    let (line, lo, hi) = if matches!(side, Side::Top | Side::Bottom) {
                        (x, rect.x, rect.right())
                    } else {
                        (y, rect.y, rect.bottom())
                    };
                    let after = line >= (lo + hi) / 2.0;
                    if line > lo - clearance && line < hi + clearance {
                        match (matches!(side, Side::Top | Side::Bottom), after) {
                            (true, true) => room.width += c2,
                            (true, false) => (room.x, room.width) = (room.x - c2, room.width + c2),
                            (false, true) => room.height += c2,
                            (false, false) => (room.y, room.height) = (room.y - c2, room.height + c2),
                        }
                    }
                }
                // The carrier leaves the child at a departure, enters it at an arrival.
                clear.then_some((rect, if source { away } else { away.opposite() }, room))
            });
            let rect = match beside.flatten() {
                Some((rect, carrier, room)) => {
                    host_direction = carrier;
                    // A label beside a member stays inside its open owner
                    // box (and so inside the boxes around that).
                    let scope = &h[edge.owner];
                    if scope.open
                        && let Some(owner) = scope.group
                    {
                        let room = title_room(groups, owner, rect, room, direction, h, clearance);
                        enclose_open(h, graph, groups, endpoints, owner, room, direction);
                        if direction.horizontal() {
                            clear_lane_title(h, graph, groups, endpoints, owner, rect, cx);
                        }
                        for open in groups.iter() {
                            *height = height.max(open.bounds.bottom());
                            *width = width.max(open.bounds.right());
                        }
                    }
                    rect
                }
                None => gap_host.unwrap_or_else(|| {
                    // A loop in a lane never leaves it: its shelf is past the
                    // lane's end along the flow, and the lanes grow over it.
                    if let Some(lane) = h[edge.owner].group.filter(|&g| h[edge.owner].open && h.lane(g).is_some())
                        && let Some(b) = groups.iter().find(|o| o.id == lane).map(|o| o.bounds)
                    {
                        let pad = graph.group(lane).padding;
                        // Room around the label for its loop to come back.
                        let c2 = clearance * 2.0;
                        let rect = if direction.horizontal() {
                            Rect::new(b.right() + c2, b.y + pad.top + c2, size.width, size.height)
                        } else {
                            Rect::new(b.x + pad.left + c2, b.bottom() + c2, size.width, size.height)
                        };
                        enclose_open(h, graph, groups, endpoints, lane, outset(rect.inflate(c2), pad), direction);
                        for open in groups.iter() {
                            *height = height.max(open.bounds.bottom());
                            *width = width.max(open.bounds.right());
                        }
                        return rect;
                    }
                    let y = *label_y.get_or_insert_with(|| {
                        // Past the stubs on the items' bottom sides too (a
                        // requested or spilled end, a loop): a connector
                        // docking there would cross the shelf's labels.
                        let stubs = (l.reservations.ends.iter())
                            .filter(|&&(_, _, _, side, _)| side == Side::Bottom)
                            .filter_map(|&(index, ..)| {
                                let Terminal::Item(item) = terms[index] else {
                                    return None;
                                };
                                let r = children.iter().find(|c| c.item == item)?.bounds;
                                Some(r.bottom() + spacing::get(l.reservations.terminals[index], Side::Bottom) + clearance * 3.0)
                            });
                        (hosted.iter().map(|r| r.bottom())).chain(stubs).fold(height.max(origin.y), f64::max) + rank_gap
                    });
                    let rect = Rect::new(label_x, y, size.width, size.height);
                    label_x = rect.right() + gap;
                    rect
                }),
            };
            labels.push(LabelReservation::new(edge.edge, id, rect, clearance).directed(host_direction, clearance));
            *height = height.max(rect.bottom());
            *width = width.max(rect.right());
        }
    }
}

/// A horizontal flow's lane title stands in a strip at the lane's left: a
/// label beside a member of the lane (or of a group inside it) that reaches
/// the title's band moves the lane's start along the flow (all lanes keep
/// one extent along it), never its borders across, which neighbours share.
fn clear_lane_title(
    h: &Hierarchy,
    graph: &MeasuredGraph,
    groups: &mut [OpenGroup],
    endpoints: &mut [PortalEnd],
    owner: GroupId,
    rect: Rect,
    cx: &Scope<'_>,
) {
    let (clearance, direction) = (cx.clearance, cx.direction);
    let around = groups_around(h);
    let Some(lane) = around.up_from(owner).find(|&g| h.lane(g).is_some()) else {
        return;
    };
    let Some(open) = groups.iter().find(|o| o.id == lane) else {
        return;
    };
    let Some(title) = open.title else { return };
    if !crate::model::title_band(open.bounds, title, clearance).overlaps(rect) {
        return;
    }
    // The band ends a clearance past the title, the label a clearance after.
    let start = rect.x - (title.right() - open.bounds.x) - clearance * 2.0;
    let b = open.bounds;
    let reach = Rect::new(start, b.y, (b.x - start).max(0.0), b.height);
    enclose_open(h, graph, groups, endpoints, lane, reach, direction);
}

/// The groups as a tree: each group's parent is the group of its scope's
/// parent scope.
fn groups_around(h: &Hierarchy) -> crate::ancestry::Tree<GroupId, impl Fn(GroupId) -> Option<GroupId> + '_> {
    crate::ancestry::Tree::new(|g: GroupId| h[h.scope(Some(g))].parent.and_then(|p| h[p].group))
}

/// Grows open box `group` over `rect`, and each open box around it over the
/// grown box plus its padding. Endpoints docked on a border that moved stay
/// on it; a title stays at the top, centred, or (floated beside an entry)
/// where it stands across the flow.
fn enclose_open(
    h: &Hierarchy,
    graph: &MeasuredGraph,
    groups: &mut [OpenGroup],
    endpoints: &mut [PortalEnd],
    group: GroupId,
    rect: Rect,
    direction: Direction,
) {
    let horizontal = direction.horizontal();
    // Each box around grows over the box inside it plus its padding (and
    // its title on top).
    let mut inner: Option<Rect> = None;
    for id in groups_around(h).up_from(group) {
        let rect = inner.map_or(rect, |r| outset(r, around(h, graph, id, horizontal)));
        let Some(open) = groups.iter_mut().find(|o| o.id == id) else {
            break;
        };
        let old = open.bounds;
        let grown = old.union(rect);
        if grown.approx_eq(old) {
            break;
        }
        open.bounds = grown;
        let measured = graph.group(id);
        if let Some(was) = open.title {
            let left = horizontal && h.lane(id).is_some();
            let floated = !horizontal && (was.center().x - old.center().x).abs() > EPSILON;
            open.title = crate::clusters::title_rect(grown, measured, left).map(|mut t| {
                if floated {
                    t.x = was.x;
                }
                t
            });
        }
        for PortalEnd { portal, side, point } in endpoints.iter_mut() {
            if h.portals[portal.0 as usize].group != id {
                continue;
            }
            match side {
                Side::Top if (point.y - old.y).abs() < EPSILON => point.y = grown.y,
                Side::Bottom if (point.y - old.bottom()).abs() < EPSILON => point.y = grown.bottom(),
                Side::Left if (point.x - old.x).abs() < EPSILON => point.x = grown.x,
                Side::Right if (point.x - old.right()).abs() < EPSILON => point.x = grown.right(),
                _ => {}
            }
        }
        inner = Some(grown);
    }
    // Lanes keep one extent along the flow: the others grow with a lane.
    let along = |r: Rect| {
        if horizontal { (r.x, r.right()) } else { (r.y, r.bottom()) }
    };
    let lanes = || groups.iter().filter(|o| h.lane(o.id).is_some());
    let Some((lo, hi)) = lanes().map(|o| along(o.bounds)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) else {
        return;
    };
    for open in groups.iter_mut().filter(|o| h.lane(o.id).is_some()) {
        let b = open.bounds;
        let grown = if horizontal {
            Rect::new(lo, b.y, hi - lo, b.height)
        } else {
            Rect::new(b.x, lo, b.width, hi - lo)
        };
        if grown.approx_eq(b) {
            continue;
        }
        open.bounds = grown;
        if open.title.is_some() {
            open.title = crate::clusters::title_rect(grown, graph.group(open.id), horizontal);
        }
    }
}

/// What open box `id` keeps around a box inside it: its padding, and on
/// top its title (`enclose_open` keeps the title at the top).
fn around(h: &Hierarchy, graph: &MeasuredGraph, id: GroupId, horizontal: bool) -> Insets {
    let measured = graph.group(id);
    let mut pad = measured.padding;
    if let Some(t) = measured.title.filter(|_| !(horizontal && h.lane(id).is_some())) {
        pad.top += t.height;
    }
    pad
}

/// `room` for label `rect` beside a member of open box `owner`, grown so
/// that the box's title band (at the top) stays clear of the label: the box
/// grows up past it. A horizontal flow's lane title is a strip at the
/// lane's left.
fn title_room(groups: &[OpenGroup], owner: GroupId, rect: Rect, mut room: Rect, direction: Direction, h: &Hierarchy, clearance: f64) -> Rect {
    let left_title = direction.horizontal() && h.lane(owner).is_some();
    if !left_title
        && let Some(open) = groups.iter().find(|o| o.id == owner)
        && let Some(title) = open.title
        && crate::model::title_band(open.bounds, title, clearance).overlaps(rect)
    {
        let top = rect.y - (title.bottom() - open.bounds.y) - clearance * 2.0;
        room.height += (room.y - top).max(0.0);
        room.y = room.y.min(top);
    }
    room
}

fn outset(r: Rect, by: Insets) -> Rect {
    Rect::new(r.x - by.left, r.y - by.top, r.width + by.left + by.right, r.height + by.top + by.bottom)
}

/// The last piece between a corridor and its evenly spaced portal can bend
/// even when the layer model predicted a straight connector. Once the
/// group's side and title have their sizes, reserve the missing track room.
fn spread_room(
    content: &Content,
    side: Side,
    count: usize,
    frame: Rect,
    title: Option<Rect>,
    marker: f64,
    clearance: f64,
) -> Result<f64, LayoutError> {
    if count < 2 {
        return Ok(0.0);
    }
    let available = content
        .children
        .iter()
        .map(|child| match side {
            Side::Top => child.bounds.y,
            Side::Left => child.bounds.x,
            Side::Right => frame.width - child.bounds.right(),
            Side::Bottom => frame.height - child.bounds.bottom(),
        })
        .fold(f64::INFINITY, f64::min);
    // Two stub clearances at either end. Count is an upper bound on the
    // required tracks, so a roomy border needs no second track assignment.
    let required = |tracks: usize| 4.0 * clearance + (tracks + 1) as f64 * clearance * crate::channel::TRACK_SPACING;
    if available + EPSILON >= required(count) {
        return Ok(0.0);
    }
    let cross = |p: Point| {
        if matches!(side, Side::Top | Side::Bottom) { p.x } else { p.y }
    };
    let mut ports: Vec<_> = content.ports.values().filter(|&&(_, s)| s == side).map(|&(p, _)| cross(p)).collect();
    // Only a complete side of transit ports has a known inner ordering.
    if ports.len() != count {
        return Ok(0.0);
    }
    ports.sort_unstable_by(f64::total_cmp);
    let (usable, axis) = PortAxis::group_side(side, frame, title, clearance, marker);
    let pairs: Vec<_> = ports
        .into_iter()
        .enumerate()
        .map(|(i, inside)| {
            let slot = axis.to_real(crate::docks::port_fraction(i, count));
            (inside, cross(side.point(usable, slot)))
        })
        .filter(|&(a, b)| (a - b).abs() > EPSILON)
        .collect();
    if pairs.is_empty() {
        return Ok(0.0);
    }
    let bends = pairs.len() as u64;
    crate::meter::charge(bends.saturating_mul(bends), crate::meter::Stage::Placement)?;
    let tracks = crate::channel::demand(&pairs, clearance);
    Ok(if tracks > 0 { (required(tracks) - available).max(0.0) } else { 0.0 })
}

/// The usable length a closed group's side needs for `count` portals
/// `pitch` (two clearances and the side's widest marker) apart where
/// docking does not keep them at their places: it spreads them over the
/// side's central 70 %
/// (`docks::port_fraction`) or aligns them within it
/// (`attach::assign_portals`, `alignment::ports`), so each of the
/// `count - 1` gaps takes `pitch / 0.7`, and the outer portals, 15 % in
/// from the corners, keep half a pitch to them: their markers stay on the
/// side, off a label beside the group (fuzz seed 13934). A lone portal
/// docks in the middle, half a pitch from either corner.
fn port_room(count: usize, pitch: f64) -> f64 {
    match count {
        0 => 0.0,
        1 => pitch,
        _ => ((count - 1) as f64 / 0.7).max(0.5 / 0.15) * pitch,
    }
}

/// Phase 6c: the scope's size (content, padding, portal capacity and title)
/// with the content moved in and centered: its geometry, and its border
/// ports' places on its border (moved with the content).
pub(super) fn finish(cx: &Scope<'_>, mut content: Content) -> Result<(ScopeGeometry, BTreeMap<PortalId, Point>), LayoutError> {
    let Scope {
        h,
        scope,
        graph,
        clearance,
        repairs,
        ..
    } = *cx;
    let (pad, title, lanes, origin) = (content.pad, content.title, content.lanes, content.origin);
    // Reserve each physical side independently; a busy vertical interface
    // does not also force an equally wide container. `placed` counts the
    // portals that are border ports on the side (`content.ports`).
    let mut counts = BTreeMap::<Side, usize>::new();
    let mut placed = BTreeMap::<Side, usize>::new();
    let mut boundary_markers = BTreeMap::<Side, f64>::new();
    if let Some(group) = scope.group {
        // An invisible edge docks nowhere (`spacing::plan` skips it too).
        let visible = |p: &&Portal| graph.semantic_edge(p.edge).is_some_and(|e| e.visible);
        for portal in h.portals.iter().filter(|p| p.group == group).filter(visible) {
            // Beside the group, it counts on both sides it may dock on.
            let face = spacing::portal_face(h, repairs, cx.faces, portal);
            let m = graph.edge(portal.edge);
            for side in face.sides() {
                *counts.entry(side).or_default() += 1;
                if content.ports.get(&portal.id).is_some_and(|&(_, s)| s == side) {
                    *placed.entry(side).or_default() += 1;
                }
                let entry = boundary_markers.entry(side).or_default();
                *entry = entry.max(m.source_marker.width.max(m.target_marker.width));
            }
        }
    }
    // A side of border ports only needs no room beyond the content, which
    // spans their places: aligned docking keeps them there
    // (`attach::keep_border_places`). Any other side reserves an even
    // spread of all its portals (unaligned docking spreads border ports too).
    let capacity = |side: Side| {
        counts.get(&side).map_or(0.0, |&count| {
            if cx.align_attachments && placed.get(&side) == Some(&count) {
                0.0
            } else {
                port_room(count, clearance * 2.0 + boundary_markers.get(&side).copied().unwrap_or(0.0))
            }
        })
    };
    // Top portals sit beside the centered title, never inside its band.
    let top_portals = counts.get(&Side::Top).map_or(0.0, |_| {
        title.map_or(capacity(Side::Top), |s| {
            s.width + 2.0 * title_margin(clearance, boundary_markers.get(&Side::Top).copied()) + capacity(Side::Top)
        })
    });
    // Content that starts before the origin (a label beside a node at the
    // scope's start, wider than the node) moves in, and the scope grows.
    let start = content
        .children
        .iter()
        .map(|c| c.bounds)
        .chain(content.groups.iter().map(|g| g.bounds))
        .chain(content.labels.iter().map(|l| l.envelope))
        .chain(content.ports.values().map(|&(p, _)| Rect::new(p.x, p.y, 0.0, 0.0)))
        .fold((f64::INFINITY, f64::INFINITY), |(x, y), r| (x.min(r.x), y.min(r.y)));
    let fit = Point::new((origin.x - start.0).max(0.0), (origin.y - start.1).max(0.0));
    if fit.x > EPSILON || fit.y > EPSILON {
        content.translate(fit);
        content.width += fit.x;
        content.height += fit.y;
    }
    let natural = content.width + pad.right + lanes.right;
    let width = natural
        .max(capacity(Side::Bottom))
        .max(top_portals)
        .max(title.map_or(0.0, |s| s.width + pad.left + pad.right + (lanes.left + lanes.right)))
        .max(lanes.left + lanes.right);
    let natural_height = (content.height + pad.bottom + lanes.bottom).max(origin.y + pad.bottom + lanes.bottom);
    let mut height =
        natural_height.max(capacity(Side::Left).max(capacity(Side::Right)) + pad.top + title.map_or(0.0, |s| s.height) + 2.0 * clearance);
    // A title or interface larger than the content centers the content in
    // the remaining space: under the centered title, between side portals.
    let shift = Point::new(((width - natural) / 2.0).max(0.0), ((height - natural_height) / 2.0).max(0.0));
    if shift.x > EPSILON || shift.y > EPSILON {
        content.translate(shift);
    }
    // A title floats beside the border ports on its side, as an open
    // group's beside its entries (`position::floated_title`): their
    // corridors run straight from the portals, which keep beside it. Where
    // no place clears them, the box widens on the cheaper side until the
    // title fits beside them.
    let mut width = width;
    let top_ports: Vec<f64> = (content.ports.values())
        .filter(|&&(_, side)| side == Side::Top)
        .map(|&(p, _)| p.x)
        .collect();
    let mut title = match title {
        Some(s) if !top_ports.is_empty() => {
            let margin = title_margin(clearance, boundary_markers.get(&Side::Top).copied());
            let half = s.width / 2.0 + margin;
            let floated = |width: f64| {
                let inner = (pad.left, width - pad.right);
                super::position::floated_title(width / 2.0, inner, s.width, margin, &top_ports)
            };
            let centre = floated(width).unwrap_or_else(|| {
                let (low, high) = top_ports
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &x| (l.min(x), h.max(x)));
                let right = (high + half + s.width / 2.0 + pad.right - width).max(0.0);
                let left = (pad.left + s.width / 2.0 + half - low).max(0.0);
                if right <= left {
                    width += right;
                    high + half
                } else {
                    content.translate(Point::new(left, 0.0));
                    width += left;
                    pad.left + s.width / 2.0
                }
            });
            Some(Rect::new(centre - s.width / 2.0, pad.top, s.width, s.height))
        }
        _ => title.map(|s| Rect::new((width - s.width) / 2.0, pad.top, s.width, s.height)),
    };
    if !cx.align_attachments && !content.ports.is_empty() {
        let frame = Rect::new(0.0, 0.0, width, height);
        let mut extra = Insets::default();
        for side in [cx.direction.incoming(), cx.direction.outgoing()] {
            let room = spread_room(
                &content,
                side,
                counts.get(&side).copied().unwrap_or(0),
                frame,
                title,
                boundary_markers.get(&side).copied().unwrap_or(0.0),
                clearance,
            )?;
            spacing::set_max(&mut extra, side, room);
        }
        width += extra.left + extra.right;
        height += extra.top + extra.bottom;
        if extra.left > 0.0 || extra.top > 0.0 {
            content.translate(Point::new(extra.left, extra.top));
        }
        if let Some(t) = &mut title {
            // A floated title keeps its place beside the translated ports.
            t.x += if top_ports.is_empty() {
                (extra.left + extra.right) / 2.0
            } else {
                extra.left
            };
        }
    }
    if !width.is_finite() || !height.is_finite() {
        return Err(LayoutError::ConstraintConflict(Diagnostic::new(
            "coordinate-overflow",
            "Measured dimensions overflow layout coordinates",
        )));
    }
    Ok((
        ScopeGeometry {
            size: Size::new(width, height),
            children: content.children,
            labels: content.labels,
            title,
            corridors: content.corridors,
            groups: content.groups,
            endpoints: content.endpoints,
            box_links: BTreeSet::new(),
            port_order: PortOrder::new(),
            portal_sides: BTreeMap::new(),
            outer_order: OuterOrder::new(),
            ports: BTreeMap::new(),
            border_ports: BTreeMap::new(),
            order_crossings: 0,
            swept_root: None,
            record: Default::default(),
        },
        content.ports.into_iter().map(|(id, (p, _))| (id, p)).collect(),
    ))
}

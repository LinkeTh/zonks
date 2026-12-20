//! A label owns a measured straight carrier on one of its connector's
//! orthogonal legs. A crowded scope can grow a separate row for a carrier.
use super::*;

/// The distance, in clearances, label carriers keep off the stub tips on a
/// connector's first and last legs where the end shares its side, and off
/// every one in a repair round (`Repairs::carrier_room`).
pub(super) const STUB_ROOM: f64 = 2.0;

fn horizontal(side: Side) -> bool {
    matches!(side, Side::Left | Side::Right)
}

/// The physical face and the distance from the outline to this segment's
/// stub. A transit border never carries a marker.
fn stub(grid: &Grid<'_>, seg: &ScopeSegment, source: bool) -> (Side, f64) {
    let m = grid.req.graph.edge(seg.edge);
    let marker = if source { m.source_marker.length } else { m.target_marker.length };
    let (side, marker) = match seg.terminal(source) {
        Terminal::Boundary(p) => (
            grid.faces[&p],
            if grid.h.portals[p.0 as usize].kind == PortalKind::Transit {
                0.0
            } else {
                marker
            },
        ),
        Terminal::Item(_) => {
            let edge = grid.req.graph.semantic_edge(seg.edge).expect("validated edge");
            let d = grid.h[seg.scope].direction;
            (
                edge.requested_side(source)
                    .unwrap_or_else(|| if source { d.outgoing() } else { d.incoming() }),
                marker,
            )
        }
    };
    (side, 2.0 * grid.req.options.edge_clearance + marker)
}

fn end(grid: &Grid<'_>, tracks: &tracks::Tracks, seg: &ScopeSegment, source: bool) -> (Point, Side) {
    let terminal = seg.terminal(source);
    let (side, reach) = stub(grid, seg, source);
    let point = match terminal {
        Terminal::Boundary(p) => grid.portal_point(tracks, p),
        Terminal::Item(e) => {
            let f = tracks.item(e);
            match e {
                Endpoint::Node(n) => {
                    let m = grid.req.graph.node(n);
                    let outline = f.inset(m.margins);
                    on_border(outline, side, m.shape.dock_center(outline))
                }
                Endpoint::Group(_) => side.point(f, 0.5),
            }
        }
    };
    let outward = grid.h.project(seg.scope, terminal).is_some();
    let normal = if outward { side.normal() } else { side.opposite().normal() };
    (point.translated(Point::new(reach * normal.x, reach * normal.y)), side)
}

struct Leg {
    a: Point,
    b: Point,
}
impl Leg {
    fn candidate(&self, fraction: f64, size: Size, clear: f64) -> Option<(Rect, Direction)> {
        let dx = self.b.x - self.a.x;
        let dy = self.b.y - self.a.y;
        let (length, span, dir) = if dx.abs() > dy.abs() {
            (dx.abs(), size.width, if dx > 0.0 { Direction::Right } else { Direction::Left })
        } else {
            (dy.abs(), size.height, if dy > 0.0 { Direction::Down } else { Direction::Up })
        };
        let margin = span / 2.0 + clear;
        // `tracks::build` reserves a straight leg exactly this long; the
        // track sums may round it a hair short.
        if length < 2.0 * margin - EPSILON {
            return None;
        }
        let f = (margin + (length - 2.0 * margin) * fraction) / length;
        Some((Rect::from_center(Point::new(self.a.x + dx * f, self.a.y + dy * f), size), dir))
    }
}

fn legs((a, s): (Point, Side), (b, t): (Point, Side)) -> [Leg; 3] {
    let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let (c, d) = match (horizontal(s), horizontal(t)) {
        (true, false) => {
            let c = Point::new(b.x, a.y);
            (c, c)
        }
        (false, true) => {
            let c = Point::new(a.x, b.y);
            (c, c)
        }
        (true, true) if (a.y - b.y).abs() <= EPSILON => (b, b),
        (false, false) if (a.x - b.x).abs() <= EPSILON => (b, b),
        (true, true) => (Point::new(mid.x, a.y), Point::new(mid.x, b.y)),
        (false, false) => (Point::new(a.x, mid.y), Point::new(b.x, mid.y)),
    };
    [Leg { a, b: c }, Leg { a: c, b: d }, Leg { a: d, b }]
}

/// Visible ends per side of each child (or of the scope's own border:
/// `None`).
fn side_ends(grid: &Grid<'_>, id: ScopeId) -> BTreeMap<(Option<Endpoint>, Side), usize> {
    let mut ends = BTreeMap::new();
    for s in &grid.h[id].segments {
        if !grid.req.graph.semantic_edge(s.edge).expect("validated edge").visible {
            continue;
        }
        for source in [true, false] {
            let key = (grid.h.project(id, s.terminal(source)), stub(grid, s, source).0);
            *ends.entry(key).or_default() += 1;
        }
    }
    ends
}

/// Whether `place` keeps `STUB_ROOM` between this end's stub tip and the
/// label carrier: the end shares its side with another, or a repair round
/// asks for the room everywhere.
fn crowded(grid: &Grid<'_>, id: ScopeId, ends: &BTreeMap<(Option<Endpoint>, Side), usize>, seg: &ScopeSegment, source: bool) -> bool {
    let key = (grid.h.project(id, seg.terminal(source)), stub(grid, seg, source).0);
    grid.repairs.carrier_room || ends.get(&key).is_some_and(|&n| n > 1)
}

/// The room `place` keeps off the crowded ends of each labelled segment of
/// scope `id`, in segment order. `tracks::build` reserves it on top of the
/// label's gap: without it, two labelled connectors that share their sides
/// find no straight carrier and fall back to a shelf row (jdi #355).
pub(super) fn carrier_rooms(grid: &Grid<'_>, id: ScopeId) -> Vec<f64> {
    let Some(segments) = grid.labelled.get(&id) else {
        return Vec::new();
    };
    let ends = side_ends(grid, id);
    let room = STUB_ROOM * grid.req.options.edge_clearance;
    segments
        .iter()
        .map(|seg| [true, false].into_iter().filter(|&source| crowded(grid, id, &ends, seg, source)).count() as f64 * room)
        .collect()
}

pub(super) fn place(
    grid: &Grid<'_>,
    tracks: &tracks::Tracks,
    id: ScopeId,
    frame: Rect,
    title: Option<Rect>,
    shelves: &mut BTreeSet<ScopeId>,
) -> Result<Vec<LabelReservation>, LayoutError> {
    let Some(segments) = grid.labelled.get(&id) else {
        return Ok(Vec::new());
    };
    let clear = grid.req.options.edge_clearance;
    let children = &grid.h[id].children;
    // Dock assignment may move an endpoint along its entire side (peers,
    // group titles and outside partners). Keep all such stub strips clear.
    let mut stubs = BTreeMap::new();
    let mut border = Insets::default();
    let ends = side_ends(grid, id);
    for s in &grid.h[id].segments {
        let edge = grid.req.graph.semantic_edge(s.edge).expect("validated edge");
        if !edge.visible {
            continue;
        }
        for source in [true, false] {
            let terminal = s.terminal(source);
            let (side, reach) = stub(grid, s, source);
            let strip = if let Some(e) = grid.h.project(id, terminal) {
                stubs.entry(e).or_insert(Insets::uniform(clear))
            } else {
                &mut border
            };
            spacing::set_max(strip, side, reach);
        }
    }
    let usable = frame.inset(border);
    let obstacles: Vec<_> = children
        .iter()
        .map(|&e| {
            let f = tracks.item(e);
            let i = stubs.get(&e).copied().unwrap_or(Insets::uniform(clear));
            Rect::new(f.x - i.left, f.y - i.top, f.width + i.left + i.right, f.height + i.top + i.bottom)
        })
        .collect();
    let mut labels: Vec<LabelReservation> = Vec::with_capacity(segments.len());
    let mut shelf_y = tracks.shelves.get(&id).map(|height| frame.bottom() - height);
    // A loop's label sits beside its item on the loop's side, as layered
    // scopes place it, where the tracks reserved its room (`spacing::plan`
    // for derived cells, `authored::boxes` for authored ones).
    let terms: Vec<_> = children.iter().copied().map(Terminal::Item).collect();
    let ranks: Vec<_> = children.iter().map(|e| grid.cells[e].0).collect();
    let space = segments
        .iter()
        .any(|s| grid.h.project(id, s.source).is_some_and(|a| Some(a) == grid.h.project(id, s.target)))
        .then(|| {
            spacing::plan(
                grid.req.graph,
                grid.h,
                id,
                &terms,
                &ranks,
                &BTreeMap::new(),
                clear,
                grid.repairs,
                grid.faces,
            )
        });
    for &seg in segments {
        let size = grid.req.graph.edge(seg.edge).label.expect("measured label");
        let mut approaches = legs(end(grid, tracks, seg, true), end(grid, tracks, seg, false));
        // The ends dock anywhere along their sides (peers, parallel
        // connectors), not where `end` predicts them: a carrier that starts
        // level with a stub tip leaves its route no room to turn in. An end
        // alone on its side docks where predicted (in a repair round, every end
        // keeps the room).
        let crowded = |source: bool| crowded(grid, id, &ends, seg, source);
        let room = STUB_ROOM * clear;
        let toward = |p: Point, q: Point| {
            let d = p.distance(q);
            if d <= room {
                q
            } else {
                Point::new(p.x + (q.x - p.x) * room / d, p.y + (q.y - p.y) * room / d)
            }
        };
        // Level or aligned ends leave degenerate legs (`legs`): the room
        // goes to the first and last legs with a length.
        let proper = |l: &Leg| l.a != l.b;
        if crowded(true)
            && let Some(first) = approaches.iter().position(proper)
        {
            approaches[first].a = toward(approaches[first].a, approaches[first].b);
        }
        if crowded(false)
            && let Some(last) = approaches.iter().rposition(proper)
        {
            approaches[last].b = toward(approaches[last].b, approaches[last].a);
        }
        // Each candidate tests at most every child, title and earlier label:
        // rectangle tests, charged at placement's rate for checks.
        let checks = (children.len() + labels.len() + 1) as u64;
        crate::meter::charge(checks.div_ceil(crate::meter::CHECKS_PER_UNIT), crate::meter::Stage::Placement)?;
        let mut found = None;
        if let Some(space) = &space
            && let Some(item) = grid.h.project(id, seg.source).filter(|&a| Some(a) == grid.h.project(id, seg.target))
            && let Some(side) = space.loops.side(seg.edge).or_else(|| {
                (grid.req.options.placement == Placement::Cells && !grid.req.graph.semantic_edge(seg.edge)?.visible)
                    .then_some(Side::Right)
            })
            && let Some(index) = children.iter().position(|&c| c == item)
            // Another end on the side would have to turn past the label.
            && grid.h[id].segments.iter().all(|s| {
                s.edge == seg.edge
                    || [true, false]
                        .into_iter()
                        .all(|source| grid.h.project(id, s.terminal(source)) != Some(item) || space.loops.end(s.edge, source) != Some(side))
            })
        {
            let r = tracks.item(item);
            let reach = spacing::get(space.arrowheads[index], side) + 3.0 * clear;
            let c = r.center();
            let (rect, d) = match side {
                Side::Right => (
                    Rect::new(r.right() + reach, c.y - size.height / 2.0, size.width, size.height),
                    Direction::Right,
                ),
                Side::Left => (
                    Rect::new(r.x - reach - size.width, c.y - size.height / 2.0, size.width, size.height),
                    Direction::Left,
                ),
                Side::Bottom => (
                    Rect::new(c.x - size.width / 2.0, r.bottom() + reach, size.width, size.height),
                    Direction::Down,
                ),
                Side::Top => (
                    Rect::new(c.x - size.width / 2.0, r.y - reach - size.height, size.width, size.height),
                    Direction::Up,
                ),
            };
            let halo = rect.inflate(2.0 * clear);
            // The tests the leg candidates below pass, the loop's own item
            // aside (the label clears its stubs by `reach`).
            let path_clearance = rect.inflate(clear);
            if usable.contains_rect(path_clearance)
                && frame.contains_rect(halo)
                && title.is_none_or(|t| !t.overlaps(halo))
                && (children.iter().zip(&obstacles)).all(|(&e, o)| e == item || !o.overlaps(path_clearance))
                && labels.iter().all(|l| !l.envelope.overlaps(halo))
            {
                found = Some((rect, d));
            }
        }
        for fraction in [0.5, 0.0, 1.0, 0.25, 0.75] {
            if found.is_some() {
                break;
            }
            for leg in &approaches {
                let Some((r, d)) = leg.candidate(fraction, size, clear) else {
                    continue;
                };
                let halo = r.inflate(2.0 * clear);
                let path_clearance = r.inflate(clear);
                if usable.contains_rect(path_clearance)
                    && frame.contains_rect(halo)
                    && title.is_none_or(|t| !t.overlaps(halo))
                    && obstacles.iter().all(|o| !o.overlaps(path_clearance))
                    && labels.iter().all(|l| !l.envelope.overlaps(halo))
                {
                    found = Some((r, d));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        if found.is_none() {
            if let Some(y) = &mut shelf_y {
                let p = Point::new(frame.center().x, *y + 3.0 * clear + size.height / 2.0);
                found = Some((Rect::from_center(p, size), Direction::Right));
                *y += size.height + 6.0 * clear;
            } else {
                shelves.insert(id);
            }
        }
        if let Some((r, d)) = found {
            labels.push(LabelReservation::new(seg.edge, id, r, clear).directed(d, clear));
        }
    }
    Ok(labels)
}

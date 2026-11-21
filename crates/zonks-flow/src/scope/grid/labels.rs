//! A label owns a measured straight carrier on one of its connector's
//! orthogonal legs. A crowded scope can grow a separate row for a carrier.
use super::*;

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
        if length < 2.0 * margin {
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
    for &seg in segments {
        let size = grid.req.graph.edge(seg.edge).label.expect("measured label");
        let approaches = legs(end(grid, tracks, seg, true), end(grid, tracks, seg, false));
        // Each candidate tests at most every child, title and earlier label.
        crate::meter::charge((children.len() + labels.len() + 1) as u64, crate::meter::Stage::Placement)?;
        let mut found = None;
        for fraction in [0.5, 0.0, 1.0, 0.25, 0.75] {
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

//! An extent is measured relative to its outermost logical cells. A parent
//! inherits its children's overhangs and adds its own border and padding.
//! Walking the resulting columns/rows once gives shared physical centres.
use super::*;

#[derive(Clone, Copy)]
struct Band {
    first: i64,
    last: i64,
    before: f64,
    after: f64,
}

impl Band {
    fn cell(cell: i64, half: f64) -> Self {
        Self {
            first: cell,
            last: cell,
            before: half,
            after: half,
        }
    }

    fn union(self, other: Self) -> Self {
        use std::cmp::Ordering::*;
        Self {
            first: self.first.min(other.first),
            last: self.last.max(other.last),
            before: match self.first.cmp(&other.first) {
                Less => self.before,
                Equal => self.before.max(other.before),
                Greater => other.before,
            },
            after: match self.last.cmp(&other.last) {
                Greater => self.after,
                Equal => self.after.max(other.after),
                Less => other.after,
            },
        }
    }

    fn minimum(&mut self, tracks: &BTreeMap<i64, (usize, f64)>, size: f64) {
        let span = tracks[&self.last].1 - tracks[&self.first].1;
        let extra = (size - span - self.before - self.after).max(0.0) / 2.0;
        self.before += extra;
        self.after += extra;
    }
}

#[derive(Clone, Copy)]
struct Footprint {
    x: Band,
    y: Band,
}

impl Footprint {
    fn cell((x, y): (i64, i64), size: Size) -> Self {
        Self {
            x: Band::cell(x, size.width / 2.0),
            y: Band::cell(y, size.height / 2.0),
        }
    }
    fn padded(mut self, p: Insets) -> Self {
        self.x.before += p.left;
        self.x.after += p.right;
        self.y.before += p.top;
        self.y.after += p.bottom;
        self
    }
    fn union(self, o: Self) -> Self {
        Self {
            x: self.x.union(o.x),
            y: self.y.union(o.y),
        }
    }
}

#[derive(Default)]
struct Axis {
    // Max overhang to either side, and extra clearance after the track.
    widths: BTreeMap<i64, (f64, f64, f64)>,
}

impl Axis {
    fn reserve(&mut self, band: Band, gap: f64) {
        let lo = self.widths.entry(band.first).or_default();
        lo.0 = lo.0.max(band.before);
        let hi = self.widths.entry(band.last).or_default();
        hi.1 = hi.1.max(band.after);
        hi.2 = hi.2.max(gap);
    }

    fn label_gap(&mut self, a: i64, b: i64, required: f64, base: f64) {
        if a != b {
            let track = self.widths.entry(a.min(b)).or_default();
            track.2 = track.2.max(required - base);
        }
    }

    fn measure(&self, gap: f64) -> BTreeMap<i64, (usize, f64)> {
        let mut cursor = 0.0;
        self.widths
            .iter()
            .enumerate()
            .map(|(i, (&cell, &(before, after, extra)))| {
                let pos = cursor + before;
                cursor = pos + after + gap + extra;
                (cell, (i, pos))
            })
            .collect()
    }
}

pub(super) struct Tracks {
    pub cols: BTreeMap<i64, (usize, f64)>,
    pub rows: BTreeMap<i64, (usize, f64)>,
    items: BTreeMap<Endpoint, Footprint>,
    scopes: BTreeMap<ScopeId, Footprint>,
    pub shelves: BTreeMap<ScopeId, f64>,
}

impl Tracks {
    pub fn centre(&self, (x, y): (i64, i64)) -> Point {
        Point::new(self.cols[&x].1, self.rows[&y].1)
    }
    fn rect(&self, f: Footprint) -> Rect {
        let x = self.cols[&f.x.first].1 - f.x.before;
        let y = self.rows[&f.y.first].1 - f.y.before;
        Rect::new(x, y, self.cols[&f.x.last].1 + f.x.after - x, self.rows[&f.y.last].1 + f.y.after - y)
    }
    pub fn item(&self, e: Endpoint) -> Rect {
        self.rect(self.items[&e])
    }
    pub fn scope(&self, s: ScopeId) -> Rect {
        self.rect(self.scopes[&s])
    }
}

impl Tracks {
    /// Tracks through placed boxes: each box (an item's, or a scope's
    /// frame) with the centre its track runs through. Centres within
    /// [`EPSILON`] share a track; the cells are the boxes' tracks.
    pub(super) fn exact(
        items: &BTreeMap<Endpoint, (Rect, Point)>,
        scopes: &BTreeMap<ScopeId, (Rect, Point)>,
        shelves: BTreeMap<ScopeId, f64>,
    ) -> (Cells, Self) {
        let boxes = || items.values().chain(scopes.values());
        let axis = |at: &dyn Fn(Point) -> f64| {
            let mut values: Vec<f64> = boxes().map(|(_, c)| at(*c)).collect();
            values.sort_by(f64::total_cmp);
            values.dedup_by(|b, a| *b - *a <= EPSILON);
            values
        };
        let (xs, ys) = (axis(&|p| p.x), axis(&|p| p.y));
        // The last track at or below `v`: its cluster's least value.
        let key = |values: &[f64], v: f64| values.partition_point(|&t| t <= v).saturating_sub(1);
        let footprint = |(r, c): (Rect, Point)| {
            let (kx, ky) = (key(&xs, c.x), key(&ys, c.y));
            let (px, py) = (xs[kx], ys[ky]);
            let band = |k: usize, before: f64, after: f64| Band {
                first: k as i64,
                last: k as i64,
                before,
                after,
            };
            Footprint {
                x: band(kx, px - r.x, r.right() - px),
                y: band(ky, py - r.y, r.bottom() - py),
            }
        };
        let items: BTreeMap<_, _> = items.iter().map(|(&e, &b)| (e, footprint(b))).collect();
        let cells = items.iter().map(|(&e, f)| (e, (f.x.first, f.y.first))).collect();
        let track = |values: &[f64]| values.iter().enumerate().map(|(i, &v)| (i as i64, (i, v))).collect();
        let tracks = Self {
            cols: track(&xs),
            rows: track(&ys),
            items,
            scopes: scopes.iter().map(|(&s, &b)| (s, footprint(b))).collect(),
            shelves,
        };
        (cells, tracks)
    }
}

pub(super) fn build(grid: &Grid<'_>, repairs: &Repairs, shelves: &BTreeSet<ScopeId>) -> Result<Tracks, LayoutError> {
    let graph = grid.req.graph;
    let h = grid.h;
    let clear = grid.req.options.edge_clearance;
    let mut items = BTreeMap::new();
    for node in &graph.nodes {
        let e = Endpoint::Node(node.id);
        let mut f = Footprint::cell(grid.cells[&e], node.size);
        let outline = Rect::new(0.0, 0.0, node.size.width, node.size.height);
        let center = node.shape.dock_center(outline);
        f.y.before = center.y;
        f.y.after = node.size.height - center.y;
        items.insert(e, f.padded(node.margins));
    }
    let (mut cols, mut rows) = (Axis::default(), Axis::default());
    let mut scopes = BTreeMap::new();
    let mut shelf_heights = BTreeMap::new();
    let gap_x = grid.req.options.rank_spacing.max(4.0 * clear);
    let gap_y = grid.req.options.node_spacing.max(4.0 * clear);
    // A frame crossing multiple tracks already includes their intervening
    // gaps and measured nodes. Only add padding for the remaining deficit.
    for &(x, y) in grid.cells.values() {
        cols.reserve(Band::cell(x, 0.0), 0.0);
        rows.reserve(Band::cell(y, 0.0), 0.0);
    }
    for f in items.values() {
        cols.reserve(f.x, 0.0);
        rows.reserve(f.y, 0.0);
    }
    let min_x = cols.measure(gap_x);
    let min_y = rows.measure(gap_y);
    for id in h.postorder() {
        let s = &h[id];
        let group = s.group.map(|g| graph.group(g));
        let terms: Vec<_> = s.children.iter().copied().map(Terminal::Item).collect();
        let ranks: Vec<_> = s.children.iter().map(|e| grid.cells[e].0).collect();
        let space = spacing::plan(graph, h, id, &terms, &ranks, &BTreeMap::new(), clear, repairs, grid.faces);
        let mut content: Option<Footprint> = None;
        for ((&e, &term), &rank) in s.children.iter().zip(&space.terminals).zip(&ranks) {
            let f = items[&e].padded(term);
            let gap = repairs.gap(id, rank);
            cols.reserve(f.x, gap);
            rows.reserve(f.y, gap);
            content = Some(content.map_or(f, |prev| prev.union(f)));
        }
        let cell = s.group.map(|g| grid.cells[&Endpoint::Group(g)]).unwrap_or_default();
        let mut f = content.unwrap_or_else(|| Footprint::cell(cell, Size::new(1.0, 1.0)));
        let border = repairs.boundary(id, space.perimeter);
        let pad = group.map_or(Insets::default(), |m| m.padding);
        // The same strip between content and border meets the measured
        // padding and the routing clearance. Repairs widen that strip.
        let mut insets = pad;
        for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
            spacing::set_max(&mut insets, side, spacing::get(border, side));
        }
        for &p in grid.ports(s.group) {
            if h.portals[p.0 as usize].kind == PortalKind::Transit {
                // Both the inner node and the border have a two-clearance
                // stub on a straight route between them.
                spacing::set_max(&mut insets, grid.faces[&p], 4.0 * clear);
            }
        }
        if s.group.is_some() {
            // A child's portals also turn in its parent's frame. Several
            // exits on one side need separate tracks between the child and
            // its parent's border; growing another side cannot free them.
            for child in &s.children {
                let Endpoint::Group(g) = *child else {
                    continue;
                };
                let mut counts = BTreeMap::<Side, usize>::new();
                for &p in grid.ports(Some(g)) {
                    let side = grid.faces[&p];
                    let count = counts.entry(side).or_default();
                    *count += 1;
                    spacing::set_max(&mut insets, side, (3 + *count) as f64 * clear);
                }
            }
        }
        let title = group.and_then(|m| m.title);
        if title.is_some() {
            // The dock of a top-facing child extends toward this title.
            insets.top = insets.top.max(pad.top + 2.0 * clear);
        }
        f = f.padded(insets);
        if let Some(t) = title {
            f.y.before += t.height + clear;
            f.x.minimum(&min_x, t.width + pad.left + pad.right);
        }
        for (side, (cap, marker)) in s.group.map(|g| port_room(graph, h, grid.faces, g, clear)).unwrap_or_default() {
            match side {
                Side::Bottom => f.x.minimum(&min_x, cap),
                Side::Top => {
                    if let Some(t) = title {
                        // Space beyond the last child centre leaves a title
                        // slot even if a straight portal aligns to every child.
                        f.x.after = f.x.after.max(t.width + pad.right + title_margin(clear, Some(marker)));
                    }
                    f.x.minimum(&min_x, cap + title.map_or(0.0, |t| t.width + 2.0 * title_margin(clear, Some(marker))));
                }
                Side::Left | Side::Right => f.y.minimum(&min_y, cap + title.map_or(0.0, |t| t.height) + pad.top + pad.bottom),
            }
        }
        if let Some(labels) = grid.labelled.get(&id) {
            let mut shelf_height = 0.0;
            let rooms = super::labels::carrier_rooms(grid, id, &space);
            for (seg, room) in labels.iter().zip(rooms) {
                let size = graph.edge(seg.edge).label.expect("measured label");
                // Reserve the gap used by the measured edge, with the room
                // `labels::place` keeps off its crowded ends. Other rows and
                // columns keep their ordinary spacing.
                let edge = graph.semantic_edge(seg.edge).expect("validated edge");
                let a = grid.cells[&edge.source];
                let b = grid.cells[&edge.target];
                cols.label_gap(a.0, b.0, size.width + 6.0 * clear + room, gap_x);
                rows.label_gap(a.1, b.1, size.height + 6.0 * clear + room, gap_y);
                // A label centred on a leg along its ends' column (row)
                // overhangs it by half its width (height) and its halo: the
                // frame holds it there (a turned label is wider than long).
                if a.0 == b.0 {
                    f.x = f.x.union(Band::cell(a.0, size.width / 2.0 + 3.0 * clear));
                }
                if a.1 == b.1 {
                    f.y = f.y.union(Band::cell(a.1, size.height / 2.0 + 3.0 * clear));
                }
                if shelves.contains(&id) {
                    shelf_height += size.height + 6.0 * clear;
                    f.x.minimum(&min_x, size.width + 8.0 * clear + pad.left + pad.right);
                }
            }
            if shelf_height > 0.0 {
                // An arrowhead on a node's left or right side, wider than
                // its dock's distance from the corner, reaches below the
                // node (as `labels::place` clears it beside a loop's label).
                // The shelf's labels start three clearances below the
                // content: where the farthest such reach of any child comes
                // nearer to them than a clearance, the shelf starts lower
                // (jdi #599).
                let overhang = (space.ends.iter())
                    .filter(|&&(v, .., side, _)| matches!(side, Side::Left | Side::Right) && matches!(s.children[v], Endpoint::Node(_)))
                    .map(|&(v, .., width)| {
                        let node = items[&s.children[v]];
                        width / 2.0 - super::labels::DOCK_INSET * (node.y.before + node.y.after)
                    })
                    .fold(0.0, f64::max);
                f.y.after += (overhang - 2.0 * clear).max(0.0) + shelf_height;
                shelf_heights.insert(id, shelf_height + insets.bottom);
            }
        }
        // Empty and nested groups also contribute real tracks.
        cols.reserve(f.x, 0.0);
        rows.reserve(f.y, 0.0);
        scopes.insert(id, f);
        if let Some(g) = s.group {
            items.insert(Endpoint::Group(g), f);
        }
    }
    let tracks = Tracks {
        cols: cols.measure(gap_x),
        rows: rows.measure(gap_y),
        items,
        scopes,
        shelves: shelf_heights,
    };
    if !tracks.scope(ScopeId(0)).valid() {
        return Err(LayoutError::ConstraintConflict(Diagnostic::new(
            "coordinate-overflow",
            "Measured dimensions overflow grid coordinates",
        )));
    }
    Ok(tracks)
}

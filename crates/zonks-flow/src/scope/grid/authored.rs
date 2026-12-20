//! Authored cells ([`Placement::Cells`]), Mermaid's `layout: grid` placement
//! (`placement.ts`, `layoutCore.ts`, `labelSpacing.ts`): each group places
//! its direct children in a grid of its own, children first, and becomes a
//! measured child of its parent. The placed boxes become tracks through
//! their centres, so the grid's portals, labels and routing read them as
//! they read the architecture grid's.
use super::*;

/// Mermaid's `GROUP_ROUTING_GUTTER`: the band inside a group's padding
/// around its grid.
pub(crate) const GROUP_GUTTER: f64 = 24.0;
/// Mermaid's label span insets (`GRID_EDGE_END_MARKER_CLEARANCE` at both
/// ends) and margin (`GRID_LABEL_SPAN_MARGIN`).
const LABEL_SPAN: f64 = 12.0 + 12.0 + 2.0;
/// The largest coordinate Mermaid accepts (`Number.MAX_SAFE_INTEGER`).
pub(crate) const MAX_COORDINATE: i64 = (1 << 53) - 1;

/// One occupied cell: its items stacked in source order.
#[derive(Debug, PartialEq)]
pub(crate) struct Stack {
    pub items: Vec<(Endpoint, CellAlign)>,
    pub vertical: CellAlign,
}

/// Mermaid's `resolveGridPlacements` for one container's items in source
/// order: the occupied cells by (row, column). Explicit cells are reserved
/// first (shared ones stack), then a row alone takes its first free column,
/// a column alone its first free row, and the rest fill row-major from
/// (1, 1) over `columns` columns (0: the ceiling of the square root of the
/// item count).
pub(crate) fn resolve(items: &[CellPlacement], columns: u32) -> Result<BTreeMap<(i64, i64), Stack>, LayoutError> {
    let mut cells = BTreeMap::<(i64, i64), Stack>::new();
    for c in items {
        let (Some(row), Some(column)) = (c.row, c.column) else {
            continue;
        };
        match cells.get_mut(&(row, column)) {
            Some(stack) if stack.vertical != c.vertical => {
                return Err(LayoutError::ConstraintConflict(Diagnostic::new(
                    "grid-cell-alignment-conflict",
                    format!("GRID_CELL_ALIGNMENT_CONFLICT: Conflicting vertical alignment in cell ({row}, {column})"),
                )));
            }
            Some(stack) => stack.items.push((c.item, c.horizontal)),
            None => {
                cells.insert(
                    (row, column),
                    Stack {
                        items: vec![(c.item, c.horizontal)],
                        vertical: c.vertical,
                    },
                );
            }
        }
    }
    let columns = if columns > 0 {
        i64::from(columns)
    } else {
        // `Math.max(1, Math.ceil(Math.sqrt(n)))`, exactly.
        let n = items.len() as i64;
        (1..).find(|k| k * k >= n).expect("a square root")
    };
    let mut next_auto = 0i64;
    let mut next_column = BTreeMap::<i64, i64>::new();
    let mut next_row = BTreeMap::<i64, i64>::new();
    for c in items {
        let cell = match (c.row, c.column) {
            (Some(_), Some(_)) => continue,
            (Some(row), None) => {
                let start = next_column.get(&row).copied().unwrap_or(1);
                let column = (start..).find(|&k| !cells.contains_key(&(row, k))).expect("a free column");
                next_column.insert(row, column + 1);
                (row, column)
            }
            (None, Some(column)) => {
                let start = next_row.get(&column).copied().unwrap_or(1);
                let row = (start..).find(|&k| !cells.contains_key(&(k, column))).expect("a free row");
                next_row.insert(column, row + 1);
                (row, column)
            }
            (None, None) => loop {
                let cell = (next_auto / columns + 1, next_auto % columns + 1);
                next_auto += 1;
                if !cells.contains_key(&cell) {
                    break cell;
                }
            },
        };
        cells.insert(
            cell,
            Stack {
                items: vec![(c.item, c.horizontal)],
                vertical: c.vertical,
            },
        );
    }
    Ok(cells)
}

fn factor(align: CellAlign) -> f64 {
    match align {
        CellAlign::Start => 0.0,
        CellAlign::Center => 0.5,
        CellAlign::End => 1.0,
    }
}

/// `crossAxisFits`: a label of `cross` centred on `track` stays clear of
/// the other tracks (spaced by the configured gap).
fn cross_fits(track: i64, cross: f64, sizes: &BTreeMap<i64, f64>, gap: f64) -> bool {
    let mut cursor = 0.0;
    let spans: BTreeMap<i64, (f64, f64)> = sizes
        .iter()
        .map(|(&t, &size)| {
            let span = (cursor, cursor + size);
            cursor += size + gap;
            (t, span)
        })
        .collect();
    let (origin, end) = spans[&track];
    let centre = (origin + end) / 2.0;
    let (low, high) = (centre - cross / 2.0, centre + cross / 2.0);
    spans.iter().all(|(&t, &(o, e))| t == track || high <= o || low >= e)
}

/// Whether `a` and `b` are neighbouring tracks of `sizes`.
fn consecutive(a: i64, b: i64, sizes: &BTreeMap<i64, f64>) -> bool {
    let (low, high) = (a.min(b), a.max(b));
    low != high && sizes.range(low + 1..).next().is_some_and(|(&t, _)| t == high)
}

/// The placed boxes, as cells and tracks ([`boxes`]).
pub(super) fn place(
    req: &LayoutRequest<'_>,
    h: &Hierarchy,
    repairs: &Repairs,
    shelves: &BTreeSet<ScopeId>,
    faces: Option<&BTreeMap<PortalId, Side>>,
) -> Result<(Cells, tracks::Tracks), LayoutError> {
    let graph = req.graph;
    let placed = boxes(graph, req.options, h, repairs, shelves, faces)?;
    let centred = placed
        .items
        .iter()
        .map(|(&e, &r)| {
            let centre = match e {
                Endpoint::Node(n) => {
                    let m = graph.node(n);
                    let outline = r.inset(m.margins);
                    Point::new(outline.center().x, m.shape.dock_center(outline).y)
                }
                Endpoint::Group(_) => r.center(),
            };
            (e, (r, centre))
        })
        .collect();
    let scopes = placed.scopes.into_iter().map(|(id, r)| (id, (r, r.center()))).collect();
    let (cells, tracks) = tracks::Tracks::exact(&centred, &scopes, placed.shelves);
    if !tracks.scope(ScopeId(0)).valid() {
        return Err(LayoutError::ConstraintConflict(Diagnostic::new(
            "coordinate-overflow",
            "Measured dimensions overflow grid coordinates",
        )));
    }
    Ok((cells, tracks))
}

/// `graph` with a side requested at every end left open of each edge
/// between two items apart, facing the other end's placed box: one above
/// the other, the facing bottom and top; side by side, the facing sides;
/// diagonal, one bend: across from the source and along into the target,
/// or along and then across where only that bend lies outside every node.
/// `None` when no end changes.
pub(crate) fn sided(graph: &MeasuredGraph, options: &LayoutOptions, h: &Hierarchy) -> Result<Option<MeasuredGraph>, LayoutError> {
    let placed = boxes(graph, options, h, &Repairs::new(Placement::Cells), &BTreeSet::new(), None)?;
    let nodes: Vec<Rect> = (placed.items.iter())
        .filter(|(e, _)| matches!(e, Endpoint::Node(_)))
        .map(|(_, &r)| r)
        .collect();
    let mut sided = None;
    for (i, e) in graph.semantic.edges.iter().enumerate() {
        if e.source == e.target || (e.source_side.is_some() && e.target_side.is_some()) {
            continue;
        }
        let (a, b) = (placed.items[&e.source], placed.items[&e.target]);
        if a.contains_rect(b) || b.contains_rect(a) {
            continue;
        }
        let toward = |low: f64, high: f64, before: Side, after: Side| if high <= low { before } else { after };
        let across = a.right() > b.x && b.right() > a.x;
        let along = a.bottom() > b.y && b.bottom() > a.y;
        let horizontal = toward(a.center().x, b.center().x, Side::Left, Side::Right);
        let vertical = toward(a.center().y, b.center().y, Side::Top, Side::Bottom);
        let free = |p: Point| !nodes.iter().any(|r| r.contains(p));
        let (source, target) = if across {
            (vertical, vertical.opposite())
        } else if along {
            (horizontal, horizontal.opposite())
        } else if !free(Point::new(b.center().x, a.center().y)) && free(Point::new(a.center().x, b.center().y)) {
            (vertical, horizontal.opposite())
        } else {
            (horizontal, vertical.opposite())
        };
        let edge = &mut sided.get_or_insert_with(|| graph.clone()).semantic.edges[i];
        edge.source_side.get_or_insert(source);
        edge.target_side.get_or_insert(target);
    }
    Ok(sided)
}

/// The labelled connectors between two neighbouring children of a scope or
/// their descendants, as [`boxes`] collects them per gap and pair.
#[derive(Default)]
struct Carriers {
    /// The widest straight need (both stubs and markers).
    straight: f64,
    /// The widest label's extent along the gap.
    extent: f64,
    /// The connectors (a group's own edge is both a link and a crossing).
    edges: BTreeSet<EdgeId>,
    /// Their own ends, and whether two of them share one.
    ends: BTreeSet<Endpoint>,
    shared: bool,
}

impl Carriers {
    fn add(&mut self, (edge, ends): (EdgeId, [Endpoint; 2]), extent: f64, straight: f64) {
        if !self.edges.insert(edge) {
            return;
        }
        self.straight = self.straight.max(straight);
        self.extent = self.extent.max(extent);
        for e in ends {
            self.shared |= !self.ends.insert(e);
        }
    }

    /// The gap that holds every carrier, if they need more than one.
    /// `labels::place` predicts them all on one leg between the children's
    /// facing sides' centres (a node's dock centre), kept `STUB_ROOM` off both (crowded) ends, and
    /// tries their carriers at fractions 0.5, 0, 1 (then 0.25, 0.75) of it,
    /// each clear of the earlier ones by a halo: the leg holds the widest
    /// label in every slot, neighbouring slots' centres a label and its halo
    /// apart (jdi #358). Three or more connectors that share an end are left
    /// to the shelf: their docks lie too close for the routes to part around
    /// carriers on one line, which then cross twice.
    fn room(&self, clear: f64) -> Option<f64> {
        let count = self.edges.len();
        if count < 2 || (count > 2 && self.shared) {
            return None;
        }
        let spacings = if count > 3 { 4.0 } else { 2.0 };
        let leg = spacings * (self.extent + 2.0 * clear) + self.extent + 2.0 * clear;
        Some(self.straight + 2.0 * labels::STUB_ROOM * clear + leg)
    }
}

/// What [`boxes`] placed: every item's box and every scope's frame
/// (absolute), and the shelf of each scope that has one.
struct Placed {
    items: BTreeMap<Endpoint, Rect>,
    scopes: BTreeMap<ScopeId, Rect>,
    shelves: BTreeMap<ScopeId, f64>,
}

/// The placed boxes (absolute) and each scope's frame, with `shelves`
/// (scopes whose labels need a row of their own, `labels::place`) and the
/// repairs' extra space applied.
fn boxes(
    graph: &MeasuredGraph,
    options: &LayoutOptions,
    h: &Hierarchy,
    repairs: &Repairs,
    shelves: &BTreeSet<ScopeId>,
    faces: Option<&BTreeMap<PortalId, Side>>,
) -> Result<Placed, LayoutError> {
    let spacing = options.cells;
    let clear = options.edge_clearance;
    let mut scope_of = BTreeMap::new();
    for s in &h.scopes {
        for &child in &s.children {
            scope_of.insert(child, s.id);
        }
    }
    let mut scope_cells = vec![vec![]; h.scopes.len()];
    for &cell in &graph.semantic.cells {
        scope_cells[scope_of[&cell.item].0 as usize].push(cell);
    }
    // Edges between two children of one scope (self-loops aside): their
    // ends, measured label, the room a straight connector between them
    // needs (both docking stubs and the markers, `spacing`) and the edge.
    let mut links = BTreeMap::<ScopeId, Vec<(Endpoint, Endpoint, Option<Size>, f64, EdgeId)>>::new();
    for e in &graph.semantic.edges {
        let m = graph.edge(e.id);
        let label = m.label.filter(|s| s.width > 0.0 && s.height > 0.0);
        let straight = 4.0 * clear + m.source_marker.length + m.target_marker.length;
        if e.source != e.target
            && let (Some(&a), Some(&b)) = (scope_of.get(&e.source), scope_of.get(&e.target))
            && a == b
        {
            links.entry(a).or_default().push((e.source, e.target, label, straight, e.id));
        }
    }
    // Connectors between descendants of two children of their owning scope:
    // the children they leave and enter, the room the widest of them needs
    // and a dock pitch for each, as they cross at different heights, and
    // the edge with its own ends.
    let mut crossings = BTreeMap::<ScopeId, Vec<(Endpoint, Endpoint, Option<Size>, f64, f64, (EdgeId, [Endpoint; 2]))>>::new();
    for (plan, e) in h.edges.iter().zip(&graph.semantic.edges) {
        let Some(s) = plan.segments.iter().find(|s| s.scope == plan.owner) else {
            continue;
        };
        if !e.visible || matches!((s.source, s.target), (Terminal::Item(_), Terminal::Item(_))) {
            continue;
        }
        let (Some(a), Some(b)) = (h.project(s.scope, s.source), h.project(s.scope, s.target)) else {
            continue;
        };
        let m = graph.edge(e.id);
        let label = m.label.filter(|s| s.width > 0.0 && s.height > 0.0);
        let straight = 4.0 * clear + m.source_marker.length + m.target_marker.length;
        let pitch = 2.0 * clear + m.source_marker.width.max(m.target_marker.width);
        crossings
            .entry(s.scope)
            .or_default()
            .push((a, b, label, straight, pitch, (e.id, [e.source, e.target])));
    }
    // A labeled loop's label sits beside its node on the loop's side
    // (`labels::place`): the gap (or padding) on that side keeps its room,
    // so the node stays on its tracks. Mermaid lets the loop spill over the
    // grid instead; its sides are Mermaid's (`spacing::grid_loop_side`), as
    // docking reads them.
    // The ends on each node side as `spacing::end_sides` counts them: the
    // sides `sided` requested, then the loops, which count once each.
    let mut ends = BTreeMap::<(Endpoint, Side), Vec<crate::docks::PortSpec>>::new();
    let mut loops_on = BTreeMap::<(Endpoint, Side), usize>::new();
    for e in graph.semantic.edges.iter().filter(|e| e.visible && e.source != e.target) {
        let m = graph.edge(e.id);
        for (item, side, source, marker) in [
            (e.source, e.source_side, true, m.source_marker),
            (e.target, e.target_side, false, m.target_marker),
        ] {
            if let Some(side) = side {
                let spec = crate::docks::PortSpec {
                    source,
                    marker,
                    joined: false,
                };
                ends.entry((item, side)).or_default().push(spec);
            }
        }
    }
    let mut labelled = Vec::new();
    for e in graph.semantic.edges.iter().filter(|e| e.visible && e.source == e.target) {
        let Endpoint::Node(id) = e.source else {
            continue;
        };
        let (item, node, m) = (e.source, graph.node(id), graph.edge(e.id));
        // Unlabeled loops keep the layered side choice and need no room here.
        let Some(label) = m.label else {
            continue;
        };
        let pair = [(true, m.source_marker, true), (false, m.target_marker, false)].map(|(source, marker, joined)| crate::docks::PortSpec {
            source,
            marker,
            joined,
        });
        let specs = |at: Side| ends.get(&(item, at)).map_or(&[][..], Vec::as_slice);
        let side = crate::spacing::grid_loop_side(&|at| specs(at).len() - loops_on.get(&(item, at)).copied().unwrap_or(0), &|at| {
            crate::spacing::side_load(&node.shape, node.size, at, specs(at), &pair, clear, false, &repairs.diagonals)
        });
        ends.entry((item, side)).or_default().extend(pair);
        *loops_on.entry((item, side)).or_default() += 1;
        labelled.push((item, side, label));
    }
    // shortcut: sides follow the requested ends and labeled loops only (not
    // unlabeled loops' sides, repairs' rotations nor the last-resort
    // documented loops); a label whose loop docks elsewhere falls back to
    // its leg or shelf, so upgrade if that shows.
    let mut room = BTreeMap::<Endpoint, Insets>::new();
    // Only a loop alone on its side gets its label beside it (`labels::place`).
    for (item, side, label) in labelled.into_iter().filter(|&(item, side, _)| ends[&(item, side)].len() == 2) {
        let extent = if matches!(side, Side::Left | Side::Right) {
            label.width
        } else {
            label.height
        };
        // Past the side's longest arrowhead, as `labels::place` puts it.
        let arrowhead = ends[&(item, side)].iter().map(|p| p.marker.length).fold(0.0, f64::max);
        crate::spacing::set_max(room.entry(item).or_default(), side, arrowhead + 5.0 * clear + extent);
    }
    // A hidden loop has no dock. Keep a margin beside its cell so its label
    // can clear the bottom portal corridor even when the scope has one column.
    for edge in graph.semantic.edges.iter().filter(|e| !e.visible && e.source == e.target) {
        if let Some(size) = graph.edge(edge.id).label {
            spacing::set_max(room.entry(edge.source).or_default(), Side::Right, size.width + 6.0 * clear);
        }
    }
    // Each item's box in its parent's frame, and each scope's size.
    let mut local = BTreeMap::<Endpoint, Rect>::new();
    let mut frames = BTreeMap::<ScopeId, Size>::new();
    let mut shelf_heights = BTreeMap::new();
    for id in h.postorder() {
        let s = &h[id];
        let group = s.group.map(|g| graph.group(g));
        let cells = resolve(&scope_cells[id.0 as usize], spacing.columns)?;
        let size = |e: Endpoint| match e {
            Endpoint::Node(n) => {
                let m = graph.node(n);
                Size::new(
                    m.size.width + m.margins.left + m.margins.right,
                    m.size.height + m.margins.top + m.margins.bottom,
                )
            }
            Endpoint::Group(g) => frames[&h.scope(Some(g))],
        };
        let links = links.get(&id).map_or(&[][..], Vec::as_slice);
        let cell_of: BTreeMap<Endpoint, (i64, i64)> = cells
            .iter()
            .flat_map(|(&cell, stack)| stack.items.iter().map(move |&(e, _)| (e, cell)))
            .collect();
        // A straight connector needs both stubs and, for a labelled one, its carrier.
        let need = |straight: f64, label: Option<Size>, vertical: bool| {
            straight + label.map_or(0.0, |s| (if vertical { s.height } else { s.width }) + 2.0 * clear)
        };
        let pair = |a: Endpoint, b: Endpoint| (a.min(b), a.max(b));
        let mut stacked = BTreeMap::<_, f64>::new();
        for &(a, b, label, straight, _) in links {
            if cell_of[&a] == cell_of[&b] {
                let gap = stacked.entry(pair(a, b)).or_default();
                *gap = gap.max(need(straight, label, true));
            }
        }
        let mut widths = BTreeMap::<i64, f64>::new();
        let mut heights = BTreeMap::<i64, f64>::new();
        let mut stacks = BTreeMap::new();
        let mut stack_gaps = BTreeMap::new();
        // Repairs add room where routing found none (not Mermaid's), in a
        // stack too.
        let extra = repairs.extra(id) + repairs.rank_gaps(id);
        for (&(row, column), stack) in &cells {
            let sizes: Vec<_> = stack.items.iter().map(|&(e, _)| size(e)).collect();
            let width = sizes.iter().map(|s| s.width).fold(0.0, f64::max);
            let between: Vec<f64> = (stack.items.windows(2))
                .map(|w| spacing.cell_gap.max(stacked.get(&pair(w[0].0, w[1].0)).copied().unwrap_or_default()) + extra)
                .collect();
            let height = sizes.iter().map(|s| s.height).sum::<f64>() + between.iter().sum::<f64>();
            stack_gaps.insert((row, column), between);
            let w = widths.entry(column).or_default();
            *w = w.max(width);
            let r = heights.entry(row).or_default();
            *r = r.max(height);
            stacks.insert((row, column), height);
        }
        // `deriveGridContainerLabelGaps`: a label between neighbouring
        // tracks widens the gap between them to its span. zonks-flow
        // widens it to the room its connector needs where that is more:
        // the docking stubs and markers, and a label's carrier.
        let mut row_gaps = BTreeMap::<i64, f64>::new();
        let mut column_gaps = BTreeMap::<i64, f64>::new();
        let widen = |gaps: &mut BTreeMap<i64, f64>, track: i64, gap: f64| {
            let g = gaps.entry(track).or_default();
            *g = g.max(gap);
        };
        // Labelled connectors per gap and pair of neighbours (`Carriers`).
        let mut carriers = BTreeMap::<((bool, i64), (Endpoint, Endpoint)), Carriers>::new();
        let mut carry = |gap, between: (Endpoint, Endpoint), edge: (EdgeId, [Endpoint; 2]), label: Option<Size>, straight: f64, vertical: bool| {
            if let Some(l) = label {
                carriers
                    .entry((gap, between))
                    .or_default()
                    .add(edge, if vertical { l.height } else { l.width }, straight);
            }
        };
        for &(a, b, label, straight, edge) in links {
            let ((ra, ca), (rb, cb)) = (cell_of[&a], cell_of[&b]);
            if ra == rb && consecutive(ca, cb, &widths) {
                carry((true, ca.min(cb)), pair(a, b), (edge, [a, b]), label, straight, false);
                widen(&mut column_gaps, ca.min(cb), need(straight, label, false));
                if let Some(label) = label.filter(|l| cross_fits(ra, l.height, &heights, spacing.row_gap)) {
                    widen(&mut column_gaps, ca.min(cb), label.width + LABEL_SPAN);
                }
            } else if ca == cb && consecutive(ra, rb, &heights) {
                carry((false, ra.min(rb)), pair(a, b), (edge, [a, b]), label, straight, true);
                widen(&mut row_gaps, ra.min(rb), need(straight, label, true));
                if let Some(label) = label.filter(|l| cross_fits(ca, l.width, &widths, spacing.column_gap)) {
                    widen(&mut row_gaps, ra.min(rb), label.height + LABEL_SPAN);
                }
            }
        }
        // Connectors that turn in a gap each need a track of their own:
        // descendants' connectors between two neighbouring children and the
        // ends on a crowded side facing a gap. Per gap (across, track): the
        // widest straight need and a pitch for every connector past the
        // first (whose room the widest holds).
        let mut turns = BTreeMap::<(bool, i64), (f64, f64)>::new();
        let mut turn = |gap: (bool, i64), need: f64, pitch: f64| {
            let (widest, pitches) = turns.entry(gap).or_insert((0.0, -pitch));
            *widest = widest.max(need);
            *pitches += pitch;
        };
        for &(a, b, label, straight, pitch, edge) in crossings.get(&id).map_or(&[][..], Vec::as_slice) {
            let ((ra, ca), (rb, cb)) = (cell_of[&a], cell_of[&b]);
            let (gap, vertical) = if ra == rb && consecutive(ca, cb, &widths) {
                ((true, ca.min(cb)), false)
            } else if ca == cb && consecutive(ra, rb, &heights) {
                ((false, ra.min(rb)), true)
            } else {
                continue;
            };
            turn(gap, need(straight, label, vertical), pitch);
            carry(gap, pair(a, b), edge, label, straight, vertical);
        }
        // A side with one or two ends leaves them the gap's own room
        // (measured: counting those too adds `FUZZ_CELLS` rejections).
        for (&(e, side), specs) in ends.iter().filter(|(_, specs)| specs.len() > 2) {
            let Some(&(row, column)) = cell_of.get(&e) else {
                continue;
            };
            let gap = match side {
                Side::Left => widths.range(..column).next_back().map(|(&t, _)| (true, t)),
                Side::Right => widths.range(column + 1..).next().map(|_| (true, column)),
                Side::Top => heights.range(..row).next_back().map(|(&t, _)| (false, t)),
                Side::Bottom => heights.range(row + 1..).next().map(|_| (false, row)),
            };
            let Some(gap) = gap else {
                continue;
            };
            for p in specs {
                turn(gap, 4.0 * clear + 2.0 * p.marker.length, 2.0 * clear + p.marker.width);
            }
        }
        for ((across, t), (widest, pitches)) in turns {
            widen(if across { &mut column_gaps } else { &mut row_gaps }, t, widest + pitches);
        }
        for (((across, t), _), c) in carriers.into_iter().filter(|_| !repairs.lone_carriers) {
            if let Some(need) = c.room(clear) {
                widen(if across { &mut column_gaps } else { &mut row_gaps }, t, need);
            }
        }
        // A loop label's room widens the gap before or after its node's
        // tracks, or the padding beyond the outermost ones.
        let mut outer = Insets::default();
        for (&e, r) in &room {
            let Some(&(row, column)) = cell_of.get(&e) else {
                continue;
            };
            let sides = [
                (r.left, widths.range(..column).next_back().map(|(&t, _)| t), Side::Left, true),
                (r.right, widths.range(column + 1..).next().map(|_| column), Side::Right, true),
                (r.top, heights.range(..row).next_back().map(|(&t, _)| t), Side::Top, false),
                (r.bottom, heights.range(row + 1..).next().map(|_| row), Side::Bottom, false),
            ];
            for (need, gap, side, across) in sides {
                match gap {
                    Some(t) if across => widen(&mut column_gaps, t, need),
                    Some(t) => widen(&mut row_gaps, t, need),
                    None => crate::spacing::set_max(&mut outer, side, need),
                }
            }
        }
        let row_gap = |r: i64| spacing.row_gap.max(row_gaps.get(&r).copied().unwrap_or(0.0)) + extra;
        let column_gap = |c: i64| spacing.column_gap.max(column_gaps.get(&c).copied().unwrap_or(0.0)) + extra;
        let gaps = |sizes: &BTreeMap<i64, f64>, gap: &dyn Fn(i64) -> f64| -> (BTreeMap<i64, f64>, f64) {
            let mut cursor = 0.0;
            let last = sizes.keys().next_back().copied();
            let origins = sizes
                .iter()
                .map(|(&t, &size)| {
                    let origin = cursor;
                    cursor += size + if Some(t) == last { 0.0 } else { gap(t) };
                    (t, origin)
                })
                .collect();
            (origins, cursor)
        };
        let (columns, content_width) = gaps(&widths, &column_gap);
        let (rows, grid_height) = gaps(&heights, &row_gap);
        let (pad, title_band, gutter) = match group {
            Some(m) => {
                let floor = spacing.container_padding;
                let pad = Insets {
                    left: m.padding.left.max(floor),
                    right: m.padding.right.max(floor),
                    top: m.padding.top.max(floor),
                    bottom: m.padding.bottom.max(floor),
                };
                let band = m.title.filter(|t| t.height > 0.0).map_or(0.0, |t| t.height + spacing.title_gap);
                (repairs.boundary(id, pad), band, GROUP_GUTTER)
            }
            // Mermaid's outer corridors: room for routes and labels around
            // the grid (the scene keeps only what it uses).
            None => {
                let (across, along) = ((spacing.column_gap / 2.0).max(20.0), (spacing.row_gap / 2.0).max(20.0));
                let corridors = Insets {
                    left: across,
                    right: across,
                    top: along,
                    bottom: along,
                };
                (repairs.boundary(id, corridors), 0.0, 0.0)
            }
        };
        let pad = Insets {
            left: pad.left.max(outer.left),
            right: pad.right.max(outer.right),
            top: pad.top.max(outer.top),
            bottom: pad.bottom.max(outer.bottom),
        };
        let shelf = if shelves.contains(&id) {
            labelled_heights(graph, h, id, clear)
        } else {
            None
        };
        let mut width = content_width + pad.left + pad.right + 2.0 * gutter;
        if let Some(t) = group.and_then(|m| m.title) {
            width = width.max(t.width + pad.left + pad.right);
        }
        if let Some((_, widest)) = shelf {
            width = width.max(widest + 8.0 * clear + pad.left + pad.right);
        }
        // Room for the portals on each side, beside the title on the top
        // one (as derived tracks give it, `tracks::build`).
        let title = group.and_then(|m| m.title);
        let mut least_height = 0.0f64;
        let room = h[id].group.zip(faces).map(|(g, faces)| port_room(graph, h, faces, g, clear));
        for (side, (cap, marker)) in room.unwrap_or_default() {
            match side {
                Side::Bottom => width = width.max(cap),
                Side::Top => width = width.max(cap + title.map_or(0.0, |t| t.width + 2.0 * title_margin(clear, Some(marker)))),
                Side::Left | Side::Right => least_height = least_height.max(cap + pad.top + title_band + pad.bottom),
            }
        }
        // The grid is centred across, as Mermaid centres it under a wider
        // title.
        let left = pad.left + gutter + (width - content_width - pad.left - pad.right - 2.0 * gutter) / 2.0;
        let top = pad.top + title_band + gutter;
        let mut height = (top + grid_height + pad.bottom + gutter).max(least_height);
        if let Some((shelf, _)) = shelf {
            height += shelf;
            // Below the padding: the stubs on the last row's bottom sides
            // dock in it, clear of the shelf's labels.
            shelf_heights.insert(id, shelf);
        }
        for ((row, column), stack) in &cells {
            let (cell_left, cell_top) = (left + columns[column], top + rows[row]);
            let (cell_width, cell_height) = (widths[column], heights[row]);
            let mut item_top = cell_top + (cell_height - stacks[&(*row, *column)]) * factor(stack.vertical);
            let between = &stack_gaps[&(*row, *column)];
            for (i, &(e, align)) in stack.items.iter().enumerate() {
                let s = size(e);
                let item_left = cell_left + (cell_width - s.width) * factor(align);
                local.insert(e, Rect::new(item_left, item_top, s.width, s.height));
                item_top += s.height + between.get(i).copied().unwrap_or(0.0);
            }
        }
        frames.insert(id, Size::new(width, height));
    }
    // Top-down into absolute coordinates.
    let mut absolute = BTreeMap::new();
    let mut scopes = BTreeMap::new();
    let mut origins = BTreeMap::from([(ScopeId(0), Point::new(0.0, 0.0))]);
    let mut preorder = h.postorder();
    preorder.reverse();
    for id in preorder {
        let origin = origins[&id];
        scopes.insert(id, Rect::new(origin.x, origin.y, frames[&id].width, frames[&id].height));
        for &child in &h[id].children {
            let r = local[&child].translated(origin);
            if let Endpoint::Group(g) = child {
                origins.insert(h.scope(Some(g)), Point::new(r.x, r.y));
            }
            absolute.insert(child, r);
        }
    }
    Ok(Placed {
        items: absolute,
        scopes,
        shelves: shelf_heights,
    })
}

/// The labels of scope `id` on a shelf of their own (`labels::place`):
/// the shelf's height and its widest label, as the architecture grid
/// reserves them.
fn labelled_heights(graph: &MeasuredGraph, h: &Hierarchy, id: ScopeId, clear: f64) -> Option<(f64, f64)> {
    let mut found = None::<(f64, f64)>;
    for (p, e) in h.edges.iter().zip(&graph.semantic.edges) {
        if h.layout_owner(p) != id {
            continue;
        }
        if let Some(size) = graph.edge(e.id).label {
            let (height, widest) = found.unwrap_or_default();
            found = Some((height + size.height + 6.0 * clear, widest.max(size.width)));
        }
    }
    found
}

#[cfg(test)]
mod tests;

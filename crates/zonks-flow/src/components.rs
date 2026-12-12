//! Disconnected components are solved independently and packed after routing.
use crate::recorder::Recorded;
use crate::{diagnostics::*, engine, geometry::*, hierarchy::Hierarchy, model::*, validate};
use std::collections::BTreeMap;

mod uncross;

pub fn layout(request: LayoutRequest<'_>) -> Result<LayoutResult, LayoutError> {
    // The request's meter, and only it, is the layout's (`None` clears one
    // a caller's thread may hold).
    let meter = request.meter.clone();
    crate::meter::scope(meter.clone(), || {
        // Intermediate scenes unvalidated (`Validation::Deferred`), the
        // assembled scene still validated: any failure but a crossed limit
        // reruns the layout validating each, from the same budget. The
        // attempt charges a copy of the meter (`meter::tentative`): it may
        // charge only the thread's meter, never `request.meter` directly.
        // Attribution records every candidate's verdict, so it always
        // validates each.
        let deferred = || {
            let request = LayoutRequest {
                meter: request.meter.clone(),
                ..request
            };
            layout_unmetered(request, Validation::Deferred)
        };
        let result = match (!crate::recorder::RECORDING).then(|| crate::meter::tentative(deferred)).flatten() {
            Some(result) => result,
            None => layout_unmetered(request, Validation::Each),
        };
        limited(meter, result)
    })
}
/// `result`, unless `meter` crossed its limit: a charge that failed inside
/// a fallback may have been taken for an ordinary failure, so a crossed
/// limit fails the layout whatever it gave.
fn limited(meter: Option<std::sync::Arc<crate::meter::Meter>>, result: Result<LayoutResult, LayoutError>) -> Result<LayoutResult, LayoutError> {
    match meter {
        Some(meter) if meter.exceeded() => Err(crate::meter::WorkLimit {
            limit: meter.limit(),
            stage: meter.stage().unwrap_or(crate::meter::Stage::Layout),
        }
        .into()),
        _ => result,
    }
}
/// The budget of a component that is a lone node or empty (no group, edge
/// or constraint): one candidate, placed and routed once
/// (`engine::rounds`). Every layering and alignment of a lone node
/// places it alike, and so does the bending track floor, which a single
/// candidate skips. Any other component keeps `budget` (and a relaxed
/// retry runs the whole attempt).
fn alone(graph: &MeasuredGraph, budget: WorkBudget) -> WorkBudget {
    let s = &graph.semantic;
    let lone = s.nodes.len() <= 1
        && s.groups.is_empty()
        && s.edges.is_empty()
        && s.rank_constraints.is_empty()
        && s.order_constraints.is_empty()
        && s.same_rank_constraints.is_empty()
        && s.align_constraints.is_empty();
    if lone {
        WorkBudget {
            candidates: budget.candidates.min(1),
            ..budget
        }
    } else {
        budget
    }
}
/// Which scenes a layout validates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Validation {
    /// Every scene it judges: candidates, the uncross trial, the assembled
    /// scene.
    Each,
    /// Only the assembled scene: every intermediate scene is taken as
    /// valid (`select::Unchecked`; a grid's checked for shared tracks
    /// alone, so its retry runs in every build), so the layout equals
    /// `Each`'s when they are.
    Deferred,
}
fn layout_unmetered(request: LayoutRequest<'_>, validation: Validation) -> Result<LayoutResult, LayoutError> {
    validate::input(request.graph, request.options)?;
    let full_hierarchy = Hierarchy::build_checked(request.graph, request.options)?;
    // Authored cells: ends face their other end's cell.
    let sided = match request.options.placement {
        Placement::Cells => crate::scope::grid::sided(request.graph, request.options, &full_hierarchy)?,
        _ => None,
    };
    let graph = sided.as_ref().unwrap_or(request.graph);
    // Crowded nodes grow to their port demand (`grow`) from the measured
    // sizes (authored cells: with the sides they face); everything after
    // sees only the grown copy (the hierarchy does not read sizes).
    let grown = crate::grow::grown(graph, &full_hierarchy, request.options);
    if sided.is_some() || grown.is_some() {
        // The grown sizes count toward the layout extent too.
        validate::input(grown.as_ref().unwrap_or(graph), request.options)?;
    }
    let graph = grown.as_ref().unwrap_or(graph);
    let (options, meter) = (request.options, request.meter.clone());
    let (budget, measured) = (request.budget, request.graph);
    let result = layout_sized(LayoutRequest { graph, ..request }, full_hierarchy, validation)?;
    // shortcut: growth predicts sides before ranking; where a side it missed
    // merged ports, the nodes grow to the laid-out ends (`grow::regrown`) and
    // the graph lays out again, once, as optional work: a side that layout
    // misses again stays merged.
    let Some(regrown) = crate::grow::regrown(graph, &result.scene, options).filter(|g| validate::input(g, options).is_ok()) else {
        return Ok(result);
    };
    let hierarchy = Hierarchy::build_checked(measured, options)?;
    let again = crate::meter::optional(crate::meter::Stage::Layout, || {
        let request = LayoutRequest {
            graph: &regrown,
            options,
            budget,
            meter,
        };
        layout_sized(request, hierarchy, validation)
    })?;
    Ok(again.and_then(Result::ok).unwrap_or(result))
}

/// `layout_unmetered` on the sizes it settled.
fn layout_sized(request: LayoutRequest<'_>, full_hierarchy: Hierarchy, validation: Validation) -> Result<LayoutResult, LayoutError> {
    let mut diagnostics = Vec::new();
    let mut metrics = QualityMetrics::default();
    let mut feedback = Vec::new();
    let mut scenes = Vec::new();
    let mut budget = request.budget;
    let per_edge = budget.search_expansions_per_edge;
    budget.search_expansions = budget.expansions_for(request.graph);
    budget.search_expansions_per_edge = 0;
    // What the components before have left, but never less than a
    // component's own per-connector allowance: a large component must not
    // starve the small ones after it.
    let mut remaining = budget.search_expansions;
    let mut attribution = Recorded::<Vec<crate::attribution::CandidateRecord>>::default();
    let mut packed = Recorded::new(Vec::<crate::attribution::PackedComponent>::new);
    // The judged component's index (`CandidateRecord::component`).
    let mut component = Recorded::new(|| 0);
    let mut solve = |graph: &MeasuredGraph, hierarchy: &Hierarchy| -> Result<(), LayoutError> {
        let visible = graph.semantic.edges.iter().filter(|e| e.visible).count();
        budget.search_expansions = component_budget(remaining, per_edge, visible);
        let part = LayoutRequest {
            graph,
            options: request.options,
            budget: alone(graph, budget),
            meter: request.meter.clone(),
        };
        let (result, charged) = relaxing(part, hierarchy, validation).map_err(|error| remap_error(error, hierarchy, &full_hierarchy))?;
        remaining = remaining.saturating_sub(charged);
        attribution.with(|records| {
            component.with(|component| {
                result.records().read(|component_records| {
                    records.extend(component_records.iter().cloned().map(|mut r| {
                        r.component = *component;
                        r
                    }));
                });
                *component += 1;
            });
        });
        metrics.accumulate(&result.metrics);
        diagnostics.extend(result.diagnostics.into_iter().map(|mut d| {
            remap_diagnostic(&mut d, hierarchy, &full_hierarchy);
            d
        }));
        feedback.extend(result.feedback.into_iter().map(|mut f| {
            match &mut f {
                LayoutFeedback::NeedSpace(d) => d.scope = full_hierarchy.scope(hierarchy[d.scope].group),
                LayoutFeedback::NeedTopologyRevision(d) => d.scope = full_hierarchy.scope(hierarchy[d.scope].group),
                LayoutFeedback::BudgetExhausted => {}
            };
            f
        }));
        let mut scene = result.scene;
        metrics.declaration_displacement += declaration_displacement(hierarchy, &scene);
        // Include loops, feedback lanes, markers and labels, not just node boxes.
        let bounds = content_bounds(&scene).inflate(request.options.edge_clearance);
        let origin = Point::new(-bounds.x, -bounds.y);
        packed.with(|p| p.push(crate::attribution::PackedComponent::new(hierarchy, &scene, origin)));
        translate(&mut scene, origin);
        scene.bounds = Rect::new(0.0, 0.0, bounds.width, bounds.height);
        remap(&mut scene, hierarchy, &full_hierarchy);
        scenes.push(scene);
        Ok(())
    };
    let ids = component_ids(&request.graph.semantic, request.options.lanes);
    // Authored cells are one grid, connected or not.
    if ids.count <= 1 || request.options.placement == Placement::Cells {
        drop(ids);
        // The whole graph was already validated and its scopes are already numbered.
        solve(request.graph, &full_hierarchy)?;
    } else {
        for graph in split(request.graph, ids) {
            let hierarchy = Hierarchy::build(&graph, request.options)?;
            solve(&graph, &hierarchy)?;
        }
    }
    let mut scene = LayoutScene::default();
    let horizontal = request.options.direction.horizontal();
    // Components one after the other along the flow get the rank spacing
    // on top of the component spacing, so a following component does not
    // read as the next rank of the one before.
    let along_gap = request.options.component_spacing + request.options.rank_spacing;
    let outlines: Vec<Outline> = scenes.iter().map(|s| Outline::of(s, request.options, along_gap)).collect();
    let frame = pack(&outlines, request.options.component_spacing, along_gap);
    // The packing's extent along the flow, so an upward or leftward flow
    // starts every component at the same edge.
    let along_end = frame.iter().zip(&outlines).map(|(p, o)| p.1 + o.extent.1).fold(0.0, f64::max);
    for (i, mut part) in scenes.into_iter().enumerate() {
        let ((across, along), (_, length)) = (frame[i], outlines[i].extent);
        let along = match request.options.direction {
            Direction::Up | Direction::Left => along_end - along - length,
            Direction::Down | Direction::Right => along,
        };
        let at = if horizontal {
            Point::new(along, across)
        } else {
            Point::new(across, along)
        };
        packed.with(|p| p[i].offset = p[i].offset.translated(at));
        translate(&mut part, at);
        scene.bounds = scene.bounds.union(part.bounds);
        scene.nodes.extend(part.nodes);
        scene.groups.extend(part.groups);
        scene.edges.extend(part.edges);
        scene.labels.extend(part.labels);
        scene.terminal_labels.extend(part.terminal_labels);
        scene.portals.extend(part.portals);
    }
    engine::sort_declared(request.graph, &mut scene);
    scene.portals.sort_by_key(|p| p.id);
    // The assembled scene, every component's candidate already valid
    // (or taken as valid: `Validation::Deferred`, whose failure here reruns
    // the layout in a debug build): a failure here is the assembly's
    // (`validate::built`). A release build's deferred layout returns it
    // unchecked, so it never reruns for a failed check: the check
    // costs about 5 % of a layout; it rejects 23 of 2,000 fuzz layouts,
    // whose causes are to be fixed instead (maintainer, 2026-12-06).
    if validation == Validation::Each || cfg!(debug_assertions) {
        validate::built(request.graph, request.options, &scene)?;
    }
    engine::measure(&scene, &mut metrics)?;
    // The base keeps the exchanges at shared nodes (they remove crossings);
    // the refinement adds the turn splits and the detour shortening.
    uncross::finish(request.graph, request.options, &mut scene, &mut metrics)?;
    // Uncrossing can move a crossing even when its
    // count stays the same. The selected trial reports the finished routes.
    attribution.with(|records| {
        packed.read(|components| {
            let routes = scene.edges.iter().map(|e| (e.id, e)).collect();
            for record in records.iter_mut().filter(|r| r.selected) {
                components[record.component].record(&routes, record);
            }
        })
    });
    Ok(LayoutResult::new(scene, metrics, diagnostics, feedback, attribution))
}
/// The narrowest packing aspect (across over along) that costs only its
/// area: components side by side like the ranks of one diagram.
const MIN_ASPECT: f64 = 1.6;
/// The widest packing aspect that costs only its area.
const MAX_ASPECT: f64 = 16.0;

/// The cost of a packing `across` wide and `along` long: its area, with a
/// packing narrower than [`MIN_ASPECT`] or wider than [`MAX_ASPECT`] costed
/// as if stretched to that aspect.
fn packing_cost(across: f64, along: f64) -> f64 {
    across.max(MIN_ASPECT * along) * along.max(across / MAX_ASPECT)
}

/// The most bands an [`Outline`] has.
const MAX_BANDS: usize = 64;

/// A component's occupied area in the flow's frame (across, along), from
/// the start of its bounds: the bounds' extent and, per band along the
/// flow, the across interval its content covers (bands with equal
/// intervals merged).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Outline {
    pub(crate) extent: (f64, f64),
    pub(crate) bands: Vec<Rect>,
}

impl Outline {
    /// A component that fills its extent.
    pub(crate) fn full(across: f64, along: f64) -> Self {
        Self {
            extent: (across, along),
            bands: vec![Rect::new(0.0, 0.0, across, along)],
        }
    }

    /// `scene`'s outline (its bounds start at the origin), in bands of at
    /// least `min_band` along the flow, each part of its content inflated by
    /// the edge clearance as its bounds are.
    fn of(scene: &LayoutScene, options: &LayoutOptions, min_band: f64) -> Self {
        let (width, height) = (scene.bounds.width, scene.bounds.height);
        // A physical rectangle in the flow's frame, measured from where the
        // flow starts.
        let framed = |r: Rect| match options.direction {
            Direction::Down => r,
            Direction::Up => Rect::new(r.x, height - r.bottom(), r.width, r.height),
            Direction::Right => Rect::new(r.y, r.x, r.height, r.width),
            Direction::Left => Rect::new(r.y, width - r.right(), r.height, r.width),
        };
        let extent = framed(scene.bounds).size();
        let band = min_band.max(extent.height / MAX_BANDS as f64);
        if !(band > 0.0 && band.is_finite()) {
            return Self::full(extent.width, extent.height);
        }
        let count = (libm::ceil(extent.height / band) as usize).clamp(1, MAX_BANDS);
        let mut spans = vec![(f64::INFINITY, f64::NEG_INFINITY); count];
        let segments = scene.edges.iter().flat_map(|e| {
            e.points.windows(2).map(|w| {
                let (a, b) = (w[0], w[1]);
                Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
            })
        });
        // An edge's only point (the segments hold every other one).
        let points = scene.edges.iter().flat_map(|e| e.points.first()).map(|p| Rect::new(p.x, p.y, 0.0, 0.0));
        let parts = scene
            .nodes
            .iter()
            .map(|n| n.bounds)
            .chain(scene.groups.iter().map(|g| g.bounds))
            .chain(scene.labels.iter().map(|l| l.bounds))
            .chain(scene.terminal_labels.iter().map(|l| l.bounds))
            .chain(segments)
            .chain(points)
            .chain(scene.edges.iter().flat_map(|e| [e.source_marker, e.target_marker]).flatten());
        let index = |v: f64| (libm::floor(v / band).max(0.0) as usize).min(count - 1);
        for part in parts {
            let r = framed(part.inflate(options.edge_clearance));
            for span in &mut spans[index(r.y)..=index(r.bottom())] {
                *span = (span.0.min(r.x), span.1.max(r.right()));
            }
        }
        let mut bands: Vec<Rect> = Vec::new();
        for (k, &(lo, hi)) in spans.iter().enumerate() {
            if lo > hi {
                continue;
            }
            let start = k as f64 * band;
            let end = if k + 1 == count {
                extent.height
            } else {
                (start + band).min(extent.height)
            };
            match bands.last_mut() {
                Some(last) if (last.bottom() - start).abs() <= EPSILON && (last.x - lo).abs() <= EPSILON && (last.right() - hi).abs() <= EPSILON => {
                    last.height = end - last.y;
                }
                _ => bands.push(Rect::new(lo, start, hi - lo, end - start)),
            }
        }
        if bands.is_empty() {
            return Self::full(extent.width, extent.height);
        }
        Self {
            extent: (extent.width, extent.height),
            bands,
        }
    }
}

/// Positions (across, along) in the flow's frame for components of the
/// given outlines, `across_gap` apart side by side and `along_gap` one
/// after the other: the largest first (declaration order breaks ties), each
/// at the corner of a placed one's band (beside it at its start along the
/// flow, or after it) that keeps the packing cheapest ([`packing_cost`];
/// then the smallest bounding box, so a component fills free space inside
/// the packing before widening it; then nearest the start of the flow, then
/// of the cross axis). A component is placed by its bounding box but
/// occupies only its bands: a later one may sit in the free space beside a
/// placed one's narrower bands. Components at the same position along the
/// flow start their first layers together.
///
/// The filling is greedy: it is taken only when it ends no costlier
/// ([`packing_cost`]) and no larger than the plain packing of bounding boxes
/// (each nearest the start of the flow among the cheapest corners).
///
/// A corner where even the narrowest and shortest of the components still
/// to place would collide is dropped: none of them fits there. Placed bands
/// sit in a [`Grid`], so a collision test reads a few cells.
pub(crate) fn pack(outlines: &[Outline], across_gap: f64, along_gap: f64) -> Vec<(f64, f64)> {
    let work = &mut PackWork::default();
    let filled = pack_counted(outlines, across_gap, along_gap, true, work);
    let boxes: Vec<_> = outlines.iter().map(|o| Outline::full(o.extent.0, o.extent.1)).collect();
    let plain = pack_counted(&boxes, across_gap, along_gap, false, work);
    let cost = |positions: &[(f64, f64)]| {
        let (across, along) = positions
            .iter()
            .zip(outlines)
            .fold((0.0f64, 0.0f64), |(a, l), (&(x, y), o)| (a.max(x + o.extent.0), l.max(y + o.extent.1)));
        (packing_cost(across, along), across * along)
    };
    let (f, p) = (cost(&filled), cost(&plain));
    if f.0 <= p.0 && f.1 <= p.1 { filled } else { plain }
}

/// The work [`pack`] did: corners scored (each placement scores every
/// open corner) and placed rectangles tested for collision.
#[derive(Default, Debug)]
pub(crate) struct PackWork {
    pub(crate) corners: usize,
    pub(crate) tests: usize,
}

/// One packing of [`pack`], counting its work: with `fill`, the smallest
/// bounding box breaks ties of the cost before the position.
pub(crate) fn pack_counted(outlines: &[Outline], across_gap: f64, along_gap: f64, fill: bool, work: &mut PackWork) -> Vec<(f64, f64)> {
    let extents: Vec<_> = outlines.iter().map(|o| o.extent).collect();
    let mut order: Vec<usize> = (0..extents.len()).collect();
    order.sort_by(|&a, &b| {
        let area = |i: usize| extents[i].0 * extents[i].1;
        area(b).total_cmp(&area(a)).then(a.cmp(&b))
    });
    // The smallest extents among the components after each one in `order`.
    let mut rest = vec![(f64::INFINITY, f64::INFINITY); order.len()];
    for k in (0..order.len().saturating_sub(1)).rev() {
        let (w, h) = extents[order[k + 1]];
        rest[k] = (rest[k + 1].0.min(w), rest[k + 1].1.min(h));
    }
    // A rectangle with half the gaps around it.
    let padded = |x: f64, y: f64, w: f64, h: f64| Rect::new(x - across_gap / 2.0, y - along_gap / 2.0, w + across_gap, h + along_gap);
    let mut grid = Grid::new(&extents, across_gap, along_gap);
    let mut positions = vec![(0.0, 0.0); extents.len()];
    let mut corners: Vec<(f64, f64)> = vec![(0.0, 0.0)];
    let (mut across_end, mut along_end) = (0.0f64, 0.0f64);
    let mut scored: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut placed: Vec<Rect> = Vec::new();
    for (k, &i) in order.iter().enumerate() {
        let (w, h) = extents[i];
        work.corners += corners.len();
        scored.clear();
        scored.extend(corners.iter().map(|&(x, y)| {
            let (across, along) = (across_end.max(x + w), along_end.max(y + h));
            let area = if fill { across * along } else { 0.0 };
            (packing_cost(across, along), area, x, y)
        }));
        scored.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(a.3.total_cmp(&b.3))
                .then(a.2.total_cmp(&b.2))
        });
        let &(_, _, x, y) = scored
            .iter()
            .find(|&&(_, _, x, y)| !grid.hits(padded(x, y, w, h), &mut work.tests))
            .expect("a corner past every placed component is free");
        placed.clear();
        placed.extend(outlines[i].bands.iter().map(|b| padded(x + b.x, y + b.y, b.width, b.height)));
        for &band in &placed {
            grid.insert(band);
        }
        positions[i] = (x, y);
        across_end = across_end.max(x + w);
        along_end = along_end.max(y + h);
        // Corners none of the components still to place fits at (overlap
        // only grows with a component's extents).
        let (min_w, min_h) = rest[k];
        if min_w.is_infinite() {
            break;
        }
        let probe = |(cx, cy): (f64, f64)| padded(cx, cy, min_w, min_h);
        corners.retain(|&c| !placed.iter().any(|band| probe(c).overlaps(*band)));
        // The corners of its bounds and bands, each once.
        let bounds = Rect::new(0.0, 0.0, w, h);
        let start = corners.len();
        for b in std::iter::once(&bounds).chain(&outlines[i].bands) {
            let (bx, by) = (x + b.x, y + b.y);
            for corner in [(bx + b.width + across_gap, by), (bx, by + b.height + along_gap)] {
                if !corners[start..].contains(&corner) && !grid.hits(probe(corner), &mut work.tests) {
                    corners.push(corner);
                }
            }
        }
    }
    positions
}

/// Placed rectangles for collision tests: bucketed by uniform cells of the
/// median padded component's size; rectangles spanning more than
/// [`Grid::SPAN`] cells are kept apart and tested directly, and a query
/// spanning more tests every rectangle, so mixed sizes neither make the
/// cells crowded nor a rectangle's cells numerous.
struct Grid {
    cell: (f64, f64),
    cells: rustc_hash::FxHashMap<(i64, i64), Vec<u32>>,
    rects: Vec<Rect>,
    large: Vec<u32>,
}

impl Grid {
    /// The most cells a rectangle in the cells spans.
    const SPAN: i64 = 64;

    fn new(extents: &[(f64, f64)], across_gap: f64, along_gap: f64) -> Self {
        let median = |mut values: Vec<f64>| {
            values.sort_by(f64::total_cmp);
            values.get(values.len() / 2).copied().unwrap_or(1.0).max(1e-3)
        };
        Self {
            cell: (
                median(extents.iter().map(|e| e.0 + across_gap).collect()),
                median(extents.iter().map(|e| e.1 + along_gap).collect()),
            ),
            cells: rustc_hash::FxHashMap::default(),
            rects: Vec::with_capacity(extents.len()),
            large: Vec::new(),
        }
    }

    /// The cells `r` touches, or `None` past [`Self::SPAN`] cells.
    fn span(&self, r: Rect) -> Option<(std::ops::RangeInclusive<i64>, std::ops::RangeInclusive<i64>)> {
        let index = |v: f64, size: f64| libm::floor(v / size) as i64;
        let xs = index(r.x, self.cell.0)..=index(r.right(), self.cell.0);
        let ys = index(r.y, self.cell.1)..=index(r.bottom(), self.cell.1);
        let count = (xs.end() - xs.start() + 1).saturating_mul(ys.end() - ys.start() + 1);
        (count <= Self::SPAN).then_some((xs, ys))
    }

    fn insert(&mut self, r: Rect) {
        let id = self.rects.len() as u32;
        self.rects.push(r);
        match self.span(r) {
            Some((xs, ys)) => {
                for cx in xs {
                    for cy in ys.clone() {
                        self.cells.entry((cx, cy)).or_default().push(id);
                    }
                }
            }
            None => self.large.push(id),
        }
    }

    /// Whether `r` overlaps a placed rectangle; `tests` counts the
    /// rectangles tested.
    fn hits(&self, r: Rect, tests: &mut usize) -> bool {
        let mut test = |id: &u32| {
            *tests += 1;
            self.rects[*id as usize].overlaps(r)
        };
        let Some((xs, ys)) = self.span(r) else {
            return (0..self.rects.len() as u32).any(|id| test(&id));
        };
        self.large.iter().any(&mut test)
            || xs.into_iter().any(|cx| {
                ys.clone()
                    .any(|cy| self.cells.get(&(cx, cy)).is_some_and(|ids| ids.iter().any(&mut test)))
            })
    }
}

/// One component's layout; when it fails within its budget (an exhausted
/// search or budget, or a scene the validator rejects) and the budget allows
/// it (`WorkBudget::retry_relaxed`), once more with `relaxed_budget`.
/// The retry is marked `budget-relaxed` (with the first failure's code,
/// message, edge, scope and related diagnostics, such as engine invariant
/// failures): a success carries it among its
/// diagnostics, a failure (the retry's error) relates it.
/// Both attempts' work counts in the metrics, and both charge their search
/// expansions (`engine::layout_component`).
fn relaxing(request: LayoutRequest<'_>, hierarchy: &Hierarchy, validation: Validation) -> Result<(LayoutResult, usize), LayoutError> {
    let (first, work) = engine::layout_component(
        LayoutRequest {
            meter: request.meter.clone(),
            ..request
        },
        hierarchy,
        validation,
    );
    // A scene's failure retries whatever its kind (an input limit, or an
    // engine invariant of the scene: `validate::scene_failures`).
    let error = match first {
        Err(error @ (LayoutError::SearchExhausted(_) | LayoutError::BudgetExhausted(_) | LayoutError::InvalidGeometry(_)))
            if request.budget.retry_relaxed =>
        {
            error
        }
        Err(error) if request.budget.retry_relaxed && crate::validate::scene_failures(&error).is_some() => error,
        other => return other.map(|result| (result, work.searched)),
    };
    let budget = relaxed_budget(&request.budget, request.graph);
    let first = error
        .diagnostic()
        .cloned()
        .unwrap_or_else(|| Diagnostic::new("layout-failed", "The layout within the budget failed"));
    let relaxed = |outcome: &str| Diagnostic {
        code: "budget-relaxed".into(),
        message: format!("The layout within the budget failed ({}: {}); {outcome}", first.code, first.message),
        ..first.clone()
    };
    let (retry, retry_work) = engine::layout_component(LayoutRequest { budget, ..request }, hierarchy, validation);
    match retry {
        Ok(mut result) => {
            work.add_to(&mut result.metrics);
            result.diagnostics.push(relaxed("laid out with a relaxed budget"));
            Ok((result, work.searched.saturating_add(retry_work.searched)))
        }
        Err(mut retry) => {
            if let Some(d) = retry.diagnostic_mut() {
                d.relate([relaxed("the relaxed retry failed too")]);
            }
            Err(retry)
        }
    }
}
/// The budget of a component's relaxed retry: `WorkBudget::relaxed` with its
/// search expansions resolved for the component (the relaxed per-connector
/// allowance included) before the per-connector field is cleared, as the
/// component's own share was.
fn relaxed_budget(budget: &WorkBudget, graph: &MeasuredGraph) -> WorkBudget {
    let mut relaxed = budget.relaxed();
    relaxed.search_expansions = relaxed.expansions_for(graph);
    relaxed.search_expansions_per_edge = 0;
    relaxed
}
/// A component's search expansions: what the components before it left,
/// but never less than its own per-connector allowance.
fn component_budget(remaining: usize, per_edge: usize, visible: usize) -> usize {
    remaining.max(per_edge.saturating_mul(visible))
}
/// Component slots in declaration order. Splitting and grid validation
/// use the same partition of the semantic endpoints.
pub(crate) struct ComponentIds {
    index: BTreeMap<Endpoint, usize>,
    slots: Vec<usize>,
    count: usize,
}

impl ComponentIds {
    pub(crate) fn of(&self, item: Endpoint) -> usize {
        self.slots[self.index[&item]]
    }
}

pub(crate) fn component_ids(sem: &SemanticGraph, lanes: bool) -> ComponentIds {
    let index: BTreeMap<_, _> = sem
        .nodes
        .iter()
        .map(|n| Endpoint::Node(n.id))
        .chain(sem.groups.iter().map(|g| Endpoint::Group(g.id)))
        .enumerate()
        .map(|(i, e)| (e, i))
        .collect();
    let mut parent: Vec<_> = (0..index.len()).collect();
    let mut join = |a: Endpoint, b: Endpoint| crate::flat::join(&mut parent, index[&a], index[&b]);
    for n in &sem.nodes {
        if let Some(p) = n.parent {
            join(Endpoint::Node(n.id), Endpoint::Group(p));
        }
    }
    for g in &sem.groups {
        if let Some(p) = g.parent {
            join(Endpoint::Group(g.id), Endpoint::Group(p));
        }
    }
    for e in &sem.edges {
        join(e.source, e.target);
    }
    if lanes {
        let mut top = sem.groups.iter().filter(|g| g.parent.is_none());
        if let Some(first) = top.next() {
            for g in top {
                join(Endpoint::Group(first.id), Endpoint::Group(g.id));
            }
        }
    }
    for c in &sem.rank_constraints {
        join(c.source, c.target);
    }
    for c in &sem.order_constraints {
        join(c.before, c.after);
    }
    for c in &sem.same_rank_constraints {
        join(c.first, c.second);
    }
    for c in &sem.align_constraints {
        join(c.first, c.second);
    }
    // A parent always precedes its descendants. Its slot is already known
    // when replacing the next parent index in declaration order.
    let mut count = 0;
    for i in 0..parent.len() {
        let r = parent[i];
        parent[i] = if r == i {
            let slot = count;
            count += 1;
            slot
        } else {
            parent[r]
        };
    }
    ComponentIds { index, slots: parent, count }
}

/// The components of `graph`; in lane mode the lanes hold one layout
/// together, so all of them form one component.
fn split(graph: &MeasuredGraph, ids: ComponentIds) -> Vec<MeasuredGraph> {
    if ids.count == 0 {
        return vec![graph.clone()];
    }
    let mut parts: Vec<_> = (0..ids.count).map(|_| MeasuredGraph::default()).collect();
    let sem = &graph.semantic;
    let mut edge_slot = rustc_hash::FxHashMap::default();
    for n in &sem.nodes {
        parts[ids.of(Endpoint::Node(n.id))].semantic.nodes.push(n.clone());
    }
    for g in &sem.groups {
        parts[ids.of(Endpoint::Group(g.id))].semantic.groups.push(g.clone());
    }
    for e in &sem.edges {
        let k = ids.of(e.source);
        edge_slot.entry(e.id).or_insert(k);
        parts[k].semantic.edges.push(e.clone());
    }
    for c in &sem.rank_constraints {
        parts[ids.of(c.source)].semantic.rank_constraints.push(c.clone());
    }
    for c in &sem.order_constraints {
        parts[ids.of(c.before)].semantic.order_constraints.push(c.clone());
    }
    for c in &sem.same_rank_constraints {
        parts[ids.of(c.first)].semantic.same_rank_constraints.push(c.clone());
    }
    for c in &sem.align_constraints {
        parts[ids.of(c.first)].semantic.align_constraints.push(*c);
    }
    for m in &graph.nodes {
        if let Some(&i) = ids.index.get(&Endpoint::Node(m.id)) {
            parts[ids.slots[i]].nodes.push(m.clone());
        }
    }
    for m in &graph.groups {
        if let Some(&i) = ids.index.get(&Endpoint::Group(m.id)) {
            parts[ids.slots[i]].groups.push(m.clone());
        }
    }
    for m in &graph.edges {
        if let Some(&k) = edge_slot.get(&m.id) {
            parts[k].edges.push(m.clone());
        }
    }
    parts
}
fn remap(scene: &mut LayoutScene, from: &Hierarchy, to: &Hierarchy) {
    for label in &mut scene.labels {
        label.scope = to.scope(from[label.scope].group);
    }
    // A portal's ordinal among its edge's portals (the first of an id).
    let mut counts = rustc_hash::FxHashMap::default();
    let ordinals = validate::first(from.portals.iter().map(|p| {
        let count = counts.entry(p.edge).or_insert(0usize);
        *count += 1;
        ((p.edge, p.id), *count - 1)
    }));
    let mut targets = rustc_hash::FxHashMap::<_, Vec<_>>::default();
    for p in &to.portals {
        targets.entry(p.edge).or_default().push(p.id);
    }
    for portal in &mut scene.portals {
        let ordinal = ordinals[&(portal.edge, portal.id)];
        portal.id = targets[&portal.edge][ordinal];
    }
}
pub(crate) fn content_bounds(scene: &LayoutScene) -> Rect {
    let mut bounds = None;
    for r in scene
        .nodes
        .iter()
        .map(|n| n.bounds)
        .chain(scene.groups.iter().map(|g| g.bounds))
        .chain(scene.labels.iter().map(|l| l.bounds))
        .chain(scene.terminal_labels.iter().map(|l| l.bounds))
        .chain(scene.edges.iter().flat_map(|e| e.points.iter().map(|p| Rect::new(p.x, p.y, 0.0, 0.0))))
        .chain(scene.edges.iter().flat_map(|e| [e.source_marker, e.target_marker]).flatten())
    {
        bounds = Some(bounds.map_or(r, |b: Rect| b.union(r)));
    }
    bounds.unwrap_or_default()
}
pub(crate) fn translate(scene: &mut LayoutScene, offset: Point) {
    for_each_geometry(scene, |r| *r = r.translated(offset), |p| *p = p.translated(offset));
}
/// Apply `rect` to every rectangle and `point` to every point of `scene`.
pub(crate) fn for_each_geometry(scene: &mut LayoutScene, rect: impl Fn(&mut Rect), point: impl Fn(&mut Point)) {
    rect(&mut scene.bounds);
    for n in &mut scene.nodes {
        rect(&mut n.bounds);
        rect(&mut n.outline);
    }
    for g in &mut scene.groups {
        rect(&mut g.bounds);
        if let Some(title) = &mut g.title {
            rect(title);
        }
    }
    for e in &mut scene.edges {
        for p in &mut e.points {
            point(p);
        }
        for marker in [&mut e.source_marker, &mut e.target_marker].into_iter().flatten() {
            rect(marker);
        }
    }
    for l in &mut scene.labels {
        rect(&mut l.bounds);
    }
    for l in &mut scene.terminal_labels {
        rect(&mut l.bounds);
    }
    for p in &mut scene.portals {
        point(&mut p.position);
    }
}

/// Move `d`'s scope, and its related diagnostics' (a relaxed retry relates
/// the first failure's), from a component's hierarchy `from` to the full
/// graph's `to`.
fn remap_diagnostic(d: &mut Diagnostic, from: &Hierarchy, to: &Hierarchy) {
    d.scope = d.scope.map(|s| to.scope(from[s].group));
    for r in d.related.iter_mut().flat_map(|r| r.iter_mut()) {
        remap_diagnostic(r, from, to);
    }
}

fn remap_error(error: LayoutError, from: &Hierarchy, to: &Hierarchy) -> LayoutError {
    let remap = |mut d| {
        remap_diagnostic(&mut d, from, to);
        d
    };
    match error {
        LayoutError::InvalidInput(ds) => LayoutError::InvalidInput(ds.into_iter().map(remap).collect()),
        LayoutError::InvalidGeometry(ds) => LayoutError::InvalidGeometry(ds.into_iter().map(remap).collect()),
        LayoutError::ConstraintConflict(d) => LayoutError::ConstraintConflict(remap(d)),
        LayoutError::SearchExhausted(d) => LayoutError::SearchExhausted(remap(d)),
        LayoutError::BudgetExhausted(d) => LayoutError::BudgetExhausted(remap(d)),
        LayoutError::Internal(d) => LayoutError::Internal(remap(d)),
        LayoutError::WorkLimit(d) => LayoutError::WorkLimit(remap(d)),
    }
}

fn declaration_displacement(h: &Hierarchy, scene: &LayoutScene) -> usize {
    let nodes = validate::first(scene.nodes.iter().map(|n| (n.id, n)));
    let groups = validate::first(scene.groups.iter().map(|g| (g.id, g)));
    let mut total = 0;
    for scope in &h.scopes {
        let mut ranks = BTreeMap::<i64, Vec<usize>>::new();
        for child in &scope.children {
            let (rank, order) = match child {
                Endpoint::Node(id) => {
                    let n = nodes[id];
                    (n.rank, n.order)
                }
                Endpoint::Group(id) => {
                    let g = groups[id];
                    (g.rank, g.order)
                }
            };
            ranks.entry(rank).or_default().push(order);
        }
        for positions in ranks.values() {
            let mut ordered: Vec<_> = positions.iter().enumerate().collect();
            ordered.sort_by_key(|(_, order)| *order);
            total += ordered
                .iter()
                .enumerate()
                .map(|(now, (original, _))| now.abs_diff(*original))
                .sum::<usize>();
        }
    }
    total
}
#[cfg(test)]
mod remap_tests;

#[cfg(test)]
mod budget_tests;

#[cfg(test)]
mod pack_tests;

#[cfg(test)]
mod split_tests;

#[cfg(test)]
mod deferral_tests;

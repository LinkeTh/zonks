//! Validation is independent of heuristic scores and is required for every success.
//!
//! [`scene`] checks any scene (the engine's, a deserialized one, a renderer's) and
//! fails with `LayoutError::InvalidGeometry`. For a scene the engine built,
//! [`built`] tells the two kinds of failed check apart ([`check_kind`]):
//!
//! | Kind | Checks | Error |
//! |---|---|---|
//! | Engine invariant | `coverage`, `portal-coverage`, `label-coverage`, `terminal-label-coverage` (the scene's identities), `grid-cell` (integer cell uniqueness), `title-measurement` (a copied measurement), `nonfinite` (bounds within `MAX_EXTENT`) | `Internal`: no valid input can fail them |
//! | Input limit | every other check: each compares geometry within `EPSILON`, containment or clearance, which extreme valid measurements (tiny or hair-thin boxes, groups without padding, crowded places) can fail | `InvalidGeometry`, an expected failure |
//!
//! An `Internal` from [`built`] relates the scene's failures in the
//! validator's order, and the engine repairs and retries after it as after
//! `InvalidGeometry` ([`scene_failures`]): only the reported kind differs, so
//! a misclassified check cannot change a layout. A candidate's invariant
//! failure is kept like a solve's (`Selection::invariant_failed`: debug
//! builds fail); one of the assembled multi-component scene is returned
//! from `layout` as is.
use crate::{diagnostics::*, model::*};
use std::collections::{BTreeMap, BTreeSet};

mod boxes;
mod grid;
mod lookup;
mod routes;
mod sides;
mod terminals;

pub(crate) use boxes::Boxes;
pub(crate) use lookup::{Area, Extent, Labels, Lines, first, same_coordinate, span_ends};
use routes::{common_run, crowded_ends, flat_docking, same_marker, shares_terminal};

/// The largest conservative layout extent `input` accepts (see there).
pub const MAX_EXTENT: f64 = 1e7;
/// The smallest edge clearance the validator can distinguish from `EPSILON`.
pub const MIN_CLEARANCE: f64 = 1e3 * crate::geometry::EPSILON;

/// What a failed check of [`scene`] means when the engine built the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckKind {
    /// A limit of the input: extreme valid measurements (tiny or thin
    /// boxes, groups without padding, crowded places) can leave no scene
    /// that passes it, so the failure is expected and explicit
    /// (`LayoutError::InvalidGeometry`; the engine tries other candidates
    /// and repairs).
    InputLimit,
    /// An engine invariant: no valid input fails it (the scene's
    /// identities, copied measurements, finite bounds), so
    /// the failure is a bug (`LayoutError::Internal`).
    Invariant,
}

/// The checks of [`scene`] that are engine invariants; every other check is
/// a limit of the input. Checks that compare geometry are limits: valid
/// inputs reach each of them (two sibling groups without padding and a
/// loop label `node-overlap`, a 1e-8 wide label `label-carrier`, 1e-10
/// nodes `docking`). On the fuzz seeds only `route-marker`,
/// `shared-track`, `label-overlap` and `marker-node` fail on a candidate.
const INVARIANTS: &[&str] = &[
    "coverage",
    "grid-cell",
    "portal-coverage",
    "label-coverage",
    "terminal-label-coverage",
    "title-measurement",
    "nonfinite",
];

/// What the failed check `code` of [`scene`] means for a scene the engine
/// built.
pub fn check_kind(code: &str) -> CheckKind {
    if INVARIANTS.contains(&code) {
        CheckKind::Invariant
    } else {
        CheckKind::InputLimit
    }
}

/// The scene failures behind `error`, in the validator's order: an
/// `InvalidGeometry`'s, or those an invariant failure of [`built`] relates.
/// The engine's repairs and retries read them for both, so the two differ
/// only in the reported kind.
pub(crate) fn scene_failures(error: &LayoutError) -> Option<&[Diagnostic]> {
    match error {
        LayoutError::InvalidGeometry(ds) => Some(ds),
        LayoutError::Internal(d) if check_kind(&d.code) == CheckKind::Invariant => Some(d.related()).filter(|ds| !ds.is_empty()),
        _ => None,
    }
}

/// [`scene`] for a scene the engine built: a failed engine invariant is
/// `LayoutError::Internal` (its first violation, relating every failure of
/// the scene in the validator's order, itself included:
/// [`scene_failures`]); input limits stay `InvalidGeometry`. A scene from
/// elsewhere (a deserialized one, a renderer's) goes through [`scene`].
pub(crate) fn built(graph: &MeasuredGraph, options: &LayoutOptions, built: &LayoutScene) -> Result<(), LayoutError> {
    scene(graph, options, built).map_err(|error| match error {
        LayoutError::InvalidGeometry(ds) => match ds.iter().find(|d| check_kind(&d.code) == CheckKind::Invariant) {
            Some(first) => {
                let mut first = first.clone();
                first.relate(ds);
                LayoutError::Internal(first)
            }
            None => LayoutError::InvalidGeometry(ds),
        },
        other => other,
    })
}

/// [`built`]'s `shared-track` check alone: a scene taken as valid
/// (`components::Validation::Deferred`) still fails on a shared track as
/// [`built`] would, so the grid's retry (`Repairs::protect_stubs`) runs in
/// every build, not only where every check runs.
pub(crate) fn tracks(graph: &MeasuredGraph, options: &LayoutOptions, scene: &LayoutScene) -> Result<(), LayoutError> {
    let pairs = shared_tracks(graph, &scene.edges);
    if pairs.is_empty() {
        return Ok(());
    }
    // The owning scopes (the repair's) only for a failure.
    let hierarchy = crate::hierarchy::Hierarchy::build_checked(graph, options)?;
    let owners = first(hierarchy.edges.iter().map(|e| (e.edge, e.owner)));
    let failures = pairs.into_iter().map(|(a, b)| {
        let (a, b) = (&scene.edges[a], &scene.edges[b]);
        let mut d = Diagnostic::new("shared-track", shared_track(a, b));
        d.edge = Some(a.id);
        d.scope = owners.get(&a.id).copied();
        d
    });
    Err(LayoutError::InvalidGeometry(failures.collect()))
}
fn shared_track(a: &EdgeRoute, b: &EdgeRoute) -> String {
    format!("Edges {:?} and {:?} share a routing track", a.id, b.id)
}

/// The pairs of routes `(a, b)`, `a < b` in `edges`' order, that share a
/// routing track beyond a merged port's common trunk (`shared-track`).
fn shared_tracks(graph: &MeasuredGraph, edges: &[EdgeRoute]) -> Vec<(usize, usize)> {
    use crate::geometry::EPSILON;
    // Every segment, found by the line it runs on.
    let segments: Vec<_> = edges
        .iter()
        .enumerate()
        .flat_map(|(j, e)| e.points.windows(2).enumerate().map(move |(q, w)| (j, q, w[0], w[1])))
        .collect();
    let lines = Lines::new(segments.iter().map(|s| (s.2, s.3)));
    let mut pairs = vec![];
    for (i, a) in edges.iter().enumerate() {
        // The nonzero shared lengths with later routes, summed per route in
        // segment order as a sum over all segment pairs would add them.
        let mut terms = vec![];
        for (p, w) in a.points.windows(2).enumerate() {
            for s in lines.near(w[0], w[1]) {
                let (j, q, c, d) = segments[s];
                let length = crate::route::shared_length(w[0], w[1], c, d);
                if j > i && length > 0.0 {
                    terms.push((j, p, q, length));
                }
            }
        }
        terms.sort_by_key(|t| (t.0, t.1, t.2));
        for run in terms.chunk_by(|x, y| x.0 == y.0) {
            let b = &edges[run[0].0];
            let shared = run.iter().fold(0.0, |sum, t| sum + t.3);
            if shared <= EPSILON {
                continue;
            }
            // Only a merged port's common trunk may be shared: the prefix
            // from a shared source dock or the suffix into a shared target dock.
            let mut allowed = 0.0;
            if shares_terminal(graph, a, b, true) {
                allowed += common_run(&a.points, &b.points);
            }
            if shares_terminal(graph, a, b, false) {
                let ra: Vec<_> = a.points.iter().rev().copied().collect();
                let rb: Vec<_> = b.points.iter().rev().copied().collect();
                allowed += common_run(&ra, &rb);
            }
            if shared > allowed + EPSILON * 10.0 {
                pairs.push((i, run[0].0));
            }
        }
    }
    pairs
}

pub fn input(graph: &MeasuredGraph, options: &LayoutOptions) -> Result<(), LayoutError> {
    let mut issues = Vec::new();
    let mut issue = |s: String| issues.push(Diagnostic::new("invalid-input", s));
    let sem = &graph.semantic;
    let node_ids: BTreeSet<_> = sem.nodes.iter().map(|n| n.id).collect();
    let group_ids: BTreeSet<_> = sem.groups.iter().map(|g| g.id).collect();
    let edge_ids: BTreeSet<_> = sem.edges.iter().map(|e| e.id).collect();
    if node_ids.len() != sem.nodes.len() || group_ids.len() != sem.groups.len() || edge_ids.len() != sem.edges.len() {
        issue("Duplicate semantic identity".into());
    }
    for n in &sem.nodes {
        if n.parent.is_some_and(|g| !group_ids.contains(&g)) {
            issue(format!("Unknown parent for {:?}", n.id));
        }
    }
    // Parents by identity (first match wins, as a scan would find it).
    let group_parent = first(sem.groups.iter().map(|g| (g.id, g.parent)));
    let node_parent = first(sem.nodes.iter().map(|n| (n.id, n.parent)));
    containment_cycles(&sem.groups, &group_parent, &mut issue);
    let exists = |e: Endpoint| match e {
        Endpoint::Node(n) => node_ids.contains(&n),
        Endpoint::Group(g) => group_ids.contains(&g),
    };
    for e in &sem.edges {
        if !exists(e.source) || !exists(e.target) {
            issue(format!("Unknown endpoint on {:?}", e.id));
        }
        if options.placement.is_grid() && e.min_span > 1 {
            issue(format!("Minimum rank spans require layered placement on {:?}", e.id));
        }
        if e.min_span == 0 || e.weight == 0 {
            issue(format!("Span and weight must be positive on {:?}", e.id));
        }
    }
    if options.placement != Placement::Cells && !sem.cells.is_empty() {
        issue("Cells require cell placement".into());
    }
    match options.placement {
        Placement::Grid => {
            if options.lanes || !sem.rank_constraints.is_empty() || !sem.order_constraints.is_empty() || !sem.same_rank_constraints.is_empty() {
                issue("Grid placement requires grid alignments instead of layered constraints or lanes".into());
            }
            for hint in &sem.align_constraints {
                if ![hint.first, hint.second]
                    .iter()
                    .all(|e| matches!(e, Endpoint::Node(id) if node_ids.contains(id)))
                {
                    issue(format!("Grid alignment members must be declared nodes: {hint:?}"));
                }
            }
        }
        Placement::Cells => {
            if options.lanes
                || !sem.rank_constraints.is_empty()
                || !sem.order_constraints.is_empty()
                || !sem.same_rank_constraints.is_empty()
                || !sem.align_constraints.is_empty()
            {
                issue("Cell placement requires cells instead of layered constraints, grid alignments or lanes".into());
            }
            cells(sem, &node_ids, &group_ids, &mut issue);
        }
        Placement::Layered if !sem.align_constraints.is_empty() => {
            issue("Row and column alignments require grid placement".into());
        }
        Placement::Layered => {}
    }
    let parent = |e: Endpoint| match e {
        Endpoint::Node(id) => node_parent.get(&id).copied().flatten(),
        Endpoint::Group(id) => group_parent.get(&id).copied().flatten(),
    };
    for (a, b) in sem
        .rank_constraints
        .iter()
        .map(|c| (c.source, c.target))
        .chain(sem.order_constraints.iter().map(|c| (c.before, c.after)))
    {
        if !exists(a) || !exists(b) || parent(a) != parent(b) {
            issue(format!("Constraint endpoints {a:?}, {b:?} must be immediate children of the same scope"));
        }
    }
    if sem.rank_constraints.iter().any(|c| c.min_span == 0) {
        issue("Hard rank spans must be positive".into());
    }
    for c in &sem.same_rank_constraints {
        let (a, b) = (c.first, c.second);
        if !matches!(a, Endpoint::Node(_)) || !matches!(b, Endpoint::Node(_)) || a == b || !exists(a) || !exists(b) || parent(a) != parent(b) {
            issue(format!("Same-rank constraint endpoints {a:?}, {b:?} must be distinct sibling nodes"));
        }
    }
    if !sem.same_rank_constraints.is_empty() {
        let same_rank = crate::flat::SameRank::new(sem);
        for e in sem.edges.iter().filter(|e| e.visible) {
            if same_rank.same(e.source, e.target)
                && !sem
                    .order_constraints
                    .iter()
                    .any(|c| (c.before, c.after) == (e.source, e.target) || (c.before, c.after) == (e.target, e.source))
            {
                issue(format!("The flat edge {:?} needs an order constraint between its ends", e.id));
            }
            if same_rank.same(e.source, e.target)
                && graph
                    .edges
                    .iter()
                    .any(|m| m.id == e.id && (m.label.is_some() || m.source_label.is_some() || m.target_label.is_some()))
            {
                issue(format!("The flat edge {:?} cannot have labels", e.id));
            }
        }
    }
    if options.lanes {
        lane_input(sem, &mut issue);
    }
    if let Some(diagnostic) = order_cycle(sem) {
        return Err(LayoutError::ConstraintConflict(diagnostic));
    }
    let measured_nodes: BTreeSet<_> = graph.nodes.iter().map(|n| n.id).collect();
    let measured_groups: BTreeSet<_> = graph.groups.iter().map(|g| g.id).collect();
    let measured_edges: BTreeSet<_> = graph.edges.iter().map(|e| e.id).collect();
    if node_ids != measured_nodes
        || graph.nodes.len() != node_ids.len()
        || group_ids != measured_groups
        || graph.groups.len() != group_ids.len()
        || edge_ids != measured_edges
        || graph.edges.len() != edge_ids.len()
    {
        issue("Measurements must correspond one-to-one to semantic objects".into());
    }
    measurement_issues(graph, &mut issue);
    terminals::input(graph, &mut issue);
    sides::input(graph, options.placement, &mut issue);
    let c = options.cells;
    let values = [
        options.node_spacing,
        options.rank_spacing,
        options.edge_clearance,
        options.component_spacing,
        c.row_gap,
        c.column_gap,
        c.cell_gap,
        c.container_padding,
        c.title_gap,
    ];
    if values.iter().any(|v| !v.is_finite() || *v < 0.0) || options.edge_clearance <= 0.0 {
        issue("Options must be finite and nonnegative; edge clearance must be positive".into());
    } else if options.edge_clearance < MIN_CLEARANCE {
        issue(format!(
            "Edge clearance below {MIN_CLEARANCE} cannot be checked at the geometric tolerance"
        ));
    }
    // Every comparison uses the absolute tolerance `EPSILON`: coordinates
    // must stay well inside the range where it exceeds the f64 spacing.
    // A conservative bound of the layout's extent (everything stacked in one
    // row and one column) keeps them there.
    let extent = layout_extent(graph, options);
    if extent.is_nan() || extent > MAX_EXTENT {
        let mut diagnostic = Diagnostic::new(
            "invalid-input",
            format!("Measured dimensions, spacing and spans exceed the supported layout extent {MAX_EXTENT}"),
        );
        let unit = options.rank_spacing + options.edge_clearance * 4.0;
        if let Some(edge) = sem.edges.iter().filter(|e| e.min_span > 1).find(|e| {
            let span = f64::from(e.min_span);
            span * unit > MAX_EXTENT || extent - (span - 1.0) * unit <= MAX_EXTENT
        }) {
            diagnostic.edge = Some(edge.id);
            diagnostic.provenance = edge.source_span.clone();
            diagnostic
                .message
                .push_str(&format!(" (minimum span {} on {:?})", edge.min_span, edge.id));
        }
        issues.push(diagnostic);
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(LayoutError::InvalidInput(issues))
    }
}

/// Reports containment cycles and unknown parents along each group's chain
/// of parents. A chain that reached the root once is clean from every group
/// on it.
fn containment_cycles(groups: &[Group], group_parent: &rustc_hash::FxHashMap<GroupId, Option<GroupId>>, issue: &mut impl FnMut(String)) {
    let mut clean = BTreeSet::new();
    for g in groups {
        let mut visited = BTreeSet::new();
        let mut current = Some(g.id);
        while let Some(id) = current {
            if clean.contains(&id) {
                current = None;
                break;
            }
            if !visited.insert(id) {
                issue(format!("Containment cycle at {id:?}"));
                break;
            }
            match group_parent.get(&id) {
                Some(&parent) => current = parent,
                None => {
                    issue(format!("Unknown parent {id:?}"));
                    break;
                }
            }
        }
        if current.is_none() {
            clean.extend(visited);
        }
    }
}

/// The diagnostic of a contradictory hard ordering, if any: removes the items
/// without a remaining predecessor until none is left or every remaining one
/// has one (on or after a cycle; which items remain does not depend on the
/// removal order).
fn order_cycle(sem: &SemanticGraph) -> Option<Diagnostic> {
    let mut incoming = std::collections::BTreeMap::<Endpoint, usize>::new();
    let mut successors = std::collections::BTreeMap::<Endpoint, Vec<Endpoint>>::new();
    for c in &sem.order_constraints {
        incoming.entry(c.before).or_default();
        *incoming.entry(c.after).or_default() += 1;
        successors.entry(c.before).or_default().push(c.after);
    }
    let mut free: Vec<_> = incoming.iter().filter(|(_, n)| **n == 0).map(|(v, _)| *v).collect();
    let mut remaining: BTreeSet<_> = incoming.keys().copied().collect();
    while let Some(v) = free.pop() {
        remaining.remove(&v);
        for after in successors.get(&v).into_iter().flatten() {
            let n = incoming.get_mut(after).unwrap();
            *n -= 1;
            if *n == 0 {
                free.push(*after);
            }
        }
    }
    if remaining.is_empty() {
        return None;
    }
    let mut diagnostic = Diagnostic::new("hard-order-cycle", "Contradictory hard ordering constraints");
    diagnostic.provenance = sem
        .order_constraints
        .iter()
        .find(|c| remaining.contains(&c.before))
        .and_then(|c| c.provenance.clone());
    Some(diagnostic)
}

/// Reports invalid node outlines and dimensions, group dimensions and edge
/// measurements.
fn measurement_issues(graph: &MeasuredGraph, issue: &mut impl FnMut(String)) {
    for n in &graph.nodes {
        match &n.shape {
            Shape::CaptionedRectangle { body_top, body_bottom }
                if !(0.0..=1.0).contains(body_top) || !(0.0..=1.0).contains(body_bottom) || body_top >= body_bottom =>
            {
                issue(format!("Invalid captioned rectangle body for {:?}", n.id))
            }
            Shape::Polygon(points)
                if points.len() < 3
                    || points
                        .iter()
                        .any(|p| !p.x.is_finite() || !p.y.is_finite() || !(0.0..=1.0).contains(&p.x) || !(0.0..=1.0).contains(&p.y)) =>
            {
                issue(format!("Invalid normalized polygon for {:?}", n.id))
            }
            Shape::Cylinder { depth } | Shape::HorizontalCylinder { depth } if !depth.is_finite() || *depth <= 0.0 || *depth > 0.5 => {
                issue(format!("Invalid cylinder depth for {:?}", n.id))
            }
            _ => {}
        }
        if !n.size.valid() || !n.margins.valid() {
            issue(format!("Invalid node dimensions for {:?}", n.id));
        }
    }
    for g in &graph.groups {
        if !g.padding.valid() || g.title.is_some_and(|s| !s.valid()) {
            issue(format!("Invalid group dimensions for {:?}", g.id));
        }
    }
    for e in &graph.edges {
        if e.label.is_some_and(|s| !s.valid())
            || [e.source_marker, e.target_marker]
                .iter()
                .any(|m| [m.width, m.length].iter().any(|v| !v.is_finite() || *v < 0.0))
        {
            issue(format!("Invalid edge measurements for {:?}", e.id));
        }
    }
}

/// A conservative bound of the layout's extent: everything stacked in one row
/// and one column.
fn layout_extent(graph: &MeasuredGraph, options: &LayoutOptions) -> f64 {
    let sem = &graph.semantic;
    let c = options.cells;
    // Each cell item adds at most its gaps and a group's insets.
    let cells = if options.placement == Placement::Cells {
        c.row_gap + c.column_gap + c.cell_gap + c.title_gap + 2.0 * (c.container_padding + crate::scope::grid::GROUP_GUTTER)
    } else {
        0.0
    };
    let spacing = options.node_spacing + options.rank_spacing + options.component_spacing + options.edge_clearance * 4.0 + cells;
    let insets = |i: crate::geometry::Insets| i.top + i.right + i.bottom + i.left;
    graph
        .nodes
        .iter()
        .map(|n| n.size.width + n.size.height + insets(n.margins) + spacing)
        .chain(
            graph
                .groups
                .iter()
                .map(|g| insets(g.padding) + g.title.map_or(0.0, |t| t.width + t.height) + spacing),
        )
        .chain(graph.edges.iter().map(|e| {
            e.label.map_or(0.0, |s| s.width + s.height)
                + terminals::extent(e)
                + [e.source_marker, e.target_marker].iter().map(|m| m.length + m.width).sum::<f64>()
                + spacing
        }))
        .chain(
            sem.edges
                .iter()
                .map(|e| f64::from(e.min_span) * (options.rank_spacing + options.edge_clearance * 4.0)),
        )
        .chain(
            sem.rank_constraints
                .iter()
                .map(|c| f64::from(c.min_span) * (options.rank_spacing + options.edge_clearance * 4.0)),
        )
        .sum()
}

/// Cell placement's input: one cell for every node and group.
fn cells(sem: &SemanticGraph, node_ids: &BTreeSet<NodeId>, group_ids: &BTreeSet<GroupId>, issue: &mut dyn FnMut(String)) {
    let mut seen = BTreeSet::new();
    for c in &sem.cells {
        let known = match c.item {
            Endpoint::Node(id) => node_ids.contains(&id),
            Endpoint::Group(id) => group_ids.contains(&id),
        };
        if !known || !seen.insert(c.item) {
            issue(format!("Unknown or repeated cell item {:?}", c.item));
        }
        let max = crate::scope::grid::MAX_COORDINATE;
        if [c.row, c.column].into_iter().flatten().any(|v| !(-max..=max).contains(&v)) {
            issue(format!("Cell coordinates of {:?} must be safe integers", c.item));
        }
    }
    let items = sem.nodes.len() + sem.groups.len();
    if seen.len() != items {
        issue("Cell placement needs a cell for every node and group".into());
    }
}

/// Lane mode's input: every top-level item is a lane (a group), and no edge
/// or constraint names a lane itself.
fn lane_input(sem: &SemanticGraph, issue: &mut dyn FnMut(String)) {
    for n in sem.nodes.iter().filter(|n| n.parent.is_none()) {
        issue(format!("{:?} lies outside every lane", n.id));
    }
    let lane = |e: Endpoint| {
        matches!(e, Endpoint::Group(g)
            if sem.groups.iter().any(|group| group.id == g && group.parent.is_none()))
    };
    for e in &sem.edges {
        if lane(e.source) || lane(e.target) {
            issue(format!("The edge {:?} ends on a lane", e.id));
        }
    }
    let constrained = sem
        .rank_constraints
        .iter()
        .flat_map(|c| [c.source, c.target])
        .chain(sem.order_constraints.iter().flat_map(|c| [c.before, c.after]))
        .chain(sem.same_rank_constraints.iter().flat_map(|c| [c.first, c.second]));
    for end in constrained.filter(|&e| lane(e)) {
        issue(format!("A constraint names the lane {end:?}"));
    }
}
/// Lane mode: the lanes are contiguous bands in declaration order across the
/// flow (each lane's box starts where the previous one ends), all spanning
/// the same extent along it. Containment in a lane is checked with every
/// group's (`Boxes::structure`).
fn lane_bands(hierarchy: &crate::hierarchy::Hierarchy, options: &LayoutOptions, scene: &LayoutScene, issue: &mut dyn FnMut(&str, String)) {
    use crate::geometry::EPSILON;
    let horizontal = options.direction.horizontal();
    /// A lane, its interval across the flow and its interval along it.
    type Band = (GroupId, (f64, f64), (f64, f64));
    let bands: Vec<Band> = hierarchy
        .lanes
        .iter()
        .filter_map(|&g| {
            let r = scene.groups.iter().find(|s| s.id == g)?.bounds;
            let (x, y) = ((r.x, r.right()), (r.y, r.bottom()));
            Some(if horizontal { (g, y, x) } else { (g, x, y) })
        })
        .collect();
    if bands.len() != hierarchy.lanes.len() {
        issue("lane-band", "A lane is missing from the scene".into());
        return;
    }
    for pair in bands.windows(2) {
        let ((a, across_a, along_a), (b, across_b, along_b)) = (pair[0], pair[1]);
        if (across_a.1 - across_b.0).abs() > EPSILON {
            issue("lane-band", format!("Lane {b:?} does not start where lane {a:?} ends"));
        }
        if (along_a.0 - along_b.0).abs() > EPSILON || (along_a.1 - along_b.1).abs() > EPSILON {
            issue("lane-band", format!("Lanes {a:?} and {b:?} span different extents along the flow"));
        }
    }
}
/// Check semantic coverage, containment, shape docking, labels, and painted bounds.
/// This validator can also be used to check deserialized scenes or renderer output.
pub fn scene(graph: &MeasuredGraph, options: &LayoutOptions, scene: &LayoutScene) -> Result<(), LayoutError> {
    use crate::{geometry::*, hierarchy::Hierarchy};
    input(graph, options)?;
    let mut errors = Vec::new();
    let context_edge = std::cell::Cell::new(None);
    let context_scope = std::cell::Cell::new(None);
    let mut issue = |code: &str, message: String| {
        let mut d = Diagnostic::new(code, message);
        d.edge = context_edge.get();
        d.scope = context_scope.get();
        errors.push(d);
    };
    if !lookup::covers(graph, scene) {
        return Err(LayoutError::InvalidGeometry(vec![Diagnostic::new(
            "coverage",
            "Scene identities do not match the semantic graph",
        )]));
    }
    let hierarchy = Hierarchy::build_checked(graph, options)?;
    // A scene lays out the sizes the layout grew its nodes to (`grow`, also
    // regrown where a side merged ports): checked against those, each
    // outline is its node's size, never below the measured one; a node that
    // does not grow (`NodeMeasurement::fixed_size`, architecture grids)
    // keeps its measured size exactly.
    let outlines: BTreeMap<NodeId, Size> = scene.nodes.iter().map(|n| (n.id, n.outline.size())).collect();
    let grown_size = |n: &NodeMeasurement| {
        outlines
            .get(&n.id)
            .copied()
            .filter(|s| !n.fixed_size && *s != n.size && s.width >= n.size.width - EPSILON && s.height >= n.size.height - EPSILON)
    };
    let grown = graph.nodes.iter().any(|n| grown_size(n).is_some()).then(|| {
        let mut grown = graph.clone();
        for n in &mut grown.nodes {
            if let Some(size) = grown_size(n) {
                n.size = size;
            }
        }
        grown
    });
    if let Some(grown) = &grown {
        input(grown, options)?;
    }
    let graph = grown.as_ref().unwrap_or(graph);
    let expected_portals: BTreeSet<_> = hierarchy.portals.iter().map(|p| (p.id, p.edge, p.group)).collect();
    let actual_portals: BTreeSet<_> = scene.portals.iter().map(|p| (p.id, p.edge, p.group)).collect();
    if expected_portals != actual_portals || actual_portals.len() != scene.portals.len() {
        return Err(LayoutError::InvalidGeometry(vec![Diagnostic::new(
            "portal-coverage",
            "Portal identities must correspond exactly to the scope plan",
        )]));
    }

    let boxes = Boxes::new(graph, options, scene);
    let scene_edges = first(scene.edges.iter().map(|e| (e.id, e)));
    let semantic_edges = first(graph.semantic.edges.iter().map(|e| (e.id, e)));
    let hierarchy_edges = first(hierarchy.edges.iter().map(|e| (e.edge, e)));
    if !scene.bounds.valid() {
        issue("nonfinite", "Invalid scene bounds".into());
    }
    boxes.structure(&hierarchy, scene.bounds, &mut issue);
    lane_bands(&hierarchy, options, scene, &mut issue);
    if options.placement == Placement::Grid {
        grid::scene(&graph.semantic, &hierarchy, &boxes, &mut issue);
    } else if options.placement == Placement::Layered {
        let same_rank = crate::flat::SameRank::new(&graph.semantic);
        for edge in &hierarchy.edges {
            if let Some((a, b, d, span)) = span_ends(&hierarchy, edge, &same_rank)
                && (boxes.placement(a).0.abs_diff(boxes.placement(b).0) < u64::from(span) || boxes.overlap_along(a, b, d))
            {
                context_edge.set(Some(edge.edge));
                context_scope.set(Some(hierarchy.layout_owner(edge)));
                issue(
                    "minimum-span",
                    format!("Minimum span {span} violated for {:?} between {a:?} and {b:?}", edge.edge),
                );
                context_edge.set(None);
                context_scope.set(None);
            }
        }
    }
    let expected_labels: BTreeSet<_> = graph.edges.iter().filter(|e| e.label.is_some()).map(|e| e.id).collect();
    let actual_labels: BTreeSet<_> = scene.labels.iter().map(|l| l.edge).collect();
    if expected_labels != actual_labels || actual_labels.len() != scene.labels.len() {
        issue("label-coverage", "Each measured edge label must appear once".into());
    }
    let labels = Labels::new(scene.labels.iter().collect(), options.edge_clearance);
    for (i, label) in scene.labels.iter().enumerate() {
        if !expected_labels.contains(&label.edge) {
            continue;
        }
        boxes.label(
            &hierarchy,
            hierarchy_edges[&label.edge].owner,
            &labels,
            i,
            scene_edges.get(&label.edge).copied(),
            scene.bounds,
            &mut issue,
        );
    }
    context_edge.set(None);
    context_scope.set(None);
    terminals::scene(graph, &hierarchy, options.edge_clearance, scene, &mut issue);
    for (edge, message) in flat_docking(graph, &hierarchy, scene) {
        context_edge.set(Some(edge));
        context_scope.set(hierarchy_edges.get(&edge).map(|e| e.owner));
        issue("flat-docking", message);
    }
    context_edge.set(None);
    context_scope.set(None);
    sides::scene(graph, &scene_edges, &boxes.nodes, &mut issue);
    let crowded = crowded_ends(graph, scene, options.edge_clearance);
    let open: BTreeSet<GroupId> = hierarchy.scopes.iter().filter(|s| s.open).filter_map(|s| s.group).collect();
    let mut portals = std::collections::BTreeMap::<EdgeId, Vec<(GroupId, Point)>>::new();
    for p in &scene.portals {
        portals.entry(p.edge).or_default().push((p.group, p.position));
    }
    // Every marker's clearance envelope, in route order (source first). A
    // crowded marker (another end docks beside it on the same side) keeps
    // no clearance margin: lines pass it, never enter it, and packed
    // neighbours narrow it.
    let mut envelopes = vec![];
    for (k, other) in scene.edges.iter().enumerate() {
        for (marker, source) in [(other.source_marker, true), (other.target_marker, false)] {
            let Some(marker) = marker else {
                continue;
            };
            let crowd = crowded.get(&(other.id, source)).copied();
            let margin = if crowd.is_some() { 0.0 } else { options.edge_clearance };
            // Its dock and the direction away from its node.
            let (dock, next) = if source {
                (other.points.first(), other.points.get(1))
            } else {
                (other.points.last(), other.points.iter().rev().nth(1))
            };
            let envelope = match (dock, next) {
                (Some(&d), Some(&n)) => crate::route::marker_envelope(marker, d, crate::route::delta(d, n), margin),
                _ => marker.inflate(margin),
            };
            // Packed neighbours lie within the arrowhead (`docks::packed_envelope`).
            let envelope = match (crowd, dock) {
                (Some((across_x, Some((below, above)))), Some(&d)) => {
                    let at = if across_x { d.x } else { d.y };
                    crate::docks::packed_envelope(envelope, d, [at - below, at + above], across_x)
                }
                _ => envelope,
            };
            envelopes.push((k, source, marker, envelope));
        }
    }
    let envelope_area = Area::new(envelopes.iter().map(|e| e.3).collect());
    for (i, route) in scene.edges.iter().enumerate() {
        context_edge.set(Some(route.id));
        context_scope.set(hierarchy_edges.get(&route.id).map(|e| e.owner));
        let edge = semantic_edges[&route.id];
        if !boxes.route_shape(route, edge, scene.bounds, &labels, &mut issue) {
            continue;
        }
        let mut entered = BTreeSet::new();
        for p in route.points.windows(2) {
            entered.extend(envelope_area.find(crate::spatial::segment_bounds(p[0], p[1]), |m| {
                envelopes[m].0 != i && envelopes[m].3.intersects_segment(p[0], p[1])
            }));
        }
        for m in entered {
            let (k, source, marker, _) = envelopes[m];
            let other = &scene.edges[k];
            // A merged port shares one dock, stub and identical marker.
            if shares_terminal(graph, route, other, source)
                && same_marker(if source { route.source_marker } else { route.target_marker }, Some(marker))
            {
                continue;
            }
            issue("route-marker", format!("Route {:?} enters marker clearance for {:?}", edge.id, other.id));
        }
        boxes.route_surroundings(
            route,
            edge,
            scene.bounds,
            &labels,
            portals.get(&edge.id).map_or(&[], Vec::as_slice),
            |g| open.contains(&g),
            &mut issue,
        );
    }
    for (a, b) in shared_tracks(graph, &scene.edges) {
        let (a, b) = (&scene.edges[a], &scene.edges[b]);
        context_edge.set(Some(a.id));
        context_scope.set(hierarchy_edges.get(&a.id).map(|e| e.owner));
        issue("shared-track", shared_track(a, b));
    }
    let scopes = first(hierarchy.scopes.iter().map(|s| (s.group, s.id)));
    let placements = first(scene.portals.iter().map(|x| ((x.id, x.edge, x.group), x)));
    for p in hierarchy.portals.iter().filter(|p| semantic_edges[&p.edge].visible) {
        context_edge.set(Some(p.edge));
        context_scope.set(Some(scopes[&Some(p.group)]));
        let Some(placement) = placements.get(&(p.id, p.edge, p.group)) else {
            issue("portal-coverage", format!("Missing portal {:?}", p.id));
            continue;
        };
        if options.placement.is_grid() {
            grid::portal(
                hierarchy_edges[&p.edge],
                semantic_edges[&p.edge],
                p,
                placement,
                scene_edges[&p.edge],
                &mut issue,
            );
        }
        boxes.portal(placement, p.kind, scene_edges[&p.edge], &mut issue);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(LayoutError::InvalidGeometry(errors))
    }
}

#[cfg(test)]
mod tests;

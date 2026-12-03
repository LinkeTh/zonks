//! Terminal labels (`EdgeMeasurement::source_label`/`target_label`): placed
//! after routing, beside their end's route, as close to the dock as the
//! scene leaves room.
//!
//! A label's first choice is beside the route's
//! first stretch from its dock, on the right of the direction leaving the
//! node (a class relation's `startLabelRight` and `endLabelLeft` both land
//! there), its near edge just past the node and its side clear of the end's
//! marker; then the other side, then further along the route, up to its
//! middle. Without room there, the nearest free spot around the first choice
//! on a grid (`step`). Every spot keeps clear (by the edge clearance) of
//! nodes, group borders and title bands, other labels, markers and other
//! routes, half that of its own route, and stays inside the edge's owning
//! group. The gaps at docks with terminal labels are reserved for them
//! (`spacing::plan`), so the first choice usually fits; a label without any
//! room fails the candidate (`terminal-label-room`, a space repair).
//! Candidates are generated lazily and each costs a check per obstacle it is
//! tested against, within `WorkBudget::terminal_label_checks` per label
//! (`terminal-label-budget` once spent).
use crate::{diagnostics::*, geometry::*, hierarchy::Hierarchy, model::*};
use rustc_hash::FxHashMap;

/// Steps of the fallback grid around the first choice, per direction.
const GRID_STEPS: i32 = 16;

/// Places the terminal labels of `scene` (routed, in declaration order).
pub(crate) fn place(
    graph: &MeasuredGraph,
    options: &LayoutOptions,
    budget: &WorkBudget,
    h: &Hierarchy,
    scene: &mut LayoutScene,
) -> Result<(), LayoutError> {
    scene.terminal_labels.clear();
    if graph.edges.iter().all(|e| e.source_label.is_none() && e.target_label.is_none()) {
        return Ok(());
    }
    let c = options.edge_clearance;
    // What `clear` compares a candidate with, besides the labels placed
    // before it: an upper bound, so the charge does not depend on where a
    // check stops.
    let obstacles = scene.nodes.len() + scene.groups.len() + scene.labels.len() + scene.edges.iter().map(|e| e.points.len() + 2).sum::<usize>();
    let mut placed: Vec<TerminalLabelPlacement> = Vec::new();
    let parents = parents(graph);
    // Inserted last to first, so a repeated id keeps its first entry.
    let plans: FxHashMap<EdgeId, _> = h.edges.iter().rev().map(|e| (e.edge, e)).collect();
    let node_parents: FxHashMap<NodeId, _> = graph.semantic.nodes.iter().rev().map(|n| (n.id, n.parent)).collect();
    for route in &scene.edges {
        let measured = graph.edge(route.id);
        for end in [EdgeEnd::Source, EdgeEnd::Target] {
            let Some(size) = measured.terminal_label(end) else {
                continue;
            };
            let marker = match end {
                EdgeEnd::Source => measured.source_marker,
                EdgeEnd::Target => measured.target_marker,
            };
            let scope = plans.get(&route.id).copied();
            let owner = scope.and_then(|e| h[e.owner].group);
            let semantic = graph
                .semantic_edge(route.id)
                .ok_or_else(|| internal(route.id, "terminal label of an unknown edge"))?;
            let endpoint = match end {
                EdgeEnd::Source => semantic.source,
                EdgeEnd::Target => semantic.target,
            };
            let groups = Groups {
                required: ancestors(&parents, owner),
                allowed: match endpoint {
                    Endpoint::Node(n) => ancestors(&parents, node_parents.get(&n).copied().flatten()),
                    Endpoint::Group(g) => ancestors(&parents, Some(g)),
                },
            };
            let mut points = route.points.clone();
            if end == EdgeEnd::Target {
                points.reverse();
            }
            let offset = marker.width / 2.0 + c;
            let Some(first) = along_candidates(&points, size, offset, c).next() else {
                return Err(internal(route.id, "terminal label on a route without length"));
            };
            let cost = obstacles + placed.len() + 1;
            let mut left = budget.terminal_label_checks;
            let mut found = None;
            for rect in along_candidates(&points, size, offset, c).chain(grid(first, step(size, c))) {
                if left < cost {
                    let mut d = Diagnostic::new(
                        "terminal-label-budget",
                        format!("Terminal label checks exhausted placing the {end:?} label of {:?}", route.id),
                    );
                    d.edge = Some(route.id);
                    d.scope = scope.map(|e| h.layout_owner(e));
                    return Err(LayoutError::BudgetExhausted(d));
                }
                left -= cost;
                if clear(scene, &placed, route.id, &groups, rect, c) {
                    found = Some(rect);
                    break;
                }
            }
            let Some(bounds) = found else {
                let mut d = Diagnostic::new("terminal-label-room", format!("No room for the {end:?} label of {:?}", route.id));
                d.edge = Some(route.id);
                d.scope = scope.map(|e| h.layout_owner(e));
                d.space = Some(SpaceTarget::Scope);
                return Err(LayoutError::SearchExhausted(d));
            };
            placed.push(TerminalLabelPlacement { edge: route.id, end, bounds });
        }
    }
    scene.terminal_labels = placed;
    Ok(())
}

/// The groups a terminal label must be inside (`required`: the edge's
/// owner and those around it) and may be inside (`allowed`: those around
/// its end); every other group's box it keeps out of.
pub(crate) struct Groups {
    pub(crate) required: Vec<GroupId>,
    pub(crate) allowed: Vec<GroupId>,
}

/// Each group's parent, by the first group with its id.
pub(crate) fn parents(graph: &MeasuredGraph) -> FxHashMap<GroupId, Option<GroupId>> {
    graph.semantic.groups.iter().rev().map(|g| (g.id, g.parent)).collect()
}

/// `group` and the groups around it, innermost first. It reads the graph's
/// groups (`parents`, with a guard against repeated groups) rather than an
/// `ancestry::Tree` over a hierarchy, so it stays defined on graphs
/// `validate::input` has not checked; its callers run after it.
pub(crate) fn ancestors(parents: &FxHashMap<GroupId, Option<GroupId>>, mut group: Option<GroupId>) -> Vec<GroupId> {
    let mut out = Vec::new();
    while let Some(g) = group {
        if out.contains(&g) {
            break;
        }
        out.push(g);
        group = parents.get(&g).copied().flatten();
    }
    out
}

fn internal(edge: EdgeId, message: &str) -> LayoutError {
    let mut d = Diagnostic::new("terminal-label", message);
    d.edge = Some(edge);
    LayoutError::Internal(d)
}

/// The label boxes beside the route `points` (from the labeled end), in
/// preference order and generated as needed: at growing distances from the
/// dock up to the route's middle, the right side of the leaving direction
/// first, `offset` away from the line.
pub(crate) fn along_candidates(points: &[Point], size: Size, offset: f64, c: f64) -> impl Iterator<Item = Rect> {
    let segments: Vec<(Point, Point, f64)> = points
        .windows(2)
        .map(|w| (w[0], w[1], length(w[0], w[1])))
        .filter(|s| s.2 > EPSILON)
        .collect();
    let total: f64 = segments.iter().map(|s| s.2).sum();
    let step = step(size, c) / 2.0;
    let start = c + 2.0;
    let limit = (total / 2.0).max(start);
    let first = (!segments.is_empty()).then_some(start);
    std::iter::successors(first, move |s| Some(s + step))
        .take_while(move |s| *s <= limit + EPSILON)
        .flat_map(move |s| {
            // The point at `s` along the route and its direction.
            let mut left = s;
            let mut at = None;
            for &(a, b, l) in &segments {
                if left <= l + EPSILON {
                    let t = (left / l).min(1.0);
                    at = Some((
                        Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t),
                        Point::new((b.x - a.x) / l, (b.y - a.y) / l),
                    ));
                    break;
                }
                left -= l;
            }
            let (p, d) = at.unwrap_or_else(|| {
                let (a, b, l) = segments[segments.len() - 1];
                (b, Point::new((b.x - a.x) / l, (b.y - a.y) / l))
            });
            // Extents along and across the direction.
            let ea = d.x.abs() * size.width + d.y.abs() * size.height;
            let et = d.y.abs() * size.width + d.x.abs() * size.height;
            // The right of the direction (physical axes, y down).
            let right = Point::new(-d.y, d.x);
            [1.0, -1.0].map(|sign| {
                let across = sign * (offset + et / 2.0);
                let center = Point::new(p.x + d.x * ea / 2.0 + right.x * across, p.y + d.y * ea / 2.0 + right.y * across);
                Rect::from_center(center, size)
            })
        })
}

/// The search step for a label of `size`: the clearance, at least half the
/// label's smaller side (a tiny clearance would search only its immediate
/// surroundings, in many steps).
fn step(size: Size, c: f64) -> f64 {
    c.max(size.width.min(size.height) / 2.0)
}

/// Boxes around `first` on a grid of `c` steps, nearest first.
fn grid(first: Rect, c: f64) -> impl Iterator<Item = Rect> {
    let mut offsets: Vec<(i32, i32)> = (-GRID_STEPS..=GRID_STEPS)
        .flat_map(|i| (-GRID_STEPS..=GRID_STEPS).map(move |j| (i, j)))
        .filter(|&(i, j)| (i, j) != (0, 0))
        .collect();
    offsets.sort_by_key(|&(i, j)| (i * i + j * j, i, j));
    offsets
        .into_iter()
        .map(move |(i, j)| first.translated(Point::new(f64::from(i) * c, f64::from(j) * c)))
}

fn length(a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    (dx * dx + dy * dy).sqrt()
}

/// Whether `rect`, a terminal label of `edge` within `groups`, keeps
/// clear of everything in `scene` and the labels placed so far.
fn clear(scene: &LayoutScene, placed: &[TerminalLabelPlacement], edge: EdgeId, groups: &Groups, rect: Rect, c: f64) -> bool {
    if !rect.valid() {
        return false;
    }
    let near = rect.inflate(c);
    if scene.nodes.iter().any(|n| n.bounds.overlaps(near)) {
        return false;
    }
    for g in &scene.groups {
        let inside = g.bounds.inflate(-c).contains_rect(rect);
        let outside = !g.bounds.overlaps(near);
        let ok = if groups.required.contains(&g.id) {
            inside
        } else if groups.allowed.contains(&g.id) {
            inside || outside
        } else {
            outside
        };
        if !ok {
            return false;
        }
        if g.title_band(c).is_some_and(|band| band.overlaps(rect)) {
            return false;
        }
    }
    if scene.labels.iter().any(|l| l.bounds.overlaps(near)) || placed.iter().any(|l| l.bounds.overlaps(near)) {
        return false;
    }
    let half = rect.inflate(c / 2.0);
    for route in &scene.edges {
        if [route.source_marker, route.target_marker].iter().flatten().any(|m| m.overlaps(half)) {
            return false;
        }
        let zone = if route.id == edge { half } else { near };
        if route.points.windows(2).any(|w| segment_enters(zone, w[0], w[1])) {
            return false;
        }
    }
    true
}

/// Whether segment `ab` enters the open rectangle `r` (any direction).
pub(crate) fn segment_enters(r: Rect, a: Point, b: Point) -> bool {
    // Liang-Barsky clipping against the box shrunk by `EPSILON`.
    let (x0, x1) = (r.x + EPSILON, r.right() - EPSILON);
    let (y0, y1) = (r.y + EPSILON, r.bottom() - EPSILON);
    if x0 >= x1 || y0 >= y1 {
        return false;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for (p, q) in [(-dx, a.x - x0), (dx, x1 - a.x), (-dy, a.y - y0), (dy, y1 - a.y)] {
        if p.abs() <= f64::EPSILON {
            if q <= 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                lo = lo.max(t);
            } else {
                hi = hi.min(t);
            }
            if lo >= hi {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_enter_open_boxes_only() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(segment_enters(r, Point::new(-5.0, 5.0), Point::new(15.0, 5.0)));
        assert!(segment_enters(r, Point::new(-5.0, -5.0), Point::new(15.0, 15.0)));
        // Along a border, outside, ending at the border.
        assert!(!segment_enters(r, Point::new(-5.0, 0.0), Point::new(15.0, 0.0)));
        assert!(!segment_enters(r, Point::new(-5.0, 20.0), Point::new(15.0, 20.0)));
        assert!(!segment_enters(r, Point::new(-5.0, 5.0), Point::new(0.0, 5.0)));
    }

    /// A small graph with a titled group, a loop and parallel edges, and
    /// terminal labels on nine ends.
    fn sample(direction: Direction) -> (MeasuredGraph, LayoutOptions) {
        let mut graph = MeasuredGraph::default();
        let mut group = Group::new(9);
        group.label = "ns".into();
        let mut gm = GroupMeasurement::new(9);
        gm.title = Some(Size::new(30.0, 20.0));
        graph.add_group(group, gm);
        for id in 0..4 {
            let mut node = Node::new(id);
            if id >= 2 {
                node.parent = Some(GroupId(9));
            }
            graph.add_node(node, NodeMeasurement::new(id, 80.0, 60.0));
        }
        for (id, (a, b)) in [(0, 1), (0, 2), (1, 3), (2, 3), (0, 1), (3, 3)].into_iter().enumerate() {
            let id = id as u32;
            graph.add_edge(
                Edge::new(id, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b))),
                EdgeMeasurement {
                    source_marker: Marker {
                        length: 18.0,
                        width: 14.0,
                        stacks: false,
                    },
                    source_label: Some(Size::new(12.0, 24.0)),
                    target_label: id.is_multiple_of(2).then_some(Size::new(30.0, 24.0)),
                    ..EdgeMeasurement::new(id)
                },
            );
        }
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        (graph, options)
    }

    /// Terminal labels on every end of `sample`: placed once each and
    /// validated.
    #[test]
    fn layouts_place_every_terminal_label() {
        for direction in [Direction::Down, Direction::Right] {
            let (graph, options) = sample(direction);
            let result = crate::layout(LayoutRequest::new(&graph, &options)).expect("layout");
            crate::validate::scene(&graph, &options, &result.scene).expect("valid");
            assert_eq!(result.scene.terminal_labels.len(), 9);
        }
    }

    #[test]
    fn first_choice_is_right_of_the_leaving_direction() {
        // A route leaving downwards: right of down is left (smaller x).
        let points = [Point::new(0.0, 0.0), Point::new(0.0, 100.0)];
        let size = Size::new(10.0, 20.0);
        let first = along_candidates(&points, size, 15.0, 8.0).next().expect("a candidate");
        assert!(first.right() <= -15.0 + EPSILON);
        assert!((first.y - 10.0).abs() < EPSILON);
    }

    /// A long route, a tiny label and a tiny clearance give some 10^14
    /// samples: only those taken are generated.
    #[test]
    fn candidates_are_generated_lazily() {
        let points = [Point::new(0.0, 0.0), Point::new(0.0, 1e12)];
        let size = Size::new(0.01, 0.01);
        let mut along = along_candidates(&points, size, 1.0, 0.01);
        let far = along.nth(1_000_001).expect("a candidate");
        // The 500,001st sample, 0.005 apart from 2.01 on.
        assert!((far.y - (2.01 + 500_000.0 * 0.005)).abs() < 1e-3, "{far:?}");
        assert!(along_candidates(&[Point::new(0.0, 0.0)], size, 1.0, 0.01).next().is_none());
    }

    /// Spent checks fail the candidate with an explicit budget diagnostic.
    #[test]
    fn spent_checks_fail_with_the_budget_diagnostic() {
        let (graph, options) = sample(Direction::Down);
        let mut request = LayoutRequest::new(&graph, &options);
        request.budget.terminal_label_checks = 1;
        request.budget.retry_relaxed = false;
        match crate::layout(request) {
            Err(LayoutError::BudgetExhausted(d)) => {
                assert_eq!(d.code, "terminal-label-budget");
                assert!(d.edge.is_some());
            }
            other => panic!("{:?}", other.map(|_| ())),
        }
        // The relaxed retry has the default's checks.
        let mut request = LayoutRequest::new(&graph, &options);
        request.budget.terminal_label_checks = 1;
        let result = crate::layout(request).expect("relaxed layout");
        assert!(result.diagnostics.iter().any(|d| d.code == "budget-relaxed"));
    }

    /// Extreme spacing with tiny labels and clearance stays within the
    /// default budget.
    #[test]
    fn extreme_spacing_stays_bounded() {
        let (mut graph, mut options) = sample(Direction::Down);
        options.rank_spacing = 1e5;
        options.edge_clearance = crate::validate::MIN_CLEARANCE;
        for e in &mut graph.edges {
            e.source_label = Some(Size::new(0.01, 0.01));
            e.target_label = e.target_label.map(|_| Size::new(0.01, 0.01));
        }
        match crate::layout(LayoutRequest::new(&graph, &options)) {
            Ok(result) => crate::validate::scene(&graph, &options, &result.scene).expect("valid"),
            Err(LayoutError::BudgetExhausted(_) | LayoutError::SearchExhausted(_)) => {}
            Err(e) => panic!("{e:?}"),
        }
    }

    /// The validator rejects terminal labels in a title band (beside the
    /// title, within the clearance) and outside the scene's bounds.
    #[test]
    fn validator_rejects_title_bands_and_outside_bounds() {
        let (graph, options) = sample(Direction::Down);
        let result = crate::layout(LayoutRequest::new(&graph, &options)).expect("layout");
        let c = options.edge_clearance;
        let group = result.scene.groups[0].clone();
        let title = group.title.expect("a title");
        // Edge 3 (2 -> 3) lies inside the group: its labels must too.
        let index = result
            .scene
            .terminal_labels
            .iter()
            .position(|l| l.edge == EdgeId(3))
            .expect("a label of edge 3");
        let messages = |scene: &LayoutScene| match crate::validate::scene(&graph, &options, scene) {
            Err(LayoutError::InvalidGeometry(ds)) => ds.into_iter().map(|d| d.message).collect(),
            other => panic!("{:?}", other.map(|_| ())),
        };
        let mut scene = result.scene.clone();
        let label = &mut scene.terminal_labels[index];
        label.bounds = Rect::new(title.right() + c / 2.0, title.y, label.bounds.width, label.bounds.height);
        assert!(!label.bounds.overlaps(title));
        let found: Vec<String> = messages(&scene);
        assert!(found.iter().any(|m| m.contains("title band")), "{found:?}");
        let mut scene = result.scene.clone();
        let bounds = scene.bounds;
        let label = &mut scene.terminal_labels[index];
        label.bounds = label.bounds.translated(Point::new(bounds.right() - label.bounds.x + 100.0, 0.0));
        let found: Vec<String> = messages(&scene);
        assert!(found.iter().any(|m| m.contains("outside the scene's bounds")), "{found:?}");
    }
}

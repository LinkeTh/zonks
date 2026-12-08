//! Canonical quality regressions: small diagrams with an obvious good drawing.
use zonks_flow::*;

mod captures;
mod groups;
mod labels;
mod layering;
mod outlines;
mod routing;

const DIRECTIONS: [Direction; 4] = [Direction::Down, Direction::Up, Direction::Right, Direction::Left];

fn graph(sizes: &[(f64, f64)], edges: &[(u32, u32)]) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for (i, &(w, h)) in sizes.iter().enumerate() {
        g.add_node(Node::new(i as u32), NodeMeasurement::new(i as u32, w, h));
    }
    for (i, &(s, t)) in edges.iter().enumerate() {
        let mut m = EdgeMeasurement::new(i as u32);
        m.target_marker = Marker {
            length: 10.0,
            width: 8.0,
            stacks: false,
        };
        g.add_edge(Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))), m);
    }
    g
}

thread_local! {
    /// The subgraph mode [`in_modes`] sets for [`solve`] and [`lays_out`].
    static MODE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` once with shared layers and once nested: [`solve`] and
/// [`lays_out`] lay out in that mode (`LayoutOptions::nested_groups`).
fn in_modes(f: impl Fn()) {
    for nested in [false, true] {
        eprintln!("nested_groups: {nested}");
        MODE.with(|m| m.set(Some(nested)));
        f();
    }
    MODE.with(|m| m.set(None));
}

/// `options` in the mode [`in_modes`] set.
fn in_mode(options: &LayoutOptions) -> LayoutOptions {
    let mut options = options.clone();
    if let Some(nested) = MODE.with(std::cell::Cell::get) {
        options.nested_groups = nested;
    }
    options
}

/// Lays out with the default options in `direction` (nested, unless
/// [`in_modes`] says otherwise).
fn solve(graph: &MeasuredGraph, direction: Direction) -> LayoutResult {
    solve_with(graph, direction, MODE.with(std::cell::Cell::get).unwrap_or(true))
}

/// [`solve`] with shared layers (`nested_groups` off): linked groups open.
fn solve_shared(graph: &MeasuredGraph, direction: Direction) -> LayoutResult {
    solve_with(graph, direction, false)
}

/// The spacing before 2026-12-07 (rank spacing above a connector's stubs),
/// for the tests whose gaps compare with it.
fn spaced() -> LayoutOptions {
    LayoutOptions {
        node_spacing: 32.0,
        rank_spacing: 48.0,
        component_spacing: 48.0,
        ..Default::default()
    }
}

/// [`solve`] at [`spaced`].
fn solve_spaced(graph: &MeasuredGraph, direction: Direction) -> LayoutResult {
    solve_from(graph, direction, MODE.with(std::cell::Cell::get).unwrap_or(true), &spaced())
}

fn solve_with(graph: &MeasuredGraph, direction: Direction, nested_groups: bool) -> LayoutResult {
    solve_from(graph, direction, nested_groups, &LayoutOptions::default())
}

fn solve_from(graph: &MeasuredGraph, direction: Direction, nested_groups: bool, base: &LayoutOptions) -> LayoutResult {
    let options = LayoutOptions {
        direction,
        nested_groups,
        ..base.clone()
    };
    let result = layout(LayoutRequest::new(graph, &options)).unwrap_or_else(|e| panic!("{direction:?}: {e}"));
    validate::scene(graph, &options, &result.scene).unwrap();
    result
}

/// A -> X -> Y with X and Y inside group 0, optionally titled.
fn group_entry(title: Option<Size>) -> MeasuredGraph {
    let mut g = graph(&[(80.0, 40.0); 3], &[(0, 1), (1, 2)]);
    let mut m = GroupMeasurement::new(0);
    m.title = title;
    g.add_group(Group::new(0), m);
    for n in &mut g.semantic.nodes[1..] {
        n.parent = Some(GroupId(0));
    }
    g
}

/// A seeded random multigraph: `6..6 + spread` nodes, up to three times as
/// many edges, with self-loops, parallel and feedback edges; with
/// `labeled`, every seventh edge has a label.
fn random_multigraph(seed: u64, spread: u64, labeled: bool) -> MeasuredGraph {
    let mut s = seed.wrapping_mul(2654435761).wrapping_add(7);
    let mut next = |n: u64| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) % n
    };
    let n = 6 + next(spread);
    let m = n + next(2 * n);
    let edges: Vec<(u32, u32)> = (0..m).map(|_| (next(n) as u32, next(n) as u32)).collect();
    let sizes: Vec<(f64, f64)> = (0..n).map(|i| (60.0 + 10.0 * (i % 3) as f64, 40.0)).collect();
    let mut g = graph(&sizes, &edges);
    if labeled {
        for (i, e) in g.edges.iter_mut().enumerate() {
            if i % 7 == 3 {
                e.label = Some(Size::new(40.0, 16.0));
            }
        }
    }
    g
}

/// Lay out with the default budget; the result must validate.
fn lays_out(g: &MeasuredGraph, options: &LayoutOptions) -> LayoutResult {
    let options = &in_mode(options);
    let r = layout(LayoutRequest::new(g, options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(g, options, &r.scene).unwrap();
    r
}

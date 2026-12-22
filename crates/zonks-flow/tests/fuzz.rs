//! Seeded fuzzer over random small contract-valid graphs (ignored; deterministic per seed):
//! `FUZZ_FROM=0 FUZZ_TO=2000 cargo test -p zonks-flow --release --test fuzz -- fuzz --ignored --nocapture`.
//! `FUZZ_FROM`/`FUZZ_TO` select seeds, `FUZZ_TIMEOUT` (seconds) flags slow cases,
//! `FUZZ_EDIT=1` also lays out an edited graph (`edit`; `other`: another seed's graph),
//! `FUZZ_ALL=1` lists every seed per outcome, `FUZZ_BUDGET=default` (or a
//! JSON `WorkBudget`) replaces the random budgets, `FUZZ_TERMINALS=1` adds terminal
//! labels to visible edges (drawn from a stream of their own, so the graphs are the
//! plain fuzz's otherwise), `FUZZ_SIDES=1` requested sides on node ends (likewise),
//! `FUZZ_LANES=1` lane mode: one to four lanes holding the top-level items (likewise),
//! `FUZZ_WRAP=1` `LayoutOptions::wrap_isolated` (isolated members of groups with a
//! direction wrap into rows; the graphs are the plain fuzz's),
//! `FUZZ_BASE=1` the base layout (`LayoutOptions::refinement` off; the graphs are the
//! plain fuzz's),
//! `FUZZ_MARGINS=1` asymmetric node margins: about half the nodes get a margin drawn
//! per side, from a stream of their own (the graphs are the plain fuzz's otherwise;
//! combinable with every mode but `FUZZ_GRID`),
//! Every mode but lane mode lays out nested groups (lane mode keeps shared layers:
//! a linked group joins its parent's layering; `in_one_lane` lays a seed's graph
//! out so).
//! `FUZZ_GRID=1` generates architecture grids with mixed sides, junctions, group ends,
//! edge labels, nested titles and declared alignments.
//! `FUZZ_CELLS=1` authored cells (`Placement::Cells`): the plain fuzz's graphs without
//! layered constraints, every item in a drawn, partial or automatic cell (stacks
//! included), with drawn cell spacing.
//! `FUZZ_DERIVED=1` the derived grid (`Placement::Grid` without cells, the
//! placement architecture diagrams use; a flowchart's `layout: grid` is
//! `FUZZ_CELLS`): the plain fuzz's graphs without layered constraints
//! (combinable with `FUZZ_SIDES`).
//! `FUZZ_HASH=1` prints a hash of each seed's result (`hash <seed>`, `hash-edit <seed>`).
//! Ignored besides `fuzz`: the probe `shrink`. The other tests of this file run with
//! `cargo test`, among them the property test
//! `valid_inputs_never_yield_invalid_geometry` over a fixed seed range.
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};
use zonks_flow::*;

pub struct Rng(u64);
impl Rng {
    pub fn step(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.step() % n }
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    pub fn f(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (self.step() % 1_000_000) as f64 / 1_000_000.0 * (hi - lo)
    }
}

pub fn direction(r: &mut Rng) -> Direction {
    [Direction::Down, Direction::Up, Direction::Right, Direction::Left][r.below(4) as usize]
}

/// A seed's graph, options and budget.
pub fn generate(seed: u64) -> (MeasuredGraph, LayoutOptions, WorkBudget) {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    if std::env::var("FUZZ_GRID").is_ok() {
        return grid_case(seed, &mut r);
    }
    let mut g = MeasuredGraph::default();
    let groups = r.below(6) as u32;
    for i in 0..groups {
        let mut group = Group::new(100 + i);
        if i > 0 && r.chance(60) {
            group.parent = Some(GroupId(100 + r.below(i as u64) as u32));
        }
        if r.chance(40) {
            group.direction = Some(direction(&mut r));
        }
        let mut m = GroupMeasurement::new(100 + i);
        if r.chance(60) {
            m.title = Some(Size::new(r.f(5.0, 200.0), r.f(5.0, 30.0)));
        }
        if r.chance(20) {
            m.padding = Insets::uniform(r.f(0.0, 40.0));
        }
        g.add_group(group, m);
    }
    let nodes = 1 + r.below(12) as u32;
    for i in 0..nodes {
        let mut node = Node::new(i);
        if groups > 0 && r.chance(60) {
            node.parent = Some(GroupId(100 + r.below(groups as u64) as u32));
        }
        let mut m = NodeMeasurement::new(i, r.f(1.0, 200.0), r.f(1.0, 120.0));
        m.shape = match r.below(6) {
            0 => Shape::Rectangle,
            1 => Shape::Diamond,
            2 => Shape::Ellipse,
            3 => Shape::Cylinder { depth: r.f(0.01, 0.5) },
            4 => Shape::HorizontalCylinder { depth: r.f(0.01, 0.5) },
            _ => Shape::Polygon(vec![
                Point::new(0.2, 0.0),
                Point::new(1.0, 0.0),
                Point::new(0.8, 1.0),
                Point::new(0.0, 1.0),
            ]),
        };
        if r.chance(20) {
            m.margins = Insets::uniform(r.f(0.0, 10.0));
        }
        g.add_node(node, m);
    }
    let endpoint = |r: &mut Rng| {
        if groups > 0 && r.chance(15) {
            Endpoint::Group(GroupId(100 + r.below(groups as u64) as u32))
        } else {
            Endpoint::Node(NodeId(r.below(nodes as u64) as u32))
        }
    };
    let edges = r.below(20);
    for i in 0..edges as u32 {
        let a = endpoint(&mut r);
        let b = if r.chance(10) { a } else { endpoint(&mut r) };
        let mut e = Edge::new(i, a, b);
        if r.chance(20) {
            e.min_span = 1 + r.below(4) as u32;
        }
        if r.chance(10) {
            e.weight = 1 + r.below(5) as u32;
        }
        e.visible = r.chance(90);
        let mut m = EdgeMeasurement::new(i);
        if r.chance(30) {
            e.label = Some("label".into());
            m.label = Some(Size::new(r.f(5.0, 150.0), r.f(5.0, 40.0)));
        }
        if r.chance(70) {
            m.target_marker = Marker {
                length: r.f(0.0, 15.0),
                width: r.f(0.0, 12.0),
                // Half the seeds draw filled arrowheads (packed overlapping),
                // without drawing from the generator.
                stacks: seed.is_multiple_of(2),
            };
        }
        if r.chance(20) {
            m.source_marker = Marker {
                length: r.f(0.0, 15.0),
                width: r.f(0.0, 12.0),
                // Half the seeds draw filled arrowheads (packed overlapping),
                // without drawing from the generator.
                stacks: seed.is_multiple_of(2),
            };
        }
        g.add_edge(e, m);
    }
    // Constraints between immediate children of one scope.
    let children = |g: &MeasuredGraph, parent: Option<GroupId>| -> Vec<Endpoint> {
        g.semantic
            .nodes
            .iter()
            .filter(|n| n.parent == parent)
            .map(|n| Endpoint::Node(n.id))
            .chain(g.semantic.groups.iter().filter(|x| x.parent == parent).map(|x| Endpoint::Group(x.id)))
            .collect()
    };
    for _ in 0..r.below(3) {
        let parent = if groups > 0 && r.chance(30) {
            Some(GroupId(100 + r.below(groups as u64) as u32))
        } else {
            None
        };
        let c = children(&g, parent);
        if c.len() < 2 {
            continue;
        }
        let i = r.below(c.len() as u64) as usize;
        let j = r.below(c.len() as u64) as usize;
        if i == j {
            continue;
        }
        if r.chance(50) {
            g.semantic.rank_constraints.push(RankConstraint {
                source: c[i],
                target: c[j],
                min_span: 1 + r.below(3) as u32,
                provenance: None,
            });
        } else {
            let (a, b) = (c[i.min(j)], c[i.max(j)]);
            g.semantic.order_constraints.push(OrderConstraint {
                before: a,
                after: b,
                provenance: None,
            });
        }
    }
    same_rank(seed, &mut g);
    let mut o = LayoutOptions {
        direction: direction(&mut r),
        ..Default::default()
    };
    if r.chance(30) {
        // Once a layout structure threshold; the draw keeps the seeds' graphs.
        r.below(3);
    }
    if r.chance(15) {
        o.node_spacing = r.f(0.0, 5.0);
        o.rank_spacing = r.f(0.0, 5.0);
        o.edge_clearance = r.f(0.01, 2.0);
    }
    if r.chance(10) {
        o.component_spacing = 0.0;
    }
    let mut budget = WorkBudget::default();
    if r.chance(20) {
        let drawn = WorkBudget {
            ordering_sweeps: r.below(3) as u32,
            rank_pivots: r.below(4) as u32,
            search_expansions: r.below(5000) as usize,
            search_expansions_per_edge: r.below(500) as usize,
            grid_vertices: 1 + r.below(5000) as usize,
            refinement_rounds: r.below(2) as u32,
            candidates: 1 + r.below(4) as u32,
            ..WorkBudget::default()
        };
        // An unused draw: every seed keeps its budget.
        r.below(9);
        budget = drawn;
    }
    if std::env::var("FUZZ_TERMINALS").is_ok() {
        add_terminal_labels(seed, &mut g);
    }
    if std::env::var("FUZZ_SIDES").is_ok() {
        add_requested_sides(seed, &mut g);
    }
    if std::env::var("FUZZ_MARGINS").is_ok() {
        add_asymmetric_margins(seed, &mut g);
    }
    if std::env::var("FUZZ_LANES").is_ok() {
        add_lanes(seed, &mut g, &mut o);
    }
    if std::env::var("FUZZ_DERIVED").is_ok() {
        drop_layered(&mut g);
        o.placement = Placement::Grid;
    }
    if std::env::var("FUZZ_CELLS").is_ok() {
        add_cells(seed, &mut g, &mut o);
    }
    o.wrap_isolated = std::env::var("FUZZ_WRAP").is_ok();
    o.refinement = std::env::var("FUZZ_BASE").is_err();
    (g, o, budget)
}

/// Architecture-like connected walks, with cardinal and mixed ports in every
/// orientation. Some walks cross titled nested frames or finish on a group.
fn grid_case(seed: u64, r: &mut Rng) -> (MeasuredGraph, LayoutOptions, WorkBudget) {
    let mut graph = MeasuredGraph::default();
    let count = 2 + r.below(9) as u32;
    let nested = r.chance(50);
    let group_end = nested && count >= 4 && r.chance(35);
    if nested {
        for id in 0..2 {
            let mut group = Group::new(id);
            group.parent = (id == 1).then_some(GroupId(0));
            let mut measured = GroupMeasurement::new(id);
            measured.title = Some(Size::new(r.f(30.0, 150.0), r.f(12.0, 30.0)));
            graph.add_group(group, measured);
        }
    }
    let node = |i| Endpoint::Node(NodeId(i));
    for i in 0..count {
        let mut n = Node::new(i);
        if nested && i < count.div_ceil(2) {
            n.parent = Some(GroupId(u32::from(i < count.div_ceil(3))));
        }
        let m = if i > 0 && i + 1 < count && r.chance(15) {
            NodeMeasurement::new(i, 1.0, 1.0)
        } else {
            NodeMeasurement::new(i, r.f(30.0, 130.0), r.f(30.0, 130.0))
        };
        graph.add_node(n, m);
    }
    let horizontal = if seed.is_multiple_of(2) { Side::Right } else { Side::Left };
    let vertical = if (seed / 2).is_multiple_of(2) { Side::Bottom } else { Side::Top };
    for i in 1..count {
        let a = if group_end && i == count.div_ceil(2) {
            Endpoint::Group(GroupId(0))
        } else {
            node(i - 1)
        };
        let b = node(i);
        let mut edge = Edge::new(i, a, b);
        let (source, target) = match r.below(4) {
            0 => (horizontal, vertical.opposite()),
            1 => (vertical, horizontal.opposite()),
            2 => (horizontal, horizontal.opposite()),
            _ => (vertical, vertical.opposite()),
        };
        edge.source_side = Some(source);
        edge.target_side = Some(target);
        if source == target.opposite() && matches!(a, Endpoint::Node(_)) && r.chance(35) {
            let (first, second) = match source {
                Side::Right | Side::Bottom => (a, b),
                Side::Left | Side::Top => (b, a),
            };
            graph.semantic.align_constraints.push(AlignConstraint {
                first,
                second,
                row: source == horizontal,
            });
        }
        let mut m = EdgeMeasurement::new(i);
        if r.chance(25) {
            m.label = Some(Size::new(r.f(10.0, 90.0), r.f(10.0, 25.0)));
        }
        if r.chance(65) {
            m.target_marker = Marker {
                length: 5.0,
                width: 5.0,
                stacks: false,
            };
        }
        graph.add_edge(edge, m);
    }
    (
        graph,
        LayoutOptions {
            placement: Placement::Grid,
            ..Default::default()
        },
        WorkBudget::default(),
    )
}

/// Lane mode: one to four lanes (some empty, most titled) holding the
/// top-level items, from a stream of their own; items tied by a constraint
/// share a lane (constraints join siblings).
pub fn add_lanes(seed: u64, g: &mut MeasuredGraph, o: &mut LayoutOptions) {
    let mut r = Rng(seed.wrapping_mul(0xE703_7ED1_A0B4_28DB) | 1);
    o.lanes = true;
    let count = 1 + r.below(4) as u32;
    let top: Vec<Endpoint> = g
        .semantic
        .nodes
        .iter()
        .filter(|n| n.parent.is_none())
        .map(|n| Endpoint::Node(n.id))
        .chain(g.semantic.groups.iter().filter(|g| g.parent.is_none()).map(|g| Endpoint::Group(g.id)))
        .collect();
    // Constrained top-level items share one lane (the first one's).
    let pairs: Vec<(Endpoint, Endpoint)> = g
        .semantic
        .rank_constraints
        .iter()
        .map(|c| (c.source, c.target))
        .chain(g.semantic.order_constraints.iter().map(|c| (c.before, c.after)))
        .chain(g.semantic.same_rank_constraints.iter().map(|c| (c.first, c.second)))
        .collect();
    let mut root: Vec<usize> = (0..top.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            i = root[i];
        }
        i
    }
    for (a, b) in pairs {
        let (Some(a), Some(b)) = (top.iter().position(|&e| e == a), top.iter().position(|&e| e == b)) else {
            continue;
        };
        let (a, b) = (find(&mut root, a), find(&mut root, b));
        root[a.max(b)] = a.min(b);
    }
    let drawn: Vec<u32> = top.iter().map(|_| r.below(u64::from(count)) as u32).collect();
    let lane_of: Vec<(Endpoint, u32)> = (0..top.len()).map(|i| (top[i], drawn[find(&mut root, i)])).collect();
    for k in 0..count {
        let id = 30_000 + k;
        let mut m = GroupMeasurement::new(id);
        m.padding = Insets::uniform(r.f(0.0, 24.0));
        if r.chance(80) {
            m.title = Some(Size::new(r.f(10.0, 120.0), r.f(8.0, 30.0)));
        }
        g.add_group(Group::new(id), m);
    }
    for (item, lane) in lane_of {
        let parent = Some(GroupId(30_000 + lane));
        match item {
            Endpoint::Node(id) => {
                for n in g.semantic.nodes.iter_mut().filter(|n| n.id == id) {
                    n.parent = parent;
                }
            }
            Endpoint::Group(id) => {
                for gr in g.semantic.groups.iter_mut().filter(|gr| gr.id == id) {
                    gr.parent = parent;
                }
            }
        }
    }
}

/// All top-level items in one untitled lane: the seed's graph with shared
/// layers (lane mode keeps them), so linked groups are open.
pub fn in_one_lane(g: &mut MeasuredGraph, o: &mut LayoutOptions) {
    o.lanes = true;
    let lane = GroupId(30_000);
    for n in g.semantic.nodes.iter_mut().filter(|n| n.parent.is_none()) {
        n.parent = Some(lane);
    }
    for x in g.semantic.groups.iter_mut().filter(|x| x.parent.is_none()) {
        x.parent = Some(lane);
    }
    g.add_group(Group::new(lane.0), GroupMeasurement::new(lane.0));
}

/// A seed's graph [`in_one_lane`].
fn shared_seed(seed: u64) -> (MeasuredGraph, LayoutOptions, WorkBudget) {
    let (mut g, mut o, budget) = generate(seed);
    in_one_lane(&mut g, &mut o);
    (g, o, budget)
}

/// Authored cells (drawn from a stream of their own): layered constraints and
/// spans dropped, every item a cell in rows and columns -2..=3 or left to
/// automatic placement, one vertical alignment per seed (stacks agree).
pub fn add_cells(seed: u64, g: &mut MeasuredGraph, o: &mut LayoutOptions) {
    let mut r = Rng(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    o.placement = Placement::Cells;
    drop_layered(g);
    let s = &mut g.semantic;
    const ALIGN: [CellAlign; 3] = [CellAlign::Start, CellAlign::Center, CellAlign::End];
    let vertical = ALIGN[r.below(3) as usize];
    let items: Vec<Endpoint> = (s.nodes.iter().map(|n| Endpoint::Node(n.id)))
        .chain(s.groups.iter().map(|x| Endpoint::Group(x.id)))
        .collect();
    let mut cells: Vec<CellPlacement> = items
        .into_iter()
        .map(|item| {
            let coordinate = |r: &mut Rng| r.chance(60).then(|| r.below(6) as i64 - 2);
            CellPlacement {
                item,
                row: coordinate(&mut r),
                column: coordinate(&mut r),
                horizontal: ALIGN[r.below(3) as usize],
                vertical,
            }
        })
        .collect();
    // Source order interleaves nodes and groups.
    for i in (1..cells.len()).rev() {
        cells.swap(i, r.below(i as u64 + 1) as usize);
    }
    s.cells = cells;
    if r.chance(50) {
        o.cells = CellSpacing {
            columns: r.below(4) as u32,
            row_gap: r.f(0.0, 80.0),
            column_gap: r.f(0.0, 80.0),
            cell_gap: r.f(0.0, 40.0),
            container_padding: r.f(0.0, 40.0),
            title_gap: r.f(0.0, 20.0),
        };
    }
}

/// Drops what only layered placement accepts: rank, order and same-rank
/// constraints and minimum spans.
pub fn drop_layered(g: &mut MeasuredGraph) {
    let s = &mut g.semantic;
    s.rank_constraints.clear();
    s.order_constraints.clear();
    s.same_rank_constraints.clear();
    for e in &mut s.edges {
        e.min_span = 1;
    }
}

/// Requested sides (`Edge::source_side`, `Edge::target_side`) on a third of
/// the node ends of visible edges that are no loops, from a stream of their
/// own.
pub fn add_requested_sides(seed: u64, g: &mut MeasuredGraph) {
    let mut r = Rng(seed.wrapping_mul(0xA076_1D64_78BD_642F) | 1);
    const SIDES: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];
    for e in &mut g.semantic.edges {
        if !e.visible || e.source == e.target {
            continue;
        }
        if matches!(e.source, Endpoint::Node(_)) && r.chance(33) {
            e.source_side = Some(SIDES[r.below(4) as usize]);
        }
        if matches!(e.target, Endpoint::Node(_)) && r.chance(33) {
            e.target_side = Some(SIDES[r.below(4) as usize]);
        }
    }
}

/// Asymmetric margins (`FUZZ_MARGINS`): half the nodes get margins drawn per
/// side from a stream of their own, each side zero in a third of the draws and
/// otherwise up to 20 (the plain fuzz's margins are uniform, up to 10).
pub fn add_asymmetric_margins(seed: u64, g: &mut MeasuredGraph) {
    let mut r = Rng(seed.wrapping_mul(0x8EBC_6AF0_9C88_C6E3) | 1);
    for m in &mut g.nodes {
        if r.chance(50) {
            let mut side = || if r.chance(33) { 0.0 } else { r.f(0.0, 20.0) };
            m.margins = Insets {
                top: side(),
                right: side(),
                bottom: side(),
                left: side(),
            };
        }
    }
}

/// Terminal labels (a class relation's cardinalities) on the visible edges'
/// ends, from a stream of their own (flat edges have none); a second stream
/// makes one in ten tiny (below one unit) and, in some graphs, one collapsed
/// (zero wide or high) or oversized (beyond the supported extent): invalid
/// inputs (`invalid_terminal_label`).
pub fn add_terminal_labels(seed: u64, g: &mut MeasuredGraph) {
    let mut r = Rng(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    let mut odd = Rng(seed.wrapping_mul(0x9FB2_1C65_1E98_DF25) | 1);
    let mut sizes = vec![];
    let pairs: Vec<[Endpoint; 2]> = g.semantic.same_rank_constraints.iter().map(|c| [c.first, c.second]).collect();
    for (e, m) in g.semantic.edges.iter().zip(g.edges.iter_mut()) {
        if !e.visible {
            continue;
        }
        if pairs
            .iter()
            .any(|p| e.source != e.target && p.contains(&e.source) && p.contains(&e.target))
        {
            continue;
        }
        for label in [&mut m.source_label, &mut m.target_label] {
            if r.chance(40) {
                let size = Size::new(r.f(5.0, 60.0), r.f(10.0, 30.0));
                *label = Some(if odd.chance(10) {
                    Size::new(odd.f(0.01, 1.0), odd.f(0.01, 1.0))
                } else {
                    size
                });
                sizes.push(label);
            }
        }
    }
    if sizes.is_empty() {
        return;
    }
    let i = odd.below(sizes.len() as u64) as usize;
    if odd.chance(4) {
        *sizes[i] = Some(Size::new(0.0, odd.f(10.0, 30.0)));
    } else if odd.chance(3) {
        *sizes[i] = Some(Size::new(odd.f(5.0, 60.0), 2e7));
    }
}

/// Whether `g` has a terminal label the engine rejects: collapsed, or
/// beyond the supported extent.
pub fn invalid_terminal_label(g: &MeasuredGraph) -> bool {
    g.edges
        .iter()
        .flat_map(|e| [e.source_label, e.target_label])
        .flatten()
        .any(|s| !s.valid() || s.width + s.height > validate::MAX_EXTENT)
}

/// A same-rank pair of sibling nodes for a quarter of the seeds, from a
/// stream of its own (the other draws stay those of the seed): ordered like
/// the other order constraints, and often joined by a flat edge (with a
/// marker at times). A pair a rank constraint separates or a labeled edge
/// joins is skipped.
fn same_rank(seed: u64, g: &mut MeasuredGraph) {
    let mut r = Rng(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
    if !r.chance(25) {
        return;
    }
    let groups: Vec<_> = g.semantic.groups.iter().map(|x| x.id).collect();
    let parent = if !groups.is_empty() && r.chance(40) {
        Some(groups[r.below(groups.len() as u64) as usize])
    } else {
        None
    };
    let c: Vec<Endpoint> = g
        .semantic
        .nodes
        .iter()
        .filter(|n| n.parent == parent)
        .map(|n| Endpoint::Node(n.id))
        .collect();
    if c.len() < 2 {
        return;
    }
    let i = r.below(c.len() as u64) as usize;
    let j = r.below(c.len() as u64) as usize;
    if i == j {
        return;
    }
    let (a, b) = (c[i.min(j)], c[i.max(j)]);
    let joins = |s: Endpoint, t: Endpoint| [s, t].contains(&a) && [s, t].contains(&b);
    // A flat edge has no label.
    if g.semantic.rank_constraints.iter().any(|x| joins(x.source, x.target))
        || g.semantic
            .edges
            .iter()
            .any(|e| e.visible && joins(e.source, e.target) && e.label.is_some())
    {
        return;
    }
    let (first, second) = if r.chance(50) { (a, b) } else { (b, a) };
    g.semantic.same_rank_constraints.push(SameRankConstraint {
        first,
        second,
        provenance: None,
    });
    g.semantic.order_constraints.push(OrderConstraint {
        before: a,
        after: b,
        provenance: None,
    });
    if r.chance(70) {
        let id = 20_000;
        let (s, t) = if r.chance(50) { (a, b) } else { (b, a) };
        let mut m = EdgeMeasurement::new(id);
        if r.chance(50) {
            m.target_marker = Marker {
                length: r.f(0.0, 15.0),
                width: r.f(0.0, 12.0),
                // Half the seeds draw filled arrowheads (packed overlapping),
                // without drawing from the generator.
                stacks: seed.is_multiple_of(2),
            };
        }
        g.add_edge(Edge::new(id, s, t), m);
    }
}

/// A small edit: resize a node, drop an edge, add an edge.
pub fn edit(seed: u64, g: &MeasuredGraph) -> MeasuredGraph {
    let mut r = Rng(seed ^ 0xABCD_EF01);
    let mut g = g.clone();
    if !g.nodes.is_empty() {
        let i = r.below(g.nodes.len() as u64) as usize;
        g.nodes[i].size.width += 10.0;
    }
    if !g.semantic.edges.is_empty() && r.chance(50) {
        let i = r.below(g.semantic.edges.len() as u64) as usize;
        g.semantic.edges.remove(i);
        g.edges.remove(i);
    }
    if r.chance(50) && g.semantic.nodes.len() > 1 {
        let id = 10_000;
        let a = Endpoint::Node(g.semantic.nodes[0].id);
        let b = Endpoint::Node(g.semantic.nodes[g.semantic.nodes.len() - 1].id);
        g.add_edge(Edge::new(id, a, b), EdgeMeasurement::new(id));
    }
    g
}

static PANIC: Mutex<Option<String>> = Mutex::new(None);

fn run_case(seed: u64) -> (String, Option<String>) {
    let (g, o, mut budget) = generate(seed);
    match std::env::var("FUZZ_BUDGET").as_deref() {
        Ok("default") => budget = WorkBudget::default(),
        Ok(json) => budget = serde_json::from_str(json).expect("FUZZ_BUDGET: `default` or a budget"),
        Err(_) => {}
    }
    let editing = std::env::var("FUZZ_EDIT").is_ok();
    let result = std::panic::catch_unwind(|| {
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let first = layout(request);
        // A release build returns the assembled scene unchecked: the gate checks it.
        let first = first.and_then(|r| validate::scene(&g, &o, &r.scene).map(|()| r));
        let mut outcome = match &first {
            Ok(r) if r.diagnostics.iter().any(|d| d.code == "budget-relaxed") => "ok(relaxed)".to_string(),
            Ok(_) => "ok".to_string(),
            Err(e) => format!("err:{}", code(e)),
        };
        if std::env::var("FUZZ_HASH").is_ok() {
            use std::hash::{Hash, Hasher};
            let text = match &first {
                Ok(r) => serde_json::to_string(&(&r.scene, &r.metrics, &r.diagnostics)).unwrap(),
                Err(e) => format!("{e:?}"),
            };
            let mut h = std::collections::hash_map::DefaultHasher::new();
            text.hash(&mut h);
            eprintln!("hash {seed} {:016x}", h.finish());
        }
        if editing && first.is_ok() {
            let edited = if std::env::var("FUZZ_EDIT").as_deref() == Ok("other") {
                generate(seed + 7).0
            } else {
                edit(seed, &g)
            };
            let mut request = LayoutRequest::new(&edited, &o);
            request.budget = budget;
            let second = layout(request).and_then(|r| validate::scene(&edited, &o, &r.scene).map(|()| r));
            if std::env::var("FUZZ_HASH").is_ok() {
                use std::hash::{Hash, Hasher};
                let text = match &second {
                    Ok(r) => serde_json::to_string(&(&r.scene, &r.metrics, &r.diagnostics)).unwrap(),
                    Err(e) => format!("{e:?}"),
                };
                let mut h = std::collections::hash_map::DefaultHasher::new();
                text.hash(&mut h);
                eprintln!("hash-edit {seed} {:016x}", h.finish());
            }
            outcome.push_str(&match second {
                Ok(r) if r.diagnostics.iter().any(|d| d.code == "budget-relaxed") => " edit:ok(relaxed)".to_string(),
                Ok(_) => " edit:ok".to_string(),
                Err(e) => format!(" edit:err:{}", code(&e)),
            });
        }
        outcome
    });
    match result {
        Ok(s) => (s, None),
        Err(_) => ("PANIC".into(), PANIC.lock().unwrap().take().or(Some("?".into()))),
    }
}
fn code(e: &LayoutError) -> String {
    match e {
        LayoutError::InvalidInput(d) => format!("InvalidInput/{}", d[0].code),
        LayoutError::ConstraintConflict(d) => format!("ConstraintConflict/{}", d.code),
        LayoutError::SearchExhausted(d) => format!("SearchExhausted/{}", d.code),
        LayoutError::BudgetExhausted(d) => format!("BudgetExhausted/{}", d.code),
        LayoutError::InvalidGeometry(d) => format!("InvalidGeometry/{}", d[0].code),
        LayoutError::Internal(d) => format!("Internal/{}", d.code),
        LayoutError::WorkLimit(d) => format!("WorkLimit/{}", d.code),
    }
}

fn outcome(g: &MeasuredGraph, o: &LayoutOptions, b: WorkBudget) -> String {
    let r = std::panic::catch_unwind(|| {
        let mut request = LayoutRequest::new(g, o);
        request.budget = b;
        let first = layout(request);
        if let Ok(seed) = std::env::var("EDIT_SEED") {
            // Edit mode: the original lays out, the edited graph's outcome.
            if first.is_err() {
                return "first failed".to_string();
            }
            let edited = edit(seed.parse().unwrap(), g);
            let mut request = LayoutRequest::new(&edited, o);
            request.budget = b;
            return match layout(request).and_then(|r| validate::scene(&edited, o, &r.scene)) {
                Ok(()) => "edit ok".to_string(),
                Err(e) => format!("edit {}", code(&e)),
            };
        }
        // A release build returns the assembled scene unchecked: the probe checks it.
        match first.and_then(|r| validate::scene(g, o, &r.scene)) {
            Ok(()) => "ok".to_string(),
            Err(e) => code(&e),
        }
    });
    r.unwrap_or_else(|_| "PANIC".into())
}

fn remove_node(g: &mut MeasuredGraph, id: NodeId) {
    let e = Endpoint::Node(id);
    g.semantic.nodes.retain(|n| n.id != id);
    g.nodes.retain(|n| n.id != id);
    let gone: Vec<_> = g.semantic.edges.iter().filter(|x| x.source == e || x.target == e).map(|x| x.id).collect();
    g.semantic.edges.retain(|x| !gone.contains(&x.id));
    g.edges.retain(|x| !gone.contains(&x.id));
    g.semantic.rank_constraints.retain(|c| c.source != e && c.target != e);
    g.semantic.order_constraints.retain(|c| c.before != e && c.after != e);
    g.semantic.same_rank_constraints.retain(|c| c.first != e && c.second != e);
}
fn remove_group(g: &mut MeasuredGraph, id: GroupId) {
    let e = Endpoint::Group(id);
    let parent = g.semantic.groups.iter().find(|x| x.id == id).unwrap().parent;
    for n in &mut g.semantic.nodes {
        if n.parent == Some(id) {
            n.parent = parent;
        }
    }
    for x in &mut g.semantic.groups {
        if x.parent == Some(id) {
            x.parent = parent;
        }
    }
    g.semantic.groups.retain(|x| x.id != id);
    g.groups.retain(|x| x.id != id);
    let gone: Vec<_> = g.semantic.edges.iter().filter(|x| x.source == e || x.target == e).map(|x| x.id).collect();
    g.semantic.edges.retain(|x| !gone.contains(&x.id));
    g.edges.retain(|x| !gone.contains(&x.id));
    g.semantic.rank_constraints.clear();
    g.semantic.order_constraints.clear();
    g.semantic.same_rank_constraints.clear();
}

/// Greedily shrink `SEED`'s failing case while its error code stays the same.
#[test]
#[ignore = "review probe: run explicitly"]
fn shrink() {
    let seed: u64 = std::env::var("SEED").unwrap().parse().unwrap();
    std::panic::set_hook(Box::new(|info| {
        if let Some(l) = info.location() {
            *PANIC.lock().unwrap() = Some(format!("{}:{}", l.file(), l.line()));
        }
    }));
    let (mut g, mut o, mut b) = generate(seed);
    let target = outcome(&g, &o, b);
    eprintln!("target {target}");
    // `SHRINK_BASE`: a `layout_json` binary of a base build (a relative
    // path resolves against the current directory) that must keep
    // rendering the shrunk case, in edit mode (`EDIT_SEED`) the edited
    // graph too (default budget: the shrink then starts from it), so the
    // shrink stays on what the change broke.
    let base = std::env::var("SHRINK_BASE")
        .ok()
        .map(|p| std::path::absolute(&p).unwrap_or_else(|e| panic!("SHRINK_BASE {p}: {e}")));
    let edit_seed: Option<u64> = std::env::var("EDIT_SEED").ok().map(|s| s.parse().unwrap());
    let dir = std::env::temp_dir().join(format!("zonks-shrink-{}", std::process::id()));
    // The base's result on `g` (and its edit): success, or its stderr.
    let base_run = |g: &MeasuredGraph, o: &LayoutOptions| -> Result<(), String> {
        let Some(exe) = &base else { return Ok(()) };
        std::fs::create_dir_all(&dir).unwrap();
        let graphs: Vec<MeasuredGraph> = std::iter::once(g.clone()).chain(edit_seed.map(|seed| edit(seed, g))).collect();
        for g in &graphs {
            let (gp, op) = (dir.join("g.json"), dir.join("o.json"));
            std::fs::write(&gp, serde_json::to_string(g).unwrap()).unwrap();
            std::fs::write(&op, serde_json::to_string(o).unwrap()).unwrap();
            let out = std::process::Command::new(exe)
                .args([&gp, &op])
                .output()
                .unwrap_or_else(|e| panic!("SHRINK_BASE {}: {e}", exe.display()));
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).into_owned());
            }
        }
        Ok(())
    };
    let base_renders = |g: &MeasuredGraph, o: &LayoutOptions| base_run(g, o).is_ok();
    if base.is_some() {
        b = WorkBudget::default();
        assert_eq!(outcome(&g, &o, b), target, "the default budget keeps the outcome");
        if let Err(stderr) = base_run(&g, &o) {
            panic!("the base does not render the seed: {stderr}");
        }
    }
    let keep = |g: &MeasuredGraph, o: &LayoutOptions, b: WorkBudget| outcome(g, o, b) == target && base_renders(g, o);
    loop {
        let mut changed = false;
        if b != WorkBudget::default() && keep(&g, &o, WorkBudget::default()) {
            b = WorkBudget::default();
            changed = true;
        }
        let defaults = LayoutOptions {
            direction: o.direction,
            ..Default::default()
        };
        if o != defaults && keep(&g, &defaults, b) {
            o = defaults;
            changed = true;
        }
        if o.direction != Direction::Down {
            let mut d = o.clone();
            d.direction = Direction::Down;
            if keep(&g, &d, b) {
                o = d;
                changed = true;
            }
        }
        for i in (0..g.semantic.edges.len()).rev() {
            let mut h = g.clone();
            h.semantic.edges.remove(i);
            h.edges.remove(i);
            if keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        for i in (0..g.semantic.rank_constraints.len()).rev() {
            let mut h = g.clone();
            h.semantic.rank_constraints.remove(i);
            if keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        for i in (0..g.semantic.order_constraints.len()).rev() {
            let mut h = g.clone();
            h.semantic.order_constraints.remove(i);
            if keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        for i in (0..g.semantic.same_rank_constraints.len()).rev() {
            let mut h = g.clone();
            h.semantic.same_rank_constraints.remove(i);
            if keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        let ids: Vec<_> = g.semantic.nodes.iter().map(|n| n.id).collect();
        for id in ids.into_iter().rev() {
            let mut h = g.clone();
            remove_node(&mut h, id);
            if keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        let ids: Vec<_> = g.semantic.groups.iter().map(|n| n.id).collect();
        for id in ids.into_iter().rev() {
            let mut h = g.clone();
            remove_group(&mut h, id);
            if keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        for i in 0..g.edges.len() {
            let mut h = g.clone();
            h.edges[i].label = None;
            h.semantic.edges[i].label = None;
            if h != g && keep(&h, &o, b) {
                g = h;
                changed = true;
            }
            let mut h = g.clone();
            h.edges[i].source_marker = Marker::default();
            h.edges[i].target_marker = Marker::default();
            if h != g && keep(&h, &o, b) {
                g = h;
                changed = true;
            }
            let mut h = g.clone();
            h.semantic.edges[i].min_span = 1;
            h.semantic.edges[i].weight = 1;
            h.semantic.edges[i].visible = true;
            if h != g && keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        for i in 0..g.nodes.len() {
            let mut h = g.clone();
            h.nodes[i].shape = Shape::Rectangle;
            h.nodes[i].margins = Insets::default();
            h.nodes[i].size = Size::new(60.0, 30.0);
            if h != g && keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        for i in 0..g.groups.len() {
            let mut h = g.clone();
            h.groups[i].title = None;
            h.groups[i].padding = Insets::uniform(20.0);
            h.semantic.groups[i].direction = None;
            if h != g && keep(&h, &o, b) {
                g = h;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = b;
    if let Err(e) = layout(request) {
        eprintln!("error: {e}");
    }
    if target == "PANIC" {
        eprintln!("panic at {:?}", PANIC.lock().unwrap());
    }
    let _ = std::fs::remove_dir_all(&dir);
    eprintln!("graph: {}", serde_json::to_string(&g).unwrap());
    if let Ok(seed) = std::env::var("EDIT_SEED") {
        let edited = edit(seed.parse().unwrap(), &g);
        eprintln!("edited: {}", serde_json::to_string(&edited).unwrap());
        let mut request = LayoutRequest::new(&edited, &o);
        request.budget = b;
        if let Err(e) = layout(request) {
            eprintln!("edit error: {e}");
        }
    }
    eprintln!("options: {}", serde_json::to_string(&o).unwrap());
    eprintln!("budget: {}", serde_json::to_string(&b).unwrap());
}

#[test]
#[ignore = "review probe: run explicitly"]
fn fuzz() {
    let from: u64 = std::env::var("FUZZ_FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let to: u64 = std::env::var("FUZZ_TO").ok().and_then(|s| s.parse().ok()).unwrap_or(200);
    let limit: u64 = std::env::var("FUZZ_TIMEOUT").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
    std::panic::set_hook(Box::new(|info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        *PANIC.lock().unwrap() = Some(format!("{at} {msg}"));
    }));
    let mut summary = std::collections::BTreeMap::<String, Vec<u64>>::new();
    for seed in from..to {
        let (tx, rx) = mpsc::channel();
        let start = Instant::now();
        std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(move || {
                let _ = tx.send(run_case(seed));
            })
            .unwrap();
        match rx.recv_timeout(Duration::from_secs(limit)) {
            Ok((outcome, panic)) => {
                let elapsed = start.elapsed().as_secs_f64();
                if let Some(p) = panic {
                    eprintln!("seed {seed}: PANIC {p}");
                    summary.entry(format!("PANIC {p}")).or_default().push(seed);
                } else {
                    summary.entry(outcome).or_default().push(seed);
                }
                if elapsed > 2.0 {
                    eprintln!("seed {seed}: slow {elapsed:.1}s");
                }
            }
            Err(_) => {
                eprintln!("seed {seed}: TIMEOUT > {limit}s");
                summary.entry("TIMEOUT".into()).or_default().push(seed);
                break;
            }
        }
    }
    for (k, v) in &summary {
        let all = std::env::var("FUZZ_ALL").is_ok();
        let shown: Vec<_> = v.iter().take(if all { usize::MAX } else { 8 }).collect();
        eprintln!("{:5} {k}  e.g. {shown:?}", v.len());
    }
}

/// Seeds of `generate` that the property test below covers.
const PROPERTY_SEEDS: std::ops::Range<u64> = 0..PROPERTY_SEED_END;
const PROPERTY_SEED_END: u64 = 160;
/// Seeds in `PROPERTY_SEEDS` that still end in `InvalidGeometry`. A ratchet:
/// the list may only shrink. Remove a seed
/// once it lays out (or fails otherwise); never add one.
const KNOWN_INVALID_GEOMETRY: &[u64] = &[];

/// A node side the growth's prediction missed (`grow`), where the first
/// layout merged ports, grows to its laid-out ends and lays out again: no
/// two ends of a node that may grow (not a junction, not `fixed_size`) share
/// a point (seed 81 merged three ends on such a side before).
#[test]
fn a_side_the_growth_missed_gets_its_own_ports() {
    let (g, o, budget) = generate(81);
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    let scene = layout(request).unwrap().scene;
    validate::scene(&g, &o, &scene).unwrap();
    let mut ends = std::collections::BTreeMap::<NodeId, Vec<(f64, f64)>>::new();
    for route in &scene.edges {
        let edge = g.semantic.edges.iter().find(|e| e.id == route.id).unwrap();
        for (end, at) in [(edge.source, route.points[0]), (edge.target, *route.points.last().unwrap())] {
            if let (Endpoint::Node(id), true) = (end, edge.visible) {
                ends.entry(id).or_default().push((at.x, at.y));
            }
        }
    }
    for (id, mut at) in ends {
        let node = g.nodes.iter().find(|n| n.id == id).unwrap();
        if node.fixed_size || (node.size.width <= o.edge_clearance && node.size.height <= o.edge_clearance) {
            continue;
        }
        at.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        assert!(at.windows(2).all(|w| w[0] != w[1]), "{id:?} merges ports: {at:?}");
    }
}

/// A component whose order fails in every alignment of a round (requested
/// sides leave a portal's stub blocked, `blocked-terminal`, `FUZZ_SIDES`
/// seed 462) lays out within its budget through its repair rounds: each
/// round routes at most four alignments of its order.
#[test]
fn a_failed_order_is_repaired_within_its_budget() {
    let (mut g, o, budget) = generate(462);
    if std::env::var("FUZZ_SIDES").is_err() {
        add_requested_sides(462, &mut g);
    }
    assert_eq!(budget, WorkBudget::default());
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    let r = layout(request).expect("a layout within the budget");
    assert!(r.diagnostics.iter().all(|d| d.code != "budget-relaxed"));
    validate::scene(&g, &o, &r.scene).unwrap();
    let m = &r.metrics;
    let rounds = m.refinement_rounds + 1;
    assert!(m.candidates > rounds && m.candidates <= 4 * rounds, "{}", m.candidates);
}

/// Seed 713 (nested groups whose repair rounds turned a linked child's
/// portal off its border-port side, before searches weighed other ends'
/// stubs as crossings; it now needs no refinement round) lays out without
/// the relaxed retry.
/// Its layout does not depend on taking the turned child's hierarchy out
/// of the sweep; `engine::tests::a_turned_portal_takes_its_hierarchy_out_of_the_sweep`
/// asserts that exclusion.
#[test]
fn a_turned_portal_leaves_its_hierarchy_to_the_placement() {
    let (g, o, budget) = generate(713);
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout on the first attempt");
    validate::scene(&g, &o, &r.scene).unwrap();
}

/// Seed 1972 (four nested groups, parallel connectors through all their
/// borders) lays out without the
/// relaxed retry: the ends on its padded node's top side are spaced over
/// the outline they dock on, not over the node's wider bounds, so no line
/// runs through a neighbouring arrowhead (`route-marker`).
#[test]
fn ends_on_a_padded_outline_keep_out_of_each_others_markers() {
    let (g, o, budget) = generate(1972);
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout on the first attempt");
    validate::scene(&g, &o, &r.scene).unwrap();
}

/// Seed 3562 (a group's edge to a flat diamond, its stacked arrowhead on
/// the outermost port of the diamond's incoming side, nodes 0.87 apart) lays
/// out in the default, the base and the wrapping layout: placement keeps
/// the arrowhead's overhang past the diamond's corner off the node beside
/// it (`marker-node`). The assembled scene is validated here, as a release
/// build returns it unchecked.
#[test]
fn an_arrowhead_past_its_node_corner_keeps_off_the_node_beside() {
    for (refinement, wrap_isolated) in [(true, false), (false, false), (true, true)] {
        let (g, mut o, budget) = generate(3562);
        (o.refinement, o.wrap_isolated) = (refinement, wrap_isolated);
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("refinement {refinement}, wrap {wrap_isolated}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("refinement {refinement}, wrap {wrap_isolated}: {e:?}"));
    }
}

/// `FUZZ_SIDES` seed 7143 (two labeled loops on one side of a cylinder, the
/// second's label left to the scope's shelf, and a connector requesting the
/// cylinder's bottom side) lays out: the shelf lies past the stubs docked on
/// the items' bottom sides, so the connector reaches its dock without
/// crossing the shelf's label (`route-label`). The assembled scene is
/// validated here, as a release build returns it unchecked.
#[test]
fn the_label_shelf_keeps_clear_of_stubs_below_the_items() {
    let (mut g, o, budget) = generate(7143);
    if std::env::var("FUZZ_SIDES").is_err() {
        add_requested_sides(7143, &mut g);
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout on the first attempt");
    validate::scene(&g, &o, &r.scene).unwrap();
}

/// Seed 6976 in one lane (a labeled edge into an open group whose box a
/// loop label beside a member grows toward the edge's label) lays out
/// without the relaxed retry: the target's stub is blocked by the label in
/// the label layer before the group, and the space repair widens that gap,
/// beside the blocked end, not the one after the source's rank.
#[test]
fn a_blocked_end_widens_the_gap_beside_it() {
    let (g, o, budget) = shared_seed(6976);
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout on the first attempt");
    validate::scene(&g, &o, &r.scene).unwrap();
}

/// `FUZZ_SIDES` seed 921 (a loop label centred over the end of its node,
/// reaching into the rank gap where the neighbouring node's requested end
/// docks back toward it) lays out without the relaxed retry: a label beside
/// a dock keeps off the stubs docked on the other nodes' sides, so it moves
/// flush with its node instead of over that stub (`blocked-terminal`).
#[test]
fn a_label_beside_a_dock_keeps_off_other_nodes_stubs() {
    let (mut g, o, budget) = generate(921);
    if std::env::var("FUZZ_SIDES").is_err() {
        add_requested_sides(921, &mut g);
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout on the first attempt");
    validate::scene(&g, &o, &r.scene).unwrap();
}

/// `FUZZ_SIDES` seeds 3141, 4970 and 7572 (a label beside its dock, a
/// loop's or a connector's to its own group's border, on a side where other
/// ends dock too) lay out without the relaxed retry: the label leaves a lane
/// per other end of the side between their stubs and itself, where those
/// routes (a loop's return too) turn; with one lane at the stubs' tips a
/// route along it walled the next end's stub in (`no-visibility-path`).
#[test]
fn a_label_beside_a_dock_leaves_lanes_for_the_sides_other_ends() {
    for seed in [3141, 4970, 7572] {
        let (mut g, o, budget) = generate(seed);
        if std::env::var("FUZZ_SIDES").is_err() {
            add_requested_sides(seed, &mut g);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        request.budget.retry_relaxed = false;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_SIDES` seed 2634 (one node, two labeled connectors to its own
/// group requesting its top side) lays out without the relaxed retry: the
/// second label beside the side stacks past the first, its envelope four
/// clearances beyond, so the first route turns at its carrier's end and the
/// second arrives at its own a lane further out; two clearances apart, the
/// carriers met where both routes had to turn (`no-visibility-path`). The
/// seed's drawn budget (165 expansions per connector, no repair round) is
/// too small for its loops, so the default budget lays it out.
#[test]
fn stacked_labels_beside_a_dock_leave_a_lane_between_them() {
    let (mut g, o, _) = generate(2634);
    if std::env::var("FUZZ_SIDES").is_err() {
        add_requested_sides(2634, &mut g);
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout on the first attempt");
    validate::scene(&g, &o, &r.scene).unwrap();
}

/// A route with no visibility path in its first alignment goes straight to
/// the repair it asks for (`engine::finish::alignment_independent`): no
/// other alignment is routed first. Seed 7033: two repair rounds, at most
/// two solves in each of its three rounds (seed 864, before it, lays out in
/// its first round since a loop's label stays between its ports; seed 183
/// since stacked labels beside a dock leave a lane between them; the suite
/// case fuzz-elk-random-613 since a label beside a dock leaves lanes for
/// the side's other ends).
#[test]
fn a_failure_no_alignment_avoids_goes_straight_to_repair() {
    let (g, o, budget) = generate(7033);
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout after the repair");
    validate::scene(&g, &o, &r.scene).unwrap();
    let m = &r.metrics;
    assert_eq!(m.refinement_rounds, 2);
    assert!(m.candidates <= 2 * (m.refinement_rounds + 1), "{} solves", m.candidates);
}

/// `FUZZ_CELLS` seeds 462 and 933 (authored cells, node loops) lay out
/// only in the last pass, loops on their documented sides, which keeps the
/// authored placement and turns the borders a topology repair names
/// (`Repairs::apply`).
#[test]
fn authored_cells_lay_out_in_the_documented_loops_pass() {
    for seed in [462, 933] {
        let (mut g, mut o, budget) = generate(seed);
        if std::env::var("FUZZ_CELLS").is_err() {
            add_cells(seed, &mut g, &mut o);
        }
        assert_eq!(o.placement, Placement::Cells);
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap();
    }
}

/// Closed groups' portals dock where their parents' port orders filed
/// them, beside a group too (`attach::assign_portals` asserts it in debug
/// builds, with the faces before placement against the placed ranks): a
/// sample of seeds nested and in one lane, whatever their outcome.
#[test]
fn closed_portals_dock_as_ordered_in_both_modes() {
    for seed in 0..80 {
        for (g, o, budget) in [generate(seed), shared_seed(seed)] {
            let mut request = LayoutRequest::new(&g, &o);
            request.budget = budget;
            let _ = layout(request);
        }
    }
}

/// Contract-valid input never yields `InvalidGeometry`: the engine must not
/// build a scene its own validator rejects (search and budget failures are
/// expected failure modes, an invalid scene is an engine bug). Nested and
/// in one lane (shared layers).
#[test]
fn valid_inputs_never_yield_invalid_geometry() {
    let mut new = vec![];
    let mut fixed = vec![];
    for seed in PROPERTY_SEEDS {
        for (nested, (g, o, budget)) in [(true, generate(seed)), (false, shared_seed(seed))] {
            let mut request = LayoutRequest::new(&g, &o);
            request.budget = budget;
            let invalid = match layout(request) {
                Err(LayoutError::InvalidGeometry(ds)) => Some(ds[0].code.clone()),
                _ => None,
            };
            match (invalid, KNOWN_INVALID_GEOMETRY.contains(&seed)) {
                (Some(code), false) => new.push((seed, nested, code)),
                (None, true) => fixed.push((seed, nested)),
                _ => {}
            }
        }
    }
    assert!(new.is_empty(), "seeds newly ending in InvalidGeometry: {new:?}");
    assert!(
        fixed.is_empty(),
        "seeds no longer ending in InvalidGeometry, remove them from KNOWN_INVALID_GEOMETRY: {fixed:?}"
    );
}

/// With terminal labels, every success validates, a collapsed or oversized
/// label is invalid input, and a graph that lays out without its terminal
/// labels fails with them only for want of room for one.
#[test]
fn terminal_labels_never_yield_invalid_geometry() {
    let mut unexpected = vec![];
    let (mut rejected, mut laid_out) = (0, 0);
    for seed in 0..150 {
        let (plain, o, _) = generate(seed);
        let mut g = plain.clone();
        add_terminal_labels(seed, &mut g);
        let result = layout(LayoutRequest::new(&g, &o));
        if invalid_terminal_label(&g) {
            rejected += 1;
            if !matches!(result, Err(LayoutError::InvalidInput(_))) {
                unexpected.push((seed, format!("{:?}", result.map(|_| ()))));
            }
            continue;
        }
        let plain_ok = layout(LayoutRequest::new(&plain, &o)).is_ok();
        match result {
            Ok(result) => {
                validate::scene(&g, &o, &result.scene).expect("a success validates");
                laid_out += 1;
            }
            Err(LayoutError::SearchExhausted(d)) if d.code == "terminal-label-room" => {}
            Err(e) if !plain_ok && !matches!(e, LayoutError::InvalidGeometry(_)) => {}
            Err(e) => unexpected.push((seed, code(&e))),
        }
    }
    assert!(unexpected.is_empty(), "unexpected outcomes: {unexpected:?}");
    assert!(rejected > 0 && laid_out > 100, "{rejected} rejected, {laid_out} laid out");
}

/// Seeds whose loops are crowded with terminal labels on members of tight
/// groups: a loop's labels reserve their extent on the sides across its
/// own, so each finds room (`terminal-label-room`).
#[test]
fn crowded_loop_terminal_labels_lay_out() {
    for seed in [79, 1062, 1130, 1442] {
        let (mut g, o, budget) = generate(seed);
        add_terminal_labels(seed, &mut g);
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let result = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
        validate::scene(&g, &o, &result.scene).expect("a success validates");
    }
}

/// In lane seed 1203 two alignments could route every loop and identify the
/// obstructing marker, while the other two failed to find a path. Repairing
/// the marker lets a finished alignment validate on the next round.
#[test]
fn a_finished_alignment_guides_the_repair_for_crowded_loops() {
    let (mut g, mut o, budget) = generate(1203);
    if !o.lanes {
        add_lanes(1203, &mut g, &mut o);
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    let result = layout(request).unwrap();
    validate::scene(&g, &o, &result.scene).unwrap();
}

/// Seed 1168 lays out without `route-marker`: closed groups order their
/// portals by their inner ends.
#[test]
fn seed_1168_lays_out() {
    let (g, o, budget) = generate(1168);
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    let result = layout(request).unwrap_or_else(|e| panic!("seed 1168: {}", code(&e)));
    validate::scene(&g, &o, &result.scene).expect("a success validates");
}

/// Seed 5071 in one lane lays out without `shared-track`: a planned route
/// keeps off another end's dock-to-stub run (an edge from its group to a
/// member docks on the line another connector reaches that member on).
#[test]
fn planned_routes_keep_off_other_ends_stubs() {
    let (g, o, budget) = shared_seed(5071);
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    let r = layout(request).unwrap_or_else(|e| panic!("seed 5071: {}", code(&e)));
    validate::scene(&g, &o, &r.scene).expect("a success validates");
}

/// Seeds with a loop on one of a same-rank pair linked by a flat edge lay
/// out without `shared-track`: the loop keeps off the side the flat edge
/// docks on, where the neighbour's stub comes in across one node gap
/// (plain 2019, 4302, 4984, 5544, 6724, 7357; lane mode 1927, 2052).
#[test]
fn loops_keep_off_flat_edge_sides() {
    let lanes = [1927, 2052];
    for seed in [2019, 4302, 4984, 5544, 6724, 7357].into_iter().chain(lanes) {
        let (mut g, mut o, budget) = generate(seed);
        if lanes.contains(&seed) && !o.lanes {
            add_lanes(seed, &mut g, &mut o);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
    }
}

/// Seeds lay out without `shared-track` where a labeled connector's carrier
/// starts on another end's stub (plain 7076; requested sides 2054, a loop's
/// label): only the segment's own stubs are open to its search, not every
/// stub its search ends meet.
#[test]
fn a_carrier_end_on_another_stub_keeps_that_stub_closed() {
    for (seed, sides) in [(7076, false), (2054, true)] {
        let (mut g, o, budget) = generate(seed);
        if sides && std::env::var("FUZZ_SIDES").is_err() {
            add_requested_sides(seed, &mut g);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
    }
}

/// Seeds whose loop label beside a member of an open group would grow the
/// group's box over another connector's label lay out without
/// `label-group`: such a label goes to the shelf (lane mode 4685, 5060,
/// 6201, 6258; in one lane 6198).
#[test]
fn a_loop_label_grows_no_open_box_over_another_label() {
    for (seed, lanes) in [(4685, true), (5060, true), (6201, true), (6258, true), (6198, false)] {
        let (mut g, mut o, budget) = generate(seed);
        if !o.lanes {
            if lanes {
                add_lanes(seed, &mut g, &mut o);
            } else {
                in_one_lane(&mut g, &mut o);
            }
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
    }
}

/// Seeds with several labeled loops on one small node lay out without
/// `label-overlap`: the shelf row clears the labels already placed beside
/// the node's docks (plain and base layout 4444, 6633; lane mode and in
/// one lane 671).
#[test]
fn the_shelf_clears_labels_beside_docks() {
    for seed in [4444, 6633, 671] {
        for (refinement, lanes, one) in [(true, false, false), (false, false, false), (true, true, false), (true, false, true)] {
            let (mut g, mut o, budget) = generate(seed);
            if lanes && !o.lanes {
                add_lanes(seed, &mut g, &mut o);
            }
            if one && !o.lanes {
                in_one_lane(&mut g, &mut o);
            }
            o.refinement = refinement;
            let mut request = LayoutRequest::new(&g, &o);
            request.budget = budget;
            let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
            validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
        }
    }
}

/// Seeds where another connector's stub ends where a segment's own stub
/// does (facing it on one line) lay out without `shared-track`: only a
/// merged port's run, from the same dock, is open to the segment's search
/// (plain 2352, 6529; in one lane 5501).
#[test]
fn a_stub_meeting_another_stub_stays_closed() {
    for (seed, one) in [(2352, false), (6529, false), (5501, true)] {
        let (g, o, budget) = if one { shared_seed(seed) } else { generate(seed) };
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
    }
}

/// Seeds with ends of two connectors facing each other on one line, their
/// stubs overlapping, lay out without `shared-track`: the stubs part a
/// clearance apart (plain 1558, a group's own portal on its member's dock
/// line; requested sides 1740, flat ends across a node gap, and 6677, 7601).
#[test]
fn facing_stubs_of_two_connectors_lay_out() {
    for (seed, sides) in [(1558, false), (1740, true), (6677, true), (7601, true)] {
        let (mut g, o, budget) = generate(seed);
        if sides && std::env::var("FUZZ_SIDES").is_err() {
            add_requested_sides(seed, &mut g);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
    }
}

/// Seeds of `generate` (0..2400) that end in `hard-rank-cycle`: each one's
/// rank constraints alone form a cycle in one scope (contradictory input,
/// not an engine failure). Keep in step with the fuzz.
const CONTRADICTORY_RANKS: &[u64] = &[111, 114, 196, 398, 493, 1368, 1704, 1802, 1806, 1856];

#[test]
fn hard_rank_cycles_are_contradictory_constraints() {
    for &seed in CONTRADICTORY_RANKS {
        let (g, o, budget) = generate(seed);
        let constraints = &g.semantic.rank_constraints;
        // Some constraint reaches its own source through constraints.
        let cyclic = constraints.iter().any(|start| {
            let mut seen = vec![start.target];
            let mut at = 0;
            while at < seen.len() {
                let here = seen[at];
                at += 1;
                for c in constraints.iter().filter(|c| c.source == here) {
                    if !seen.contains(&c.target) {
                        seen.push(c.target);
                    }
                }
            }
            seen.contains(&start.source)
        });
        assert!(cyclic, "seed {seed}: no cycle among the rank constraints");
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        match layout(request) {
            Err(LayoutError::ConstraintConflict(d)) => assert_eq!(d.code, "hard-rank-cycle"),
            other => panic!("seed {seed}: {:?}", other.map(|_| ())),
        }
    }
}

/// Seeds that lay out with the default budget in one lane: a group
/// loop docked on its reserved side (1144), a stub that a label could block
/// at the end the space demand does not name (713), arrowheads of anchors
/// close to their markers (1988; tiny spacing), a candidate whose content
/// could leave the root's box before the bounds take it (824), searches
/// the trunks of their merged ports could seal off (445, 1754, 2336); 145
/// lays out on the relaxed retry.
#[test]
fn default_budget_failures_lay_out() {
    let relaxed = |seed: u64| {
        let (g, o, _) = shared_seed(seed);
        let result = layout(LayoutRequest::new(&g, &o)).unwrap_or_else(|e| panic!("{seed}: {e}"));
        result.diagnostics.iter().any(|d| d.code == "budget-relaxed")
    };
    for seed in [445, 713, 824, 1144, 1754, 1988, 2336] {
        assert!(!relaxed(seed), "seed {seed}");
        // Nested, they lay out too.
        let (g, o, _) = generate(seed);
        layout(LayoutRequest::new(&g, &o)).unwrap_or_else(|e| panic!("{seed} nested: {e}"));
    }
    assert!(relaxed(145));
}

/// The relaxed retry's result counts the failed first attempt's work too:
/// more candidates than the retry alone (the layout with the relaxed
/// budget and no retry), in one lane (`default_budget_failures_lay_out`).
#[test]
fn a_relaxed_retry_counts_the_failed_attempt() {
    let (g, o, _) = shared_seed(145);
    let both = layout(LayoutRequest::new(&g, &o)).unwrap();
    assert!(both.diagnostics.iter().any(|d| d.code == "budget-relaxed"));
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = WorkBudget::default().relaxed();
    let retry = layout(request).unwrap();
    let (m, r) = (&both.metrics, &retry.metrics);
    assert!(m.candidates > r.candidates, "{m:?} {r:?}");
}

/// Seeds of `generate` with many loops on one small node that failed even
/// on the relaxed retry: 268 (13 loops on a 43x36 ellipse), 278 (7 on a
/// 10x20 diamond in a group) and 753 (11 on a 46x39 diamond) found no
/// terminal (`blocked-terminal`); 1770 (9 on a 9x37 ellipse in a group
/// that declares a direction) routed a loop through another's marker
/// clearance (`route-marker`). They lay out with the default budget since a
/// crowded node grows to its port demand (`grow`; a loop's ends take the
/// full marker pitch even where they stack) and every loop end keeps a port
/// of its own. In the default mode,
/// nested, as every test
/// here that calls `generate` without setting a mode.
#[test]
fn crowded_loop_seeds_lay_out() {
    for seed in [268, 278, 753, 1770] {
        let (g, o, _) = generate(seed);
        let result = layout(LayoutRequest::new(&g, &o)).unwrap_or_else(|e| panic!("seed {seed}: {}", code(&e)));
        validate::scene(&g, &o, &result.scene).expect("a success validates");
        // With the default budget, not the relaxed retry.
        assert!(!result.diagnostics.iter().any(|d| d.code == "budget-relaxed"), "seed {seed}");
        let grown = result.scene.nodes.iter().any(|n| {
            let m = g.node(n.id).size;
            n.outline.width > m.width + 1e-9 || n.outline.height > m.height + 1e-9
        });
        assert!(grown, "seed {seed}: the crowded node keeps its measured size");
        // Every loop end docks at a point of its own (none merges).
        let mut docks: Vec<(f64, f64)> = result
            .scene
            .edges
            .iter()
            .filter(|e| g.semantic.edges.iter().any(|s| s.id == e.id && s.source == s.target))
            .flat_map(|e| [e.points[0], e.points[e.points.len() - 1]])
            .map(|p| (p.x, p.y))
            .collect();
        let ends = docks.len();
        assert!(ends >= 14, "seed {seed}: {ends} loop ends");
        docks.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        docks.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
        assert_eq!(docks.len(), ends, "seed {seed}: loop ends share a port");
    }
}

/// The fuzz covers same-rank pairs and flat edges between them.
#[test]
fn fuzz_covers_same_rank_pairs_and_flat_edges() {
    let (mut pairs, mut flat) = (0, 0);
    for seed in 0..2400 {
        let (g, _, _) = generate(seed);
        let Some(c) = g.semantic.same_rank_constraints.first() else {
            continue;
        };
        pairs += 1;
        let ends = [c.first, c.second];
        if g.semantic
            .edges
            .iter()
            .any(|e| e.visible && ends.contains(&e.source) && ends.contains(&e.target) && e.source != e.target)
        {
            flat += 1;
        }
    }
    eprintln!("same-rank seeds {pairs}, with a flat edge {flat}");
    assert!(pairs >= 200 && flat >= 150, "{pairs} pairs, {flat} flat");
}

/// A labeled connector whose corridor changes column is a chain through its label's carrier: generated seeds
/// whose single candidate routes such chains lay out validly, and every
/// labeled route runs through its label (as
/// `labeled_chains_follow_their_order_through_the_carrier` in
/// `tests/regressions` checks without chains). Some of the seeds route a
/// chain (the test requires one).
#[test]
fn labeled_chains_run_through_their_labels() {
    let mut chains = 0;
    for seed in [1470, 1676, 1700, 4423, 4588, 6161] {
        let (g, o, budget) = generate(seed);
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        request.budget.candidates = 1;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        validate::scene(&g, &o, &r.scene).unwrap();
        chains += r.metrics.routing.label_chain;
        for label in &r.scene.labels {
            // An invisible edge's label has no route to run through.
            let Some(route) = r.scene.edges.iter().find(|e| e.id == label.edge) else {
                continue;
            };
            let through = (route.points.windows(2)).any(|p| label.bounds.intersects_segment(p[0], p[1]));
            assert!(through, "seed {seed} edge {:?}", label.edge);
        }
    }
    assert!(chains > 0, "no labeled chain exercised");
}
/// Lane-mode seed 8130: its label-ranked layering exceeds the working
/// vertex budget and the dense one fits, so the first attempt places the
/// dense one (`engine::ordering::order`) and fails only in the routing.
#[test]
fn a_layering_over_the_vertex_budget_falls_back_to_the_dense_one() {
    let (mut g, mut o, budget) = generate(8130);
    if std::env::var("FUZZ_LANES").is_err() {
        add_lanes(8130, &mut g, &mut o);
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let error = layout(request).expect_err("no layout within the budget");
    assert_eq!(code(&error), "SearchExhausted/search-state-cap");
}
/// Lane-mode seed 1010 (labeled loops, two on one side): a loop label
/// left to the shelf stays in its lane, past the lane's end along the
/// flow, so the loop never leaves its lane (`blocked-terminal` otherwise).
#[test]
fn a_shelved_loop_label_stays_in_its_lane() {
    let (mut g, mut o, budget) = generate(1010);
    if std::env::var("FUZZ_LANES").is_err() {
        add_lanes(1010, &mut g, &mut o);
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout on the first attempt");
    validate::scene(&g, &o, &r.scene).unwrap();
}
/// Lays out lane-mode `seed` (lanes added outside `FUZZ_LANES`) and
/// validates the scene.
fn lane_seed_lays_out(seed: u64) {
    let (mut g, mut o, budget) = generate(seed);
    if std::env::var("FUZZ_LANES").is_err() {
        add_lanes(seed, &mut g, &mut o);
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    validate::scene(&g, &o, &r.scene).unwrap();
}
/// Lane-mode seeds 3569 and 4238 (five labeled loops on one node): a loop
/// label on the lane's shelf keeps room around it inside the lane for its
/// loop's carrier and return (`blocked-terminal` otherwise).
#[test]
fn a_lane_shelf_keeps_room_for_its_loop() {
    lane_seed_lays_out(3569);
    lane_seed_lays_out(4238);
}
/// Lane-mode seed 658: a repair turns a closed group's portals onto its
/// sides; the lane keeps their stubs and a track beside them inside, as
/// it does a loop's (`no-visibility-path` otherwise: the stubs lay
/// outside the lane, past its padding).
#[test]
fn a_side_portal_keeps_its_stub_in_the_lane() {
    lane_seed_lays_out(658);
}
/// Seeds 2403 and 3823 in one lane, lane-mode seeds 3823 and 5629: a loop
/// label beside a member goes to the shelf when the open owner's box,
/// grown over it (past its title band), or a box around that would take
/// in an item or another box (`node-overlap`, `label-group` otherwise;
/// lane seed 5629 then lays out in the relaxed retry, as in plain mode).
#[test]
fn a_box_grows_over_a_loop_label_only_where_it_covers_nothing() {
    for seed in [2403, 3823] {
        let (g, o, budget) = shared_seed(seed);
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        request.budget.retry_relaxed = false;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        validate::scene(&g, &o, &r.scene).unwrap();
    }
    lane_seed_lays_out(3823);
    lane_seed_lays_out(5629);
}
/// Lane-mode seed 1092 (lanes padded below a clearance): a member keeps a
/// clearance inside a border its lane shares, so a stub docking at its
/// corner keeps one from the member across the border (`route-node`
/// otherwise).
#[test]
fn a_member_keeps_a_clearance_from_a_shared_lane_border() {
    lane_seed_lays_out(1092);
}
/// Lane-mode seed 7567: a labeled connector inside a group in a lane,
/// owned by that group's scope, keeps its label outside the groups of that
/// scope (`label-group` otherwise: only the layout's own scope has lanes
/// to put such a label in).
#[test]
fn a_label_in_a_lanes_group_stays_outside_its_groups() {
    lane_seed_lays_out(7567);
}
/// Lane-mode seed 3223: a loop label beside a member grows its open
/// owner's box; the box around it grows over it with its title at the top
/// (`title-overlap` otherwise).
#[test]
fn a_box_around_a_grown_box_keeps_its_title_clear() {
    lane_seed_lays_out(3223);
}
/// Lane-mode seed 4034: a loop label beside a member grows its open
/// owner's box and the boxes around it; none of those may take in a label
/// placed outside it either (`label-group` otherwise).
#[test]
fn a_grown_box_takes_in_no_outside_label() {
    lane_seed_lays_out(4034);
}
/// Seed 1044: a short side's wide arrowhead (9.7 px across a 2.3 px tall
/// node) reaches past the node's corner; the loop label beside the side
/// across clears it too (`marker-label` otherwise).
#[test]
fn a_label_beside_a_dock_clears_arrowheads_past_the_corner() {
    let (g, o, budget) = generate(1044);
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    request.budget.retry_relaxed = false;
    let r = layout(request).expect("a layout on the first attempt");
    validate::scene(&g, &o, &r.scene).unwrap();
    // The first candidate lays out (before the label left lanes for the
    // side's other ends, it took three, the first two discarded).
    assert_eq!(r.metrics.candidates, 1);
}

/// `FUZZ_CELLS` seeds 21, 101 and 203 (authored cells, thin nodes whose
/// faced sides hold several hollow arrowheads) lay out: their nodes grow
/// to the ends' demand as in layered placement (`grow`), so no line runs
/// through a neighbouring arrowhead (`route-marker`).
#[test]
fn authored_cells_grow_crowded_nodes() {
    for seed in [21, 101, 203] {
        let (mut g, mut o, budget) = generate(seed);
        if std::env::var("FUZZ_CELLS").is_err() {
            add_cells(seed, &mut g, &mut o);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_CELLS` seeds 35, 264 and 353 (authored cells, items stacked in
/// one cell at a small `cell_gap`): a stub between two stacked items
/// reached into its neighbour. The space repairs widen a stack's gaps as
/// they widen the gaps between tracks, so a repair round gives it room.
#[test]
fn authored_cells_repairs_widen_stacked_gaps() {
    for seed in [35, 264, 353] {
        let (mut g, mut o, budget) = generate(seed);
        if std::env::var("FUZZ_CELLS").is_err() {
            add_cells(seed, &mut g, &mut o);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_CELLS` seeds 58, 125, 545, 564, 818, 928, 1432 and 1645 (authored
/// cells, several portals on one group side): a group as wide as its title
/// left its top side a few pixels beside the title, so its portals docked on
/// one point, through each other's arrowheads or tracks. Authored groups
/// grow each portal side as derived tracks do (`grid::port_room`).
#[test]
fn authored_cells_grow_group_sides_for_their_portals() {
    for seed in [58, 125, 545, 564, 818, 928, 1432, 1645] {
        let (mut g, mut o, budget) = generate(seed);
        if std::env::var("FUZZ_CELLS").is_err() {
            add_cells(seed, &mut g, &mut o);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// Seed 2535 (default and base layout): a 6.6 x 4.6 node, point-like, takes
/// four arrivals with unequal markers and two loops. A junction merges only
/// equal ends, so the node grows to their ports (`grow`); kept at its size,
/// an arrival spilled beside a loop on a 4.6 px side and the loop's route
/// ran through its arrowhead (`route-marker`).
#[test]
fn a_point_like_node_with_unequal_ends_grows() {
    let (g, mut o, budget) = generate(2535);
    for refinement in [true, false] {
        o.refinement = refinement;
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("refinement {refinement}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("refinement {refinement}: {e:?}"));
    }
}

/// Seed 3942 in one lane (default and base layout): an 8.9 px arrowhead
/// on the 4.2 px tall side of a node overhung it into a 0.3 px node gap,
/// where the stub of the node beside it ran through it (`route-marker`). A
/// side narrower than its widest marker grows to it (`grow`).
#[test]
fn a_side_grows_to_its_widest_arrowhead() {
    let (g, mut o, budget) = shared_seed(3942);
    for refinement in [true, false] {
        o.refinement = refinement;
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("refinement {refinement}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("refinement {refinement}: {e:?}"));
    }
}

/// `FUZZ_CELLS` seed 1965 (authored cells, a scope with a label shelf): a
/// label beside its connector's leg reached into the shelf's band, where the
/// shelf's first label, placed without looking at earlier ones, overlapped
/// it (`label-overlap`). Leg labels keep above the shelf (`labels::place`).
#[test]
fn authored_cells_leg_labels_keep_off_the_shelf() {
    let (mut g, mut o, budget) = generate(1965);
    if std::env::var("FUZZ_CELLS").is_err() {
        add_cells(1965, &mut g, &mut o);
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    let r = layout(request).expect("a layout");
    validate::scene(&g, &o, &r.scene).unwrap();
}

/// `FUZZ_CELLS` seeds 1570 and 1472 (authored cells, a label shelf below
/// items whose loops dock on their bottom sides): the shelf started right
/// below the last row, so a loop's stub ran through its first label
/// (`route-label`) or found no room (`blocked-terminal`). The shelf now
/// lies below the scope's bottom padding (`authored::boxes`).
#[test]
fn authored_cells_shelves_leave_the_padding_to_bottom_stubs() {
    for seed in [1570, 1472] {
        let (mut g, mut o, budget) = generate(seed);
        if std::env::var("FUZZ_CELLS").is_err() {
            add_cells(seed, &mut g, &mut o);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_DERIVED` seeds 753, 2480, 2535, 2855, 3167, 3877 and 4289, with
/// `FUZZ_SIDES` 7 and 3405 (a derived grid, nodes too small for their
/// ends: a 3-unit-high side holding an arrowhead and another end, a loop
/// crowd): grid nodes kept their measured sizes, so ports sat closer than
/// their markers (`route-marker`, `marker-node`) or found no room
/// (`blocked-terminal`). Grid nodes grow like layered ones (`grow`).
#[test]
fn derived_grid_nodes_grow_to_their_ends() {
    for (seed, sides) in [753, 2480, 2535, 2855, 3167, 3877, 4289]
        .map(|s| (s, false))
        .into_iter()
        .chain([(7, true), (3405, true)])
    {
        let (mut g, mut o, budget) = generate(seed);
        if std::env::var("FUZZ_DERIVED").is_err() {
            drop_layered(&mut g);
            o.placement = Placement::Grid;
        }
        // `generate` adds the sides itself under `FUZZ_SIDES`.
        let sided = std::env::var("FUZZ_SIDES").is_ok();
        if !sides && sided {
            continue;
        }
        if sides && !sided {
            add_requested_sides(seed, &mut g);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_DERIVED` seed 737 (a derived grid, two edges ending on one empty
/// group from above it): the grid placed both border ports at the top of
/// the group's side, apart by two clearances but not by the arrowhead
/// between them (`route-marker`). Kept places on a grid clear the markers
/// of edges ending on the group (`attach::keep_border_places`).
#[test]
fn derived_grid_group_ends_clear_their_markers() {
    let (mut g, mut o, budget) = generate(737);
    if std::env::var("FUZZ_DERIVED").is_err() {
        drop_layered(&mut g);
        o.placement = Placement::Grid;
    }
    let mut request = LayoutRequest::new(&g, &o);
    request.budget = budget;
    let r = layout(request).expect("a layout");
    validate::scene(&g, &o, &r.scene).unwrap();
}

/// `FUZZ_DERIVED` seeds 549, 1361, 1859, 4586 and 9806, with `FUZZ_SIDES`
/// 1859, 3659, 4160, 9806, 10707 and 11934, and `FUZZ_CELLS` seed 5417 (a
/// grid scope whose label carriers met a loop, jdi #457, #131): labels were
/// placed off the stubs the flow's sides predict, but a loop docks on a side
/// of its own (seed 1859 shrunk: a loop on an ellipse's top side, an
/// invisible connector's label above it, `route-label`), so carriers sat on
/// its route or arrowheads, or blocked its stubs (`blocked-terminal`). The
/// carriers keep off every end's planned side (`spacing::plan`).
#[test]
fn grid_label_carriers_keep_off_loop_sides() {
    // The probe modes generate other graphs for these seeds.
    if ["FUZZ_DERIVED", "FUZZ_CELLS", "FUZZ_SIDES"].iter().any(|v| std::env::var(v).is_ok()) {
        return;
    }
    let derived = [549, 1361, 1859, 4586, 9806].map(|s| (s, false, false));
    let sided = [1859, 3659, 4160, 9806, 10707, 11934].map(|s| (s, true, false));
    for (seed, sides, cells) in derived.into_iter().chain(sided).chain([(5417, false, true)]) {
        let (mut g, mut o, budget) = generate(seed);
        if cells {
            add_cells(seed, &mut g, &mut o);
        } else {
            drop_layered(&mut g);
            o.placement = Placement::Grid;
            if sides {
                add_requested_sides(seed, &mut g);
            }
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_CELLS` seeds 3185, 3819, 3831, 7443 and 9816 (authored cells
/// closer than the clearance, jdi #456): a stub ran through the thin node
/// beside its own or its clearance, or a dock on a group's border lay
/// within a neighbouring node's clearance (`route-node`). `FUZZ_CELLS` 6883
/// and 11435, `FUZZ_DERIVED` 3989, 6222 and 6883, `FUZZ_SIDES` 6883 (thin
/// slanted nodes whose stubs ran through another end's arrowhead,
/// `route-marker`). A grid end whose stub meets an obstacle besides its own
/// item, or whose dock on its group's border lies in a neighbour's
/// clearance, asks for room (`routing::assemble`).
#[test]
fn grid_routes_keep_off_neighbouring_items() {
    // The probe modes generate other graphs for these seeds.
    if ["FUZZ_DERIVED", "FUZZ_CELLS", "FUZZ_SIDES"].iter().any(|v| std::env::var(v).is_ok()) {
        return;
    }
    // (seed, authored cells, requested sides)
    let cells = [3185, 3819, 3831, 6883, 7443, 9816, 11435].map(|s| (s, true, false));
    let derived = [3989, 6222, 6883].map(|s| (s, false, false));
    for (seed, cells, sides) in cells.into_iter().chain(derived).chain([(6883, false, true)]) {
        let (mut g, mut o, budget) = generate(seed);
        if cells {
            add_cells(seed, &mut g, &mut o);
        } else {
            drop_layered(&mut g);
            o.placement = Placement::Grid;
            if sides {
                add_requested_sides(seed, &mut g);
            }
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_CELLS` seeds 3949, 5889, 7881, 8147 and 11171 (authored cells,
/// several edges ending on one group from one side, jdi #456): kept border
/// places on an authored grid left two such ends closer than the arrowhead
/// between them (`route-marker`) or no room for a stub (`blocked-terminal`).
/// They clear those markers as on a derived grid (seed 737,
/// `attach::keep_border_places`).
#[test]
fn authored_cells_group_ends_clear_their_markers() {
    for seed in [3949, 5889, 7881, 8147, 11171] {
        let (mut g, mut o, budget) = generate(seed);
        if std::env::var("FUZZ_CELLS").is_err() {
            add_cells(seed, &mut g, &mut o);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_DERIVED` seeds 7684, 17853 and 18409, with `FUZZ_SIDES` 18409 (a
/// derived grid, jdi #131): a loop's label sat above an 8-px cylinder,
/// clear of the loop's side's arrowheads, but the 10-px arrowhead of an end
/// on the cylinder's left side reached past its top corner into the label
/// (`marker-label`, seed 7684). A loop label beside its item also clears
/// the arrowheads of the sides across (`labels::place`).
#[test]
fn derived_grid_loop_labels_clear_arrowheads_past_the_corner() {
    if ["FUZZ_CELLS", "FUZZ_SIDES", "FUZZ_DERIVED"].iter().any(|v| std::env::var(v).is_ok()) {
        return;
    }
    for (seed, sides) in [(7684, false), (17853, false), (18409, false), (18409, true)] {
        let (mut g, mut o, budget) = generate(seed);
        drop_layered(&mut g);
        o.placement = Placement::Grid;
        if sides {
            add_requested_sides(seed, &mut g);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

/// `FUZZ_CELLS` seeds 3153 and 19463 (authored cells, a 1.4-px cylinder
/// holding a wide arrowhead beside another end): the stub check asks for
/// room no repair gives, as both ends share one short side. The last round
/// of the last attempt routes such stubs as they lie (`Repairs::loose_stubs`):
/// the layout keeps the drawing it made before the check (an arrowhead
/// touching a route) instead of failing. A debug build checks the scene and
/// reports that drawing's defect.
#[test]
fn authored_cells_draw_stubs_no_repair_parts() {
    for seed in [3153, 19463] {
        let (mut g, mut o, budget) = generate(seed);
        if std::env::var("FUZZ_CELLS").is_err() {
            add_cells(seed, &mut g, &mut o);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        match layout(request) {
            Ok(_) => {}
            Err(LayoutError::InvalidGeometry(_)) if cfg!(debug_assertions) => {}
            Err(e) => panic!("seed {seed}: {e:?}"),
        }
    }
}

/// `FUZZ_DERIVED` seeds 1150 and 13439, with `FUZZ_SIDES` 7592 and 13013
/// (jdi #599): the carriers predicted on the ends' planned sides found no
/// leg where the flow's sides had one (seed 13013 shrunk: a connector
/// leaving an ellipse's left side for a group border level with it has its
/// only leg in the stubs' gap), and the shelf carrier's detour blocked
/// another route; a derived grid's passes run once more with flow-side
/// carriers. `FUZZ_SIDES` seed 18116: a shelf label below a flat node met
/// the arrowhead reaching past the node's corner; the shelf starts below
/// it (which also lays out `FUZZ_DERIVED` seed 5417, `label-overlap`).
#[test]
fn derived_grid_carriers_fall_back_to_flow_sides() {
    // The probe modes generate other graphs for these seeds.
    if ["FUZZ_DERIVED", "FUZZ_CELLS", "FUZZ_SIDES"].iter().any(|v| std::env::var(v).is_ok()) {
        return;
    }
    let derived = [1150, 5417, 13439].map(|s| (s, false));
    let sided = [7592, 13013, 18116].map(|s| (s, true));
    for (seed, sides) in derived.into_iter().chain(sided) {
        let (mut g, mut o, budget) = generate(seed);
        drop_layered(&mut g);
        o.placement = Placement::Grid;
        if sides {
            add_requested_sides(seed, &mut g);
        }
        let mut request = LayoutRequest::new(&g, &o);
        request.budget = budget;
        let r = layout(request).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
    }
}

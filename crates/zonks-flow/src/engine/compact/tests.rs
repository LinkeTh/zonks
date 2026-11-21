use super::*;
use crate::engine::{Component, solve};
use crate::hierarchy::Hierarchy;
use crate::repair::Repairs;
use crate::route::Router;
use crate::select::{CandidateSpec, Structure};
use std::collections::BTreeMap;

/// A start node above a titled group of three targets (the flowchart case
/// `flow-forest-svg/three-targets`): the group's content sits off its centre.
fn three_targets() -> MeasuredGraph {
    let mut graph = MeasuredGraph::default();
    let mut group = GroupMeasurement::new(0);
    group.title = Some(Size::new(40.0, 24.0));
    graph.add_group(Group::new(0), group);
    graph.add_node(Node::new(0), NodeMeasurement::new(0, 80.0, 40.0));
    for n in 1..4 {
        let mut node = Node::new(n);
        node.parent = Some(GroupId(0));
        graph.add_node(node, NodeMeasurement::new(n, 100.0 + 20.0 * n as f64, 40.0));
        graph.add_edge(
            Edge::new(n - 1, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(n))),
            EdgeMeasurement::new(n - 1),
        );
    }
    graph
}

/// The first initial candidate, before compaction.
fn solved(graph: &MeasuredGraph, options: &LayoutOptions) -> Candidate {
    let request = LayoutRequest::new(graph, options);
    let h = Hierarchy::build(graph, options).unwrap();
    let cx = Component {
        request: &request,
        orders: &crate::scope::Orders::default(),
        h: &h,
        structure: Structure::Sparse,
        scratch: Default::default(),
    };
    solve(
        &cx,
        &Repairs::default(),
        &mut BTreeMap::new(),
        CandidateSpec::initial(0),
        None,
        &mut Router::new(request.budget, options.edge_clearance),
    )
    .unwrap()
}

#[test]
fn compaction_narrows_and_keeps_titles_in_their_groups() {
    let graph = three_targets();
    let options = LayoutOptions::default();
    let mut best = solved(&graph, &options);
    let before = best.clone();
    compact(&graph, &options, &mut best, 0).unwrap();
    assert!(best.scene.bounds.width + options.edge_clearance <= before.scene.bounds.width);
    assert!(best.diagnostics.is_empty());
    validate::built(&graph, &options, &best.scene).unwrap();
    for (new, old) in best.scene.groups.iter().zip(&before.scene.groups) {
        assert!(new.bounds.width <= old.bounds.width + EPSILON);
        let title = new.title.unwrap();
        assert!(title.x >= new.bounds.x && title.right() <= new.bounds.right());
    }
    let mut metrics = QualityMetrics::default();
    measure(&best.scene, &mut metrics).unwrap();
    assert_eq!(metrics.crossings, best.metrics.crossings);
    assert_eq!(metrics.bends, best.metrics.bends);
    assert_eq!(metrics.area, best.metrics.area);
}

/// A component without groups compacts as well (the flowchart case
/// `layout-tests/simple-graph`: a feedback edge round a fork).
#[test]
fn an_ungrouped_component_compacts() {
    let mut graph = MeasuredGraph::default();
    for n in 0..4 {
        graph.add_node(Node::new(n), NodeMeasurement::new(n, 152.0, 45.0));
    }
    for (i, (s, t)) in [(0, 1), (1, 2), (1, 3), (2, 0)].into_iter().enumerate() {
        let mut m = EdgeMeasurement::new(i as u32);
        m.target_marker = Marker {
            length: 14.5,
            width: 14.0,
            stacks: false,
        };
        graph.add_edge(Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))), m);
    }
    let options = LayoutOptions::default();
    let mut best = solved(&graph, &options);
    let before = best.clone();
    compact(&graph, &options, &mut best, 0).unwrap();
    assert!(best.scene.bounds.width + options.edge_clearance <= before.scene.bounds.width);
    validate::built(&graph, &options, &best.scene).unwrap();
    assert_eq!(best.metrics.crossings, before.metrics.crossings);
    assert_eq!(best.metrics.bends, before.metrics.bends);
}

/// A left-to-right flow compacts across it, vertically: no group gets
/// taller, and titles keep their place at the top, centred.
#[test]
fn a_horizontal_flow_compacts_vertically() {
    for direction in [Direction::Right, Direction::Left] {
        horizontal_flow_compacts(direction);
    }
}
fn horizontal_flow_compacts(direction: Direction) {
    let graph = three_targets();
    let options = LayoutOptions {
        direction,
        ..LayoutOptions::default()
    };
    let mut best = solved(&graph, &options);
    let before = best.clone();
    assert_eq!(transpose(&transpose(&before.scene)), before.scene);
    compact(&graph, &options, &mut best, 0).unwrap();
    assert!(best.scene.bounds.height + options.edge_clearance <= before.scene.bounds.height);
    assert_eq!(best.scene.bounds.width, before.scene.bounds.width);
    validate::built(&graph, &options, &best.scene).unwrap();
    for (new, old) in best.scene.groups.iter().zip(&before.scene.groups) {
        assert!(new.bounds.height <= old.bounds.height + EPSILON);
        let (title, was) = (new.title.unwrap(), old.title.unwrap());
        assert!((title.center().x - new.bounds.center().x).abs() <= EPSILON);
        assert!(((title.y - new.bounds.y) - (was.y - old.bounds.y)).abs() <= EPSILON);
    }
}

/// A node at the outer left (`p`) holds a vertical segment (`e`) beside it,
/// which runs into a node (`n`) at a group's right side. Without the side
/// tie the group's left side would shift to the outer border while its
/// right side stays held, widening the group.
#[test]
fn a_group_never_widens() {
    let node = |f: &mut Features, i, r| f.add(Part::Node(i), r, 0.0);
    let mut f = Features::default();
    node(&mut f, 0, Rect::new(0.0, 0.0, 40.0, 40.0));
    f.add(Part::Segment(0, 0, 2), Rect::new(45.0, 20.0, 0.0, 130.0), 0.0);
    node(&mut f, 1, Rect::new(30.0, 150.0, 40.0, 40.0));
    let left = f.add(Part::GroupLeft(0), Rect::new(20.0, 100.0, 5.0, 200.0), 0.0);
    let right = f.add(Part::GroupRight(0), Rect::new(75.0, 100.0, 5.0, 200.0), 0.0);
    let widening = |shift: &[f64]| shift[left] - shift[right];
    let free = shifts(&f, 8.0).unwrap().unwrap();
    assert!(widening(&free) > 1.0, "the case must tempt a wider group");
    f.sides.push((left, right));
    let tied = shifts(&f, 8.0).unwrap().unwrap();
    assert!(widening(&tied) <= EPSILON);
}

/// A compacted scene that fails validation is never taken: the pass keeps
/// the scene and reports the skip.
#[test]
fn an_invalid_result_is_not_taken() {
    let graph = three_targets();
    let options = LayoutOptions::default();
    let mut best = solved(&graph, &options);
    // A node outline off its bounds' inset (`node-bounds`, an input limit)
    // survives every shift.
    best.scene.nodes[1].outline.x += 0.5;
    let before = best.scene.clone();
    compact(&graph, &options, &mut best, 0).unwrap();
    assert_eq!(best.scene, before);
    assert!(
        best.diagnostics.iter().any(|d| d.code == SKIPPED && d.message.contains("node-bounds")),
        "{:?}",
        best.diagnostics
    );
}

/// A pass that gives up on too many constraints still pays for the
/// searches it made.
#[test]
fn a_capped_pass_is_charged() {
    let mut f = Features::default();
    // 700 nodes in one place tie pairwise: about 490,000 arcs.
    for i in 0..700 {
        f.add(Part::Node(i), Rect::new(0.0, 0.0, 40.0, 40.0), 0.0);
    }
    assert!(shifts(&f, 8.0).unwrap().is_none());
    let meter = std::sync::Arc::new(crate::meter::Meter::new(Some(1_000)));
    let charged = crate::meter::scope(Some(meter), || shifts(&f, 8.0));
    assert!(matches!(charged, Err(LayoutError::WorkLimit(_))));
}

/// A pass that runs out of work budget keeps the scene, records why and
/// charges nothing: the layout goes on within its budget.
#[test]
fn a_pass_out_of_budget_is_skipped() {
    let graph = three_targets();
    let options = LayoutOptions::default();
    let mut best = solved(&graph, &options);
    let before = best.clone();
    let meter = std::sync::Arc::new(crate::meter::Meter::new(Some(0)));
    crate::meter::scope(Some(meter.clone()), || compact(&graph, &options, &mut best, 0)).unwrap();
    assert_eq!(best.scene, before.scene);
    assert_eq!(best.diagnostics.len(), 1);
    assert_eq!(best.diagnostics[0].code, SKIPPED);
    assert_eq!(meter.spent(), 0);
    assert!(!meter.exceeded());
}

/// A layout whose budget runs out in the compaction completes without it.
#[test]
fn a_layout_out_of_budget_for_its_compaction_completes_without_it() {
    use crate::meter::Meter;
    use std::sync::Arc;
    let graph = three_targets();
    let options = LayoutOptions::default();
    let run = |meter: &Arc<Meter>| {
        let mut request = LayoutRequest::new(&graph, &options);
        request.meter = Some(meter.clone());
        crate::layout(request)
    };
    let ample = Arc::new(Meter::new(None));
    let full = run(&ample).unwrap();
    assert!(full.diagnostics.is_empty());
    let (meter, skipped) = (1..ample.spent())
        .rev()
        .find_map(|limit| {
            let meter = Arc::new(Meter::new(Some(limit)));
            let result = run(&meter).ok()?;
            let skipped = result.diagnostics.iter().any(|d| d.code == SKIPPED);
            skipped.then_some((meter, result))
        })
        .expect("a budget that runs out in the compaction only");
    assert!(!meter.exceeded());
    assert_ne!(skipped.scene, full.scene);
    assert!(skipped.scene.bounds.width > full.scene.bounds.width);
}

/// The constraints between every pair of parts whose spans meet.
fn all_pairs(f: &Features, clearance: f64) -> Arcs {
    let parts = &f.parts;
    let mut arcs: Arcs = vec![Vec::new(); parts.len()];
    for &(left, right) in &f.sides {
        arcs[right].push((left, 0.0));
    }
    for &(a, b) in &f.rigid {
        arcs[a].push((b, 0.0));
        arcs[b].push((a, 0.0));
    }
    for &(member, left) in &f.hugs {
        arcs[member].push((left, 0.0));
    }
    for (i, a) in parts.iter().enumerate() {
        for (j, b) in parts.iter().enumerate().take(i) {
            let (top, bottom) = if start(a, clearance) < start(b, clearance) { (a, b) } else { (b, a) };
            if reach(top, clearance) < start(bottom, clearance) {
                continue;
            }
            let margin = a.margin + b.margin;
            if a.bounds.x > b.bounds.right() + EPSILON {
                arcs[j].push((i, (a.bounds.x - b.bounds.right() - margin).max(0.0)));
            } else if b.bounds.x > a.bounds.right() + EPSILON {
                arcs[i].push((j, (b.bounds.x - a.bounds.right() - margin).max(0.0)));
            } else {
                arcs[i].push((j, 0.0));
                arcs[j].push((i, 0.0));
            }
        }
    }
    steps(f, clearance, &mut arcs);
    arcs
}

/// Parts of mixed sizes and margins on a coarse grid, with overlaps, close
/// neighbours and a group (`seed` picks the scene).
fn scattered(seed: u64) -> Features {
    let mut state = seed;
    let mut next = |n: u64| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % n
    };
    let mut f = Features::default();
    for i in 0..60 {
        let (x, y) = (5.0 * next(80) as f64, 10.0 * next(40) as f64);
        let (w, h) = (5.0 * next(8) as f64, 10.0 * (1 + next(6)) as f64);
        let margin = [0.0, 3.0, 6.0, 25.0][next(4) as usize];
        f.add(Part::Node(i), Rect::new(x, y, w, h), margin);
    }
    let left = f.add(Part::GroupLeft(0), Rect::new(100.0, 50.0, 8.0, 200.0), 8.0);
    let right = f.add(Part::GroupRight(0), Rect::new(300.0, 50.0, 8.0, 200.0), 8.0);
    let title = f.add(Part::Title(0), Rect::new(180.0, 60.0, 40.0, 20.0), 8.0);
    f.sides.push((left, right));
    f.titles.push((left, right, title));
    f.hugs.push((5, left));
    f.rigid.push((7, 8));
    f
}

/// The neighbour constraints allow exactly the shifts of the constraints
/// between every meeting pair, with fewer arcs.
#[test]
fn neighbours_shift_as_all_pairs() {
    let graph = three_targets();
    let options = LayoutOptions::default();
    let scene = solved(&graph, &options).scene;
    let real = features(&graph, &options, &scene, false);
    let count = |arcs: &Arcs| arcs.iter().map(Vec::len).sum::<usize>();
    // The (neighbour, all-pair) arcs.
    let check = |f: &Features, clearance: f64| {
        let all = all_pairs(f, clearance);
        let neighbours = constraints(f, clearance).unwrap().unwrap();
        assert_eq!(settle(f, &neighbours).unwrap(), settle(f, &all).unwrap());
        (count(&neighbours), count(&all))
    };
    check(&real, options.edge_clearance);
    // Clearance 5 puts span ends on the grid: spans that just touch meet.
    for clearance in [8.0, 5.0] {
        let (mut neighbours, mut all) = (0, 0);
        for seed in 0..200 {
            let (n, a) = check(&scattered(seed), clearance);
            assert!(n <= a);
            (neighbours, all) = (neighbours + n, all + a);
        }
        // Dense scenes: about half the arcs go.
        assert!(3 * neighbours < 2 * all, "{neighbours} of {all} arcs");
    }
}

/// A part hides another only with its width and margins well above
/// rounding: a hair-thin part between two others leaves them their direct
/// separation, whose sum through it would round above the direct one.
#[test]
fn a_hair_thin_part_hides_nothing() {
    let mut f = Features::default();
    f.add(Part::Node(0), Rect::new(0.0, 0.0, 0.1, 40.0), 0.0);
    f.add(Part::Node(1), Rect::new(11.2, 5.0, 1e-15, 40.0), 0.0);
    f.add(Part::Node(2), Rect::new(27.3, 10.0, 1.0, 40.0), 0.0);
    let arcs = constraints(&f, 8.0).unwrap().unwrap();
    assert!(arcs[0].iter().any(|&(t, _)| t == 2));
    let all = settle(&f, &all_pairs(&f, 8.0)).unwrap();
    assert_eq!(settle(&f, &arcs).unwrap(), all);
}

/// Padded extents that just touch meet: the parts keep their direct
/// separation, and the nearer one still hides a part beyond it.
#[test]
fn touching_padded_extents_meet() {
    let mut f = Features::default();
    let a = f.add(Part::Node(0), Rect::new(0.0, 0.0, 10.0, 40.0), 5.0);
    let b = f.add(Part::Node(1), Rect::new(30.0, 0.0, 10.0, 40.0), 5.0);
    let c = f.add(Part::Node(2), Rect::new(50.0, 5.0, 10.0, 40.0), 5.0);
    let arcs = constraints(&f, 8.0).unwrap().unwrap();
    assert_eq!(arcs[a], [(b, 10.0)]);
    assert_eq!(arcs[b], [(c, 0.0)]);
}

/// Three parts in a row: the outer two are kept apart through the middle
/// one (active when the last of them starts), with no direct constraint.
#[test]
fn a_hidden_part_gets_no_direct_constraint() {
    let mut f = Features::default();
    let a = f.add(Part::Node(0), Rect::new(0.0, 0.0, 40.0, 100.0), 4.0);
    let b = f.add(Part::Node(1), Rect::new(60.0, 5.0, 40.0, 60.0), 4.0);
    let c = f.add(Part::Node(2), Rect::new(120.0, 10.0, 40.0, 100.0), 4.0);
    let arcs = constraints(&f, 8.0).unwrap().unwrap();
    let targets = |k: usize| arcs[k].iter().map(|&(t, _)| t).collect::<Vec<_>>();
    assert_eq!(targets(a), [b]);
    assert_eq!(targets(b), [c]);
    assert!(targets(c).is_empty());
    // Without the middle part they meet directly.
    let mut f = Features::default();
    f.add(Part::Node(0), Rect::new(0.0, 0.0, 40.0, 100.0), 4.0);
    f.add(Part::Node(2), Rect::new(120.0, 10.0, 40.0, 100.0), 4.0);
    let arcs = constraints(&f, 8.0).unwrap().unwrap();
    assert_eq!(arcs[0], [(1, 72.0)]);
}

/// A title held back by a node beside it (fixed through a segment to the
/// outer left) does not hold its group's sides apart: the right side
/// closes up to the blocked title, which stays as near the new centre as
/// the node allows.
#[test]
fn a_blocked_title_does_not_widen_its_group() {
    let mut f = Features::default();
    f.add(Part::Node(0), Rect::new(0.0, 0.0, 40.0, 40.0), 0.0);
    f.add(Part::Segment(0, 0, 2), Rect::new(45.0, 20.0, 0.0, 130.0), 0.0);
    let node = f.add(Part::Node(1), Rect::new(30.0, 150.0, 40.0, 40.0), 0.0);
    let left = f.add(Part::GroupLeft(0), Rect::new(20.0, 100.0, 5.0, 200.0), 0.0);
    let right = f.add(Part::GroupRight(0), Rect::new(295.0, 100.0, 5.0, 200.0), 0.0);
    let title = f.add(Part::Title(0), Rect::new(140.0, 150.0, 40.0, 24.0), 0.0);
    f.sides.push((left, right));
    f.titles.push((left, right, title));
    let shift = shifts(&f, 8.0).unwrap().unwrap();
    // The node holds the title, the title the right side.
    assert!((shift[title] - (shift[node] + 70.0)).abs() <= EPSILON);
    assert!((shift[right] - (shift[title] + 115.0)).abs() <= EPSILON);
    assert!((shift[left] - 20.0).abs() <= EPSILON);
    // The group is the title's width plus the room it keeps on either side
    // (280 wide before), and the title stands right of its centre.
    let width = 280.0 + shift[left] - shift[right];
    assert!(width < 120.0, "{width}");
    assert!(centred(&f, &shift, left, right, title) > shift[title] + 1.0);
}

/// A title that fits at its centre stays there: the parts beside it do not
/// close up into its place, also where its group does not narrow.
#[test]
fn a_held_title_keeps_its_place_free() {
    let mut f = Features::default();
    let left = f.add(Part::GroupLeft(0), Rect::new(0.0, 0.0, 5.0, 200.0), 0.0);
    let right = f.add(Part::GroupRight(0), Rect::new(195.0, 0.0, 5.0, 200.0), 0.0);
    let title = f.add(Part::Title(0), Rect::new(80.0, 10.0, 40.0, 20.0), 8.0);
    // A route entering the header band beside the title, and a node as wide
    // as the group's content below it.
    let segment = f.add(Part::Segment(0, 0, 2), Rect::new(150.0, 0.0, 0.0, 30.0), 6.0);
    f.add(Part::Node(0), Rect::new(5.0, 100.0, 190.0, 40.0), 0.0);
    f.sides.push((left, right));
    f.titles.push((left, right, title));
    let shift = shifts(&f, 8.0).unwrap().unwrap();
    assert_eq!((shift[left], shift[right], shift[title]), (0.0, 0.0, 0.0));
    assert!(150.0 - shift[segment] >= 120.0 + 14.0 - EPSILON);
}

/// A header band shorter than two clearances meets only what overlaps it:
/// the content below stays free of it, as in the all-pairs constraints.
#[test]
fn a_short_title_band_meets_only_its_band() {
    let mut f = Features::default();
    let left = f.add(Part::GroupLeft(0), Rect::new(0.0, 0.0, 5.0, 200.0), 0.0);
    let right = f.add(Part::GroupRight(0), Rect::new(195.0, 0.0, 5.0, 200.0), 0.0);
    let title = f.add(Part::Title(0), Rect::new(80.0, 0.0, 40.0, 10.0), 8.0);
    let node = f.add(Part::Node(0), Rect::new(70.0, 100.0, 60.0, 40.0), 0.0);
    f.sides.push((left, right));
    f.titles.push((left, right, title));
    let arcs = constraints(&f, 8.0).unwrap().unwrap();
    let meets = |a: usize, b: usize| arcs[a].iter().any(|&(t, _)| t == b);
    assert!(!meets(title, node) && !meets(node, title));
    assert_eq!(settle(&f, &arcs).unwrap(), settle(&f, &all_pairs(&f, 8.0)).unwrap());
}

/// A terminal label moves with its end's route.
#[test]
fn a_terminal_label_follows_its_route() {
    let graph = three_targets();
    let options = LayoutOptions::default();
    let mut scene = solved(&graph, &options).scene;
    let edge = &scene.edges[0];
    let (id, last) = (edge.id, edge.points.len());
    let end = edge.points[last - 1];
    scene.terminal_labels.push(TerminalLabelPlacement {
        edge: id,
        end: EdgeEnd::Target,
        bounds: Rect::new(end.x + 2.0, end.y - 30.0, 10.0, 10.0),
    });
    let f = features(&graph, &options, &scene, false);
    let shift = shifts(&f, options.edge_clearance).unwrap().unwrap();
    let label = (f.parts.iter()).position(|p| matches!(p.part, Part::Terminal(_))).unwrap();
    let &(_, run) = f.rigid.iter().find(|&&(a, _)| a == label).unwrap();
    assert!(matches!(f.parts[run].part, Part::Segment(0, _, n) if n == last));
    assert_eq!(shift[label], shift[run]);
}

/// A group's left side shifts no further than its members: the box keeps
/// hugging them instead of following its right side away from them.
#[test]
fn a_group_keeps_hugging_its_members() {
    let mut f = Features::default();
    f.add(Part::Node(0), Rect::new(0.0, 0.0, 40.0, 40.0), 0.0);
    f.add(Part::Segment(0, 0, 2), Rect::new(45.0, 20.0, 0.0, 130.0), 0.0);
    let member = f.add(Part::Node(1), Rect::new(30.0, 150.0, 40.0, 40.0), 0.0);
    let left = f.add(Part::GroupLeft(0), Rect::new(20.0, 100.0, 5.0, 200.0), 0.0);
    let right = f.add(Part::GroupRight(0), Rect::new(75.0, 100.0, 5.0, 200.0), 0.0);
    f.sides.push((left, right));
    let loose = shifts(&f, 8.0).unwrap().unwrap();
    assert!(loose[left] > loose[member] + 1.0, "the case must tempt a looser box");
    f.hugs.push((member, left));
    let hugged = shifts(&f, 8.0).unwrap().unwrap();
    assert!(hugged[left] <= hugged[member] + EPSILON);
}

/// The two runs of a Z step close up to two clearances, not to their line
/// margins (1.5 clearances); a step already shorter keeps its length, and
/// two runs that turn back (a U) close up to their margins.
#[test]
fn a_z_step_keeps_two_clearances() {
    let line = 6.0;
    let mut f = Features::default();
    // Edge 0 steps down and right by 40, edge 1 by 10, edge 2 turns back up.
    let runs = [
        (0, [(0.0, 0.0, 100.0), (40.0, 100.0, 100.0)]),
        (1, [(200.0, 0.0, 100.0), (210.0, 100.0, 100.0)]),
        (2, [(400.0, 0.0, 100.0), (440.0, 0.0, 100.0)]),
    ];
    let pairs: Vec<_> = (runs.iter())
        .map(|&(e, [(x0, y0, h0), (x1, y1, h1)])| {
            let a = f.add(Part::Segment(e, 0, 2), Rect::new(x0, y0, 0.0, h0), line);
            let b = f.add(Part::Segment(e, 2, 4), Rect::new(x1, y1, 0.0, h1), line);
            (a, b)
        })
        .collect();
    let shift = shifts(&f, 8.0).unwrap().unwrap();
    let gap = |(a, b): (usize, usize)| f.parts[b].bounds.x - shift[b] - (f.parts[a].bounds.x - shift[a]);
    assert!((gap(pairs[0]) - 16.0).abs() <= EPSILON, "{}", gap(pairs[0]));
    assert!((gap(pairs[1]) - 10.0).abs() <= EPSILON, "{}", gap(pairs[1]));
    assert!((gap(pairs[2]) - 12.0).abs() <= EPSILON, "{}", gap(pairs[2]));
}

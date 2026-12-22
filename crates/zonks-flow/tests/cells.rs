//! Authored cells (`Placement::Cells`, Mermaid's `layout: grid`): the
//! placements of Mermaid 12.4.1's `layoutCore.spec.ts`, relative to the
//! first item (a scene starts at its own origin).
use zonks_flow::*;

fn options(spacing: CellSpacing) -> LayoutOptions {
    LayoutOptions {
        placement: Placement::Cells,
        cells: spacing,
        ..LayoutOptions::default()
    }
}

struct Graph(MeasuredGraph);

impl Graph {
    fn new() -> Self {
        Self(MeasuredGraph::default())
    }
    fn node(&mut self, id: u32, (w, h): (f64, f64), parent: Option<u32>, cell: CellPlacement) -> &mut Self {
        let mut node = Node::new(id);
        node.parent = parent.map(GroupId);
        self.0.add_node(node, NodeMeasurement::new(id, w, h));
        self.0.semantic.cells.push(CellPlacement {
            item: Endpoint::Node(NodeId(id)),
            ..cell
        });
        self
    }
    fn group(&mut self, id: u32, title: Option<(f64, f64)>, parent: Option<u32>, cell: CellPlacement) -> &mut Self {
        let mut group = Group::new(id);
        group.parent = parent.map(GroupId);
        let mut m = GroupMeasurement::new(id);
        m.title = title.map(|(w, h)| Size::new(w, h));
        self.0.add_group(group, m);
        self.0.semantic.cells.push(CellPlacement {
            item: Endpoint::Group(GroupId(id)),
            ..cell
        });
        self
    }
    fn edge(&mut self, id: u32, source: u32, target: u32, label: Option<(f64, f64)>) -> &mut Self {
        let edge = Edge::new(id, Endpoint::Node(NodeId(source)), Endpoint::Node(NodeId(target)));
        let mut m = EdgeMeasurement::new(id);
        m.label = label.map(|(w, h)| Size::new(w, h));
        self.0.add_edge(edge, m);
        self
    }
    fn layout(&self, spacing: CellSpacing) -> LayoutScene {
        let options = options(spacing);
        let scene = layout(LayoutRequest::new(&self.0, &options)).expect("a cell layout").scene;
        validate::scene(&self.0, &options, &scene).expect("a valid scene");
        scene
    }
}

fn at(row: i64, column: i64) -> CellPlacement {
    CellPlacement {
        row: Some(row),
        column: Some(column),
        ..CellPlacement::new(Endpoint::Node(NodeId(0)))
    }
}

fn auto() -> CellPlacement {
    CellPlacement::new(Endpoint::Node(NodeId(0)))
}

/// Every node's and group's box, relative to the first node's.
fn boxes(scene: &LayoutScene) -> Vec<(Endpoint, Rect)> {
    let origin = scene.nodes[0].bounds;
    let shift = |r: Rect| Rect::new(r.x - origin.x, r.y - origin.y, r.width, r.height);
    let mut all: Vec<_> = (scene.nodes.iter().map(|n| (Endpoint::Node(n.id), shift(n.bounds))))
        .chain(scene.groups.iter().map(|g| (Endpoint::Group(g.id), shift(g.bounds))))
        .collect();
    all.sort_by_key(|(e, _)| *e);
    all
}

fn rect(scene: &LayoutScene, e: Endpoint) -> Rect {
    boxes(scene).into_iter().find(|(x, _)| *x == e).expect("a placed item").1
}

fn n(id: u32) -> Endpoint {
    Endpoint::Node(NodeId(id))
}

#[test]
fn a_single_node_is_placed() {
    let scene = Graph::new().node(0, (40.0, 20.0), None, auto()).layout(CellSpacing::default());
    assert_eq!(scene.nodes[0].bounds.size(), Size::new(40.0, 20.0));
}

#[test]
fn stacks_align_their_items_and_take_their_track_sizes() {
    let spacing = CellSpacing {
        cell_gap: 10.0,
        ..CellSpacing::default()
    };
    let stack = |horizontal| CellPlacement {
        horizontal,
        vertical: CellAlign::End,
        ..at(1, 1)
    };
    let scene = Graph::new()
        .node(0, (40.0, 20.0), None, stack(CellAlign::Start))
        .node(1, (20.0, 20.0), None, stack(CellAlign::End))
        .node(2, (100.0, 100.0), None, at(1, 2))
        .layout(spacing);
    // Mermaid's centres (20, 60), (30, 90) and (140, 50).
    let centre = |id| rect(&scene, n(id)).center();
    let (a, b, peer) = (centre(0), centre(1), centre(2));
    assert_eq!((b.x - a.x, b.y - a.y), (10.0, 30.0));
    assert_eq!((peer.x - a.x, peer.y - a.y), (120.0, -10.0));
}

/// Mermaid widens the gap to the label's span (60 + 26); zonks-flow to
/// its carrier between the stubs (60 + 6 clearances), the larger.
#[test]
fn a_label_widens_only_its_own_boundary() {
    let spacing = CellSpacing {
        row_gap: 10.0,
        ..CellSpacing::default()
    };
    let scene = Graph::new()
        .node(0, (80.0, 40.0), None, at(1, 1))
        .node(1, (80.0, 40.0), None, at(2, 1))
        .node(2, (80.0, 40.0), None, at(3, 1))
        .edge(0, 0, 1, Some((20.0, 60.0)))
        .layout(spacing);
    let (a, b, c) = (rect(&scene, n(0)), rect(&scene, n(1)), rect(&scene, n(2)));
    assert_eq!(b.y - a.bottom(), 60.0 + 6.0 * LayoutOptions::default().edge_clearance);
    assert_eq!(c.y - b.bottom(), 10.0);
}

#[test]
fn nested_groups_are_sized_from_the_inside_out() {
    // outer > (middle > inner, sibling), root-leaf; titles 60 x 20.
    let title = Some((60.0, 20.0));
    let scene = Graph::new()
        .node(0, (60.0, 30.0), Some(11), at(1, 1))
        .node(1, (80.0, 40.0), Some(10), at(1, 2))
        .node(2, (50.0, 20.0), None, at(1, 2))
        .group(10, title, None, auto())
        .group(11, title, Some(10), at(1, 1))
        .layout(CellSpacing::default());
    let (outer, middle) = (rect(&scene, Endpoint::Group(GroupId(10))), rect(&scene, Endpoint::Group(GroupId(11))));
    // A group: its grid, the title band (title and gap), the padding (20)
    // and the routing gutter (24) on every side.
    assert_eq!(middle.size(), Size::new(60.0 + 88.0, 30.0 + 28.0 + 88.0));
    assert_eq!(outer.size(), Size::new(148.0 + 50.0 + 80.0 + 88.0, 146.0 + 28.0 + 88.0));
    assert_eq!((middle.x - outer.x, middle.y - outer.y), (44.0, 72.0));
    let inner = rect(&scene, n(0));
    assert_eq!((inner.x - middle.x, inner.y - middle.y), (44.0, 72.0));
    let leaf = rect(&scene, n(2));
    assert_eq!((leaf.x - outer.right(), leaf.center().y - outer.center().y), (50.0, 0.0));
}

#[test]
fn a_wide_title_centres_the_grid() {
    let scene = Graph::new()
        .node(0, (40.0, 20.0), Some(1), at(1, 1))
        .group(1, Some((200.0, 20.0)), None, auto())
        .layout(CellSpacing::default());
    let (group, child) = (rect(&scene, Endpoint::Group(GroupId(1))), rect(&scene, n(0)));
    assert_eq!(group.width, 240.0);
    assert_eq!(child.center().x - group.x, 120.0);
}

#[test]
fn translated_coordinates_keep_the_geometry() {
    let build = |dr: i64, dc: i64| {
        let mut g = Graph::new();
        g.group(9, Some((60.0, 20.0)), None, at(1 + dr, 1 + dc))
            .node(0, (40.0, 20.0), Some(9), at(1 + dr, 1 + dc))
            .node(1, (60.0, 30.0), Some(9), at(1 + dr, 1 + dc))
            .node(2, (60.0, 30.0), Some(9), at(100 + dr, 50 + dc))
            .node(3, (40.0, 20.0), None, at(100 + dr, 50 + dc))
            .edge(0, 0, 2, None);
        let scene = g.layout(CellSpacing::default());
        (boxes(&scene), scene.edges[0].points.clone())
    };
    let original = build(0, 0);
    for (dr, dc) in [(-100, -50), (-1, -1), (123, 11)] {
        assert_eq!(build(dr, dc), original);
    }
}

#[test]
fn routes_connect_cells_across_groups() {
    // Mermaid's nested-groups example: G (A over B) beside C.
    let scene = Graph::new()
        .node(0, (60.0, 40.0), Some(9), at(1, 1))
        .node(1, (60.0, 40.0), Some(9), at(2, 1))
        .node(2, (60.0, 40.0), None, at(1, 2))
        .group(9, Some((80.0, 20.0)), None, at(1, 1))
        .edge(0, 0, 2, None)
        .edge(1, 1, 2, None)
        .layout(CellSpacing::default());
    assert_eq!(scene.edges.len(), 2);
    let (a, b) = (rect(&scene, n(0)), rect(&scene, n(1)));
    assert_eq!(b.y - a.bottom(), 50.0);
}

#[test]
fn conflicting_stack_alignments_fail() {
    let stack = |vertical| CellPlacement { vertical, ..at(1, 1) };
    let mut g = Graph::new();
    g.node(0, (40.0, 20.0), None, stack(CellAlign::Start))
        .node(1, (40.0, 20.0), None, stack(CellAlign::End));
    let options = options(CellSpacing::default());
    let error = layout(LayoutRequest::new(&g.0, &options)).expect_err("a conflict");
    assert!(
        matches!(&error, LayoutError::ConstraintConflict(d) if d.code == "grid-cell-alignment-conflict"),
        "{error}"
    );
}

#[test]
fn every_item_needs_one_cell() {
    let mut g = Graph::new();
    g.node(0, (40.0, 20.0), None, auto());
    g.0.add_node(Node::new(1), NodeMeasurement::new(1, 40.0, 20.0));
    let options = options(CellSpacing::default());
    assert!(matches!(layout(LayoutRequest::new(&g.0, &options)), Err(LayoutError::InvalidInput(_))));
    let mut unsafe_cell = Graph::new();
    unsafe_cell.node(0, (40.0, 20.0), None, at(1 << 53, 1));
    assert!(matches!(
        layout(LayoutRequest::new(&unsafe_cell.0, &options)),
        Err(LayoutError::InvalidInput(_))
    ));
}

/// Automatic cells align the centres of a row's and a column's items, so
/// docks of different nodes on facing sides lie on one line, and a route
/// searched first could run over a later connector's fixed stub. Graphs
/// captured with `FLOW_CAPTURE` under a forced `layout: grid`, in
/// `tests/fixtures/cells/`:
///
/// - `self-loop-2`: a cycle of four nodes, each with a loop, in a 2×2 grid
///   (`corpus/upstream/flowchart/dev-layout-tests-self-loop-2.mmd`): `D --> A`
///   climbed the column gap on the line of `C`'s loop stub;
/// - `parcel-sorting`: the playground sample (`tools/playground/samples/flowchart/parcel-sorting.mmd`):
///   two equal diamonds in one row dock on one line, and `Resolve --> Print`
///   ran over the stub of `Readable --> Sort`.
#[test]
fn a_route_keeps_off_another_connectors_stub_on_its_line() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cells");
    for name in ["self-loop-2", "parcel-sorting"] {
        let read = |ext: &str| std::fs::read_to_string(format!("{dir}/{name}.{ext}.json")).unwrap_or_else(|e| panic!("{name}.{ext}.json: {e}"));
        let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
        let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
        let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{name}: {e}"));
        validate::scene(&graph, &options, &result.scene).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

/// `fuzz-elk-354`: `regressions/flowchart/fuzz-elk-random-354.mmd` under a
/// forced `layout: grid` (captured with `FLOW_CAPTURE`). A labeled edge of
/// three parallel `n5`–`n1` edges docks beside its side's centre, and its
/// label's carrier started level with the stub tip predicted at the centre:
/// its route had no room to turn into the carrier, in every repair round.
#[test]
fn a_label_carrier_leaves_its_route_room_to_turn_off_the_stub() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cells");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/fuzz-elk-354.{ext}.json")).unwrap();
    let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&graph, &options, &result.scene).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(result.scene.labels.iter().any(|l| l.edge == EdgeId(4)));
}

/// `asymmetric-margins`: `FUZZ_CELLS=1 FUZZ_MARGINS=1` seed 99, shrunk (jdi
/// #595): loops on nodes 4 and 2 and the connector 0 → 3, all labelled, with
/// margins on one side of nodes 1, 2 and 4. A repair round turns node 4's
/// loop to its bottom, where `authored::boxes` reserved no room for its label
/// (it reserves the unturned side): the label reached into the shelf row the
/// round before had asked for, over the shelved label of 0 → 3.
#[test]
fn labels_keep_apart_beside_nodes_with_asymmetric_margins() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cells");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/asymmetric-margins.{ext}.json")).unwrap();
    let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&graph, &options, &result.scene).unwrap_or_else(|e| panic!("{e:?}"));
}

/// `hand-drawn-polygons`: `conformance/cases/flow-shapes-svg/hand-drawn-polygons.mmd`
/// under a forced `layout: grid` (captured with `FLOW_CAPTURE`). The grid
/// requests the right side of the hourglass `m` for `m --> o`; its only point
/// there is the waist, which the hand-drawn look's padded outline puts left of
/// the box's center (the validator rejected it as off its side).
#[test]
fn an_hourglass_docks_a_requested_side_at_its_waist() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cells");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/hand-drawn-polygons.{ext}.json")).unwrap();
    let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&graph, &options, &result.scene).unwrap_or_else(|e| panic!("{e:?}"));
}

/// `border-port-overshoots`: `regressions/flowchart/border-port-overshoots.mmd`
/// under a forced `layout: grid` (captured with `FLOW_CAPTURE`). `Reco --> Lake`
/// enters `Data` and docks on Lake's top, whose stub ends between the
/// arrowheads of `Checkout ==> OrderDB` and `Inv --> OrderDB` on the bottom of
/// OrderDB above: the target probe proved the stub enclosed, and the space
/// repair widened `Data`'s border at the source portal instead, in every round.
#[test]
fn an_enclosed_target_stub_asks_for_space_at_the_target() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cells");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/border-port-overshoots.{ext}.json")).unwrap();
    let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&graph, &options, &result.scene).unwrap_or_else(|e| panic!("{e:?}"));
}

/// `Lex-au__Vocalis__1` in small: connectors between the descendants of two
/// neighbouring groups dock at different heights, so each turns on a track
/// of its own in the gap between the groups. The gap holds the widest
/// connector's straight need and a dock pitch for every other one.
#[test]
fn descendants_connectors_get_turning_room_between_their_groups() {
    let mut g = Graph::new();
    g.group(10, None, None, at(1, 1)).group(11, None, None, at(1, 2));
    for i in 0..5 {
        g.node(i, (60.0, 30.0), Some(10), at(i64::from(i) + 1, 1));
        g.node(5 + i, (60.0, 30.0), Some(11), at(i64::from(i) + 1, 1));
    }
    for i in 0..5 {
        g.edge(i, i, 9 - i, Some((40.0, 20.0)));
    }
    let scene = g.layout(CellSpacing::default());
    let (a, b) = (rect(&scene, Endpoint::Group(GroupId(10))), rect(&scene, Endpoint::Group(GroupId(11))));
    let clear = LayoutOptions::default().edge_clearance;
    // The widest: both stubs and the label's carrier; four more pitches.
    assert!(b.x - a.right() >= 4.0 * clear + 40.0 + 2.0 * clear + 4.0 * 2.0 * clear - 1e-6);
}

/// A side with more than two ends facing a gap: each of its connectors turns
/// on a track of its own there (`dev-performance-flowcharts-medium3`).
#[test]
fn a_crowded_side_gets_turning_room_in_its_gap() {
    let mut g = Graph::new();
    g.node(0, (60.0, 120.0), None, at(1, 1));
    for i in 1..5 {
        g.node(i, (60.0, 30.0), None, at(i64::from(i), 2));
        g.edge(i, 0, i, None);
        g.0.semantic.edges.last_mut().unwrap().source_side = Some(Side::Right);
    }
    let scene = g.layout(CellSpacing::default());
    let (a, b) = (rect(&scene, n(0)), rect(&scene, n(1)));
    let clear = LayoutOptions::default().edge_clearance;
    // Both stubs and three more pitches.
    assert!(b.x - a.right() >= 4.0 * clear + 3.0 * 2.0 * clear - 1e-6);
}

/// `dev-performance-flowcharts-medium3` in small: blockers wall the middle of
/// a labelled connector's legs, so its label falls back to the end of the
/// last leg, at the stub tip predicted at the target side's centre. The
/// side's peers dock the connector off that centre, and a carrier level with
/// the stub tips left the route no room to turn in (three repair rounds).
#[test]
fn a_label_at_a_crowded_targets_stub_tip_leaves_its_route_room() {
    let mut g = Graph::new();
    g.node(0, (60.0, 30.0), None, at(1, 1));
    // Blockers in the source's row and above the target.
    g.node(1, (120.0, 30.0), None, at(1, 2));
    g.node(2, (120.0, 30.0), None, at(2, 2));
    g.node(3, (200.0, 30.0), None, at(3, 2));
    g.edge(0, 0, 3, Some((120.0, 20.0)));
    g.0.semantic.edges[0].source_side = Some(Side::Right);
    g.0.semantic.edges[0].target_side = Some(Side::Top);
    for i in 0..3 {
        g.node(10 + i, (40.0, 30.0), None, at(2, 3 + i64::from(i)));
        g.edge(10 + i, 10 + i, 3, None);
        g.0.semantic.edges.last_mut().unwrap().target_side = Some(Side::Top);
    }
    let options = options(CellSpacing::default());
    let result = layout(LayoutRequest::new(&g.0, &options)).expect("a cell layout");
    validate::scene(&g.0, &options, &result.scene).expect("a valid scene");
    assert_eq!(result.feedback, Vec::new(), "the first round lays it out");
}

/// `wide-300-1`: `generated/flow-large/wide-300-1.mmd` of the suite under a
/// forced `layout: grid` (captured with `FLOW_CAPTURE`). A pair of routes
/// crossing twice is searched again jointly (`reroute_pair`); the first of
/// the two searches ran with the other route set aside whole and took a way
/// along a part of it that the second search keeps. The pair shared a track,
/// which the validator rejected in every repair round: twenty rounds and the
/// relaxed retry, about 29 times the work units of a layout in the first
/// round.
#[test]
fn a_pair_searched_again_shares_no_track() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cells");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/wide-300-1.{ext}.json")).unwrap();
    let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&graph, &options, &result.scene).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(result.feedback.is_empty(), "{:?}", result.feedback);
}

/// Where the first pass found no route, the carrier-room rounds of the
/// next keep label carriers a turning room beyond every stub tip
/// (`Repairs::turning_room`), so a crowded side's ends turn between their
/// tips and another connector's carrier. Graphs captured with
/// `FLOW_CAPTURE` under a forced `layout: grid`, in `tests/fixtures/cells/`:
///
/// - `fuzz-elk-840`: `regressions/flowchart/fuzz-elk-random-840.mmd` (jdi
///   #455). The carrier of `n43 --- n27` sat 1.5 px beyond the tips of
///   `n43`'s top side; the first route to turn there ran along the tips'
///   line and enclosed the stub of `n14 --> n43`, in every round.
/// - `content-processing`: `corpus/public/flowchart/microsoft__content-processing-solution-accelerator__1.mmd`
///   with grid `rowGap` 150 and `columnGap` 50 (jdi #472): seven ends on a
///   node's top had two tracks' room below a carrier.
#[test]
fn a_carrier_leaves_a_crowded_side_room_to_turn() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cells");
    for name in ["fuzz-elk-840", "content-processing"] {
        let read = |ext: &str| std::fs::read_to_string(format!("{dir}/{name}.{ext}.json")).unwrap_or_else(|e| panic!("{name}.{ext}.json: {e}"));
        let graph: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
        let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
        let result = layout(LayoutRequest::new(&graph, &options)).unwrap_or_else(|e| panic!("{name}: {e}"));
        validate::scene(&graph, &options, &result.scene).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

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

use super::*;
fn arrow(width: f64) -> Marker {
    Marker {
        length: 8.0,
        width,
        stacks: false,
    }
}
/// Arrivals from a 60x30 rectangle (node 1) at node 0 with the given
/// target marker widths; node 0 optionally in a titled group 100.
fn fan_in(node: NodeMeasurement, markers: &[f64], titled: bool) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    if titled {
        let mut m = GroupMeasurement::new(100);
        m.title = Some(Size::new(34.0, 18.7));
        g.add_group(Group::new(100), m);
    }
    let mut target = Node::new(0);
    target.parent = titled.then_some(GroupId(100));
    g.add_node(target, node);
    g.add_node(Node::new(1), NodeMeasurement::new(1, 60.0, 30.0));
    for (i, &w) in markers.iter().enumerate() {
        let mut m = EdgeMeasurement::new(i as u32);
        m.target_marker = arrow(w);
        g.add_edge(Edge::new(i as u32, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(0))), m);
    }
    g
}
/// The end sides of the root scope, with shared layers (the fan's linked
/// group open).
fn decide(g: &MeasuredGraph, direction: Direction) -> (Hierarchy, EndSides) {
    let options = LayoutOptions {
        direction,
        nested_groups: false,
        ..Default::default()
    };
    let h = Hierarchy::build(g, &options).unwrap();
    let sides = end_sides(g, &h, ScopeId(0), 8.0, &Repairs::default(), &BTreeMap::new(), &|_, _| false);
    (h, sides)
}
#[test]
fn a_narrower_marker_spills_when_the_widest_has_no_room() {
    // A 4x5 rectangle, arrivals [1, 2, 3] take the left and right sides; of
    // the departures [12, 4] the 12-wide one fits neither, the 4-wide one
    // does.
    let mut g = fan_in(NodeMeasurement::new(0, 4.0, 5.0), &[1.0, 2.0, 3.0], false);
    g.add_node(Node::new(2), NodeMeasurement::new(2, 60.0, 30.0));
    for (i, w) in [(10, 12.0), (11, 4.0)] {
        let mut m = EdgeMeasurement::new(i);
        m.source_marker = arrow(w);
        g.add_edge(Edge::new(i, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(2))), m);
    }
    let (_, sides) = decide(&g, Direction::Down);
    assert_eq!(sides.spilled(EdgeId(10), true), None);
    assert!(matches!(sides.spilled(EdgeId(11), true), Some(Side::Left | Side::Right)));
}
fn cap() -> NodeMeasurement {
    let mut node = NodeMeasurement::new(0, 45.2, 22.0);
    node.shape = Shape::HorizontalCylinder { depth: 0.33 };
    node
}
#[test]
fn a_too_short_side_spills_its_widest_markers() {
    // Fuzz seed 26: three arrivals with different arrowheads on a
    // 6.8-wide diamond's top, where one port fits.
    let mut node = NodeMeasurement::new(0, 6.8, 74.4);
    node.shape = Shape::Diamond;
    let g = fan_in(node, &[0.8, 0.0, 9.8], false);
    let (_, sides) = decide(&g, Direction::Down);
    let at = |e: u32| sides.spilled(EdgeId(e), false);
    assert!(matches!(at(2), Some(Side::Left | Side::Right)));
    assert!(matches!(at(0), Some(Side::Left | Side::Right)));
    assert_eq!(at(1), None);
    // A side with room keeps every end.
    let g = fan_in(NodeMeasurement::new(0, 60.0, 30.0), &[0.8, 0.0, 9.8], false);
    let (_, sides) = decide(&g, Direction::Down);
    assert!((0..3).all(|e| sides.spilled(EdgeId(e), false).is_none()));
}
#[test]
fn spilled_ends_keep_off_a_title_band_and_the_loop_side() {
    // Fuzz seed 1040, shrunk: arrivals on a 22-high cylinder cap in a
    // titled open group (horizontal flow: the title above its members).
    let markers = [11.9, 7.1, 0.5, 4.8, 6.5, 0.0];
    let g = fan_in(cap(), &markers, true);
    let (h, sides) = decide(&g, Direction::Right);
    assert!(h.is_open(GroupId(100)));
    let spilled: Vec<_> = (0..6).filter_map(|e| sides.spilled(EdgeId(e), false)).collect();
    assert!(!spilled.is_empty() && spilled.iter().all(|&s| s == Side::Bottom));
    // Untitled, an end spills away from a loop's documented side (top
    // in horizontal flows), which the loop keeps.
    let mut g = fan_in(cap(), &markers, false);
    let n = Endpoint::Node(NodeId(0));
    g.add_edge(Edge::new(9, n, n), EdgeMeasurement::new(9));
    let (_, sides) = decide(&g, Direction::Right);
    assert_eq!(sides.spilled(EdgeId(0), false), Some(Side::Bottom));
    assert_eq!(sides.side(EdgeId(9)), Some(Side::Top));
}
#[test]
fn an_end_without_room_beside_spills_to_the_opposite_side() {
    // Fuzz seed 1168, shrunk: three arrivals on a 4x5 rectangle's top;
    // the widest takes the left side, a labeled loop's label blocks the
    // right one, so the next has room only on the bottom.
    let mut g = fan_in(NodeMeasurement::new(0, 4.0, 5.0), &[0.0, 10.0, 9.0], false);
    let n = Endpoint::Node(NodeId(0));
    let mut m = EdgeMeasurement::new(9);
    m.label = Some(Size::new(40.0, 30.0));
    let mut e = Edge::new(9, n, n);
    e.label = Some("label".into());
    g.add_edge(e, m);
    let (_, sides) = decide(&g, Direction::Down);
    assert_eq!(sides.side(EdgeId(9)), Some(Side::Right));
    assert_eq!(sides.spilled(EdgeId(1), false), Some(Side::Left));
    assert_eq!(sides.spilled(EdgeId(2), false), Some(Side::Bottom));
    assert_eq!(sides.spilled(EdgeId(0), false), None);
}
#[test]
fn a_spilled_arrowhead_counts_on_its_new_side() {
    // As in `a_too_short_side_spills_its_widest_markers`: the widest
    // arrival leaves the diamond's top, and a label beside a dock on
    // its new side clears its stub.
    let mut node = NodeMeasurement::new(0, 6.8, 74.4);
    node.shape = Shape::Diamond;
    let g = fan_in(node, &[0.8, 0.0, 9.8], false);
    let (h, sides) = decide(&g, Direction::Down);
    let to = sides.spilled(EdgeId(2), false).unwrap();
    let terms: Vec<_> = [0, 1].map(|i| Terminal::Item(Endpoint::Node(NodeId(i)))).into();
    let r = plan(
        &g,
        &h,
        ScopeId(0),
        &terms,
        &[1, 0],
        &BTreeMap::new(),
        8.0,
        &Repairs::default(),
        &BTreeMap::new(),
    );
    assert_eq!(get(r.arrowheads[0], to), 8.0);
}
#[test]
fn a_loop_label_clears_a_connector_arrowhead_of_its_side() {
    // Two loops fill the 5-high sides across the flow, so a labeled
    // third takes the bottom, where a departure's 12-long arrowhead
    // docks: its label reaches past that stub, not only past the
    // loops' (none).
    let mut g = MeasuredGraph::default();
    g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 5.0));
    g.add_node(Node::new(1), NodeMeasurement::new(1, 60.0, 30.0));
    g.add_node(Node::new(2), NodeMeasurement::new(2, 60.0, 30.0));
    let n = |i| Endpoint::Node(NodeId(i));
    let long = Marker {
        length: 12.0,
        width: 2.0,
        stacks: false,
    };
    let mut m = EdgeMeasurement::new(0);
    m.source_marker = long;
    g.add_edge(Edge::new(0, n(0), n(1)), m);
    let mut m = EdgeMeasurement::new(1);
    m.target_marker = long;
    g.add_edge(Edge::new(1, n(2), n(0)), m);
    g.add_edge(Edge::new(2, n(0), n(0)), EdgeMeasurement::new(2));
    g.add_edge(Edge::new(3, n(0), n(0)), EdgeMeasurement::new(3));
    let label = Size::new(40.0, 20.0);
    let mut m = EdgeMeasurement::new(4);
    m.label = Some(label);
    let mut e = Edge::new(4, n(0), n(0));
    e.label = Some("label".into());
    g.add_edge(e, m);
    let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
    let terms: Vec<_> = [0, 1, 2].map(|i| Terminal::Item(n(i))).into();
    let r = plan(
        &g,
        &h,
        ScopeId(0),
        &terms,
        &[1, 2, 0],
        &BTreeMap::new(),
        8.0,
        &Repairs::default(),
        &BTreeMap::new(),
    );
    assert_eq!(r.loops.side(EdgeId(4)), Some(Side::Bottom));
    // Past the arrowhead, a lane for the departure and one for the loop's
    // return turn between the stubs and the label.
    assert_eq!(get(r.arrowheads[0], Side::Bottom), 12.0 + 2.0 * 8.0);
    assert_eq!(get(r.terminals[0], Side::Bottom), 12.0 + 2.0 * 8.0 + 20.0 + 5.0 * 8.0);
}
#[test]
fn a_third_labeled_loop_takes_an_unused_flow_side() {
    // Fuzz seed 58, shrunk: three labeled loops on a 60x30 rectangle.
    // Each side across the flow takes one label; the third has no
    // free side there and takes a flow side no end uses (sharing one
    // would leave its label to the shelf).
    let mut g = MeasuredGraph::default();
    g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
    let n = Endpoint::Node(NodeId(0));
    for i in 0..3 {
        let mut m = EdgeMeasurement::new(i);
        m.label = Some(Size::new(40.0, 30.0));
        let mut e = Edge::new(i, n, n);
        e.label = Some("label".into());
        g.add_edge(e, m);
    }
    let (_, sides) = decide(&g, Direction::Down);
    let at = |e: u32| sides.side(EdgeId(e));
    assert_eq!(at(0), Some(Side::Right));
    assert_eq!(at(1), Some(Side::Left));
    assert_eq!(at(2), Some(Side::Bottom));
}
#[test]
fn a_rotated_loop_judges_the_side_it_rotates_to() {
    // A loop on the right of a 60x5 rectangle fills that short side.
    // Rotated once by repairs, a second loop's documented right side
    // becomes the empty bottom: judged there it fits and stays (on the
    // bottom), rather than being judged by the full right side.
    let mut g = MeasuredGraph::default();
    g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 5.0));
    let n = Endpoint::Node(NodeId(0));
    g.add_edge(Edge::new(0, n, n), EdgeMeasurement::new(0));
    g.add_edge(Edge::new(1, n, n), EdgeMeasurement::new(1));
    let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
    let mut repairs = Repairs::default();
    repairs.apply(
        &h,
        &crate::diagnostics::LayoutFeedback::NeedTopologyRevision(crate::diagnostics::TopologyDemand {
            scope: ScopeId(0),
            edge: Some(EdgeId(1)),
            reason: String::new(),
        }),
    );
    let sides = end_sides(&g, &h, ScopeId(0), 8.0, &repairs, &BTreeMap::new(), &|_, _| false);
    assert_eq!(sides.side(EdgeId(0)), Some(Side::Right));
    assert_eq!(sides.side(EdgeId(1)), Some(Side::Bottom));
}
#[test]
fn an_outline_short_of_its_box_has_positive_parts() {
    // A hand-drawn subroutine as measured (capture 195): its frame
    // spans 0.98 by 0.94 of the box.
    let (x, y, w, r) = (0.052053794056855604, 0.9411259645115674, 0.9304615687662938, 0.9825153628231494);
    let p = Point::new;
    let shape = Shape::Polygon(vec![
        p(x, y),
        p(w, y),
        p(w, 0.0),
        p(x, 0.0),
        p(x, y),
        p(0.0, y),
        p(r, y),
        p(r, 0.0),
        p(0.0, 0.0),
        p(0.0, y),
    ]);
    let outline = Rect::new(0.0, 0.0, 153.68716430664062, 60.56575012207031);
    for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
        assert!(own_part(&shape, outline, side, &Diagonals::default()) > 0.0, "{side:?}");
    }
}

#[test]
fn own_part_floor_is_a_lower_bound() {
    for shape in [Shape::Rectangle, Shape::Diamond, Shape::Ellipse] {
        for (w, h) in [
            (1.0, 1.0),
            (153.7, 60.6),
            (3.4, 120.0),
            (0.01, 7.0),
            // Below the normalization tolerance: no shortcut.
            (100.0, 1e-8),
            (1e-8, 100.0),
        ] {
            let outline = Rect::new(0.0, 0.0, w, h);
            for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
                let part = own_part(&shape, outline, side, &Diagonals::default());
                assert!(part >= own_part_floor(&shape, outline, side), "{shape:?} {w}x{h} {side:?}: {part}");
            }
        }
    }
}

/// A feedback edge into a closed group reserves its arrowhead on the side
/// its portal faces (`scope::portal_faces`), where docking puts it, not on
/// the flow side the flow rule gives (else the state diagrams fail with
/// `blocked-terminal`); a repair's rotation moves it along.
#[test]
fn a_feedback_end_on_a_closed_group_reserves_its_faced_side() {
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(100), GroupMeasurement::new(100));
    let mut inner = Node::new(1);
    inner.parent = Some(GroupId(100));
    g.add_node(inner, NodeMeasurement::new(1, 60.0, 30.0));
    g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
    let (n, c) = (Endpoint::Node(NodeId(0)), Endpoint::Group(GroupId(100)));
    g.add_edge(Edge::new(0, c, n), EdgeMeasurement::new(0));
    let mut m = EdgeMeasurement::new(1);
    m.target_marker = Marker {
        length: 19.0,
        width: 14.0,
        stacks: false,
    };
    g.add_edge(Edge::new(1, n, c), m);
    let o = LayoutOptions::default();
    let h = Hierarchy::build(&g, &o).unwrap();
    let portal = h.portals.iter().find(|p| p.edge == EdgeId(1)).unwrap().id;
    // The group ranks first: the edge back into it enters from below.
    let faces = BTreeMap::from([(portal, Side::Bottom)]);
    let terms: Vec<_> = [n, c].map(Terminal::Item).into();
    let reserve = |repairs: &Repairs| plan(&g, &h, ScopeId(0), &terms, &[2, 0], &BTreeMap::new(), 8.0, repairs, &faces).terminals[1];
    let r = reserve(&Repairs::default());
    assert_eq!((get(r, Side::Bottom), get(r, Side::Top)), (19.0, 0.0));
    let mut rotated = Repairs::default();
    rotated.rotate_portal(portal, 1);
    let r = reserve(&rotated);
    assert_eq!((get(r, Side::Top), get(r, Side::Bottom)), (19.0, 0.0));
}

/// The one portal rule (`portal_face`): a portal whose other end is the
/// parent's own border faces along the parent's flow (it fell to the
/// placed group's own center, always Bottom, before), and one whose other
/// end shares its rank docks beside it, reserved on both sides across the
/// flow.
#[test]
fn a_portal_faces_along_the_flow_or_beside_its_group() {
    // Node 0 outside group 100, which holds group 101 around node 1.
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(100), GroupMeasurement::new(100));
    let mut child = Group::new(101);
    child.parent = Some(GroupId(100));
    g.add_group(child, GroupMeasurement::new(101));
    let mut inner = Node::new(1);
    inner.parent = Some(GroupId(101));
    g.add_node(inner, NodeMeasurement::new(1, 60.0, 30.0));
    g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
    let n = Endpoint::Node(NodeId(0));
    g.add_edge(Edge::new(0, n, Endpoint::Node(NodeId(1))), EdgeMeasurement::new(0));
    let o = LayoutOptions {
        nested_groups: true,
        ..LayoutOptions::default()
    };
    let h = Hierarchy::build(&g, &o).unwrap();
    let faces = BTreeMap::new();
    let face = |group: u32| {
        let portal = (h.portals.iter()).find(|p| p.group == GroupId(group)).unwrap();
        portal_face(&h, &Repairs::default(), &faces, portal)
    };
    // The edge enters group 101 from group 100's own border.
    assert_eq!(face(101), PortalFace::Side(Side::Top));
    // Group 100's portal has no face from the ranks: beside it.
    assert_eq!(
        face(100),
        PortalFace::Beside {
            sides: [Side::Left, Side::Right],
            other: n
        }
    );

    // An edge to a closed group itself, its other end on the group's rank.
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(100), GroupMeasurement::new(100));
    let mut inner = Node::new(1);
    inner.parent = Some(GroupId(100));
    g.add_node(inner, NodeMeasurement::new(1, 60.0, 30.0));
    g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 30.0));
    let c = Endpoint::Group(GroupId(100));
    let mut m = EdgeMeasurement::new(0);
    m.target_marker = Marker {
        length: 19.0,
        width: 14.0,
        stacks: false,
    };
    g.add_edge(Edge::new(0, n, c), m);
    let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
    let terms: Vec<_> = [n, c].map(Terminal::Item).into();
    let r = plan(&g, &h, ScopeId(0), &terms, &[0, 0], &BTreeMap::new(), 8.0, &Repairs::default(), &faces).terminals[1];
    assert_eq!(
        [Side::Left, Side::Right, Side::Top, Side::Bottom].map(|s| get(r, s)),
        [19.0, 19.0, 0.0, 0.0]
    );
}

/// A labeled loop on a closed group keeps its parent's bookkeeping on the
/// side its portals dock on (`portal_face`): a topology repair that names
/// the group's own scope rotates its portals, not the parent's terminal,
/// and the loop's side (`EndSides::side`, read by `loop_label_room` and
/// `loop_reach`) moves with them.
#[test]
fn a_closed_group_loop_rotates_with_its_portals() {
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(100), GroupMeasurement::new(100));
    let mut inner = Node::new(1);
    inner.parent = Some(GroupId(100));
    g.add_node(inner, NodeMeasurement::new(1, 60.0, 30.0));
    let c = Endpoint::Group(GroupId(100));
    let mut m = EdgeMeasurement::new(0);
    m.label = Some(Size::new(40.0, 18.0));
    let mut e = Edge::new(0, c, c);
    e.label = Some("loop".into());
    g.add_edge(e, m);
    let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
    let mut repairs = Repairs::default();
    repairs.apply(
        &h,
        &crate::diagnostics::LayoutFeedback::NeedTopologyRevision(crate::diagnostics::TopologyDemand {
            scope: h.scope(Some(GroupId(100))),
            edge: Some(EdgeId(0)),
            reason: "test".into(),
        }),
    );
    let faces = BTreeMap::new();
    let sides = end_sides(&g, &h, ScopeId(0), 8.0, &repairs, &faces, &|_, _| false);
    for portal in h.portals.iter().filter(|p| p.edge == EdgeId(0)) {
        assert_eq!(portal_face(&h, &repairs, &faces, portal), PortalFace::Side(Side::Bottom));
    }
    // Rotated from the documented right side, as its portals are.
    assert_eq!(sides.side(EdgeId(0)), Some(Side::Bottom));
}
/// An edge part that leaves its closed group upstream (its portal faces
/// the group's incoming side while the inner item is the source) docks its
/// inner end like a feedback end (`inward`), and `plan` reserves its
/// arrowhead there, on the side it docks, not on the flow's outgoing side.
#[test]
fn an_inward_end_is_reserved_where_it_docks() {
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(100), GroupMeasurement::new(100));
    let mut inner = Node::new(1);
    inner.parent = Some(GroupId(100));
    g.add_node(inner, NodeMeasurement::new(1, 60.0, 30.0));
    g.add_node(Node::new(2), NodeMeasurement::new(2, 60.0, 30.0));
    let mut m = EdgeMeasurement::new(0);
    m.source_marker = Marker {
        length: 10.0,
        width: 10.0,
        stacks: false,
    };
    g.add_edge(Edge::new(0, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(2))), m);
    let options = LayoutOptions {
        nested_groups: true,
        ..LayoutOptions::default()
    };
    let h = Hierarchy::build(&g, &options).unwrap();
    let scope = h.scope(Some(GroupId(100)));
    let portal = (h.portals.iter())
        .find(|p| p.group == GroupId(100) && p.edge == EdgeId(0))
        .expect("the group's portal")
        .id;
    let terms = [Terminal::Item(Endpoint::Node(NodeId(1)))];
    let reserve = |faces: &BTreeMap<PortalId, Side>| plan(&g, &h, scope, &terms, &[0], &BTreeMap::new(), 8.0, &Repairs::default(), faces);
    // The other end ranks above the group: the portal faces its top.
    let r = reserve(&BTreeMap::from([(portal, Side::Top)]));
    assert!(r.loops.inward(EdgeId(0)));
    assert!(get(r.arrowheads[0], Side::Top) > 0.0);
    assert_eq!(get(r.arrowheads[0], Side::Bottom), 0.0);
    // Along the flow (no face given), it leaves downward.
    let r = reserve(&BTreeMap::new());
    assert!(!r.loops.inward(EdgeId(0)));
    assert_eq!(get(r.arrowheads[0], Side::Top), 0.0);
    assert!(get(r.arrowheads[0], Side::Bottom) > 0.0);
}
/// A target marker of `width`, stacking or not.
fn head(width: f64, stacks: bool) -> Marker {
    Marker { length: 8.0, width, stacks }
}
#[test]
fn a_side_mixing_stacking_heads_with_a_hollow_marker_spills_at_its_full_pitch() {
    // Five arrival classes on a 25-wide top: stacking heads 10, 12, 14 and
    // 16 wide and a hollow 5-wide marker. With one hollow end the side's
    // pitch is half the widest head (8): 4 * 8 = 32 exceeds 0.9 * 25, so
    // ends spill; per marker the hollow one's 4 would make it 16 and fit.
    let mut g = fan_in(NodeMeasurement::new(0, 25.0, 30.0), &[10.0, 12.0, 14.0, 16.0, 5.0], false);
    for (i, e) in g.edges.iter_mut().enumerate() {
        e.target_marker.stacks = i < 4;
    }
    let (_, sides) = decide(&g, Direction::Down);
    assert!((0..5).any(|e| sides.spilled(EdgeId(e), false).is_some()));
    // All stacking (a 5-wide head instead): 4 * 2 fits, nothing spills.
    g.edges[4].target_marker.stacks = true;
    let (_, sides) = decide(&g, Direction::Down);
    assert!((0..5).all(|e| sides.spilled(EdgeId(e), false).is_none()));
}
#[test]
fn a_loop_beside_a_mixed_side_takes_its_full_pitch() {
    // On an 18-high right side a loop with a stacking 14-wide head docks;
    // a second loop with a hollow 5-wide head joins it only if three gaps
    // fit 0.9 * 18: at the mixed side's pitch (half the widest head, 7)
    // they do not, so it moves to the opposite side; per marker (4) they
    // would.
    let mut g = MeasuredGraph::default();
    g.add_node(Node::new(0), NodeMeasurement::new(0, 60.0, 18.0));
    let n = Endpoint::Node(NodeId(0));
    for (i, marker) in [head(14.0, true), head(5.0, false)].into_iter().enumerate() {
        let mut m = EdgeMeasurement::new(i as u32);
        m.target_marker = marker;
        g.add_edge(Edge::new(i as u32, n, n), m);
    }
    let (_, sides) = decide(&g, Direction::Down);
    assert_eq!(sides.side(EdgeId(0)), Some(Side::Right));
    assert_eq!(sides.side(EdgeId(1)), Some(Side::Left));
    // Both stacking: three gaps of a quarter clearance fit, it stays.
    g.edges[1].target_marker.stacks = true;
    let (_, sides) = decide(&g, Direction::Down);
    assert_eq!(sides.side(EdgeId(1)), Some(Side::Right));
}

/// Mermaid's `orderedSelfLoopSides`: left, right, top, bottom, emptier
/// sides first.
#[test]
fn grid_loops_take_mermaids_side_order() {
    let mut taken = BTreeMap::<Side, usize>::new();
    let mut sides = Vec::new();
    for _ in 0..5 {
        let side = grid_loop_side(&|at| taken.get(&at).copied().unwrap_or(0), &|_| 0.0);
        *taken.entry(side).or_default() += 1;
        sides.push(side);
    }
    assert_eq!(sides, [Side::Left, Side::Right, Side::Top, Side::Bottom, Side::Left]);
    // A connector end on the left moves the first loop right.
    assert_eq!(grid_loop_side(&|at| usize::from(at == Side::Left), &|_| 0.0), Side::Right);
    // A side without room is passed over; without any, the least loaded
    // is taken.
    let load = |at: Side| if at == Side::Top { 0.5 } else { 2.0 };
    assert_eq!(grid_loop_side(&|_| 0, &load), Side::Top);
    let load = |at: Side| if at == Side::Bottom { 1.5 } else { 3.0 };
    assert_eq!(grid_loop_side(&|_| 0, &load), Side::Bottom);
}

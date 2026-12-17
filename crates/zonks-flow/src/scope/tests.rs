use super::ordering::exact_sides;
use super::*;
#[test]
fn docking_keeps_only_settled_exact_sides() {
    let side = |n: u32, s: Side| (Endpoint::Node(NodeId(n)), s);
    let ends = |e: &[u32]| e.iter().map(|&e| (EdgeId(e), true)).collect::<Vec<_>>();
    let order: SideOrders = [
        (side(0, Side::Bottom), (ends(&[1, 2]), true)),
        (side(1, Side::Top), (ends(&[3, 4]), true)),
        // An end toward a portal placed later (seed 1467): a stand-in.
        (side(2, Side::Right), (ends(&[5, 6]), false)),
    ]
    .into_iter()
    .collect();
    let settled = exact_sides(order.clone(), None);
    assert_eq!(settled.keys().copied().collect::<Vec<_>>(), [side(0, Side::Bottom), side(1, Side::Top)]);
    // The rounds ran out and the last coordinates reorder node 1's side
    // (seed 564): docking orders it by the real positions.
    let mut placed = order.clone();
    placed.get_mut(&side(1, Side::Top)).unwrap().0.reverse();
    let settled = exact_sides(order, Some(&placed));
    assert_eq!(settled.into_iter().collect::<Vec<_>>(), [(side(0, Side::Bottom), ends(&[1, 2]))]);
}

/// A closed group's side with border ports is as long as their places and
/// its members need, not a blind per-port reservation: five connectors from
/// one member through the bottom border leave a box only its padding and
/// lanes wider than its ports' span, not the `(count + 2)` pitches at 70 %
/// use it reserved before (260 here).
#[test]
fn a_side_of_border_ports_is_as_long_as_their_places() {
    const CLEARANCE: f64 = 8.0;
    let mut g = MeasuredGraph::default();
    let group = GroupId(100);
    let mut measurement = GroupMeasurement::new(group.0);
    measurement.title = Some(Size::new(30.0, 20.0));
    g.add_group(Group::new(group.0), measurement);
    let node = |n: u32| Endpoint::Node(NodeId(n));
    for id in 0..6 {
        let mut n = Node::new(id);
        n.parent = (id == 0).then_some(group);
        g.add_node(n, NodeMeasurement::new(id, 80.0, 40.0));
    }
    let marker = Marker {
        length: 10.0,
        width: 10.0,
        ..Default::default()
    };
    for id in 1..6 {
        let mut e = EdgeMeasurement::new(id);
        e.target_marker = marker;
        g.add_edge(Edge::new(id, node(0), node(id)), e);
    }
    let pitch = 2.0 * CLEARANCE + marker.width;
    for refinement in [false, true] {
        let options = LayoutOptions {
            edge_clearance: CLEARANCE,
            refinement,
            ..Default::default()
        };
        let r = crate::layout(crate::LayoutRequest::new(&g, &options)).unwrap();
        let bounds = r.scene.groups.iter().find(|b| b.id == group).unwrap().bounds;
        let member = r.scene.nodes.iter().find(|n| n.id == NodeId(0)).unwrap().bounds;
        let ports: Vec<f64> = (r.scene.portals.iter())
            .filter(|p| p.group == group && p.side == Side::Bottom)
            .map(|p| p.position.x)
            .collect();
        assert_eq!(ports.len(), 5, "refinement {refinement}");
        let low = ports.iter().copied().fold(member.x, f64::min);
        let high = ports.iter().copied().fold(member.right(), f64::max);
        // Padding (20) and a long connector's lane room (three clearances) on either side.
        assert!(
            bounds.width <= high - low + 2.0 * (20.0 + 3.0 * CLEARANCE) + EPSILON,
            "refinement {refinement}: {bounds:?}, ports {ports:?}"
        );
        assert!(bounds.width < 7.0 * pitch / 0.7, "refinement {refinement}: {bounds:?}");
    }
}

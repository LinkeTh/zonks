use super::*;
use crate::model::*;
#[test]
fn labels_lie_only_in_their_owner_group_and_its_ancestors() {
    // In lane L, A contains B (both open); C open and D closed beside
    // them. A label owned by B may lie in B and A, never in C or D.
    let mut g = MeasuredGraph::default();
    let (l, a, b, c, d) = (GroupId(99), GroupId(100), GroupId(101), GroupId(102), GroupId(103));
    for (id, parent) in [(l, None), (a, Some(l)), (b, Some(a)), (c, Some(l)), (d, Some(l))] {
        let mut group = Group::new(id.0);
        group.parent = parent;
        g.add_group(group, GroupMeasurement::new(id.0));
    }
    for (id, parent) in [(0, Some(b)), (1, Some(b)), (2, Some(c)), (3, Some(d)), (4, Some(l))] {
        let mut node = Node::new(id);
        node.parent = parent;
        g.add_node(node, NodeMeasurement::new(id, 40.0, 20.0));
    }
    let node = |n: u32| Endpoint::Node(NodeId(n));
    for (id, s, t) in [(0, 0, 1), (1, 1, 4), (2, 2, 4)] {
        g.add_edge(Edge::new(id, node(s), node(t)), EdgeMeasurement::new(id));
    }
    // Shared layers in lane mode: the linked groups are open.
    let options = LayoutOptions {
        lanes: true,
        ..Default::default()
    };
    let h = Hierarchy::build(&g, &options).unwrap();
    assert!(h.is_open(b) && h.is_open(c) && !h.is_open(d));
    let hosts = LabelHosts::new(&h, h.scope(Some(b)));
    assert!(hosts.admits(b) && hosts.admits(a));
    assert!(!hosts.admits(c) && !hosts.admits(d));
    // Excluded boxes keep the label exactly one clearance away (8): a
    // box 12 away (between one and two clearances) admits it, open or
    // closed, as placement beside docks, alignment and the validator
    // all test by `excludes`; a box 4 away does not.
    let label = Rect::new(0.0, 0.0, 10.0, 10.0);
    let at = |gap: f64| Rect::new(10.0 + gap, 0.0, 10.0, 10.0);
    for group in [c, d] {
        assert!(!hosts.excludes(group, at(12.0), label, 8.0));
        assert!(!hosts.excludes(group, at(8.0), label, 8.0));
        assert!(hosts.excludes(group, at(4.0), label, 8.0));
    }
    assert!(!hosts.excludes(a, at(4.0), label, 8.0));
}

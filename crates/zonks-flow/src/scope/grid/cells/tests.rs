//! Direct checks of semantic tracks, independent of physical spacing.
use super::*;
use crate::model::*;

fn node(i: u32) -> Endpoint {
    Endpoint::Node(NodeId(i))
}
fn group(i: u32) -> Endpoint {
    Endpoint::Group(GroupId(i))
}
fn graph(parents: &[Option<u32>], groups: &[Option<u32>]) -> MeasuredGraph {
    let mut g = MeasuredGraph::default();
    for (i, &p) in groups.iter().enumerate() {
        let mut item = Group::new(i as u32);
        item.parent = p.map(GroupId);
        g.add_group(item, GroupMeasurement::new(i as u32));
    }
    for (i, &p) in parents.iter().enumerate() {
        let mut n = Node::new(i as u32);
        n.parent = p.map(GroupId);
        g.add_node(n, NodeMeasurement::new(i as u32, 40.0, 20.0));
    }
    g
}
fn edge(g: &mut MeasuredGraph, a: u32, b: u32, sa: Side, sb: Side) {
    let id = g.edges.len() as u32;
    let mut e = Edge::new(id, node(a), node(b));
    e.source_side = Some(sa);
    e.target_side = Some(sb);
    g.add_edge(e, EdgeMeasurement::new(id));
}
fn hint(g: &mut MeasuredGraph, a: u32, b: u32, row: bool) {
    g.semantic.align_constraints.push(AlignConstraint {
        first: node(a),
        second: node(b),
        row,
    });
}
fn cells(g: &MeasuredGraph) -> Result<BTreeMap<Endpoint, Cell>, LayoutError> {
    derive(
        g,
        &Hierarchy::build(
            g,
            &LayoutOptions {
                placement: Placement::Grid,
                ..Default::default()
            },
        )?,
        WorkBudget::default().grid_vertices,
    )
}

#[test]
fn conflicting_cells_advance_on_the_later_relation_axis() {
    use Side::*;
    let mut g = graph(&[None; 5], &[]);
    for (a, b, sa, sb) in [(0, 1, Bottom, Top), (0, 2, Right, Left), (1, 3, Right, Left), (2, 4, Bottom, Top)] {
        edge(&mut g, a, b, sa, sb);
    }
    let c = cells(&g).unwrap();
    assert_eq!(
        [c[&node(0)], c[&node(1)], c[&node(2)], c[&node(3)], c[&node(4)]],
        [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2)]
    );
}

#[test]
fn side_pairs_overwrite_before_visit_and_repeated_sides_do_not_step() {
    use Side::*;
    let mut g = graph(&[None; 5], &[]);
    for (a, b, sa, sb) in [
        (0, 1, Bottom, Top),
        (0, 2, Right, Left),
        (1, 3, Right, Left),
        (2, 3, Right, Left),
        (0, 4, Top, Top),
    ] {
        edge(&mut g, a, b, sa, sb);
    }
    let c = cells(&g).unwrap();
    assert_eq!((c[&node(3)].0 - c[&node(0)].0, c[&node(3)].1 - c[&node(0)].1), (2, 0));
    assert!(c.values().collect::<BTreeSet<_>>().len() == 5);
    let items = Items::new(&g, &Hierarchy::build(&g, &LayoutOptions::default()).unwrap());
    let (_, parts) = walk::positions(&g, &items).unwrap();
    assert_ne!(parts[0], parts[4]);
    edge(&mut g, 0, 4, Bottom, Top);
    let (_, parts) = walk::positions(&g, &items).unwrap();
    assert_eq!(parts[0], parts[4]);
    assert_ne!(parts[0], parts[1]);
}

#[test]
fn two_declared_tiers_share_columns_through_nested_groups() {
    let mut g = graph(&[Some(1), Some(1), Some(1), Some(2), Some(2), Some(2)], &[None, Some(0), None]);
    for i in 0..3 {
        edge(&mut g, i, 3 + i, Side::Bottom, Side::Top);
        hint(&mut g, i, 3 + i, false);
    }
    for i in [0, 1, 3, 4] {
        hint(&mut g, i, i + 1, true);
    }
    let c = cells(&g).unwrap();
    for i in 0..3 {
        assert_eq!(c[&node(i)].1, c[&node(0)].1);
        assert_eq!(c[&node(i + 3)].1, c[&node(3)].1);
        assert_eq!(c[&node(i)].0, c[&node(i + 3)].0);
        assert!(c[&node(i)].1 < c[&node(i + 3)].1);
        if i > 0 {
            assert!(c[&node(i - 1)].0 < c[&node(i)].0);
        }
    }
    assert_eq!(c[&group(0)], c[&node(0)]);
}

#[test]
fn contradictory_declared_orders_have_a_typed_error() {
    let mut g = graph(&[None; 2], &[]);
    hint(&mut g, 0, 1, true);
    hint(&mut g, 1, 0, true);
    assert!(matches!(cells(&g),Err(LayoutError::ConstraintConflict(d)) if d.code=="grid-align"));
}

#[test]
fn only_the_allowed_group_axis_builds_a_shared_inferred_list() {
    let mut g = graph(&[Some(0), Some(1), None], &[None, None]);
    let h = Hierarchy::build(&g, &LayoutOptions::default()).unwrap();
    let items = Items::new(&g, &h);
    // The separate ungrouped item belongs to another walk component.
    let raw = [(0, 0), (1, 0), (2, 0)];
    let parts = [0, 0, 1];
    let has_row = |g: &MeasuredGraph| {
        relations::inferred(g, &items, &raw, &parts)
            .unwrap()
            .iter()
            .any(|&(axis, _, _, eq)| axis == 1 && eq)
    };
    assert!(!has_row(&g));
    edge(&mut g, 0, 1, Side::Right, Side::Left);
    assert!(has_row(&g));
    hint(&mut g, 1, 2, true);
    assert!(!has_row(&g));
}

#[test]
fn overlapping_group_extents_separate_without_losing_hard_columns() {
    let mut g = graph(&[Some(0), Some(0), Some(1), Some(1), Some(1)], &[None, None, None]);
    for (a, b, sa, sb) in [
        (0, 2, Side::Right, Side::Left),
        (2, 3, Side::Bottom, Side::Top),
        (3, 1, Side::Left, Side::Right),
    ] {
        edge(&mut g, a, b, sa, sb);
    }
    hint(&mut g, 0, 1, false);
    let c = cells(&g).unwrap();
    let a = Bounds::of([c[&node(0)], c[&node(1)]].into_iter()).unwrap();
    let b = Bounds::of([c[&node(2)], c[&node(3)], c[&node(4)]].into_iter()).unwrap();
    assert!(!a.intersects(b));
    assert!(!a.intersects(Bounds::point(c[&group(2)])) && !b.intersects(Bounds::point(c[&group(2)])));
    assert_eq!(c[&node(0)].0, c[&node(1)].0);
    assert!(c[&node(0)].1 < c[&node(1)].1);
}

#[test]
fn a_single_sink_centers_on_an_aligned_fan_and_keeps_its_declared_column() {
    for n in [2, 3, 4, 5] {
        let mut g = graph(&vec![None; n + 1], &[]);
        let sink = n as u32;
        for i in 0..sink {
            edge(&mut g, i, sink, Side::Bottom, Side::Top);
            if i > 0 {
                hint(&mut g, i - 1, i, true);
            }
        }
        let c = cells(&g).unwrap();
        let x = c[&node(sink)].0;
        if n % 2 == 0 {
            assert!(c[&node(sink / 2 - 1)].0 < x && x < c[&node(sink / 2)].0);
        } else {
            assert_eq!(x, c[&node(sink / 2)].0);
        }
        hint(&mut g, 0, sink, false);
        let c = cells(&g).unwrap();
        assert_eq!(c[&node(0)].0, c[&node(sink)].0);
    }
}

#[test]
fn a_multi_service_group_port_does_not_occupy_its_first_service_port() {
    use Side::*;
    let mut g = graph(&[Some(0), Some(0), Some(1)], &[None, None]);
    edge(&mut g, 0, 1, Right, Left);
    let mut border = Edge::new(1, group(0), group(1));
    border.source_side = Some(Right);
    border.target_side = Some(Left);
    g.add_edge(border, EdgeMeasurement::new(1));
    let h = Hierarchy::build_checked(
        &g,
        &LayoutOptions {
            placement: Placement::Grid,
            ..Default::default()
        },
    )
    .unwrap();
    let items = Items::new(&g, &h);
    let (_, part) = walk::positions(&g, &items).unwrap();
    assert_eq!(part[0], part[1]);
    assert_ne!(part[0], part[2]);
    assert_eq!(items.walk_anchor(group(1)), items.walk_anchor(node(2)));
    let c = derive(&g, &h, WorkBudget::default().grid_vertices).unwrap();
    assert_eq!(c[&node(0)].1, c[&node(1)].1);
    assert!(c[&node(0)].0 < c[&node(1)].0 && c[&node(1)].0 < c[&node(2)].0);
}

#[test]
fn cross_group_opposing_faces_hold_even_when_contents_extend_past_the_link() {
    use Side::*;
    let mut g = graph(&[Some(0), Some(1), Some(1), Some(1), Some(1), Some(1)], &[None, None]);
    edge(&mut g, 0, 1, Right, Left);
    edge(&mut g, 1, 2, Bottom, Top);
    for i in 2..5 {
        edge(&mut g, i, i + 1, Left, Right);
    }
    let c = cells(&g).unwrap();
    assert!((1..6).all(|i| c[&node(0)].0 < c[&node(i)].0));
    assert_eq!(c[&node(0)].1, c[&node(1)].1);
}

#[test]
fn intersecting_sibling_hulls_preserve_cross_group_row_and_column_orders() {
    let mut g = graph(&[Some(0), Some(0), Some(1), Some(2), Some(2)], &[None; 3]);
    hint(&mut g, 1, 3, true);
    hint(&mut g, 2, 4, false);
    let c = cells(&g).unwrap();
    let frame = |ids: &[u32]| Bounds::of(ids.iter().map(|&i| c[&node(i)])).unwrap();
    let groups = [frame(&[0, 1]), frame(&[2]), frame(&[3, 4])];
    assert!(!groups[0].intersects(groups[1]));
    assert!(groups[0].high.0 < groups[2].low.0);
    assert!(groups[1].high.1 < groups[2].low.1);
    assert_eq!(c[&node(1)].1, c[&node(3)].1);
    assert_eq!(c[&node(2)].0, c[&node(4)].0);
}

#[test]
fn renaming_ids_keeps_the_same_rows_and_columns() {
    let run = |ns: [u32; 4], gs: [u32; 3]| {
        let mut g = MeasuredGraph::default();
        for id in gs {
            g.add_group(Group::new(id), GroupMeasurement::new(id));
        }
        for (id, parent) in ns.into_iter().zip([gs[0], gs[2], gs[1], gs[2]]) {
            let mut n = Node::new(id);
            n.parent = Some(GroupId(parent));
            g.add_node(n, NodeMeasurement::new(id, 30., 30.));
        }
        edge(&mut g, ns[0], ns[1], Side::Right, Side::Bottom);
        edge(&mut g, ns[0], ns[2], Side::Right, Side::Left);
        edge(&mut g, ns[2], ns[3], Side::Left, Side::Right);
        let c = cells(&g).unwrap();
        ns.map(|i| c[&node(i)])
    };
    let base = run([0, 2, 4, 5], [0, 1, 2]);
    assert_eq!(base, run([0, 2, 4, 5], [3, 2, 1]));
    assert_eq!(base, run([97, 2, 11, 0], [500, 4, 7]));
}

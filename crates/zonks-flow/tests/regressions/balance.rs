use super::*;

/// The gap across the flow between nodes `a` and `b`.
fn gap_across(r: &LayoutResult, direction: Direction, a: u32, b: u32) -> f64 {
    let span = |n: u32| {
        let b = r.scene.nodes.iter().find(|x| x.id == NodeId(n)).unwrap().bounds;
        if direction.horizontal() { (b.y, b.bottom()) } else { (b.x, b.right()) }
    };
    let (a, b) = (span(a), span(b));
    (b.0 - a.1).max(a.0 - b.1)
}

#[test]
fn a_source_stays_next_to_its_only_target() {
    let g = graph(&[(70.0, 40.0); 10], &FAN_IN);
    let spacing = LayoutOptions::default().node_spacing;
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        let gap = gap_across(&r, direction, 4, 1);
        assert!(gap <= spacing, "{direction:?}: 4 lies {gap} away from 1");
    }
}

#[test]
fn a_group_moves_whole_with_its_member() {
    in_modes(|| {
        // The same graph with 4 alone in a titled group: the group moves whole
        // with it, beside 1, with its title and its member within it.
        let mut g = graph(&[(70.0, 40.0); 10], &FAN_IN);
        let mut m = GroupMeasurement::new(0);
        m.title = Some(Size::new(40.0, 20.0));
        g.add_group(Group::new(0), m);
        let spacing = LayoutOptions::default().node_spacing;
        for n in &mut g.semantic.nodes {
            if n.id.0 == 4 {
                n.parent = Some(GroupId(0));
            }
        }
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            let group = &r.scene.groups[0];
            let member = r.scene.nodes.iter().find(|n| n.id.0 == 4).unwrap();
            assert!(group.bounds.contains_rect(member.bounds), "{direction:?}");
            let gap = gap_across(&r, direction, 4, 1);
            assert!(gap <= 3.0 * spacing, "{direction:?}: 4 lies {gap} away from 1");
            let title = group.title.unwrap();
            assert!(group.bounds.contains_rect(title), "{direction:?}: {title:?} outside {:?}", group.bounds);
            // A title leaves the centre only for an edge through its header:
            // 4's edge to 1 leaves through it in `Up` alone.
            if direction != Direction::Up {
                let (title, group) = (title.center().x, group.bounds.center().x);
                assert!((title - group).abs() <= 1e-6, "{direction:?}: title centre {title} off {group}");
            }
        }
    });
}

/// Node 4's only edge leads into 1 (`4 --> 1`), which sits on the far side
/// of the drawing; the compaction toward one side alone leaves 4 at the
/// drawing's near edge, far from 1.
const FAN_IN: [(u32, u32); 11] = [(7, 3), (3, 8), (7, 0), (1, 6), (2, 8), (5, 6), (4, 1), (3, 9), (6, 1), (9, 5), (7, 1)];

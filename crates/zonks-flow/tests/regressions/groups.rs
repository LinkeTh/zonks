//! Open and closed groups: entries, boxes and members.
use super::*;

#[test]
fn edges_enter_groups_on_the_flow_side_without_detours() {
    // In a lane, where the linked group is open (lane mode keeps shared
    // layers).
    for direction in DIRECTIONS {
        let r = solve_lane(&group_entry(None), direction);
        assert_eq!(r.scene.portals[0].side, direction.incoming(), "{direction:?}");
        assert_eq!(r.metrics.bends, 0, "{direction:?}");
    }
    // A title never stands over the entry, and the connector does not jog
    // around it: in a vertical flow the title floats beside the entry at
    // the member's centre, and the box widens only as far as that takes
    // (padding, half the member, a clearance, the title, padding).
    let title = Size::new(60.0, 20.0);
    let clearance = LayoutOptions::default().edge_clearance;
    for direction in DIRECTIONS {
        let r = solve_lane(&group_entry(Some(title)), direction);
        let group = &r.scene.groups[0];
        if !direction.horizontal() {
            let member = r.scene.nodes.iter().find(|n| n.id == NodeId(1)).unwrap();
            let pad = GroupMeasurement::new(0).padding;
            let fit = pad.left + member.bounds.width / 2.0 + clearance + title.width + pad.right;
            assert!(group.bounds.width <= fit + 1e-6, "{direction:?}: {} wide", group.bounds.width);
        }
        let portal = &r.scene.portals[0];
        assert_eq!(portal.side, direction.incoming(), "{direction:?}");
        let band = group.title_band(LayoutOptions::default().edge_clearance).unwrap();
        assert!(!band.inflate(-1e-6).contains(portal.position), "{direction:?}");
        assert_eq!(r.metrics.bends, 0, "{direction:?}");
    }
}

#[test]
fn group_boundaries_do_not_reserve_an_empty_rank() {
    // At a rank spacing above the docking lane (at the default, the lane
    // alone needs more than a rank gap).
    let options = spaced();
    let r = solve_in(Mode::Lane, &group_entry(None), Direction::Down, &options);
    let group = &r.scene.groups[0];
    let first = r.scene.nodes.iter().find(|n| n.id == NodeId(1)).unwrap();
    let padding = GroupMeasurement::new(0).padding.top;
    // Padding plus the docking lane, not a whole rank gap for the border.
    assert!(
        first.bounds.y - group.bounds.y < padding + options.rank_spacing,
        "{} vs {}",
        first.bounds.y,
        group.bounds.y
    );
    // The open group's first member follows its upstream neighbour directly.
    assert_eq!(first.rank, 1);
}

#[test]
fn edges_to_an_open_group_itself_dock_on_its_box() {
    in_modes(|| {
        // A -> group (X -> Y) -> B, where both outside links end on the group.
        let mut g = graph(&[(80.0, 40.0); 4], &[(1, 2)]);
        g.add_group(Group::new(0), GroupMeasurement::new(0));
        for n in &mut g.semantic.nodes[1..3] {
            n.parent = Some(GroupId(0));
        }
        let group = Endpoint::Group(GroupId(0));
        for (id, source, target) in [(1, Endpoint::Node(NodeId(0)), group), (2, group, Endpoint::Node(NodeId(3)))] {
            let mut m = EdgeMeasurement::new(id);
            m.target_marker = Marker {
                length: 10.0,
                width: 8.0,
                stacks: false,
            };
            g.add_edge(Edge::new(id, source, target), m);
        }
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            let bounds = r.scene.groups[0].bounds;
            let portal = |edge: u32| r.scene.portals.iter().find(|p| p.edge == EdgeId(edge) && p.group == GroupId(0)).unwrap();
            // The group is laid out with its neighbours: A before, B after it.
            let along = |p: Point| match direction {
                Direction::Down => p.y,
                Direction::Up => -p.y,
                Direction::Right => p.x,
                Direction::Left => -p.x,
            };
            let node = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds;
            assert!(along(node(0).center()) < along(bounds.center()), "{direction:?}");
            assert!(along(node(3).center()) > along(bounds.center()), "{direction:?}");
            // Arrivals dock on the incoming side, departures on the outgoing one.
            assert_eq!(portal(1).side, direction.incoming(), "{direction:?}");
            assert_eq!(portal(2).side, direction.outgoing(), "{direction:?}");
            let into = r.scene.edges.iter().find(|e| e.id == EdgeId(1)).unwrap();
            let out = r.scene.edges.iter().find(|e| e.id == EdgeId(2)).unwrap();
            assert!(Shape::Rectangle.on_outline(bounds, *into.points.last().unwrap()));
            assert!(Shape::Rectangle.on_outline(bounds, out.points[0]));
            // The arrowhead stays outside the box.
            let marker = into.target_marker.unwrap();
            assert!(!marker.overlaps(bounds), "{direction:?}");
        }
    });
}

/// A -> X -> Y -> B with X and Y in group 0, and the response B -> X.
fn group_roundtrip() -> MeasuredGraph {
    let mut g = graph(&[(80.0, 40.0); 4], &[(0, 1), (1, 2), (2, 3), (3, 1)]);
    let mut m = GroupMeasurement::new(0);
    m.title = Some(Size::new(60.0, 20.0));
    g.add_group(Group::new(0), m);
    for n in &mut g.semantic.nodes[1..3] {
        n.parent = Some(GroupId(0));
    }
    g
}

#[test]
fn open_group_members_join_their_neighbours_flow() {
    for direction in DIRECTIONS {
        let r = solve_lane(&group_roundtrip(), direction);
        let route = |id: u32| r.scene.edges.iter().find(|e| e.id == EdgeId(id)).unwrap();
        let node = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap();
        // The connector from upstream reaches the member straight, beside
        // the title, through one portal on the group's flow side.
        assert_eq!(route(0).points.len(), 2, "{direction:?}");
        let portals: Vec<_> = r.scene.portals.iter().filter(|p| p.edge == EdgeId(0)).collect();
        assert_eq!(portals.len(), 1);
        assert_eq!(portals[0].side, direction.incoming(), "{direction:?}");
        // The response is a reversed connector: it enters X on X's
        // outgoing side.
        let x = node(1).outline;
        let end = *route(3).points.last().unwrap();
        let on_outgoing = match direction.outgoing() {
            Side::Bottom => (end.y - x.bottom()).abs() < 1e-6,
            Side::Top => (end.y - x.y).abs() < 1e-6,
            Side::Right => (end.x - x.right()).abs() < 1e-6,
            Side::Left => (end.x - x.x).abs() < 1e-6,
        };
        assert!(on_outgoing, "{direction:?}: {end:?} on {x:?}");
        // Members rank with their neighbours: X follows A directly.
        assert_eq!(node(1).rank, node(0).rank + 1, "{direction:?}");
    }
}

#[test]
fn open_boxes_keep_outsiders_out_and_contain_nested_boxes() {
    in_modes(|| {
        // Group 0 holds X and open group 1 (holding Y); a sibling chain beside
        // them shares their ranks.
        let mut g = graph(&[(80.0, 40.0); 6], &[(0, 1), (1, 2), (2, 3), (0, 4), (4, 5), (5, 3)]);
        let mut outer = GroupMeasurement::new(0);
        outer.title = Some(Size::new(90.0, 20.0));
        g.add_group(Group::new(0), outer);
        let mut inner = Group::new(1);
        inner.parent = Some(GroupId(0));
        let mut measured = GroupMeasurement::new(1);
        measured.title = Some(Size::new(50.0, 20.0));
        g.add_group(inner, measured);
        g.semantic.nodes[1].parent = Some(GroupId(0));
        g.semantic.nodes[2].parent = Some(GroupId(1));
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            let group = |id: u32| r.scene.groups.iter().find(|x| x.id == GroupId(id)).unwrap();
            let (outer, inner) = (group(0), group(1));
            let padding = GroupMeasurement::new(0).padding;
            assert!(outer.bounds.inset(padding).contains_rect(inner.bounds), "{direction:?}");
            for n in &r.scene.nodes {
                let inside = matches!(n.id.0, 1 | 2);
                assert_eq!(outer.bounds.overlaps(n.bounds), inside, "{direction:?}: {:?}", n.id);
            }
            assert!(inner.bounds.contains_rect(r.scene.nodes[2].bounds));
            // Titles sit inside their boxes, above the nested box.
            let (t0, t1) = (outer.title.unwrap(), inner.title.unwrap());
            assert!(outer.bounds.contains_rect(t0) && inner.bounds.contains_rect(t1));
            assert!(!t0.overlaps(inner.bounds), "{direction:?}");
        }
    });
}

#[test]
fn an_unlinked_group_keeps_its_direction_and_a_linked_one_takes_its_parents() {
    // Group 0 (direction right) holds a chain linked to nothing outside.
    let mut g = graph(&[(80.0, 40.0); 4], &[(0, 1), (2, 3)]);
    let mut group = Group::new(0);
    group.direction = Some(Direction::Right);
    g.add_group(group, GroupMeasurement::new(0));
    for n in &mut g.semantic.nodes[2..] {
        n.parent = Some(GroupId(0));
    }
    let r = solve(&g, Direction::Down);
    let node = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds;
    assert!((node(2).center().y - node(3).center().y).abs() < 1e-6);
    assert!(node(3).x > node(2).right());
    // Linked to the outside, the group ignores its direction as in Mermaid:
    // laid out in its parent's direction nested, open in a lane.
    let mut linked = g.clone();
    let mut m = EdgeMeasurement::new(9);
    m.target_marker = Marker {
        length: 10.0,
        width: 8.0,
        stacks: false,
    };
    linked.add_edge(Edge::new(9, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(2))), m);
    for mode in [Mode::Nested, Mode::Lane] {
        let r = solve_in(mode, &linked, Direction::Down, &LayoutOptions::default());
        let node = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds;
        assert!(node(3).y > node(2).bottom(), "{mode:?}");
    }
}

#[test]
fn isolated_members_wrap_into_rows_under_a_declared_direction() {
    // A -> group 0 itself; nine unlinked members sit in group 0, or in a
    // group 1 nested in it without a direction of its own.
    let build = |direction: Option<Direction>, nested: bool| {
        let mut g = graph(&[(80.0, 40.0); 10], &[]);
        let mut group = Group::new(0);
        group.direction = direction;
        g.add_group(group, GroupMeasurement::new(0));
        let mut parent = GroupId(0);
        if nested {
            let mut inner = Group::new(1);
            inner.parent = Some(GroupId(0));
            g.add_group(inner, GroupMeasurement::new(1));
            parent = GroupId(1);
        }
        for n in &mut g.semantic.nodes[1..] {
            n.parent = Some(parent);
        }
        let mut m = EdgeMeasurement::new(0);
        m.target_marker = Marker {
            length: 10.0,
            width: 8.0,
            stacks: false,
        };
        g.add_edge(Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Group(GroupId(0))), m);
        g
    };
    // Distinct member columns and rows as drawn, at the spacing ELK's rows
    // were compared at (the row width follows the spacing).
    let grid = |g: &MeasuredGraph, direction: Direction, wrap_isolated: bool| {
        let options = LayoutOptions {
            direction,
            wrap_isolated,
            ..spaced()
        };
        let r = layout(LayoutRequest::new(g, &options)).unwrap();
        validate::scene(g, &options, &r.scene).unwrap();
        let distinct = |f: &dyn Fn(Point) -> f64| {
            let mut v: Vec<i64> = r.scene.nodes[1..].iter().map(|n| f(n.bounds.center()).round() as i64).collect();
            v.sort_unstable();
            v.dedup();
            v.len()
        };
        (distinct(&|p| p.x), distinct(&|p| p.y))
    };
    for direction in DIRECTIONS {
        for nested in [false, true] {
            // Mermaid lays a subgraph with its own direction (and what it
            // holds) out on its own, and ELK places the disconnected parts
            // in rows as drawn, whatever the flow: two columns of five here.
            let declared = build(Some(direction), nested);
            let case = format!("{direction:?}, nested {nested}");
            assert_eq!(grid(&declared, Direction::Down, true), (2, 5), "{case}");
            // Without the option, or without a declared direction, the
            // members share one rank.
            let (columns, rows) = grid(&declared, Direction::Down, false);
            let line = if direction.horizontal() { columns } else { rows };
            assert_eq!(line, 1, "{case}");
            let (columns, rows) = grid(&build(None, nested), direction, true);
            let line = if direction.horizontal() { columns } else { rows };
            assert_eq!(line, 1, "{case}");
        }
    }
}

#[test]
fn wrapped_rows_survive_replays_and_mixed_widths() {
    let solve = |g: &MeasuredGraph, direction: Direction, wrap_isolated: bool| {
        let options = LayoutOptions {
            direction,
            wrap_isolated,
            ..Default::default()
        };
        let r = layout(LayoutRequest::new(g, &options)).unwrap();
        validate::scene(g, &options, &r.scene).unwrap();
        r
    };
    // Group 0 (direction down) holds three unlinked groups of four disjoint
    // arrows each: replays that shrink the inner groups keep the outer rows
    // (a debug build fails on a replay that does not fit).
    let edges: Vec<(u32, u32)> = (0..12).map(|k| (2 * k, 2 * k + 1)).collect();
    let mut g = graph(&[(40.0, 40.0); 24], &edges);
    let mut outer = Group::new(0);
    outer.direction = Some(Direction::Down);
    g.add_group(outer, GroupMeasurement::new(0));
    for k in 1..4 {
        let mut inner = Group::new(k);
        inner.parent = Some(GroupId(0));
        g.add_group(inner, GroupMeasurement::new(k));
    }
    for (i, n) in g.semantic.nodes.iter_mut().enumerate() {
        n.parent = Some(GroupId(1 + i as u32 / 8));
    }
    solve(&g, Direction::Down, true);
    // In a horizontal flow a place in a row is a rank as wide as its widest
    // item: rows of mixed widths do not stretch the group.
    let mut g = graph(&[(20.0, 40.0), (400.0, 40.0), (500.0, 40.0), (500.0, 40.0), (500.0, 40.0)], &[]);
    let mut group = Group::new(0);
    group.direction = Some(Direction::Right);
    g.add_group(group, GroupMeasurement::new(0));
    for n in &mut g.semantic.nodes {
        n.parent = Some(GroupId(0));
    }
    let area = |r: &LayoutResult| r.scene.bounds.width * r.scene.bounds.height;
    let (wrapped, single) = (solve(&g, Direction::Right, true), solve(&g, Direction::Right, false));
    assert!(area(&wrapped) <= area(&single) * 1.1);
    // Places of 500, 20 and 20 fit where two places (500 each) do not.
    let widths = [500.0, 20.0, 20.0, 500.0, 20.0, 20.0];
    let mut g = graph(&widths.map(|w| (w, 150.0)), &[]);
    let mut group = Group::new(0);
    group.direction = Some(Direction::Right);
    g.add_group(group, GroupMeasurement::new(0));
    for n in &mut g.semantic.nodes {
        n.parent = Some(GroupId(0));
    }
    let r = solve(&g, Direction::Right, true);
    let mut columns: Vec<i64> = r.scene.nodes.iter().map(|n| n.bounds.x.round() as i64).collect();
    columns.sort_unstable();
    columns.dedup();
    assert_eq!(columns.len(), 3);
}

#[test]
fn open_groups_keep_their_members_close_in_rank() {
    in_modes(|| {
        // A -> B -> C beside an open group G with A -> X and C -> Y: X may wait
        // for Y (one connector gets longer) so that G spans one layer only, as
        // in a group of sinks such as "Backend systems".
        let mut g = graph(&[(80.0, 40.0); 5], &[(0, 1), (1, 2), (0, 3), (2, 4)]);
        g.add_group(Group::new(0), GroupMeasurement::new(0));
        for n in &mut g.semantic.nodes[3..5] {
            n.parent = Some(GroupId(0));
        }
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            let node = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap();
            assert_eq!(node(3).rank, node(4).rank, "{direction:?}");
            assert_eq!(r.metrics.crossings, 0, "{direction:?}");
        }
    });
}

#[test]
fn open_group_boxes_do_not_take_a_tall_neighbours_height() {
    // a -> m (inside the open group G) and a -> t, where t is far taller
    // than m in the same layer: G's box fits m, not the layer.
    let mut g = graph(&[(80.0, 40.0), (80.0, 40.0), (80.0, 300.0)], &[(0, 1), (0, 2)]);
    g.add_group(Group::new(0), GroupMeasurement::new(0));
    g.semantic.nodes[1].parent = Some(GroupId(0));
    let pad = GroupMeasurement::new(0).padding;
    for direction in DIRECTIONS {
        let r = solve_lane(&g, direction);
        let group = r.scene.groups[0].bounds;
        let along = if direction.horizontal() { group.width } else { group.height };
        let member = if direction.horizontal() { 80.0 } else { 40.0 };
        assert!(
            along <= member + pad.top + pad.bottom + pad.left + pad.right + 1e-6,
            "{direction:?}: {group:?}"
        );
    }
}

#[test]
fn nested_open_boxes_pad_only_their_own_content() {
    // P holds the tall node n directly and the open group C around m; a
    // links to both. P's box starts its own padding before n, not its own
    // plus C's (the nesting depth), as C's box starts before m.
    let mut g = graph(&[(80.0, 40.0), (80.0, 120.0), (80.0, 40.0)], &[(0, 1), (0, 2)]);
    g.add_group(Group::new(0), GroupMeasurement::new(0));
    let mut child = Group::new(1);
    child.parent = Some(GroupId(0));
    g.add_group(child, GroupMeasurement::new(1));
    g.semantic.nodes[1].parent = Some(GroupId(0));
    g.semantic.nodes[2].parent = Some(GroupId(1));
    let r = solve_lane(&g, Direction::Down);
    let group = |id: u32| r.scene.groups.iter().find(|x| x.id == GroupId(id)).unwrap().bounds;
    let node = |id: u32| r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds;
    let (p, c, n, m) = (group(0), group(1), node(1), node(2));
    assert!(n.y - p.y <= m.y - c.y + 1e-6, "{p:?} {n:?} / {c:?} {m:?}");
}

#[test]
fn unlinked_members_gather_on_one_side() {
    in_modes(|| {
        // knsv2-24: X1 -> X2 between two open groups, each with an unlinked Q,
        // declared after X1 in the first group and before X2 in the second. Both
        // Qs land on the same side of their X, so neither box grows for the other.
        let mut g = graph(&[(80.0, 40.0); 4], &[(0, 3)]);
        for id in 0..2 {
            g.add_group(Group::new(id), GroupMeasurement::new(id));
        }
        for (node, group) in [(0, 0), (1, 0), (2, 1), (3, 1)] {
            g.semantic.nodes[node].parent = Some(GroupId(group));
        }
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            let at = |id: u32| {
                let b = r.scene.nodes.iter().find(|n| n.id == NodeId(id)).unwrap().bounds;
                if direction.horizontal() { b.y } else { b.x }
            };
            assert_eq!(at(1) > at(0), at(2) > at(3), "{direction:?}");
        }
    });
}

#[test]
fn an_edge_to_an_open_group_stays_out_of_its_box() {
    in_modes(|| {
        // Fuzz seed 132: 101 ⊃ 103 ⊃ node 1, `1 -> 0` leaves both (103 is
        // open), and the labeled `101 -> 103` ends on the open box 103 itself.
        // Its route ran through that box before docking on its border: an
        // open box blocked only edges with neither end inside, and an edge to
        // the group itself has none.
        let mut g = graph(&[(60.0, 30.0); 2], &[(1, 0)]);
        for (id, parent) in [(101, None), (103, Some(GroupId(101)))] {
            let mut group = Group::new(id);
            group.parent = parent;
            g.add_group(group, GroupMeasurement::new(id));
        }
        g.semantic.nodes[1].parent = Some(GroupId(103));
        let mut m = EdgeMeasurement::new(9);
        m.label = Some(Size::new(64.2818, 33.968555));
        g.add_edge(Edge::new(9, Endpoint::Group(GroupId(101)), Endpoint::Group(GroupId(103))), m);
        for direction in DIRECTIONS {
            let options = LayoutOptions {
                direction,
                ..Default::default()
            };
            lays_out(&g, &options);
        }
    });
}

#[test]
fn routes_inside_a_closed_group_never_meet_its_border() {
    // Fuzz seed 167, shrunk: groups 100 and 101 are closed (edges link
    // each to its own member 0). A route in 100's
    // scope once ran down to 100's bottom border and along it (fuzz seeds
    // 557 and 943 likewise), which the validator counts as crossing the
    // box without a portal.
    let g: MeasuredGraph = serde_json::from_str(SEED_167).unwrap();
    let options = LayoutOptions {
        direction: Direction::Up,
        ..Default::default()
    };
    let result = layout(LayoutRequest::new(&g, &options)).unwrap();
    validate::scene(&g, &options, &result.scene).unwrap();
}

const SEED_167: &str = r#"{"semantic":{"nodes":[{"id":0,"parent":101,"label":"","source":null},{"id":1,"parent":null,"label":"","source":null},{"id":2,"parent":101,"label":"","source":null}],"groups":[{"id":100,"parent":null,"label":"","direction":null,"source":null},{"id":101,"parent":100,"label":"","direction":null,"source":null}],"edges":[{"id":0,"source":{"Node":0},"target":{"Node":1},"min_span":1,"weight":1,"visible":true,"label":null,"source_span":null},{"id":3,"source":{"Node":2},"target":{"Node":0},"min_span":1,"weight":1,"visible":true,"label":null,"source_span":null},{"id":4,"source":{"Node":2},"target":{"Node":1},"min_span":1,"weight":1,"visible":true,"label":null,"source_span":null},{"id":6,"source":{"Group":100},"target":{"Node":0},"min_span":1,"weight":1,"visible":true,"label":null,"source_span":null},{"id":10,"source":{"Node":2},"target":{"Node":1},"min_span":1,"weight":1,"visible":true,"label":null,"source_span":null},{"id":11,"source":{"Node":1},"target":{"Node":2},"min_span":1,"weight":1,"visible":true,"label":null,"source_span":null},{"id":13,"source":{"Group":101},"target":{"Node":0},"min_span":1,"weight":1,"visible":true,"label":null,"source_span":null}],"rank_constraints":[],"order_constraints":[]},"nodes":[{"id":0,"size":{"width":60.0,"height":30.0},"shape":"Rectangle","margins":{"top":0.0,"right":0.0,"bottom":0.0,"left":0.0}},{"id":1,"size":{"width":60.0,"height":30.0},"shape":"Rectangle","margins":{"top":0.0,"right":0.0,"bottom":0.0,"left":0.0}},{"id":2,"size":{"width":60.0,"height":30.0},"shape":"Rectangle","margins":{"top":0.0,"right":0.0,"bottom":0.0,"left":0.0}}],"groups":[{"id":100,"title":null,"padding":{"top":20.0,"right":20.0,"bottom":20.0,"left":20.0}},{"id":101,"title":null,"padding":{"top":20.0,"right":20.0,"bottom":20.0,"left":20.0}}],"edges":[{"id":0,"label":null,"source_marker":{"length":0.0,"width":0.0},"target_marker":{"length":0.0,"width":0.0}},{"id":3,"label":null,"source_marker":{"length":0.0,"width":0.0},"target_marker":{"length":0.0,"width":0.0}},{"id":4,"label":null,"source_marker":{"length":8.262855,"width":3.3949920000000002},"target_marker":{"length":9.588735,"width":0.17404799999999998}},{"id":6,"label":null,"source_marker":{"length":0.0,"width":0.0},"target_marker":{"length":0.0,"width":0.0}},{"id":10,"label":null,"source_marker":{"length":0.0,"width":0.0},"target_marker":{"length":7.409445,"width":2.3787599999999998}},{"id":11,"label":null,"source_marker":{"length":0.0,"width":0.0},"target_marker":{"length":0.0,"width":0.0}},{"id":13,"label":null,"source_marker":{"length":0.0,"width":0.0},"target_marker":{"length":0.0,"width":0.0}}]}"#;

#[test]
fn spilled_stubs_stay_inside_their_open_group() {
    in_modes(|| {
        // Three arrivals with different arrowheads on a thin diamond spill to its
        // sides; in an open group (an outside node links into it) whose box
        // hugs the narrow members, the stubs would reach past the box and the
        // internal connectors have no way back in. Placement's borders must hold
        // the whole stub too: a padding below two clearances, titled (the box
        // then keeps its borders) or not.
        for (padding, title) in [(20.0, false), (8.0, false), (8.0, true), (0.0, true)] {
            let mut g = MeasuredGraph::default();
            let mut gm = GroupMeasurement::new(100);
            gm.padding = Insets::uniform(padding);
            if title {
                gm.title = Some(Size::new(20.0, 12.0));
            }
            g.add_group(Group::new(100), gm);
            let mut a = Node::new(0);
            a.parent = Some(GroupId(100));
            g.add_node(a, NodeMeasurement::new(0, 6.0, 30.0));
            let mut b = Node::new(1);
            b.parent = Some(GroupId(100));
            let mut m = NodeMeasurement::new(1, 6.8, 74.4);
            m.shape = Shape::Diamond;
            g.add_node(b, m);
            g.add_node(Node::new(2), NodeMeasurement::new(2, 60.0, 30.0));
            for (i, width) in [0.8, 0.0, 9.8].into_iter().enumerate() {
                let mut e = EdgeMeasurement::new(i as u32);
                e.target_marker = Marker {
                    length: 8.0,
                    width,
                    stacks: false,
                };
                g.add_edge(Edge::new(i as u32, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), e);
            }
            g.add_edge(
                Edge::new(9, Endpoint::Node(NodeId(2)), Endpoint::Node(NodeId(0))),
                EdgeMeasurement::new(9),
            );
            let result = solve(&g, Direction::Down);
            let group = result.scene.groups[0].bounds;
            for e in &result.scene.edges {
                if e.id != EdgeId(9) {
                    assert!(
                        e.points.iter().all(|&p| group.contains(p)),
                        "padding {padding}, title {title}: {:?}",
                        e.points
                    );
                }
            }
        }
    });
}

/// A -> B -> C with B, C and an isolated I in a titled group, I ordered
/// before B: the box widens against the entry at B, not against I, so a
/// floated title clears the entry and the route stays straight: nested, and
/// open in a lane.
#[test]
fn a_box_widens_beside_its_entry_for_a_floated_title() {
    in_modes(|| {
        for direction in [Direction::Down, Direction::Up] {
            let mut g = graph(&[(40.0, 40.0), (10.0, 40.0), (400.0, 40.0), (10.0, 40.0)], &[(0, 1), (1, 2)]);
            let mut m = GroupMeasurement::new(0);
            m.title = Some(Size::new(200.0, 20.0));
            g.add_group(Group::new(0), m);
            for n in &mut g.semantic.nodes[1..] {
                n.parent = Some(GroupId(0));
            }
            let (i, b) = (Endpoint::Node(NodeId(3)), Endpoint::Node(NodeId(1)));
            g.semantic.order_constraints.push(OrderConstraint {
                before: i,
                after: b,
                provenance: None,
            });
            if direction == Direction::Up {
                g.semantic.same_rank_constraints.push(SameRankConstraint {
                    first: i,
                    second: b,
                    provenance: None,
                });
            }
            let r = solve(&g, direction);
            assert_eq!(r.metrics.bends, 0, "{direction:?}");
        }
    });
}

/// Both layerings predict two crossings at the settled group ports. The
/// sweeps predict one with a label rank and two without. The label-ranked
/// layering leaves both labeled links free of crossings in the drawing.
#[test]
fn the_sweep_breaks_a_tie_at_settled_group_ports() {
    let mut g = graph(&[(80.0, 40.0); 10], &[]);
    for id in 0..3 {
        let mut group = Group::new(id);
        group.parent = (id == 2).then_some(GroupId(1));
        g.add_group(group, GroupMeasurement::new(id));
    }
    for (nodes, group) in [(0..2, 2), (2..4, 1), (4..6, 0)] {
        for node in &mut g.semantic.nodes[nodes] {
            node.parent = Some(GroupId(group));
        }
    }
    let node = |id| Endpoint::Node(NodeId(id));
    let pairs = [
        (3, node(8)),
        (8, node(4)),
        (5, node(0)),
        (9, node(0)),
        (6, node(1)),
        (6, node(0)),
        (7, node(9)),
        (2, node(7)),
        (2, node(4)),
        (2, Endpoint::Group(GroupId(2))),
        (0, node(4)),
    ];
    for (id, (source, target)) in pairs.into_iter().enumerate() {
        let id = id as u32;
        let mut m = EdgeMeasurement::new(id);
        m.label = match id {
            0 => Some(Size::new(100.0, 20.0)),
            9 => Some(Size::new(40.0, 20.0)),
            _ => None,
        };
        g.add_edge(Edge::new(id, node(source), target), m);
    }
    assert_eq!(solve(&g, Direction::Down).metrics.crossings, 0);
}

#[test]
fn a_group_side_holds_its_outer_ports_markers() {
    // Fuzz seed 13934, shrunk: an empty group with a loop on its top, whose
    // target marker stacks, and two edges to a node beside it, one labelled.
    // The top reserved only the gap between its two ports (`port_room`);
    // docking puts them 15 % in from the corners, and the marker reached
    // past the corner into the label beside the group (`marker-label`).
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/groups");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/fuzz-13934.{ext}.json")).unwrap();
    let g: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    for refinement in [true, false] {
        let o = LayoutOptions {
            refinement,
            ..options.clone()
        };
        let request = LayoutRequest {
            budget: WorkBudget {
                candidates: 1,
                refinement_rounds: 0,
                retry_relaxed: false,
                ..Default::default()
            },
            ..LayoutRequest::new(&g, &o)
        };
        let r = layout(request).unwrap_or_else(|e| panic!("refinement {refinement}: {e:?}"));
        validate::scene(&g, &o, &r.scene).unwrap_or_else(|e| panic!("refinement {refinement}: {e:?}"));
    }
}

//! Channels, tracks, lanes and ports of connectors.
use super::*;

#[test]
fn fan_out_and_fan_in_do_not_cross_at_their_shared_node() {
    // Declaration order deliberately disagrees with the placed order.
    for edges in [[(0, 2), (0, 1)], [(1, 2), (0, 2)]] {
        let g = graph(&[(80.0, 40.0); 3], &edges);
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            assert_eq!(r.metrics.crossings, 0, "{direction:?} {edges:?}");
        }
    }
    let star: Vec<_> = (1..6).map(|i| (0, i)).collect();
    let g = graph(&[(80.0, 40.0); 6], &star);
    for direction in DIRECTIONS {
        assert_eq!(solve(&g, direction).metrics.crossings, 0, "{direction:?}");
    }
}

#[test]
fn wide_fan_in_uses_crossing_free_channel_tracks() {
    let mut sizes = vec![(80.0, 40.0); 12];
    sizes.push((300.0, 40.0));
    let edges: Vec<_> = (0..12).map(|i| (i, 12)).collect();
    let g = graph(&sizes, &edges);
    for direction in [Direction::Down, Direction::Up] {
        let r = solve(&g, direction);
        let source = r.scene.nodes[0].bounds;
        let target = r.scene.nodes[12].bounds;
        let gap = if direction == Direction::Down {
            target.y - source.bottom()
        } else {
            source.y - target.bottom()
        };
        // Six tracks fit between the stubs with seven clearances of free band.
        let clearance = LayoutOptions::default().edge_clearance;
        let stubs = 4.0 * clearance + g.edges[0].target_marker.length;
        assert!(gap <= stubs + 7.0 * clearance + 1e-6, "{direction:?}: {gap}");
        assert_eq!(r.metrics.routing.channel, edges.len());
        assert_eq!(r.metrics.crossings, 0, "{direction:?}");
        // One vertical drop, one track and one vertical entry at most.
        assert!(r.metrics.bends <= 24, "{direction:?}: {}", r.metrics.bends);
    }
}

fn star(count: u32, target: (f64, f64)) -> MeasuredGraph {
    let mut sizes = vec![(80.0, 40.0); count as usize];
    sizes.push(target);
    let edges: Vec<_> = (0..count).map(|i| (i, count)).collect();
    graph(&sizes, &edges)
}

#[test]
fn crowded_fan_in_merges_compatible_arrivals_instead_of_failing() {
    for count in [6, 8, 12, 20] {
        let g = star(count, (80.0, 40.0));
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            assert_eq!(r.metrics.crossings, 0, "{count} {direction:?}");
            assert_eq!(r.metrics.refinement_rounds, 0, "{count} {direction:?}");
        }
    }
}

#[test]
fn shared_track_is_only_valid_as_a_common_terminal_trunk() {
    // A point-like junction (at most a clearance across) keeps its size,
    // so its thirty arrivals share ports instead of growing it apart
    // (`grow`): the crowded side merges them into common terminal trunks.
    let g = star(30, (8.0, 8.0));
    let options = LayoutOptions::default();
    let r = layout(LayoutRequest::new(&g, &options)).unwrap();
    let junction = r.scene.nodes.iter().find(|n| n.id == NodeId(30)).unwrap();
    assert_eq!((junction.outline.width, junction.outline.height), (8.0, 8.0));
    let ends: Vec<_> = r.scene.edges.iter().map(|e| *e.points.last().unwrap()).collect();
    let merged = (0..ends.len())
        .find(|&i| ends.iter().filter(|q| q.distance(ends[i]) < 1e-6).count() > 1)
        .expect("the crowded side merges arrivals");
    // Retarget one merged edge: its trunk is no longer a common terminal suffix.
    let mut other = g.clone();
    other.add_node(Node::new(99), NodeMeasurement::new(99, 40.0, 40.0));
    let id = r.scene.edges[merged].id;
    other.semantic.edges.iter_mut().find(|e| e.id == id).unwrap().target = Endpoint::Node(NodeId(99));
    let mut scene = r.scene.clone();
    scene.nodes.push(NodePlacement {
        id: NodeId(99),
        bounds: Rect::new(-500.0, -500.0, 40.0, 40.0),
        outline: Rect::new(-500.0, -500.0, 40.0, 40.0),
        rank: 0,
        order: 0,
    });
    scene.bounds = scene.bounds.union(Rect::new(-500.0, -500.0, 40.0, 40.0));
    let Err(LayoutError::InvalidGeometry(issues)) = validate::scene(&other, &options, &scene) else {
        panic!("a non-terminal shared track must be rejected");
    };
    assert!(issues.iter().any(|d| d.code == "shared-track"));
}

#[test]
fn routes_never_double_back_and_the_validator_rejects_spikes() {
    in_modes(|| {
        for g in [
            star(12, (80.0, 40.0)),
            group_entry(Some(Size::new(60.0, 20.0))),
            graph(&[(80.0, 40.0); 4], &[(0, 1), (1, 2), (2, 3), (3, 1), (0, 3), (2, 2)]),
        ] {
            for direction in DIRECTIONS {
                let r = solve(&g, direction);
                for e in &r.scene.edges {
                    for w in e.points.windows(3) {
                        let d1 = (w[1].x - w[0].x, w[1].y - w[0].y);
                        let d2 = (w[2].x - w[1].x, w[2].y - w[1].y);
                        assert!(d1.0 * d2.0 + d1.1 * d2.1 >= 0.0, "{direction:?} {:?}", e.id);
                    }
                }
            }
        }
        let g = graph(&[(80.0, 40.0); 2], &[(0, 1)]);
        let options = in_mode(&LayoutOptions::default());
        let mut scene = layout(LayoutRequest::new(&g, &options)).unwrap().scene;
        let route = &mut scene.edges[0];
        let (a, b) = (route.points[0], *route.points.last().unwrap());
        let mid = (a.y + b.y) / 2.0;
        route.points = vec![a, Point::new(a.x, mid), Point::new(a.x, mid - 5.0), Point::new(a.x, b.y)];
        let Err(LayoutError::InvalidGeometry(issues)) = validate::scene(&g, &options, &scene) else {
            panic!("a doubled-back route must be rejected");
        };
        assert!(issues.iter().any(|d| d.code == "route-reversal"));
    });
}

#[test]
fn nested_long_edges_beside_a_chain_do_not_cross() {
    let count = 128u32;
    let mut edges: Vec<_> = (0..count - 1).map(|i| (i, i + 1)).collect();
    edges.extend((0..count / 2).step_by(8).map(|i| (i, count - i - 1)));
    let g = graph(&vec![(80.0, 36.0); count as usize], &edges);
    let r = solve(&g, Direction::Down);
    assert_eq!(r.metrics.crossings, 0);
}

#[test]
fn feedback_connectors_across_an_open_border_take_channel_tracks() {
    // (edges, members of open group 0): every edge links adjacent ranks, and
    // the feedback edge crosses the group's border against the flow.
    type Case = (&'static [(u32, u32)], &'static [usize]);
    let cases: [Case; 4] = [
        (&[(0, 1), (1, 0)], &[1]),
        (&[(0, 1), (1, 2), (2, 1)], &[2]),
        (&[(0, 1), (1, 2), (1, 0)], &[0]),
        (&[(2, 0), (0, 1), (1, 0)], &[1]),
    ];
    for (edges, members) in cases {
        let mut g = graph(&[(80.0, 40.0); 3], edges);
        g.add_group(Group::new(0), GroupMeasurement::new(0));
        for &m in members {
            g.semantic.nodes[m].parent = Some(GroupId(0));
        }
        for direction in DIRECTIONS {
            // At the default spacing a gap may be narrower than a track
            // needs: the connector then runs direct.
            let routing = solve_from(&g, direction, false, &spaced()).metrics.routing;
            assert_eq!(routing.channel_rejected, 0, "{direction:?} {edges:?}");
            assert_eq!(routing.channel, edges.len(), "{direction:?} {edges:?}");
        }
    }
}

#[test]
fn a_gap_with_one_track_holds_it_between_the_stubs() {
    // A diamond needs one track per gap; the stubs (two clearances plus the
    // arrowhead) left less than the planner's spacing inside `rank_spacing`, so
    // both bending connectors of every gap fell back to the general router.
    // Fractional sizes leave the band a rounding step below the spacing.
    for height in [45.0, 45.2] {
        let g = graph(&[(152.0, height); 4], &[(0, 1), (0, 2), (1, 3), (2, 3)]);
        for direction in DIRECTIONS {
            let routing = solve(&g, direction).metrics.routing;
            assert_eq!(routing.channel, 4, "{height} {direction:?}");
        }
    }
}

#[test]
fn long_connectors_follow_their_lane_across_the_layers_between() {
    // A -> B -> C -> D with A -> D beside the chain, and the same with the
    // long edge reversed (D -> A, a feedback edge).
    for edges in [[(0, 1), (1, 2), (2, 3), (0, 3)], [(0, 1), (1, 2), (2, 3), (3, 0)]] {
        let g = graph(&[(80.0, 40.0); 4], &edges);
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            assert_eq!(r.metrics.crossings, 0, "{direction:?} {edges:?}");
            // The forward one takes its lane; the reversed one may run
            // straight by a direct route, which is never worse.
            if edges[3] == (0, 3) {
                assert_eq!(r.metrics.routing.lane, 1, "{direction:?} {edges:?}");
            }
            assert_eq!(r.metrics.routing.lane_rejected, 0, "{direction:?} {edges:?}");
            // At most one jog onto the lane and one off it.
            let long = r.scene.edges.iter().find(|e| e.id == EdgeId(3)).unwrap();
            assert!(long.points.len() <= 6, "{direction:?} {edges:?}: {:?}", long.points);
        }
    }
}

#[test]
fn nested_long_connectors_keep_their_order() {
    // A -> B -> C -> D -> E with A -> E around B -> D: the inner lane may
    // move onto a port line only where the outer one does not run between.
    let edges = [(0, 1), (1, 2), (2, 3), (3, 4), (0, 4), (1, 3)];
    let g = graph(&[(80.0, 40.0); 5], &edges);
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        assert_eq!(r.metrics.crossings, 0, "{direction:?}");
        assert_eq!(r.metrics.bends, 0, "{direction:?}");
    }
}

#[test]
fn straight_connectors_do_not_reserve_tracks() {
    // Three parallel connectors run straight across their gap: the layout
    // takes the bending track floor (`TrackFloor::Bending`), which reserves
    // no track for them; the default floor reserves half a track each
    // (2c + 2 * 2c + arrowhead = 58), never a track per connector (74).
    let mut g = graph(&[(80.0, 40.0); 6], &[(0, 3), (1, 4), (2, 5)]);
    // Order constraints join the three chains into one layout without
    // adding a connector across the gap.
    for (before, after) in [(0, 1), (1, 2)] {
        g.semantic.order_constraints.push(OrderConstraint {
            before: Endpoint::Node(NodeId(before)),
            after: Endpoint::Node(NodeId(after)),
            provenance: None,
        });
    }
    let c = LayoutOptions::default().edge_clearance;
    for direction in DIRECTIONS {
        let r = solve_spaced(&g, direction);
        assert_eq!(r.metrics.bends, 0, "{direction:?}");
        let (a, b) = (r.scene.nodes[0].bounds, r.scene.nodes[3].bounds);
        let gap = match direction {
            Direction::Down => b.y - a.bottom(),
            Direction::Up => a.y - b.bottom(),
            Direction::Right => b.x - a.right(),
            Direction::Left => a.x - b.right(),
        };
        // No track: the rank spacing, more than 2c + arrowhead.
        let o = spaced();
        assert!(c * 2.0 + 10.0 < o.rank_spacing);
        assert!((gap - o.rank_spacing).abs() < 1e-6, "{direction:?}: {gap}");
    }
}

#[test]
fn labeled_connectors_take_lanes_through_their_carriers() {
    // A retry loop: A -> B, B -valid-> C, B -invalid-> D, D -> B, C -> E.
    // The feedback edge and the entry pieces onto both labels share the gap
    // before the label layer; all of them are planned there.
    let mut g = graph(&[(80.0, 40.0); 5], &[(0, 1), (1, 2), (1, 3), (3, 1), (2, 4)]);
    g.edges[1].label = Some(Size::new(50.0, 20.0));
    g.edges[2].label = Some(Size::new(60.0, 20.0));
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        assert_eq!(r.metrics.crossings, 0, "{direction:?}");
        // B -invalid-> D runs straight (aligned ports) and its label then
        // sits in the feedback connector's way, in every direction: two
        // more bends than with unaligned ports.
        assert!(r.metrics.bends <= 6, "{direction:?}: {}", r.metrics.bends);
        assert_eq!(r.metrics.routing.label_lane, 2, "{direction:?}");
        assert_eq!(r.metrics.routing.label_lane_rejected, 0, "{direction:?}");
    }
}

#[test]
fn straight_connectors_into_a_group_do_not_reserve_tracks() {
    in_modes(|| {
        // As above, with the lower nodes in a group the three connectors enter:
        // the gap beside the group's box needs no more tracks than any other
        // (none), plus room for the box.
        let mut g = graph(&[(80.0, 40.0); 6], &[(0, 3), (1, 4), (2, 5)]);
        for (before, after) in [(0, 1), (1, 2)] {
            g.semantic.order_constraints.push(OrderConstraint {
                before: Endpoint::Node(NodeId(before)),
                after: Endpoint::Node(NodeId(after)),
                provenance: None,
            });
        }
        g.add_group(Group::new(0), GroupMeasurement::new(0));
        for n in &mut g.semantic.nodes[3..6] {
            n.parent = Some(GroupId(0));
        }
        let c = LayoutOptions::default().edge_clearance;
        for direction in DIRECTIONS {
            let r = solve_spaced(&g, direction);
            assert_eq!(r.metrics.crossings, 0, "{direction:?}");
            // Nested and sideways, one connector takes a step (2 bends) since
            // the compaction and balance no longer line it up; elsewhere all
            // run straight.
            let nested = MODE.with(std::cell::Cell::get) != Some(false);
            let sideways = matches!(direction, Direction::Right | Direction::Left);
            assert_eq!(r.metrics.bends, if nested && sideways { 2 } else { 0 }, "{direction:?}");
            let (a, b) = (r.scene.nodes[0].bounds, r.scene.groups[0].bounds);
            let gap = match direction {
                Direction::Down => b.y - a.bottom(),
                Direction::Up => a.y - b.bottom(),
                Direction::Right => b.x - a.right(),
                Direction::Left => a.x - b.right(),
            };
            // The rank spacing, more than 2c + 2c (the box) + arrowhead; the
            // default floor's half a track each would add 2 * 2c.
            let o = spaced();
            assert!(c * 2.0 + c * 2.0 + 10.0 < o.rank_spacing);
            assert!((gap - o.rank_spacing).abs() < 1e-6, "{direction:?}: {gap}");
        }
    });
}

#[test]
fn connectors_to_an_open_group_box_take_channel_tracks() {
    // A -> X opens the group (X, Y); A -> group and group -> B dock on its
    // box and are planned in their channels like any other connector.
    let mut g = graph(&[(80.0, 40.0); 4], &[(1, 2), (0, 1)]);
    g.add_group(Group::new(0), GroupMeasurement::new(0));
    for n in &mut g.semantic.nodes[1..3] {
        n.parent = Some(GroupId(0));
    }
    let group = Endpoint::Group(GroupId(0));
    for (id, source, target) in [(2, Endpoint::Node(NodeId(0)), group), (3, group, Endpoint::Node(NodeId(3)))] {
        let mut m = EdgeMeasurement::new(id);
        m.target_marker = Marker {
            length: 10.0,
            width: 8.0,
            stacks: false,
        };
        g.add_edge(Edge::new(id, source, target), m);
    }
    for direction in DIRECTIONS {
        let r = solve_shared(&g, direction);
        assert_eq!(r.metrics.routing.open_box, 2, "{direction:?}");
        // Two connectors between items, plus at least one on the box, are
        // planned (a channel, or a clear straight/L-shaped route), not searched.
        let routing = &r.metrics.routing;
        assert!(routing.channel + routing.direct >= 3, "{direction:?} {routing:?}");
        assert_eq!(routing.search, 0, "{direction:?} {routing:?}");
        assert_eq!(r.metrics.crossings, 0, "{direction:?}");
        assert!(r.metrics.bends <= 2, "{direction:?}");
    }
}

#[test]
fn crowded_sides_keep_a_port_per_end() {
    // Twelve arrivals on one 80-wide side: each keeps its own port (as ELK
    // draws them), packed so no line enters a neighbouring arrowhead; the
    // validator accepts the reduced margin of crowded markers, measured
    // along the side also on sloped outlines.
    for shape in [Shape::Rectangle, Shape::Diamond, Shape::Ellipse] {
        let mut g = star(12, (80.0, 80.0));
        g.nodes[12].shape = shape.clone();
        for direction in DIRECTIONS {
            let r = solve(&g, direction);
            let mut ends: Vec<Point> = r.scene.edges.iter().map(|e| *e.points.last().unwrap()).collect();
            ends.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
            ends.dedup_by(|a, b| a.distance(*b) < 1e-6);
            assert_eq!(ends.len(), 12, "{shape:?} {direction:?}");
            assert_eq!(r.metrics.crossings, 0, "{shape:?} {direction:?}");
        }
    }
}

#[test]
fn parallel_connectors_between_unequal_sides_run_straight() {
    // Four connectors from a short node to a tall one: each side spreads its
    // ports for its own length, so without alignment every connector jogs.
    // The taller side takes the shorter side's coordinates.
    let mut g = graph(&[(80.0, 40.0), (80.0, 160.0)], &[(0, 1); 4]);
    g.semantic.edges.truncate(4);
    for direction in DIRECTIONS {
        let r = solve(&g, direction);
        assert_eq!(r.metrics.bends, 0, "{direction:?}");
        assert_eq!(r.metrics.crossings, 0, "{direction:?}");
    }
}

#[test]
fn many_parallel_connectors_lay_out_across_ranks() {
    // The crowded sides merge the ends into a few ports; a bundle's crossing
    // costs once per point, so no connector detours past the far port's stub
    // and seals its approach (`no-visibility-path` from 33 in LR).
    for count in [33, 100] {
        let g = graph(&[(80.0, 40.0); 2], &vec![(0, 1); count]);
        for direction in [Direction::Right, Direction::Left] {
            solve(&g, direction);
        }
    }
}

/// A chain of five nodes and a connector across its three interior ranks.
fn chain_with_skip() -> MeasuredGraph {
    graph(&[(80.0, 40.0); 5], &[(0, 1), (1, 2), (2, 3), (3, 4), (0, 4)])
}

#[test]
fn long_connectors_get_a_transit_per_layer() {
    // The dense links give the skip connector a transit at each of its three
    // interior ranks: five nodes and three transits.
    let g = chain_with_skip();
    let options = LayoutOptions::default();
    let r = layout(LayoutRequest::new(&g, &options)).unwrap();
    validate::scene(&g, &options, &r.scene).unwrap();
    assert_eq!(r.metrics.working_nodes, 5 + 3);
}

#[test]
fn labeled_chains_follow_their_order_through_the_carrier() {
    // A labeled connector whose corridor
    // changes column is a chain through its label's carrier, not searched
    // freely, ignoring its order. Seeded multigraphs, every fourth edge
    // labeled, all directions: valid, deterministic scenes, and every labeled
    // route runs through its label. One candidate, so no other ordering
    // option (label ranks among them) replaces a chained layout. These
    // multigraphs' labeled corridors keep their columns (no chain); the
    // chains are exercised by `labeled_chains_run_through_their_labels` in
    // `tests/fuzz.rs`, on generated graphs whose corridors change column.
    for seed in (12..24).chain([34]) {
        let mut g = random_multigraph(seed, 10, false);
        for (i, e) in g.edges.iter_mut().enumerate() {
            if i % 4 == 1 {
                e.label = Some(Size::new(40.0, 16.0));
            }
        }
        for direction in DIRECTIONS {
            let options = LayoutOptions {
                direction,
                ..Default::default()
            };
            let request = || {
                let mut request = LayoutRequest::new(&g, &options);
                request.budget.candidates = 1;
                request
            };
            let r = layout(request()).unwrap_or_else(|e| panic!("seed {seed} {direction:?}: {e}"));
            validate::scene(&g, &options, &r.scene).unwrap();
            let again = layout(request()).unwrap();
            assert_eq!(r.scene, again.scene, "seed {seed} {direction:?}");
            for label in &r.scene.labels {
                let route = r.scene.edges.iter().find(|e| e.id == label.edge).unwrap();
                let through = route.points.windows(2).any(|p| label.bounds.intersects_segment(p[0], p[1]));
                assert!(through, "seed {seed} {direction:?} edge {:?}", label.edge);
            }
        }
    }
    // The whole attempt (label-ranked orders among its options) keeps every
    // labeled route through its label too.
    for seed in (12..24).chain([34]) {
        let mut g = random_multigraph(seed, 10, false);
        for (i, e) in g.edges.iter_mut().enumerate() {
            if i % 4 == 1 {
                e.label = Some(Size::new(40.0, 16.0));
            }
        }
        for direction in DIRECTIONS {
            let options = LayoutOptions {
                direction,
                ..Default::default()
            };
            let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("seed {seed} {direction:?}: {e}"));
            validate::scene(&g, &options, &r.scene).unwrap();
            let again = layout(LayoutRequest::new(&g, &options)).unwrap();
            assert_eq!(r.scene, again.scene, "seed {seed} {direction:?}");
            for label in &r.scene.labels {
                let route = r.scene.edges.iter().find(|e| e.id == label.edge).unwrap();
                let through = (route.points.windows(2)).any(|p| label.bounds.intersects_segment(p[0], p[1]));
                assert!(through, "seed {seed} {direction:?} edge {:?}", label.edge);
            }
        }
    }
}

/// The bends of a route (collinear points do not count).
fn route_bends(points: &[Point]) -> usize {
    points
        .windows(3)
        .filter(|w| {
            let (a, b, c) = (w[0], w[1], w[2]);
            ((b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)).abs() > 1e-6
        })
        .count()
}

fn arrow(id: u32) -> EdgeMeasurement {
    let mut m = EdgeMeasurement::new(id);
    m.target_marker = Marker {
        length: 14.5,
        width: 14.0,
        stacks: false,
    };
    m
}

#[test]
fn parallel_connectors_between_offset_diamonds_run_straight() {
    // Case knsv2-25: three connectors between two diamonds, one
    // labeled, which places the diamonds a little apart across the flow.
    // Their ports sit at the ends of the sides' central parts, so copying
    // the other side's ports leaves that part: a moved port keeps its
    // arrowhead and a clearance inside the side instead, and every
    // connector runs straight.
    let mut g = MeasuredGraph::default();
    g.add_node(Node::new(0), NodeMeasurement::new(0, 152.0, 45.0));
    for id in [1, 2] {
        let mut m = NodeMeasurement::new(id, 171.0, 171.0);
        m.shape = Shape::Diamond;
        g.add_node(Node::new(id), m);
    }
    for id in 0..3 {
        let mut m = arrow(id);
        if id == 0 {
            m.label = Some(Size::new(68.455078125, 21.0));
        }
        g.add_edge(Edge::new(id, Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(2))), m);
    }
    // Mermaid's spacing, as the flowchart adapter passes it.
    let options = LayoutOptions {
        direction: Direction::Right,
        node_spacing: 50.0,
        rank_spacing: 50.0,
        ..Default::default()
    };
    let r = lays_out(&g, &options);
    for e in &r.scene.edges {
        assert_eq!(route_bends(&e.points), 0, "{:?}: {:?}", e.id, e.points);
    }
}

#[test]
fn a_connector_into_a_closed_group_meets_its_portal_straight() {
    // Case 5064: Out -> In with In in Sub, and Sub -> In. Sub is
    // closed (an edge ends on it): Out's connector meets Sub's portal,
    // placed above In's arrival port, and Out's departure takes the
    // portal's position.
    let mut g = MeasuredGraph::default();
    for id in [1, 2] {
        g.add_node(Node::new(id), NodeMeasurement::new(id, 152.0, 45.0));
    }
    g.semantic.nodes[1].parent = Some(GroupId(0));
    let mut m = GroupMeasurement::new(0);
    m.title = Some(Size::new(25.0, 21.0));
    g.add_group(Group::new(0), m);
    let group = Endpoint::Group(GroupId(0));
    let ends = [(Endpoint::Node(NodeId(1)), Endpoint::Node(NodeId(2))), (group, Endpoint::Node(NodeId(2)))];
    for (id, (source, target)) in (0..).zip(ends) {
        g.add_edge(Edge::new(id, source, target), arrow(id));
    }
    let r = solve(&g, Direction::Down);
    let out = r.scene.edges.iter().find(|e| e.id == EdgeId(0)).unwrap();
    assert_eq!(route_bends(&out.points), 0, "{:?}", out.points);
}

#[test]
fn an_edge_to_an_open_group_faces_its_source() {
    // Case subgraph-titles-wider-than-children: Org links to three
    // groups, each open (a member links to the next group's member).
    // Placement puts each group's endpoint beside the group's members; the
    // endpoint moves along the border to face Org's departure, so two edges
    // from Org run straight (the third detours around the group between,
    // without the compaction and balance that lined it up before).
    let mut g = MeasuredGraph::default();
    for (id, parent) in [(3, None), (4, Some(2)), (5, Some(1)), (6, Some(0)), (7, Some(0))] {
        let mut node = Node::new(id);
        node.parent = parent.map(GroupId);
        g.add_node(node, NodeMeasurement::new(id, 152.0, 45.0));
    }
    for id in 0..3 {
        let mut m = GroupMeasurement::new(id);
        m.title = Some(Size::new(220.0, 21.0));
        g.add_group(Group::new(id), m);
    }
    let node = |id| Endpoint::Node(NodeId(id));
    let group = |id| Endpoint::Group(GroupId(id));
    let ends = [
        (node(3), group(2)),
        (node(3), group(1)),
        (node(3), group(0)),
        (node(5), node(4)),
        (node(6), node(5)),
    ];
    for (id, (source, target)) in (0..).zip(ends) {
        g.add_edge(Edge::new(id, source, target), arrow(id));
    }
    let r = solve_shared(&g, Direction::Right);
    let org = r.scene.nodes.iter().find(|n| n.id == NodeId(3)).unwrap();
    let mut straight = 0;
    for e in r.scene.edges.iter().filter(|e| e.id.0 < 3) {
        let target = r.scene.groups.iter().find(|g| group(g.id.0) == ends[e.id.0 as usize].1).unwrap().bounds;
        // A straight connector fits where Org's departure lies on the
        // group's border below its title band (title, padding and
        // clearances: 50) and an arrowhead and a clearance (15) above its
        // bottom.
        let start = e.points[0];
        if start.y > target.y + 50.0 && start.y < target.bottom() - 15.0 {
            straight += usize::from(route_bends(&e.points) == 0);
        }
    }
    assert!(straight >= 2, "{:?}", org.bounds);
    // The one to the farthest group detours around the group between (four bends).
    let bends: Vec<_> = r.scene.edges.iter().filter(|e| e.id.0 < 3).map(|e| route_bends(&e.points)).collect();
    assert_eq!(bends, [4, 0, 0]);
    assert_eq!(r.metrics.crossings, 0);
}

#[test]
fn departures_from_a_diamond_point_keep_apart() {
    // Case knsv2-26: a decision diamond with three labeled departures to
    // options placed beside it. Aligning one departure with its option
    // moves it from the diamond's right point next to the lowest
    // departure, where two connectors would leave the lower slant at nearly
    // the same point. On a pointed side a moved port keeps half the
    // allocation's spacing from a port that stays.
    let mut g = MeasuredGraph::default();
    let mut m = NodeMeasurement::new(0, 203.0, 203.0);
    m.shape = Shape::Diamond;
    g.add_node(Node::new(0), m);
    for id in 1..4 {
        g.add_node(Node::new(id), NodeMeasurement::new(id, 181.0, 54.0));
    }
    for id in 0..3 {
        let mut m = arrow(id);
        m.label = Some(Size::new(32.0, 21.0));
        g.add_edge(Edge::new(id, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(id + 1))), m);
    }
    let options = LayoutOptions {
        direction: Direction::Right,
        node_spacing: 50.0,
        rank_spacing: 50.0,
        ..Default::default()
    };
    let r = lays_out(&g, &options);
    let mut starts: Vec<f64> = r.scene.edges.iter().map(|e| e.points[0].y).collect();
    starts.sort_by(f64::total_cmp);
    // The allocation spreads three ports 0.35 of the side apart.
    let least = 0.35 * 203.0 / 2.0;
    for w in starts.windows(2) {
        assert!(w[1] - w[0] >= least - 1e-6, "{starts:?}");
    }
}

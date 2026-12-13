use super::*;
use crate::geometry::{Insets, Point, Rect, Size};

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        if n == 0 { 0 } else { self.0 % n }
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    fn f(&mut self, lo: f64, hi: f64) -> f64 {
        lo + self.below(1_000_000) as f64 / 1_000_000.0 * (hi - lo)
    }
}

/// A small graph with nested titled groups, group ends, labels and markers.
fn graph(r: &mut Rng) -> (MeasuredGraph, LayoutOptions) {
    let mut g = MeasuredGraph::default();
    let groups = r.below(5) as u32;
    for i in 0..groups {
        let mut group = Group::new(100 + i);
        if i > 0 && r.chance(60) {
            group.parent = Some(GroupId(100 + r.below(u64::from(i)) as u32));
        }
        let mut m = GroupMeasurement::new(100 + i);
        if r.chance(60) {
            m.title = Some(Size::new(r.f(5.0, 120.0), r.f(5.0, 30.0)));
        }
        g.add_group(group, m);
    }
    let nodes = 2 + r.below(14) as u32;
    for i in 0..nodes {
        let mut node = Node::new(i);
        if groups > 0 && r.chance(50) {
            node.parent = Some(GroupId(100 + r.below(u64::from(groups)) as u32));
        }
        let mut m = NodeMeasurement::new(i, r.f(5.0, 150.0), r.f(5.0, 80.0));
        if r.chance(30) {
            m.shape = Shape::Diamond;
        }
        if r.chance(20) {
            m.margins = Insets::uniform(r.f(0.0, 8.0));
        }
        g.add_node(node, m);
    }
    for i in 0..r.below(22) as u32 {
        let mut end = || {
            if groups > 0 && r.chance(10) {
                Endpoint::Group(GroupId(100 + r.below(u64::from(groups)) as u32))
            } else {
                Endpoint::Node(NodeId(r.below(u64::from(nodes)) as u32))
            }
        };
        let (a, b) = (end(), end());
        let mut e = Edge::new(i, a, b);
        e.visible = r.chance(92);
        let mut m = EdgeMeasurement::new(i);
        if r.chance(35) {
            e.label = Some("label".into());
            m.label = Some(Size::new(r.f(5.0, 90.0), r.f(5.0, 30.0)));
        }
        if r.chance(70) {
            m.target_marker = Marker {
                length: r.f(2.0, 12.0),
                width: r.f(2.0, 10.0),
                stacks: false,
            };
        }
        if r.chance(20) {
            m.source_marker = Marker {
                length: r.f(2.0, 12.0),
                width: r.f(2.0, 10.0),
                stacks: false,
            };
        }
        g.add_edge(e, m);
    }
    // A hard constraint between two root nodes.
    let roots: Vec<_> = g
        .semantic
        .nodes
        .iter()
        .filter(|n| n.parent.is_none())
        .map(|n| Endpoint::Node(n.id))
        .collect();
    if roots.len() > 1 && r.chance(40) {
        let (a, b) = (roots[0], roots[roots.len() - 1]);
        if r.chance(50) {
            g.semantic.rank_constraints.push(RankConstraint {
                source: a,
                target: b,
                min_span: 1 + r.below(2) as u32,
                provenance: None,
            });
        } else {
            g.semantic.order_constraints.push(OrderConstraint {
                before: a,
                after: b,
                provenance: None,
            });
        }
    }
    let direction = [Direction::Down, Direction::Up, Direction::Right, Direction::Left][r.below(4) as usize];
    (
        g,
        LayoutOptions {
            direction,
            ..Default::default()
        },
    )
}

fn shift(r: &mut Rng) -> Point {
    let scale = [1e-8, 0.5, 5.0, 40.0, 300.0][r.below(5) as usize];
    Point::new(r.f(-scale, scale), r.f(-scale, scale))
}
fn odd(r: &mut Rng) -> f64 {
    [f64::NAN, f64::INFINITY, -1e300, 1e17, -5.0, 0.0][r.below(6) as usize]
}

/// A random corruption of a valid scene (or of its graph's options).
fn mutate(r: &mut Rng, scene: &mut LayoutScene) {
    let pick = |r: &mut Rng, n: usize| r.below(n as u64) as usize;
    match r.below(20) {
        0 if !scene.nodes.is_empty() => {
            let i = pick(r, scene.nodes.len());
            let d = shift(r);
            scene.nodes[i].bounds = scene.nodes[i].bounds.translated(d);
            scene.nodes[i].outline = scene.nodes[i].outline.translated(d);
        }
        1 if !scene.groups.is_empty() => {
            let i = pick(r, scene.groups.len());
            let d = shift(r);
            let g = &mut scene.groups[i];
            g.bounds = if r.chance(50) {
                g.bounds.translated(d)
            } else {
                Rect::new(g.bounds.x, g.bounds.y, g.bounds.width + d.x, g.bounds.height + d.y)
            };
        }
        2 if !scene.edges.is_empty() => {
            let i = pick(r, scene.edges.len());
            let e = &mut scene.edges[i];
            let k = pick(r, e.points.len());
            let d = shift(r);
            if r.chance(50) {
                e.points[k].x += d.x;
            } else {
                e.points[k].y += d.y;
            }
        }
        3 if !scene.edges.is_empty() => {
            let i = pick(r, scene.edges.len());
            let d = shift(r);
            let e = &mut scene.edges[i];
            for p in &mut e.points {
                *p = p.translated(d);
            }
            e.source_marker = e.source_marker.map(|m| m.translated(d));
            e.target_marker = e.target_marker.map(|m| m.translated(d));
        }
        4 if scene.edges.len() > 1 => {
            // Another route's track (shared tracks, docking, markers).
            let (i, j) = (pick(r, scene.edges.len()), pick(r, scene.edges.len()));
            scene.edges[i].points = scene.edges[j].points.clone();
            if r.chance(50) {
                scene.edges[i].target_marker = scene.edges[j].target_marker;
            }
        }
        5 if !scene.edges.is_empty() => {
            let i = pick(r, scene.edges.len());
            scene.edges[i].points.reverse();
        }
        6 if scene.nodes.len() > 1 => {
            let (i, j) = (pick(r, scene.nodes.len()), pick(r, scene.nodes.len()));
            let (a, b) = ((scene.nodes[i].rank, scene.nodes[i].order), (scene.nodes[j].rank, scene.nodes[j].order));
            (scene.nodes[i].rank, scene.nodes[i].order) = b;
            (scene.nodes[j].rank, scene.nodes[j].order) = a;
        }
        7 if !scene.labels.is_empty() => {
            let i = pick(r, scene.labels.len());
            let d = shift(r);
            scene.labels[i].bounds = scene.labels[i].bounds.translated(d);
        }
        8 if !scene.labels.is_empty() => {
            let i = pick(r, scene.labels.len());
            if r.chance(50) {
                scene.labels.remove(i);
            } else {
                let l = scene.labels[i].clone();
                scene.labels.push(l);
            }
        }
        9 if !scene.portals.is_empty() => {
            let i = pick(r, scene.portals.len());
            let d = shift(r);
            let p = &mut scene.portals[i];
            if r.chance(70) {
                p.position = p.position.translated(d);
            } else {
                p.side = p.side.opposite();
            }
        }
        10 if !scene.edges.is_empty() => {
            let i = pick(r, scene.edges.len());
            let e = &mut scene.edges[i];
            if r.chance(50) {
                e.target_marker = None;
            } else {
                e.source_marker = e.target_marker.map(|m| m.translated(shift(r)));
            }
        }
        11 if !scene.nodes.is_empty() => {
            let i = pick(r, scene.nodes.len());
            let v = odd(r);
            let b = &mut scene.nodes[i].bounds;
            match r.below(4) {
                0 => b.x = v,
                1 => b.y = v,
                2 => b.width = v,
                _ => b.height = v,
            }
        }
        12 if !scene.groups.is_empty() => {
            let i = pick(r, scene.groups.len());
            let v = odd(r);
            let b = &mut scene.groups[i].bounds;
            match r.below(4) {
                0 => b.x = v,
                1 => b.y = v,
                2 => b.width = v,
                _ => b.height = v,
            }
        }
        13 if !scene.edges.is_empty() => {
            let i = pick(r, scene.edges.len());
            let k = pick(r, scene.edges[i].points.len());
            scene.edges[i].points[k].x = odd(r);
        }
        14 => {
            // A far scene: everything moved by a huge offset.
            let d = [1e9, 1e16, 1e300][r.below(3) as usize];
            crate::components::translate(scene, Point::new(d, -d));
        }
        15 if !scene.groups.is_empty() => {
            let i = pick(r, scene.groups.len());
            let g = &mut scene.groups[i];
            g.title = match g.title {
                Some(t) => Some(t.translated(shift(r))),
                None => Some(Rect::new(g.bounds.x, g.bounds.y, 10.0, 10.0)),
            };
        }
        16 if scene.groups.len() > 1 => {
            let (i, j) = (pick(r, scene.groups.len()), pick(r, scene.groups.len()));
            let b = scene.groups[j].bounds;
            scene.groups[i].bounds = b;
        }
        17 => scene.bounds = scene.bounds.inflate(-r.f(0.0, 100.0)),
        18 if !scene.edges.is_empty() => {
            // A run that overshoots its end and comes back to it.
            let i = pick(r, scene.edges.len());
            let e = &mut scene.edges[i];
            let k = pick(r, e.points.len() - 1);
            let (a, b) = (e.points[k], e.points[k + 1]);
            let reach = r.f(0.5, 40.0) / a.distance(b);
            let beyond = Point::new(b.x + (b.x - a.x) * reach, b.y + (b.y - a.y) * reach);
            e.points.insert(k + 1, beyond);
        }
        _ if !scene.edges.is_empty() => {
            // A label onto another edge's route.
            let i = pick(r, scene.edges.len());
            let e = &scene.edges[i];
            let k = pick(r, e.points.len() - 1);
            let (a, b) = (e.points[k], e.points[k + 1]);
            if let Some(l) = scene.labels.first_mut() {
                l.bounds = Rect::from_center(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), l.bounds.size());
            }
        }
        _ => {}
    }
}

/// The scene checks the corruptions of `corrupted_scenes_are_rejected`
/// reach (each at least once).
const REACHED: [&str; 35] = [
    "boundary-crossing",
    "containment",
    "docking",
    "docking-direction",
    "group-bounds",
    "label-bounds",
    "label-carrier",
    "label-coverage",
    "label-group",
    "label-node",
    "label-overlap",
    "label-title",
    "marker-bounds",
    "marker-envelope",
    "marker-label",
    "marker-node",
    "marker-stub",
    "minimum-span",
    "node-bounds",
    "node-overlap",
    "nonfinite",
    "order-constraint",
    "portal-outline",
    "portal-route",
    "rank-constraint",
    "route-continuity",
    "route-label",
    "route-marker",
    "route-node",
    "route-reversal",
    "route-title",
    "shared-track",
    "title-measurement",
    "title-overlap",
    "transit-endpoint",
];

/// The validator on valid layouts and corrupted ones: every unchanged
/// layout passes; a corrupted scene passes or fails with `InvalidGeometry`
/// (never another error), with the same diagnostics on every run; most
/// corrupted scenes fail, and together they reach every check in
/// `REACHED`.
#[test]
fn corrupted_scenes_are_rejected() {
    let mut compared = 0;
    let mut invalid = 0;
    let mut reached = BTreeSet::new();
    for seed in 0..48u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (g, o) = graph(&mut r);
        let Ok(result) = crate::layout(LayoutRequest::new(&g, &o)) else {
            continue;
        };
        for round in 0..25 {
            let mut scene = result.scene.clone();
            for _ in 0..round.min(3) {
                mutate(&mut r, &mut scene);
            }
            let verdict = super::scene(&g, &o, &scene);
            assert_eq!(super::scene(&g, &o, &scene), verdict, "seed {seed} round {round}");
            compared += 1;
            match verdict {
                Ok(()) => {}
                Err(LayoutError::InvalidGeometry(ds)) => {
                    assert!(round > 0, "seed {seed}: the layout fails: {ds:?}");
                    assert!(!ds.is_empty(), "seed {seed} round {round}");
                    invalid += 1;
                    reached.extend(ds.into_iter().map(|d| d.code));
                }
                Err(e) => panic!("seed {seed} round {round}: {e:?}"),
            }
        }
    }
    let missing: Vec<_> = REACHED.iter().filter(|c| !reached.contains(**c)).collect();
    assert!(
        compared > 800 && invalid > compared / 2 && missing.is_empty(),
        "{compared} {invalid} {missing:?}"
    );
}

/// `built` on the corrupted scenes of `corrupted_scenes_are_rejected`: a
/// scene failing only input limits stays `InvalidGeometry` with the same
/// diagnostics; one failing an engine invariant is `Internal` with its
/// first violated invariant, relating every failure of the scene in the
/// validator's order, which `scene_failures` gives back.
#[test]
fn built_scenes_report_violated_invariants_as_internal() {
    let (mut limits, mut invariants) = (0, 0);
    for seed in 0..48u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (g, o) = graph(&mut r);
        let Ok(result) = crate::layout(LayoutRequest::new(&g, &o)) else {
            continue;
        };
        for round in 1..25 {
            let mut scene = result.scene.clone();
            for _ in 0..round.min(3) {
                mutate(&mut r, &mut scene);
            }
            let Err(LayoutError::InvalidGeometry(ds)) = super::scene(&g, &o, &scene) else {
                assert_eq!(built(&g, &o, &scene), Ok(()));
                continue;
            };
            let first = ds.iter().position(|d| check_kind(&d.code) == CheckKind::Invariant);
            match (built(&g, &o, &scene), first) {
                (Err(LayoutError::InvalidGeometry(same)), None) => {
                    assert_eq!(same, ds);
                    limits += 1;
                }
                (Err(error @ LayoutError::Internal(_)), Some(i)) => {
                    let LayoutError::Internal(d) = &error else { unreachable!() };
                    assert_eq!(*d, {
                        let mut first = ds[i].clone();
                        first.relate(ds.clone());
                        first
                    });
                    assert_eq!(scene_failures(&error), Some(ds.as_slice()));
                    invariants += 1;
                }
                (other, _) => panic!("seed {seed} round {round}: {other:?} for {ds:?}"),
            }
        }
    }
    assert!(limits > 0 && invariants > 0, "{limits} {invariants}");
}

/// The engine invariants name checks of the validator; every check
/// comparing geometry is an input limit.
#[test]
fn invariants_are_validator_checks() {
    for code in INVARIANTS {
        assert!(
            REACHED.contains(code)
                // Coverage checks and grid cell corruptions have dedicated tests.
                || ["coverage", "portal-coverage", "terminal-label-coverage", "grid-cell"].contains(code),
            "{code} is no check of the validator"
        );
    }
    for code in [
        "route-marker",
        "node-overlap",
        "label-carrier",
        "docking",
        "containment",
        "transit-endpoint",
    ] {
        assert_eq!(check_kind(code), CheckKind::InputLimit, "{code}");
    }
    assert_eq!(check_kind("coverage"), CheckKind::Invariant);
    assert_eq!(check_kind("grid-cell"), CheckKind::Invariant);
    assert_eq!(scene_failures(&LayoutError::Internal(Diagnostic::new("coverage", "x"))), None);
}

/// With a same-rank pair and a flat edge between them, the layout has no
/// same-rank or flat-docking issue, and corruptions (also of the flat
/// route's direction) reach both checks.
#[test]
fn flat_checks_reject_corrupted_scenes() {
    let codes = ["same-rank-constraint", "flat-docking"];
    let mut found = [0; 2];
    let mut compared = 0;
    for seed in 0..64u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (mut g, o) = graph(&mut r);
        let roots: Vec<_> = g
            .semantic
            .nodes
            .iter()
            .filter(|n| n.parent.is_none())
            .map(|n| Endpoint::Node(n.id))
            .collect();
        let [a, b, ..] = roots[..] else {
            continue;
        };
        g.semantic.rank_constraints.clear();
        g.semantic.order_constraints = vec![OrderConstraint {
            before: a,
            after: b,
            provenance: None,
        }];
        g.semantic.same_rank_constraints.push(SameRankConstraint {
            first: a,
            second: b,
            provenance: None,
        });
        // Edges between the pair become one unlabeled flat edge.
        g.semantic.edges.retain(|e| ![(a, b), (b, a)].contains(&(e.source, e.target)));
        g.edges.retain(|m| g.semantic.edges.iter().any(|e| e.id == m.id));
        g.add_edge(Edge::new(1000, a, b), EdgeMeasurement::new(1000));
        let Ok(result) = crate::layout(LayoutRequest::new(&g, &o)) else {
            continue;
        };
        for round in 0..25 {
            let mut scene = result.scene.clone();
            for _ in 0..round.min(3) {
                mutate(&mut r, &mut scene);
            }
            if round % 5 == 4
                && let Some(route) = scene.edges.iter_mut().find(|e| e.id == EdgeId(1000))
            {
                route.points.reverse();
            }
            let issues = |v: Result<(), LayoutError>| match v {
                Err(LayoutError::InvalidGeometry(d)) => d
                    .into_iter()
                    .filter(|d| codes.contains(&d.code.as_str()))
                    .map(|d| format!("{d:?}"))
                    .collect(),
                Ok(()) => vec![],
                Err(e) => panic!("seed {seed} round {round}: {e:?}"),
            };
            let actual = issues(super::scene(&g, &o, &scene));
            if round == 0 {
                assert_eq!(actual, Vec::<String>::new(), "seed {seed}");
            }
            compared += 1;
            for (k, code) in codes.iter().enumerate() {
                found[k] += actual.iter().filter(|d| d.contains(code)).count();
            }
        }
    }
    assert!(compared > 400 && found.iter().all(|&n| n > 0), "{compared} {found:?}");
}

/// With requested sides on the node ends (the docked side or a random
/// one), valid and corrupted scenes reach the requested-side check, and
/// some pass it; requests on a group end or a loop are invalid input.
#[test]
fn requested_sides_are_checked() {
    const SIDES: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];
    let side_of = |p: crate::geometry::Point, q: crate::geometry::Point| {
        let (dx, dy) = (q.x - p.x, q.y - p.y);
        if dx.abs() > dy.abs() {
            if dx > 0.0 { Side::Right } else { Side::Left }
        } else if dy > 0.0 {
            Side::Bottom
        } else {
            Side::Top
        }
    };
    let (mut compared, mut found, mut clean, mut docked_only) = (0, 0, 0, 0);
    for seed in 0..48u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (mut g, o) = graph(&mut r);
        let Ok(result) = crate::layout(LayoutRequest::new(&g, &o)) else {
            continue;
        };
        // Requests equal to the docked sides pass on the unchanged scene.
        let mut exact = g.clone();
        let mut requested = false;
        for e in &mut exact.semantic.edges {
            let Some(route) = result.scene.edges.iter().find(|x| x.id == e.id) else {
                continue;
            };
            let m = route.points.len();
            if e.source == e.target || m < 2 {
                continue;
            }
            if matches!(e.source, Endpoint::Node(_)) {
                e.source_side = Some(side_of(route.points[0], route.points[1]));
                requested = true;
            }
            if matches!(e.target, Endpoint::Node(_)) {
                e.target_side = Some(side_of(route.points[m - 1], route.points[m - 2]));
                requested = true;
            }
        }
        if requested {
            match super::scene(&exact, &o, &result.scene) {
                Ok(()) => {}
                Err(LayoutError::InvalidGeometry(d)) => {
                    let sides: Vec<_> = d.iter().filter(|d| d.code == "requested-side").collect();
                    assert!(sides.is_empty(), "seed {seed}: docked sides flagged: {sides:?}");
                }
                Err(e) => panic!("seed {seed}: {e:?}"),
            }
            docked_only += 1;
        }
        for e in &mut g.semantic.edges {
            let Some(route) = result.scene.edges.iter().find(|x| x.id == e.id) else {
                continue;
            };
            let m = route.points.len();
            if e.source == e.target || m < 2 {
                continue;
            }
            let docked = [
                side_of(route.points[0], route.points[1]),
                side_of(route.points[m - 1], route.points[m - 2]),
            ];
            for (k, end) in [e.source, e.target].into_iter().enumerate() {
                if !matches!(end, Endpoint::Node(_)) {
                    continue;
                }
                let side = if r.chance(50) { docked[k] } else { SIDES[r.below(4) as usize] };
                if k == 0 {
                    e.source_side = Some(side);
                } else {
                    e.target_side = Some(side);
                }
            }
        }
        for round in 0..25 {
            let mut scene = result.scene.clone();
            for _ in 0..round.min(3) {
                mutate(&mut r, &mut scene);
            }
            let issues = |v: Result<(), LayoutError>| match v {
                Err(LayoutError::InvalidGeometry(d)) => d
                    .into_iter()
                    .filter(|d| d.code == "requested-side")
                    .map(|d| format!("{d:?}"))
                    .collect::<Vec<_>>(),
                Ok(()) => vec![],
                Err(e) => panic!("seed {seed} round {round}: {e:?}"),
            };
            let actual = issues(super::scene(&g, &o, &scene));
            compared += 1;
            found += actual.len();
            clean += usize::from(actual.is_empty());
        }
    }
    assert!(
        compared > 400 && found > 0 && clean > 0 && docked_only > 20,
        "{compared} {found} {clean} {docked_only}"
    );
    // Requests on a group end and on a loop.
    let mut g = MeasuredGraph::default();
    g.add_group(Group::new(10), GroupMeasurement::new(10));
    let mut n = Node::new(0);
    n.parent = Some(GroupId(10));
    g.add_node(n, NodeMeasurement::new(0, 40.0, 30.0));
    let mut e = Edge::new(0, Endpoint::Group(GroupId(10)), Endpoint::Node(NodeId(0)));
    e.source_side = Some(Side::Left);
    g.add_edge(e, EdgeMeasurement::new(0));
    let mut e = Edge::new(1, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(0)));
    e.target_side = Some(Side::Top);
    g.add_edge(e, EdgeMeasurement::new(1));
    let o = LayoutOptions::default();
    let Err(LayoutError::InvalidInput(ds)) = super::input(&g, &o) else {
        panic!("requests on a group end and a loop are invalid");
    };
    let messages: Vec<_> = ds.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "A requested side needs a node end, not Group(GroupId(10)), on EdgeId(0)",
            "The loop EdgeId(1) cannot request sides",
        ]
    );
}

/// Malformed scenes: a route whose terminal segment runs inward or along
/// the outline is rejected on every outline kind, on smooth parts and at
/// corners; one leaving along the outward normal (or within a corner's
/// normal cone) passes, also where the center's direction points the
/// other way.
#[test]
fn docking_direction_follows_the_outward_normal() {
    let r = Rect::new(10.0, 20.0, 120.0, 60.0);
    let lean = Shape::Polygon(vec![
        Point::new(0.2, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.8, 1.0),
        Point::new(0.0, 1.0),
    ]);
    let (up, down, left, right) = (Point::new(0.0, -1.0), Point::new(0.0, 1.0), Point::new(-1.0, 0.0), Point::new(1.0, 0.0));
    // (shape, side, fraction, outward directions, rejected directions)
    type Case = (Shape, Side, f64, Vec<Point>, Vec<Point>);
    let cases: Vec<Case> = vec![
        // Smooth or straight parts.
        (Shape::Rectangle, Side::Top, 0.3, vec![up], vec![down, left, right]),
        (Shape::Diamond, Side::Top, 0.2, vec![up, left], vec![down, right]),
        (Shape::Ellipse, Side::Right, 0.3, vec![right, up], vec![left, down]),
        (lean.clone(), Side::Top, 0.1, vec![up, left], vec![down, right]),
        (Shape::Cylinder { depth: 0.2 }, Side::Top, 0.3, vec![up, left], vec![down, right]),
        (Shape::Cylinder { depth: 0.2 }, Side::Left, 0.5, vec![left], vec![right, up, down]),
        (
            Shape::HorizontalCylinder { depth: 0.2 },
            Side::Left,
            0.3,
            vec![left, up],
            vec![right, down],
        ),
        (
            Shape::HorizontalCylinder { depth: 0.2 },
            Side::Top,
            0.5,
            vec![up],
            vec![down, left, right],
        ),
        // Corners: within the cone of the adjacent normals only.
        (Shape::Rectangle, Side::Top, 0.0, vec![up, left], vec![down, right]),
        (Shape::Diamond, Side::Top, 0.5, vec![up], vec![down, left, right]),
        (Shape::Diamond, Side::Right, 0.5, vec![right], vec![left, up, down]),
        (lean.clone(), Side::Right, 0.0, vec![up, right], vec![down, left]),
        (lean, Side::Left, 1.0, vec![left, down], vec![up, right]),
        // A nearly flat vertex of a polygonal curve (Mermaid's wavy
        // document bottom): straight down points outward from both
        // edges, although both normals lean right of it.
        (
            Shape::Polygon(vec![
                Point::new(0.0, 0.0),
                Point::new(1.0, 0.0),
                Point::new(1.0, 0.8),
                Point::new(0.5, 0.95),
                Point::new(0.0, 1.0),
            ]),
            Side::Bottom,
            0.5,
            vec![down],
            vec![up],
        ),
    ];
    for (shape, side, fraction, outward, inward) in cases {
        let p = shape.attachment(r, side, fraction);
        assert!(shape.on_outline(r, p), "{shape:?} {side:?} {fraction}");
        for d in outward {
            assert!(shape.faces_outward(r, p, d), "{shape:?} {p:?} {d:?}");
        }
        for d in inward {
            assert!(!shape.faces_outward(r, p, d), "{shape:?} {p:?} {d:?}");
        }
    }
    // A top dock on a parallelogram's slanted left edge, below its
    // center: the route leaves upward (outward), toward the center's
    // height.
    let shape = Shape::Polygon(vec![
        Point::new(0.2, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.8, 1.0),
        Point::new(0.0, 1.0),
    ]);
    let p = shape.attachment(r, Side::Top, 0.05);
    assert!(p.y > r.center().y);
    assert!(shape.faces_outward(r, p, up));
}

/// Whole scenes: every outline kind with one edge, whose source dock is
/// moved onto the outline with an inward or tangential first segment.
#[test]
fn scenes_with_inward_docks_are_rejected() {
    let lean = Shape::Polygon(vec![
        Point::new(0.2, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.8, 1.0),
        Point::new(0.0, 1.0),
    ]);
    for shape in [
        Shape::Rectangle,
        Shape::Diamond,
        Shape::Ellipse,
        lean,
        Shape::Cylinder { depth: 0.2 },
        Shape::HorizontalCylinder { depth: 0.2 },
    ] {
        let mut g = MeasuredGraph::default();
        for i in 0..2 {
            let mut m = NodeMeasurement::new(i, 120.0, 60.0);
            m.shape = shape.clone();
            g.add_node(Node::new(i), m);
        }
        g.add_edge(
            Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
            EdgeMeasurement::new(0),
        );
        let o = LayoutOptions::default();
        let result = crate::layout(LayoutRequest::new(&g, &o)).unwrap();
        assert!(super::scene(&g, &o, &result.scene).is_ok());
        let outline = result.scene.nodes[0].outline;
        let target = *result.scene.edges[0].points.last().unwrap();
        // From a bottom dock: inward (up) at its middle and off it, and
        // to the right on its left half (along a flat bottom, into a
        // slanted or curved one).
        for (fraction, next) in [(0.5, Point::new(0.0, -5.0)), (0.3, Point::new(0.0, -5.0)), (0.3, Point::new(6.0, 0.0))] {
            let mut scene = result.scene.clone();
            let dock = shape.attachment(outline, Side::Bottom, fraction);
            let turn = dock.translated(next);
            let mut points = vec![dock, turn, Point::new(target.x, turn.y), target];
            points.dedup_by(|a, b| a.distance(*b) <= 1e-6);
            scene.edges[0].points = points;
            let codes = match super::scene(&g, &o, &scene) {
                Err(LayoutError::InvalidGeometry(d)) => d.into_iter().map(|d| d.code).collect::<Vec<_>>(),
                other => panic!("{shape:?} {fraction}: {other:?}"),
            };
            assert!(codes.iter().any(|c| c == "docking-direction"), "{shape:?} {fraction} {next:?}: {codes:?}");
        }
    }
}

/// `common_run` ends on any two polylines and measures what orthogonal ones
/// share from their first point. On a slanted run both have (a corrupted
/// scene: `scene` is public, and the shared-track check compares routes
/// that failed their own checks too), and on two runs orthogonal within
/// `EPSILON` whose ends lie a few 1e-8 apart, a step along one axis never
/// arrives at the run's end.
#[test]
fn the_common_run_of_any_two_polylines_ends() {
    let p = Point::new;
    let trunk = [p(0.0, 0.0), p(0.0, 20.0), p(30.0, 20.0), p(30.0, 50.0)];
    let branch = [p(0.0, 0.0), p(0.0, 20.0), p(12.0, 20.0), p(12.0, 50.0)];
    assert_eq!(super::routes::common_run(&trunk, &branch), 32.0);
    assert_eq!(super::routes::common_run(&branch, &trunk), 32.0);
    assert_eq!(super::routes::common_run(&trunk, &trunk), 80.0);
    let away = [p(0.0, 0.0), p(0.0, -20.0)];
    assert_eq!(super::routes::common_run(&trunk, &away), 0.0);
    // Two routes whose every run is orthogonal within `EPSILON` (each
    // passes `route-continuity`), their corners a few 1e-8 apart: the
    // whole trunk, 1,946.31 + 434.94 + 1,719.018, within the check's slack.
    let a = [
        p(2352.87, 9166.74),
        p(2352.8700000246117, 7220.429999981035),
        p(2787.809999987658, 7220.430000017572),
        p(2787.8099999837814, 9459.413999988232),
    ];
    let b = [
        p(2352.87, 9166.74),
        p(2352.869999981989, 7220.429999977614),
        p(2787.809999976852, 7220.430000021943),
        p(2787.810000001248, 8939.448000012886),
    ];
    let common = super::routes::common_run(&a, &b);
    assert!((common - 4100.268).abs() <= crate::geometry::EPSILON * 10.0, "{common}");

    let slanted = [p(0.0, 0.0), p(5.0, 3.0), p(5.0, 20.0)];
    assert!(super::routes::common_run(&slanted, &slanted).is_finite());
    assert!(super::routes::common_run(&slanted, &trunk).is_finite());
    // Not a number, but an end.
    let odd = [p(0.0, 0.0), p(f64::NAN, 3.0), p(f64::INFINITY, 20.0)];
    let _ = super::routes::common_run(&odd, &odd);
}

/// A corner is no reversal whatever the rounding of its runs: the ends of a
/// run may differ across its axis by less than `EPSILON` (`orthogonal`),
/// and that step times the length of the run it turns into says nothing
/// about a turn back. A route that goes back along its own run is one.
#[test]
fn a_corner_with_a_rounding_step_is_no_reversal() {
    let mut g = MeasuredGraph::default();
    for (i, width) in [60.0, 240.0, 60.0].into_iter().enumerate() {
        g.add_node(Node::new(i as u32), NodeMeasurement::new(i as u32, width, 30.0));
    }
    for (i, (s, t)) in [(0, 1), (1, 2), (0, 2)].into_iter().enumerate() {
        g.add_edge(
            Edge::new(i as u32, Endpoint::Node(NodeId(s)), Endpoint::Node(NodeId(t))),
            EdgeMeasurement::new(i as u32),
        );
    }
    let o = LayoutOptions::default();
    let result = crate::layout(LayoutRequest::new(&g, &o)).unwrap();
    let codes = |scene: &LayoutScene| match super::scene(&g, &o, scene) {
        Ok(()) => vec![],
        Err(LayoutError::InvalidGeometry(d)) => d.into_iter().map(|d| d.code).collect(),
        Err(other) => panic!("{other:?}"),
    };
    assert_eq!(codes(&result.scene), Vec::<String>::new());
    // An inner corner from a run across the flow into one along it.
    let (edge, at) = (result.scene.edges.iter().enumerate())
        .find_map(|(edge, route)| {
            let p = &route.points;
            (1..p.len().saturating_sub(2))
                .find(|&i| p[i].y == p[i + 1].y && p[i + 1].x == p[i + 2].x)
                .map(|i| (edge, i))
        })
        .expect("a route with an inner corner");
    let points = &result.scene.edges[edge].points;
    let (a, b, c) = (points[at], points[at + 1], points[at + 2]);
    let along = c.y - b.y;
    assert!(along.abs() > 2.0, "{points:?}");

    // The run's first end half an `EPSILON` off its line, on the side the
    // next run leaves to: the two directions' dot product is below
    // `-EPSILON`.
    let mut rounded = result.scene.clone();
    rounded.edges[edge].points[at].y += along.signum() * 0.5 * crate::geometry::EPSILON;
    assert_eq!(codes(&rounded), Vec::<String>::new());

    // The run overshoots its corner and comes back to it.
    let mut back = result.scene.clone();
    let beyond = Point::new(b.x + (b.x - a.x).signum() * 4.0, b.y);
    back.edges[edge].points.insert(at + 1, beyond);
    assert!(codes(&back).iter().any(|c| c == "route-reversal"), "{:?}", codes(&back));
}

/// Corrupted containment, identities and constraints: an input with an
/// unknown parent or a duplicate identity always fails; every failure is
/// invalid input, or a hard order cycle where order constraints were added.
#[test]
fn corrupted_inputs_are_rejected() {
    let (mut invalid, mut cycles) = (0, 0);
    for seed in 0..400u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (mut g, o) = graph(&mut r);
        let groups: Vec<_> = g.semantic.groups.iter().map(|x| x.id).collect();
        let items: Vec<_> = g
            .semantic
            .nodes
            .iter()
            .filter(|n| n.parent.is_none())
            .map(|n| Endpoint::Node(n.id))
            .chain(groups.iter().map(|&x| Endpoint::Group(x)))
            .collect();
        // Whether order constraints were added.
        let mut constrained = false;
        for k in 0..r.below(4) {
            match r.below(6) {
                0 if !groups.is_empty() => {
                    let i = r.below(groups.len() as u64) as usize;
                    let j = r.below(groups.len() as u64 + 1) as usize;
                    g.semantic.groups[i].parent = Some(groups.get(j).copied().unwrap_or(GroupId(999)));
                }
                1 => {
                    let i = r.below(g.semantic.nodes.len() as u64) as usize;
                    g.semantic.nodes[i].parent = Some(GroupId(998));
                }
                2 if g.semantic.groups.len() > 1 => {
                    let id = g.semantic.groups[0].id;
                    g.semantic.groups[1].id = id;
                }
                _ => {
                    constrained = true;
                    let a = items[r.below(items.len() as u64) as usize];
                    let b = items[r.below(items.len() as u64) as usize];
                    g.semantic.order_constraints.push(OrderConstraint {
                        before: a,
                        after: b,
                        provenance: Some(crate::model::SourceSpan {
                            start: k as usize,
                            end: seed as usize,
                        }),
                    });
                }
            }
        }
        // An unknown parent or a duplicate identity must fail.
        let ids: BTreeSet<_> = g.semantic.groups.iter().map(|x| x.id).collect();
        let broken = ids.len() < g.semantic.groups.len()
            || g.semantic
                .nodes
                .iter()
                .map(|n| n.parent)
                .chain(g.semantic.groups.iter().map(|x| x.parent))
                .any(|p| p.is_some_and(|p| !ids.contains(&p)));
        match input(&g, &o) {
            Ok(()) => assert!(!broken, "seed {seed}: corrupted input passes"),
            Err(LayoutError::InvalidInput(ds)) => {
                assert!(!ds.is_empty(), "seed {seed}");
                invalid += 1;
            }
            Err(LayoutError::ConstraintConflict(d)) if constrained => {
                assert_eq!(d.code, "hard-order-cycle", "seed {seed}");
                cycles += 1;
            }
            Err(e) => panic!("seed {seed}: {e:?}"),
        }
    }
    assert!(invalid > 100 && cycles > 0, "{invalid} {cycles}");
}

/// Terminal labels count toward the supported extent: two labels, each
/// valid, that the extent cannot hold.
#[test]
fn oversized_terminal_labels_exceed_the_extent() {
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        g.add_node(Node::new(i), NodeMeasurement::new(i, 30.0, 20.0));
    }
    let o = LayoutOptions::default();
    let edge = Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1)));
    let fits = EdgeMeasurement {
        source_label: Some(Size::new(1e5, 20.0)),
        ..EdgeMeasurement::new(0)
    };
    let mut big = g.clone();
    g.add_edge(edge.clone(), fits);
    assert!(input(&g, &o).is_ok());
    big.add_edge(
        edge,
        EdgeMeasurement {
            source_label: Some(Size::new(6e6, 20.0)),
            target_label: Some(Size::new(20.0, 6e6)),
            ..EdgeMeasurement::new(0)
        },
    );
    match input(&big, &o) {
        Err(LayoutError::InvalidInput(ds)) => {
            assert!(ds.iter().any(|d| d.message.contains("layout extent")), "{ds:?}");
        }
        other => panic!("{other:?}"),
    }
}

/// Lane mode: a label lies wholly in one lane. The validator reports a
/// label moved across the shared border of two lanes, or out of every lane,
/// as `label-lane` (and never as `label-group`).
#[test]
fn a_label_across_a_lane_border_is_invalid() {
    let mut g = MeasuredGraph::default();
    for k in 0..2 {
        let mut m = GroupMeasurement::new(100 + k);
        m.padding = Insets::uniform(16.0);
        g.add_group(Group::new(100 + k), m);
        let mut n = Node::new(k);
        n.parent = Some(GroupId(100 + k));
        g.add_node(n, NodeMeasurement::new(k, 80.0, 40.0));
    }
    let mut m = EdgeMeasurement::new(0);
    m.label = Some(Size::new(40.0, 16.0));
    g.add_edge(Edge::new(0, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), m);
    let o = LayoutOptions {
        lanes: true,
        ..Default::default()
    };
    let result = crate::layout(LayoutRequest::new(&g, &o)).unwrap();
    let lane = result.scene.groups.iter().find(|x| x.id == GroupId(100)).unwrap().bounds;
    let codes = |scene: &LayoutScene| {
        let issues = |v: Result<(), LayoutError>| match v {
            Err(LayoutError::InvalidGeometry(d)) => d
                .into_iter()
                .filter(|d| d.code == "label-lane" || d.code == "label-group")
                .map(|d| format!("{d:?}"))
                .collect::<Vec<_>>(),
            _ => vec![],
        };
        issues(super::scene(&g, &o, scene))
    };
    assert!(codes(&result.scene).is_empty());
    for center in [
        Point::new(lane.right(), lane.center().y),
        Point::new(lane.center().x, result.scene.bounds.bottom() + 100.0),
    ] {
        let mut scene = result.scene.clone();
        let l = &mut scene.labels[0];
        l.bounds = Rect::from_center(center, l.bounds.size());
        let found = codes(&scene);
        assert!(!found.is_empty() && found.iter().all(|d| d.contains("label-lane")), "{found:?}");
    }
}

/// A node's outline is its measured size or the size the layout grew it to
/// (`grow`, read from the scene): checked against the caller's
/// measurements, a grown scene validates, and a size below the measured one
/// fails `node-bounds`.
#[test]
fn an_outline_is_its_measured_or_grown_size() {
    let o = LayoutOptions::default();
    let codes = |g: &MeasuredGraph, scene: &LayoutScene| match super::scene(g, &o, scene) {
        Ok(()) => Vec::new(),
        Err(LayoutError::InvalidGeometry(d)) => d.into_iter().map(|d| d.code).collect(),
        Err(e) => panic!("{e:?}"),
    };
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        g.add_node(Node::new(i), NodeMeasurement::new(i, 40.0, 30.0));
    }
    for i in 0..20 {
        g.add_edge(
            Edge::new(i, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
            EdgeMeasurement::new(i),
        );
    }
    let scene = crate::layout(LayoutRequest::new(&g, &o)).unwrap().scene;
    assert!(scene.nodes.iter().all(|n| n.outline.width > 41.0), "20 ends grow both nodes");
    assert_eq!(codes(&g, &scene), Vec::<String>::new());
    for (w, h, valid) in [(1.0, 0.0, true), (0.0, 1.0, true), (39.0, 30.0, false), (40.0, 29.0, false)] {
        let mut sized = scene.clone();
        let n = &mut sized.nodes[0];
        let (w, h) = if valid { (n.outline.width + w, n.outline.height + h) } else { (w, h) };
        n.outline = Rect::new(n.outline.x, n.outline.y, w, h);
        n.bounds = n.outline;
        assert_eq!(codes(&g, &sized).iter().any(|c| c == "node-bounds"), !valid, "{w}x{h}");
    }
    // Nodes measured with a fixed size keep it, and only it validates.
    let mut fixed = g.clone();
    for n in &mut fixed.nodes {
        n.fixed_size = true;
    }
    let kept = crate::layout(LayoutRequest::new(&fixed, &o)).unwrap().scene;
    assert!(kept.nodes.iter().all(|n| n.outline.size() == Size::new(40.0, 30.0)));
    assert_eq!(codes(&fixed, &kept), Vec::<String>::new());
    assert!(codes(&fixed, &scene).iter().any(|c| c == "node-bounds"));
}
#[test]
fn packed_arrowheads_narrow_their_envelope() {
    let o = LayoutOptions::default();
    let codes = |g: &MeasuredGraph, scene: &LayoutScene| match super::scene(g, &o, scene) {
        Ok(()) => Vec::new(),
        Err(LayoutError::InvalidGeometry(d)) => d.into_iter().map(|d| d.code).collect(),
        Err(e) => panic!("{e:?}"),
    };
    // Twelve stacking arrowheads (14 wide) on a 40-wide side: their lines
    // dock closer than half an arrowhead, inside each other's markers.
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        let mut m = NodeMeasurement::new(i, 40.0, 30.0);
        m.fixed_size = true;
        g.add_node(Node::new(i), m);
    }
    for i in 0..12 {
        let mut m = EdgeMeasurement::new(i);
        m.target_marker = Marker {
            length: 14.5,
            width: 14.0,
            stacks: true,
        };
        g.add_edge(Edge::new(i, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), m);
    }
    let scene = crate::layout(LayoutRequest::new(&g, &o)).unwrap().scene;
    let mut docks: Vec<f64> = scene.edges.iter().map(|e| e.points[e.points.len() - 1].x).collect();
    docks.sort_by(f64::total_cmp);
    let nearest = docks.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
    assert!(nearest > 1e-9 && nearest < 7.0, "{docks:?}");
    assert_eq!(codes(&g, &scene), Vec::<String>::new());
    // The validator lets the neighbouring lines into a marker only because
    // it stacks: the same scene with hollow markers fails.
    let mut hollow = g.clone();
    for e in &mut hollow.edges {
        e.target_marker.stacks = false;
    }
    assert!(codes(&hollow, &scene).iter().any(|c| c == "route-marker"), "{:?}", codes(&hollow, &scene));
    // Each crowded stacking end narrows each half to its own neighbour; the
    // two outermost have none on their free half.
    let crowded = super::routes::crowded_ends(&g, &scene, o.edge_clearance);
    let arrivals: Vec<(bool, (f64, f64))> = crowded
        .iter()
        .filter(|((_, source), _)| !source)
        .map(|(_, &(across_x, near))| (across_x, near.expect("stacking markers report their neighbours")))
        .collect();
    assert_eq!(arrivals.len(), 12);
    assert!(
        arrivals
            .iter()
            .all(|&(across_x, (below, above))| across_x && below.min(above) >= nearest - 1e-9 && below.max(above) >= nearest - 1e-9)
    );
    let free = |(below, above): (f64, f64)| below.is_infinite() || above.is_infinite();
    assert_eq!(arrivals.iter().filter(|a| free(a.1)).count(), 2);
    // The validator's envelope of the outermost keeps its free half whole.
    let outermost = scene
        .edges
        .iter()
        .find(|e| e.points[e.points.len() - 1].x == docks[0])
        .expect("the outermost arrival");
    let (_, near) = crowded[&(outermost.id, false)];
    let (below, above) = near.unwrap();
    assert!(below.is_infinite() && above.is_finite(), "{below} {above}");
    let marker = outermost.target_marker.unwrap();
    let d = outermost.points[outermost.points.len() - 1];
    let narrowed = crate::docks::packed_envelope(marker, d, [d.x - below, d.x + above], true);
    assert_eq!(narrowed.x, marker.x);
    assert!(narrowed.right() < marker.right());
    assert!(
        super::routes::crowded_ends(&hollow, &scene, o.edge_clearance)
            .values()
            .all(|c| c.1.is_none())
    );
}
#[test]
fn a_route_through_an_outermost_free_half_is_rejected() {
    let o = LayoutOptions::default();
    let codes = |g: &MeasuredGraph, scene: &LayoutScene| match super::scene(g, &o, scene) {
        Ok(()) => Vec::new(),
        Err(LayoutError::InvalidGeometry(d)) => d.into_iter().map(|d| d.code).collect(),
        Err(e) => panic!("{e:?}"),
    };
    // Twelve stacking 14-wide heads packed on a 40-wide top.
    let mut g = MeasuredGraph::default();
    for i in 0..2 {
        let mut m = NodeMeasurement::new(i, 40.0, 30.0);
        m.fixed_size = true;
        g.add_node(Node::new(i), m);
    }
    for i in 0..12 {
        let mut m = EdgeMeasurement::new(i);
        m.target_marker = Marker {
            length: 14.5,
            width: 14.0,
            stacks: true,
        };
        g.add_edge(Edge::new(i, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))), m);
    }
    let scene = crate::layout(LayoutRequest::new(&g, &o)).unwrap().scene;
    assert_eq!(codes(&g, &scene), Vec::<String>::new());
    let end = |e: &EdgeRoute| e.points[e.points.len() - 1];
    let mut ends: Vec<(usize, Point)> = scene.edges.iter().enumerate().map(|(i, e)| (i, end(e))).collect();
    ends.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let nearest = ends.windows(2).map(|w| w[1].1.x - w[0].1.x).fold(f64::INFINITY, f64::min);
    assert!(nearest < 4.0, "{ends:?}");
    // The second route detours left of the row and dips into the
    // outermost head's free half (5 and 6 left of its dock: beyond half the
    // packed gap, within half the head), then returns above the heads.
    let (outer, (k, dock)) = (ends[0].1, ends[1]);
    let start = scene.edges[k].points[0];
    let (above, dip) = (outer.y - 30.0, outer.y - 5.0);
    let mut wrong = scene.clone();
    wrong.edges[k].points = vec![
        start,
        Point::new(start.x, above - 4.0),
        Point::new(outer.x - 5.0, above - 4.0),
        Point::new(outer.x - 5.0, dip),
        Point::new(outer.x - 6.0, dip),
        Point::new(outer.x - 6.0, above),
        Point::new(dock.x, above),
        dock,
    ];
    let found = codes(&g, &wrong);
    assert!(found.iter().any(|c| c == "route-marker"), "{found:?}");
}

/// `Lines::near` keeps every segment with a positive shared length.
#[test]
fn lines_near_keeps_every_shared_segment() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..200 {
        let coordinate = |r: &mut Rng| [0.0, 1.0, 1e-8, 2e8, -3.5, r.f(-5.0, 5.0)][r.below(6) as usize];
        let segments: Vec<_> = (0..40)
            .map(|_| {
                let (at, a, b) = (coordinate(&mut r), coordinate(&mut r), coordinate(&mut r));
                if r.chance(50) {
                    (Point::new(at, a), Point::new(at + coordinate(&mut r) * 1e-9, b))
                } else {
                    (Point::new(a, at), Point::new(b, at))
                }
            })
            .collect();
        let lines = Lines::new(segments.iter().copied());
        for &(a, b) in &segments {
            let near = lines.near(a, b);
            for (i, &(c, d)) in segments.iter().enumerate() {
                if crate::route::shared_length(a, b, c, d) > 0.0 {
                    assert!(near.contains(&i), "{a:?} {b:?} misses {c:?} {d:?}");
                }
            }
        }
    }
}

/// `common_run` measures a shared trunk whatever the drift of its corners,
/// as long as `route::shared_length` still sees the runs as one track (each
/// coordinate within `EPSILON` of the other route's): random orthogonal
/// trunks with noise below `EPSILON / 2` per coordinate, then two branches
/// that part.
#[test]
fn the_common_run_holds_under_corner_noise() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    for case in 0..2000 {
        let mut trunk = vec![Point::new(0.0, 0.0)];
        let mut length = 0.0;
        for k in 0..1 + (next() * 5.0) as usize {
            let step = (1.0 + next() * 50.0) * if next() < 0.5 { -1.0 } else { 1.0 };
            let last = *trunk.last().unwrap();
            trunk.push(if k % 2 == 0 {
                Point::new(last.x + step, last.y)
            } else {
                Point::new(last.x, last.y + step)
            });
            length += step.abs();
        }
        // The branches part along the trunk's other axis, in opposite directions.
        let last = *trunk.last().unwrap();
        let vertical = trunk.len() % 2 == 0;
        let part = |sign: f64| {
            if vertical {
                Point::new(last.x, last.y + sign * 10.0)
            } else {
                Point::new(last.x + sign * 10.0, last.y)
            }
        };
        let mut noisy = |end: Point| {
            let mut route: Vec<Point> = trunk.iter().chain([&end]).copied().collect();
            for q in &mut route[1..] {
                q.x += (next() - 0.5) * 0.9 * crate::geometry::EPSILON;
                q.y += (next() - 0.5) * 0.9 * crate::geometry::EPSILON;
            }
            route
        };
        let (a, b) = (noisy(part(1.0)), noisy(part(-1.0)));
        let common = super::routes::common_run(&a, &b);
        assert!(
            (common - length).abs() <= crate::geometry::EPSILON * 10.0,
            "case {case}: {common} != {length}\n{a:?}\n{b:?}"
        );
    }
}

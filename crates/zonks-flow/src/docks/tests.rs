use super::sides::fits;
use super::*;
#[test]
fn aligned_ports_keep_out_of_a_wide_marker() {
    // An 80-long side with widths [0, 0, 0, 40] spaced
    // [12, 22.18, 32.36, 68]; moving the last end to 43 would put the
    // neighbouring line inside its 40-wide marker (needs 20).
    let side = |f: f64| f * 80.0;
    let fractions = [12.0 / 80.0, 22.18 / 80.0, 32.36 / 80.0, 68.0 / 80.0];
    let widths = [0.0, 0.0, 0.0, 40.0];
    let mut moved = fractions;
    moved[3] = 43.0 / 80.0;
    assert!(!fits(&fractions, &moved, &widths, &[3], 8.0, (0.0, 1.0), false, &side));
    moved[3] = 53.0 / 80.0;
    assert!(fits(&fractions, &moved, &widths, &[3], 8.0, (0.0, 1.0), false, &side));
    // Two moved ends need the crowded minimum too, never less.
    let mut both = fractions;
    both[2] = 40.0 / 80.0;
    both[3] = 50.0 / 80.0;
    assert!(!fits(&fractions, &both, &widths, &[2, 3], 8.0, (0.0, 1.0), false, &side));
}
#[test]
fn aligned_ports_follow_a_line_a_pixel_beyond_the_central_part() {
    // A 45-long side's two docks spread over its central part, 6.75 from
    // either end; a portal 6.5 from the end (a quarter pixel beyond) is
    // followed, one 5.5 from it (a pixel and a quarter beyond) is not.
    let side = |f: f64| f * 45.0;
    let fractions = [0.15, 0.85];
    let widths = [14.0, 14.0];
    let fits_at = |at: f64| fits(&fractions, &[at / 45.0, 0.85], &widths, &[0], 8.0, (0.0, 1.0), false, &side);
    assert!(fits_at(6.5));
    assert!(!fits_at(5.5));
}
#[test]
fn aligned_ports_keep_half_the_central_margin_of_a_short_side() {
    // A 4-long side (a thin trapezoid's bottom): a pixel of slack would eat
    // its whole central margin (0.15 of the side, 0.6 px), and its end
    // could follow a line to the corner, past the outline's flat part.
    // The slack gives way by half the margin at most: 0.075 to 0.925.
    let side = |f: f64| f * 4.0;
    let fits_at = |f: f64| fits(&[0.5], &[f], &[3.8], &[0], 8.0, (0.0, 1.0), false, &side);
    assert!(fits_at(0.9));
    assert!(!fits_at(0.97));
    assert!(!fits_at(0.05));
}
#[test]
fn aligned_ports_leave_shared_ports_alone() {
    // Interleaved roles share one port per role: [a, b, a, b].
    let side = |f: f64| f * 80.0;
    let fractions = [0.15, 0.85, 0.15, 0.85];
    let widths = [8.0; 4];
    let proposed = [0.2, 0.4, 0.6, 0.8];
    assert!(!fits(&fractions, &proposed, &widths, &[0, 1, 2, 3], 8.0, (0.0, 1.0), false, &side));
    // Adjacent shared ports too.
    let fractions = [0.15, 0.15, 0.85];
    assert!(!fits(&fractions, &[0.2, 0.5, 0.8], &[8.0; 3], &[0, 1, 2], 8.0, (0.0, 1.0), false, &side));
}
#[test]
fn crowded_sides_merge_compatible_neighbours_within_capacity() {
    let arrow = Marker {
        length: 10.0,
        width: 8.0,
        stacks: false,
    };
    let target = PortSpec {
        source: false,
        marker: arrow,
        joined: false,
    };
    // 0.7 * 80 / (4 + 8) fits five distinct ports.
    assert_eq!(allocate(&[target; 5], 80.0, 8.0), fractions(5));
    // Twelve arrivals keep distinct, crowded ports: 11 * 4 fits 0.9 * 80.
    let crowded = allocate(&[target; 12], 80.0, 8.0);
    assert!(crowded.windows(2).all(|w| (w[1] - w[0]) * 80.0 >= 4.0 - 1e-9));
    // Thirty do not (29 * 4 > 72): compatible neighbours share ports.
    let merged = allocate(&[target; 30], 80.0, 8.0);
    let distinct: std::collections::BTreeSet<_> = merged.iter().map(|f| (f * 1e6) as i64).collect();
    assert!(distinct.len() <= 5);
    assert!(merged.windows(2).all(|w| w[0] <= w[1]));
    // Different roles never share a port.
    let source = PortSpec {
        source: true,
        marker: Marker::default(),
        joined: false,
    };
    let mixed = allocate(&[source, target, target, target, target, target, target], 80.0, 8.0);
    assert_ne!(mixed[0], mixed[1]);
    // Departures carry no arrowhead: three departures, two arrivals and
    // three departures need 8 + 8 + 12 + 12 + 12 + 8 + 8 = 68 of the
    // central 0.7 * 100 = 70, so they keep distinct ports although the
    // widest marker's pitch (12) would fit only six. Next to an arrival
    // a line keeps outside its arrowhead's envelope (4 + 8).
    let side = [source, source, source, target, target, source, source, source];
    let slots = allocate(&side, 100.0, 8.0);
    assert!(slots.windows(2).all(|w| w[1] > w[0]), "{slots:?}");
    let gaps: Vec<f64> = slots.windows(2).map(|w| (w[1] - w[0]) * 100.0).collect();
    for (gap, need) in gaps.iter().zip([8.0, 8.0, 12.0, 12.0, 12.0, 8.0, 8.0]) {
        assert!(*gap >= need - 1e-9, "{gaps:?}");
    }
    // review-token-exchange's backend: 8 + 12 + 12 + 12 = 44 exceeds the
    // central 0.7 * 57; a side with both roles uses 0.9 * 57 instead.
    let backend = [source, source, target, target, source];
    let slots = allocate(&backend, 57.0, 8.0);
    assert!(slots.windows(2).all(|w| w[1] > w[0]), "{slots:?}");
    // Fuzz seed 21: a 6.4-long side holding a loop with a 3.6-wide
    // arrowhead between markerless ends packs nothing tightly; even
    // slots would bring the neighbours' lines into the arrowhead.
    let plain = PortSpec {
        source: true,
        marker: Marker::default(),
        joined: false,
    };
    let departure = PortSpec { joined: true, ..plain };
    let arrival = PortSpec {
        source: false,
        marker: Marker {
            length: 10.6,
            width: 3.6,
            stacks: false,
        },
        joined: false,
    };
    let side = [plain, plain, departure, arrival, plain, plain, plain];
    let slots = allocate(&side, 6.4, 8.0);
    let gaps: Vec<f64> = slots.windows(2).map(|w| (w[1] - w[0]) * 6.4).collect();
    let line = |i: usize| slots[i] * 6.4;
    assert!([0, 1, 4, 5, 6].iter().all(|&i| (line(i) - line(3)).abs() >= 1.8 - 1e-9), "{gaps:?}");
    assert!(gaps.iter().all(|&gap| gap > 0.0), "{gaps:?}");
    // On 3.9 the arrowhead's neighbours (3.6 apart) exceed 0.9 of the
    // side: the packing takes 0.95 of it, never its ends (a corner or
    // a tangent point).
    let slots = allocate(&side, 3.9, 8.0);
    let line = |i: usize| slots[i] * 3.9;
    assert!([0, 1, 4, 5, 6].iter().all(|&i| (line(i) - line(3)).abs() >= 1.8 - 1e-9), "{slots:?}");
    assert!(slots[0] >= 0.025 - 1e-9 && slots[6] <= 0.975 + 1e-9, "{slots:?}");
    // Ends of one role spread that far only crowded: two plain lines
    // stay half a clearance apart.
    let plain = [source; 6];
    let slots = allocate(&plain, 50.0, 8.0);
    assert!(slots.windows(2).all(|w| (w[1] - w[0]) * 50.0 >= 4.0 - 1e-9), "{slots:?}");
}

/// `FitState::fits` decides as `fits` on the whole side, for random sides
/// and proposals (distinct and crowded sides, moved ends inside and outside
/// the bounds, one or several moved).
#[test]
fn prepared_fit_checks_decide_as_the_whole_side() {
    use super::sides::FitState;
    // A small deterministic generator (xorshift).
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let side = |f: f64| f * 120.0;
    let (mut agree, mut fit) = (0, 0);
    for case in 0..4000 {
        let n = 1 + (next() * 9.0) as usize;
        let mut fractions: Vec<f64> = (0..n).map(|_| next()).collect();
        fractions.sort_by(f64::total_cmp);
        if case % 7 == 0 && n > 1 {
            fractions[1] = fractions[0];
        }
        let widths: Vec<f64> = (0..n).map(|_| if next() < 0.5 { 0.0 } else { next() * 30.0 }).collect();
        let span = (next() * 0.2, 0.8 + next() * 0.2);
        let clearance = 2.0 + next() * 10.0;
        let pointed = next() < 0.3;
        let state = FitState::of(fractions.clone(), widths.clone(), clearance, span, pointed, &side);
        let count = 1 + (next() * n.min(3) as f64) as usize;
        let mut slots: Vec<usize> = (0..count).map(|_| (next() * n as f64) as usize).collect();
        slots.sort_unstable();
        slots.dedup();
        let moved: Vec<(usize, f64)> = slots
            .iter()
            .map(|&k| {
                let shift = (next() - 0.5) * 0.3;
                (k, fractions[k] + shift)
            })
            .collect();
        let mut proposed = fractions.clone();
        for &(k, f) in &moved {
            proposed[k] = f;
        }
        let whole = fits(&fractions, &proposed, &widths, &slots, clearance, span, pointed, &side);
        assert_eq!(
            state.fits(&moved, clearance, &side),
            whole,
            "case {case}: {fractions:?} {widths:?} {moved:?}"
        );
        agree += 1;
        fit += usize::from(whole);
    }
    // Both verdicts occur.
    assert!(fit > 100 && fit < agree - 100, "{fit} of {agree}");
}

#[test]
fn pointed_sides_reach_out_at_a_corner_or_slant() {
    use super::sides::pointed;
    let r = Rect::new(10.0, 20.0, 200.0, 100.0);
    let all = [Side::Top, Side::Right, Side::Bottom, Side::Left];
    let polygon = |v: &[(f64, f64)]| Shape::Polygon(v.iter().map(|&(x, y)| Point::new(x, y)).collect());
    for side in all {
        assert!(pointed(&Shape::Diamond, r, side), "{side:?}");
        assert!(!pointed(&Shape::Rectangle, r, side), "{side:?}");
        assert!(!pointed(&Shape::Ellipse, r, side), "{side:?}");
    }
    // A tip between any fixed samples still counts.
    let kite = polygon(&[(0.5, 0.0), (1.0, 0.41), (0.5, 1.0), (0.0, 0.5)]);
    assert!(pointed(&kite, r, Side::Right));
    // A hexagon: pointed left and right, flat top and bottom.
    let hexagon = polygon(&[(0.2, 0.0), (0.8, 0.0), (1.0, 0.5), (0.8, 1.0), (0.2, 1.0), (0.0, 0.5)]);
    assert!(pointed(&hexagon, r, Side::Left) && pointed(&hexagon, r, Side::Right));
    assert!(!pointed(&hexagon, r, Side::Top) && !pointed(&hexagon, r, Side::Bottom));
    // A stadium's measured cap bends too little between 0.4 and 0.6.
    let cap: Vec<(f64, f64)> = (0..=8)
        .map(|k| {
            let a = std::f64::consts::PI * (f64::from(k) / 8.0 - 0.5);
            (0.75 + 0.25 * libm::cos(a), 0.5 + 0.5 * libm::sin(a))
        })
        .chain([(0.25, 1.0), (0.0, 0.5), (0.25, 0.0)])
        .collect();
    assert!(!pointed(&polygon(&cap), r, Side::Right));
}
#[test]
fn stacking_markers_pack_a_quarter_clearance_apart() {
    use super::ports::{packed_gap, packs};
    assert_eq!(packed_gap(8.0), 2.0);
    let arrow = Marker {
        length: 14.5,
        width: 14.0,
        stacks: true,
    };
    let hollow = Marker { stacks: false, ..arrow };
    assert!(packs(&arrow) && packs(&Marker::default()) && !packs(&hollow));
    assert_eq!(pitch([&arrow, &arrow, &Marker::default()], 8.0), 2.0);
    assert_eq!(pitch([&hollow], 8.0), 7.0);
    // A mixed pair takes half the wider marker, whichever stacks.
    let small = Marker {
        length: 5.0,
        width: 5.0,
        stacks: false,
    };
    assert_eq!(pitch([&arrow, &small], 8.0), 7.0);
    assert_eq!(pitch([&small], 8.0), 4.0);
    let spec = |marker| PortSpec {
        source: false,
        marker,
        joined: false,
    };
    // Thirty stacking arrivals keep distinct ports on an 80-long side
    // (29 * 2 fits 0.9 * 80) where hollow markers merge.
    let packed = allocate(&[spec(arrow); 30], 80.0, 8.0);
    assert!(packed.windows(2).all(|w| (w[1] - w[0]) * 80.0 >= 2.0 - 1e-9), "{packed:?}");
    assert!(packed.windows(2).any(|w| (w[1] - w[0]) * 80.0 < 7.0), "arrowheads overlap: {packed:?}");
    let merged = allocate(&[spec(hollow); 30], 80.0, 8.0);
    assert!(merged.windows(2).any(|w| w[0] == w[1]), "{merged:?}");
    // A stacking end beside a hollow one keeps the hollow one's pitch.
    let mixed = [spec(arrow), spec(arrow), spec(hollow), spec(arrow), spec(arrow)];
    let gaps: Vec<f64> = allocate(&mixed, 16.0, 8.0).windows(2).map(|w| (w[1] - w[0]) * 16.0).collect();
    assert!(gaps[1] >= 7.0 - 1e-9 && gaps[2] >= 7.0 - 1e-9, "{gaps:?}");
    // A 14-wide stacking head beside a 5-wide hollow marker: the pair keeps
    // half the head (7), not the hollow marker's pitch (4). Four heads on
    // either side pack 2 apart; the packing (6 * 2 + 2 * 7 = 26) just fits
    // 0.9 of a 29-long side, so the spread barely scales the gaps.
    let small = Marker { width: 5.0, ..hollow };
    let mut row = vec![spec(arrow); 4];
    row.push(spec(small));
    row.extend([spec(arrow); 4]);
    let tight = allocate(&row, 29.0, 8.0);
    let gaps: Vec<f64> = tight.windows(2).map(|w| (w[1] - w[0]) * 29.0).collect();
    assert!(gaps[3] >= 7.0 - 1e-9 && gaps[4] >= 7.0 - 1e-9, "{gaps:?}");
    assert!(gaps[0] < 2.1, "the heads pack: {gaps:?}");
    // Packed ends spread over 0.9 of the side, gaps in proportion.
    let slots = allocate(&[spec(arrow); 10], 48.0, 8.0);
    assert!((slots[0] - 0.05).abs() < 1e-9 && (slots[9] - 0.95).abs() < 1e-9, "{slots:?}");
}
#[test]
fn a_packed_envelope_narrows_each_half_to_its_neighbour() {
    // A 14-wide marker below a top-side dock at x 50, neighbours 2 apart.
    let envelope = Rect::new(43.0, 10.0, 14.0, 14.5);
    let dock = Point::new(50.0, 10.0);
    let narrowed = packed_envelope(envelope, dock, [48.0, 50.0, 52.0, 54.0], true);
    assert_eq!((narrowed.x, narrowed.width), (49.0, 2.0));
    assert_eq!((narrowed.y, narrowed.height), (envelope.y, envelope.height));
    // The outermost marker narrows only toward its neighbour; its free half
    // keeps its whole reach.
    let outer = packed_envelope(envelope, dock, [52.0, 54.0], true);
    assert_eq!((outer.x, outer.width), (43.0, 8.0));
    let outer = packed_envelope(envelope, dock, [46.0], true);
    assert_eq!((outer.x, outer.width), (48.0, 9.0));
    // A neighbour at half the width or beyond keeps the whole envelope.
    assert_eq!(packed_envelope(envelope, dock, [43.0, 57.0], true), envelope);
    // A left or right side narrows across y.
    let side = Rect::new(10.0, 43.0, 14.5, 14.0);
    let narrowed = packed_envelope(side, dock_y(), [46.0, 54.0], false);
    assert_eq!((narrowed.y, narrowed.height), (48.0, 4.0));
}
fn dock_y() -> Point {
    Point::new(10.0, 50.0)
}
#[test]
fn mixed_sides_keep_each_pair_its_pitch() {
    // Random sides of stacking heads, hollow markers and bare ends, long
    // enough to pack: every neighbour pair keeps its pair's `pitch`
    // (a loop's own two ends half a clearance where they do not both pack).
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    for _ in 0..500 {
        let count = 2 + next(30) as usize;
        let mut specs: Vec<PortSpec> = (0..count)
            .map(|_| {
                let width = [0.0, 5.0, 10.0, 14.0, 18.0][next(5) as usize];
                PortSpec {
                    source: next(2) == 0,
                    marker: Marker {
                        length: 10.0,
                        width,
                        stacks: next(2) == 0,
                    },
                    joined: false,
                }
            })
            .collect();
        for spec in &mut specs[..count - 1] {
            if next(8) == 0 {
                spec.joined = true;
            }
        }
        let need = |a: &PortSpec, b: &PortSpec| {
            if a.joined && !(super::ports::packs(&a.marker) && super::ports::packs(&b.marker)) {
                4.0
            } else {
                pitch([&a.marker, &b.marker], 8.0)
            }
        };
        let total: f64 = specs.windows(2).map(|w| need(&w[0], &w[1])).sum();
        let length = total / 0.9 + next(40) as f64;
        let slots = allocate(&specs, length, 8.0);
        for (k, w) in slots.windows(2).enumerate() {
            let gap = (w[1] - w[0]) * length;
            assert!(gap >= need(&specs[k], &specs[k + 1]) - 1e-9, "pair {k} of {specs:?}: {gap} on {length}");
        }
    }
}

/// A border end and a member's end facing each other across a gap shorter
/// than their stubs: the shorter stub ends where the longer one does, so
/// the route runs straight (a grid group's padding).
#[test]
fn facing_stubs_meet_instead_of_crossing() {
    let end = |point: Point, stub: Point| End {
        dock: Dock { point, stub },
        side: Side::Right,
        item: None,
    };
    let (edge, scope) = (EdgeId(0), ScopeId(1));
    let mut ends = BTreeMap::from([
        ((edge, scope, true), end(Point::new(264.0, 120.0), Point::new(248.0, 120.0))),
        ((edge, scope, false), end(Point::new(220.0, 120.0), Point::new(250.5, 120.0))),
    ]);
    meet_facing_stubs(&mut ends, 8.0);
    assert_eq!(ends[&(edge, scope, true)].dock.stub, Point::new(250.5, 120.0));
    assert_eq!(ends[&(edge, scope, false)].dock.stub, Point::new(250.5, 120.0));
    // Stubs that fit stay as they are.
    let mut apart = BTreeMap::from([
        ((edge, scope, true), end(Point::new(264.0, 120.0), Point::new(248.0, 120.0))),
        ((edge, scope, false), end(Point::new(200.0, 120.0), Point::new(230.5, 120.0))),
    ]);
    meet_facing_stubs(&mut apart, 8.0);
    assert_eq!(apart[&(edge, scope, true)].dock.stub, Point::new(248.0, 120.0));
    let mut offset = BTreeMap::from([
        ((edge, scope, true), end(Point::new(264.0, 120.0), Point::new(248.0, 120.0))),
        ((edge, scope, false), end(Point::new(220.0, 100.0), Point::new(250.5, 100.0))),
    ]);
    // Ends off one line meet along the axis, each stub on its own line
    // (jdi #107: a border portal 0.25 off its member's dock).
    meet_facing_stubs(&mut offset, 8.0);
    assert_eq!(offset[&(edge, scope, true)].dock.stub, Point::new(250.5, 120.0));
    assert_eq!(offset[&(edge, scope, false)].dock.stub, Point::new(250.5, 100.0));
    // Across a jog the shorter stub gives up at most a clearance.
    let mut deep = BTreeMap::from([
        ((edge, scope, true), end(Point::new(264.0, 120.0), Point::new(248.0, 120.0))),
        ((edge, scope, false), end(Point::new(220.0, 100.0), Point::new(258.0, 100.0))),
    ]);
    meet_facing_stubs(&mut deep, 8.0);
    assert_eq!(deep[&(edge, scope, true)].dock.stub, Point::new(248.0, 120.0));
    // Ends that do not face each other (the other end behind) stay.
    let mut behind = BTreeMap::from([
        ((edge, scope, true), end(Point::new(264.0, 120.0), Point::new(248.0, 120.0))),
        ((edge, scope, false), end(Point::new(270.0, 100.0), Point::new(300.5, 100.0))),
    ]);
    meet_facing_stubs(&mut behind, 8.0);
    assert_eq!(behind[&(edge, scope, true)].dock.stub, Point::new(248.0, 120.0));
}

/// Ends of two connectors facing each other on one line, their stubs
/// overlapping (flat ends across a tight node gap): both stubs give up to a
/// clearance each, so their tips stand a clearance apart; ends of one
/// connector are left to `meet_facing_stubs`.
#[test]
fn facing_stubs_of_two_connectors_part() {
    let end = |point: Point, stub: Point| End {
        dock: Dock { point, stub },
        side: Side::Right,
        item: None,
    };
    let scope = ScopeId(0);
    let (a, b) = ((EdgeId(1), scope, false), (EdgeId(2), scope, true));
    // Docks 26 apart, stubs 16 each (two clearances of 8, no marker).
    let mut ends = BTreeMap::from([
        (a, end(Point::new(68.0, 39.0), Point::new(84.0, 39.0))),
        (b, end(Point::new(94.0, 39.0), Point::new(78.0, 39.0))),
    ]);
    part_facing_stubs(&mut ends, 8.0);
    assert_eq!(ends[&a].dock.stub, Point::new(77.0, 39.0));
    assert_eq!(ends[&b].dock.stub, Point::new(85.0, 39.0));
    // A line that differs in its last bits is one line (jdi #30).
    let y = 39.0 + 4.0 * f64::EPSILON * 39.0;
    let mut noisy = BTreeMap::from([
        (a, end(Point::new(68.0, y), Point::new(84.0, y))),
        (b, end(Point::new(94.0, 39.0), Point::new(78.0, 39.0))),
    ]);
    part_facing_stubs(&mut noisy, 8.0);
    assert_eq!(noisy[&a].dock.stub, Point::new(77.0, y));
    // Without the room for a clearance between them, or as one
    // connector's ends, they stay.
    let tight = BTreeMap::from([
        (a, end(Point::new(68.0, 39.0), Point::new(84.0, 39.0))),
        (b, end(Point::new(90.0, 39.0), Point::new(74.0, 39.0))),
    ]);
    let mut parted = tight.clone();
    part_facing_stubs(&mut parted, 8.0);
    assert_eq!(parted[&a].dock.stub, tight[&a].dock.stub);
    let own = (EdgeId(1), scope, true);
    let mut one = BTreeMap::from([
        (a, end(Point::new(68.0, 39.0), Point::new(84.0, 39.0))),
        (own, end(Point::new(94.0, 39.0), Point::new(78.0, 39.0))),
    ]);
    part_facing_stubs(&mut one, 8.0);
    assert_eq!(one[&a].dock.stub, Point::new(84.0, 39.0));
}

#[test]
fn remembered_diagonals_are_the_searched_ones() {
    let memo = Diagonals::default();
    let hexagon = Shape::Polygon(
        [(0.2, 0.0), (0.8, 0.0), (1.0, 0.5), (0.8, 1.0), (0.2, 1.0), (0.0, 0.5)]
            .map(|(x, y)| Point::new(x, y))
            .to_vec(),
    );
    let boxes = [Rect::new(0.0, 0.0, 120.0, 40.0), Rect::new(13.5, -7.25, 120.0, 40.0)];
    for _ in 0..2 {
        for shape in [Shape::Diamond, Shape::Ellipse, hexagon.clone()] {
            for r in boxes {
                for (v, h) in [(Side::Top, Side::Left), (Side::Bottom, Side::Right)] {
                    let (a, b) = (memo.get(&shape, r, v, h), sides::diagonal(&shape, r, v, h));
                    assert_eq!((a.0.to_bits(), a.1.to_bits()), (b.0.to_bits(), b.1.to_bits()), "{shape:?} {r:?}");
                }
            }
        }
    }
}

#[test]
fn a_place_on_the_title_holes_edge_keeps_its_side_at_every_scale() {
    // A 100-long top side, the title's hole 40..60: the middle of the axis
    // is the hole's near edge, which rounding must not push past the hole
    // (a uniformly scaled group would dock on the title's other side).
    let mut moved = vec![];
    for k in 1..400 {
        let s = k as f64 / 37.0;
        let axis = PortAxis::new(100.0 * s, Some((40.0 * s, 60.0 * s)));
        if (axis.to_real(0.5) - 0.4).abs() > 1e-9 {
            moved.push(s);
        }
    }
    assert!(moved.is_empty(), "{moved:?}");
}

/// Loops on one side nest around a labeled one (its departure first, its
/// arrival last); a connector tied with them keeps its slot, and a side
/// without a labeled loop, or with two, keeps its order.
#[test]
fn loops_nest_around_a_labeled_one() {
    let e = |id, source| (0.5, EdgeId(id), source);
    let labeled = |e: EdgeId| e == EdgeId(2);
    let mut side = vec![e(1, true), e(1, false), e(9, false), e(2, true), e(2, false), e(3, true), e(3, false)];
    nest_loops(&mut side, |p| p.0, |p| (p.1, p.2), labeled);
    let order: Vec<_> = side.iter().map(|p| (p.1.0, p.2)).collect();
    assert_eq!(order, [(2, true), (1, true), (9, false), (1, false), (3, true), (3, false), (2, false)]);
    let plain = vec![e(1, true), e(1, false), e(3, true), e(3, false)];
    let mut same = plain.clone();
    nest_loops(&mut same, |p| p.0, |p| (p.1, p.2), labeled);
    assert_eq!(same, plain);
    let two = |e: EdgeId| e == EdgeId(1) || e == EdgeId(3);
    let mut same = plain.clone();
    nest_loops(&mut same, |p| p.0, |p| (p.1, p.2), two);
    assert_eq!(same, plain);
}

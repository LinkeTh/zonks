use super::*;

fn full(extents: &[(f64, f64)]) -> Vec<Outline> {
    extents.iter().map(|&(w, h)| Outline::full(w, h)).collect()
}

fn rects(extents: &[(f64, f64)], positions: &[(f64, f64)]) -> Vec<Rect> {
    extents.iter().zip(positions).map(|(&(w, h), &(x, y))| Rect::new(x, y, w, h)).collect()
}

#[test]
fn packed_components_keep_their_spacing() {
    let extents: Vec<(f64, f64)> = (0..60)
        .map(|i| {
            let i = f64::from(i);
            (20.25 + (i * 37.3) % 90.0, 10.125 + (i * 53.7) % 70.0)
        })
        .collect();
    for (across_gap, along_gap) in [(48.0, 48.0), (61.5, 23.25), (23.25, 61.5)] {
        let placed = rects(&extents, &pack(&full(&extents), across_gap, along_gap));
        for (i, a) in placed.iter().enumerate() {
            assert!(a.x >= 0.0 && a.y >= 0.0);
            for b in &placed[i + 1..] {
                let across = (b.x - a.right()).max(a.x - b.right());
                let along = (b.y - a.bottom()).max(a.y - b.bottom());
                assert!(
                    across >= across_gap - 1e-6 || along >= along_gap - 1e-6,
                    "{across_gap} {along_gap}: {a:?} {b:?}"
                );
            }
        }
    }
}

#[test]
fn the_largest_component_comes_first_and_ties_keep_declaration_order() {
    let extents = [(10.0, 10.0), (100.0, 50.0), (10.0, 10.0)];
    let positions = pack(&full(&extents), 4.0, 4.0);
    assert_eq!(positions[1], (0.0, 0.0));
    // The equal small ones follow in declaration order: the first beside
    // it at the start of the flow, the next after that one, inside the
    // packing rather than widening it.
    assert_eq!(positions[0], (104.0, 0.0));
    assert_eq!(positions[2], (104.0, 14.0));
}

#[test]
fn rows_wrap_past_the_widest_cheap_aspect() {
    // Sixteen squares in one row would be 16:1 across; the packing wraps
    // into rows instead of growing past MAX_ASPECT.
    let extents = vec![(10.0, 10.0); 64];
    let placed = rects(&extents, &pack(&full(&extents), 0.0, 0.0));
    let across = placed.iter().map(|r| r.right()).fold(0.0, f64::max);
    let along = placed.iter().map(|r| r.bottom()).fold(0.0, f64::max);
    assert!(across / along <= MAX_ASPECT && across / along >= MIN_ASPECT, "{across} x {along}");
    assert!(across * along <= 64.0 * 100.0 * 1.25, "{across} x {along}");
}

#[test]
fn the_cost_is_the_area_within_the_cheap_aspects() {
    assert_eq!(packing_cost(32.0, 10.0), 320.0);
    // Narrower than 1.6:1 costs as if 1.6 times as wide.
    assert_eq!(packing_cost(10.0, 10.0), 160.0);
    // Wider than 16:1 costs as if a sixteenth of its width long.
    assert_eq!(packing_cost(320.0, 10.0), 320.0 * 20.0);
    assert_eq!(packing_cost(640.0, 10.0), 640.0 * 40.0);
}

/// The straightforward search a filling `pack_counted` must agree with:
/// every corner of every placed component's bounds and bands scored and
/// tried in order against every placed band.
fn reference_pack(outlines: &[Outline], across_gap: f64, along_gap: f64) -> Vec<(f64, f64)> {
    let extents: Vec<_> = outlines.iter().map(|o| o.extent).collect();
    let mut order: Vec<usize> = (0..extents.len()).collect();
    order.sort_by(|&a, &b| {
        let area = |i: usize| extents[i].0 * extents[i].1;
        area(b).total_cmp(&area(a)).then(a.cmp(&b))
    });
    let padded = |r: Rect| Rect::new(r.x - across_gap / 2.0, r.y - along_gap / 2.0, r.width + across_gap, r.height + along_gap);
    let mut positions = vec![(0.0, 0.0); extents.len()];
    let mut placed: Vec<Rect> = vec![];
    let mut cornered: Vec<Rect> = vec![];
    let (mut across_end, mut along_end) = (0.0f64, 0.0f64);
    for i in order {
        let (w, h) = extents[i];
        let mut candidates = vec![(0.0, 0.0)];
        for r in &cornered {
            candidates.push((r.right() + across_gap, r.y));
            candidates.push((r.x, r.bottom() + along_gap));
        }
        let mut scored: Vec<(f64, f64, f64, f64)> = candidates
            .into_iter()
            .map(|(x, y)| {
                let (across, along) = (across_end.max(x + w), along_end.max(y + h));
                (packing_cost(across, along), across * along, x, y)
            })
            .collect();
        scored.sort_by(|a, b| {
            (a.0.total_cmp(&b.0))
                .then(a.1.total_cmp(&b.1))
                .then(a.3.total_cmp(&b.3))
                .then(a.2.total_cmp(&b.2))
        });
        let &(_, _, x, y) = scored
            .iter()
            .find(|&&(_, _, x, y)| {
                let r = padded(Rect::new(x, y, w, h));
                !placed.iter().any(|p| padded(*p).overlaps(r))
            })
            .unwrap();
        cornered.push(Rect::new(x, y, w, h));
        for b in &outlines[i].bands {
            let band = Rect::new(x + b.x, y + b.y, b.width, b.height);
            placed.push(band);
            cornered.push(band);
        }
        positions[i] = (x, y);
        across_end = across_end.max(x + w);
        along_end = along_end.max(y + h);
    }
    positions
}

#[test]
fn the_indexed_search_places_as_the_straightforward_one() {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % below
    };
    for case in 0..200 {
        let n = 1 + next(80) as usize;
        let extents: Vec<(f64, f64)> = (0..n)
            .map(|_| {
                // Repeated sizes (ties) as well as fractional ones.
                let w = if next(3) == 0 { 40.0 } else { 5.0 + next(4000) as f64 / 16.0 };
                let h = if next(3) == 0 { 30.0 } else { 5.0 + next(3000) as f64 / 16.0 };
                (w, h)
            })
            .collect();
        let mut extents = extents;
        if case % 5 == 0 && n > 2 {
            // Mixed sizes: two long thin components among small ones.
            extents[0] = (1_000_000.0, 1.0);
            extents[1] = (1.0, 1_000_000.0);
        }
        // Some staircases: a narrower first band, offset across.
        let outlines: Vec<Outline> = extents
            .iter()
            .map(|&(w, h)| {
                if next(3) > 0 {
                    return Outline::full(w, h);
                }
                let cut = h * (1 + next(3)) as f64 / 4.0;
                let width = w * (1 + next(3)) as f64 / 4.0;
                let offset = (w - width) * next(3) as f64 / 2.0;
                Outline {
                    extent: (w, h),
                    bands: vec![Rect::new(offset, 0.0, width, cut), Rect::new(0.0, cut, w, h - cut)],
                }
            })
            .collect();
        let gaps = [(48.0, 48.0), (48.0, 98.0), (61.5, 23.25), (0.0, 0.0), (0.0, 50.0)][case % 5];
        assert_eq!(
            pack_counted(&outlines, gaps.0, gaps.1, true, &mut PackWork::default()),
            reference_pack(&outlines, gaps.0, gaps.1),
            "case {case}"
        );
    }
}

/// Mixed sizes without component spacing: the collision tests stay near
/// linear (two long thin components once made the grid's cells huge and
/// crowded, and a zero-size probe kept every used corner).
#[test]
fn mixed_sizes_without_spacing_keep_the_collision_work_near_linear() {
    let n = 2000;
    let mut extents = vec![(40.0, 30.0); n];
    extents[0] = (1_000_000.0, 1.0);
    extents[1] = (1.0, 1_000_000.0);
    let mut work = PackWork::default();
    pack_counted(&full(&extents), 0.0, 0.0, true, &mut work);
    assert!(work.tests <= 20 * n, "{work:?}");
    // Each placement scores the open corners once.
    assert!(work.corners <= n * (n + 1) / 2, "{work:?}");
}

#[test]
fn small_components_fill_the_free_space_beside_narrower_bands() {
    // A staircase: a narrow first band over a wide second one. The small
    // component sits beside the narrow band, inside the bounding box.
    let stair = Outline {
        extent: (100.0, 100.0),
        bands: vec![Rect::new(0.0, 0.0, 30.0, 50.0), Rect::new(0.0, 50.0, 100.0, 50.0)],
    };
    let positions = pack(&[stair, Outline::full(20.0, 20.0)], 10.0, 10.0);
    assert_eq!(positions[1], (40.0, 0.0));
}

#[test]
fn small_components_fill_a_narrow_packing_before_widening_it() {
    // Beside a tall component (narrower than MIN_ASPECT, so widening is
    // free), small ones stack within its length instead of lining up at
    // the start of the flow.
    let mut extents = vec![(100.0, 1000.0)];
    extents.extend([(20.0, 20.0); 4]);
    let positions = pack(&full(&extents), 10.0, 10.0);
    for (k, p) in positions[1..].iter().enumerate() {
        assert_eq!(*p, (110.0, 30.0 * k as f64), "{k}");
    }
}

#[test]
fn a_greedy_filling_never_ends_costlier_than_the_plain_packing() {
    // Filling the two medium boxes in above one another leaves the tall
    // one no room: the plain packing (400 x 416) wins over the filled one.
    let outlines = full(&[(256.0, 56.0), (96.0, 156.0), (96.0, 156.0), (96.0, 416.0)]);
    let bounds = |positions: &[(f64, f64)]| {
        positions
            .iter()
            .zip(&outlines)
            .fold((0.0f64, 0.0f64), |(a, l), (&(x, y), o)| (a.max(x + o.extent.0), l.max(y + o.extent.1)))
    };
    let filled = pack_counted(&outlines, 48.0, 98.0, true, &mut PackWork::default());
    let (across, along) = bounds(&pack(&outlines, 48.0, 98.0));
    let (filled_across, filled_along) = bounds(&filled);
    assert!(
        across * along < filled_across * filled_along,
        "{across} x {along}, filled {filled_across} x {filled_along}"
    );
    assert_eq!((across, along), (400.0, 416.0));
}

#[test]
fn a_greedy_filling_never_ends_larger_than_the_plain_packing() {
    // The filling ends cheaper by its aspect but larger (1644 x 876 against
    // 1308 x 988): the plain packing is taken.
    let outlines = full(&[(596.0, 36.0), (356.0, 856.0), (96.0, 296.0), (596.0, 876.0), (116.0, 276.0)]);
    let area = |positions: &[(f64, f64)]| {
        let (a, l) = positions
            .iter()
            .zip(&outlines)
            .fold((0.0f64, 0.0f64), |(a, l), (&(x, y), o)| (a.max(x + o.extent.0), l.max(y + o.extent.1)));
        a * l
    };
    let boxes = full(&outlines.iter().map(|o| o.extent).collect::<Vec<_>>());
    let plain = pack_counted(&boxes, 48.0, 98.0, false, &mut PackWork::default());
    assert!(area(&pack(&outlines, 48.0, 98.0)) <= area(&plain));
}

#[test]
fn many_banded_components_keep_the_corner_work_bounded() {
    // Staircases of 64 bands each.
    let n = 300;
    let stair = Outline {
        extent: (640.0, 640.0),
        bands: (0..64)
            .map(|k| Rect::new(0.0, 10.0 * f64::from(k), 10.0 * f64::from(k + 1), 10.0))
            .collect(),
    };
    let mut work = PackWork::default();
    pack_counted(&vec![stair; n], 48.0, 98.0, true, &mut work);
    assert!(work.corners <= 200 * n, "{work:?}");
}

/// A scene of one node at `bounds` and a vertical route through `route`.
fn scene(bounds: Rect, route: [Point; 2]) -> LayoutScene {
    LayoutScene {
        nodes: vec![NodePlacement {
            id: NodeId(0),
            bounds,
            outline: bounds,
            rank: 0,
            order: 0,
        }],
        edges: vec![EdgeRoute {
            id: EdgeId(0),
            points: route.to_vec(),
            source_marker: None,
            target_marker: None,
        }],
        bounds: Rect::new(0.0, 0.0, 400.0, 300.0),
        ..Default::default()
    }
}

#[test]
fn outlines_are_measured_from_where_the_flow_starts() {
    // A node in the scene's top left corner and a route down its right
    // side; the clearance is zero, bands are 100 long.
    let s = scene(Rect::new(0.0, 0.0, 100.0, 50.0), [Point::new(400.0, 0.0), Point::new(400.0, 300.0)]);
    for (direction, extent, bands) in [
        (
            Direction::Down,
            (400.0, 300.0),
            vec![Rect::new(0.0, 0.0, 400.0, 100.0), Rect::new(400.0, 100.0, 0.0, 200.0)],
        ),
        (
            Direction::Up,
            (400.0, 300.0),
            vec![Rect::new(400.0, 0.0, 0.0, 200.0), Rect::new(0.0, 200.0, 400.0, 100.0)],
        ),
        (
            Direction::Right,
            (300.0, 400.0),
            vec![Rect::new(0.0, 0.0, 50.0, 200.0), Rect::new(0.0, 300.0, 300.0, 100.0)],
        ),
        (
            Direction::Left,
            (300.0, 400.0),
            vec![Rect::new(0.0, 0.0, 300.0, 100.0), Rect::new(0.0, 300.0, 50.0, 100.0)],
        ),
    ] {
        let options = LayoutOptions {
            direction,
            edge_clearance: 0.0,
            ..Default::default()
        };
        let o = Outline::of(&s, &options, 100.0);
        assert_eq!(o.extent, extent, "{direction:?}");
        assert_eq!(o.bands, bands, "{direction:?}");
    }
}

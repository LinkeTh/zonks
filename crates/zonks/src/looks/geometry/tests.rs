use super::{Subpath, ellipse, fillet, flatten, pixel, push_point, slant};
use std::sync::Arc;
use zonks_flow::meter::{Meter, Stage, scope};

fn square() -> Vec<Subpath> {
    flatten("M0 0H40V20H0Z").unwrap()
}

#[test]
fn flatten_samples_curves_and_closes_rings() {
    let subs = flatten("M0 0L10 0Q20 0 20 10ZM5 5l1 1").unwrap();
    assert_eq!(subs.len(), 2);
    assert!(subs[0].closed && !subs[1].closed);
    assert_eq!(subs[0].points.len(), 2 + 12, "the quadratic is sampled");
    assert_eq!(subs[1].points, vec![(5.0, 5.0), (6.0, 6.0)], "relative commands are absolute");
    assert!(flatten("M0 0 L").is_none());
    // Back at its start without `Z`: a ring all the same.
    let ring = flatten("M0 0L10 0L10 10L0 0").unwrap();
    assert!(ring[0].closed && ring[0].points.len() == 3);
}

#[test]
fn fillet_rounds_each_corner_within_its_segments() {
    let d = fillet(&square(), 11.0);
    assert_eq!(d.matches('C').count(), 4, "{d}");
    // The 20 px sides cap the cut at 10.
    assert!(d.starts_with("M10 0") && d.ends_with('Z'), "{d}");
    // A smooth ellipse has no corner to round.
    assert!(!fillet(&[ellipse(0.0, 0.0, 30.0, 20.0)], 11.0).contains('C'));
}

#[test]
fn pixel_traces_the_enclosed_cells() {
    // Cells whose centres the 40 × 20 rectangle encloses: exactly its own.
    assert_eq!(pixel(&square(), 5.0).unwrap(), "M0 0L40 0L40 20L0 20Z");
    // A ring traces its hole as a second loop.
    let ring = flatten("M0 0H30V30H0ZM10 10V20H20V10Z").unwrap();
    assert_eq!(pixel(&ring, 5.0).unwrap().matches('M').count(), 2);
    // Open strokes step between snapped vertices.
    let open = flatten("M1 1L9 6").unwrap();
    assert_eq!(pixel(&open, 5.0).unwrap(), "M0 0H10V5");
    // Rings under two cells across keep their snapped box: a dot is one
    // cell, a thin bar a row of cells.
    assert_eq!(pixel(&[ellipse(12.0, 12.0, 2.5, 2.5)], 5.0).unwrap(), "M10 10H15V15H10Z");
    assert_eq!(pixel(&flatten("M2 1H60V9H2Z").unwrap(), 5.0).unwrap(), "M0 0H60V10H0Z");
}

#[test]
fn slant_turns_then_shears() {
    let (x, y) = slant((10.0, 10.0), 45.0, 0.0);
    assert!((x - 20.0).abs() < 1e-9 && (y - 10.0).abs() < 1e-9);
    let (x, y) = slant((10.0, 0.0), 0.0, 90.0);
    assert!(x.abs() < 1e-9 && (y - 10.0).abs() < 1e-9);
}

/// The outline of `rings` traced from every cell of their box: slow, and
/// what `pixel` must equal byte for byte.
fn by_cells(rings: &[&[(f64, f64)]], grid: f64) -> String {
    let mut out = String::new();
    let all = rings.iter().flat_map(|r| r.iter());
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for &(x, y) in all {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    // Cell (i, j) spans [i, i + 1] × [j, j + 1] grid units.
    let (i0, i1) = ((x0 / grid).floor() as i64 - 1, (x1 / grid).ceil() as i64 + 1);
    let (j0, j1) = ((y0 / grid).floor() as i64 - 1, (y1 / grid).ceil() as i64 + 1);
    let inside = |px: f64, py: f64| {
        let mut odd = false;
        for ring in rings {
            let mut b = ring.len() - 1;
            for a in 0..ring.len() {
                let ((xa, ya), (xb, yb)) = (ring[a], ring[b]);
                if (ya > py) != (yb > py) && px < xa + (py - ya) * (xb - xa) / (yb - ya) {
                    odd = !odd;
                }
                b = a;
            }
        }
        odd
    };
    let filled = |i: i64, j: i64| i >= i0 && i <= i1 && j >= j0 && j <= j1 && inside((i as f64 + 0.5) * grid, (j as f64 + 0.5) * grid);
    let cells: std::collections::BTreeSet<(i64, i64)> = (i0..=i1)
        .flat_map(|i| (j0..=j1).map(move |j| (i, j)))
        .filter(|&(i, j)| filled(i, j))
        .collect();
    // Directed boundary edges, clockwise around the filled cells (holes run
    // the other way), chained into loops in a fixed order.
    let mut next: std::collections::BTreeMap<(i64, i64), Vec<(i64, i64)>> = std::collections::BTreeMap::new();
    for &(i, j) in &cells {
        let empty = |di: i64, dj: i64| !cells.contains(&(i + di, j + dj));
        let mut edge = |a: (i64, i64), b: (i64, i64)| next.entry(a).or_default().push(b);
        if empty(0, -1) {
            edge((i, j), (i + 1, j));
        }
        if empty(1, 0) {
            edge((i + 1, j), (i + 1, j + 1));
        }
        if empty(0, 1) {
            edge((i + 1, j + 1), (i, j + 1));
        }
        if empty(-1, 0) {
            edge((i, j + 1), (i, j));
        }
    }
    let starts: Vec<(i64, i64)> = next.keys().copied().collect();
    for start in starts {
        while next.get(&start).is_some_and(|v| !v.is_empty()) {
            let mut ring = vec![start];
            let mut at = start;
            while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
                if to == start {
                    break;
                }
                ring.push(to);
                at = to;
            }
            // The staircase's corners only.
            let m = ring.len();
            let corners: Vec<(i64, i64)> = (0..m)
                .filter(|&k| {
                    let (a, p, b) = (ring[(k + m - 1) % m], ring[k], ring[(k + 1) % m]);
                    (p.0 - a.0) * (b.1 - p.1) != (p.1 - a.1) * (b.0 - p.0)
                })
                .map(|k| ring[k])
                .collect();
            if corners.len() > 2 {
                for (k, &(i, j)) in corners.iter().enumerate() {
                    push_point(&mut out, if k == 0 { 'M' } else { 'L' }, (i as f64 * grid, j as f64 * grid));
                }
                out.push('Z');
            }
        }
    }
    out
}

/// Star-shaped, rectangular and self-crossing rings with corners on and off
/// the grid (which touch diagonally, share edges and nest) trace as the cells do.
#[test]
fn pixel_equals_the_trace_of_every_cell() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for case in 0..2000 {
        let subs: Vec<Subpath> = (0..1 + below(3))
            .map(|_| {
                // Halves of a cell hit the cells' centres.
                let mut at = |step: f64| (below(48) as f64 - 24.0) * step;
                let step = [2.5, 5.0, 1.7][case % 3];
                let points = if case % 2 == 0 {
                    let (x0, y0, x1, y1) = (at(step), at(step), at(step), at(step));
                    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                } else {
                    (0..3 + case % 7).map(|_| (at(step), at(step))).collect()
                };
                Subpath { points, closed: true }
            })
            // Smaller rings are drawn as their box.
            .filter(|s| {
                let extent = |v: fn(&(f64, f64)) -> f64| {
                    let (lo, hi) = s.points.iter().map(v).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
                    hi - lo
                };
                extent(|p| p.0) >= 10.0 && extent(|p| p.1) >= 10.0
            })
            .collect();
        if subs.is_empty() {
            continue;
        }
        let rings: Vec<&[(f64, f64)]> = subs.iter().map(|s| s.points.as_slice()).collect();
        assert_eq!(pixel(&subs, 5.0).unwrap(), by_cells(&rings, 5.0), "case {case}: {subs:?}");
    }
}

/// A rectangle's work does not grow with its size, a slanted shape's grows
/// with its rows; both count against the work budget.
#[test]
fn pixel_work_is_metered_by_rows() {
    let traced = |points: Vec<(f64, f64)>, limit: Option<u64>| {
        let meter = Arc::new(Meter::new(limit));
        let subs = [Subpath { points, closed: true }];
        let result = scope(Some(meter.clone()), || pixel(&subs, 5.0));
        (result, meter.spent())
    };
    let rect = |size: f64| vec![(0.0, 0.0), (size, 0.0), (size, size), (0.0, size)];
    let diamond = |size: f64| vec![(0.0, -size), (size, 0.0), (0.0, size), (-size, 0.0)];
    let (small, spent) = traced(rect(100.0), None);
    assert!(small.is_ok() && spent > 0);
    assert_eq!(
        traced(rect(1e9), None),
        (Ok("M0 0L1000000000 0L1000000000 1000000000L0 1000000000Z".into()), spent)
    );
    let (rows_100, rows_1000) = (traced(diamond(250.0), None).1, traced(diamond(2500.0), None).1);
    assert!((8..=10).contains(&(rows_1000 / rows_100)), "{rows_100} {rows_1000}");
    // Out of budget before the rows are computed.
    let (stopped, _) = traced(diamond(1e12), Some(1000));
    assert_eq!(stopped.unwrap_err().stage, Stage::Output);
}

//! The geometry of the looks' rules: path data flattened to point lists,
//! corners filleted, outlines stepped on a grid, points slanted.
use zonks_num::math::{acos, cos, hypot, round, sin, tan};

/// A flattened subpath.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Subpath {
    pub(crate) points: Vec<(f64, f64)>,
    pub(crate) closed: bool,
}

/// Curves are sampled with this many segments.
const CURVE_STEPS: usize = 12;

/// The subpaths of path data `d` (relative commands and arcs included), or
/// `None` for data that does not parse.
pub(crate) fn flatten(d: &str) -> Option<Vec<Subpath>> {
    use svgtypes::SimplePathSegment as S;
    let mut subpaths: Vec<Subpath> = vec![];
    let mut at = (0.0, 0.0);
    for segment in svgtypes::SimplifyingPathParser::from(d) {
        let segment = segment.ok()?;
        if let S::MoveTo { x, y } = segment {
            subpaths.push(Subpath {
                points: vec![(x, y)],
                closed: false,
            });
            at = (x, y);
            continue;
        }
        let current = subpaths.last_mut()?;
        match segment {
            S::MoveTo { .. } => unreachable!("handled above"),
            S::LineTo { x, y } => current.points.push((x, y)),
            S::Quadratic { x1, y1, x, y } => sample(&mut current.points, &[at, (x1, y1), (x, y)]),
            S::CurveTo { x1, y1, x2, y2, x, y } => sample(&mut current.points, &[at, (x1, y1), (x2, y2), (x, y)]),
            S::ClosePath => {
                current.closed = true;
                if let Some(&first) = current.points.first() {
                    at = first;
                }
                continue;
            }
        }
        at = *current.points.last()?;
    }
    for sub in &mut subpaths {
        // A subpath that returns to its start is a ring, with or without `Z`.
        let returns = sub.points.len() > 3 && sub.points.first() == sub.points.last();
        if returns {
            sub.closed = true;
        }
        if sub.closed && sub.points.len() > 1 && sub.points.first() == sub.points.last() {
            sub.points.pop();
        }
    }
    Some(subpaths)
}

/// The Bézier curve of `control` points (start included), sampled into `out`.
fn sample(out: &mut Vec<(f64, f64)>, control: &[(f64, f64)]) {
    for step in 1..=CURVE_STEPS {
        let t = step as f64 / CURVE_STEPS as f64;
        let mut p = control.to_vec();
        while p.len() > 1 {
            p = p
                .windows(2)
                .map(|w| (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t))
                .collect();
        }
        out.push(p[0]);
    }
}

/// An ellipse as a closed subpath.
pub(crate) fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Subpath {
    let steps = 48;
    Subpath {
        points: (0..steps)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / steps as f64;
                (cx + rx * cos(a), cy + ry * sin(a))
            })
            .collect(),
        closed: true,
    }
}

/// Every corner sharper than about 12° rounded: cut back by `cut` (less on
/// acute tips and open strokes, at most half of each adjoining segment)
/// and joined by a cubic whose handles reach 0.6 of the way to the corner.
pub(crate) fn fillet(subpaths: &[Subpath], cut: f64) -> String {
    let mut out = String::new();
    for Subpath { points, closed } in subpaths {
        let n = points.len();
        if n < 2 {
            continue;
        }
        let corner = |k: usize| -> Option<[(f64, f64); 4]> {
            if !closed && (k == 0 || k == n - 1) {
                return None;
            }
            let (p, a, b) = (points[k], points[(k + n - 1) % n], points[(k + 1) % n]);
            let (ax, ay, bx, by) = (p.0 - a.0, p.1 - a.1, b.0 - p.0, b.1 - p.1);
            let (la, lb) = (hypot(ax, ay), hypot(bx, by));
            if la == 0.0 || lb == 0.0 {
                return None;
            }
            let turn = acos(((ax * bx + ay * by) / (la * lb)).clamp(-1.0, 1.0));
            if turn < 0.21 {
                return None;
            }
            let r = (cut * if turn > 1.9 { 0.35 } else { 1.0 } * if *closed { 1.0 } else { 0.4 })
                .min(la / 2.0)
                .min(lb / 2.0);
            let pin = (p.0 - ax / la * r, p.1 - ay / la * r);
            let pout = (p.0 + bx / lb * r, p.1 + by / lb * r);
            let toward = |q: (f64, f64)| (q.0 + (p.0 - q.0) * 0.6, q.1 + (p.1 - q.1) * 0.6);
            Some([pin, toward(pin), toward(pout), pout])
        };
        let rounds: Vec<_> = (0..n).map(corner).collect();
        let start = rounds[0].map_or(points[0], |r| r[3]);
        push_point(&mut out, 'M', start);
        let last = if *closed { n } else { n - 1 };
        for k in 1..=last {
            let j = k % n;
            match rounds[j] {
                Some([pin, c1, c2, pout]) => {
                    push_point(&mut out, 'L', pin);
                    push_point(&mut out, 'C', c1);
                    push_point(&mut out, ' ', c2);
                    push_point(&mut out, ' ', pout);
                }
                None if k < n || rounds[0].is_none() => push_point(&mut out, 'L', points[j]),
                None => {}
            }
        }
        if *closed {
            out.push('Z');
        }
    }
    out
}

/// Closed outlines become the boundary of the `grid` cells whose centres
/// they enclose (even-odd); open strokes step between their vertices
/// snapped to the grid.
pub(crate) fn pixel(subpaths: &[Subpath], grid: f64) -> String {
    let mut out = String::new();
    let snap = |v: f64| round(v / grid) * grid;
    for Subpath { points, .. } in subpaths.iter().filter(|s| !s.closed) {
        let mut snapped: Vec<(f64, f64)> = points.iter().map(|&(x, y)| (snap(x), snap(y))).collect();
        snapped.dedup();
        if snapped.len() < 2 {
            continue;
        }
        push_point(&mut out, 'M', snapped[0]);
        for &(x, y) in &snapped[1..] {
            out.push('H');
            zonks_num::number::push_finite(&mut out, x);
            out.push('V');
            zonks_num::number::push_finite(&mut out, y);
        }
    }
    // A ring under two cells across would lose its shape to the cell test
    // (browser dots, address bars): it becomes its box snapped to whole cells.
    let bounds = |ring: &[(f64, f64)]| {
        ring.iter().fold(
            (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)),
        )
    };
    let small = |ring: &[(f64, f64)]| {
        let (x0, y0, x1, y1) = bounds(ring);
        x1 - x0 < 2.0 * grid || y1 - y0 < 2.0 * grid
    };
    for ring in subpaths.iter().filter(|s| s.closed && s.points.len() > 2 && small(&s.points)) {
        let (x0, y0, x1, y1) = bounds(&ring.points);
        let (x0, y0) = (snap(x0), snap(y0));
        let (x1, y1) = (snap(x1).max(x0 + grid), snap(y1).max(y0 + grid));
        push_point(&mut out, 'M', (x0, y0));
        for (cmd, v) in [('H', x1), ('V', y1), ('H', x0)] {
            out.push(cmd);
            zonks_num::number::push_finite(&mut out, v);
        }
        out.push('Z');
    }
    let rings: Vec<&[(f64, f64)]> = subpaths
        .iter()
        .filter(|s| s.closed && s.points.len() > 2 && !small(&s.points))
        .map(|s| s.points.as_slice())
        .collect();
    if rings.is_empty() {
        return out;
    }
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
        for ring in &rings {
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

/// The point turned by `rotate` degrees about the origin, then sheared by
/// `x` degrees (SVG `skewX(x) rotate(rotate)`).
pub(crate) fn slant((px, py): (f64, f64), x: f64, rotate: f64) -> (f64, f64) {
    let r = rotate.to_radians();
    let (rx, ry) = (px * cos(r) - py * sin(r), px * sin(r) + py * cos(r));
    (rx + ry * tan(x.to_radians()), ry)
}

/// `command` and the point, as path data.
fn push_point(out: &mut String, command: char, (x, y): (f64, f64)) {
    if command != ' ' || !out.ends_with(char::is_alphabetic) {
        out.push(command);
    }
    zonks_num::number::push_finite(out, x);
    out.push(' ');
    zonks_num::number::push_finite(out, y);
}

#[cfg(test)]
mod tests;

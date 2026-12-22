//! The geometry of the looks' rules: path data flattened to point lists,
//! corners filleted, outlines stepped on a grid, points slanted.
use zonks_flow::meter::{self, WorkLimit};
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
/// snapped to the grid. Fails once the render's work budget is spent.
pub(crate) fn pixel(subpaths: &[Subpath], grid: f64) -> Result<String, WorkLimit> {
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
    trace_cells(&mut out, &rings, grid)?;
    Ok(out)
}

/// Edge tests of the cell rows that one unit of work stands for.
const EDGE_TESTS_PER_UNIT: u64 = 16;

/// A way out of a corner of the filled cells' boundary.
#[derive(Clone, Copy)]
enum Heading {
    Left,
    Down,
    Up,
    Right,
}

/// A corner of the filled cells' boundary, in grid units, with the edges
/// that leave it: one, or two where filled cells touch diagonally.
struct Corner {
    at: (i64, i64),
    out: [Option<Heading>; 2],
}

/// Writes the boundary of the `grid` cells whose centres `rings` enclose
/// (even-odd). Cell (i, j) spans [i, i + 1] × [j, j + 1] grid units.
///
/// Rows that cross the same upright edges are filled alike and computed
/// once, so a rectangle costs the same whatever its size (deeply nested
/// blocks); the rows of slanted edges are charged to the render's work
/// budget before they are computed.
fn trace_cells(out: &mut String, rings: &[&[(f64, f64)]], grid: f64) -> Result<(), WorkLimit> {
    // The first cell whose centre is not before `v`; the guess is off by
    // at most one cell.
    let first = |v: f64| -> i64 {
        let before = |i: i64| (i as f64 + 0.5) * grid < v;
        let i = (v / grid - 0.5).ceil() as i64;
        if before(i) {
            i.saturating_add(1)
        } else if !before(i.saturating_sub(1)) {
            i.saturating_sub(1)
        } else {
            i
        }
    };
    let edges: Vec<[(f64, f64); 2]> = rings
        .iter()
        .flat_map(|ring| (0..ring.len()).map(|a| [ring[a], ring[(a + ring.len() - 1) % ring.len()]]))
        .collect();
    // Between two of these rows every row crosses the same edges.
    let mut starts: Vec<i64> = edges.iter().map(|[a, _]| first(a.1)).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut corners: Vec<Corner> = vec![];
    // The cells at which the row above and this one change between empty and filled.
    let (mut above, mut row): (Vec<i64>, Vec<i64>) = (vec![], vec![]);
    for (k, &start) in starts.iter().enumerate() {
        let centre = |j: i64| (j as f64 + 0.5) * grid;
        let py = centre(start);
        let crossed: Vec<[(f64, f64); 2]> = edges.iter().filter(|[a, b]| (a.1 > py) != (b.1 > py)).copied().collect();
        let rows = match starts.get(k + 1) {
            Some(&end) if crossed.iter().any(|[a, b]| a.0 != b.0) => end.saturating_sub(start),
            _ => 1,
        };
        let tests = (rows as u64).saturating_mul(crossed.len() as u64 + 1).saturating_add(edges.len() as u64);
        meter::charge(tests.div_ceil(EDGE_TESTS_PER_UNIT), meter::Stage::Output)?;
        for j in start..start.saturating_add(rows) {
            let py = centre(j);
            row.clear();
            row.extend(crossed.iter().map(|&[(xa, ya), (xb, yb)]| first(xa + (py - ya) * (xb - xa) / (yb - ya))));
            row.sort_unstable();
            row_corners(&mut corners, j, &above, &row);
            std::mem::swap(&mut above, &mut row);
        }
    }
    trace_corners(out, &corners, grid);
    Ok(())
}

/// Adds the boundary's corners on the line above cell row `j`, left to
/// right. `above` and `below` hold, sorted, the cells at which the rows on
/// either side change between empty and filled (a cell named twice does not).
fn row_corners(corners: &mut Vec<Corner>, j: i64, mut above: &[i64], mut below: &[i64]) {
    // Whether the row changes at `i`, which is left behind.
    fn changes(row: &mut &[i64], i: i64) -> bool {
        let n = row.iter().take_while(|&&x| x == i).count();
        *row = &row[n..];
        n % 2 == 1
    }
    let (mut top, mut bottom) = (false, false);
    while let Some(i) = above.first().into_iter().chain(below.first()).min().copied() {
        let (top_left, bottom_left) = (top, bottom);
        top ^= changes(&mut above, i);
        bottom ^= changes(&mut below, i);
        if (top_left, top) == (bottom_left, bottom) || (top_left, bottom_left) == (top, bottom) {
            continue;
        }
        // Clockwise around the filled cells (holes run the other way), in
        // the order of the cells whose sides they are.
        let mut ways = [
            (top_left && !bottom_left).then_some(Heading::Left),
            (bottom_left && !bottom).then_some(Heading::Down),
            (top && !top_left).then_some(Heading::Up),
            (bottom && !top).then_some(Heading::Right),
        ]
        .into_iter()
        .flatten();
        corners.push(Corner {
            at: (i, j),
            out: [ways.next(), ways.next()],
        });
    }
}

/// Chains the corners (in reading order) into loops and writes them, each
/// from its leftmost, then topmost corner; where two edges leave a corner,
/// the later one is taken first.
fn trace_corners(out: &mut String, corners: &[Corner], grid: f64) {
    // By column: the next corner up or down is the neighbour here, the
    // next one left or right the neighbour in `corners`.
    let mut columns: Vec<usize> = (0..corners.len()).collect();
    columns.sort_unstable_by_key(|&k| corners[k].at);
    let mut rank = vec![0; corners.len()];
    for (r, &k) in columns.iter().enumerate() {
        rank[k] = r;
    }
    let mut left: Vec<[Option<Heading>; 2]> = corners.iter().map(|c| c.out).collect();
    let mut leave = |k: usize| -> Option<usize> {
        let [first, second] = &mut left[k];
        Some(match second.take().or_else(|| first.take())? {
            Heading::Left => k - 1,
            Heading::Right => k + 1,
            Heading::Up => columns[rank[k] - 1],
            Heading::Down => columns[rank[k] + 1],
        })
    };
    for &start in &columns {
        while let Some(mut at) = leave(start) {
            let point = |k: usize| (corners[k].at.0 as f64 * grid, corners[k].at.1 as f64 * grid);
            push_point(out, 'M', point(start));
            while at != start {
                push_point(out, 'L', point(at));
                let Some(to) = leave(at) else { break };
                at = to;
            }
            out.push('Z');
        }
    }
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

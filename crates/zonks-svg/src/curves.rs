//! Native D3-compatible curve path serialization (d3-shape's `line()` with
//! its curves, ISC source in block assets): coordinates rounded to three
//! digits as `line().digits(3)` writes them.
use crate::common::number;
use std::fmt::Write;
fn coordinate(value: f64) -> String {
    number((value * 1000.0 + 0.5).floor() / 1000.0)
}

/// A d3-path context writing `M`, `L` and `C` commands.
#[derive(Default)]
struct Path(String);
impl Path {
    fn move_to(&mut self, x: f64, y: f64) {
        write!(self.0, "M{},{}", coordinate(x), coordinate(y)).expect("writing to a String");
    }
    fn line_to(&mut self, x: f64, y: f64) {
        write!(self.0, "L{},{}", coordinate(x), coordinate(y)).expect("writing to a String");
    }
    fn curve_to(&mut self, c: [f64; 6]) {
        let [a, b, c, d, e, f] = c.map(coordinate);
        write!(self.0, "C{a},{b},{c},{d},{e},{f}").expect("writing to a String");
    }
}

pub fn basis(points: &[(f64, f64)]) -> String {
    assert!(points.len() >= 2);
    let mut path = format!("M{},{}", coordinate(points[0].0), coordinate(points[0].1));
    if points.len() == 2 {
        write!(path, "L{},{}", coordinate(points[1].0), coordinate(points[1].1)).unwrap();
        return path;
    }
    let mut a = points[0];
    let mut b = points[1];
    write!(path, "L{},{}", coordinate((5.0 * a.0 + b.0) / 6.0), coordinate((5.0 * a.1 + b.1) / 6.0)).unwrap();
    for &c in &points[2..] {
        curve(&mut path, a, b, c);
        a = b;
        b = c;
    }
    curve(&mut path, a, b, b);
    write!(path, "L{},{}", coordinate(b.0), coordinate(b.1)).unwrap();
    path
}
fn curve(path: &mut String, a: (f64, f64), b: (f64, f64), c: (f64, f64)) {
    write!(
        path,
        "C{},{},{},{},{},{}",
        coordinate((2.0 * a.0 + b.0) / 3.0),
        coordinate((2.0 * a.1 + b.1) / 3.0),
        coordinate((a.0 + 2.0 * b.0) / 3.0),
        coordinate((a.1 + 2.0 * b.1) / 3.0),
        coordinate((a.0 + 4.0 * b.0 + c.0) / 6.0),
        coordinate((a.1 + 4.0 * b.1 + c.1) / 6.0)
    )
    .unwrap();
}

/// `line().curve(<name>)(points)` for D3's named curves (Mermaid's
/// `curve` values but `rounded`); `None` for another name. At least two
/// points.
pub fn named(name: &str, points: &[(f64, f64)]) -> Option<String> {
    assert!(points.len() >= 2);
    let mut p = Path::default();
    match name {
        "basis" => return Some(basis(points)),
        "linear" => {
            p.move_to(points[0].0, points[0].1);
            for &(x, y) in &points[1..] {
                p.line_to(x, y);
            }
        }
        "step" => step(&mut p, points, 0.5),
        "stepBefore" => step(&mut p, points, 0.0),
        "stepAfter" => step(&mut p, points, 1.0),
        "bumpX" => bump(&mut p, points, true),
        "bumpY" => bump(&mut p, points, false),
        "cardinal" => cardinal(&mut p, points),
        "catmullRom" => catmull_rom(&mut p, points),
        "monotoneX" => monotone(&mut p, points, false),
        "monotoneY" => monotone(&mut p, points, true),
        "natural" => natural(&mut p, points),
        _ => return None,
    }
    Some(p.0)
}

/// `curveStep` (`t` 0.5), `curveStepBefore` (0) and `curveStepAfter` (1).
fn step(p: &mut Path, points: &[(f64, f64)], t: f64) {
    let (mut px, mut py) = points[0];
    p.move_to(px, py);
    for &(x, y) in &points[1..] {
        if t <= 0.0 {
            p.line_to(px, y);
            p.line_to(x, y);
        } else {
            let x1 = px * (1.0 - t) + x * t;
            p.line_to(x1, py);
            p.line_to(x1, y);
        }
        (px, py) = (x, y);
    }
    if 0.0 < t && t < 1.0 {
        p.line_to(px, py);
    }
}

/// `curveBumpX` and `curveBumpY`.
fn bump(p: &mut Path, points: &[(f64, f64)], along_x: bool) {
    let (mut x0, mut y0) = points[0];
    p.move_to(x0, y0);
    for &(x, y) in &points[1..] {
        if along_x {
            x0 = (x0 + x) / 2.0;
            p.curve_to([x0, y0, x0, y, x, y]);
        } else {
            y0 = (y0 + y) / 2.0;
            p.curve_to([x0, y0, x, y0, x, y]);
        }
        (x0, y0) = (x, y);
    }
}

/// `curveCardinal` (tension 0): the first and last control points on the
/// ends.
fn cardinal(p: &mut Path, points: &[(f64, f64)]) {
    const K: f64 = 1.0 / 6.0;
    p.move_to(points[0].0, points[0].1);
    if points.len() == 2 {
        p.line_to(points[1].0, points[1].1);
        return;
    }
    // D3's state after the second point: (x0, x1, x2) = (P1, P0, P1).
    let (mut a, mut b, mut c) = (points[1], points[0], points[1]);
    let segment = |p: &mut Path, a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)| {
        p.curve_to([
            b.0 + K * (c.0 - a.0),
            b.1 + K * (c.1 - a.1),
            c.0 + K * (b.0 - d.0),
            c.1 + K * (b.1 - d.1),
            c.0,
            c.1,
        ]);
    };
    for &d in &points[2..] {
        segment(p, a, b, c, d);
        (a, b, c) = (b, c, d);
    }
    segment(p, a, b, c, b);
}

/// `curveCatmullRom` (alpha 0.5).
fn catmull_rom(p: &mut Path, points: &[(f64, f64)]) {
    const EPSILON: f64 = 1e-12;
    p.move_to(points[0].0, points[0].1);
    if points.len() == 2 {
        p.line_to(points[1].0, points[1].1);
        return;
    }
    let nan = (f64::NAN, f64::NAN);
    let (mut x0, mut x1, mut x2) = (nan, nan, points[0]);
    let (mut l01, mut l12) = (0.0, 0.0);
    let (mut l01_2, mut l12_2) = (0.0, 0.0);
    // The final point repeats the last one (D3's `lineEnd`).
    let last = *points.last().expect("two points");
    for (i, &(x, y)) in points[1..].iter().chain(std::iter::once(&last)).enumerate() {
        let (dx, dy) = (x2.0 - x, x2.1 - y);
        let l23_2 = zonks_num::math::pow(dx * dx + dy * dy, 0.5);
        let l23 = l23_2.sqrt();
        if i >= 1 {
            let (mut c1, mut c2) = (x1, x2);
            if l01 > EPSILON {
                let a = 2.0 * l01_2 + 3.0 * l01 * l12 + l12_2;
                let n = 3.0 * l01 * (l01 + l12);
                c1 = ((c1.0 * a - x0.0 * l12_2 + x2.0 * l01_2) / n, (c1.1 * a - x0.1 * l12_2 + x2.1 * l01_2) / n);
            }
            if l23 > EPSILON {
                let b = 2.0 * l23_2 + 3.0 * l23 * l12 + l12_2;
                let m = 3.0 * l23 * (l23 + l12);
                c2 = ((c2.0 * b + x1.0 * l23_2 - x * l12_2) / m, (c2.1 * b + x1.1 * l23_2 - y * l12_2) / m);
            }
            p.curve_to([c1.0, c1.1, c2.0, c2.1, x2.0, x2.1]);
        }
        (l01, l12) = (l12, l23);
        (l01_2, l12_2) = (l12_2, l23_2);
        (x0, x1, x2) = (x1, x2, (x, y));
    }
}

/// `Math.min` of three: NaN when any is.
fn js_min(a: f64, b: f64, c: f64) -> f64 {
    if a.is_nan() || b.is_nan() || c.is_nan() {
        f64::NAN
    } else {
        a.min(b).min(c)
    }
}

/// `curveMonotoneX`, or `curveMonotoneY` on the reflected points.
fn monotone(p: &mut Path, points: &[(f64, f64)], reflect: bool) {
    let flip = |(x, y): (f64, f64)| if reflect { (y, x) } else { (x, y) };
    let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
    // `h || h1 < 0 && -0`: a zero step divides by a signed zero.
    let divisor = |h: f64, other: f64| {
        if h != 0.0 && !h.is_nan() {
            h
        } else if other < 0.0 {
            -0.0
        } else {
            0.0
        }
    };
    let nan = (f64::NAN, f64::NAN);
    let (mut a, mut b) = (nan, nan);
    let mut t0 = f64::NAN;
    let mut count = 0;
    let segment = |p: &mut Path, a: (f64, f64), b: (f64, f64), t0: f64, t1: f64| {
        let dx = (b.0 - a.0) / 3.0;
        let c = [a.0 + dx, a.1 + dx * t0, b.0 - dx, b.1 - dx * t1, b.0, b.1];
        p.curve_to(if reflect { [c[1], c[0], c[3], c[2], c[5], c[4]] } else { c });
    };
    let slope2 = |a: (f64, f64), b: (f64, f64), t: f64| {
        let h = b.0 - a.0;
        if h != 0.0 && !h.is_nan() { (3.0 * (b.1 - a.1) / h - t) / 2.0 } else { t }
    };
    for &point in points {
        let (x, y) = flip(point);
        if x == b.0 && y == b.1 {
            continue;
        }
        let mut t1 = f64::NAN;
        match count {
            0 => {
                let (mx, my) = flip((x, y));
                p.move_to(mx, my);
            }
            1 => {}
            _ => {
                let (h0, h1) = (b.0 - a.0, x - b.0);
                let s0 = (b.1 - a.1) / divisor(h0, h1);
                let s1 = (y - b.1) / divisor(h1, h0);
                let q = (s0 * h1 + s1 * h0) / (h0 + h1);
                let slope = (sign(s0) + sign(s1)) * js_min(s0.abs(), s1.abs(), 0.5 * q.abs());
                t1 = if slope.is_nan() || slope == 0.0 { 0.0 } else { slope };
                let first = if count == 2 { slope2(a, b, t1) } else { t0 };
                segment(p, a, b, first, t1);
            }
        }
        count += 1;
        (a, b) = (b, (x, y));
        t0 = t1;
    }
    match count {
        2 => {
            let (mx, my) = flip(b);
            p.line_to(mx, my);
        }
        c if c >= 3 => segment(p, a, b, t0, slope2(a, b, t0)),
        _ => {}
    }
}

/// `curveNatural`: a natural cubic spline per axis.
fn natural(p: &mut Path, points: &[(f64, f64)]) {
    p.move_to(points[0].0, points[0].1);
    if points.len() == 2 {
        p.line_to(points[1].0, points[1].1);
        return;
    }
    let controls = |x: &[f64]| {
        let n = x.len() - 1;
        let (mut a, mut b, mut r) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
        (a[0], b[0], r[0]) = (0.0, 2.0, x[0] + 2.0 * x[1]);
        for i in 1..n - 1 {
            (a[i], b[i], r[i]) = (1.0, 4.0, 4.0 * x[i] + 2.0 * x[i + 1]);
        }
        (a[n - 1], b[n - 1], r[n - 1]) = (2.0, 7.0, 8.0 * x[n - 1] + x[n]);
        for i in 1..n {
            let m = a[i] / b[i - 1];
            b[i] -= m;
            r[i] -= m * r[i - 1];
        }
        a[n - 1] = r[n - 1] / b[n - 1];
        for i in (0..n - 1).rev() {
            a[i] = (r[i] - a[i + 1]) / b[i];
        }
        b[n - 1] = (x[n] + a[n - 1]) / 2.0;
        for i in 0..n - 1 {
            b[i] = 2.0 * x[i + 1] - a[i + 1];
        }
        (a, b)
    };
    let xs: Vec<f64> = points.iter().map(|q| q.0).collect();
    let ys: Vec<f64> = points.iter().map(|q| q.1).collect();
    let ((ax, bx), (ay, by)) = (controls(&xs), controls(&ys));
    for i in 0..points.len() - 1 {
        p.curve_to([ax[i], ay[i], bx[i], by[i], xs[i + 1], ys[i + 1]]);
    }
}

#[cfg(test)]
mod tests;

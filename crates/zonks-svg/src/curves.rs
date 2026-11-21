//! Native D3-compatible basis path serialization (ISC source in block assets).
use crate::common::number;
use std::fmt::Write;
fn coordinate(value: f64) -> String {
    number((value * 1000.0 + 0.5).floor() / 1000.0)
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

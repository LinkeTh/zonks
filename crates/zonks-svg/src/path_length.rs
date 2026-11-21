//! SVG line/Bézier lengths (`getTotalLength()`): lines exactly, quadratics
//! in closed form and cubics by an adaptive arc length (`crate::bezier`),
//! all in f64.
use crate::bezier::{P as Point, cubic_arclen, quad_arclen};

/// The arc-length accuracy of a cubic: far below the 0.01 the output keeps.
const ACCURACY: f64 = 1e-9;

#[derive(Default)]
pub struct Measure {
    current: Point,
    total: f64,
}
impl Measure {
    pub fn move_to(&mut self, x: f64, y: f64) {
        self.current = Point::new(x, y);
    }
    pub fn line_to(&mut self, x: f64, y: f64) {
        let p = Point::new(x, y);
        self.total += self.current.distance(p);
        self.current = p;
    }
    pub fn cubic_to(&mut self, controls: [f64; 6]) {
        let [a, b, c, d, x, y] = controls;
        let end = Point::new(x, y);
        let cubic = [self.current, Point::new(a, b), Point::new(c, d), end];
        self.total += cubic_arclen(cubic, ACCURACY);
        self.current = end;
    }
    pub fn quadratic_to(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        let end = Point::new(x, y);
        self.total += quad_arclen([self.current, Point::new(cx, cy), end]);
        self.current = end;
    }
    pub fn length(&self) -> f64 {
        self.total
    }
}
/// Measure the absolute line/cubic path emitted by our D3 basis serializer.
/// Grammar belongs to the maintained SVG parser, not a label/path tokenizer.
pub fn basis_length(path: &str) -> anyhow::Result<f64> {
    let mut measure = Measure::default();
    for segment in svgtypes::PathParser::from(path) {
        match segment? {
            svgtypes::PathSegment::MoveTo { abs: true, x, y } => measure.move_to(x, y),
            svgtypes::PathSegment::LineTo { abs: true, x, y } => measure.line_to(x, y),
            svgtypes::PathSegment::CurveTo {
                abs: true,
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => measure.cubic_to([x1, y1, x2, y2, x, y]),
            _ => anyhow::bail!("unsupported basis path segment"),
        }
    }
    Ok(measure.length())
}
/// Source rounded orthogonal polyline serialization, including collinear points.
pub fn rounded(points: &[(f64, f64)]) -> (String, f64) {
    use crate::common::number as n;
    use std::fmt::Write;
    assert!(points.len() >= 2);
    let mut svg = String::new();
    let mut measure = Measure::default();
    let start = points[0];
    write!(svg, "M{},{}", n(start.0), n(start.1)).unwrap();
    measure.move_to(start.0, start.1);
    let line = |p: (f64, f64), svg: &mut String, measure: &mut Measure| {
        write!(svg, "L{},{}", n(p.0), n(p.1)).unwrap();
        measure.line_to(p.0, p.1);
    };
    for i in 1..points.len() {
        let p = points[i];
        if i + 1 == points.len() {
            line(p, &mut svg, &mut measure);
            continue;
        }
        let a = points[i - 1];
        let b = points[i + 1];
        let u = (p.0 - a.0, p.1 - a.1);
        let v = (b.0 - p.0, b.1 - p.1);
        assert!((u.0 == 0.0 || u.1 == 0.0) && (v.0 == 0.0 || v.1 == 0.0));
        if u.0 * v.1 - u.1 * v.0 == 0.0 {
            line(p, &mut svg, &mut measure);
            continue;
        }
        let lu = (u.0 * u.0 + u.1 * u.1).sqrt();
        let lv = (v.0 * v.0 + v.1 * v.1).sqrt();
        let radius = (5.0 / zonks_num::math::sin(std::f64::consts::FRAC_PI_4)).min(lu / 2.0).min(lv / 2.0);
        let start = (p.0 - u.0 / lu * radius, p.1 - u.1 / lu * radius);
        let end = (p.0 + v.0 / lv * radius, p.1 + v.1 / lv * radius);
        line(start, &mut svg, &mut measure);
        write!(svg, "Q{},{} {},{}", n(p.0), n(p.1), n(end.0), n(end.1)).unwrap();
        measure.quadratic_to(p.0, p.1, end.0, end.1);
    }
    (svg, measure.length())
}

#[cfg(test)]
mod tests;

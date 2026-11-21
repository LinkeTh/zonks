//! Exact path bounds: the extremes of every line, quadratic and cubic Bézier
//! and elliptical arc (`crate::bezier` curve extrema over `svgtypes` path
//! data); no diagram parsing/rendering.
use crate::Bounds;
use crate::bezier::{Arc, Bbox as Rect, P as Point, cubic_bounds, quad_bounds, svg_arc};
use anyhow::{Result, ensure};
use svgtypes::PathSegment as S;

/// The largest coordinate magnitude of the path data measured here.
pub const MAX_COORDINATE: f64 = 1_000_000.0;
/// The most segments of measured path data: room for the largest
/// hand-drawn drawing ([`crate::sketch`]'s operation bound, one segment
/// each).
pub const MAX_SEGMENTS: usize = 1 << 18;
/// The longest measured path data: 128 bytes per segment on average (a
/// sketch's cubic of six 19-character numbers takes 123, a move 41; numbers
/// near zero can take up to 25 characters, and overlong data fails here).
pub const MAX_LEN: usize = MAX_SEGMENTS * 128;

pub fn path(d: &str) -> Result<Bounds> {
    bounds(d, false)
}

/// [`path`], also with absolute elliptical arcs.
pub fn path_with_arcs(d: &str) -> Result<Bounds> {
    bounds(d, true)
}

fn bounds(d: &str, arcs: bool) -> Result<Bounds> {
    ensure!(d.len() <= MAX_LEN, "SVG path exceeds native bounds");
    // One pass validates and measures: a path that passes has no error,
    // so its walk is [`bounding_box`]'s.
    let mut measured = Measured::default();
    for segment in svgtypes::PathParser::from(d) {
        let segment = segment?;
        let supported = match segment {
            S::MoveTo { abs: true, x, y } | S::LineTo { abs: true, x, y } => finite(&[x, y]),
            S::CurveTo {
                abs: true,
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => finite(&[x1, y1, x2, y2, x, y]),
            S::EllipticalArc {
                abs: true,
                rx,
                ry,
                x_axis_rotation,
                x,
                y,
                ..
            } if arcs => finite(&[rx, ry, x_axis_rotation, x, y]),
            _ => false,
        };
        ensure!(
            supported,
            "only verified bounded absolute M/L/C{} paths are supported",
            if arcs { "/A" } else { "" }
        );
        measured.segment(segment)?;
    }
    measured.finish()
}

/// Whether every coordinate is one [`path`] measures.
fn finite(v: &[f64]) -> bool {
    v.iter().all(|n| n.is_finite() && n.abs() <= MAX_COORDINATE)
}

/// [`path`]'s count and walk of segments that passed its checks.
#[derive(Default)]
struct Measured {
    count: usize,
    walk: Walk,
}

impl Measured {
    fn segment(&mut self, segment: S) -> Result<()> {
        self.count += 1;
        ensure!(self.count <= MAX_SEGMENTS, "SVG path segment bound exceeded");
        self.walk.segment(segment);
        Ok(())
    }

    fn finish(&self) -> Result<Bounds> {
        ensure!(self.count > 0, "nonempty SVG path required");
        let b = self.walk.bounds();
        ensure!([b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite()), "nonfinite SVG bounds");
        Ok(b)
    }
}

/// [`path`] of absolute `M`/`L`/`C` path data as its numbers, without
/// writing and reading back its text: each command with its coordinates
/// (two for `M` and `L`, six for `C`), as the shortest round-trip spelling
/// reads back (negative zero is `0`), and the text's length `len`.
pub(crate) fn path_of_commands<'a>(commands: impl IntoIterator<Item = (char, &'a [f64])>, len: usize) -> Result<Bounds> {
    ensure!(len <= MAX_LEN, "SVG path exceeds native bounds");
    let mut measured = Measured::default();
    for (command, numbers) in commands {
        // `0.0 + -0.0` is `0.0`; every other number is unchanged.
        let v = |k: usize| 0.0 + numbers[k];
        let segment = match (command, numbers.len()) {
            ('M', 2) => S::MoveTo { abs: true, x: v(0), y: v(1) },
            ('L', 2) => S::LineTo { abs: true, x: v(0), y: v(1) },
            ('C', 6) => S::CurveTo {
                abs: true,
                x1: v(0),
                y1: v(1),
                x2: v(2),
                y2: v(3),
                x: v(4),
                y: v(5),
            },
            _ => anyhow::bail!("unsupported path command {command:?}"),
        };
        ensure!(finite(numbers), "only verified bounded absolute M/L/C paths are supported");
        measured.segment(segment)?;
    }
    measured.finish()
}

/// The exact bounds of the path data `d` (every command, relative ones and
/// arcs included; every point counts, a lone `M` too), without [`path`]'s
/// input validation. Path data stops at its first error, as SVG renders it;
/// a path without segments has the empty box at the origin.
pub fn bounding_box(d: &str) -> Bounds {
    let mut walk = Walk::default();
    for segment in svgtypes::PathParser::from(d) {
        let Ok(segment) = segment else { break };
        walk.segment(segment);
    }
    walk.bounds()
}

/// The SVG path state: current point, subpath start, and the control point
/// the next smooth curve reflects (with whether it was a cubic's).
#[derive(Default)]
struct Walk {
    current: Point,
    start: Point,
    control: Option<(bool, Point)>,
    bounds: Option<Rect>,
}

impl Walk {
    /// The bounds walked so far (the empty box at the origin for none).
    fn bounds(&self) -> Bounds {
        self.bounds.map_or_else(Bounds::default, |r| Bounds {
            x: r.x0,
            y: r.y0,
            w: r.x1 - r.x0,
            h: r.y1 - r.y0,
        })
    }
    fn add(&mut self, r: Rect) {
        self.bounds = Some(self.bounds.map_or(r, |b| b.union(r)));
    }
    fn point(&self, abs: bool, x: f64, y: f64) -> Point {
        if abs {
            Point::new(x, y)
        } else {
            Point::new(self.current.x + x, self.current.y + y)
        }
    }
    /// The reflected control point of a smooth curve (`cubic` or quadratic).
    fn reflected(&self, cubic: bool) -> Point {
        match self.control {
            Some((was_cubic, c)) if was_cubic == cubic => {
                Point::new(self.current.x + (self.current.x - c.x), self.current.y + (self.current.y - c.y))
            }
            _ => self.current,
        }
    }
    fn line(&mut self, p: Point) {
        self.add(Rect::from_points(self.current, p));
        self.current = p;
    }
    fn cubic(&mut self, c1: Point, c2: Point, p: Point) {
        self.add(cubic_bounds([self.current, c1, c2, p]));
        self.current = p;
        self.control = Some((true, c2));
    }
    fn quad(&mut self, c: Point, p: Point) {
        self.add(quad_bounds([self.current, c, p]));
        self.current = p;
        self.control = Some((false, c));
    }
    fn segment(&mut self, segment: S) {
        let previous = self.control.take();
        match segment {
            S::MoveTo { abs, x, y } => {
                let p = self.point(abs, x, y);
                self.add(Rect::from_points(p, p));
                self.current = p;
                self.start = p;
            }
            S::LineTo { abs, x, y } => self.line(self.point(abs, x, y)),
            S::HorizontalLineTo { abs, x } => {
                let x = if abs { x } else { self.current.x + x };
                self.line(Point::new(x, self.current.y));
            }
            S::VerticalLineTo { abs, y } => {
                let y = if abs { y } else { self.current.y + y };
                self.line(Point::new(self.current.x, y));
            }
            S::CurveTo { abs, x1, y1, x2, y2, x, y } => {
                let (c1, c2) = (self.point(abs, x1, y1), self.point(abs, x2, y2));
                self.cubic(c1, c2, self.point(abs, x, y));
            }
            S::SmoothCurveTo { abs, x2, y2, x, y } => {
                self.control = previous;
                let c1 = self.reflected(true);
                let c2 = self.point(abs, x2, y2);
                self.cubic(c1, c2, self.point(abs, x, y));
            }
            S::Quadratic { abs, x1, y1, x, y } => {
                let c = self.point(abs, x1, y1);
                self.quad(c, self.point(abs, x, y));
            }
            S::SmoothQuadratic { abs, x, y } => {
                self.control = previous;
                let c = self.reflected(false);
                self.quad(c, self.point(abs, x, y));
            }
            S::EllipticalArc {
                abs,
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
            } => {
                let p = self.point(abs, x, y);
                let arc = svg_arc(self.current, p, Point::new(rx, ry), x_axis_rotation.to_radians(), large_arc, sweep);
                match arc {
                    Some(arc) => {
                        self.add(arc_bounds(&arc, self.current, p));
                        self.current = p;
                    }
                    // Zero radii or coincident ends: a straight line (SVG 2, F.6.2).
                    None => self.line(p),
                }
            }
            S::ClosePath { .. } => self.current = self.start,
        }
    }
}

/// The exact bounds of an elliptical arc: its ends and the axis extremes its
/// sweep passes.
fn arc_bounds(arc: &Arc, from: Point, to: Point) -> Rect {
    let (sin, cos) = (zonks_num::math::sin(arc.x_rotation), zonks_num::math::cos(arc.x_rotation));
    let (rx, ry) = (arc.radii.x, arc.radii.y);
    let at = |t: f64| {
        let (s, c) = (zonks_num::math::sin(t), zonks_num::math::cos(t));
        Point::new(arc.center.x + (rx * cos * c - ry * sin * s), arc.center.y + (rx * sin * c + ry * cos * s))
    };
    let end = arc.start_angle + arc.sweep_angle;
    let mut r = Rect::from_points(from, to);
    // dx/dt = 0 at atan2(-ry sin, rx cos) + kπ, dy/dt = 0 at atan2(ry cos, rx sin) + kπ.
    let (lo, hi) = if arc.sweep_angle >= 0.0 {
        (arc.start_angle, end)
    } else {
        (end, arc.start_angle)
    };
    for base in [zonks_num::math::atan2(-ry * sin, rx * cos), zonks_num::math::atan2(ry * cos, rx * sin)] {
        let pi = std::f64::consts::PI;
        let mut t = base + ((lo - base) / pi).ceil() * pi;
        while t <= hi {
            r = r.union_pt(at(t));
            t += pi;
        }
    }
    r
}

/// The union of two boxes.
pub fn union(a: Bounds, b: Bounds) -> Bounds {
    let mut u = a;
    u.union(b);
    u
}

#[cfg(test)]
mod tests;

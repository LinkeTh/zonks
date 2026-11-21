//! d3-shape's `arc()` (without corners or padding) on d3-path's
//! `digits(3)` output.
use std::f64::consts::{PI, TAU};
use zonks_num::math as jsmath;

/// d3-path with `digits(3)`: each number `Math.round(x * 1e3) / 1e3`.
struct Path {
    out: String,
    x1: Option<(f64, f64)>,
}

impl Path {
    fn new() -> Self {
        Self {
            out: String::new(),
            x1: None,
        }
    }
    fn n(v: f64) -> String {
        zonks_num::number::to_string(zonks_num::math::round(v * 1000.0) / 1000.0)
    }
    fn move_to(&mut self, x: f64, y: f64) {
        self.out.push_str(&format!("M{},{}", Self::n(x), Self::n(y)));
        self.x1 = Some((x, y));
    }
    fn line_to(&mut self, x: f64, y: f64) {
        self.out.push_str(&format!("L{},{}", Self::n(x), Self::n(y)));
        self.x1 = Some((x, y));
    }
    fn close(&mut self) {
        self.out.push('Z');
    }
    /// `path.arc(x, y, r, a0, a1, ccw)` around the origin.
    fn arc(&mut self, r: f64, a0: f64, a1: f64, ccw: bool) {
        const EPSILON: f64 = 1e-6;
        let (dx, dy) = (r * jsmath::cos(a0), r * jsmath::sin(a0));
        let (x0, y0) = (dx, dy);
        let cw = u8::from(!ccw);
        let mut da = if ccw { a0 - a1 } else { a1 - a0 };
        match self.x1 {
            None => self.out.push_str(&format!("M{},{}", Self::n(x0), Self::n(y0))),
            Some((px, py)) if (px - x0).abs() > EPSILON || (py - y0).abs() > EPSILON => {
                self.out.push_str(&format!("L{},{}", Self::n(x0), Self::n(y0)))
            }
            Some(_) => {}
        }
        if r == 0.0 {
            return;
        }
        if da < 0.0 {
            da = da % TAU + TAU;
        }
        let rr = Self::n(r);
        if da > TAU - EPSILON {
            self.out.push_str(&format!(
                "A{rr},{rr},0,1,{cw},{},{}A{rr},{rr},0,1,{cw},{},{}",
                Self::n(-dx),
                Self::n(-dy),
                Self::n(x0),
                Self::n(y0)
            ));
            self.x1 = Some((x0, y0));
        } else if da > EPSILON {
            let (x, y) = (r * jsmath::cos(a1), r * jsmath::sin(a1));
            self.out
                .push_str(&format!("A{rr},{rr},0,{},{cw},{},{}", u8::from(da >= PI), Self::n(x), Self::n(y)));
            self.x1 = Some((x, y));
        }
    }
}

/// d3-shape's `arc()` without corners or padding.
pub fn arc_path(r0: f64, r1: f64, start: f64, end: f64) -> String {
    const EPSILON: f64 = 1e-12;
    // `if (r1 < r0) r = r1, r1 = r0, r0 = r;`
    let (r0, r1) = if r1 < r0 { (r1, r0) } else { (r0, r1) };
    let half_pi = PI / 2.0;
    let (a0, a1) = (start - half_pi, end - half_pi);
    let da = (a1 - a0).abs();
    let cw = a1 > a0;
    let mut p = Path::new();
    if r1 <= EPSILON {
        p.move_to(0.0, 0.0);
    } else if da > TAU - EPSILON {
        p.move_to(r1 * jsmath::cos(a0), r1 * jsmath::sin(a0));
        p.arc(r1, a0, a1, !cw);
        if r0 > EPSILON {
            p.move_to(r0 * jsmath::cos(a1), r0 * jsmath::sin(a1));
            p.arc(r0, a1, a0, cw);
        }
    } else {
        let (x01, y01) = (r1 * jsmath::cos(a0), r1 * jsmath::sin(a0));
        let (x10, y10) = (r0 * jsmath::cos(a1), r0 * jsmath::sin(a1));
        if da <= EPSILON {
            p.move_to(x01, y01);
        } else {
            p.move_to(x01, y01);
            p.arc(r1, a0, a1, !cw);
        }
        if r0 <= EPSILON || da <= EPSILON {
            p.line_to(x10, y10);
        } else {
            p.arc(r0, a1, a0, cw);
        }
    }
    p.close();
    p.out
}

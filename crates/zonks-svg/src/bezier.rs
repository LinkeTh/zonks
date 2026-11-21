//! Bézier and elliptical-arc geometry for path bounds and lengths, ported
//! from kurbo 0.13.1 (MIT OR Apache-2.0, used under MIT; `bezier/KURBO-LICENSE`) with
//! its arithmetic order kept and every transcendental function taken from
//! `zonks_num::math` (`libm`), as kurbo's `libm` build computed them: the
//! results do not depend on the platform or on which features other crates
//! enable.
use zonks_num::math;

/// A point or vector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct P {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl P {
    pub(crate) const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    fn add(self, o: P) -> P {
        P::new(self.x + o.x, self.y + o.y)
    }
    fn sub(self, o: P) -> P {
        P::new(self.x - o.x, self.y - o.y)
    }
    fn mul(self, k: f64) -> P {
        P::new(self.x * k, self.y * k)
    }
    /// `x² + y²`.
    fn hypot2(self) -> f64 {
        self.x * self.x + self.y * self.y
    }
    /// The length, as kurbo's `Vec2::hypot` (not `libm::hypot`).
    pub(crate) fn hypot(self) -> f64 {
        self.hypot2().sqrt()
    }
    pub(crate) fn distance(self, o: P) -> f64 {
        self.sub(o).hypot()
    }
    fn midpoint(self, o: P) -> P {
        P::new(0.5 * (self.x + o.x), 0.5 * (self.y + o.y))
    }
}

/// An axis-aligned box from its least to its greatest corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bbox {
    pub(crate) x0: f64,
    pub(crate) y0: f64,
    pub(crate) x1: f64,
    pub(crate) y1: f64,
}

impl Bbox {
    pub(crate) fn from_points(a: P, b: P) -> Self {
        Self {
            x0: a.x.min(b.x),
            y0: a.y.min(b.y),
            x1: a.x.max(b.x),
            y1: a.y.max(b.y),
        }
    }
    pub(crate) fn union(self, o: Bbox) -> Bbox {
        Bbox {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
    pub(crate) fn union_pt(self, p: P) -> Bbox {
        Bbox {
            x0: self.x0.min(p.x),
            y0: self.y0.min(p.y),
            x1: self.x1.max(p.x),
            y1: self.y1.max(p.y),
        }
    }
}

fn cubic_eval(p: [P; 4], t: f64) -> P {
    let mt = 1.0 - t;
    p[0].mul(mt * mt * mt)
        .add(p[1].mul(mt * mt * 3.0).add(p[2].mul(mt * 3.0).add(p[3].mul(t)).mul(t)).mul(t))
}

fn quad_eval(p: [P; 3], t: f64) -> P {
    let mt = 1.0 - t;
    p[0].mul(mt * mt).add(p[1].mul(mt * 2.0).add(p[2].mul(t)).mul(t))
}

/// The real roots of `c0 + c1 x + c2 x²` (kurbo's `solve_quadratic`).
fn solve_quadratic(c0: f64, c1: f64, c2: f64) -> Vec<f64> {
    let mut result = vec![];
    let sc0 = c0 * c2.recip();
    let sc1 = c1 * c2.recip();
    if !sc0.is_finite() || !sc1.is_finite() {
        let root = -c0 / c1;
        if root.is_finite() {
            result.push(root);
        } else if c0 == 0.0 && c1 == 0.0 {
            result.push(0.0);
        }
        return result;
    }
    let arg = sc1 * sc1 - 4. * sc0;
    let root1 = if !arg.is_finite() {
        -sc1
    } else {
        if arg < 0.0 {
            return result;
        } else if arg == 0.0 {
            result.push(-0.5 * sc1);
            return result;
        }
        -0.5 * (sc1 + arg.sqrt().copysign(sc1))
    };
    let root2 = sc0 / root1;
    if root2.is_finite() {
        if root2 > root1 {
            result.push(root1);
            result.push(root2);
        } else {
            result.push(root2);
            result.push(root1);
        }
    } else {
        result.push(root1);
    }
    result
}

/// The bounds of the cubic Bézier `p`: its ends and its axis extrema.
pub(crate) fn cubic_bounds(p: [P; 4]) -> Bbox {
    let mut extrema = vec![];
    let (d0, d1, d2) = (p[1].sub(p[0]), p[2].sub(p[1]), p[3].sub(p[2]));
    // Per axis, the derivative's roots: d0 + 2 (d1 - d0) t + (d0 - 2 d1 + d2) t².
    for (d0, d1, d2) in [(d0.x, d1.x, d2.x), (d0.y, d1.y, d2.y)] {
        let roots = solve_quadratic(d0, 2.0 * (d1 - d0), d0 - 2.0 * d1 + d2);
        extrema.extend(roots.into_iter().filter(|&t| t > 0.0 && t < 1.0));
    }
    extrema.sort_by(f64::total_cmp);
    (extrema.into_iter()).fold(Bbox::from_points(p[0], p[3]), |r, t| r.union_pt(cubic_eval(p, t)))
}

/// The bounds of the quadratic Bézier `p`: its ends and its axis extrema.
pub(crate) fn quad_bounds(p: [P; 3]) -> Bbox {
    let (d0, d1) = (p[1].sub(p[0]), p[2].sub(p[1]));
    let dd = d1.sub(d0);
    let mut r = Bbox::from_points(p[0], p[2]);
    for (d, dd) in [(d0.x, dd.x), (d0.y, dd.y)] {
        if dd != 0.0 {
            let t = -d / dd;
            if t > 0.0 && t < 1.0 {
                r = r.union_pt(quad_eval(p, t));
            }
        }
    }
    r
}

/// An elliptical arc in centre form.
pub(crate) struct Arc {
    pub(crate) center: P,
    pub(crate) radii: P,
    pub(crate) start_angle: f64,
    pub(crate) sweep_angle: f64,
    pub(crate) x_rotation: f64,
}

/// The centre form of the SVG arc from `from` to `to` (SVG 2, F.6.5–6),
/// `None` for a straight line (a radius of at most 1e-5, or coincident
/// ends).
pub(crate) fn svg_arc(from: P, to: P, radii: P, x_rotation: f64, large_arc: bool, sweep: bool) -> Option<Arc> {
    use std::f64::consts::PI;
    if radii.x.abs() <= 1e-5 || radii.y.abs() <= 1e-5 || from == to {
        return None;
    }
    let mut rx = radii.x.abs();
    let mut ry = radii.y.abs();
    let xr = x_rotation % (2.0 * PI);
    let (sin_phi, cos_phi) = math::sin_cos(xr);
    let hd_x = (from.x - to.x) * 0.5;
    let hd_y = (from.y - to.y) * 0.5;
    let hs_x = (from.x + to.x) * 0.5;
    let hs_y = (from.y + to.y) * 0.5;
    let p = P::new(cos_phi * hd_x + sin_phi * hd_y, -sin_phi * hd_x + cos_phi * hd_y);
    let rf = p.x * p.x / (rx * rx) + p.y * p.y / (ry * ry);
    if rf > 1.0 {
        let scale = rf.sqrt();
        rx *= scale;
        ry *= scale;
    }
    let rxry = rx * ry;
    let rxpy = rx * p.y;
    let rypx = ry * p.x;
    let sum_of_sq = rxpy * rxpy + rypx * rypx;
    let sign_coe = if large_arc == sweep { -1.0 } else { 1.0 };
    let coe = sign_coe * ((rxry * rxry - sum_of_sq) / sum_of_sq).abs().sqrt();
    let transformed_cx = coe * rxpy / ry;
    let transformed_cy = -coe * rypx / rx;
    let center = P::new(
        cos_phi * transformed_cx - sin_phi * transformed_cy + hs_x,
        sin_phi * transformed_cx + cos_phi * transformed_cy + hs_y,
    );
    let start_v = P::new((p.x - transformed_cx) / rx, (p.y - transformed_cy) / ry);
    let end_v = P::new((-p.x - transformed_cx) / rx, (-p.y - transformed_cy) / ry);
    let start_angle = math::atan2(start_v.y, start_v.x);
    let mut sweep_angle = (math::atan2(end_v.y, end_v.x) - start_angle) % (2.0 * PI);
    if sweep && sweep_angle < 0.0 {
        sweep_angle += 2.0 * PI;
    } else if !sweep && sweep_angle > 0.0 {
        sweep_angle -= 2.0 * PI;
    }
    Some(Arc {
        center,
        radii: P::new(rx, ry),
        start_angle,
        sweep_angle,
        x_rotation,
    })
}

/// The arc length of the quadratic Bézier `p`, in closed form (Legendre-
/// Gauss quadrature for nearly straight ones).
pub(crate) fn quad_arclen(p: [P; 3]) -> f64 {
    let d2 = p[0].sub(p[1].mul(2.0)).add(p[2]);
    let a = d2.hypot2();
    let d1 = p[1].sub(p[0]);
    let c = d1.hypot2();
    if a < 5e-4 * c {
        let v0 = (p[0].mul(-0.492943519233745))
            .add(p[1].mul(0.430331482911935))
            .add(p[2].mul(0.0626120363218102))
            .hypot();
        let v1 = p[2].sub(p[0]).mul(0.4444444444444444).hypot();
        let v2 = (p[0].mul(-0.0626120363218102))
            .sub(p[1].mul(0.430331482911935))
            .add(p[2].mul(0.492943519233745))
            .hypot();
        return v0 + v1 + v2;
    }
    let b = 2.0 * (d2.x * d1.x + d2.y * d1.y);
    let sabc = (a + b + c).sqrt();
    let a2 = math::pow(a, -0.5);
    let a32 = math::pow(a2, 3.0);
    let c2 = 2.0 * c.sqrt();
    let ba_c2 = b * a2 + c2;
    let v0 = 0.25 * a2 * a2 * b * (2.0 * sabc - c2) + sabc;
    if ba_c2 * a2 < 1e-13 {
        v0
    } else {
        v0 + 0.25 * a32 * (4.0 * c * a - b * b) * math::ln(((2.0 * a + b) * a2 + 2.0 * sabc) / ba_c2)
    }
}

fn arclen_quadrature_core(coeffs: &[(f64, f64)], dm: P, dm1: P, dm2: P) -> f64 {
    coeffs
        .iter()
        .map(|&(wi, xi)| {
            let d = dm.add(dm2.mul(xi * xi));
            let dpx = d.add(dm1.mul(xi)).hypot();
            let dmx = d.sub(dm1.mul(xi)).hypot();
            (2.25f64.sqrt() * wi) * (dpx + dmx)
        })
        .sum::<f64>()
}

/// The arc length of the cubic Bézier `c` within `accuracy`: adaptive
/// subdivision, Legendre-Gauss quadrature in the base case.
pub(crate) fn cubic_arclen(c: [P; 4], accuracy: f64) -> f64 {
    arclen_rec(c, accuracy, 0)
}

fn arclen_rec(c: [P; 4], accuracy: f64, depth: usize) -> f64 {
    let d03 = c[3].sub(c[0]);
    let d01 = c[1].sub(c[0]);
    let d12 = c[2].sub(c[1]);
    let d23 = c[3].sub(c[2]);
    let lp_lc = d01.hypot() + d12.hypot() + d23.hypot() - d03.hypot();
    let dd1 = d12.sub(d01);
    let dd2 = d23.sub(d12);
    let dm = d01.add(d23).mul(0.25).add(d12.mul(0.5));
    let dm1 = dd2.add(dd1).mul(0.5);
    let dm2 = dd2.sub(dd1).mul(0.25);
    let est = GAUSS_LEGENDRE_COEFFS_8
        .iter()
        .map(|&(wi, xi)| {
            wi * {
                let d_norm2 = dm.add(dm1.mul(xi)).add(dm2.mul(xi * xi)).hypot2();
                let dd_norm2 = dm1.add(dm2.mul(2.0 * xi)).hypot2();
                dd_norm2 / d_norm2
            }
        })
        .sum::<f64>();
    let est_gauss8_error = (math::pow(est, 3.0) * 2.5e-6).min(3e-2) * lp_lc;
    if est_gauss8_error < accuracy {
        return arclen_quadrature_core(GAUSS_LEGENDRE_COEFFS_8_HALF, dm, dm1, dm2);
    }
    let est_gauss16_error = (math::pow(est, 6.0) * 1.5e-11).min(9e-3) * lp_lc;
    if est_gauss16_error < accuracy {
        return arclen_quadrature_core(GAUSS_LEGENDRE_COEFFS_16_HALF, dm, dm1, dm2);
    }
    let est_gauss24_error = (math::pow(est, 9.0) * 3.5e-16).min(3.5e-3) * lp_lc;
    if est_gauss24_error < accuracy || depth >= 20 {
        return arclen_quadrature_core(GAUSS_LEGENDRE_COEFFS_24_HALF, dm, dm1, dm2);
    }
    let pm = cubic_eval(c, 0.5);
    let left = [c[0], c[0].midpoint(c[1]), c[0].add(c[1].mul(2.0)).add(c[2]).mul(0.25), pm];
    let right = [pm, c[1].add(c[2].mul(2.0)).add(c[3]).mul(0.25), c[2].midpoint(c[3]), c[3]];
    arclen_rec(left, accuracy * 0.5, depth + 1) + arclen_rec(right, accuracy * 0.5, depth + 1)
}

#[expect(clippy::excessive_precision, reason = "kurbo's table, digit for digit")]
const GAUSS_LEGENDRE_COEFFS_8: &[(f64, f64)] = &[
    (0.3626837833783620, -0.1834346424956498),
    (0.3626837833783620, 0.1834346424956498),
    (0.3137066458778873, -0.5255324099163290),
    (0.3137066458778873, 0.5255324099163290),
    (0.2223810344533745, -0.7966664774136267),
    (0.2223810344533745, 0.7966664774136267),
    (0.1012285362903763, -0.9602898564975363),
    (0.1012285362903763, 0.9602898564975363),
];

#[expect(clippy::excessive_precision, reason = "kurbo's table, digit for digit")]
const GAUSS_LEGENDRE_COEFFS_8_HALF: &[(f64, f64)] = &[
    (0.3626837833783620, 0.1834346424956498),
    (0.3137066458778873, 0.5255324099163290),
    (0.2223810344533745, 0.7966664774136267),
    (0.1012285362903763, 0.9602898564975363),
];
#[expect(clippy::excessive_precision, reason = "kurbo's table, digit for digit")]
const GAUSS_LEGENDRE_COEFFS_16_HALF: &[(f64, f64)] = &[
    (0.1894506104550685, 0.0950125098376374),
    (0.1826034150449236, 0.2816035507792589),
    (0.1691565193950025, 0.4580167776572274),
    (0.1495959888165767, 0.6178762444026438),
    (0.1246289712555339, 0.7554044083550030),
    (0.0951585116824928, 0.8656312023878318),
    (0.0622535239386479, 0.9445750230732326),
    (0.0271524594117541, 0.9894009349916499),
];
#[expect(clippy::excessive_precision, reason = "kurbo's table, digit for digit")]
const GAUSS_LEGENDRE_COEFFS_24_HALF: &[(f64, f64)] = &[
    (0.1279381953467522, 0.0640568928626056),
    (0.1258374563468283, 0.1911188674736163),
    (0.1216704729278034, 0.3150426796961634),
    (0.1155056680537256, 0.4337935076260451),
    (0.1074442701159656, 0.5454214713888396),
    (0.0976186521041139, 0.6480936519369755),
    (0.0861901615319533, 0.7401241915785544),
    (0.0733464814110803, 0.8200019859739029),
    (0.0592985849154368, 0.8864155270044011),
    (0.0442774388174198, 0.9382745520027328),
    (0.0285313886289337, 0.9747285559713095),
    (0.0123412297999872, 0.9951872199970213),
];

#[cfg(test)]
mod tests;

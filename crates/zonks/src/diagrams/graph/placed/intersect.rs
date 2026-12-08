//! The shapes' `intersect` functions (`intersect-*.js`).
use super::{P, p};
use crate::diagrams::graph::measure::Outline;

/// `node.intersect(point)` for a node of `outline` centred at `x`/`y`.
pub(crate) fn intersect_outline(outline: &Outline, x: f64, y: f64, w: f64, h: f64, point: P) -> P {
    match outline {
        Outline::Rect => intersect_rect(x, y, w, h, point),
        Outline::Body { w, h, diamond: false } => intersect_rect(x, y, *w, *h, point),
        Outline::Body { w, h, diamond: true } => {
            let points = [(w / 2.0, 0.0), (*w, -h / 2.0), (w / 2.0, -h), (0.0, -h / 2.0)];
            intersect_polygon(x, y, *w, *h, &points, point)
        }
        Outline::Circle(r) => intersect_ellipse(x, y, *r, *r, point),
        Outline::Ellipse { rx, ry } => intersect_ellipse(x, y, *rx, *ry, point),
        Outline::BodyPolygon { w, h, points } => intersect_polygon(x, y, *w, *h, points, point),
        Outline::Polygon(points) => intersect_polygon(x, y, w, h, points, point),
        Outline::Question => {
            let s = w;
            let points = [(s / 2.0, 0.0), (s, -s / 2.0), (s / 2.0, -s), (0.0, -s / 2.0)];
            intersect_polygon(x, y, w, h, &points, point)
        }
        Outline::Cylinder { rx, ry } => {
            let mut pos = intersect_rect(x, y, w, h, point);
            let dx = pos.x - x;
            if *rx != 0.0 && (dx.abs() < w / 2.0 || (dx.abs() == w / 2.0 && (pos.y - y).abs() > h / 2.0 - ry)) {
                let mut dy = ry * ry * (1.0 - (dx * dx) / (rx * rx));
                if dy > 0.0 {
                    dy = dy.sqrt();
                }
                dy = ry - dy;
                if point.y - y > 0.0 {
                    dy = -dy;
                }
                pos.y += dy;
            }
            pos
        }
        Outline::TiltedCylinder { rx, ry } => {
            let mut pos = intersect_rect(x, y, w, h, point);
            let dy = pos.y - y;
            if *ry != 0.0 && (dy.abs() < h / 2.0 || (dy.abs() == h / 2.0 && (pos.x - x).abs() > w / 2.0 - rx)) {
                let mut dx = rx * rx * (1.0 - (dy * dy) / (ry * ry));
                if dx != 0.0 {
                    dx = dx.abs().sqrt();
                }
                dx = rx - dx;
                if point.x - x > 0.0 {
                    dx = -dx;
                }
                pos.x += dx;
            }
            pos
        }
    }
}

/// `intersect-rect.js`.
pub(super) fn intersect_rect(x: f64, y: f64, width: f64, height: f64, point: P) -> P {
    let (dx, dy) = (point.x - x, point.y - y);
    let (mut w, mut h) = (width / 2.0, height / 2.0);
    let (sx, sy);
    if dy.abs() * w > dx.abs() * h {
        if dy < 0.0 {
            h = -h;
        }
        sx = if dy == 0.0 { 0.0 } else { h * dx / dy };
        sy = h;
    } else {
        if dx < 0.0 {
            w = -w;
        }
        sx = w;
        sy = if dx == 0.0 { 0.0 } else { w * dy / dx };
    }
    p(x + sx, y + sy)
}

/// `intersect-ellipse.js`.
fn intersect_ellipse(cx: f64, cy: f64, rx: f64, ry: f64, point: P) -> P {
    let (px, py) = (cx - point.x, cy - point.y);
    let det = (rx * rx * py * py + ry * ry * px * px).sqrt();
    let mut dx = (rx * ry * px / det).abs();
    if point.x < cx {
        dx = -dx;
    }
    let mut dy = (rx * ry * py / det).abs();
    if point.y < cy {
        dy = -dy;
    }
    p(cx + dx, cy + dy)
}

/// `intersect-line.js`: `None` when the segments do not intersect.
fn intersect_line(p1: P, p2: P, q1: P, q2: P) -> Option<P> {
    let a1 = p2.y - p1.y;
    let b1 = p1.x - p2.x;
    let c1 = p2.x * p1.y - p1.x * p2.y;
    let r3 = a1 * q1.x + b1 * q1.y + c1;
    let r4 = a1 * q2.x + b1 * q2.y + c1;
    if r3 != 0.0 && r4 != 0.0 && r3 * r4 > 0.0 {
        return None;
    }
    let a2 = q2.y - q1.y;
    let b2 = q1.x - q2.x;
    let c2 = q2.x * q1.y - q1.x * q2.y;
    let r1 = a2 * p1.x + b2 * p1.y + c2;
    let r2 = a2 * p2.x + b2 * p2.y + c2;
    if r1.abs() < 1e-6 && r2.abs() < 1e-6 && r1 * r2 > 0.0 {
        return None;
    }
    let denom = a1 * b2 - a2 * b1;
    if denom == 0.0 {
        return None;
    }
    Some(p((b1 * c2 - b2 * c1) / denom, (a2 * c1 - a1 * c2) / denom))
}

/// `intersect-polygon.js`; with no crossing it returns the node itself,
/// i.e. its centre.
pub(super) fn intersect_polygon(x: f64, y: f64, w: f64, h: f64, points: &[(f64, f64)], point: P) -> P {
    let min_x = points.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
    let min_y = points.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
    let left = x - w / 2.0 - min_x;
    let top = y - h / 2.0 - min_y;
    let mut hits = vec![];
    for i in 0..points.len() {
        let a = points[i];
        let b = points[if i < points.len() - 1 { i + 1 } else { 0 }];
        if let Some(hit) = intersect_line(p(x, y), point, p(left + a.0, top + a.1), p(left + b.0, top + b.1)) {
            hits.push(hit);
        }
    }
    if hits.is_empty() {
        return p(x, y);
    }
    // A consistent comparator on at most a few entries: a stable sort gives
    // V8's order.
    let dist = |q: &P| ((q.x - point.x) * (q.x - point.x) + (q.y - point.y) * (q.y - point.y)).sqrt();
    hits.sort_by(|a, b| {
        let (da, db) = (dist(a), dist(b));
        if da < db {
            std::cmp::Ordering::Less
        } else if da == db {
            std::cmp::Ordering::Equal
        } else {
            std::cmp::Ordering::Greater
        }
    });
    hits[0]
}

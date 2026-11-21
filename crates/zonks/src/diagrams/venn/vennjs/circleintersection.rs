//! venn.js `circleintersection.js`: circle overlaps and the area of the
//! intersection of several circles with its arcs.

use super::Circle;
use super::{Arc, Pt, SMALL, acos, atan2, cos, sin};
use std::f64::consts::PI;
use zonks_num::math::min as js_min;

pub(crate) fn distance(a: Pt, b: Pt) -> f64 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
}

pub(super) fn pt(c: &Circle) -> Pt {
    Pt { x: c.x, y: c.y }
}

/// `circleArea(r, width)`.
fn circle_area(r: f64, width: f64) -> f64 {
    r * r * acos(1.0 - width / r) - (r - width) * (width * (2.0 * r - width)).sqrt()
}

/// `circleOverlap(r1, r2, d)`.
pub(super) fn circle_overlap(r1: f64, r2: f64, d: f64) -> f64 {
    if d >= r1 + r2 {
        return 0.0;
    }
    if d <= (r1 - r2).abs() {
        return PI * js_min(r1, r2) * js_min(r1, r2);
    }
    let w1 = r1 - (d * d - r2 * r2 + r1 * r1) / (2.0 * d);
    let w2 = r2 - (d * d - r1 * r1 + r2 * r2) / (2.0 * d);
    circle_area(r1, w1) + circle_area(r2, w2)
}

/// `circleCircleIntersection(p1, p2)`.
pub(super) fn circle_circle_intersection(p1: &Circle, p2: &Circle) -> Vec<Pt> {
    let d = distance(pt(p1), pt(p2));
    let (r1, r2) = (p1.radius, p2.radius);
    if d >= r1 + r2 || d <= (r1 - r2).abs() {
        return vec![];
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h = (r1 * r1 - a * a).sqrt();
    let x0 = p1.x + (a * (p2.x - p1.x)) / d;
    let y0 = p1.y + (a * (p2.y - p1.y)) / d;
    let rx = -(p2.y - p1.y) * (h / d);
    let ry = -(p2.x - p1.x) * (h / d);
    vec![Pt { x: x0 + rx, y: y0 - ry }, Pt { x: x0 - rx, y: y0 + ry }]
}

#[derive(Clone, Copy)]
struct IPt {
    x: f64,
    y: f64,
    parent: [usize; 2],
    angle: f64,
}

/// `intersectionArea(circles, stats)`: the area and its arcs.
pub(crate) fn intersection_area(circles: &[Circle]) -> (f64, Vec<Arc>) {
    let mut points = vec![];
    for i in 0..circles.len() {
        for j in i + 1..circles.len() {
            for p in circle_circle_intersection(&circles[i], &circles[j]) {
                points.push(IPt {
                    x: p.x,
                    y: p.y,
                    parent: [i, j],
                    angle: 0.0,
                });
            }
        }
    }
    let contained = |p: &IPt| circles.iter().all(|c| distance(Pt { x: p.x, y: p.y }, pt(c)) < c.radius + SMALL);
    let mut inner: Vec<IPt> = points.into_iter().filter(contained).collect();
    let (mut arc_area, mut polygon_area) = (0.0, 0.0);
    let mut arcs = vec![];
    if inner.len() > 1 {
        // `getCenter`.
        let (mut cx, mut cy) = (0.0, 0.0);
        for p in &inner {
            cx += p.x;
            cy += p.y;
        }
        cx /= inner.len() as f64;
        cy /= inner.len() as f64;
        for p in &mut inner {
            p.angle = atan2(p.x - cx, p.y - cy);
        }
        // `(a, b) => b.angle - a.angle`, stable.
        inner.sort_by(|a, b| zonks_num::order::num(b.angle, a.angle));
        let mut p2 = inner[inner.len() - 1];
        for i in 0..inner.len() {
            let p1 = inner[i];
            polygon_area += (p2.x + p1.x) * (p1.y - p2.y);
            let mid = Pt {
                x: (p1.x + p2.x) / 2.0,
                y: (p1.y + p2.y) / 2.0,
            };
            let mut arc: Option<Arc> = None;
            for j in 0..2 {
                if p2.parent.contains(&p1.parent[j]) {
                    let circle = circles[p1.parent[j]];
                    let a1 = atan2(p1.x - circle.x, p1.y - circle.y);
                    let a2 = atan2(p2.x - circle.x, p2.y - circle.y);
                    let mut diff = a2 - a1;
                    if diff < 0.0 {
                        diff += 2.0 * PI;
                    }
                    let a = a2 - diff / 2.0;
                    let mut width = distance(
                        mid,
                        Pt {
                            x: circle.x + circle.radius * sin(a),
                            y: circle.y + circle.radius * cos(a),
                        },
                    );
                    if width > circle.radius * 2.0 {
                        width = circle.radius * 2.0;
                    }
                    if arc.is_none_or(|ar| ar.width > width) {
                        arc = Some(Arc {
                            circle,
                            width,
                            p1: Pt { x: p1.x, y: p1.y },
                            p2: Pt { x: p2.x, y: p2.y },
                            large: width > circle.radius,
                            sweep: true,
                        });
                    }
                }
            }
            if let Some(arc) = arc {
                arc_area += circle_area(arc.circle.radius, arc.width);
                arcs.push(arc);
                p2 = p1;
            }
        }
    } else {
        let mut smallest = circles[0];
        for c in &circles[1..] {
            if c.radius < smallest.radius {
                smallest = *c;
            }
        }
        let disjoint = circles
            .iter()
            .any(|c| distance(pt(c), pt(&smallest)) > (smallest.radius - c.radius).abs());
        if disjoint {
            arc_area = 0.0;
            polygon_area = 0.0;
        } else {
            arc_area = smallest.radius * smallest.radius * PI;
            arcs.push(Arc {
                circle: smallest,
                p1: Pt {
                    x: smallest.x,
                    y: smallest.y + smallest.radius,
                },
                p2: Pt {
                    x: smallest.x - SMALL,
                    y: smallest.y + smallest.radius,
                },
                width: smallest.radius * 2.0,
                large: true,
                sweep: true,
            });
        }
    }
    polygon_area /= 2.0;
    (arc_area + polygon_area, arcs)
}

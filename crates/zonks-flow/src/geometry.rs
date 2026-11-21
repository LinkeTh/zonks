//! Geometry uses physical (right, down) axes, including upright labels and titles.
use serde::{Deserialize, Serialize};

/// All geometric comparisons use this absolute tolerance.
pub const EPSILON: f64 = 1e-7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn distance(self, other: Self) -> f64 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }
    pub fn translated(self, by: Self) -> Self {
        Self::new(self.x + by.x, self.y + by.y)
    }
    pub fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}
impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
    pub fn valid(self) -> bool {
        self.width.is_finite() && self.height.is_finite() && self.width > 0.0 && self.height > 0.0
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Insets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}
impl Insets {
    pub const fn uniform(value: f64) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }
    pub fn valid(self) -> bool {
        [self.top, self.right, self.bottom, self.left].iter().all(|v| v.is_finite() && *v >= 0.0)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }
    pub fn from_center(p: Point, size: Size) -> Self {
        Self::new(p.x - size.width / 2.0, p.y - size.height / 2.0, size.width, size.height)
    }
    pub fn approx_eq(self, other: Self) -> bool {
        [
            (self.x, other.x),
            (self.y, other.y),
            (self.width, other.width),
            (self.height, other.height),
        ]
        .iter()
        .all(|(a, b)| (a - b).abs() <= EPSILON)
    }
    pub fn right(self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(self) -> f64 {
        self.y + self.height
    }
    pub fn center(self) -> Point {
        Point::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
    pub fn size(self) -> Size {
        Size::new(self.width, self.height)
    }
    pub fn valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.right().is_finite()
            && self.bottom().is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.width >= 0.0
            && self.height >= 0.0
    }
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x - EPSILON && p.x <= self.right() + EPSILON && p.y >= self.y - EPSILON && p.y <= self.bottom() + EPSILON
    }
    pub fn contains_rect(self, r: Self) -> bool {
        self.contains(Point::new(r.x, r.y)) && self.contains(Point::new(r.right(), r.bottom()))
    }
    pub fn interior(self, p: Point) -> bool {
        p.x > self.x + EPSILON && p.x < self.right() - EPSILON && p.y > self.y + EPSILON && p.y < self.bottom() - EPSILON
    }
    pub fn overlaps(self, r: Self) -> bool {
        self.x < r.right() - EPSILON && r.x < self.right() - EPSILON && self.y < r.bottom() - EPSILON && r.y < self.bottom() - EPSILON
    }
    pub fn inflate(self, d: f64) -> Self {
        Self::new(self.x - d, self.y - d, self.width + 2.0 * d, self.height + 2.0 * d)
    }
    pub fn inset(self, i: Insets) -> Self {
        Self::new(
            self.x + i.left,
            self.y + i.top,
            self.width - i.left - i.right,
            self.height - i.top - i.bottom,
        )
    }
    pub fn translated(self, p: Point) -> Self {
        Self::new(self.x + p.x, self.y + p.y, self.width, self.height)
    }
    pub fn union(self, r: Self) -> Self {
        let x = self.x.min(r.x);
        let y = self.y.min(r.y);
        Self::new(x, y, self.right().max(r.right()) - x, self.bottom().max(r.bottom()) - y)
    }
    /// True only when an axis-aligned segment penetrates the open rectangle.
    pub fn intersects_segment(self, a: Point, b: Point) -> bool {
        if (a.x - b.x).abs() <= EPSILON {
            a.x > self.x + EPSILON && a.x < self.right() - EPSILON && a.y.min(b.y) < self.bottom() - EPSILON && a.y.max(b.y) > self.y + EPSILON
        } else if (a.y - b.y).abs() <= EPSILON {
            a.y > self.y + EPSILON && a.y < self.bottom() - EPSILON && a.x.min(b.x) < self.right() - EPSILON && a.x.max(b.x) > self.x + EPSILON
        } else {
            true
        }
    }
}
pub fn orthogonal(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= EPSILON || (a.y - b.y).abs() <= EPSILON
}
/// Signed line distance in the same units as the crossing tolerance.
fn line_side(p: Point, q: Point, r: Point) -> f64 {
    let length = p.distance(q);
    if length <= EPSILON {
        return 0.0;
    }
    ((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)) / length
}
/// Whether segments `ab` and `cd` cross at one point that lies inside both
/// by more than `EPSILON`: the crossing of layout measurement (engine
/// metrics and routed refinement alike). Touching,
/// overlapping and end-to-end segments do not cross.
pub fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let opposite = |s: f64, t: f64| (s > EPSILON && t < -EPSILON) || (s < -EPSILON && t > EPSILON);
    opposite(line_side(a, b, c), line_side(a, b, d)) && opposite(line_side(c, d, a), line_side(c, d, b))
}
/// Crossings between two routes, each simplified first (a crossing at a
/// straight continuation's joint counts once).
pub fn route_crossings(a: &[Point], b: &[Point]) -> usize {
    simplified_crossings(&crossing_points(a), &crossing_points(b))
}
/// `route_crossings` of two already simplified routes.
fn simplified_crossings(a: &[Point], b: &[Point]) -> usize {
    a.windows(2)
        .map(|p| b.windows(2).filter(|q| segments_cross(p[0], p[1], q[0], q[1])).count())
        .sum()
}
/// Routes simplified once, with their bounds and their segments by
/// direction, for counting crossings between many pairs (`route_crossings`
/// per pair, without its copies and most of its tests).
pub(crate) struct SimplifiedRoutes {
    routes: Vec<Simplified>,
}
/// One route of [`SimplifiedRoutes`].
struct Simplified {
    points: Vec<Point>,
    /// Left, top, right and bottom.
    bounds: [f64; 4],
    /// The segments that are exactly horizontal, as (y, lower x, higher x,
    /// first point's index); `vertical` likewise as (x, lower y, higher y).
    horizontal: Vec<(f64, f64, f64, usize)>,
    vertical: Vec<(f64, f64, f64, usize)>,
    /// The first points of every other segment.
    slanted: Vec<usize>,
}
impl Simplified {
    fn new(points: &[Point]) -> Self {
        let points = crossing_points(points);
        let bounds = points.iter().fold(
            [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY],
            |[x0, y0, x1, y1], p| [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)],
        );
        let (mut horizontal, mut vertical, mut slanted) = (vec![], vec![], vec![]);
        for (i, w) in points.windows(2).enumerate() {
            // Exactly: `segments_cross` then reads one coordinate alone.
            if w[0].y == w[1].y {
                horizontal.push((w[0].y, w[0].x.min(w[1].x), w[0].x.max(w[1].x), i));
            } else if w[0].x == w[1].x {
                vertical.push((w[0].x, w[0].y.min(w[1].y), w[0].y.max(w[1].y), i));
            } else {
                slanted.push(i);
            }
        }
        Self {
            points,
            bounds,
            horizontal,
            vertical,
            slanted,
        }
    }
    fn segment(&self, i: usize) -> (Point, Point) {
        (self.points[i], self.points[i + 1])
    }
    /// The crossings of this route's horizontal segments with `other`'s
    /// vertical ones. `segments_cross` holds for such a pair only where
    /// each segment's line lies strictly inside the other's range (the
    /// sides it compares are that coordinate's differences, times one
    /// sign), so only those pairs are tested.
    #[cfg(test)]
    fn across(&self, other: &Self) -> usize {
        let mut count = 0;
        for &(y, left, right, i) in &self.horizontal {
            for &(x, top, bottom, j) in &other.vertical {
                if x > left && x < right && y > top && y < bottom {
                    let ((a, b), (c, d)) = (self.segment(i), other.segment(j));
                    count += usize::from(segments_cross(a, b, c, d));
                }
            }
        }
        count
    }
    /// The crossings of this route's slanted segments with all of
    /// `other`'s, and of its other segments with `other`'s slanted ones.
    fn slanting(&self, other: &Self) -> usize {
        let cross = |i: usize, j: usize| {
            let ((a, b), (c, d)) = (self.segment(i), other.segment(j));
            usize::from(segments_cross(a, b, c, d))
        };
        let all = other.points.len().saturating_sub(1);
        let slanted: usize = (self.slanted.iter()).map(|&i| (0..all).map(|j| cross(i, j)).sum::<usize>()).sum();
        let straight = self.horizontal.iter().chain(&self.vertical);
        slanted
            + straight
                .map(|s| other.slanted.iter().map(|&j| cross(s.3, j)).sum::<usize>())
                .sum::<usize>()
    }
}
impl SimplifiedRoutes {
    pub(crate) fn new<'a>(routes: impl IntoIterator<Item = &'a [Point]>) -> Self {
        Self {
            routes: routes.into_iter().map(Simplified::new).collect(),
        }
    }
    /// `route_crossings` of routes `i` and `j`. A proper crossing lies
    /// inside both routes' bounds, so routes whose bounds are clearly apart
    /// (by more than a unit, far beyond rounding) have none. Two exactly
    /// horizontal segments never cross, nor two exactly vertical ones
    /// (both ends of one lie on one side of the other), so only the pairs
    /// of one and the other are tested, with every slanted segment's.
    /// It adds the segment pairs of the two routes to `tests` (for the
    /// work meter), whichever of them it tested.
    #[cfg(test)]
    pub(crate) fn crossings_tested(&self, i: usize, j: usize, tests: &mut u64) -> usize {
        let (a, b) = (&self.routes[i], &self.routes[j]);
        let (p, q) = (a.bounds, b.bounds);
        if p[0] > q[2] + 1.0 || q[0] > p[2] + 1.0 || p[1] > q[3] + 1.0 || q[1] > p[3] + 1.0 {
            return 0;
        }
        let segments = |r: &Simplified| r.points.len().saturating_sub(1) as u64;
        *tests = tests.saturating_add(segments(a).saturating_mul(segments(b)));
        a.across(b) + b.across(a) + a.slanting(b)
    }
    /// `crossings_tested` without the crossings of exactly horizontal with
    /// exactly vertical segments (`straight_crossings` counts those).
    pub(crate) fn slanted_tested(&self, i: usize, j: usize, tests: &mut u64) -> usize {
        let (a, b) = (&self.routes[i], &self.routes[j]);
        let (p, q) = (a.bounds, b.bounds);
        if p[0] > q[2] + 1.0 || q[0] > p[2] + 1.0 || p[1] > q[3] + 1.0 || q[1] > p[3] + 1.0 {
            return 0;
        }
        let segments = |r: &Simplified| r.points.len().saturating_sub(1) as u64;
        *tests = tests.saturating_add(segments(a).saturating_mul(segments(b)));
        if a.slanted.is_empty() && b.slanted.is_empty() {
            return 0;
        }
        a.slanting(b)
    }
    /// The crossings of every route's horizontal segments with every other
    /// route's vertical ones: the `across` parts of `crossings_tested` over
    /// all pairs. A crossing lies inside both routes' bounds, so pairs
    /// whose bounds are apart add none there; here the vertical segments,
    /// sorted by x, give each horizontal one those strictly inside its
    /// range (`across`'s test) without visiting the others.
    pub(crate) fn straight_crossings(&self) -> usize {
        let mut vertical: Vec<(f64, f64, f64, usize, usize)> = (self.routes.iter().enumerate())
            .flat_map(|(r, route)| (route.vertical.iter()).map(move |&(x, top, bottom, j)| (x, top, bottom, j, r)))
            // A NaN x passes no range test (and would break the order).
            .filter(|v| !v.0.is_nan())
            .collect();
        vertical.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut count = 0;
        for (r, route) in self.routes.iter().enumerate() {
            for &(y, left, right, i) in &route.horizontal {
                let start = vertical.partition_point(|v| v.0 <= left);
                let inside = vertical[start..].iter().take_while(|v| v.0 < right);
                for &(x, top, bottom, j, s) in inside {
                    if s != r && x > left && y > top && y < bottom {
                        let ((a, b), (c, d)) = (route.segment(i), self.routes[s].segment(j));
                        count += usize::from(segments_cross(a, b, c, d));
                    }
                }
            }
        }
        count
    }
}
/// Remove duplicate points and straight continuations on an orthogonal route, preserving U-turns.
pub fn simplify(points: &mut Vec<Point>) {
    *points = simplified(points, |a, _, c| orthogonal(a, c));
}

/// Crossing measurements also accept slanted segments.
pub(crate) fn crossing_points(points: &[Point]) -> Vec<Point> {
    simplified(points, |a, b, c| orthogonal(a, c) || line_side(a, c, b).abs() <= EPSILON)
}

fn simplified(points: &[Point], aligned: impl Fn(Point, Point, Point) -> bool) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last().is_some_and(|q| p.distance(*q) <= EPSILON) {
            continue;
        }
        while out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            if aligned(a, b, p) && (a.distance(b) + b.distance(p) - a.distance(p)).abs() <= EPSILON {
                out.pop();
            } else {
                break;
            }
        }
        out.push(p);
    }
    out
}

#[cfg(test)]
mod tests;

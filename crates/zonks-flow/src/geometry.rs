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
/// Crossings of a route with itself, simplified first: each pair of its
/// segments that are not neighbours and cross (a loop turning back across
/// its own first leg).
pub fn self_crossings(route: &[Point]) -> usize {
    let points = crossing_points(route);
    let segments: Vec<&[Point]> = points.windows(2).collect();
    (0..segments.len())
        .map(|i| {
            let (a, b) = (segments[i][0], segments[i][1]);
            (segments.iter().skip(i + 2)).filter(|q| segments_cross(a, b, q[0], q[1])).count()
        })
        .sum()
}
/// The track length two or more distinct routes run along together: the
/// overlap of their horizontal and vertical segments on one line (within
/// `tolerance` of it), each physical interval counted once, however many
/// routes share it, departures and arrivals at a shared dock included.
pub fn shared_track_length<'a>(routes: impl IntoIterator<Item = &'a [Point]>, tolerance: f64) -> f64 {
    // (vertical, the line's coordinate, from, to, route)
    let mut runs: Vec<(bool, f64, f64, f64, usize)> = vec![];
    for (owner, route) in routes.into_iter().enumerate() {
        for w in route.windows(2) {
            let (a, b) = (w[0], w[1]);
            if (a.y - b.y).abs() <= tolerance && (a.x - b.x).abs() > tolerance {
                runs.push((false, (a.y + b.y) / 2.0, a.x.min(b.x), a.x.max(b.x), owner));
            } else if (a.x - b.x).abs() <= tolerance && (a.y - b.y).abs() > tolerance {
                runs.push((true, (a.x + b.x) / 2.0, a.y.min(b.y), a.y.max(b.y), owner));
            }
        }
    }
    runs.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
    let mut total = 0.0;
    let mut start = 0;
    while start < runs.len() {
        // One line: runs whose coordinates chain within the tolerance.
        let mut end = start + 1;
        while end < runs.len() && runs[end].0 == runs[start].0 && runs[end].1 - runs[end - 1].1 <= tolerance {
            end += 1;
        }
        total += shared_on_line(&runs[start..end]);
        start = end;
    }
    total
}
/// The length of a line's runs `(_, _, from, to, route)` covered by at least
/// two distinct routes.
fn shared_on_line(runs: &[(bool, f64, f64, f64, usize)]) -> f64 {
    if runs.len() < 2 {
        return 0.0;
    }
    // Sweep the ends; a route's own overlapping runs count once.
    let mut ends: Vec<(f64, bool, usize)> = runs.iter().flat_map(|r| [(r.2, true, r.4), (r.3, false, r.4)]).collect();
    ends.sort_by(|p, q| p.0.total_cmp(&q.0).then(q.1.cmp(&p.1)));
    let mut open: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    let (mut shared, mut last) = (0.0, f64::NEG_INFINITY);
    for (at, opens, route) in ends {
        if open.len() >= 2 {
            shared += at - last;
        }
        last = at;
        if opens {
            *open.entry(route).or_default() += 1;
        } else if let Some(n) = open.get_mut(&route) {
            *n -= 1;
            if *n == 0 {
                open.remove(&route);
            }
        }
    }
    shared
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
/// A parallel segment's fixed coordinate, open range, point and route indices.
type IndexedSegment = (f64, f64, f64, usize, usize);

struct CrossingIndex {
    vertical: Vec<IndexedSegment>,
    horizontal: Vec<IndexedSegment>,
    /// Crossings with the current route, saturated at two for each other route.
    counts: Vec<u8>,
}

/// Upper bound for a binary search and its final range-bound check.
fn probe_cost(entries: usize) -> u64 {
    u64::from(usize::BITS - entries.leading_zeros()) + 1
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
    /// Bounds separated by a whole unit are safely outside rounding noise.
    /// For an overlapping pair charge every segment pair, whichever directions cross.
    fn overlapping(&self, other: &Self, tests: &mut u64) -> bool {
        let (p, q) = (self.bounds, other.bounds);
        if p[0] > q[2] + 1.0 || q[0] > p[2] + 1.0 || p[1] > q[3] + 1.0 || q[1] > p[3] + 1.0 {
            return false;
        }
        let segments = |r: &Simplified| r.points.len().saturating_sub(1) as u64;
        *tests = tests.saturating_add(segments(self).saturating_mul(segments(other)));
        true
    }
    /// The crossings of this route's horizontal segments with `other`'s
    /// vertical ones. `segments_cross` holds for such a pair only where
    /// each segment's line lies strictly inside the other's range (the
    /// sides it compares are that coordinate's differences, times one
    /// sign), so only those pairs are tested.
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
    fn crossings_tested(&self, i: usize, j: usize, tests: &mut u64) -> usize {
        let (a, b) = (&self.routes[i], &self.routes[j]);
        if !a.overlapping(b, tests) {
            return 0;
        }
        a.across(b) + b.across(a) + a.slanting(b)
    }
    /// Count each repeatedly crossing pair once. Work is bounded by the
    /// same pair and overlapping-segment charges as total measurement.
    /// No table proportional to the number of crossing pairs is needed.
    pub(crate) fn double_pairs(&self) -> Result<usize, crate::diagnostics::LayoutError> {
        use crate::meter::{self, Stage};
        let n = self.routes.len();
        meter::charge(meter::pair_units(n), Stage::Measurement)?;
        let segments = self.routes.iter().map(|r| r.horizontal.len() + r.vertical.len()).sum::<usize>();
        // Pay for the two sorted axes only after the pairwise scan has done
        // comparable overlapping-segment work. Disjoint routes never need them.
        let mut setup_work = (segments as u64).saturating_mul(probe_cost(segments));
        let mut index: Option<CrossingIndex> = None;
        let mut doubles = 0;
        for i in 0..n {
            let mut tests = 0;
            doubles += match &mut index {
                None => self.pairwise_doubles(i, &mut tests),
                Some(index) => self.indexed_doubles(i, &index.vertical, &index.horizontal, &mut index.counts, &mut tests),
            };
            meter::charge(tests / meter::SEGMENT_TESTS_PER_UNIT, Stage::Measurement)?;
            if index.is_none() && tests > 0 && segments > 0 && i + 2 < n {
                setup_work = setup_work.saturating_sub(tests);
                if setup_work == 0 {
                    index = Some(CrossingIndex {
                        vertical: self.ordered_segments(|r| &r.vertical),
                        horizontal: self.ordered_segments(|r| &r.horizontal),
                        counts: vec![0u8; n],
                    });
                }
            }
        }
        Ok(doubles)
    }

    fn pairwise_doubles(&self, i: usize, tests: &mut u64) -> usize {
        (i + 1..self.routes.len()).filter(|&j| self.crossings_tested(i, j, tests) >= 2).count()
    }

    fn indexed_doubles(&self, i: usize, vertical: &[IndexedSegment], horizontal: &[IndexedSegment], counts: &mut [u8], tests: &mut u64) -> usize {
        let route = &self.routes[i];
        let mut doubles = 0;
        for (j, count) in counts.iter_mut().enumerate().skip(i + 1) {
            let slanted = self.slanted_tested(i, j, tests);
            *count = slanted.min(2) as u8;
            doubles += usize::from(*count == 2);
        }
        if *tests == 0 {
            return 0;
        }
        let mut crossed = |j| {
            let count: &mut u8 = &mut counts[j];
            if *count < 2 {
                *count += 1;
                doubles += usize::from(*count == 2);
            }
        };
        // A range on one axis can also contain distant routes on the other.
        // Bound its binary searches and visits by the row's pair and segment work.
        let mut remaining = (self.routes.len() as u64).saturating_add(*tests);
        if self.scan_crossings(route, &route.horizontal, vertical, |j| j > i, &mut crossed, Some(&mut remaining))
            && self.scan_crossings(route, &route.vertical, horizontal, |j| j > i, &mut crossed, Some(&mut remaining))
        {
            doubles
        } else {
            self.pairwise_doubles(i, &mut 0)
        }
    }
    /// `crossings_tested` without the crossings of exactly horizontal with
    /// exactly vertical segments (`straight_crossings` counts those).
    pub(crate) fn slanted_tested(&self, i: usize, j: usize, tests: &mut u64) -> usize {
        let (a, b) = (&self.routes[i], &self.routes[j]);
        if !a.overlapping(b, tests) || (a.slanted.is_empty() && b.slanted.is_empty()) {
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
        let vertical = self.ordered_segments(|r| &r.vertical);
        let mut count = 0;
        for (i, route) in self.routes.iter().enumerate() {
            self.scan_crossings(route, &route.horizontal, &vertical, |j| j != i, |_| count += 1, None);
        }
        count
    }

    /// All parallel segments, sorted by their fixed coordinate.
    fn ordered_segments(&self, axis: impl Fn(&Simplified) -> &[(f64, f64, f64, usize)]) -> Vec<IndexedSegment> {
        let mut segments: Vec<_> = self
            .routes
            .iter()
            .enumerate()
            .flat_map(|(r, route)| axis(route).iter().map(move |&(at, lo, hi, j)| (at, lo, hi, j, r)))
            .filter(|s| !s.0.is_nan())
            .collect();
        segments.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        segments
    }

    /// Visit each proper crossing of one route's parallel segments, in either axis.
    fn scan_crossings(
        &self,
        route: &Simplified,
        segments: &[(f64, f64, f64, usize)],
        perpendicular: &[IndexedSegment],
        include: impl Fn(usize) -> bool,
        mut crossed: impl FnMut(usize),
        mut remaining: Option<&mut u64>,
    ) -> bool {
        if perpendicular.is_empty() {
            return true;
        }
        let probes = probe_cost(perpendicular.len());
        for &(at, low, high, i) in segments {
            if let Some(left) = remaining.as_deref_mut() {
                let Some(next) = left.checked_sub(probes) else { return false };
                *left = next;
            }
            let start = perpendicular.partition_point(|s| s.0 <= low);
            for &(other_at, other_low, other_high, j, other) in perpendicular[start..].iter().take_while(|s| s.0 < high) {
                if let Some(left) = remaining.as_deref_mut() {
                    if *left == 0 {
                        return false;
                    }
                    *left -= 1;
                }
                if include(other) && other_at > low && at > other_low && at < other_high {
                    let ((a, b), (c, d)) = (route.segment(i), self.routes[other].segment(j));
                    if segments_cross(a, b, c, d) {
                        crossed(other);
                    }
                }
            }
        }
        true
    }
}
/// Remove duplicate points and straight continuations on an orthogonal route, preserving U-turns.
pub fn simplify(points: &mut Vec<Point>) {
    simplify_in_place(points, |a, _, c| orthogonal(a, c));
}

/// Crossing measurements also accept slanted segments.
pub(crate) fn crossing_points(points: &[Point]) -> Vec<Point> {
    let mut points = points.to_vec();
    simplify_in_place(&mut points, |a, b, c| orthogonal(a, c) || line_side(a, c, b).abs() <= EPSILON);
    points
}

fn simplify_in_place(points: &mut Vec<Point>, aligned: impl Fn(Point, Point, Point) -> bool) {
    // The points kept so far form a stack in the already-read prefix.
    let mut kept = 0;
    for i in 0..points.len() {
        let p = points[i];
        if kept > 0 && p.distance(points[kept - 1]) <= EPSILON {
            continue;
        }
        while kept >= 2 {
            let a = points[kept - 2];
            let b = points[kept - 1];
            if aligned(a, b, p) && (a.distance(b) + b.distance(p) - a.distance(p)).abs() <= EPSILON {
                kept -= 1;
            } else {
                break;
            }
        }
        points[kept] = p;
        kept += 1;
    }
    points.truncate(kept);
}

#[cfg(test)]
mod tests;

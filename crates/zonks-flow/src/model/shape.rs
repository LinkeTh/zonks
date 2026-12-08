//! Node outlines (`Shape`): their extents, borders, normals and dock points.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Rectangle,
    /// A rectangle including a caption above or below its body. Left and
    /// right docks stay on the body, between these fractions of its height.
    CaptionedRectangle {
        body_top: f64,
        body_bottom: f64,
    },
    Diamond,
    Ellipse,
    /// Simple polygon in normalized outline coordinates [0, 1].
    Polygon(Vec<Point>),
    /// Elliptic cap depth as a fraction of height (0 < depth <= 0.5).
    Cylinder {
        depth: f64,
    },
    /// Elliptic cap depth as a fraction of width.
    HorizontalCylinder {
        depth: f64,
    },
}
impl Shape {
    /// Where the horizontal and vertical docking lines meet. A caption
    /// extends the obstacle without moving the body's horizontal centerline.
    pub fn dock_center(&self, outline: Rect) -> Point {
        let mut center = outline.center();
        if let Self::CaptionedRectangle { body_top, body_bottom } = self {
            center.y = outline.y + outline.height * ((body_top + body_bottom) / 2.0);
        }
        center
    }

    /// The part of the side available for docking, in fractions of the box.
    pub fn extent(&self, side: Side) -> (f64, f64) {
        match self {
            Self::CaptionedRectangle { body_top, body_bottom } if matches!(side, Side::Left | Side::Right) => (*body_top, *body_bottom),
            Self::Polygon(vertices) => {
                let horizontal = matches!(side, Side::Left | Side::Right);
                let (low, high) = vertices
                    .iter()
                    .map(|p| if horizontal { p.y } else { p.x })
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
                if high > low { (low.max(0.0), high.min(1.0)) } else { (0.0, 1.0) }
            }
            _ => (0.0, 1.0),
        }
    }
    /// The part of a side's axis where a port's ray meets the outline on
    /// the side's own half (beyond the box's center along the side's
    /// normal), within `extent`, for convex outlines (the hull of the
    /// outline's part on that half; a waist leaves a gap it covers): a slanted edge (a parallelogram's) leaves
    /// the part of a side's axis toward its far corner to the adjacent
    /// side, where a dock lies on the other half. Docking keeps the ports
    /// of a side holding a requested end there (`docks::Docks::build`):
    /// a requested side docks beyond the center (`validate::sides`).
    pub fn facing_extent(&self, side: Side) -> (f64, f64) {
        match self {
            Self::Polygon(vertices) => {
                // (across, along): the coordinate along the side's axis and
                // the one along its normal, oriented outward.
                let split = |p: &Point| match side {
                    Side::Top => (p.x, 0.5 - p.y),
                    Side::Bottom => (p.x, p.y - 0.5),
                    Side::Left => (p.y, 0.5 - p.x),
                    Side::Right => (p.y, p.x - 0.5),
                };
                let mut on_half = vec![];
                for (a, b) in vertices.iter().zip(vertices.iter().cycle().skip(1)).take(vertices.len()) {
                    let ((au, an), (bu, bn)) = (split(a), split(b));
                    if an >= 0.0 {
                        on_half.push(au);
                    }
                    if bn >= 0.0 {
                        on_half.push(bu);
                    }
                    // Where the edge crosses the center line.
                    if (an < 0.0) != (bn < 0.0) {
                        on_half.push(au + (bu - au) * an / (an - bn));
                    }
                }
                let (low, high) = on_half
                    .into_iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
                if high > low { (low.max(0.0), high.min(1.0)) } else { self.extent(side) }
            }
            _ => self.extent(side),
        }
    }
    pub fn attachment(&self, r: Rect, side: Side, fraction: f64) -> Point {
        self.attachment_within(r, side, fraction, || self.extent(side))
    }
    /// `attachment` given the side's `extent` (read by a polygon only), for
    /// asking one side many times (`docks::diagonal`).
    pub(crate) fn attachment_within(&self, r: Rect, side: Side, fraction: f64, extent: impl FnOnce() -> (f64, f64)) -> Point {
        let p = side.point(r, fraction);
        let c = r.center();
        let u = (p.x - c.x) / (r.width / 2.0);
        let v = (p.y - c.y) / (r.height / 2.0);
        match self {
            Self::Polygon(vertices) => {
                // A hit just past a vertex (a measured vertex a rounding
                // error off the side's middle) must stay on the outline:
                // the outermost hit.
                let least = matches!(side, Side::Left | Side::Top);
                let mut v: f64 = if least { 1.0 } else { 0.0 };
                let horizontal = matches!(side, Side::Left | Side::Right);
                // A measured outline need not span its box (a subroutine's
                // inner frame): beyond the outline's extent along the side
                // the ray would miss it, so it meets the outline's end.
                // Docking allocates within the extent.
                let (low, high) = extent();
                let at = fraction.clamp(low, high);
                for (a, b) in vertices.iter().zip(vertices.iter().cycle().skip(1)).take(vertices.len()) {
                    let (av, bv) = if horizontal { (a.y, b.y) } else { (a.x, b.x) };
                    if (bv - av).abs() <= EPSILON {
                        continue;
                    }
                    let t = (at - av) / (bv - av);
                    if (-EPSILON..=1.0 + EPSILON).contains(&t) {
                        let hit = if horizontal { a.x + t * (b.x - a.x) } else { a.y + t * (b.y - a.y) };
                        v = if least { v.min(hit) } else { v.max(hit) };
                    }
                }
                let v = v.clamp(0.0, 1.0);
                if horizontal {
                    Point::new(r.x + v * r.width, r.y + at * r.height)
                } else {
                    Point::new(r.x + at * r.width, r.y + v * r.height)
                }
            }
            Self::Cylinder { depth } => match side {
                Side::Top | Side::Bottom => Point::new(p.x, c.y + v * (0.5 - depth + depth * (1.0 - u * u).max(0.0).sqrt()) * r.height),
                _ => {
                    let cap = ((v.abs() - 1.0 + 2.0 * depth) / (2.0 * depth)).max(0.0);
                    Point::new(c.x + u * (1.0 - cap * cap).max(0.0).sqrt() * r.width / 2.0, p.y)
                }
            },
            Self::HorizontalCylinder { depth } => {
                let q = Self::Cylinder { depth: *depth }.attachment(
                    Rect::new(r.y, r.x, r.height, r.width),
                    match side {
                        Side::Top => Side::Left,
                        Side::Bottom => Side::Right,
                        Side::Left => Side::Top,
                        Side::Right => Side::Bottom,
                    },
                    fraction,
                );
                Point::new(q.y, q.x)
            }
            Self::Rectangle => p,
            Self::CaptionedRectangle { .. } => {
                let (lo, hi) = self.extent(side);
                side.point(r, fraction.clamp(lo, hi))
            }
            Self::Diamond => match side {
                Side::Top | Side::Bottom => Point::new(p.x, c.y + v * (1.0 - u.abs()) * r.height / 2.0),
                _ => Point::new(c.x + u * (1.0 - v.abs()) * r.width / 2.0, p.y),
            },
            Self::Ellipse => match side {
                Side::Top | Side::Bottom => Point::new(p.x, c.y + v * (1.0 - u * u).max(0.0).sqrt() * r.height / 2.0),
                _ => Point::new(c.x + u * (1.0 - v * v).max(0.0).sqrt() * r.width / 2.0, p.y),
            },
        }
    }
    pub fn on_outline(&self, r: Rect, p: Point) -> bool {
        if !r.contains(p) {
            return false;
        }
        let x = (p.x - r.center().x).abs() / (r.width / 2.0);
        let y = (p.y - r.center().y).abs() / (r.height / 2.0);
        if matches!(self, Self::Polygon(_) | Self::Cylinder { .. } | Self::HorizontalCylinder { .. }) {
            return [Side::Top, Side::Right, Side::Bottom, Side::Left].iter().any(|&side| {
                let fraction = if matches!(side, Side::Top | Side::Bottom) {
                    (p.x - r.x) / r.width
                } else {
                    (p.y - r.y) / r.height
                };
                self.attachment(r, side, fraction).distance(p) <= EPSILON * 10.0 * r.width.max(r.height).max(1.0)
            });
        }
        let v = match self {
            Self::Rectangle => x.max(y),
            Self::CaptionedRectangle { body_top, body_bottom } => {
                let along = (p.y - r.y) / r.height;
                if y < 1.0 - EPSILON * 10.0 && (along < body_top - EPSILON || along > body_bottom + EPSILON) {
                    return false;
                }
                x.max(y)
            }
            Self::Diamond => x + y,
            Self::Ellipse => x * x + y * y,
            _ => unreachable!(),
        };
        (v - 1.0).abs() <= EPSILON * 10.0
    }
    /// The outward unit normals of the outline at `p` (a point on it):
    /// equal on a smooth part, the two adjacent edges' normals at a corner.
    pub(crate) fn normals(&self, r: Rect, p: Point) -> Normals {
        self.outline(r).normals(p)
    }
    /// The outline in `r`, for queries at many points (`Outline`).
    pub(crate) fn outline(&self, r: Rect) -> Outline<'_> {
        let unit: &[Point] = match self {
            Self::Rectangle | Self::CaptionedRectangle { .. } => {
                &[Point::new(0.0, 0.0), Point::new(1.0, 0.0), Point::new(1.0, 1.0), Point::new(0.0, 1.0)]
            }
            Self::Diamond => &[Point::new(0.5, 0.0), Point::new(1.0, 0.5), Point::new(0.5, 1.0), Point::new(0.0, 0.5)],
            Self::Polygon(vertices) => vertices,
            _ => {
                return Outline {
                    shape: self,
                    r,
                    polygon: None,
                };
            }
        };
        let real = unit.iter().map(|v| Point::new(r.x + v.x * r.width, r.y + v.y * r.height)).collect();
        Outline {
            shape: self,
            r,
            polygon: Some(RealPolygon::new(real, EPSILON * 10.0 * r.width.max(r.height).max(1.0))),
        }
    }
    /// Whether the outline crosses itself at `p` (a self-crossing polygon's
    /// crossing, the hourglass's waist, which can be a side's only point).
    pub(crate) fn crosses_at(&self, r: Rect, p: Point) -> bool {
        let Self::Polygon(vertices) = self else {
            return false;
        };
        let real: Vec<Point> = vertices.iter().map(|v| Point::new(r.x + v.x * r.width, r.y + v.y * r.height)).collect();
        leaves_crossing(&real, p, Point::new(1.0, 0.0), EPSILON * 10.0 * r.width.max(r.height).max(1.0)).is_some()
    }
    /// Whether a route leaving the outline at `p` in `direction` moves away
    /// from it (`Outline::faces_outward`).
    pub(crate) fn faces_outward(&self, r: Rect, p: Point, direction: Point) -> bool {
        self.outline(r).faces_outward(p, direction)
    }
}
/// A shape's outline in its box, for queries at many points: a polygonal
/// one's vertices in real coordinates and what does not depend on the
/// point (`RealPolygon`), computed once.
pub(crate) struct Outline<'a> {
    shape: &'a Shape,
    r: Rect,
    polygon: Option<RealPolygon>,
}
impl Outline<'_> {
    /// `Shape::normals`.
    pub(crate) fn normals(&self, p: Point) -> Normals {
        if let Some(polygon) = &self.polygon {
            return polygon.normals(p);
        }
        let r = self.r;
        let unit = |x: f64, y: f64| {
            let l = libm::hypot(x, y);
            if l > 0.0 { Point::new(x / l, y / l) } else { Point::default() }
        };
        let smooth = |n: Point| Normals { a: n, b: n, reflex: false };
        let c = r.center();
        // The normal of an axis-aligned ellipse around `center`.
        let ellipse = |center: Point, a: f64, b: f64| smooth(unit((p.x - center.x) / (a * a), (p.y - center.y) / (b * b)));
        match self.shape {
            Shape::Ellipse => ellipse(c, r.width / 2.0, r.height / 2.0),
            Shape::Cylinder { depth } => {
                // Elliptic caps (the upper half of the top ellipse, the
                // lower half of the bottom one) joined by straight sides.
                let b = depth.clamp(0.0, 0.5) * r.height;
                if b <= EPSILON {
                    return Shape::Rectangle.normals(r, p);
                }
                let (top, bottom) = (r.y + b, r.bottom() - b);
                if p.y < top {
                    ellipse(Point::new(c.x, top), r.width / 2.0, b)
                } else if p.y > bottom {
                    ellipse(Point::new(c.x, bottom), r.width / 2.0, b)
                } else {
                    smooth(Point::new(if p.x < c.x { -1.0 } else { 1.0 }, 0.0))
                }
            }
            Shape::HorizontalCylinder { depth } => {
                let flip = |q: Point| Point::new(q.y, q.x);
                let n = Shape::Cylinder { depth: *depth }.normals(Rect::new(r.y, r.x, r.height, r.width), flip(p));
                Normals {
                    a: flip(n.a),
                    b: flip(n.b),
                    reflex: n.reflex,
                }
            }
            Shape::Rectangle | Shape::CaptionedRectangle { .. } | Shape::Diamond | Shape::Polygon(_) => unreachable!(),
        }
    }
    /// Whether a route leaving the outline at `p` in `direction` moves away
    /// from it: along the outward normal on a smooth part (positive
    /// component). At a corner it must point outward from both adjacent
    /// edges (positive along both normals), or, at a convex corner, lie
    /// within the closed cone of the two normals. Tangential and inward
    /// directions are rejected; at a nearly flat vertex (a polygonal
    /// curve) the rule approaches the smooth one. Where a polygon crosses
    /// itself the direction must run into a wedge outside the region
    /// (`leaves_crossing`).
    pub(crate) fn faces_outward(&self, p: Point, direction: Point) -> bool {
        const TOLERANCE: f64 = 1e-9;
        let l = libm::hypot(direction.x, direction.y);
        if l.is_nan() || l <= EPSILON {
            return false;
        }
        let d = Point::new(direction.x / l, direction.y / l);
        let dot = |a: Point, b: Point| a.x * b.x + a.y * b.y;
        let cross = |a: Point, b: Point| a.x * b.y - a.y * b.x;
        if let (Shape::Polygon(_), Some(polygon)) = (self.shape, &self.polygon)
            && let Some(outside) = leaves_crossing(&polygon.vertices, p, d, polygon.tolerance)
        {
            return outside;
        }
        let Normals { a, b, reflex } = self.normals(p);
        if dot(d, a) > TOLERANCE && dot(d, b) > TOLERANCE {
            return true;
        }
        if reflex || (a.x - b.x).abs() + (a.y - b.y).abs() <= TOLERANCE {
            return false;
        }
        // d = s a + t b with s, t >= 0: on the same side of `a` as `b` and
        // of `b` as `a`, and not opposite to both.
        let k = cross(a, b).signum();
        cross(a, d) * k >= -TOLERANCE && cross(d, b) * k >= -TOLERANCE && dot(d, Point::new(a.x + b.x, a.y + b.y)) > TOLERANCE
    }
}
/// Outward unit normals at an outline point (`Shape::normals`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Normals {
    pub a: Point,
    pub b: Point,
    /// A reflex corner of a polygon (interior angle above 180°).
    pub reflex: bool,
}
/// At a point where the outline crosses itself (two non-parallel edges
/// passing through `p` away from their ends, the hourglass's waist), the
/// region meets the outside in wedges that no pair of normals describes:
/// `Some(whether d runs into an outside wedge)`, judged a short step along
/// `d`; a direction along a crossing edge is rejected. `None` elsewhere.
fn leaves_crossing(vertices: &[Point], p: Point, d: Point, tolerance: f64) -> Option<bool> {
    let n = vertices.len();
    let edge = |i: usize| (vertices[i], vertices[(i + 1) % n]);
    let to_segment = |(a, b): (Point, Point)| {
        let (ex, ey) = (b.x - a.x, b.y - a.y);
        let l2 = ex * ex + ey * ey;
        let t = if l2 > 0.0 {
            (((p.x - a.x) * ex + (p.y - a.y) * ey) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance(Point::new(a.x + t * ex, a.y + t * ey))
    };
    let unit = |(a, b): (Point, Point)| {
        let l = a.distance(b);
        Point::new((b.x - a.x) / l, (b.y - a.y) / l)
    };
    let cross = |a: Point, b: Point| a.x * b.y - a.y * b.x;
    let through: Vec<usize> = (0..n)
        .filter(|&i| {
            let (a, b) = edge(i);
            to_segment((a, b)) <= tolerance && a.distance(p) > tolerance && b.distance(p) > tolerance
        })
        .collect();
    let crossing = through
        .iter()
        .any(|&i| through.iter().any(|&j| cross(unit(edge(i)), unit(edge(j))).abs() > 1e-6));
    if !crossing {
        return None;
    }
    if through.iter().any(|&i| cross(unit(edge(i)), d).abs() <= 1e-6) {
        return Some(false);
    }
    // Half the distance to the nearest outline part not through `p`, and
    // to the crossing edges' ends: the step stays within the wedge.
    let step = (0..n)
        .map(|i| {
            if through.contains(&i) {
                edge(i).0.distance(p).min(edge(i).1.distance(p))
            } else {
                to_segment(edge(i))
            }
        })
        .fold(f64::INFINITY, f64::min)
        / 2.0;
    // A third part of the outline at `p` leaves no wedge to step into.
    if step <= tolerance {
        return None;
    }
    Some(winding(vertices, Point::new(p.x + step * d.x, p.y + step * d.y)) == 0)
}
/// The winding number of the closed polygon `vertices` around `p` (zero
/// outside the region it fills).
fn winding(vertices: &[Point], p: Point) -> i32 {
    let mut a = vertices.last().copied().unwrap_or_default();
    let mut count = 0;
    for &b in vertices {
        if (a.y <= p.y) != (b.y <= p.y) {
            let side = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
            if a.y <= p.y && side > 0.0 {
                count += 1;
            } else if b.y <= p.y && side < 0.0 {
                count -= 1;
            }
        }
        a = b;
    }
    count
}
/// `winding` for many points on one polygon: its edges bucketed by the
/// band between consecutive vertex heights. An edge counts at `p` only
/// when exactly one end lies at or above `p.y`, which the band of `p.y`
/// decides; the test per edge is `winding`'s, so the counts are equal.
struct Windings {
    /// The distinct vertex heights, ascending; `None` (the plain count) with a
    /// NaN among them or a band index too large to pay off.
    heights: Option<Vec<f64>>,
    /// Per band (the number of heights at or above `p.y`), the range of
    /// its edges (start and end vertex) in `edges`.
    bands: Vec<usize>,
    edges: Vec<(usize, usize)>,
}
impl Windings {
    fn new(vertices: &[Point]) -> Self {
        let n = vertices.len();
        if vertices.iter().any(|v| v.y.is_nan()) {
            return Self {
                heights: None,
                bands: vec![],
                edges: vec![],
            };
        }
        let mut heights: Vec<f64> = vertices.iter().map(|v| v.y).collect();
        heights.sort_by(f64::total_cmp);
        heights.dedup();
        let band: Vec<usize> = vertices.iter().map(|v| heights.partition_point(|&h| h < v.y)).collect();
        // An edge counts in the bands above its lower end up to its upper end.
        let span = |j: usize| {
            let (a, b) = (band[(j + n - 1) % n], band[j]);
            a.min(b) + 1..=a.max(b)
        };
        // Edges spanning many bands (a zigzag outline) would make the index
        // quadratic in size and time; such outlines keep the plain count.
        let filed: usize = (0..n).map(|j| band[(j + n - 1) % n].abs_diff(band[j])).sum();
        if filed > 8 * n + 64 {
            return Self {
                heights: None,
                bands: vec![],
                edges: vec![],
            };
        }
        let mut bands = vec![0; heights.len() + 2];
        for j in 0..n {
            for k in span(j) {
                bands[k + 1] += 1;
            }
        }
        for k in 1..bands.len() {
            bands[k] += bands[k - 1];
        }
        let mut fill = bands.clone();
        let mut edges = vec![(0, 0); bands[bands.len() - 1]];
        for j in 0..n {
            for k in span(j) {
                edges[fill[k]] = ((j + n - 1) % n, j);
                fill[k] += 1;
            }
        }
        Self {
            heights: Some(heights),
            bands,
            edges,
        }
    }
    /// `winding(vertices, p)`, `vertices` those the bands were built from.
    fn at(&self, vertices: &[Point], p: Point) -> i32 {
        let Some(heights) = &self.heights else {
            return winding(vertices, p);
        };
        let k = heights.partition_point(|&h| h <= p.y);
        let mut count = 0;
        for &(i, j) in &self.edges[self.bands[k]..self.bands[k + 1]] {
            let (a, b) = (vertices[i], vertices[j]);
            if (a.y <= p.y) != (b.y <= p.y) {
                let side = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
                if a.y <= p.y && side > 0.0 {
                    count += 1;
                } else if b.y <= p.y && side < 0.0 {
                    count -= 1;
                }
            }
        }
        count
    }
}

/// A polygon in real coordinates with what its normals at any point share
/// (`RealPolygon::normals`): the orientation, each edge's length and
/// traversal normal, the edges kept, and the winding bands.
struct RealPolygon {
    vertices: Vec<Point>,
    tolerance: f64,
    /// Twice the signed area: positive when the vertices run clockwise on screen.
    area: f64,
    lengths: Vec<f64>,
    /// Each edge's unit normal to the left of travel in y-down coordinates
    /// on a clockwise polygon (positive area), to the right otherwise.
    traversal: Vec<Point>,
    /// The edges beyond rounding scale (a thousandth of `tolerance`).
    kept: Vec<usize>,
    windings: Windings,
}
impl RealPolygon {
    fn new(vertices: Vec<Point>, tolerance: f64) -> Self {
        let n = vertices.len();
        let area: f64 = (0..n)
            .map(|i| {
                let (a, b) = (vertices[i], vertices[(i + 1) % n]);
                a.x * b.y - b.x * a.y
            })
            .sum();
        let traversal = (0..n)
            .map(|i| {
                let (a, b) = (vertices[i], vertices[(i + 1) % n]);
                let (ex, ey) = (b.x - a.x, b.y - a.y);
                let l = libm::hypot(ex, ey);
                if area >= 0.0 {
                    Point::new(ey / l, -ex / l)
                } else {
                    Point::new(-ey / l, ex / l)
                }
            })
            .collect();
        let lengths: Vec<f64> = (0..n).map(|i| vertices[i].distance(vertices[(i + 1) % n])).collect();
        let kept = (0..n).filter(|&i| lengths[i] > tolerance * 1e-3).collect();
        let windings = Windings::new(&vertices);
        Self {
            vertices,
            tolerance,
            area,
            lengths,
            traversal,
            kept,
            windings,
        }
    }
    /// The normals at `p`: its edge's, or both adjacent edges' at a vertex
    /// within `tolerance` (at most a quarter of the shortest edge, so that a
    /// short edge keeps its own normal between its corners). Only edges at
    /// rounding scale are skipped. The nearest edge decides when `p` is off
    /// the outline. A polygon that traces itself (an outline with inner
    /// lines and the seams joining them, as the subroutine's frame) has
    /// edges inside the filled region: those are skipped, and an edge that
    /// runs against the traversal (a seam along the border) takes the
    /// normal that points out of the region.
    fn normals(&self, p: Point) -> Normals {
        let Self {
            vertices,
            tolerance,
            area,
            lengths,
            traversal,
            kept,
            windings,
        } = self;
        let (n, tolerance, area) = (vertices.len(), *tolerance, *area);
        // The region's side of each edge: `Some(n)` with `n` toward the outside,
        // `None` for an edge with the region (or nothing) on both sides.
        // Judged beside the edge's point nearest `p` (a self-crossing outline,
        // the hourglass, changes sides at the crossing), else at its middle.
        let outward = |i: usize| {
            let (a, b) = (vertices[i], vertices[(i + 1) % n]);
            let (ex, ey) = (b.x - a.x, b.y - a.y);
            let near = (((p.x - a.x) * ex + (p.y - a.y) * ey) / (ex * ex + ey * ey)).clamp(1e-3, 1.0 - 1e-3);
            let v = traversal[i];
            let off = tolerance.max(lengths[i] * 1e-6);
            [near, 0.5].into_iter().find_map(|t| {
                let m = Point::new(a.x + t * ex, a.y + t * ey);
                let inside = |s: f64| windings.at(vertices, Point::new(m.x + s * off * v.x, m.y + s * off * v.y)) != 0;
                match (inside(1.0), inside(-1.0)) {
                    (false, true) => Some(v),
                    (true, false) => Some(Point::new(-v.x, -v.y)),
                    _ => None,
                }
            })
        };
        let mut normals: Vec<Option<Point>> = vec![None; n];
        for &i in kept {
            normals[i] = outward(i);
        }
        // A degenerate polygon (no edge between the region and the outside)
        // keeps its traversal's normals.
        let bounded = kept.iter().any(|&i| normals[i].is_some());
        let normal = |i: usize| normals[i].unwrap_or(traversal[i]);
        let edges: Vec<usize> = kept.iter().copied().filter(|&i| !bounded || normals[i].is_some()).collect();
        let tolerance = edges.iter().map(|&i| lengths[i] / 4.0).fold(tolerance, f64::min);
        // From `p` to the segment `a`-`b` (a point when they coincide).
        let to_segment = |a: Point, b: Point| {
            let (ex, ey) = (b.x - a.x, b.y - a.y);
            let l2 = ex * ex + ey * ey;
            if l2 == 0.0 {
                return p.distance(a);
            }
            let t = (((p.x - a.x) * ex + (p.y - a.y) * ey) / l2).clamp(0.0, 1.0);
            p.distance(Point::new(a.x + t * ex, a.y + t * ey))
        };
        // The first nearest, as `min_by` finds it.
        let nearest = edges
            .iter()
            .map(|&i| (i, to_segment(vertices[i], vertices[(i + 1) % n])))
            .min_by(|x, y| x.1.total_cmp(&y.1));
        let Some((nearest, _)) = nearest else {
            return Normals {
                a: Point::default(),
                b: Point::default(),
                reflex: false,
            };
        };
        // A vertex: the edge ending there and the edge starting there. Skipped
        // edges between them belong to the vertex (a run of near-duplicates).
        let end = |i: usize| vertices[(i + 1) % n];
        for (k, &i) in edges.iter().enumerate() {
            let next = edges[(k + 1) % edges.len()];
            if next != i && to_segment(end(i), vertices[next]) <= tolerance {
                let (a, b) = (normal(i), normal(next));
                let (ein, eout) = (
                    Point::new(end(i).x - vertices[i].x, end(i).y - vertices[i].y),
                    Point::new(end(next).x - vertices[next].x, end(next).y - vertices[next].y),
                );
                let turn = ein.x * eout.y - ein.y * eout.x;
                return Normals {
                    a,
                    b,
                    reflex: turn * area < 0.0,
                };
            }
        }
        let a = normal(nearest);
        Normals { a, b: a, reflex: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The banded winding counts equal the plain ones: on a polygon with
    /// repeated and signed-zero heights, a self-crossing one and one with a
    /// NaN, at every vertex height and between them.
    #[test]
    fn banded_windings_equal_plain_windings() {
        let p = |x: f64, y: f64| Point::new(x, y);
        let polygons = [
            vec![p(0.0, -0.0), p(4.0, 0.0), p(4.0, 2.0), p(2.0, 1.0), p(0.0, 2.0), p(-1.0, 1.0)],
            vec![p(0.0, 0.0), p(2.0, 2.0), p(2.0, 0.0), p(0.0, 2.0)],
            vec![p(0.0, 0.0), p(2.0, f64::NAN), p(2.0, 2.0)],
            vec![p(0.0, 0.0), p(1.0, f64::INFINITY), p(2.0, 0.0)],
            // A zigzag whose edges each span about half the heights: past the
            // index's size cap, so it keeps the plain count.
            (0..400u32)
                .map(|i| {
                    let i = f64::from(i);
                    p(i * 0.01, if i % 2.0 == 0.0 { i * 0.01 } else { 4.0 - i * 0.01 })
                })
                .collect(),
        ];
        assert!(Windings::new(&polygons[4]).heights.is_none());
        let values = [-1.5, -0.0, 0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, f64::NAN, f64::INFINITY];
        for vertices in &polygons {
            let windings = Windings::new(vertices);
            for &x in &values {
                for &y in &values {
                    assert_eq!(windings.at(vertices, p(x, y)), winding(vertices, p(x, y)), "{vertices:?} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn captioned_rectangle_keeps_side_docks_on_the_body() {
        let shape = Shape::CaptionedRectangle {
            body_top: 0.125,
            body_bottom: 0.375,
        };
        let outline = Rect::new(10.0, 20.0, 80.0, 320.0);
        assert_eq!(shape.dock_center(outline), Point::new(50.0, 100.0));
        for side in [Side::Left, Side::Right] {
            assert_eq!(shape.facing_extent(side), (0.125, 0.375));
            let dock = shape.attachment(outline, side, 1.0);
            assert_eq!(dock.y, 140.0);
            assert!(shape.on_outline(outline, dock));
            assert!(!shape.on_outline(outline, Point::new(dock.x, 220.0)));
        }
        assert_eq!(shape.attachment(outline, Side::Bottom, 0.5), Point::new(50.0, 340.0));
    }

    /// A parallelogram's slanted edges leave the far part of each flat
    /// side's axis to the adjacent side: a port there would meet the slant
    /// above the center, which a requested bottom cannot accept
    /// (`FUZZ_SIDES` seed 473).
    #[test]
    fn a_facing_extent_ends_where_the_outline_leaves_its_half() {
        let lean = Shape::Polygon(vec![
            Point::new(0.2, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.8, 1.0),
            Point::new(0.0, 1.0),
        ]);
        let close = |(a, b): (f64, f64), (c, d): (f64, f64)| (a - c).abs() < 1e-9 && (b - d).abs() < 1e-9;
        assert!(close(lean.facing_extent(Side::Bottom), (0.0, 0.9)));
        assert!(close(lean.facing_extent(Side::Top), (0.1, 1.0)));
        assert!(close(lean.facing_extent(Side::Left), (0.0, 1.0)));
        // A frame inside its box spans only its own part.
        let frame = Shape::Polygon(vec![
            Point::new(0.1, 0.0),
            Point::new(0.9, 0.0),
            Point::new(0.9, 1.0),
            Point::new(0.1, 1.0),
        ]);
        assert!(close(frame.facing_extent(Side::Bottom), (0.1, 0.9)));
        assert!(close(Shape::Rectangle.facing_extent(Side::Top), (0.0, 1.0)));
        // A trapezoid, narrow on top: its slants cross the center line at
        // 0.1 and 0.9.
        let trapezoid = Shape::Polygon(vec![
            Point::new(0.2, 0.0),
            Point::new(0.8, 0.0),
            Point::new(1.0, 1.0),
            Point::new(0.0, 1.0),
        ]);
        assert!(close(trapezoid.facing_extent(Side::Top), (0.1, 0.9)));
        assert!(close(trapezoid.facing_extent(Side::Bottom), (0.0, 1.0)));
        // An outline that never reaches a side's half falls back to its
        // extent there.
        let flat = Shape::Polygon(vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0), Point::new(0.5, 0.4)]);
        assert!(close(flat.facing_extent(Side::Bottom), flat.extent(Side::Bottom)));
    }

    /// The subroutine's outline traces its inner frame, then a seam back
    /// along the bottom to the outer box: a dock on the seam's part of the
    /// bottom leaves downward, and the frame's inner lines are no border.
    #[test]
    fn a_self_tracing_outline_faces_out_of_its_region() {
        let (l, r) = (0.05, 0.95);
        let shape = Shape::Polygon(
            [
                (l, 1.0),
                (r, 1.0),
                (r, 0.0),
                (l, 0.0),
                (l, 1.0),
                (0.0, 1.0),
                (1.0, 1.0),
                (1.0, 0.0),
                (0.0, 0.0),
                (0.0, 1.0),
            ]
            .map(|(x, y)| Point::new(x, y))
            .to_vec(),
        );
        let outline = Rect::new(0.0, 0.0, 300.0, 40.0);
        let down = Point::new(0.0, 1.0);
        for x in [3.0, 10.0, 150.0, 290.0] {
            assert!(shape.faces_outward(outline, Point::new(x, 40.0), down), "{x}");
            assert!(!shape.faces_outward(outline, Point::new(x, 40.0), Point::new(0.0, -1.0)), "{x}");
        }
        // The outer sides keep their own normals.
        assert!(shape.faces_outward(outline, Point::new(0.0, 20.0), Point::new(-1.0, 0.0)));
        assert_eq!(shape.normals(outline, Point::new(300.0, 20.0)).a, Point::new(1.0, 0.0));
        // The hourglass crosses itself (no traversal orientation fits both
        // triangles): a dock on a slant beside the waist leaves outward.
        let hourglass = Shape::Polygon([(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(x, y)| Point::new(x, y)).to_vec());
        let square = Rect::new(0.0, 0.0, 30.0, 30.0);
        for (dock, out) in [
            ((24.0, 6.0), (1.0, 0.0)),
            ((24.0, 24.0), (1.0, 0.0)),
            ((6.0, 6.0), (-1.0, 0.0)),
            ((6.0, 24.0), (-1.0, 0.0)),
        ] {
            let (p, d) = (Point::new(dock.0, dock.1), Point::new(out.0, out.1));
            assert!(hourglass.faces_outward(square, p, d), "{dock:?}");
            assert!(!hourglass.faces_outward(square, p, Point::new(-d.x, -d.y)), "{dock:?}");
        }
        // At the waist a route leaves into the left or right wedge, not into
        // a triangle nor along a slant.
        let waist = Point::new(15.0, 15.0);
        for (out, ok) in [
            ((-1.0, 0.0), true),
            ((1.0, 0.0), true),
            ((0.0, -1.0), false),
            ((0.0, 1.0), false),
            ((-1.0, -1.0), false),
        ] {
            assert_eq!(hourglass.faces_outward(square, waist, Point::new(out.0, out.1)), ok, "{out:?}");
        }
        // Only the waist is a crossing; a corner or a slant is not.
        assert!(hourglass.crosses_at(square, waist));
        for p in [(0.0, 0.0), (24.0, 6.0), (30.0, 30.0)] {
            assert!(!hourglass.crosses_at(square, Point::new(p.0, p.1)), "{p:?}");
        }
        assert!(!Shape::Rectangle.crosses_at(square, waist));
    }
}

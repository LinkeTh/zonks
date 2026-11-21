//! Shape geometry: point lists, arcs, rounded rects and the bounds
//! (`getBBox()`) of painted shapes and labels.
use super::{LabelBox, Rect};
use crate::diagrams::graph::data::LayoutNode;
use crate::svg::common::number as n;
use anyhow::{Result, ensure};

/// The `getBBox()` size of straight segments through `points`.
pub(super) fn point_size(points: &[(f64, f64)]) -> (f64, f64) {
    let mut b = Bounds {
        shape: None,
        label: Rect::default(),
    };
    b.polygon(points, 0.0, 0.0);
    let r = b.shape.expect("points");
    (r.w, r.h)
}

/// `generateFullSineWavePoints(x1, y1, x2, y2, amplitude, cycles)`.
pub(super) fn sine_wave(x1: f64, y1: f64, x2: f64, y2: f64, amplitude: f64, cycles: f64) -> Result<Vec<(f64, f64)>> {
    let (dx, dy) = (x2 - x1, y2 - y1);
    // A zero-width wave divides by zero (NaN points).
    ensure!(
        dx != 0.0 && [x1, y1, x2, y2, amplitude].iter().all(|v| v.is_finite()),
        "degenerate wave-edged shapes are not implemented"
    );
    let frequency = 2.0 * std::f64::consts::PI / (dx / cycles);
    let mid = y1 + dy / 2.0;
    Ok((0..=50)
        .map(|i| {
            let x = x1 + (f64::from(i) / 50.0) * dx;
            (x, mid + amplitude * zonks_num::math::sin(frequency * (x - x1)))
        })
        .collect())
}

/// `createPathFromPoints(points)`.
pub(super) fn path_from_points(points: &[(f64, f64)]) -> String {
    let mut parts: Vec<String> = points
        .iter()
        .enumerate()
        .map(|(i, (x, y))| format!("{}{},{}", if i == 0 { "M" } else { "L" }, n(*x), n(*y)))
        .collect();
    parts.push("Z".into());
    parts.join(" ")
}

/// `createRoundedRectPathD(x, y, totalWidth, totalHeight, radius)`.
pub(crate) fn rounded_rect_path(x: f64, y: f64, w: f64, h: f64, r: f64) -> String {
    use crate::svg::common::number as n;
    [
        "M".into(),
        n(x + r),
        n(y),
        "H".into(),
        n(x + w - r),
        "A".into(),
        n(r),
        n(r),
        "0".into(),
        "0".into(),
        "1".into(),
        n(x + w),
        n(y + r),
        "V".into(),
        n(y + h - r),
        "A".into(),
        n(r),
        n(r),
        "0".into(),
        "0".into(),
        "1".into(),
        n(x + w - r),
        n(y + h),
        "H".into(),
        n(x + r),
        "A".into(),
        n(r),
        n(r),
        "0".into(),
        "0".into(),
        "1".into(),
        n(x),
        n(y + h - r),
        "V".into(),
        n(y + r),
        "A".into(),
        n(r),
        n(r),
        "0".into(),
        "0".into(),
        "1".into(),
        n(x + r),
        n(y),
        "Z".into(),
    ]
    .join(" ")
}

/// `bbox.x - (bbox.left ?? 0)` and `bbox.y - (bbox.top ?? 0)`: zero for an
/// HTML label's DOMRect, the box origin for SVG text (`withMinWidth` moves
/// it left by half the widening).
pub(crate) fn label_origin(label: &LabelBox) -> (f64, f64) {
    if label.svg {
        let (x, w) = (label.svg_box.x, label.svg_box.w);
        let x = if label.width > w { x - (label.width - w) / 2.0 } else { x };
        (x, label.svg_box.y)
    } else {
        (0.0, 0.0)
    }
}

const ARC_POINTS: usize = 50;

/// `stadiumDimensions`.
pub(super) fn stadium_dimensions(bw: f64, bh: f64, px: f64, py: f64) -> (f64, f64) {
    let h = bh + py;
    let inscribed = h * zonks_num::math::cos(std::f64::consts::PI / (2.0 * (ARC_POINTS as f64 - 1.0)));
    let cap = (inscribed * inscribed - bh * bh).max(0.0).sqrt();
    let w = (bw + h / 4.0 + px).max(1.5 * h + (h - inscribed)).max(bw + px + h - cap);
    (w, h)
}

/// `generateCirclePoints(cx, cy, r, 50, start, end)` (points negated).
pub(super) fn circle_points(cx: f64, cy: f64, r: f64, start: f64, end: f64) -> Vec<(f64, f64)> {
    circle_points_n(cx, cy, r, ARC_POINTS, start, end)
}

/// `generateCirclePoints` with `count` points.
/// `resolveNodeDir`: the direction ELK layouts pass to `insertNode`, the
/// nearest `dir` of the node or its ancestors, else the diagram's.
pub(crate) fn resolve_node_dir<'a>(
    data: &'a crate::diagrams::graph::data::LayoutData,
    node: &'a LayoutNode,
    diagram: Option<&'a str>,
) -> Option<&'a str> {
    let mut current = Some(node);
    let mut seen = std::collections::HashSet::new();
    while let Some(n) = current {
        if let Some(dir) = n.dir.as_deref().filter(|d| !d.is_empty()) {
            return Some(dir);
        }
        let Some(parent) = n.parent_id.as_deref() else {
            break;
        };
        if !seen.insert(parent) {
            break;
        }
        current = data.nodes.iter().find(|m| m.id == parent);
    }
    diagram
}

/// `generateArcPoints` (bowTieRect): 20 points on the ellipse arc from
/// `(x1, y1)` to `(x2, y2)`.
pub(super) fn arc_points(x1: f64, y1: f64, x2: f64, y2: f64, rx: f64, ry: f64, clockwise: bool) -> Result<Vec<(f64, f64)>> {
    let (mid_x, mid_y) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
    let (dx, dy) = ((x2 - x1) / 2.0, (y2 - y1) / 2.0);
    // `Math.atan2` agrees with the host on the axis-aligned chords and
    // centre offsets `bowTieRect` produces; other angles fail.
    let atan2 = |y: f64, x: f64| -> Result<f64> {
        ensure!(x == 0.0 || y == 0.0, "bowTieRect arcs off the axes are not implemented");
        Ok(zonks_num::math::atan2(y, x))
    };
    let angle = atan2(y2 - y1, x2 - x1)?;
    let distance = ((dx / rx) * (dx / rx) + (dy / ry) * (dy / ry)).sqrt();
    ensure!(distance <= 1.0, "The given radii are too small to create an arc between the points.");
    let sign = if clockwise { -1.0 } else { 1.0 };
    let centre = (1.0 - distance * distance).sqrt();
    let cx = mid_x + centre * ry * zonks_num::math::sin(angle) * sign;
    let cy = mid_y - centre * rx * zonks_num::math::cos(angle) * sign;
    let start = atan2((y1 - cy) / ry, (x1 - cx) / rx)?;
    let end = atan2((y2 - cy) / ry, (x2 - cx) / rx)?;
    let mut range = end - start;
    if clockwise && range < 0.0 {
        range += 2.0 * std::f64::consts::PI;
    }
    if !clockwise && range > 0.0 {
        range -= 2.0 * std::f64::consts::PI;
    }
    Ok((0..20)
        .map(|i| {
            let a = start + (f64::from(i) / 19.0) * range;
            (cx + rx * zonks_num::math::cos(a), cy + ry * zonks_num::math::sin(a))
        })
        .collect())
}

pub(super) fn circle_points_n(cx: f64, cy: f64, r: f64, count: usize, start: f64, end: f64) -> Vec<(f64, f64)> {
    let start = start * std::f64::consts::PI / 180.0;
    let end = end * std::f64::consts::PI / 180.0;
    let step = (end - start) / (count as f64 - 1.0);
    (0..count)
        .map(|i| {
            let angle = start + i as f64 * step;
            // V8's `Math.cos`/`Math.sin` (fdlibm), not the host libm.
            (-(cx + r * zonks_num::math::cos(angle)), -(cy + r * zonks_num::math::sin(angle)))
        })
        .collect()
}

/// `getBBox()` of a node group: its children's boxes (mapped through their
/// `transform`), united in DOM order.
pub(super) struct Bounds {
    pub(super) shape: Option<Rect>,
    pub(super) label: Rect,
}

impl Bounds {
    /// The label group: centred (`translate(-w/2, -h/2)` for HTML labels,
    /// `translate(0, -h/2)` for SVG text, whose box carries its own x;
    /// `centerLabel` moves SVG text by `-w/2` too).
    pub(super) fn label(label: &LabelBox, center: bool) -> Self {
        let mut bounds = Self {
            shape: None,
            label: Rect::default(),
        };
        let dx = if label.svg && !center { 0.0 } else { -label.width / 2.0 };
        bounds.label_at(label, dx, -label.height / 2.0);
        bounds
    }

    /// The label group translated by `(dx, dy)`.
    pub(super) fn label_at(&mut self, label: &LabelBox, dx: f64, dy: f64) {
        let local = if label.svg {
            label.svg_box
        } else {
            Rect {
                x: 0.0,
                y: 0.0,
                w: label.width,
                h: label.height,
            }
        };
        self.label = local.translated(dx, dy);
    }

    pub(super) fn add(&mut self, rect: Rect) {
        self.shape = Some(match self.shape {
            None => rect,
            Some(shape) => crate::svg::path::union(shape, rect),
        });
    }

    /// A `<rect>` (or `<circle>` box) from its attributes.
    pub(super) fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.add(Rect { x, y, w, h });
    }

    /// A `<polygon>` or straight-segment path through `points`, translated.
    pub(super) fn polygon(&mut self, points: &[(f64, f64)], tx: f64, ty: f64) {
        let p: Vec<(f64, f64)> = points.iter().map(|&(x, y)| (x, y)).collect();
        let x = p.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let y = p.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let right = p.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let bottom = p.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        self.add(
            Rect {
                x,
                y,
                w: right - x,
                h: bottom - y,
            }
            .translated(tx, ty),
        );
    }

    /// A `<path>` with data `d`, translated.
    pub(super) fn path(&mut self, d: &str, tx: f64, ty: f64) {
        self.add(crate::svg::path::bounding_box(d).translated(tx, ty));
    }

    pub(super) fn union(&self) -> Rect {
        match self.shape {
            Some(shape) => crate::svg::path::union(shape, self.label),
            None => self.label,
        }
    }
}

/// `getArrowPoints(directions, bbox, node, totalWidth)` (`blockArrow.ts`).
pub(super) fn block_arrow_points(directions: &[String], bh: f64, node_padding: f64, width: f64) -> Vec<(f64, f64)> {
    let mut set = [false; 4]; // right, left, up, down
    for d in directions {
        match d.as_str() {
            "x" => {
                set[0] = true;
                set[1] = true;
            }
            "y" => {
                set[2] = true;
                set[3] = true;
            }
            "right" => set[0] = true,
            "left" => set[1] = true,
            "up" => set[2] = true,
            "down" => set[3] = true,
            // Any other string is a key `DIRECTION_ORDER` never asks for.
            _ => {}
        }
    }
    let padding = node_padding / 2.0;
    let height = bh + 4.0 * padding;
    let m = height / 2.0;
    let (w, h, p) = (width, height, padding);
    match set {
        [true, true, true, true] => vec![
            (0.0, 0.0),
            (m, 0.0),
            (w / 2.0, 2.0 * p),
            (w - m, 0.0),
            (w, 0.0),
            (w, -h / 3.0),
            (w + 2.0 * p, -h / 2.0),
            (w, -2.0 * h / 3.0),
            (w, -h),
            (w - m, -h),
            (w / 2.0, -h - 2.0 * p),
            (m, -h),
            (0.0, -h),
            (0.0, -2.0 * h / 3.0),
            (-2.0 * p, -h / 2.0),
            (0.0, -h / 3.0),
        ],
        [true, true, true, false] => vec![(m, 0.0), (w - m, 0.0), (w, -h / 2.0), (w - m, -h), (m, -h), (0.0, -h / 2.0)],
        [true, true, false, true] => vec![(0.0, 0.0), (m, -h), (w - m, -h), (w, 0.0)],
        [true, false, true, true] => vec![(0.0, 0.0), (w, -m), (w, -h + m), (0.0, -h)],
        [false, true, true, true] => vec![(w, 0.0), (0.0, -m), (0.0, -h + m), (w, -h)],
        [true, true, false, false] => vec![
            (m, 0.0),
            (m, -p),
            (w - m, -p),
            (w - m, 0.0),
            (w, -h / 2.0),
            (w - m, -h),
            (w - m, -h + p),
            (m, -h + p),
            (m, -h),
            (0.0, -h / 2.0),
        ],
        [false, false, true, true] => vec![
            (w / 2.0, 0.0),
            (0.0, -p),
            (m, -p),
            (m, -h + p),
            (0.0, -h + p),
            (w / 2.0, -h),
            (w, -h + p),
            (w - m, -h + p),
            (w - m, -p),
            (w, -p),
        ],
        [true, false, true, false] => vec![(0.0, 0.0), (w, -m), (0.0, -h)],
        [true, false, false, true] => vec![(0.0, 0.0), (w, 0.0), (0.0, -h)],
        [false, true, true, false] => vec![(w, 0.0), (0.0, -m), (w, -h)],
        [false, true, false, true] => vec![(w, 0.0), (0.0, 0.0), (w, -h)],
        [true, false, false, false] => vec![
            (m, -p),
            (m, -p),
            (w - m, -p),
            (w - m, 0.0),
            (w, -h / 2.0),
            (w - m, -h),
            (w - m, -h + p),
            (m, -h + p),
            (m, -h + p),
        ],
        [false, true, false, false] => vec![(m, 0.0), (m, -p), (w - m, -p), (w - m, -h + p), (m, -h + p), (m, -h), (0.0, -h / 2.0)],
        [false, false, true, false] => vec![
            (m, -p),
            (m, -h + p),
            (0.0, -h + p),
            (w / 2.0, -h),
            (w, -h + p),
            (w - m, -h + p),
            (w - m, -p),
        ],
        [false, false, false, true] => vec![(w / 2.0, 0.0), (0.0, -p), (m, -p), (m, -h + p), (w - m, -h + p), (w - m, -p), (w, -p)],
        // `arrowPointFactories.point`: its polygon intersection returns the
        // node object itself (see `block_arrow`).
        [false, false, false, false] => vec![(0.0, 0.0)],
    }
}

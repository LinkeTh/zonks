//! The painted boxes (`getBBox()` of the drawn elements): label text boxes
//! and the arrow polygons.

use super::n;
use crate::diagrams::architecture::db::Dir;
use crate::diagrams::graph::measure::LabelBox;
use crate::svg::Bounds;
use anyhow::Result;

/// The union of drawn boxes (`getBBox()` of the root).
#[derive(Default)]
pub(super) struct Painted(pub(super) Option<Bounds>);

impl Painted {
    pub(super) fn add(&mut self, b: Bounds) {
        match &mut self.0 {
            None => self.0 = Some(b),
            Some(p) => p.union(b),
        }
    }
    /// A child container's box (none when it is empty).
    pub(super) fn add_all(&mut self, child: Painted) {
        if let Some(b) = child.0 {
            self.add(b);
        }
    }
}

/// The context of label boxes: the root font and the baseline shifts.
pub(super) struct Text<'a> {
    pub(super) book: &'a crate::text::fonts::FontBook<'a>,
    pub(super) font: crate::text::fonts::Font,
}

impl Text<'_> {
    /// A label's `getBBox()` under its group's inherited `text-anchor` and
    /// `dominant-baseline`: horizontally the measured runs, vertically each
    /// line's ascent and descent around its shifted baseline.
    pub(super) fn bbox(&self, b: &LabelBox, middle: bool, baseline: &str) -> Result<Bounds> {
        let shift = crate::text::measure::dominant_baseline_shift(self.book, self.font, baseline)?;
        let size = self.font.size;
        let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
        for (i, line) in b.svg_lines.iter().enumerate() {
            let texts: Vec<String> = line.iter().enumerate().map(|(i, w)| w.run_text(i)).collect();
            let collapsed = crate::text::measure::svg_collapse(&texts)?;
            let whole: String = collapsed.iter().map(|(_, r)| r.as_str()).collect();
            let Some(edges) = crate::text::measure::svg_line_edges(self.book, self.font, &whole, shift)? else {
                continue;
            };
            let y_em = i as f64 * 1.1 - 0.1;
            let base = y_em * size + 1.1 * size;
            top = top.min(base + edges.top);
            bottom = bottom.max(base + edges.bottom);
        }
        let mut r = b.svg_box;
        if !middle {
            r.x = b.svg_start_x;
        }
        if top.is_finite() {
            r.y = top;
            r.h = bottom - top;
        }
        Ok(r)
    }
}

/// `drawEdges`' turn of an edge label: none between horizontal sides, -90°
/// between vertical ones, `-x * y * 45`° between a horizontal and a vertical
/// side (`getArchitectureDirectionXYFactors`: x is 1 with an `L` side, y is 1
/// with a `T` side, else -1).
pub(in crate::diagrams::architecture) struct Turn {
    pub(super) degrees: i32,
    pub(super) cos: f64,
    pub(super) sin: f64,
}

impl Turn {
    pub(super) fn of(edge: &crate::diagrams::architecture::db::Edge) -> Self {
        use std::f64::consts::FRAC_1_SQRT_2 as H;
        let (degrees, cos, sin) = match (edge.lhs_dir.x(), edge.rhs_dir.x()) {
            (true, true) => (0, 1.0, 0.0),
            (false, false) => (-90, 0.0, -1.0),
            _ => {
                let has = |d| edge.lhs_dir == d || edge.rhs_dir == d;
                if has(Dir::L) == has(Dir::T) { (-45, H, -H) } else { (45, H, H) }
            }
        };
        Self { degrees, cos, sin }
    }
    /// A diagonal label sits on its alphabetic baseline (`dominant-baseline: auto`).
    pub(super) fn baseline(&self) -> &'static str {
        if self.degrees % 90 == 0 { "middle" } else { "auto" }
    }
}

/// The side the segment leaves the dock towards. A connector to a child
/// reaches its ancestor's border from inside, so its arrow points out of the
/// group even though one coming from outside at the same dock points in.
pub(super) fn arrow_dir(points: &[(f64, f64)], first: bool) -> Option<Dir> {
    let mut segments = points.windows(2).filter(|s| s[0] != s[1]);
    let (dock, next) = if first {
        let s = segments.next()?;
        (s[0], s[1])
    } else {
        let s = segments.next_back()?;
        (s[1], s[0])
    };
    let (dx, dy) = (next.0 - dock.0, next.1 - dock.1);
    Some(if dx.abs() > dy.abs() {
        if dx > 0.0 { Dir::R } else { Dir::L }
    } else if dy > 0.0 {
        Dir::B
    } else {
        Dir::T
    })
}

/// `ArchitectureDirectionArrow[dir](size)`.
pub(super) fn arrow_corners(dir: Dir, s: f64) -> [(f64, f64); 3] {
    match dir {
        Dir::L => [(s, s / 2.0), (0.0, s), (0.0, 0.0)],
        Dir::R => [(0.0, s / 2.0), (s, 0.0), (s, s)],
        Dir::T => [(0.0, 0.0), (s, 0.0), (s / 2.0, s)],
        Dir::B => [(s / 2.0, 0.0), (s, s), (0.0, s)],
    }
}

/// [`arrow_corners`] as polygon `points`.
pub(super) fn arrow_points(dir: Dir, s: f64) -> String {
    arrow_corners(dir, s).map(|(x, y)| format!("{},{}", n(x), n(y))).join(" ")
}

/// Put the polygon tip on the measured dock. Mermaid's 2px overlap with
/// its icon would put a bottom arrow tip inside the service caption.
pub(super) fn arrow_shift(dir: Dir, orig: f64, size: f64) -> f64 {
    match dir {
        Dir::L | Dir::T => orig - size,
        Dir::R | Dir::B => orig,
    }
}

pub(super) fn icon_bounds(size: f64) -> Bounds {
    Bounds {
        x: 0.0,
        y: 0.0,
        w: size,
        h: size,
    }
}

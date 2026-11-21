//! The painted boxes (`getBBox()` of the drawn elements): label text boxes
//! and the arrow polygons.

use super::n;
use crate::diagrams::architecture::db::Dir;
use crate::diagrams::graph::measure::LabelBox;
use crate::svg::Bounds;
use anyhow::{Context, Result};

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
pub(super) fn arrow_points(dir: Dir, s: f64) -> String {
    match dir {
        Dir::L => format!("{},{} 0,{} 0,0", n(s), n(s / 2.0), n(s)),
        Dir::R => format!("0,{} {},0 {},{}", n(s / 2.0), n(s), n(s), n(s)),
        Dir::T => format!("0,0 {},0 {},{}", n(s), n(s / 2.0), n(s)),
        Dir::B => format!("{},0 {},{} 0,{}", n(s / 2.0), n(s), n(s), n(s)),
    }
}

/// Put the polygon tip on the measured dock. Mermaid's 2px overlap with
/// its icon would put a bottom arrow tip inside the service caption.
pub(super) fn arrow_shift(dir: Dir, orig: f64, size: f64) -> f64 {
    match dir {
        Dir::L | Dir::T => orig - size,
        Dir::R | Dir::B => orig,
    }
}

/// The bounds of a polygon's points.
pub(super) fn points_bounds(points: &str) -> Result<Bounds> {
    let mut xs = vec![];
    let mut ys = vec![];
    for p in points.split(' ') {
        let (x, y) = p.split_once(',').context("polygon point")?;
        xs.push(x.parse::<f64>()?);
        ys.push(y.parse::<f64>()?);
    }
    let x = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let y = ys.iter().copied().fold(f64::INFINITY, f64::min);
    Ok(Bounds {
        x,
        y,
        w: xs.iter().copied().fold(f64::NEG_INFINITY, f64::max) - x,
        h: ys.iter().copied().fold(f64::NEG_INFINITY, f64::max) - y,
    })
}

pub(super) fn icon_bounds(size: f64) -> Bounds {
    Bounds {
        x: 0.0,
        y: 0.0,
        w: size,
        h: size,
    }
}

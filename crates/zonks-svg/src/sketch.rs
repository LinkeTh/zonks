//! Bounded seeded Rough.js primitive adapter; no diagram parser/renderer.
pub use crate::rough_rs::core::FillStyle;

use crate::rough_rs::{Config, Drawable, Generator, OpSetType, OpType, Options, ShapeType};
use crate::{common::number as n, escape as e};
use anyhow::{Result, ensure};
use std::fmt::Write;
pub enum Shape<'a> {
    Line([f64; 4]),
    Rectangle([f64; 4]),
    Ellipse([f64; 4]),
    Circle([f64; 3]),
    Polygon(&'a [[f64; 2]]),
    Path(&'a str),
}
#[derive(Clone)]
pub struct Paint {
    pub seed: u32,
    pub roughness: f64,
    /// Empty: no fill (roughjs's undefined `fill`).
    pub fill: String,
    pub fill_style: FillStyle,
    pub stroke: String,
    pub width: f64,
    /// roughjs `strokeLineDash` (`userNodeOverrides`: a pair, `[0, 0]` for
    /// solid; `None`: unset, so no `stroke-dasharray` is written).
    pub stroke_line_dash: Option<Vec<f64>>,
    /// roughjs `fillLineDash` (`userNodeOverrides`: `[0, 0]`).
    pub fill_line_dash: Option<Vec<f64>>,
    /// roughjs `hachureAngle` (default -41).
    pub hachure_angle: f64,
    /// roughjs `hachureGap` (`userNodeOverrides`: 1.5; rough.js's default
    /// -1 is four times the stroke width).
    pub hachure_gap: f64,
}

impl Paint {
    /// The `stroke-dasharray` roughjs writes for the stroke
    /// (`strokeLineDash.join(" ")`), empty when unset.
    pub fn dasharray(&self) -> String {
        dash_text(self.stroke_line_dash.as_deref().unwrap_or_default())
    }
}

/// roughjs's `lineDash.join(" ").trim()`.
fn dash_text(dash: &[f64]) -> String {
    dash.iter().map(|v| n(*v)).collect::<Vec<_>>().join(" ")
}
// Bounds against runaway work and output. roughjs draws a constant number of
// operations per stroked segment; the curve flattening of filled paths and
// ellipse steps grow with the square root of a shape's size; hachure fills
// grow linearly with it.
/// The largest coordinate magnitude, of the inputs and of path data as
/// roughjs normalizes it (absolute, arcs as cubics after their radius
/// correction): [`crate::path`]'s, which measures the painted sketch paths
/// (their jitter can take a shape at the bound past it: an explicit failure
/// there).
const MAX_COORDINATE: f64 = crate::path::MAX_COORDINATE;
/// The most commands of an input path. Mermaid's shape paths have a fixed
/// number of points whatever their size (the largest drawn: 104).
const MAX_PATH_COMMANDS: usize = 512;
/// The longest input path data. A number's shortest form has at most 17
/// significant digits, so the length barely grows with the size (the
/// largest drawn: 3,868).
const MAX_PATH_LEN: usize = 8192;
/// The most points a filled path flattens into (curves split until flat
/// within 1 px, about the square root of their size each; the largest
/// drawn: 104). Its simplification is quadratic in them at worst.
const MAX_FLATTENED_POINTS: usize = 16_384;
/// The most operations of one drawing. A hachure fill draws a double line
/// (four operations) per rounded `hachureGap` (at least 2 px) of the shape's
/// extent perpendicular to the hachure, per pair of crossed edges: at most
/// about two per pixel of that extent for a convex shape, so this fits fills
/// up to about 125,000 px of it (a square of about 88,000 px; the largest
/// drawn: a 2,838 x 27,365 px subgraph, 40,600). A cross-hatch draws two
/// such hachures (Venn's at gaps of 6 px). Each hachure stops early past
/// the bound (`rough_rs::renderer`), so work and memory stay bounded too
/// (a cross-hatch at most twice a hachure's).
pub(crate) const MAX_OPS: usize = 250_000;
const _: () = assert!(MAX_OPS <= crate::path::MAX_SEGMENTS);
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn draw(shape: Shape<'_>, paint: &Paint) -> Result<Drawable> {
    draw_weighted(shape, paint, 1.5)
}

/// [`draw`] with roughjs's `fillWeight` (Mermaid's clusters use 3, kanban
/// sections 4, -1 is rough.js's default; it only sets the hachure stroke
/// width).
pub fn draw_weighted(shape: Shape<'_>, paint: &Paint, fill_weight: f64) -> Result<Drawable> {
    check_paint(&shape, paint, fill_weight)?;
    let gen_options = options(paint, fill_weight);
    let generator = Generator::new(Config::default());
    let drawable = match shape {
        Shape::Line(v) => {
            ensure!(finite(&v), "bounded sketch line required");
            generator.line(v[0], v[1], v[2], v[3], Some(gen_options))
        }
        Shape::Rectangle(v) => {
            // A flat rectangle (an empty swimlane title band) is drawn too.
            ensure!(finite(&v) && v[2] >= 0. && v[3] >= 0., "bounded non-negative sketch rectangle required");
            generator.rectangle(v[0], v[1], v[2], v[3], Some(gen_options))
        }
        Shape::Ellipse(v) => {
            ensure!(finite(&v) && v[2] > 0. && v[3] > 0., "bounded positive sketch ellipse required");
            generator.ellipse(v[0], v[1], v[2], v[3], Some(gen_options))
        }
        Shape::Circle(v) => {
            ensure!(finite(&v) && v[2] > 0., "bounded positive sketch circle required");
            generator.circle(v[0], v[1], v[2], Some(gen_options))
        }
        Shape::Polygon(points) => {
            ensure!(
                (3..=128).contains(&points.len()) && points.iter().all(|v| finite(v)),
                "bounded sketch polygon required"
            );
            generator.polygon(points, Some(gen_options))
        }
        Shape::Path(path) => {
            check_path(path)?;
            // Only a fill flattens the path (`Generator::path`).
            ensure!(
                !crate::rough_rs::generator::path_fills(gen_options.fill.as_deref())
                    || crate::rough_rs::generator::path_flattens_within(path, MAX_FLATTENED_POINTS),
                "sketch path flattening bound"
            );
            generator.path(path, Some(gen_options))
        }
    };
    ensure!(
        !drawable.sets.is_empty()
            && drawable.sets.iter().map(|s| s.ops.len()).sum::<usize>() <= MAX_OPS
            && drawable
                .sets
                .iter()
                .flat_map(|s| s.ops.iter())
                .flat_map(|op| &op.data)
                .all(|v| v.is_finite()),
        "bounded finite sketch operations required"
    );
    Ok(drawable)
}

/// The roughness values verified against rough.js 4.6.6 captures: Mermaid's
/// edges (0.3), double circles (0.2), concurrency dividers (0.5), node
/// shapes and clusters (0.7), rough.js's default (1: composite state frames,
/// Ishikawa arrow heads) and Ishikawa (1.5).
const ROUGHNESS: [f64; 6] = [0.2, 0.3, 0.5, 0.7, 1.0, 1.5];
/// The verified fill weights: rough.js's default (-1: half the stroke
/// width) and Mermaid's 1.5 (nodes), 2 (Venn), 2.5 (Ishikawa), 3 (clusters)
/// and 4 (kanban sections). It only sets the hachure stroke width.
const FILL_WEIGHTS: [f64; 6] = [-1.0, 1.5, 2.0, 2.5, 3.0, 4.0];
/// The verified hachure gaps: rough.js's default (-1: four times the stroke
/// width) and Mermaid's 1.5 (nodes), 5 (Ishikawa), 6 and 8 (Venn).
const HACHURE_GAPS: [f64; 5] = [-1.0, 1.5, 5.0, 6.0, 8.0];

/// Rejects unverified fill weights, roughness, paint and fill styles.
fn check_paint(shape: &Shape<'_>, paint: &Paint, fill_weight: f64) -> Result<()> {
    ensure!(FILL_WEIGHTS.contains(&fill_weight), "unverified sketch fill weight");
    // Zero roughness is verified against Mermaid's goldens for circles
    // only (`filledCircle`, `crossedCircle`, `stateEnd`). Seed 0 would draw
    // from the page's `Math.random`.
    ensure!(
        paint.seed != 0 && (ROUGHNESS.contains(&paint.roughness) || (paint.roughness == 0.0 && matches!(shape, Shape::Circle(_)))),
        "only independently verified, seeded roughness is supported"
    );
    // From roughness 1 a hachure draws its skip offset as
    // `randomizer.next() || Math.random()`: seed 2^31 draws only zeros, so
    // rough.js would fall back to the page's random numbers.
    let hatched = !paint.fill.is_empty() && paint.fill_style != FillStyle::Solid;
    ensure!(
        !hatched || paint.roughness < 1.0 || paint.seed != 1 << 31,
        "handDrawnSeed 2147483648 at roughness 1 or more is not implemented"
    );
    ensure!(HACHURE_GAPS.contains(&paint.hachure_gap), "unverified sketch hachure gap");
    // `MAX_OPS` assumes hachure lines at least 2 px apart (the gap as
    // rough.js rounds it; its default is four stroke widths).
    let gap = if paint.hachure_gap < 0.0 { paint.width * 4.0 } else { paint.hachure_gap };
    ensure!((gap.max(0.1) + 0.5).floor() >= 2.0, "sketch hachure gaps under 2 px are not implemented");
    let bounded_dash = |dash: &Option<Vec<f64>>| dash.as_ref().is_none_or(|d| d.len() <= 2 && d.iter().all(|v| v.is_finite()));
    // The stroke width is only written out, besides the default hachure gap
    // (bounded above) and fill weight: any width up to the coordinate bound
    // draws the same operations.
    ensure!(
        paint.width.is_finite()
            && paint.width >= 0.
            && paint.width <= MAX_COORDINATE
            && paint.fill.len() <= 128
            && paint.stroke.len() <= 128
            && bounded_dash(&paint.stroke_line_dash)
            && bounded_dash(&paint.fill_line_dash),
        "bounded sketch paint required"
    );
    Ok(())
}

/// roughjs's options for `paint`.
fn options(paint: &Paint, fill_weight: f64) -> Options {
    Options {
        seed: Some(paint.seed.into()),
        roughness: Some(paint.roughness),
        fill: (!paint.fill.is_empty()).then(|| paint.fill.clone()),
        fill_style: Some(paint.fill_style),
        fill_weight: Some(fill_weight),
        hachure_gap: Some(paint.hachure_gap),
        stroke: Some(paint.stroke.clone()),
        stroke_width: Some(paint.width),
        fill_line_dash: paint.fill_line_dash.clone(),
        stroke_line_dash: paint.stroke_line_dash.clone(),
        hachure_angle: Some(paint.hachure_angle),
        ..Default::default()
    }
}

/// Coordinates within the sketch bounds.
fn finite(v: &[f64]) -> bool {
    v.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE)
}

/// Rejects empty, overlong or out-of-bounds path data.
fn check_path(path: &str) -> Result<()> {
    ensure!(!path.is_empty() && path.len() <= MAX_PATH_LEN, "bounded sketch path required");
    let mut count = 0;
    for segment in svgtypes::PathParser::from(path) {
        use svgtypes::PathSegment::*;
        let values = match segment? {
            MoveTo { x, y, .. } | LineTo { x, y, .. } | SmoothQuadratic { x, y, .. } => {
                vec![x, y]
            }
            HorizontalLineTo { x, .. } => vec![x],
            VerticalLineTo { y, .. } => vec![y],
            CurveTo { x1, y1, x2, y2, x, y, .. } => vec![x1, y1, x2, y2, x, y],
            SmoothCurveTo { x2, y2, x, y, .. } => vec![x2, y2, x, y],
            Quadratic { x1, y1, x, y, .. } => vec![x1, y1, x, y],
            EllipticalArc {
                rx,
                ry,
                x_axis_rotation,
                x,
                y,
                ..
            } => vec![rx, ry, x_axis_rotation, x, y],
            ClosePath { .. } => vec![],
        };
        count += 1;
        ensure!(count <= MAX_PATH_COMMANDS && finite(&values), "sketch path coordinate/command bound");
    }
    ensure!(count > 0, "sketch path needs commands");
    ensure!(
        crate::rough_rs::generator::path_within(path, MAX_COORDINATE),
        "sketch path coordinate/command bound"
    );
    Ok(())
}
/// `rough.svg(elem).path(d, {roughness, seed})` with roughjs's other
/// defaults (stroke `#000`, width 1, no fill): the data of its path.
pub fn stroke_path(path: &str, seed: u32, roughness: f64) -> Result<String> {
    ensure!(
        seed != 0 && [0.3, 0.7].contains(&roughness),
        "only independently verified nonzero seeded roughness is supported"
    );
    ensure!(
        !path.is_empty() && path.len() <= MAX_PATH_LEN && crate::rough_rs::generator::path_within(path, MAX_COORDINATE),
        "bounded sketch path required"
    );
    let options = Options {
        seed: Some(seed.into()),
        roughness: Some(roughness),
        ..Default::default()
    };
    let drawable = Generator::new(Config::default()).path(path, Some(options));
    ensure!(
        drawable.sets.len() == 1
            && drawable.sets[0].set_type == OpSetType::Path
            && drawable.sets[0].ops.iter().flat_map(|op| &op.data).all(|v| v.is_finite()),
        "bounded finite stroke operations required"
    );
    ensure!(
        drawable.options.stroke == "#000" && drawable.options.stroke_width == 1.0,
        "roughjs default stroke changed"
    );
    Ok(path_data(&drawable.sets[0]))
}

/// The path data of each of `drawable`'s sets, in order (the `d` of
/// [`svg_paths`]).
pub fn paths(drawable: &Drawable) -> Vec<String> {
    drawable.sets.iter().map(path_data).collect()
}

/// The bounds [`crate::path::path`] gives for the `d` of each of
/// [`svg_paths`]' `paths` of `drawable`, measured from the drawing's
/// operations as [`path_data`] writes them ([`written`]), so they are the
/// numbers the `d` reads back as.
pub fn path_bounds(drawable: &Drawable, paths: &[SketchPath]) -> Vec<Result<crate::Bounds>> {
    drawable
        .sets
        .iter()
        .zip(paths)
        .map(|(set, path)| {
            let len = path.attrs.iter().find(|(name, _)| *name == "d").map_or(0, |(_, d)| d.len());
            let ops: Vec<(char, Vec<f64>)> = (set.ops.iter())
                .map(|op| {
                    let (command, n) = match op.op {
                        OpType::Move => ('M', 2),
                        OpType::LineTo => ('L', 2),
                        OpType::BCurveTo => ('C', 6),
                    };
                    (command, op.data[..n].iter().map(|&v| written(v)).collect())
                })
                .collect();
            crate::path::path_of_commands(ops.iter().map(|(command, numbers)| (*command, &numbers[..])), len)
        })
        .collect()
}

/// A sketch number as [`path_data`] writes it: to two decimals, where
/// roughjs writes full precision. Invisible at 0.01 px, and it more than
/// halves the size of a hand-drawn diagram (mostly hachure fills).
fn written(value: f64) -> f64 {
    zonks_num::math::round(value * 100.0) / 100.0
}

fn path_data(set: &crate::rough_rs::OpSet) -> String {
    use zonks_num::number::push_finite;
    let mut d = String::new();
    // `separators[k]` precedes the k-th number of an operation.
    let numbers = |d: &mut String, command: char, data: &[f64], separators: &[&str]| {
        d.push(command);
        for (k, &value) in data.iter().enumerate() {
            d.push_str(separators[k]);
            push_finite(d, written(value));
        }
    };
    for (i, op) in set.ops.iter().enumerate() {
        if i > 0 {
            d.push(' ');
        }
        match op.op {
            OpType::Move => numbers(&mut d, 'M', &op.data[..2], &["", " "]),
            OpType::LineTo => numbers(&mut d, 'L', &op.data[..2], &["", " "]),
            OpType::BCurveTo => numbers(&mut d, 'C', &op.data[..6], &["", " ", ", ", " ", ", ", " "]),
        }
    }
    d
}
/// One `<path>` of roughjs's `svg` output: its attributes in the order
/// roughjs sets them (`d`, `stroke`, `stroke-width`, `fill`, then
/// `fill-rule` and `stroke-dasharray` when present), values as text.
#[derive(Clone, Debug, PartialEq)]
pub struct SketchPath {
    pub attrs: Vec<(&'static str, String)>,
}

/// The paths roughjs's `svg` draws for `drawable`, in order.
pub fn svg_paths(drawable: &Drawable) -> Vec<SketchPath> {
    let mut out = vec![];
    for set in &drawable.sets {
        let o = &drawable.options;
        let (stroke, width, fill, dash) = match set.set_type {
            OpSetType::Path => (o.stroke.as_str(), o.stroke_width, "none", o.stroke_line_dash.as_ref()),
            OpSetType::FillSketch => (
                o.fill.as_deref().unwrap_or(""),
                if o.fill_weight < 0. { o.stroke_width / 2. } else { o.fill_weight },
                "none",
                o.fill_line_dash.as_ref(),
            ),
            OpSetType::FillPath => ("none", 0., o.fill.as_deref().unwrap_or(""), None),
        };
        let mut attrs = vec![
            ("d", path_data(set)),
            ("stroke", stroke.to_owned()),
            ("stroke-width", n(width)),
            ("fill", fill.to_owned()),
        ];
        if set.set_type == OpSetType::FillPath && matches!(drawable.shape, ShapeType::Curve | ShapeType::Polygon) {
            attrs.push(("fill-rule", "evenodd".to_owned()));
        }
        if let Some(dash) = dash {
            attrs.push(("stroke-dasharray", dash_text(dash)));
        }
        out.push(SketchPath { attrs });
    }
    out
}

/// roughjs's `svg` output for `drawable`: a `<g>` of its [`svg_paths`].
pub fn svg(drawable: &Drawable) -> String {
    let mut out = String::from("<g>");
    for path in svg_paths(drawable) {
        out.push_str("<path");
        for (name, value) in &path.attrs {
            write!(out, " {name}=\"{}\"", e(value)).unwrap();
        }
        out.push_str("></path>");
    }
    out.push_str("</g>");
    out
}

#[cfg(test)]
mod tests;

//! Mermaid's zero-roughness roughjs drawings of node shapes:
//! `userNodeOverrides` and the drawn paths with their boxes.
use super::geometry::Bounds;
use super::{Measure, Painted, Rect};
use crate::diagrams::graph::data::LayoutNode;
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// How a zero-roughness roughjs shape is drawn and styled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RoughKind {
    /// `rc.path(createPathFromPoints(points))`, styles on the paths.
    Path,
    /// `shadedProcess`: `rc.polygon(points)`, `cssStyles` on the group
    /// and the node styles on the paths.
    ShadedPolygon,
    /// `rc.path`, styled through `selectChildren("path")`: nested groups'
    /// paths keep no style.
    Children,
    /// `rc.polygon(points)`, styled like [`RoughKind::Path`].
    Polygon,
    /// `rc.rectangle`: polygon data without `fill-rule`.
    Rectangle,
    /// `rc.path` drawings each merged into one path in its own group
    /// (`mergePaths`: the fill and stroke data joined).
    Merged,
}

/// One drawing of a [`Painted::Rough`] group.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RoughPath {
    pub(crate) points: Vec<(f64, f64)>,
    /// Inserted into the outer group in its own `<g>` with these
    /// attributes.
    pub(crate) nested: Option<GroupAttrs>,
    /// `createPathFromPoints` keeps its `Z`.
    pub(crate) closed: bool,
    /// Drawn with the node's fill (else `fill: "none"`: no fill path).
    pub(crate) filled: bool,
}

/// Outer drawings only.
pub(super) fn outer(paths: Vec<Vec<(f64, f64)>>) -> Vec<RoughPath> {
    paths
        .into_iter()
        .map(|points| RoughPath {
            points,
            nested: None,
            closed: true,
            filled: true,
        })
        .collect()
}

/// A roughjs group's attributes, in order.
pub(crate) type GroupAttrs = Vec<(&'static str, String)>;

/// The roughjs group's usual class.
pub(super) const OUTER: &str = "basic label-container outer-path";

/// The group with the usual class.
pub(super) fn outer_group() -> GroupAttrs {
    vec![("class", OUTER.into())]
}

/// The group with the usual class and a transform.
pub(super) fn outer_group_at(transform: String) -> GroupAttrs {
    vec![("class", OUTER.into()), ("transform", transform)]
}

/// A [`Painted::Rough`] drawing; the group's `getBBox()` (without its
/// own transform) is the node's size: the union of its paths' boxes.
pub(super) fn rough(
    paths: Vec<RoughPath>,
    group: GroupAttrs,
    kind: RoughKind,
    (tx, ty): (f64, f64),
    bounds: &mut Bounds,
    rough_size: &mut Option<(f64, f64)>,
) -> Painted {
    let mut own: Option<Rect> = None;
    for path in &paths {
        let (fill, stroke) = rough_path_data(path);

        for d in fill.into_iter().chain([stroke]) {
            crate::output::dom::bbox::grow(&mut own, crate::svg::path::bounding_box(&d));
        }
    }
    let own = own.expect("paths");
    bounds.add(own.translated(tx, ty));
    *rough_size = Some((own.w, own.h));
    Painted::Rough {
        paths,
        group,
        kind,
        colors: None,
    }
}

/// A roughjs shape's drawings: the point lists of [`rough`], the group's
/// attributes, how they are drawn and the group's translation.
pub(super) struct RoughDrawing {
    pub(super) paths: Vec<RoughPath>,
    pub(super) group: GroupAttrs,
    pub(super) kind: RoughKind,
    pub(super) offset: (f64, f64),
}

/// The fill and stroke path data of one zero-roughness drawing.
pub(crate) fn rough_path_data(path: &RoughPath) -> (Option<String>, String) {
    let d = polyline(&path.points, path.closed);
    (path.filled.then(|| d.clone()), d)
}

/// A zero-roughness rough.js drawing of straight segments as plain path
/// data: the polyline through `points`, back to the first one when
/// `closed` (moves and lines only, which the path bounds read).
pub(crate) fn polyline(points: &[(f64, f64)], closed: bool) -> String {
    let back = points.first().filter(|_| closed);
    let mut d = String::new();
    for (i, &(x, y)) in points.iter().chain(back).enumerate() {
        d.push_str(if i == 0 { "M" } else { " L" });
        zonks_num::number::push_finite(&mut d, x);
        d.push(' ');
        zonks_num::number::push_finite(&mut d, y);
    }
    d
}

/// The segment from (`x`, `y`) to (`x2`, `y2`) as path data.
pub(crate) fn line_path(x: f64, y: f64, x2: f64, y2: f64) -> String {
    polyline(&[(x, y), (x2, y2)], false)
}

/// A circle of diameter `d` around the origin as path data.
pub(crate) fn circle_path(d: f64) -> String {
    let r = n(d.abs() / 2.0);
    format!("M{r} 0 A{r} {r} 0 1 0 -{r} 0 A{r} {r} 0 1 0 {r} 0")
}

impl Measure<'_> {
    /// `userNodeOverrides(node, {})`: the roughjs options of a node.
    pub(super) fn rough_paint(&self, node: &LayoutNode) -> Result<Paint> {
        rough_paint(self.config, node)
    }
}

/// `compileStyles(node).stylesMap` (`styles2Map`): class styles, then the
/// node's; a later key replaces an earlier one, and a value is the text
/// between the first and second `:`, trimmed (empty without one).
pub(crate) fn styles_map(node: &LayoutNode) -> Vec<(String, String)> {
    let mut styles: Vec<(String, String)> = vec![];
    for style in node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten()) {
        let mut parts = style.split(':');
        let key = parts.next().unwrap_or("").trim().to_owned();
        let value = parts.next().map(|v| v.trim().to_owned()).unwrap_or_default();
        styles.retain(|(k, _)| *k != key);
        styles.push((key, value));
    }
    styles
}

/// `userNodeOverrides(node, {})`: the roughjs options of a node.
pub(crate) fn rough_paint(config: &Value, node: &LayoutNode) -> Result<Paint> {
    let styles = styles_map(node);
    let get = |k: &str| styles.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    // `getStrokeDashArray`: whitespace-separated `Number`s, NaN as 0;
    // one value is used for both.
    let dash = match get("stroke-dasharray").filter(|v| !v.is_empty()) {
        None => [0.0, 0.0],
        Some(text) => {
            // A number; anything else (or a negative or non-finite one) is 0.
            let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(0.0);
            // `.trim().split(/\s+/)` with JavaScript's `\s`.
            let parts: Vec<&str> = text.split(crate::parse::js_space).filter(|p| !p.is_empty()).collect();
            match parts.as_slice() {
                [one] => {
                    let v = number(one);
                    [v, v]
                }
                [first, second, ..] => [number(first), number(second)],
                [] => [0.0, 0.0],
            }
        }
    };
    let theme = &config["themeVariables"];
    let fill = match get("fill").filter(|v| !v.is_empty()) {
        Some(f) => f,
        None => theme["mainBkg"].as_str().context("themeVariables.mainBkg")?.to_owned(),
    };
    let stroke = match get("stroke").filter(|v| !v.is_empty()) {
        Some(s) => s,
        None => theme["nodeBorder"].as_str().context("themeVariables.nodeBorder")?.to_owned(),
    };
    // An unreadable or negative width is the default.
    let width = get("stroke-width")
        .and_then(|w| w.replacen("px", "", 1).trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(1.3);
    // roughjs skips the fill of an empty `fill` (falsy).
    ensure!(
        !fill.is_empty() && !stroke.is_empty(),
        "shapes with an empty fill or stroke are not implemented"
    );
    Ok(Paint {
        fill,
        stroke,
        width,
        stroke_line_dash: dash.to_vec(),
    })
}

/// A roughjs drawing appended to `parent` as roughjs's `svg` writes it (its
/// `<g>` and paths), the group taking the attributes of `attrs` that are
/// set, in order, and every path `path_style` as its `style`.
pub(crate) fn sketch_into(dom: &mut Dom, parent: NodeId, paths: &[SketchPath], attrs: &[(&str, Option<&str>)], path_style: Option<&str>) -> NodeId {
    let (g, elements) = crate::diagrams::graph::paint::append_sketch(dom, parent, paths);
    for (name, value) in attrs {
        if let Some(value) = value {
            dom.attr(g, name, *value);
        }
    }
    if let Some(style) = path_style {
        for path in elements {
            dom.attr(path, "style", style);
        }
    }
    g
}

/// A roughjs drawing's paths appended to `parent` without their group,
/// each taking `style` last.
pub(crate) fn append_paths(dom: &mut Dom, parent: NodeId, paths: &[SketchPath], style: Option<&str>) {
    for path in paths {
        let element = dom.append(parent, "path");
        for (name, value) in &path.attrs {
            dom.attr(element, name, value.as_str());
        }
        if let Some(style) = style {
            dom.attr(element, "style", style);
        }
    }
}

/// [`sketch_into`] a new fragment, without path styles.
pub(crate) fn sketched(paths: &[SketchPath], attrs: &[(&str, Option<&str>)]) -> Fragment {
    let mut fragment = Fragment::new();
    sketch_into(&mut fragment, Fragment::ROOT, paths, attrs, None);
    fragment
}

/// `userNodeOverrides(node, {})` as the zero-roughness drawings read it:
/// fill, stroke, stroke width and `strokeLineDash`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Paint {
    pub(crate) fill: String,
    pub(crate) stroke: String,
    pub(crate) width: f64,
    pub(crate) stroke_line_dash: Vec<f64>,
}

impl Paint {
    /// The `stroke-dasharray` roughjs writes for the stroke
    /// (`strokeLineDash.join(" ")`).
    pub(crate) fn dasharray(&self) -> String {
        self.stroke_line_dash.iter().map(|v| n(*v)).collect::<Vec<_>>().join(" ")
    }
}

/// One `<path>` of roughjs's `svg` output: its attributes in the order
/// roughjs sets them, values as text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SketchPath {
    pub(crate) attrs: Vec<(&'static str, String)>,
}

/// `rc.circle(0, 0, d, options)` at roughness 0 with a solid fill
/// (rough.js 4.6.6's `ellipse`, its core points only): the fill path (with
/// a fill), then the stroke path (unless `none`), and the union of their
/// boxes. Numbers are written to two decimals.
pub(super) fn circle(d: f64, paint: &Paint) -> Result<(Vec<SketchPath>, Rect)> {
    ensure!(
        d.is_finite()
            && d > 0.0
            && (0.0..=crate::svg::path::MAX_COORDINATE).contains(&paint.width)
            && paint.fill.len() <= 128
            && paint.stroke.len() <= 128
            && paint.stroke_line_dash.len() <= 2,
        "bounded sketch paint required"
    );
    use std::f64::consts::PI;
    use zonks_num::math::{cos, round, sin};
    // `generateEllipseParams` (no random offsets at roughness 0).
    let (cx, cy) = (0.0, 0.0);
    let half = d / 2.0;
    let psq = (PI * 2.0 * ((half * half + half * half) / 2.0).sqrt()).sqrt();
    let step_count = 9.0_f64.max((9.0 / 200.0_f64.sqrt()) * psq).ceil();
    let r = half.abs();
    // `_computeEllipsePoints` with `coreOnly`.
    let increment = (PI * 2.0) / step_count / 4.0;
    let mut points = vec![(cx + r * cos(-increment), cy + r * sin(-increment))];
    let mut angle = 0.0;
    while angle <= PI * 2.0 {
        points.push((cx + r * cos(angle), cy + r * sin(angle)));
        angle += increment;
    }
    points.push((cx + r, cy));
    points.push((cx + r * cos(increment), cy + r * sin(increment)));
    // `_curve(points)` (curve tightness 0), each number to two decimals.
    let mut path = String::new();
    let mut push = |separator: &str, (x, y): (f64, f64)| {
        path.push_str(separator);
        zonks_num::number::push_finite(&mut path, round(x * 100.0) / 100.0);
        path.push(' ');
        zonks_num::number::push_finite(&mut path, round(y * 100.0) / 100.0);
    };
    push("M", points[1]);
    for i in 1..points.len() - 2 {
        let (p, q) = (points[i], points[i + 1]);
        let (before, after) = (points[i - 1], points[i + 2]);
        push(" C", (p.0 + (q.0 - before.0) / 6.0, p.1 + (q.1 - before.1) / 6.0));
        push(", ", (q.0 + (p.0 - after.0) / 6.0, q.1 + (p.1 - after.1) / 6.0));
        push(", ", q);
    }
    let bounds = crate::svg::path::path(&path)?;
    let mut paths = vec![];
    if !paint.fill.is_empty() {
        paths.push(SketchPath {
            attrs: vec![
                ("d", path.clone()),
                ("stroke", "none".into()),
                ("stroke-width", "0".into()),
                ("fill", paint.fill.clone()),
            ],
        });
    }
    if paint.stroke != "none" {
        paths.push(SketchPath {
            attrs: vec![
                ("d", path),
                ("stroke", paint.stroke.clone()),
                ("stroke-width", n(paint.width)),
                ("fill", "none".into()),
                ("stroke-dasharray", paint.dasharray()),
            ],
        });
    }
    Ok((paths, bounds))
}

#[cfg(test)]
mod tests;

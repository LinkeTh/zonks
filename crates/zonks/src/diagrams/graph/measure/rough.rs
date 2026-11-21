//! roughjs drawings of node shapes: seeds, `userNodeOverrides` and the
//! sketched paths with their boxes.
use super::geometry::Bounds;
use super::{Measure, Painted, Rect};
use crate::diagrams::graph::data::LayoutNode;
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// `handDrawnSeed` as rough.js's `Random` uses it: 0 (or absent) draws from
/// the page's `Math.random`; an integer seeds `Math.imul`, which reads it as
/// a 32-bit integer.
fn rough_seed(config: &Value) -> Result<u32> {
    let Some(value) = config.get("handDrawnSeed") else {
        return Ok(0);
    };
    let seed = value.as_f64().context("handDrawnSeed")?;
    if seed == 0.0 {
        return Ok(0);
    }
    // `Math.imul`'s ToInt32: the integer modulo 2^32.
    let bits = (seed.fract() == 0.0 && seed.abs() < 9_007_199_254_740_992.0)
        .then(|| (seed as i64).rem_euclid(1 << 32) as u32)
        .filter(|bits| *bits != 0);
    bits.with_context(|| format!("handDrawnSeed {seed} is not implemented"))
}

/// The seed of a rough.js drawing: `handDrawnSeed`, or 1 when it is absent
/// or 0. Mermaid then draws from the page's
/// `Math.random`; zonks seeds it instead, so the output stays
/// deterministic. At roughness 0 (the classic look) the seed only moves
/// control points along straight segments, so it does not change the
/// drawing.
pub(crate) fn drawing_seed(config: &Value) -> Result<u32> {
    Ok(match rough_seed(config)? {
        0 => 1,
        seed => seed,
    })
}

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
            let r = crate::svg::path::bounding_box(&d);
            own = Some(match own {
                None => r,
                Some(o) => crate::svg::path::union(o, r),
            });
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
/// attributes, how they are drawn, the drawing the handler gives
/// `fillStyle: "solid"` (handDrawn only) and the group's translation.
pub(super) struct RoughDrawing {
    pub(super) paths: Vec<RoughPath>,
    pub(super) group: GroupAttrs,
    pub(super) kind: RoughKind,
    pub(super) solid: Option<usize>,
    pub(super) offset: (f64, f64),
}

/// The handDrawn counterpart of [`rough`]: each drawing drawn by rough.js
/// with `paint` (`userNodeOverrides(node, {})` keeping its roughness and
/// hachure fill; `fill: "none"` for unfilled drawings, a solid fill for the
/// drawing `solid` names), in the same groups, with no styles on its paths
/// (the handlers style them only outside the handDrawn look). `Merged`
/// drawings stay unmerged, each in its own group. The group's `getBBox()`
/// (without its own transform) is the node's size.
pub(super) fn sketch_rough(
    drawing: &RoughDrawing,
    paint: &crate::svg::sketch::Paint,
    bounds: &mut Bounds,
    rough_size: &mut Option<(f64, f64)>,
) -> Result<Painted> {
    let RoughDrawing {
        paths,
        group,
        kind,
        solid,
        offset: (tx, ty),
    } = drawing;
    let (kind, solid) = (*kind, *solid);
    use crate::svg::sketch::Shape;
    let mut svg = Fragment::new();
    let outer = svg.append(Fragment::ROOT, "g");
    for (name, value) in group {
        svg.attr(outer, name, value.as_str());
    }
    let mut own: Option<Rect> = None;
    for (i, path) in paths.iter().enumerate() {
        let mut paint = paint.clone();
        if !path.filled {
            paint.fill = "none".into();
        }
        if solid == Some(i) {
            paint.fill_style = crate::svg::sketch::FillStyle::Solid;
        }
        let corners: Vec<[f64; 2]>;
        let d: String;
        let shape = match kind {
            RoughKind::Polygon | RoughKind::ShadedPolygon => {
                corners = path.points.iter().map(|&(x, y)| [x, y]).collect();
                Shape::Polygon(&corners)
            }
            RoughKind::Rectangle => {
                anyhow::bail!("handDrawn rectangles are sketched by their handlers")
            }
            RoughKind::Path | RoughKind::Children | RoughKind::Merged => {
                let closed = super::geometry::path_from_points(&path.points);
                // `createPathFromPoints(points).replace("Z", "")`.
                d = if path.closed { closed } else { closed.replacen('Z', "", 1) };
                Shape::Path(&d)
            }
        };
        let (drawn, b) = sketch(shape, &paint)?;
        own = Some(own.map_or(b, |o| crate::svg::path::union(o, b)));
        let nested = match (&path.nested, kind) {
            (Some(attrs), _) => Some(attrs.clone()),
            (None, RoughKind::Merged) => Some(vec![]),
            (None, _) => None,
        };
        let parent = match nested {
            Some(attrs) => {
                let g = svg.append(outer, "g");
                for (name, value) in &attrs {
                    svg.attr(g, name, value.as_str());
                }
                g
            }
            None => outer,
        };
        append_paths(&mut svg, parent, &drawn, None);
    }
    let own = own.context("roughjs shapes draw paths")?;
    bounds.add(own.translated(*tx, *ty));
    *rough_size = Some((own.w, own.h));
    Ok(Painted::Sketch { svg })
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
    pub(super) fn rough_paint(&self, node: &LayoutNode) -> Result<crate::svg::sketch::Paint> {
        rough_paint(self.config, node)
    }
}

/// `userNodeOverrides(node, {})`: the roughjs options of a node.
pub(crate) fn rough_paint(config: &Value, node: &LayoutNode) -> Result<crate::svg::sketch::Paint> {
    node_overrides(config, node)
}

/// rough.js's default options with only the seed set (`{seed:
/// handDrawnSeed}`): roughness 1, a 1 px `#000` stroke, no fill, no line
/// dashes, the default hachure gap (and fill weight: draw with -1).
pub(crate) fn default_paint(config: &Value) -> Result<crate::svg::sketch::Paint> {
    Ok(crate::svg::sketch::Paint {
        seed: drawing_seed(config)?,
        roughness: 1.0,
        fill: String::new(),
        fill_style: crate::svg::sketch::FillStyle::Hachure,
        stroke: "#000".into(),
        width: 1.0,
        stroke_line_dash: None,
        fill_line_dash: None,
        hachure_angle: -41.0,
        hachure_gap: -1.0,
    })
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

fn node_overrides(config: &Value, node: &LayoutNode) -> Result<crate::svg::sketch::Paint> {
    {
        let seed = drawing_seed(config)?;
        let styles = styles_map(node);
        let get = |k: &str| styles.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        // `getStrokeDashArray`: whitespace-separated `Number`s, NaN as 0;
        // one value is used for both.
        let dash = match get("stroke-dasharray").filter(|v| !v.is_empty()) {
            None => [0.0, 0.0],
            Some(text) => {
                // JavaScript `Number`: decimal literals (overflow to
                // Infinity is not supported); other text is NaN, read as 0.
                // Hex, binary, octal and `Infinity` literals fail.
                let number = |s: &str| -> Result<f64> {
                    let decimal = {
                        let t = s.strip_prefix(['+', '-']).unwrap_or(s);
                        let (mantissa, exponent) = match t.find(['e', 'E']) {
                            Some(i) => (&t[..i], Some(&t[i + 1..])),
                            None => (t, None),
                        };
                        let digits = mantissa.chars().filter(char::is_ascii_digit).count();
                        digits > 0
                            && mantissa.chars().all(|c| c.is_ascii_digit() || c == '.')
                            && mantissa.matches('.').count() <= 1
                            && exponent.is_none_or(|e| {
                                let e = e.strip_prefix(['+', '-']).unwrap_or(e);
                                !e.is_empty() && e.chars().all(|c| c.is_ascii_digit())
                            })
                    };
                    if decimal {
                        return s
                            .parse::<f64>()
                            .ok()
                            .filter(|v| v.is_finite())
                            .with_context(|| format!("stroke-dasharray {text} is not implemented"));
                    }
                    let lower = s.to_ascii_lowercase();
                    let literal = s.trim_start_matches(['+', '-']);
                    ensure!(
                        !lower.starts_with("0x") && !lower.starts_with("0b") && !lower.starts_with("0o") && literal != "Infinity",
                        "stroke-dasharray {text} is not implemented"
                    );
                    Ok(0.0)
                };
                // `.trim().split(/\s+/)` with JavaScript's `\s`.
                let parts: Vec<&str> = text.split(crate::parse::js_space).filter(|p| !p.is_empty()).collect();
                match parts.as_slice() {
                    [one] => {
                        let v = number(one)?;
                        [v, v]
                    }
                    [first, second, ..] => [number(first)?, number(second)?],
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
        // roughjs writes the option as given (a string here): only
        // spellings JavaScript would print back unchanged are supported.
        let width = match get("stroke-width").filter(|v| !v.is_empty()) {
            Some(w) => {
                let raw = w.replacen("px", "", 1);
                let parsed: f64 = raw
                    .parse()
                    .ok()
                    .filter(|v: &f64| v.is_finite() && n(*v) == raw)
                    .with_context(|| format!("stroke-width {w} is not implemented"))?;
                parsed
            }
            None => 1.3,
        };
        // roughjs skips the fill of an empty `fill` (falsy); rough-rs would
        // hatch it.
        ensure!(
            !fill.is_empty() && !stroke.is_empty(),
            "handDrawn shapes with an empty fill or stroke are not implemented"
        );
        Ok(crate::svg::sketch::Paint {
            seed,
            roughness: 0.7,
            fill,
            fill_style: crate::svg::sketch::FillStyle::Hachure,
            stroke,
            width,
            stroke_line_dash: Some(dash.to_vec()),
            fill_line_dash: Some(vec![0.0, 0.0]),
            hachure_angle: -41.0,
            hachure_gap: 1.5,
        })
    }
}

/// A roughjs drawing's paths (its `<g>` written by [`sketch_into`]) and the
/// union of their boxes (the group's `getBBox()`).
pub(super) fn sketch(shape: crate::svg::sketch::Shape<'_>, paint: &crate::svg::sketch::Paint) -> Result<(Vec<crate::svg::sketch::SketchPath>, Rect)> {
    sketch_paths_weighted(shape, paint, 1.5)
}

/// A roughjs drawing appended to `parent` as roughjs's `svg` writes it (its
/// `<g>` and paths), the group taking the attributes of `attrs` that are
/// set, in order, and every path `path_style` as its `style`.
pub(crate) fn sketch_into(
    dom: &mut Dom,
    parent: NodeId,
    paths: &[crate::svg::sketch::SketchPath],
    attrs: &[(&str, Option<&str>)],
    path_style: Option<&str>,
) -> NodeId {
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
pub(crate) fn append_paths(dom: &mut Dom, parent: NodeId, paths: &[crate::svg::sketch::SketchPath], style: Option<&str>) {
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
pub(crate) fn sketched(paths: &[crate::svg::sketch::SketchPath], attrs: &[(&str, Option<&str>)]) -> Fragment {
    let mut fragment = Fragment::new();
    sketch_into(&mut fragment, Fragment::ROOT, paths, attrs, None);
    fragment
}

/// [`sketch`] with roughjs's `fillWeight`.
pub(crate) fn sketch_paths_weighted(
    shape: crate::svg::sketch::Shape<'_>,
    paint: &crate::svg::sketch::Paint,
    fill_weight: f64,
) -> Result<(Vec<crate::svg::sketch::SketchPath>, Rect)> {
    let drawing = crate::svg::sketch::draw_weighted(shape, paint, fill_weight)?;
    let paths = crate::svg::sketch::svg_paths(&drawing);
    // Each drawn path's box (the drawing's sets in order).
    let mut rough: Option<Rect> = None;
    for b in crate::svg::sketch::path_bounds(&drawing, &paths) {
        let b = b?;
        rough = Some(rough.map_or(b, |a| crate::svg::path::union(a, b)));
    }
    Ok((paths, rough.context("empty roughjs shape")?))
}

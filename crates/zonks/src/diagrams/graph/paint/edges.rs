//! Edge paths (`insertEdge`): curves, marker offsets, dash arrays, the
//! coloured marker clones each edge asks for.
use super::Painting;
use crate::diagnostics::Site;
use crate::diagrams::graph::placed::{P, PlacedEdge};
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use crate::svg::path::PathBounds;
use crate::svg::path_length::Measure;
use anyhow::{Context, Result, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use std::fmt::Write;
use zonks_num::number::push_finite;

#[cfg(test)]
mod tests;

/// `value` when it is one of `known`, else `default` (a `switch` with a
/// default branch).
fn one_of<'a>(value: Option<&'a str>, known: &[&str], default: &'a str) -> &'a str {
    value.filter(|v| known.contains(v)).unwrap_or(default)
}

/// `markerOffsets` (`utils/lineWithOffset.ts`).
pub(crate) fn marker_offset(arrow: &str) -> Option<f64> {
    match arrow {
        "aggregation" | "extension" | "composition" => Some(17.25),
        "dependency" => Some(6.0),
        "lollipop" => Some(13.5),
        "arrow_point" => Some(4.0),
        "arrow_barb_neo" => Some(5.5),
        _ => None,
    }
}

/// `markerOffsets2`.
fn marker_offset2(arrow: &str) -> f64 {
    match arrow {
        "arrow_point" => 4.0,
        "arrow_cross" | "arrow_circle" => 12.5,
        _ => 0.0,
    }
}

/// `applyMarkerOffsetsToPoints`: endpoints pulled back by the marker
/// offset along their segment (an offset of 0 changes nothing).
fn apply_marker_offsets(points: &mut [P], start: &str, end: &str) {
    let len = points.len();
    if len < 2 {
        return;
    }
    // With two points the end offset still uses the original start.
    let (a, b) = (points[len - 2], points[len - 1]);
    if let Some(offset) = marker_offset(start).filter(|o| *o != 0.0) {
        let angle = zonks_num::math::atan2(points[1].y - points[0].y, points[1].x - points[0].x);
        points[0].x += offset * zonks_num::math::cos(angle);
        points[0].y += offset * zonks_num::math::sin(angle);
    }
    if let Some(offset) = marker_offset(end).filter(|o| *o != 0.0) {
        let angle = zonks_num::math::atan2(b.y - a.y, b.x - a.x);
        points[len - 1] = P {
            x: b.x - offset * zonks_num::math::cos(angle),
            y: b.y - offset * zonks_num::math::sin(angle),
        };
    }
}

/// `prefix` and `point` appended to `d`; the point as its spelling reads.
fn push_path_point(d: &mut String, prefix: char, point: P) -> P {
    d.push(prefix);
    push_finite(d, point.x);
    d.push(',');
    push_finite(d, point.y);
    // The emitted spelling of either signed zero is "0".
    P {
        x: point.x + 0.0,
        y: point.y + 0.0,
    }
}

/// Serialize and bound each command from the same coordinates.
#[derive(Default)]
struct EdgeCommands {
    data: String,
    bounds: PathBounds,
}

impl EdgeCommands {
    fn move_to(&mut self, p: P) {
        let p = push_path_point(&mut self.data, 'M', p);
        self.bounds.move_to(p.x, p.y);
    }

    fn line_to(&mut self, p: P) {
        let p = push_path_point(&mut self.data, 'L', p);
        self.bounds.line_to(p.x, p.y);
    }

    fn quadratic_to(&mut self, c: P, p: P) {
        let c = push_path_point(&mut self.data, 'Q', c);
        let p = push_path_point(&mut self.data, ' ', p);
        self.bounds.quadratic_to(c.x, c.y, p.x, p.y);
    }
}

/// `generateRoundedPath(points, 5)` and its `getTotalLength()`.
fn rounded_path(points: &[P], radius: f64, need_length: bool) -> Result<(String, Option<f64>, Rect)> {
    fn line_to(path: &mut EdgeCommands, measure: &mut Option<Measure>, point: P) {
        path.line_to(point);
        if let Some(measure) = measure {
            measure.line_to(point.x, point.y);
        }
    }

    let epsilon = 1e-5;
    ensure!(points.len() >= 2, "edges need two points");
    let mut path = EdgeCommands::default();
    let mut measure = need_length.then(Measure::default);
    for (i, cur) in points.iter().enumerate() {
        if i == 0 {
            path.move_to(*cur);
            if let Some(measure) = &mut measure {
                measure.move_to(cur.x, cur.y);
            }
            continue;
        }
        if i == points.len() - 1 {
            line_to(&mut path, &mut measure, *cur);
            continue;
        }
        let (prev, next) = (points[i - 1], points[i + 1]);
        let (dx1, dy1) = (cur.x - prev.x, cur.y - prev.y);
        let (dx2, dy2) = (next.x - cur.x, next.y - cur.y);
        let len1 = crate::diagrams::graph::placed::hypot(dx1, dy1);
        let len2 = crate::diagrams::graph::placed::hypot(dx2, dy2);
        if len1 < epsilon || len2 < epsilon {
            line_to(&mut path, &mut measure, *cur);
            continue;
        }
        let (nx1, ny1, nx2, ny2) = (dx1 / len1, dy1 / len1, dx2 / len2, dy2 / len2);
        let dot = (nx1 * nx2 + ny1 * ny2).clamp(-1.0, 1.0);
        let angle = zonks_num::math::acos(dot);
        if angle < epsilon || (std::f64::consts::PI - angle).abs() < epsilon {
            line_to(&mut path, &mut measure, *cur);
            continue;
        }
        let cut = (radius / zonks_num::math::sin(angle / 2.0)).min(len1 / 2.0).min(len2 / 2.0);
        let (sx, sy) = (cur.x - nx1 * cut, cur.y - ny1 * cut);
        let (ex, ey) = (cur.x + nx2 * cut, cur.y + ny2 * cut);
        line_to(&mut path, &mut measure, P { x: sx, y: sy });
        path.quadratic_to(*cur, P { x: ex, y: ey });
        if let Some(measure) = &mut measure {
            measure.quadratic_to(cur.x, cur.y, ex, ey);
        }
    }
    Ok((path.data, measure.as_ref().map(Measure::length), path.bounds.bounds()))
}

/// `JSON.stringify(points)` for `data-points`.
fn points_json(points: &[P]) -> String {
    let mut json = String::from("[");
    for (i, q) in points.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        json.push_str(r#"{"x":"#);
        push_finite(&mut json, q.x);
        json.push_str(r#","y":"#);
        push_finite(&mut json, q.y);
        json.push('}');
    }
    json.push(']');
    json
}

/// The marker id `addEdgeMarker` references.
/// `addEdgeMarker`'s marker id and whether the marker is filled
/// (`arrowTypesMap`).
pub(crate) fn marker_id(id: &str, diagram_type: &str, arrow: &str, start: bool, margin: bool) -> Result<Option<(String, bool)>> {
    if arrow.is_empty() || arrow == "none" {
        return Ok(None);
    }
    // `arrowTypesMap`; an unknown type logs a warning and adds no marker.
    let (kind, fill) = match arrow {
        "arrow_cross" => ("cross", false),
        "arrow_point" => ("point", true),
        "arrow_barb_neo" => ("barb", true),
        "arrow_circle" => ("circle", false),
        "arrow_hierarchy" => ("hierarchy", false),
        "aggregation" => ("aggregation", false),
        "extension" => ("extension", false),
        "composition" => ("composition", true),
        "dependency" => ("dependency", true),
        "lollipop" => ("lollipop", false),
        "only_one" => ("onlyOne", false),
        "zero_or_one" => ("zeroOrOne", false),
        "one_or_more" => ("oneOrMore", false),
        "zero_or_more" => ("zeroOrMore", false),
        "requirement_arrow" => ("requirement_arrow", false),
        "requirement_contains" => ("requirement_contains", false),
        _ => return Ok(None),
    };
    // `arrowTypesWithMarginSupport`.
    let supported = matches!(
        kind,
        "cross" | "point" | "circle" | "lollipop" | "aggregation" | "extension" | "composition" | "dependency" | "barb"
    );
    let suffix = if start { "Start" } else { "End" };
    let margin = if margin && supported { "-margin" } else { "" };
    Ok(Some((format!("{id}_{diagram_type}-{kind}{suffix}{margin}"), fill)))
}

/// An edge's markers drawn in place: each attribute (`marker-start`,
/// `marker-end`) with the marker id.
pub(crate) type Marks = Vec<(&'static str, String)>;

/// An edge's path, outside the tree and not painted yet.
pub(super) struct EdgeShape {
    pub(super) path: NodeId,
    pub(super) bbox: Rect,
    pub(super) marks: Marks,
    /// The dash array between the marker offsets of an edge without styles
    /// of its own (with them, it is among them in the path's `style`).
    pub(super) dash: Option<String>,
}

/// A marker `addEdgeMarker` cloned in an edge's stroke colour.
#[derive(Clone, Debug)]
pub(crate) struct ColoredMarker {
    pub(super) original: String,
    pub(super) id: String,
    pub(super) color: String,
    pub(super) fill: bool,
}

pub(super) fn edge_site(edge: &crate::diagrams::graph::data::LayoutEdge) -> Site {
    Site::Edge {
        id: edge.id.clone(),
        from: edge.start.clone(),
        to: edge.end.clone(),
    }
}

/// One visible edge's path (`insertEdge` with `skipIntersect`, ELK's
/// `rounded` curve), outside the tree, and its box.
pub(super) fn edge_path(
    p: &Painting,
    dom: &mut Dom,
    edge: &crate::diagrams::graph::data::LayoutEdge,
    placed: &PlacedEdge,
    clones: &mut Vec<ColoredMarker>,
) -> Result<EdgeShape> {
    let id = p.id;
    let animation_class = animation_class(edge)?;
    // `data-look` is the string. `handleUndefinedAttr(edge.look)`: no
    // attribute when undefined (block edges), which draw the plain path
    // (no dash offsets, no marker margin).
    let look = match &edge.look {
        None => None,
        Some(v) => Some(v.as_str().context("edges without a string look are not painted yet")?),
    };
    // `insertEdge`'s path style: compiled class styles (every entry,
    // keyed by index) and `edge.style`.
    let from_classes = edge.css_compiled_styles.join(";");
    let styles: String = edge.style.iter().map(|s| format!("{s};")).collect();
    let tail: String = edge.style.iter().map(|s| format!(";{s}")).collect();
    let path_style = if from_classes.is_empty() {
        format!("{styles};{tail}")
    } else {
        format!("{from_classes};{styles};;{tail}")
    };
    // `strokeColor`: the first `stroke:` value of the path style
    // (`/stroke:([^;]+)/`: the first occurrence with a value).
    let stroke_color = path_style
        .match_indices("stroke:")
        .find_map(|(i, _)| {
            let value = &path_style[i + "stroke:".len()..];
            let value = &value[..value.find(';').unwrap_or(value.len())];
            (!value.is_empty()).then(|| value.to_owned())
        })
        .filter(|c| !c.trim().is_empty());
    // `animatedEdge`: no dash offsets and no marker margin.
    let animated =
        edge.animate == Some(Value::Bool(true)) || crate::config::js::truthy_opt(edge.animation.as_ref()) || from_classes.contains("animation");
    // Only unanimated edges with a look draw a dash array with marker offsets.
    let margin = look.is_some() && !animated;
    let (d, length, bbox) = edge_path_d(edge, placed, margin)?;
    // `insertEdge`'s switches: unknown values fall back to the defaults.
    let pattern = one_of(edge.pattern.as_deref(), &["dotted", "dashed"], "solid");
    let thickness = one_of(edge.thickness.as_deref(), &["thick", "invisible"], "normal");
    let mut classes = format!("edge-thickness-{thickness} edge-pattern-{pattern}");
    if !edge.classes.is_empty() {
        classes.push(' ');
        classes.push_str(&edge.classes);
    }
    if !animation_class.is_empty() {
        classes.push(' ');
        classes.push_str(&animation_class);
    }
    // `" " + strokeClasses + ...`, trimmed by DOMPurify.
    let classes = classes.trim_matches(crate::parse::js_space);
    let markers = edge_markers(p, edge, stroke_color.as_deref(), margin, clones)?;
    let data_points = STANDARD.encode(points_json(placed.data_points.as_deref().unwrap_or(&placed.points)));
    let path = dom.detached("path");
    dom.attr(path, "d", d);
    let mut dash = length.map(|length| dash_array(edge, pattern, length));
    let styled = path_style.bytes().any(|b| b != b';');
    dom.attrs(
        path,
        &[
            ("id", &format!("{id}-{}", edge.id)),
            ("class", classes),
            ("data-edge", "true"),
            ("data-et", "edge"),
            ("data-id", &edge.id),
            ("data-points", &data_points),
        ],
    );
    if let Some(look) = look {
        dom.attr(path, "data-look", look);
    }
    if styled {
        let style = match dash.take() {
            Some(dash) => format!("stroke-dasharray: {dash}; stroke-dashoffset: 0;{path_style}"),
            None => path_style,
        };
        dom.attr(path, "style", style);
    }
    // The painter draws the markers in place ([`super::arrowheads`]).
    Ok(EdgeShape {
        path,
        bbox,
        marks: markers,
        dash,
    })
}

/// `insertEdge`'s animation class: `animate` (truthy) is fast, `animation`
/// names the speed.
fn animation_class(edge: &crate::diagrams::graph::data::LayoutEdge) -> Result<String> {
    let mut animation_class = String::new();
    if crate::config::js::truthy_opt(edge.animate.as_ref()) {
        animation_class = "edge-animation-fast".into();
    }
    if crate::config::js::truthy_opt(edge.animation.as_ref()) {
        animation_class = match edge.animation.as_ref() {
            Some(Value::String(speed)) => format!("edge-animation-{speed}"),
            Some(Value::Bool(b)) => format!("edge-animation-{b}"),
            Some(Value::Number(v)) => format!("edge-animation-{}", n(v.as_f64().context("animation number")?)),
            // Arrays and objects name no speed: the class stays as it was.
            _ => animation_class,
        };
    }
    Ok(animation_class)
}

/// The edge's path data and (when requested) its length, by curve.
fn edge_path_d(edge: &crate::diagrams::graph::data::LayoutEdge, placed: &PlacedEdge, need_length: bool) -> Result<(String, Option<f64>, Rect)> {
    let mut points: Vec<P> = placed.points.iter().copied().filter(|q| !q.y.is_nan()).collect();
    if matches!(placed.curve, "linear" | "rounded") {
        apply_marker_offsets(&mut points, &edge.arrow_type_start, &edge.arrow_type_end);
    }
    Ok(if placed.curve == "linear" {
        let mut path = EdgeCommands::default();
        let mut length = need_length.then_some(0.0);
        for (i, q) in points.iter().enumerate() {
            if i == 0 {
                path.move_to(*q);
            } else {
                path.line_to(*q);
                if let Some(length) = &mut length {
                    *length += zonks_num::math::hypot(q.x - points[i - 1].x, q.y - points[i - 1].y);
                }
            }
        }
        (path.data, length, path.bounds.bounds())
    } else if placed.curve == "rounded" {
        rounded_path(&points, placed.radius, need_length)?
    } else {
        // Block and grid edges ran `fixCorners` on their line data.
        let points = offset_points(&points, &edge.arrow_type_start, &edge.arrow_type_end)?;
        // An unknown curve draws as `basis`.
        let d = crate::svg::curves::named(placed.curve, &points)
            .or_else(|| crate::svg::curves::named("basis", &points))
            .context("basis curve")?;
        let length = need_length.then(|| crate::svg::path_length::basis_length(&d)).transpose()?;
        let bbox = crate::svg::path::bounding_box(&d);
        (d, length, bbox)
    })
}

/// The default look's edge `stroke-dasharray` (`generateDashArray` for dotted and
/// dashed edges) between the marker offsets.
fn dash_array(edge: &crate::diagrams::graph::data::LayoutEdge, pattern: &str, length: f64) -> String {
    let (o_start, o_end) = (marker_offset2(&edge.arrow_type_start), marker_offset2(&edge.arrow_type_end));
    if pattern == "solid" {
        format!("0 {} {} {}", n(o_start), n(length - o_start - o_end), n(o_end))
    } else {
        // `generateDashArray(len, oValueS, oValueE)`.
        let pairs = ((length - o_start - o_end) / 4.0).floor();
        let pairs = if pairs.is_finite() { pairs.max(0.0) as usize } else { 0 };
        let mut dash = String::with_capacity(pairs.saturating_mul(4).saturating_add(16));
        write!(dash, "0 {} ", n(o_start)).expect("writing to a String");
        if pairs > 0 {
            dash.push_str("2 2");
            for _ in 1..pairs {
                dash.push_str(" 2 2");
            }
        }
        write!(dash, " {}", n(o_end)).expect("writing to a String");
        dash
    }
}

/// The edge's `marker-start`/`marker-end` attributes; markers in the
/// stroke colour are recorded as clones of the originals.
fn edge_markers(
    p: &Painting,
    edge: &crate::diagrams::graph::data::LayoutEdge,
    stroke_color: Option<&str>,
    margin: bool,
    clones: &mut Vec<ColoredMarker>,
) -> Result<Vec<(&'static str, String)>> {
    let id = p.id;
    let diagram_type = p.settings.diagram_type.as_str();
    let mut markers = vec![];
    for (position, arrow, start) in [
        ("marker-start", &edge.arrow_type_start, true),
        ("marker-end", &edge.arrow_type_end, false),
    ] {
        let Some((original, fill)) = marker_id(id, diagram_type, arrow, start, margin)? else {
            continue;
        };
        let marker = match stroke_color {
            Some(color) => {
                let color_id: String = color.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
                let colored = format!("{original}_{color_id}");
                if !clones.iter().any(|c: &ColoredMarker| c.id == colored) {
                    clones.push(ColoredMarker {
                        original,
                        id: colored.clone(),
                        color: color.to_owned(),
                        fill,
                    });
                }
                colored
            }
            None => original,
        };
        markers.push((position, marker));
    }
    Ok(markers)
}

/// The points `line().x(x).y(y)` hands the curve with
/// `getLineFunctionsWithOffset(edge)`'s accessors.
fn offset_points(data: &[P], start: &str, end: &str) -> Result<Vec<(f64, f64)>> {
    let n = data.len();
    ensure!(n >= 2, "edges with fewer than two points are not painted");
    let (first, last) = (data[0], data[n - 1]);
    // `calculateDeltaAndAngle`.
    // Coincident points give `atan(NaN)`: upstream paints `NaN`
    // coordinates, which is not ported.
    let delta = |a: P, b: P| -> Result<(f64, f64, f64)> {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let angle = zonks_num::math::atan(dy / dx);
        ensure!(angle.is_finite(), "degenerate marker segments are not painted");
        Ok((angle, dx, dy))
    };
    let (start_h, end_h) = (marker_offset(start), marker_offset(end));
    // `x < undefined` is false.
    let lt = |v: f64, h: Option<f64>| h.is_some_and(|h| v < h);
    let mut out = vec![];
    for (i, &d) in data.iter().enumerate() {
        let mut ox = 0.0;
        let mut oy = 0.0;
        if i == 0
            && let Some(h) = start_h
        {
            let (angle, dx, dy) = delta(data[0], data.get(1).copied().unwrap_or(P { x: f64::NAN, y: f64::NAN }))?;
            ox = h * zonks_num::math::cos(angle) * if dx >= 0.0 { 1.0 } else { -1.0 };
            oy = h * zonks_num::math::sin(angle).abs() * if dy >= 0.0 { 1.0 } else { -1.0 };
        } else if i == n - 1
            && let Some(h) = end_h
        {
            let (angle, dx, dy) = delta(data[n - 1], data[n - 2])?;
            ox = h * zonks_num::math::cos(angle) * if dx >= 0.0 { 1.0 } else { -1.0 };
            oy = h * zonks_num::math::sin(angle).abs() * if dy >= 0.0 { 1.0 } else { -1.0 };
        }
        // x
        // `a < b ? "left" : "right"` (NaN goes right).
        let right = first.x.partial_cmp(&last.x) != Some(std::cmp::Ordering::Less);
        let (to_end, in_y_end) = ((d.x - last.x).abs(), (d.y - last.y).abs());
        let (to_start, in_y_start) = ((d.x - first.x).abs(), (d.y - first.y).abs());
        if lt(to_end, end_h) && to_end > 0.0 && lt(in_y_end, end_h) {
            let adjustment = (end_h.unwrap() + 1.0 - to_end) * if right { -1.0 } else { 1.0 };
            ox -= adjustment;
        }
        if lt(to_start, start_h) && to_start > 0.0 && lt(in_y_start, start_h) {
            let adjustment = (start_h.unwrap() + 1.0 - to_start) * if right { -1.0 } else { 1.0 };
            ox += adjustment;
        }
        // y
        let up = first.y.partial_cmp(&last.y) != Some(std::cmp::Ordering::Less);
        let (to_end, in_x_end) = ((d.y - last.y).abs(), (d.x - last.x).abs());
        let (to_start, in_x_start) = ((d.y - first.y).abs(), (d.x - first.x).abs());
        if lt(to_end, end_h) && to_end > 0.0 && lt(in_x_end, end_h) {
            let adjustment = (end_h.unwrap() + 1.0 - to_end) * if up { -1.0 } else { 1.0 };
            oy -= adjustment;
        }
        if lt(to_start, start_h) && to_start > 0.0 && lt(in_x_start, start_h) {
            let adjustment = (start_h.unwrap() + 1.0 - to_start) * if up { -1.0 } else { 1.0 };
            oy += adjustment;
        }
        out.push((d.x + ox, d.y + oy));
    }
    Ok(out)
}

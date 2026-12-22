//! Icon path checks and bounds (over `svg::path`).
use crate::svg::Bounds;
use anyhow::{Context, Result, ensure};

/// Rejects coordinates outside the icon bounds, and elliptical arcs unless
/// `arcs`.
fn check_segment(s: &svgtypes::PathSegment, arcs: bool) -> Result<()> {
    use svgtypes::PathSegment::*;
    let values = match *s {
        MoveTo { x, y, .. } | LineTo { x, y, .. } | SmoothQuadratic { x, y, .. } => vec![x, y],
        HorizontalLineTo { x, .. } => vec![x],
        VerticalLineTo { y, .. } => vec![y],
        CurveTo { x1, y1, x2, y2, x, y, .. } => vec![x1, y1, x2, y2, x, y],
        SmoothCurveTo { x2, y2, x, y, .. } => vec![x2, y2, x, y],
        Quadratic { x1, y1, x, y, .. } => vec![x1, y1, x, y],
        ClosePath { .. } => vec![],
        EllipticalArc {
            rx,
            ry,
            x_axis_rotation,
            x,
            y,
            ..
        } if arcs => vec![rx, ry, x_axis_rotation, x, y],
        _ => anyhow::bail!("elliptical icon arcs not implemented"),
    };
    ensure!(
        values.iter().all(|v| v.is_finite() && v.abs() <= 1_000_000.0),
        "icon coordinate outside bounds"
    );
    Ok(())
}

/// The exact bounds of path data `d` (`svg::path::bounding_box`), after
/// checking its segments (elliptical arcs only with `arcs`).
pub(crate) fn check_path(d: &str, arcs: bool) -> Result<Bounds> {
    ensure!(!d.contains(['e', 'E']) && d.len() <= 131072, "bounded non-exponent SVG path required");
    let mut count = 0;
    for segment in svgtypes::PathParser::from(d) {
        count += 1;
        ensure!(count <= 8192, "icon path segment budget exceeded");
        check_segment(&segment?, arcs)?;
    }
    ensure!(count > 0, "nonempty icon path required");
    let b = crate::svg::path::bounding_box(d);
    ensure!([b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite()), "finite icon path bounds required");
    Ok(b)
}
/// An icon path's `fill` (or `stroke`): `currentColor`, `none` or a `#`
/// hex colour.
pub(crate) fn check_fill(s: &str) -> Result<()> {
    ensure!(
        s == "currentColor" || s == "none" || s.starts_with('#') && [4, 7, 9].contains(&s.len()) && s[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        "unsupported icon paint {s:?}"
    );
    Ok(())
}

/// A plain SVG number within the icon coordinate bounds.
fn number(s: &str) -> Result<f64> {
    bounded(
        s.parse::<svgtypes::Number>()
            .map_err(|_| anyhow::anyhow!("icon number {s:?} required"))?
            .0,
    )
}

fn bounded(v: f64) -> Result<f64> {
    ensure!(v.is_finite() && v.abs() <= 1_000_000.0, "icon coordinate outside bounds");
    Ok(v)
}

/// A plain SVG number within the icon coordinate bounds.
pub(crate) fn check_number(s: &str) -> Result<f64> {
    number(s)
}

/// A `points` list: at least one pair, in pairs.
pub(crate) fn check_points(s: &str) -> Result<()> {
    let points = numbers(s)?;
    ensure!(points.len() >= 2 && points.len() % 2 == 0, "icon points required in pairs");
    Ok(())
}

/// A list of plain SVG numbers (`points`, `stroke-dasharray`).
fn numbers(s: &str) -> Result<Vec<f64>> {
    let mut list = Vec::new();
    for v in svgtypes::NumberListParser::from(s) {
        list.push(bounded(v?)?);
        ensure!(list.len() <= 16384, "icon point budget exceeded");
    }
    Ok(list)
}

/// A presentation attribute an icon element may carry, its value checked.
pub(crate) fn check_presentation(name: &str, value: &str) -> Result<()> {
    match name {
        "fill" | "stroke" => check_fill(value),
        "stroke-width" | "stroke-miterlimit" | "stroke-dashoffset" | "opacity" | "fill-opacity" | "stroke-opacity" => number(value).map(drop),
        "stroke-dasharray" if value == "none" => Ok(()),
        "stroke-dasharray" => numbers(value).map(drop),
        "stroke-linecap" if ["butt", "round", "square"].contains(&value) => Ok(()),
        "stroke-linejoin" if ["miter", "round", "bevel"].contains(&value) => Ok(()),
        "fill-rule" | "clip-rule" if ["nonzero", "evenodd"].contains(&value) => Ok(()),
        _ => anyhow::bail!("the icon attribute {name}={value:?} is not implemented"),
    }
}

/// The geometry attributes of the icon elements implemented here.
pub(crate) fn geometry(tag: &str) -> Option<&'static [&'static str]> {
    Some(match tag {
        "g" => &[],
        "path" => &["d"],
        "circle" => &["cx", "cy", "r"],
        "ellipse" => &["cx", "cy", "rx", "ry"],
        "rect" => &["x", "y", "width", "height", "rx", "ry"],
        "line" => &["x1", "y1", "x2", "y2"],
        "polyline" | "polygon" => &["points"],
        _ => return None,
    })
}

/// Checks `parent`'s icon elements (groups to a depth of 16) and unites
/// their geometry boxes into `bounds`.
fn shape_bounds(parent: roxmltree::Node, depth: usize, bounds: &mut Option<Bounds>) -> Result<()> {
    for child in parent.children() {
        if child.is_text() && child.text().is_none_or(|s| s.trim().is_empty()) {
            continue;
        }
        let tag = child.tag_name().name();
        let geometry = (child.is_element() && child.tag_name().namespace() == Some("http://www.w3.org/2000/svg"))
            .then(|| geometry(tag))
            .flatten()
            .context("icon markup other than path, circle, ellipse, rect, line, polyline, polygon and g elements is not implemented")?;
        for a in child.attributes() {
            ensure!(a.namespace().is_none(), "the icon attribute {} is not implemented", a.name());
            if !geometry.contains(&a.name()) {
                check_presentation(a.name(), a.value())?;
            }
        }
        if tag == "g" {
            ensure!(depth < 16, "icon group depth exceeded");
            shape_bounds(child, depth + 1, bounds)?;
            continue;
        }
        ensure!(child.children().next().is_none(), "icon {tag} elements without content required");
        // Absent geometry is SVG's initial value 0.
        let at = |name: &str| child.attribute(name).map_or(Ok(0.0), number);
        let size = |name: &str| -> Result<f64> {
            let v = at(name)?;
            ensure!(v >= 0.0, "negative icon {tag} {name}");
            Ok(v)
        };
        let (x0, y0, x1, y1) = match tag {
            "path" => {
                let b = check_path(child.attribute("d").context("icon path data required")?, true)?;
                (b.x, b.y, b.x + b.w, b.y + b.h)
            }
            "circle" => {
                let (cx, cy, r) = (at("cx")?, at("cy")?, size("r")?);
                (cx - r, cy - r, cx + r, cy + r)
            }
            "ellipse" => {
                let (cx, cy, rx, ry) = (at("cx")?, at("cy")?, size("rx")?, size("ry")?);
                (cx - rx, cy - ry, cx + rx, cy + ry)
            }
            "rect" => {
                let (x, y) = (at("x")?, at("y")?);
                size("rx")?;
                size("ry")?;
                (x, y, x + size("width")?, y + size("height")?)
            }
            "line" => {
                let (ax, ay, bx, by) = (at("x1")?, at("y1")?, at("x2")?, at("y2")?);
                (ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
            }
            _ => {
                let points = numbers(child.attribute("points").unwrap_or(""))?;
                ensure!(points.len() >= 2 && points.len() % 2 == 0, "icon {tag} points required in pairs");
                let (xs, ys) = (points.iter().step_by(2), points.iter().skip(1).step_by(2));
                (
                    xs.clone().copied().fold(f64::INFINITY, f64::min),
                    ys.clone().copied().fold(f64::INFINITY, f64::min),
                    xs.copied().fold(f64::NEG_INFINITY, f64::max),
                    ys.copied().fold(f64::NEG_INFINITY, f64::max),
                )
            }
        };
        let b = Bounds {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        };
        *bounds = Some(bounds.map_or(b, |old| crate::svg::path::union(old, b)));
    }
    Ok(())
}

/// Validate an icon body (inserted as written, so the allow-list below is
/// the sanitizing: SVG shape and group elements with geometry and plain
/// presentation attributes; no scripts, handlers, ids, styles, transforms
/// or references) with a maintained XML parser, and measure its content box
/// in a `size` square (`getBBox()`: geometry only, strokes excluded) that
/// shows its `viewBox` (`left`, `top`, `width`, `height`).
pub(crate) fn viewport(body: &str, (left, top, width, height): (i32, i32, u32, u32), size: f64) -> Result<Bounds> {
    let wrapped = format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{body}</svg>");
    let doc = roxmltree::Document::parse(&wrapped)?;
    let mut bounds = None;
    shape_bounds(doc.root_element(), 0, &mut bounds)?;
    let b = bounds.context("icon shape required")?;
    // The viewBox maps the icon's box into a `size` square, centred.
    let w = f64::from(width);
    let h = f64::from(height);
    let scale = (size / w).min(size / h);
    let tx = (size - w * scale) / 2.0;
    let ty = (size - h * scale) / 2.0;
    Ok(Bounds {
        x: (b.x - f64::from(left)) * scale + tx,
        y: (b.y - f64::from(top)) * scale + ty,
        w: b.w * scale,
        h: b.h * scale,
    })
}

#[cfg(test)]
mod tests;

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
/// An icon path's `fill`: `currentColor`, `none` or a `#` hex colour.
pub(crate) fn check_fill(s: &str) -> Result<()> {
    ensure!(
        s == "currentColor" || s == "none" || s.starts_with('#') && [4, 7, 9].contains(&s.len()) && s[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        "unsupported icon fill"
    );
    Ok(())
}

/// Validate and preserve path-only SVG markup with a maintained XML parser.
/// The input body is icon data; no output/reference SVG is consulted.
pub(crate) fn viewport(body: &str, width: u32, height: u32, size: f64) -> Result<Bounds> {
    let wrapped = format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{body}</svg>");
    let doc = roxmltree::Document::parse(&wrapped)?;
    let mut bounds = None;
    for child in doc.root_element().children() {
        if child.is_text() && child.text().is_none_or(|s| s.trim().is_empty()) {
            continue;
        }
        ensure!(
            child.has_tag_name(("http://www.w3.org/2000/svg", "path")) && child.children().next().is_none(),
            "path-only icon markup implemented"
        );
        ensure!(
            child.attributes().all(|a| a.namespace().is_none() && ["d", "fill"].contains(&a.name())),
            "unsupported icon path attribute"
        );
        if let Some(fill) = child.attribute("fill") {
            check_fill(fill)?;
        }
        let b = check_path(child.attribute("d").context("icon path data required")?, false)?;
        bounds = Some(bounds.map_or(b, |old| crate::svg::path::union(old, b)));
    }
    let b = bounds.context("icon path required")?;
    // The viewBox maps the icon's box into a `size` square, centred.
    let w = f64::from(width);
    let h = f64::from(height);
    let scale = (size / w).min(size / h);
    let tx = (size - w * scale) / 2.0;
    let ty = (size - h * scale) / 2.0;
    Ok(Bounds {
        x: b.x * scale + tx,
        y: b.y * scale + ty,
        w: b.w * scale,
        h: b.h * scale,
    })
}

#[cfg(test)]
mod tests;

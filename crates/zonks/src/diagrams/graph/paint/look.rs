//! A look's rules on a node's drawn shape: the shape elements' geometry
//! filleted or stepped, bodies drawn as two rules, the shape slanted.
use crate::looks::geometry::{Subpath, ellipse, fillet, flatten, pixel};
use crate::looks::{Look, Rule};
use crate::output::dom::{Dom, NodeId};
use crate::svg::common::number as n;
use zonks_flow::meter::WorkLimit;

/// Applies `look`'s rules to the shape the node group `g` holds from its
/// child `from` on; `fill` is the bodies' face colour (the inline rule's
/// channel). `slant`: whether the node was measured slanted (C4 elements,
/// sized by their shape, are not). Fails once the render's work budget is spent.
pub(super) fn apply(dom: &mut Dom, g: NodeId, from: usize, look: &Look, fill: &str, slant: bool) -> Result<(), WorkLimit> {
    if look.rules.is_empty() {
        return Ok(());
    }
    for rule in look.rules {
        let shape = dom.children(g).get(from..).unwrap_or_default().to_vec();
        let mut elements = vec![];
        for &node in &shape {
            collect(dom, node, false, &mut elements);
        }
        match *rule {
            Rule::Fillet { cut } => reshape(dom, &elements, |subs| Ok(fillet(subs, cut)), false)?,
            Rule::Pixel { grid } => reshape(dom, &elements, |subs| pixel(subs, grid), true)?,
            Rule::Inline { outer, channel } => inline(dom, &elements, outer, channel, fill),
            Rule::Skew { .. } if !slant => {}
            Rule::Skew { x, rotate } => {
                // Slanted about the node's centre, the label upright.
                if let Some(group) = dom.wrap(&shape, "g") {
                    dom.attrs(
                        group,
                        &[("class", "look-skew"), ("transform", &format!("skewX({}) rotate({})", n(x), n(rotate)))],
                    );
                }
            }
        }
    }
    Ok(())
}

/// The drawn geometry elements below `node` (`node` included), with whether
/// each is a body (`label-container`, its own class or its group's). Icon
/// artwork, images and text stay as they are.
fn collect(dom: &Dom, node: NodeId, body: bool, out: &mut Vec<(NodeId, bool)>) {
    let Some(tag) = dom.tag(node) else { return };
    let body = body || dom.get_attr(node, "class").is_some_and(|c| c.contains("label-container"));
    match tag {
        "path" | "polygon" | "polyline" | "rect" | "circle" | "ellipse" | "line" => out.push((node, body)),
        "g" | "a" => {
            for &child in dom.children(node).to_vec().iter() {
                collect(dom, child, body, out);
            }
        }
        _ => {}
    }
}

/// The element's geometry as subpaths, in its own coordinates (`None`:
/// nothing to reshape).
fn subpaths(dom: &Dom, node: NodeId) -> Option<Vec<Subpath>> {
    let num = |name: &str| {
        dom.get_attr(node, name)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let points = |closed: bool| -> Option<Vec<Subpath>> {
        let values: Vec<f64> = dom
            .get_attr(node, "points")?
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect::<Option<_>>()?;
        let points: Vec<(f64, f64)> = values.as_chunks::<2>().0.iter().map(|&[x, y]| (x, y)).collect();
        (points.len() >= 2).then(|| vec![Subpath { points, closed }])
    };
    match dom.tag(node)? {
        "path" => flatten(dom.get_attr(node, "d")?),
        "polygon" => points(true),
        "polyline" => points(false),
        "line" => Some(vec![Subpath {
            points: vec![(num("x1")?, num("y1")?), (num("x2")?, num("y2")?)],
            closed: false,
        }]),
        "rect" => {
            let (x, y, w, h) = (num("x").unwrap_or(0.0), num("y").unwrap_or(0.0), num("width")?, num("height")?);
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let r = num("rx").or_else(|| num("ry")).unwrap_or(0.0).min(w / 2.0).min(h / 2.0);
            if r > 0.0 {
                let d = format!(
                    "M{} {}H{}A{r} {r} 0 0 1 {} {}V{}A{r} {r} 0 0 1 {} {}H{}A{r} {r} 0 0 1 {} {}V{}A{r} {r} 0 0 1 {} {}Z",
                    n(x + r),
                    n(y),
                    n(x + w - r),
                    n(x + w),
                    n(y + r),
                    n(y + h - r),
                    n(x + w - r),
                    n(y + h),
                    n(x + r),
                    n(x),
                    n(y + h - r),
                    n(y + r),
                    n(x + r),
                    n(y),
                    r = n(r)
                );
                flatten(&d)
            } else {
                Some(vec![Subpath {
                    points: vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
                    closed: true,
                }])
            }
        }
        "circle" => {
            let r = num("r")?;
            (r > 0.0).then(|| vec![ellipse(num("cx").unwrap_or(0.0), num("cy").unwrap_or(0.0), r, r)])
        }
        "ellipse" => {
            let (rx, ry) = (num("rx")?, num("ry")?);
            (rx > 0.0 && ry > 0.0).then(|| vec![ellipse(num("cx").unwrap_or(0.0), num("cy").unwrap_or(0.0), rx, ry)])
        }
        _ => None,
    }
}

/// Each element redrawn as a `<path>` of `rule`'s data; `round` shapes
/// (circles, ellipses) are reshaped only when `rounds_too`.
fn reshape(
    dom: &mut Dom,
    elements: &[(NodeId, bool)],
    rule: impl Fn(&[Subpath]) -> Result<String, WorkLimit>,
    rounds_too: bool,
) -> Result<(), WorkLimit> {
    for &(node, _) in elements {
        if !rounds_too && matches!(dom.tag(node), Some("circle" | "ellipse")) {
            continue;
        }
        let Some(subs) = subpaths(dom, node) else { continue };
        let d = rule(&subs)?;
        if d.is_empty() {
            continue;
        }
        for name in ["x", "y", "width", "height", "rx", "ry", "cx", "cy", "r", "points", "x1", "y1", "x2", "y2"] {
            dom.remove_attr(node, name);
        }
        // The stylesheet's twin rules give it its tag's paint.
        if let Some(tag) = dom.tag(node).filter(|t| *t != "path").map(str::to_owned) {
            dom.attr(node, "data-shape", tag);
        }
        dom.set_tag(node, "path");
        dom.attr(node, "d", d);
    }
    Ok(())
}

/// Bodies drawn with an `outer` stroke and a copy above it in the face
/// colour, `channel` wide: two parallel rules.
fn inline(dom: &mut Dom, elements: &[(NodeId, bool)], outer: f64, channel: f64, fill: &str) {
    for &(node, body) in elements {
        if !body {
            continue;
        }
        let style = dom.get_attr(node, "style").unwrap_or_default().trim().trim_end_matches(';').to_owned();
        let joined = |extra: &str| {
            if style.is_empty() {
                extra.to_owned()
            } else {
                format!("{style};{extra}")
            }
        };
        dom.attr(node, "style", joined(&format!("stroke-width:{}px !important", n(outer))));
        let copy = dom.duplicate_after(node);
        dom.remove_attr(copy, "id");
        dom.attr(copy, "class", "look-inline");
        dom.attr(
            copy,
            "style",
            joined(&format!(
                "fill:none !important;stroke:{fill} !important;stroke-width:{}px !important;filter:none !important",
                n(channel)
            )),
        );
    }
}

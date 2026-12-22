//! `xychartRenderer.ts`: the drawable elements as SVG.

use super::config::{ChartConfig, Theme};
use super::{Drawable, RectElem, Shapes};
use crate::output::dom::{Dom, NodeId, num};
use crate::svg::Bounds;
use anyhow::Result;
use zonks_num::math;

/// The box all text of a chart is drawn in, with the chart's own.
struct Extent(Bounds);

impl Extent {
    /// Adds a text box of `width` × `height` whose top is at `top`, placed
    /// by its `text-anchor`, turned by `rotation` degrees and moved to `at`.
    fn add(&mut self, (width, height): (f64, f64), top: f64, anchor: &str, rotation: f64, at: (f64, f64)) {
        let left = match anchor {
            "middle" => -width / 2.0,
            "end" => -width,
            _ => 0.0,
        };
        let angle = rotation.to_radians();
        let (sin, cos) = (math::sin(angle), math::cos(angle));
        for (x, y) in [(left, top), (left + width, top), (left, top + height), (left + width, top + height)] {
            let (x, y) = (at.0 + x * cos - y * sin, at.1 + x * sin + y * cos);
            if x.is_finite() && y.is_finite() {
                self.0.union(Bounds { x, y, w: 0.0, h: 0.0 });
            }
        }
    }
}

/// The bar data labels (`showDataLabel`).
#[expect(clippy::too_many_arguments)]
fn data_labels(
    dom: &mut Dom,
    group: NodeId,
    rects: &[RectElem],
    label_data: &[f64],
    chart: &ChartConfig,
    theme: &Theme,
    horizontal: bool,
    m: &super::Measure,
    extent: &mut Extent,
) -> Result<()> {
    let outside = chart.show_data_label_outside_bar;
    let mut items = vec![];
    for (i, r) in rects.iter().enumerate() {
        // The plot's own value at `i` (Mermaid 13, D382).
        if let Some(&value) = label_data.get(i)
            && r.width > 0.0
            && r.height > 0.0
        {
            items.push((r, num(value)));
        }
    }
    let len = |l: &String| l.encode_utf16().count() as f64;
    let sizes: Vec<f64> = items
        .iter()
        .map(|(r, label)| {
            if horizontal {
                let mut fs = r.height * 0.7;
                let fits = |fs: f64| fs * len(label) * 0.7 <= r.width - 10.0;
                while !fits(fs) && fs > 0.0 {
                    fs -= 1.0;
                }
                fs
            } else {
                let mut fs = r.width / (len(label) * 0.7);
                let fits = |fs: f64| {
                    let w = fs * len(label) * 0.7;
                    let c = r.x + r.width / 2.0;
                    c - w / 2.0 >= r.x && c + w / 2.0 <= r.x + r.width && r.y + 10.0 + fs <= r.y + r.height
                };
                while !fits(fs) && fs > 0.0 {
                    fs -= 1.0;
                }
                fs
            }
        })
        .collect();
    let uniform = zonks_num::math::min_of(sizes.iter().copied()).floor();
    for (r, label) in &items {
        let e = dom.append(group, "text");
        let (x, y, anchor, baseline) = match (horizontal, outside) {
            (true, true) => (r.x + r.width + 10.0, r.y + r.height / 2.0, "start", "middle"),
            (true, false) => (r.x + r.width - 10.0, r.y + r.height / 2.0, "end", "middle"),
            (false, true) => (r.x + r.width / 2.0, r.y - 10.0, "middle", "auto"),
            (false, false) => (r.x + r.width / 2.0, r.y + 10.0, "middle", "hanging"),
        };
        dom.attr_num(e, "x", x);
        dom.attr_num(e, "y", y);
        dom.attr(e, "text-anchor", anchor);
        dom.attr(e, "dominant-baseline", baseline);
        if let Some((size, top)) = m.line(label, uniform, baseline)? {
            extent.add(size, top, anchor, 0.0, (x, y));
        }
        dom.attr(e, "fill", theme.data_label_color.clone());
        dom.attr(e, "font-size", format!("{}px", num(uniform)));
        dom.text(e, label);
    }
    Ok(())
}

/// `xychartRenderer.draw`: each non-empty drawable in its group. Returns
/// the chart's box, grown to its text.
pub(super) fn draw_elements(
    dom: &mut Dom,
    main: NodeId,
    drawables: &[Drawable],
    chart: &ChartConfig,
    theme: &Theme,
    horizontal: bool,
    m: &super::Measure,
) -> Result<Bounds> {
    let mut extent = Extent(Bounds {
        x: 0.0,
        y: 0.0,
        w: chart.width,
        h: chart.height,
    });
    let mut groups: Vec<(String, NodeId)> = vec![];
    for shape in drawables {
        let empty = match &shape.shapes {
            Shapes::Text(v) => v.is_empty(),
            Shapes::Path(v) => v.is_empty(),
            Shapes::Rect(v) => v.is_empty(),
        };
        if empty {
            continue;
        }
        let elem = group(dom, main, &mut groups, &shape.groups);
        match &shape.shapes {
            Shapes::Rect(rects) => {
                for r in rects {
                    let e = dom.append(elem, "rect");
                    dom.attr_num(e, "x", r.x);
                    dom.attr_num(e, "y", r.y);
                    dom.attr_num(e, "width", r.width);
                    dom.attr_num(e, "height", r.height);
                    dom.attr(e, "fill", r.fill.clone());
                    dom.attr(e, "stroke", r.stroke_fill.clone());
                    dom.attr_num(e, "stroke-width", r.stroke_width);
                }
                if chart.show_data_label
                    && let Some(labels) = &shape.labels
                {
                    data_labels(dom, elem, rects, labels, chart, theme, horizontal, m, &mut extent)?;
                }
            }
            Shapes::Text(texts) => {
                for t in texts {
                    if let Some(label) = m.boxed(&t.text, t.font_size)? {
                        use crate::text::inline;
                        let transform = format!("translate({}, {}) rotate({})", num(t.x), num(t.y), num(t.rotation));
                        let at = inline::Placed {
                            anchor: inline::Anchor::of(t.anchor),
                            baseline: if t.top { inline::Baseline::Top } else { inline::Baseline::Middle },
                            color: Some(&t.fill),
                            transform: Some(&transform),
                            ..Default::default()
                        };
                        let g = inline::append(dom, elem, &label, &at)?;
                        let top = if t.top { 0.0 } else { -label.height / 2.0 };
                        extent.add((label.width, label.height), top, t.anchor, t.rotation, (t.x, t.y));
                        crate::output::paint::label(dom, g, &theme.svg);
                        continue;
                    }
                    let baseline = if t.top { "text-before-edge" } else { "middle" };
                    if let Some((size, top)) = m.line(&super::characters(&t.text), t.font_size, baseline)? {
                        extent.add(size, top, t.anchor, t.rotation, (t.x, t.y));
                    }
                    let e = dom.append(elem, "text");
                    dom.attr(e, "x", "0");
                    dom.attr(e, "y", "0");
                    dom.attr(e, "fill", t.fill.clone());
                    dom.attr_num(e, "font-size", t.font_size);
                    dom.attr(e, "dominant-baseline", baseline);
                    dom.attr(e, "text-anchor", t.anchor);
                    dom.attr(
                        e,
                        "transform",
                        format!("translate({}, {}) rotate({})", num(t.x), num(t.y), num(t.rotation)),
                    );
                    dom.text(e, &super::characters(&t.text));
                }
            }
            Shapes::Path(paths) => {
                for p in paths {
                    let e = dom.append(elem, "path");
                    dom.attr(e, "d", p.path.clone());
                    dom.attr(e, "fill", "none");
                    dom.attr(e, "stroke", p.stroke_fill.clone());
                    dom.attr_num(e, "stroke-width", p.stroke_width);
                }
            }
        }
    }
    Ok(extent.0)
}

/// `getGroup(gList)`: the nested `<g>` of the group names, each created once.
fn group(dom: &mut Dom, main: NodeId, groups: &mut Vec<(String, NodeId)>, names: &[String]) -> NodeId {
    let mut prefix = String::new();
    let mut elem = main;
    for (i, name) in names.iter().enumerate() {
        let parent = if i > 0 {
            groups.iter().find(|(k, _)| *k == prefix).map_or(main, |(_, n)| *n)
        } else {
            main
        };
        prefix.push_str(name);
        elem = match groups.iter().find(|(k, _)| *k == prefix) {
            Some((_, n)) => *n,
            None => {
                let g = dom.append(parent, "g");
                dom.attr(g, "class", name.clone());
                groups.push((prefix.clone(), g));
                g
            }
        };
    }
    elem
}

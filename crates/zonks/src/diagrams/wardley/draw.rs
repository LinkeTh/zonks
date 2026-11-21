//! The map's frame: markers, background, axes, stages, grid, annotations,
//! notes and (de)accelerators.

use super::{Annotation, Ctx, attrs};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::Result;

const DEFAULT_STAGES: [&str; 4] = ["Genesis", "Custom Built", "Product", "Commodity"];

/// The arrow markers of the trends and links.
pub(super) fn draw_markers(dom: &mut Dom, svg: NodeId, ctx: &Ctx) {
    let link_stroke = &ctx.theme.link_stroke;
    let evolution_stroke = &ctx.theme.evolution_stroke;
    let id = ctx.id;
    let defs = dom.append(svg, "defs");
    for (mid, w, refx, d, orient, fill) in [
        (
            format!("arrow-{id}"),
            "6",
            "9",
            "M 0 0 L 10 5 L 0 10 z",
            "auto-start-reverse",
            evolution_stroke,
        ),
        (format!("link-arrow-end-{id}"), "5", "9", "M 0 0 L 10 5 L 0 10 z", "auto", link_stroke),
        (format!("link-arrow-start-{id}"), "5", "1", "M 10 0 L 0 5 L 10 10 z", "auto", link_stroke),
    ] {
        let m = dom.append(defs, "marker");
        attrs(
            dom,
            m,
            &[
                ("id", mid),
                ("viewBox", "0 0 10 10".into()),
                ("refX", refx.into()),
                ("refY", "5".into()),
                ("markerWidth", w.into()),
                ("markerHeight", w.into()),
                ("orient", orient.into()),
            ],
        );
        let p = dom.append(m, "path");
        attrs(dom, p, &[("d", d.into()), ("fill", fill.clone()), ("stroke", "none".into())]);
    }
}

/// The background and the title.
pub(super) fn draw_background(dom: &mut Dom, root: NodeId, ctx: &Ctx) {
    let conf = ctx.conf;
    let padding = conf.padding;
    let axis_font_size = conf.axis_font_size;
    let width = conf.width;
    let height = conf.height;
    let background = &ctx.theme.background;
    let axis_text = &ctx.theme.axis_text;
    let title = ctx.title;
    let r = dom.append(root, "rect");
    attrs(
        dom,
        r,
        &[
            ("class", "wardley-background".into()),
            ("width", num(width)),
            ("height", num(height)),
            ("fill", background.clone()),
        ],
    );
    if !title.is_empty() {
        let t = dom.append(root, "text");
        attrs(
            dom,
            t,
            &[
                ("class", "wardley-title".into()),
                ("x", num(width / 2.0)),
                ("y", num(padding / 2.0)),
                ("fill", axis_text.clone()),
                ("font-size", num(axis_font_size * 1.05)),
                ("font-weight", "bold".into()),
                ("text-anchor", "middle".into()),
                ("dominant-baseline", "middle".into()),
            ],
        );
        dom.text(t, title);
    }
}

/// The evolution and visibility axes with their labels.
pub(super) fn draw_axes(dom: &mut Dom, root: NodeId, ctx: &Ctx) {
    let conf = ctx.conf;
    let padding = conf.padding;
    let axis_font_size = conf.axis_font_size;
    let width = conf.width;
    let height = conf.height;
    let chart_w = conf.chart_w();
    let chart_h = conf.chart_h();
    let axis_color = &ctx.theme.axis_color;
    let axis_text = &ctx.theme.axis_text;
    let axes = dom.append(root, "g");
    dom.attr(axes, "class", "wardley-axes");
    for (x1, x2, y1, y2) in [
        (padding, width - padding, height - padding, height - padding),
        (padding, padding, padding, height - padding),
    ] {
        let l = dom.append(axes, "line");
        attrs(
            dom,
            l,
            &[
                ("x1", num(x1)),
                ("x2", num(x2)),
                ("y1", num(y1)),
                ("y2", num(y2)),
                ("stroke", axis_color.clone()),
                ("stroke-width", "1".into()),
            ],
        );
    }
    let t = dom.append(axes, "text");
    attrs(
        dom,
        t,
        &[
            ("class", "wardley-axis-label wardley-axis-label-x".into()),
            ("x", num(padding + chart_w / 2.0)),
            ("y", num(height - padding / 4.0)),
            ("fill", axis_text.clone()),
            ("font-size", num(axis_font_size)),
            ("font-weight", "bold".into()),
            ("text-anchor", "middle".into()),
        ],
    );
    dom.text(t, "Evolution");
    let (yx, yy) = (padding / 3.0, padding + chart_h / 2.0);
    let t = dom.append(axes, "text");
    attrs(
        dom,
        t,
        &[
            ("class", "wardley-axis-label wardley-axis-label-y".into()),
            ("x", num(yx)),
            ("y", num(yy)),
            ("fill", axis_text.clone()),
            ("font-size", num(axis_font_size)),
            ("font-weight", "bold".into()),
            ("text-anchor", "middle".into()),
            ("transform", format!("rotate(-90 {} {})", num(yx), num(yy))),
        ],
    );
    dom.text(t, "Visibility");
}

/// The evolution stages: their boundaries and labels.
pub(super) fn draw_stages(dom: &mut Dom, root: NodeId, ctx: &Ctx) {
    let conf = ctx.conf;
    let padding = conf.padding;
    let axis_font_size = conf.axis_font_size;
    let height = conf.height;
    let chart_w = conf.chart_w();
    let axis_text = &ctx.theme.axis_text;
    let data = ctx.data;
    let stages: Vec<String> = match &data.stages {
        Some(s) if !s.is_empty() => s.clone(),
        _ => DEFAULT_STAGES.iter().map(|s| (*s).to_owned()).collect(),
    };
    let stage_g = dom.append(root, "g");
    dom.attr(stage_g, "class", "wardley-stages");
    let positions: Vec<(f64, f64)> = match &data.stage_boundaries {
        Some(b) if b.len() == stages.len() => {
            let mut prev = 0.0;
            b.iter()
                .map(|&e| {
                    let p = (prev, e);
                    prev = e;
                    p
                })
                .collect()
        }
        _ => {
            let w = 1.0 / stages.len() as f64;
            (0..stages.len()).map(|i| (i as f64 * w, (i as f64 + 1.0) * w)).collect()
        }
    };
    for (i, stage) in stages.iter().enumerate() {
        let (start, end) = positions[i];
        let sx = padding + start * chart_w;
        let ex = padding + end * chart_w;
        if i > 0 {
            let l = dom.append(stage_g, "line");
            attrs(
                dom,
                l,
                &[
                    ("x1", num(sx)),
                    ("x2", num(sx)),
                    ("y1", num(padding)),
                    ("y2", num(height - padding)),
                    (
                        "stroke",
                        if ctx.native_canvas.is_some() {
                            ctx.theme.grid_color.clone()
                        } else {
                            "#000".into()
                        },
                    ),
                    ("stroke-width", "1".into()),
                    ("stroke-dasharray", "5 5".into()),
                    ("opacity", "0.8".into()),
                ],
            );
        }
        let t = dom.append(stage_g, "text");
        attrs(
            dom,
            t,
            &[
                ("class", "wardley-stage-label".into()),
                ("x", num((sx + ex) / 2.0)),
                ("y", num(height - padding / 1.5)),
                ("fill", axis_text.clone()),
                ("font-size", num(axis_font_size - 2.0)),
                ("text-anchor", "middle".into()),
            ],
        );
        dom.text(t, stage);
    }
}

/// The optional quarter grid.
pub(super) fn draw_grid(dom: &mut Dom, root: NodeId, ctx: &Ctx) {
    let conf = ctx.conf;
    let padding = conf.padding;
    let width = conf.width;
    let height = conf.height;
    let chart_w = conf.chart_w();
    let chart_h = conf.chart_h();
    let grid_color = &ctx.theme.grid_color;
    let grid = dom.append(root, "g");
    dom.attr(grid, "class", "wardley-grid");
    for i in 1..4 {
        let ratio = f64::from(i) / 4.0;
        let x = padding + chart_w * ratio;
        let y = height - padding - chart_h * ratio;
        for (x1, x2, y1, y2) in [(x, x, padding, height - padding), (padding, width - padding, y, y)] {
            let l = dom.append(grid, "line");
            attrs(
                dom,
                l,
                &[
                    ("x1", num(x1)),
                    ("x2", num(x2)),
                    ("y1", num(y1)),
                    ("y2", num(y2)),
                    ("stroke", grid_color.clone()),
                    ("stroke-dasharray", "2 6".into()),
                ],
            );
        }
    }
}

/// The numbered annotations and their legend box.
pub(super) fn draw_annotations(dom: &mut Dom, root: NodeId, ctx: &Ctx, fonts: &crate::fonts::RenderFonts) -> Result<()> {
    let conf = ctx.conf;
    let axis_color = &ctx.theme.axis_color;
    let axis_text = &ctx.theme.axis_text;
    let data = ctx.data;
    let group = dom.append(root, "g");
    dom.attr(group, "class", "wardley-annotations");
    for a in &data.annotations {
        let coords: Vec<(f64, f64)> = a.coordinates.iter().map(|c| (conf.px(c.0), conf.py(c.1))).collect();
        for w in coords.windows(2) {
            let l = dom.append(group, "line");
            attrs(
                dom,
                l,
                &[
                    ("class", "wardley-annotation-line".into()),
                    ("x1", num(w[0].0)),
                    ("y1", num(w[0].1)),
                    ("x2", num(w[1].0)),
                    ("y2", num(w[1].1)),
                    ("stroke", axis_color.clone()),
                    ("stroke-width", "1.5".into()),
                    ("stroke-dasharray", "4 4".into()),
                ],
            );
        }
        for c in &coords {
            let ag = dom.append(group, "g");
            dom.attr(ag, "class", "wardley-annotation");
            let ci = dom.append(ag, "circle");
            attrs(
                dom,
                ci,
                &[
                    ("cx", num(c.0)),
                    ("cy", num(c.1)),
                    ("r", "10".into()),
                    ("fill", "white".into()),
                    ("stroke", axis_color.clone()),
                    ("stroke-width", "1.5".into()),
                ],
            );
            let t = dom.append(ag, "text");
            attrs(
                dom,
                t,
                &[
                    ("x", num(c.0)),
                    ("y", num(c.1)),
                    ("text-anchor", "middle".into()),
                    ("dominant-baseline", "central".into()),
                    ("font-size", "10".into()),
                    ("fill", axis_text.clone()),
                    ("font-weight", "bold".into()),
                ],
            );
            dom.text(t, &num(a.number));
        }
    }
    if let Some(origin) = data.annotations_box {
        draw_annotations_box(dom, group, ctx, fonts, origin)?;
    }
    Ok(())
}

/// The annotations legend: the texts sorted by number in a box kept
/// inside the chart.
fn draw_annotations_box(dom: &mut Dom, group: NodeId, ctx: &Ctx, fonts: &crate::fonts::RenderFonts, (bx0, by0): (f64, f64)) -> Result<()> {
    let conf = ctx.conf;
    let padding = conf.padding;
    let width = conf.width;
    let height = conf.height;
    let axis_color = &ctx.theme.axis_color;
    let axis_text = &ctx.theme.axis_text;
    let data = ctx.data;
    let (mut bx, mut by) = (conf.px(bx0), conf.py(by0));
    let (pad, line_height) = (10.0, 16.0);
    let box_g = dom.append(group, "g");
    dom.attr(box_g, "class", "wardley-annotations-box");
    let mut sorted: Vec<&Annotation> = data
        .annotations
        .iter()
        .filter(|a| a.text.as_deref().is_some_and(|t| !t.is_empty()))
        .collect();
    sorted.sort_by(|a, b| zonks_num::order::num(a.number, b.number));
    if !sorted.is_empty() {
        // No stylesheet remains: the page's default (serif) face.
        let book = fonts.book()?;
        let font = book.font_or_standard("serif", 400, false, 11.0)?;
        let (mut max_w, mut max_h) = (0.0_f64, 0.0_f64);
        let lines: Vec<String> = sorted
            .iter()
            .map(|a| format!("{}. {}", num(a.number), a.text.as_deref().unwrap_or("")))
            .collect();
        for line in &lines {
            let collapsed = crate::text::measure::svg_collapse(std::slice::from_ref(line))?;
            let l = collapsed.first().map(|(_, s)| s.as_str()).unwrap_or("");
            let adv = crate::text::measure::advance(book, font, l)?;
            max_w = max_w.max(adv);
            let shift = crate::text::measure::dominant_baseline_shift(book, font, "middle")?;
            if let Some(e) = crate::text::measure::svg_line_edges(book, font, l, shift)? {
                max_h = max_h.max(e.bottom - e.top);
            }
        }
        let box_w = max_w + pad * 2.0 + 105.0;
        let box_h = sorted.len() as f64 * line_height + pad * 2.0 + max_h / 2.0;
        bx = padding.max(bx.min(width - padding - box_w));
        by = padding.max(by.min(height - padding - box_h));
        let r = dom.append(box_g, "rect");
        attrs(
            dom,
            r,
            &[
                ("x", num(bx)),
                ("y", num(by)),
                ("width", num(box_w)),
                ("height", num(box_h)),
                ("fill", "white".into()),
                ("stroke", axis_color.clone()),
                ("stroke-width", "1.5".into()),
                ("rx", "4".into()),
                ("ry", "4".into()),
            ],
        );
        for (idx, line) in lines.iter().enumerate() {
            let t = dom.append(box_g, "text");
            attrs(
                dom,
                t,
                &[
                    ("x", num(bx + pad)),
                    ("y", num(by + pad + (idx as f64 + 1.0) * line_height)),
                    ("font-size", "11".into()),
                    ("fill", axis_text.clone()),
                    ("text-anchor", "start".into()),
                    ("dominant-baseline", "middle".into()),
                ],
            );
            dom.text(t, line);
        }
    }
    Ok(())
}

/// The free-standing notes.
pub(super) fn draw_notes(dom: &mut Dom, root: NodeId, ctx: &Ctx) {
    let conf = ctx.conf;
    let axis_text = &ctx.theme.axis_text;
    let data = ctx.data;
    let g = dom.append(root, "g");
    dom.attr(g, "class", "wardley-notes");
    for (text, x, y) in &data.notes {
        let t = dom.append(g, "text");
        attrs(
            dom,
            t,
            &[
                ("x", num(conf.px(*x))),
                ("y", num(conf.py(*y))),
                ("text-anchor", "start".into()),
                ("font-size", "11".into()),
                ("fill", axis_text.clone()),
                ("font-weight", "bold".into()),
            ],
        );
        dom.text(t, text);
    }
}

/// The accelerator and deaccelerator arrows.
pub(super) fn draw_accelerators(dom: &mut Dom, root: NodeId, ctx: &Ctx) {
    let conf = ctx.conf;
    let axis_text = &ctx.theme.axis_text;
    let component_stroke = &ctx.theme.component_stroke;
    let data = ctx.data;
    for (list, class, right) in [
        (&data.accelerators, "wardley-accelerators", true),
        (&data.deaccelerators, "wardley-deaccelerators", false),
    ] {
        if list.is_empty() {
            continue;
        }
        let g = dom.append(root, "g");
        dom.attr(g, "class", class);
        for (name, x, y) in list {
            let (x, y) = (conf.px(*x), conf.py(*y));
            let (w, h, head) = (60.0, 30.0, 20.0);
            let pts = if right {
                [
                    ("M", x, y - h / 2.0),
                    ("L", x + w - head, y - h / 2.0),
                    ("L", x + w - head, y - h / 2.0 - 8.0),
                    ("L", x + w, y),
                    ("L", x + w - head, y + h / 2.0 + 8.0),
                    ("L", x + w - head, y + h / 2.0),
                    ("L", x, y + h / 2.0),
                ]
            } else {
                [
                    ("M", x + w, y - h / 2.0),
                    ("L", x + head, y - h / 2.0),
                    ("L", x + head, y - h / 2.0 - 8.0),
                    ("L", x, y),
                    ("L", x + head, y + h / 2.0 + 8.0),
                    ("L", x + head, y + h / 2.0),
                    ("L", x + w, y + h / 2.0),
                ]
            };
            // The template literal's line breaks and indentation.
            let mut d = String::from("\n");
            for (cmd, px_, py_) in pts {
                d += &format!("        {cmd} {} {}\n", num(px_), num(py_));
            }
            d += "        Z\n      ";
            let p = dom.append(g, "path");
            attrs(
                dom,
                p,
                &[
                    ("d", d),
                    ("fill", "white".into()),
                    ("stroke", component_stroke.clone()),
                    ("stroke-width", "1".into()),
                ],
            );
            let t = dom.append(g, "text");
            attrs(
                dom,
                t,
                &[
                    ("x", num(x + w / 2.0)),
                    ("y", num(y + h / 2.0 + 15.0)),
                    ("text-anchor", "middle".into()),
                    ("font-size", "10".into()),
                    ("fill", axis_text.clone()),
                    ("font-weight", "bold".into()),
                ],
            );
            dom.text(t, name);
        }
    }
}

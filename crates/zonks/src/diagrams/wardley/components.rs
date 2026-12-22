//! The components: pipelines, links, trends and the nodes with their
//! symbols and labels.

use super::paint::{LINK_END, LINK_START, TREND_ARROW, draw_arrow};
use super::{Ctx, Kind, WLink, attrs, text};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Result, ensure};
use std::f64::consts::PI;

/// The pipeline boxes and their evolution links; returns the node
/// positions, the pipeline parents moved onto their boxes.
pub(super) fn draw_pipelines(dom: &mut Dom, root: NodeId, ctx: &Ctx) -> Vec<(f64, f64)> {
    let conf = ctx.conf;
    let node_radius = conf.node_radius;
    let square = conf.square();
    let axis_color = &ctx.theme.axis_color;
    let link_stroke = &ctx.theme.link_stroke;
    let data = ctx.data;
    // Node positions (pipeline parents move onto their boxes).
    let mut pos: Vec<(f64, f64)> = data
        .nodes
        .iter()
        .map(|n| (conf.px(n.x.unwrap_or(0.0)), conf.py(n.y.unwrap_or(0.0))))
        .collect();
    if !data.pipelines.is_empty() {
        let boxes = dom.append(root, "g");
        dom.attr(boxes, "class", "wardley-pipelines");
        let links = dom.append(root, "g");
        dom.attr(links, "class", "wardley-pipeline-links");
        for p in &data.pipelines {
            if p.component_ids.is_empty() {
                continue;
            }
            let mut sorted: Vec<usize> = p.component_ids.iter().filter_map(|c| ctx.index(c)).collect();
            // Stable sort by the evolution (`a.node.x - b.node.x`).
            sorted.sort_by(|&a, &b| zonks_num::order::num(data.nodes[a].x.unwrap_or(0.0), data.nodes[b].x.unwrap_or(0.0)));
            for w in sorted.windows(2) {
                let (a, b) = (pos[w[0]], pos[w[1]]);
                let l = dom.append(links, "line");
                attrs(
                    dom,
                    l,
                    &[
                        ("class", "wardley-pipeline-evolution-link".into()),
                        ("x1", num(a.0)),
                        ("y1", num(a.1)),
                        ("x2", num(b.0)),
                        ("y2", num(b.1)),
                        ("stroke", link_stroke.clone()),
                        ("stroke-width", "1".into()),
                        ("stroke-dasharray", "4 4".into()),
                    ],
                );
            }
            let (mut min_x, mut max_x, mut y) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
            for c in &p.component_ids {
                if let Some(i) = ctx.index(c) {
                    min_x = min_x.min(pos[i].0);
                    max_x = max_x.max(pos[i].0);
                    y = pos[i].1;
                }
            }
            if min_x != f64::INFINITY && max_x != f64::NEG_INFINITY {
                let pad = 15.0;
                let h = node_radius * 4.0;
                let top = y - h / 2.0;
                if let Some(i) = ctx.index(&p.node_id) {
                    pos[i] = ((min_x + max_x) / 2.0, top - square / 6.0);
                }
                let r = dom.append(boxes, "rect");
                attrs(
                    dom,
                    r,
                    &[
                        ("class", "wardley-pipeline-box".into()),
                        ("x", num(min_x - pad)),
                        ("y", num(top)),
                        ("width", num(max_x - min_x + pad * 2.0)),
                        ("height", num(h)),
                        ("fill", "none".into()),
                        ("stroke", axis_color.clone()),
                        ("stroke-width", "1.5".into()),
                        ("rx", "4".into()),
                        ("ry", "4".into()),
                    ],
                );
                ctx.paints.paint(dom, r, Kind::PipelineBox);
            }
        }
    }
    pos
}

/// The links between components and their labels.
pub(super) fn draw_links(dom: &mut Dom, root: NodeId, ctx: &Ctx, pos: &[(f64, f64)]) -> Result<()> {
    let conf = ctx.conf;
    let node_radius = conf.node_radius;
    let label_font_size = conf.label_font_size;
    let square = conf.square();
    let axis_text = &ctx.theme.axis_text;
    let link_stroke = &ctx.theme.link_stroke;
    let data = ctx.data;
    let links_g = dom.append(root, "g");
    dom.attr(links_g, "class", "wardley-links");
    let valid: Vec<&WLink> = data
        .links
        .iter()
        .filter(|l| {
            if ctx.index(&l.source).is_none() || ctx.index(&l.target).is_none() {
                return false;
            }
            let inside = data
                .pipelines
                .iter()
                .find(|p| p.node_id == l.target)
                .is_some_and(|p| p.component_ids.contains(&l.source));
            !inside
        })
        .collect();
    let radius_of = |i: usize| {
        if data.nodes[i].is_pipeline_parent {
            square / 2f64.sqrt()
        } else {
            node_radius
        }
    };
    for l in &valid {
        let (si, ti) = (ctx.index(&l.source).unwrap(), ctx.index(&l.target).unwrap());
        let (sp, tp) = (pos[si], pos[ti]);
        let (dx, dy) = (tp.0 - sp.0, tp.1 - sp.1);
        let dist = (dx * dx + dy * dy).sqrt();
        let (rs, rt) = (radius_of(si), radius_of(ti));
        let (bx, by) = (sp.0 - tp.0, sp.1 - tp.1);
        let back = (bx * bx + by * by).sqrt();
        ensure!(
            dist > 0.0,
            "a link from {} to {} whose components share a position (where Mermaid writes NaN) is not implemented",
            l.source,
            l.target
        );
        let line = dom.append(links_g, "line");
        let class = if l.dashed { "wardley-link wardley-link--dashed" } else { "wardley-link" };
        let ends = (
            sp.0 + (dx / dist) * rs,
            sp.1 + (dy / dist) * rs,
            tp.0 + (bx / back) * rt,
            tp.1 + (by / back) * rt,
        );
        attrs(
            dom,
            line,
            &[
                ("class", class.into()),
                ("x1", num(ends.0)),
                ("y1", num(ends.1)),
                ("x2", num(ends.2)),
                ("y2", num(ends.3)),
                ("stroke", link_stroke.clone()),
                ("stroke-width", "1".into()),
            ],
        );
        if l.dashed {
            dom.attr(line, "stroke-dasharray", "6 6");
        }
        ctx.paints.paint(dom, line, if l.dashed { Kind::DashedLink } else { Kind::Link });
        // The arrowheads follow the line, the end's first (the order of
        // its `marker-end` and `marker-start`).
        if matches!(l.flow, Some("backward" | "bidirectional")) {
            draw_arrow(dom, line, &LINK_START, link_stroke, ends, true);
        }
        if matches!(l.flow, Some("forward" | "bidirectional")) {
            draw_arrow(dom, line, &LINK_END, link_stroke, ends, false);
        }
    }
    for l in &valid {
        let Some(label) = l.label.as_ref().filter(|label| !label.is_empty()) else {
            continue;
        };
        let (sp, tp) = (pos[ctx.index(&l.source).unwrap()], pos[ctx.index(&l.target).unwrap()]);
        let (mx, my) = ((sp.0 + tp.0) / 2.0, (sp.1 + tp.1) / 2.0);
        let (dx, dy) = (tp.0 - sp.0, tp.1 - sp.1);
        let dist = (dx * dx + dy * dy).sqrt();
        let (perp_x, perp_y) = (dy / dist, -dx / dist);
        let (lx, ly) = (mx + perp_x * 8.0, my + perp_y * 8.0);
        let mut angle = (zonks_num::math::atan2(dy, dx) * 180.0) / PI;
        if !(-90.0..=90.0).contains(&angle) {
            angle += 180.0;
        }
        text(
            dom,
            links_g,
            ctx,
            &[
                ("class", "wardley-link-label".into()),
                ("x", num(lx)),
                ("y", num(ly)),
                ("fill", axis_text.clone()),
                ("font-size", num(label_font_size)),
                ("text-anchor", "middle".into()),
                ("dominant-baseline", "middle".into()),
                ("transform", format!("rotate({} {} {})", num(angle), num(lx), num(ly))),
            ],
            label,
        )?;
    }
    Ok(())
}

/// The evolution trends of components.
pub(super) fn draw_trends(dom: &mut Dom, root: NodeId, ctx: &Ctx, pos: &[(f64, f64)]) {
    let conf = ctx.conf;
    let node_radius = conf.node_radius;
    let evolution_stroke = &ctx.theme.evolution_stroke;
    let data = ctx.data;
    let trends_g = dom.append(root, "g");
    dom.attr(trends_g, "class", "wardley-trends");
    for (node_id, tx, ty) in &data.trends {
        let Some(i) = ctx.index(node_id) else {
            continue;
        };
        let o = pos[i];
        let (tx, ty) = (conf.px(*tx), conf.py(*ty));
        let (dx, dy) = (tx - o.0, ty - o.1);
        let dist = (dx * dx + dy * dy).sqrt();
        let shorten = node_radius + 2.0;
        let (x2, y2) = if dist > shorten {
            (tx - (dx / dist) * shorten, ty - (dy / dist) * shorten)
        } else {
            (tx, ty)
        };
        let l = dom.append(trends_g, "line");
        attrs(
            dom,
            l,
            &[
                ("class", "wardley-trend".into()),
                ("x1", num(o.0)),
                ("y1", num(o.1)),
                ("x2", num(x2)),
                ("y2", num(y2)),
                ("stroke", evolution_stroke.clone()),
                ("stroke-width", "1".into()),
                ("stroke-dasharray", "4 4".into()),
            ],
        );
        draw_arrow(dom, l, &TREND_ARROW, evolution_stroke, (o.0, o.1, x2, y2), false);
    }
}

/// The component groups with their sourcing overlays, circles, market
/// symbols, pipeline squares, inertia bars and labels.
pub(super) fn draw_nodes(dom: &mut Dom, root: NodeId, ctx: &Ctx, pos: &[(f64, f64)]) -> Result<()> {
    let conf = ctx.conf;
    let node_radius = conf.node_radius;
    let component_fill = &ctx.theme.component_fill;
    let component_stroke = &ctx.theme.component_stroke;
    let data = ctx.data;
    let nodes_g = dom.append(root, "g");
    dom.attr(nodes_g, "class", "wardley-nodes");
    let groups: Vec<NodeId> = data
        .nodes
        .iter()
        .map(|n| {
            let g = dom.append(nodes_g, "g");
            let class = match &n.class_name {
                Some(c) if !c.is_empty() => format!("wardley-node wardley-node--{c}"),
                _ => "wardley-node".into(),
            };
            dom.attr(g, "class", class);
            g
        })
        .collect();
    let strategy = |i: usize| data.nodes[i].source_strategy.as_deref();
    for (kind, fill, stroke) in [
        ("outsource", "#666", component_stroke.as_str()),
        ("buy", "#ccc", component_stroke.as_str()),
        ("build", "#eee", "#000"),
        ("market", "white", component_stroke.as_str()),
    ] {
        for (i, &g) in groups.iter().enumerate() {
            if strategy(i) != Some(kind) {
                continue;
            }
            let c = dom.append(g, "circle");
            attrs(
                dom,
                c,
                &[
                    ("class", format!("wardley-{kind}-overlay")),
                    ("cx", num(pos[i].0)),
                    ("cy", num(pos[i].1)),
                    ("r", num(node_radius * 2.0)),
                    ("fill", fill.into()),
                    ("stroke", stroke.into()),
                    ("stroke-width", "1".into()),
                ],
            );
            ctx.paints.paint(dom, c, Kind::NodeCircle);
        }
    }
    for (i, &g) in groups.iter().enumerate() {
        let n = &data.nodes[i];
        if n.is_pipeline_parent || strategy(i) == Some("market") || n.class_name.as_deref() == Some("anchor") {
            continue;
        }
        let c = dom.append(g, "circle");
        attrs(
            dom,
            c,
            &[
                ("cx", num(pos[i].0)),
                ("cy", num(pos[i].1)),
                ("r", num(node_radius)),
                ("fill", component_fill.clone()),
                ("stroke", component_stroke.clone()),
                ("stroke-width", "1".into()),
            ],
        );
        ctx.paints.paint(dom, c, Kind::NodeCircle);
    }
    draw_market_symbols(dom, &groups, ctx, pos);
    draw_pipeline_parents(dom, &groups, ctx, pos);
    draw_node_labels(dom, &groups, ctx, pos)
}

/// The market components' triangles: their sides, then their corner dots.
fn draw_market_symbols(dom: &mut Dom, groups: &[NodeId], ctx: &Ctx, pos: &[(f64, f64)]) {
    let conf = ctx.conf;
    let node_radius = conf.node_radius;
    let component_stroke = &ctx.theme.component_stroke;
    let data = ctx.data;
    let strategy = |i: usize| data.nodes[i].source_strategy.as_deref();
    let small = node_radius * 0.7;
    let tri = node_radius * 1.2;
    let (cos30, sin30) = (zonks_num::math::cos(PI / 6.0), zonks_num::math::sin(PI / 6.0));
    let corners = |p: (f64, f64)| {
        [
            (p.0, p.1 - tri),
            (p.0 - tri * cos30, p.1 + tri * sin30),
            (p.0 + tri * cos30, p.1 + tri * sin30),
        ]
    };
    for (a, b) in [(0usize, 1usize), (1, 2), (2, 0)] {
        for (i, &g) in groups.iter().enumerate() {
            if strategy(i) != Some("market") {
                continue;
            }
            let c = corners(pos[i]);
            let l = dom.append(g, "line");
            attrs(
                dom,
                l,
                &[
                    ("class", "wardley-market-line".into()),
                    ("x1", num(c[a].0)),
                    ("y1", num(c[a].1)),
                    ("x2", num(c[b].0)),
                    ("y2", num(c[b].1)),
                    ("stroke", component_stroke.clone()),
                    ("stroke-width", "1".into()),
                ],
            );
        }
    }
    for k in 0..3 {
        for (i, &g) in groups.iter().enumerate() {
            if strategy(i) != Some("market") {
                continue;
            }
            let c = corners(pos[i])[k];
            let dot = dom.append(g, "circle");
            attrs(
                dom,
                dot,
                &[
                    ("class", "wardley-market-dot".into()),
                    ("cx", num(c.0)),
                    ("cy", num(c.1)),
                    ("r", num(small)),
                    ("fill", "white".into()),
                    ("stroke", component_stroke.clone()),
                    ("stroke-width", "2".into()),
                ],
            );
            ctx.paints.paint(dom, dot, Kind::NodeCircle);
        }
    }
}

/// The pipeline parents' squares and the inertia bars.
fn draw_pipeline_parents(dom: &mut Dom, groups: &[NodeId], ctx: &Ctx, pos: &[(f64, f64)]) {
    let conf = ctx.conf;
    let node_radius = conf.node_radius;
    let square = conf.square();
    let component_fill = &ctx.theme.component_fill;
    let component_stroke = &ctx.theme.component_stroke;
    let data = ctx.data;
    for (i, &g) in groups.iter().enumerate() {
        if !data.nodes[i].is_pipeline_parent {
            continue;
        }
        let r = dom.append(g, "rect");
        attrs(
            dom,
            r,
            &[
                ("x", num(pos[i].0 - square / 2.0)),
                ("y", num(pos[i].1 - square / 2.0)),
                ("width", num(square)),
                ("height", num(square)),
                ("fill", component_fill.clone()),
                ("stroke", component_stroke.clone()),
                ("stroke-width", "1".into()),
            ],
        );
    }
    for (i, &g) in groups.iter().enumerate() {
        let n = &data.nodes[i];
        if n.inertia != Some(true) {
            continue;
        }
        let mut offset = if n.is_pipeline_parent { square / 2.0 + 15.0 } else { node_radius + 15.0 };
        if n.source_strategy.as_deref().is_some_and(|s| !s.is_empty()) {
            offset += node_radius + 10.0;
        }
        let lh = if n.is_pipeline_parent { square } else { node_radius * 2.0 };
        let l = dom.append(g, "line");
        attrs(
            dom,
            l,
            &[
                ("class", "wardley-inertia".into()),
                ("x1", num(pos[i].0 + offset)),
                ("y1", num(pos[i].1 - lh / 2.0)),
                ("x2", num(pos[i].0 + offset)),
                ("y2", num(pos[i].1 + lh / 2.0)),
                ("stroke", component_stroke.clone()),
                ("stroke-width", "6".into()),
            ],
        );
    }
}

/// The component labels.
fn draw_node_labels(dom: &mut Dom, groups: &[NodeId], ctx: &Ctx, pos: &[(f64, f64)]) -> Result<()> {
    let conf = ctx.conf;
    let node_label_offset = conf.node_label_offset;
    let label_font_size = conf.label_font_size;
    let component_label = &ctx.theme.component_label;
    let evolution_stroke = &ctx.theme.evolution_stroke;
    let data = ctx.data;
    for (i, &g) in groups.iter().enumerate() {
        let n = &data.nodes[i];
        let anchor = n.class_name.as_deref() == Some("anchor");
        let has_strategy = n.source_strategy.as_deref().is_some_and(|s| !s.is_empty());
        let (x, y) = if anchor {
            (
                n.label_offset_x.map_or(pos[i].0, |o| pos[i].0 + o),
                n.label_offset_y.map_or(pos[i].1 - 3.0, |o| pos[i].1 + o),
            )
        } else {
            let mut dx = node_label_offset;
            if has_strategy && n.label_offset_x.is_none() {
                dx += 10.0;
            }
            let mut dy = -node_label_offset;
            if has_strategy && n.label_offset_y.is_none() {
                dy -= 10.0;
            }
            (pos[i].0 + n.label_offset_x.unwrap_or(dx), pos[i].1 + n.label_offset_y.unwrap_or(dy))
        };
        let fill = match n.class_name.as_deref() {
            Some("evolved") => evolution_stroke.clone(),
            Some("anchor") if ctx.native_canvas.is_none() => "#000".into(),
            _ => component_label.clone(),
        };
        let mut list: Vec<(&str, String)> = vec![];
        if anchor && let Some(canvas) = ctx.native_canvas {
            list.extend([
                ("paint-order", "stroke".into()),
                ("stroke", canvas.into()),
                ("stroke-width", "3".into()),
                ("stroke-linejoin", "round".into()),
            ]);
        }
        list.extend([
            ("x", num(x)),
            ("y", num(y)),
            ("class", "wardley-node-label".into()),
            ("fill", fill),
            ("font-size", num(label_font_size)),
            ("font-weight", if anchor { "bold" } else { "normal" }.into()),
            ("text-anchor", if anchor { "middle" } else { "start" }.into()),
            ("dominant-baseline", if anchor { "middle" } else { "auto" }.into()),
        ]);
        text(dom, g, ctx, &list, &n.label)?;
    }
    Ok(())
}

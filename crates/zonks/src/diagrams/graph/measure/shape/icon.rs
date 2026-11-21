//! Icon shapes and collapsed groups.
use super::super::geometry::{label_origin, rounded_rect_path};
use super::super::rough::sketch_into;
use super::super::rough::{sketch, sketch_paths_weighted};
use super::super::style::{css_style, style_map, styles_to_strings};
use super::super::{Measure, Outline, Painted};
use super::{ShapeInput, ShapeState};
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

impl Measure<'_> {
    /// `collapsedGroup`.
    pub(super) fn collapsed_group(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            label,
            bw,
            bh,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, label_translate, .. } = state;
        // `getCollapsedStyle(node.metadata?.containerType)`.
        let theme = &self.config["themeVariables"];
        let color = |key: &str| -> Result<String> { Ok(theme[key].as_str().with_context(|| format!("themeVariables.{key}"))?.to_owned()) };
        let flow = node.metadata.as_ref().and_then(|m| m.get("containerType")).and_then(Value::as_str) == Some("flow");
        let (fill, stroke, rx, stroke_width, css_class) = if flow {
            let stroke = [&theme["flowContainerStroke"], &theme["secondaryBorderColor"]]
                .into_iter()
                .find(|v| crate::config::js::truthy(v))
                .and_then(Value::as_str)
                .context("themeVariables.secondaryBorderColor")?
                .to_owned();
            ("none".to_owned(), stroke, 10.0, Some(0.75), "flow-collapsed")
        } else {
            (color("clusterBkg")?, color("clusterBorder")?, 8.0, None, "collapsed-group")
        };
        const SEPARATOR_GAP: f64 = 8.0;
        const INDICATOR_ROW: f64 = 20.0;
        let pad = node.padding.as_f64().unwrap_or(8.0);
        let w = f64::max(bw + pad * 2.0, 80.0);
        let h = bh + SEPARATOR_GAP + INDICATOR_ROW + pad * 2.0;
        let (x, y) = (-w / 2.0, -h / 2.0);
        let shift = -(SEPARATOR_GAP + INDICATOR_ROW) / 2.0;
        let t = (-bw / 2.0, -bh / 2.0 + shift);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let (_, node_styles) = styles_to_strings(node);
        let mut before = Fragment::new();
        if hand_drawn {
            // `rc.path(createRoundedRectPathD(x, y, w, h, rx))` with
            // the collapsed style's colours: a solid fill, or
            // `fill: none` (no fill pass, so `fillWeight: 0` has no
            // effect) and its stroke width.
            let mut paint = self.rough_paint(node)?;
            paint.fill = fill.clone();
            paint.stroke = stroke.clone();
            if let Some(width) = stroke_width {
                paint.width = width;
            }
            if fill != "none" {
                paint.fill_style = crate::svg::sketch::FillStyle::Solid;
            }
            let d = rounded_rect_path(x, y, w, h, rx);
            let (svg, b) = sketch(crate::svg::sketch::Shape::Path(&d), &paint)?;
            bounds.add(b);
            sketch_into(
                &mut before,
                Fragment::ROOT,
                &svg,
                &[
                    ("class", Some(&format!("basic label-container {css_class}"))),
                    ("style", css_style(node).as_deref()),
                ],
                None,
            );
        } else {
            bounds.rect(x, y, w, h);
            let rect = before.append_with(
                Fragment::ROOT,
                "rect",
                &[
                    ("class", &format!("basic label-container {css_class}")),
                    ("style", &node_styles),
                    ("rx", &n(rx)),
                    ("ry", &n(rx)),
                    ("x", &n(x)),
                    ("y", &n(y)),
                    ("width", &n(w)),
                    ("height", &n(h)),
                    ("fill", &fill),
                    ("stroke", &stroke),
                ],
            );
            if let Some(s) = stroke_width {
                before.attr(rect, "stroke-width", format!("{}px", n(s)));
            }
        }
        let separator = y + pad + bh + SEPARATOR_GAP;
        let mut after = Fragment::new();
        after.append_with(
            Fragment::ROOT,
            "line",
            &[
                ("class", "collapsed-separator"),
                ("x1", &n(x + 8.0)),
                ("y1", &n(separator)),
                ("x2", &n(x + w - 8.0)),
                ("y2", &n(separator)),
                ("stroke", &stroke),
                ("stroke-dasharray", "3, 3"),
            ],
        );
        let dot_y = separator + INDICATOR_ROW / 2.0;
        for cx in ["-10", "0", "10"] {
            after.append_with(
                Fragment::ROOT,
                "circle",
                &[
                    ("class", "collapsed-indicator"),
                    ("cx", cx),
                    ("cy", &n(dot_y)),
                    ("r", "2.5"),
                    ("fill", &stroke),
                ],
            );
        }
        let painted = Painted::Split { before, after };
        Ok((Outline::Rect, painted))
    }

    /// `icon | iconSquare | iconRounded | iconCircle`.
    pub(super) fn icon(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            handler,
            label,
            bw,
            bh,
            hand_drawn,
            ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            label_tight,
            group_class,
            rough_size,
            ..
        } = state;
        // `getIconSVG`: the registered pack's icon, else `unknownIcon`.
        let icon = node.icon.as_deref().context("icon shapes without an icon are not implemented")?;
        let registered = icon.split_once(':').filter(|(prefix, name)| self.icons.resolves(prefix, name));
        ensure!(
            node.asset_width.is_none() && node.asset_height.is_none(),
            "icon shapes with asset sizes are not implemented"
        );
        ensure!(label.html.is_some(), "SVG icon shape labels are not implemented");
        let size = 48.0_f64;
        // The icon markup (Iconify's `iconToHTML` at 48 px) and its
        // `getBBox()`: the content's box inside the 48 px viewport (the
        // unknown icon fills it).
        let (svg, bbox) = match registered {
            Some((prefix, name)) => {
                let pack = &self.icons[prefix];
                let data = &pack.icons[name];
                let (w, h) = (data.width.unwrap_or(pack.width), data.height.unwrap_or(pack.height));
                let bbox = crate::icons::path::viewport(&data.body, w, h, size)?;
                (Some((w, h, data.body.as_str())), bbox)
            }
            None => (
                None,
                crate::svg::Bounds {
                    x: 0.0,
                    y: 0.0,
                    w: size,
                    h: size,
                },
            ),
        };
        *group_class = Some("icon-shape default".to_owned());
        let top = node.pos.as_deref() == Some("t");
        let label_padding = if node.label.is_empty() { 0.0 } else { 8.0 };
        let half_padding = node.padding.as_f64().unwrap_or(0.0) / 2.0;
        // The shape around the icon: its width and height.
        let (w, h) = match handler {
            "iconSquare" | "iconRounded" => (size + half_padding * 2.0, size + half_padding * 2.0),
            // `max(iconWidth, iconHeight) * SQRT2 + padding * 2`, the icon's
            // content box (`getBBox()`).
            "iconCircle" => {
                let d = bbox.w.max(bbox.h) * std::f64::consts::SQRT_2 + 20.0 * 2.0;
                (d, d)
            }
            _ => (size, size),
        };
        let outer_w = w.max(bw);
        let outer_h = h + bh + label_padding;
        let shift = if top {
            bh / 2.0 + label_padding / 2.0
        } else {
            -bh / 2.0 - label_padding / 2.0
        };
        // `rc.rectangle` with roughness 0, a solid fill and no stroke:
        // the fill path only.
        let rect_path = |x: f64, y: f64, w: f64, h: f64| {
            format!(
                "M{} {} L{} {} L{} {} L{} {}",
                n(x),
                n(y),
                n(x + w),
                n(y),
                n(x + w),
                n(y + h),
                n(x),
                n(y + h)
            )
        };
        // `userNodeOverrides(node, {})` with roughness 0, a solid fill
        // and the fill colour as stroke (forms only).
        let form_paint = || -> Result<crate::svg::sketch::Paint> {
            let mut paint = self.rough_paint(node)?;
            paint.roughness = 0.0;
            paint.fill_style = crate::svg::sketch::FillStyle::Solid;
            paint.stroke = paint.fill.clone();
            Ok(paint)
        };
        // The fill and stroke paths of a form, as rough.js's `svg`
        // writes them; the stroke is the fill colour, and `none`
        // draws no stroke.
        let paths = |dom: &mut Dom, g: NodeId, fill: Option<&str>, stroke: &str| -> Result<()> {
            let paint = form_paint()?;
            if let Some(d) = fill {
                dom.append_with(g, "path", &[("d", d), ("stroke", "none"), ("stroke-width", "0"), ("fill", &paint.fill)]);
            }
            if paint.stroke != "none" {
                dom.append_with(
                    g,
                    "path",
                    &[
                        ("d", stroke),
                        ("stroke", &paint.stroke),
                        ("stroke-width", &n(paint.width)),
                        ("fill", "none"),
                        ("stroke-dasharray", &paint.dasharray()),
                    ],
                );
            }
            Ok(())
        };
        let fill_colour = form_paint()?.fill;
        let mut shape = Fragment::new();
        let translate = format!("translate(0,{})", n(shift));
        let hand_outer = if hand_drawn {
            // The handDrawn look keeps `userNodeOverrides`' roughness 0.7
            // and hachures: `rc.rectangle` (`icon`: no stroke, fill
            // `none`), `rc.path(createRoundedRectPathD(...))` or
            // `rc.circle` with the fill colour as stroke, then the outer
            // box, `rc.rectangle` with `fill: "transparent", stroke:
            // "none"`, whose hachure's box is the node's size.
            let mut paint = self.rough_paint(node)?;
            let mut unpainted = false;
            let (drawn, b) = match handler {
                "iconSquare" | "iconRounded" => {
                    let radius = if handler == "iconRounded" { 5.0 } else { 0.1 };
                    let d = rounded_rect_path(-w / 2.0, -h / 2.0, w, h, radius);
                    // The fill is also the stroke. `transparent` strokes the
                    // outline, unfilled; `none` makes `generator.path` draw
                    // nothing (an empty group without a box), though it
                    // still sketches the outline (its random numbers).
                    unpainted = paint.fill == "none";
                    paint.stroke = if unpainted { "#000".into() } else { paint.fill.clone() };
                    sketch_paths_weighted(crate::svg::sketch::Shape::Path(&d), &paint, 1.5)?
                }
                "iconCircle" => {
                    paint.stroke = paint.fill.clone();
                    sketch_paths_weighted(crate::svg::sketch::Shape::Circle([0.0, 0.0, w]), &paint, 1.5)?
                }
                _ => {
                    paint.stroke = "none".into();
                    paint.fill = "none".into();
                    let half = size / 2.0;
                    sketch_paths_weighted(crate::svg::sketch::Shape::Rectangle([-half, -half, size, size]), &paint, 1.5)?
                }
            };
            let g = shape.append(Fragment::ROOT, "g");
            if handler == "iconRounded" {
                shape.attr(g, "class", "icon-shape2");
            }
            shape.attr(g, "transform", translate.as_str());
            if !unpainted {
                super::super::rough::append_paths(&mut shape, g, &drawn, None);
                bounds.add(b.translated(0.0, shift));
            }
            paint.fill = "transparent".into();
            paint.stroke = "none".into();
            let (outer_paths, outer_box) = sketch_paths_weighted(
                crate::svg::sketch::Shape::Rectangle([-outer_w / 2.0, -outer_h / 2.0, outer_w, outer_h]),
                &paint,
                1.5,
            )?;
            bounds.add(outer_box);
            *rough_size = Some((outer_box.w, outer_box.h));
            Some(outer_paths)
        } else {
            match handler {
                "iconSquare" | "iconRounded" => {
                    let radius = if handler == "iconRounded" { 5.0 } else { 0.1 };
                    // `generator.path` fills only a fill other than
                    // `transparent` or `none`.
                    let filled = !matches!(fill_colour.as_str(), "none" | "transparent");
                    let stroke = rounded_rect_path(-w / 2.0, -h / 2.0, w, h, radius);
                    let fill = filled.then(|| stroke.clone());
                    let g = shape.append(Fragment::ROOT, "g");
                    if handler == "iconRounded" {
                        shape.attr(g, "class", "icon-shape2");
                    }
                    shape.attr(g, "transform", translate.as_str());
                    paths(&mut shape, g, fill.as_deref(), &stroke)?;
                }
                "iconCircle" => {
                    // `rc.circle` at roughness 0; `generator.ellipse` fills
                    // any truthy fill.
                    let d = super::super::rough::circle_path(w);
                    bounds.add(crate::svg::path::path_with_arcs(&d)?.translated(0.0, shift));
                    let g = shape.append_with(Fragment::ROOT, "g", &[("transform", &translate)]);
                    paths(&mut shape, g, Some(&d), &d)?;
                }
                _ => {
                    let g = shape.append_with(Fragment::ROOT, "g", &[("transform", &translate)]);
                    shape.append_with(
                        g,
                        "path",
                        &[
                            ("d", &rect_path(-size / 2.0, -size / 2.0, size, size)),
                            ("stroke", "none"),
                            ("stroke-width", "0"),
                            ("fill", "none"),
                        ],
                    );
                }
            }
            None
        };
        let outer = |dom: &mut Dom| {
            let g = dom.append(Fragment::ROOT, "g");
            if let Some(paths) = &hand_outer {
                super::super::rough::append_paths(dom, g, paths, None);
                return;
            }
            dom.append_with(
                g,
                "path",
                &[
                    ("d", &rect_path(-outer_w / 2.0, -outer_h / 2.0, outer_w, outer_h)),
                    ("stroke", "none"),
                    ("stroke-width", "0"),
                    ("fill", "transparent"),
                ],
            );
        };
        // The icon `<g>`'s `getBBox()` is the nested `<svg>` viewport.
        let icon_y = if top {
            bh / 2.0 + label_padding / 2.0 - size / 2.0
        } else {
            -bh / 2.0 - label_padding / 2.0 - size / 2.0
        };
        let color = style_map(node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten()))
            .into_iter()
            .find(|(k, _)| k == "stroke")
            .and_then(|(_, v)| v)
            .map_or_else(
                || {
                    self.config["themeVariables"]["nodeBorder"]
                        .as_str()
                        .map(str::to_owned)
                        .context("themeVariables.nodeBorder")
                },
                Ok,
            )?;
        // `translate(-iconWidth / 2 - iconX, centre - iconHeight / 2 - iconY)`.
        let icon_x = -bbox.w / 2.0 - bbox.x;
        let icon_top = icon_y + size / 2.0 - bbox.h / 2.0 - bbox.y;
        let icon = |dom: &mut Dom| {
            let g = dom.append_with(
                Fragment::ROOT,
                "g",
                &[
                    ("transform", &format!("translate({},{})", n(icon_x), n(icon_top))),
                    ("style", &format!("color: {color};")),
                ],
            );
            let inner = dom.append(g, "g");
            append_icon_svg(dom, inner, "48", svg);
        };
        // `iconCircle` appends the icon before inserting the outer box.
        let mut after = Fragment::new();
        if handler == "iconCircle" {
            icon(&mut after);
            outer(&mut after);
        } else {
            outer(&mut after);
            icon(&mut after);
        }
        let (lx, _) = label_origin(label);
        let t = (-bw / 2.0 - lx, if top { -outer_h / 2.0 } else { outer_h / 2.0 - bh });
        *label_tight = true;
        *label_translate = Some(t);
        bounds.label_at(label, t.0, t.1);
        if !hand_drawn {
            bounds.rect(-w / 2.0, -h / 2.0 + shift, w, h);
            bounds.rect(-outer_w / 2.0, -outer_h / 2.0, outer_w, outer_h);
        }
        bounds.rect(icon_x + bbox.x, icon_top + bbox.y, bbox.w, bbox.h);
        let painted = Painted::Split { before: shape, after };
        let outline = if node.label.is_empty() || handler == "iconCircle" {
            Outline::Rect
        } else {
            // `node.intersect` with `nodeHeight` the laid-out height
            // (the outer box here), positions relative to the node.
            let nh = rough_size.map_or(outer_h, |(_, h)| h);
            let half = bw / 2.0;
            let points = if top {
                vec![
                    (-half, -nh / 2.0),
                    (half, -nh / 2.0),
                    (half, -nh / 2.0 + bh + label_padding),
                    (w / 2.0, -nh / 2.0 + bh + label_padding),
                    (w / 2.0, nh / 2.0),
                    (-w / 2.0, nh / 2.0),
                    (-w / 2.0, -nh / 2.0 + bh + label_padding),
                    (-half, -nh / 2.0 + bh + label_padding),
                ]
            } else {
                vec![
                    (-w / 2.0, -nh / 2.0),
                    (w / 2.0, -nh / 2.0),
                    (w / 2.0, -nh / 2.0 + h),
                    (half, -nh / 2.0 + h),
                    // Upstream's `bbox.width / 2 / 2`.
                    (half / 2.0, nh / 2.0),
                    (-half, nh / 2.0),
                    (-half, -nh / 2.0 + h),
                    (-w / 2.0, -nh / 2.0 + h),
                ]
            };
            Outline::Polygon(points)
        };
        Ok((outline, painted))
    }
}

/// `getIconSVG`'s `<svg>` (Iconify's `iconToHTML`) `size` pixels square,
/// appended to `parent`: a registered icon's body (`width`, `height`, the
/// pack's markup, inserted as written), else Mermaid's `unknownIcon`.
pub(crate) fn append_icon_svg(dom: &mut Dom, parent: NodeId, size: &str, registered: Option<(u32, u32, &str)>) {
    let view_box = match registered {
        Some((w, h, _)) => format!("0 0 {w} {h}"),
        None => "0 0 80 80".to_owned(),
    };
    let svg = dom.append_with(
        parent,
        "svg",
        &[
            ("xmlns", "http://www.w3.org/2000/svg"),
            ("width", size),
            ("height", size),
            ("viewBox", &view_box),
        ],
    );
    if let Some((_, _, body)) = registered {
        // The pack's markup as Mermaid inserts it (`innerHTML`): its
        // spelling (self-closing tags included) is kept.
        dom.append_raw(svg, body.to_owned());
        return;
    }
    let g = dom.append(svg, "g");
    dom.append_with(
        g,
        "rect",
        &[("width", "80"), ("height", "80"), ("style", "fill: #087ebf; stroke-width: 0px;")],
    );
    let text = dom.append_with(
        g,
        "text",
        &[
            ("transform", "translate(21.16 64.67)"),
            ("style", "fill: #fff; font-family: ArialMT, Arial; font-size: 67.75px;"),
        ],
    );
    let tspan = dom.append_with(text, "tspan", &[("x", "0"), ("y", "0")]);
    dom.append_text(tspan, "?");
}

//! Icon shapes and collapsed groups.
use super::super::geometry::{label_origin, rounded_rect_path};
use super::super::style::{style_map, styles_to_strings};
use super::super::{Measure, Outline, Painted};
use super::{ShapeInput, ShapeState};
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::common::number as n;
use anyhow::{Context, Result};
use serde_json::Value;

impl Measure<'_> {
    /// `collapsedGroup`.
    pub(super) fn collapsed_group(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, label, bw, bh, .. } = *input;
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
        let pad = node.padding(8.0);
        let w = f64::max(bw + pad * 2.0, 80.0);
        let h = bh + SEPARATOR_GAP + INDICATOR_ROW + pad * 2.0;
        let (x, y) = (-w / 2.0, -h / 2.0);
        let shift = -(SEPARATOR_GAP + INDICATOR_ROW) / 2.0;
        let t = (-bw / 2.0, -bh / 2.0 + shift);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let (_, node_styles) = styles_to_strings(node);
        let mut before = Fragment::new();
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
        // `getIconSVG`: the registered pack's icon, else the built-in unknown icon.
        let icon = node.icon.as_deref().context("icon shapes without an icon are not implemented")?;
        let size = super::super::icon_size(node);
        // The icon markup (Iconify's `iconToHTML` at `size` px) and its
        // `getBBox()`: the content's box inside the viewport (the unknown
        // icon fills it).
        let registered = match icon.split_once(':') {
            Some((prefix, name)) => self.icons.registered(prefix, name, size),
            None => None,
        };
        let (svg, bbox) = match registered {
            Some((svg, bbox)) => (Some(svg), bbox),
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
        let half_padding = node.padding(0.0) / 2.0;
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
        let form_paint = || -> Result<super::super::rough::Paint> {
            let mut paint = self.rough_paint(node)?;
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
        let outer = |dom: &mut Dom| {
            let g = dom.append(Fragment::ROOT, "g");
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
            append_icon_svg(dom, inner, &n(size), svg);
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
        bounds.rect(-w / 2.0, -h / 2.0 + shift, w, h);
        bounds.rect(-outer_w / 2.0, -outer_h / 2.0, outer_w, outer_h);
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

impl Measure<'_> {
    /// `imageSquare` (`@{ img: … }`): the image above or below its label,
    /// Mermaid 12's geometry at Mermaid 13's image size
    /// ([`super::super::image_size`]: zonks never fetches the image). The
    /// source passes Mermaid 13's `checkImageUrl` rules
    /// ([`crate::text::sanitize::checked_image_source`]); a refused one
    /// keeps its box, empty. `constraint: on` keeps the image's aspect
    /// inside the box (Mermaid 13's `xMidYMid meet`).
    pub(super) fn image_square(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, label, bw, bh, .. } = *input;
        let ShapeState {
            bounds,
            label_translate,
            label_tight,
            group_class,
            rough_size,
            ..
        } = state;
        let (iw, ih) = super::super::image_size(node);
        *group_class = Some("image-shape default".to_owned());
        let top = node.pos.as_deref() == Some("t");
        let label_padding = if node.label.is_empty() { 0.0 } else { 8.0 };
        let outer_w = iw.max(bw);
        let outer_h = ih + bh + label_padding;
        let mut after = Fragment::new();
        let g = after.append(Fragment::ROOT, "g");
        after.append_with(
            g,
            "path",
            &[
                (
                    "d",
                    &format!(
                        "M{x0} {y0} L{x1} {y0} L{x1} {y1} L{x0} {y1}",
                        x0 = n(-outer_w / 2.0),
                        y0 = n(-outer_h / 2.0),
                        x1 = n(outer_w / 2.0),
                        y1 = n(outer_h / 2.0)
                    ),
                ),
                ("stroke", "none"),
                ("stroke-width", "0"),
                ("fill", "transparent"),
            ],
        );
        let image_top = if top { outer_h / 2.0 - ih } else { -outer_h / 2.0 };
        if let Some(href) = node.img.as_deref().and_then(crate::text::sanitize::checked_image_source) {
            let aspect = if node.constraint.as_deref() == Some("on") {
                "xMidYMid meet"
            } else {
                "none"
            };
            after.append_with(
                Fragment::ROOT,
                "image",
                &[
                    ("href", &href),
                    ("width", &n(iw)),
                    ("height", &n(ih)),
                    ("preserveAspectRatio", aspect),
                    ("transform", &format!("translate({},{})", n(-iw / 2.0), n(image_top))),
                ],
            );
        }
        let (lx, _) = label_origin(label);
        let t = (-bw / 2.0 - lx, if top { -outer_h / 2.0 } else { outer_h / 2.0 - bh });
        *label_tight = true;
        *label_translate = Some(t);
        bounds.label_at(label, t.0, t.1);
        bounds.rect(-iw / 2.0, image_top, iw, ih);
        bounds.rect(-outer_w / 2.0, -outer_h / 2.0, outer_w, outer_h);
        let painted = Painted::Split {
            before: Fragment::new(),
            after,
        };
        let outline = if node.label.is_empty() {
            Outline::Rect
        } else {
            // `node.intersect`: the image and the label's band.
            let nh = rough_size.map_or(outer_h, |(_, h)| h);
            let half = bw / 2.0;
            let band = -nh / 2.0 + if top { bh + label_padding } else { ih };
            let points = if top {
                vec![
                    (-half, -nh / 2.0),
                    (half, -nh / 2.0),
                    (half, band),
                    (iw / 2.0, band),
                    (iw / 2.0, nh / 2.0),
                    (-iw / 2.0, nh / 2.0),
                    (-iw / 2.0, band),
                    (-half, band),
                ]
            } else {
                vec![
                    (-iw / 2.0, -nh / 2.0),
                    (iw / 2.0, -nh / 2.0),
                    (iw / 2.0, band),
                    (half, band),
                    (half, nh / 2.0),
                    (-half, nh / 2.0),
                    (-half, band),
                    (-iw / 2.0, band),
                ]
            };
            Outline::Polygon(points)
        };
        Ok((outline, painted))
    }
}

/// `getIconSVG`'s `<svg>` (Iconify's `iconToHTML`) `size` pixels square,
/// appended to `parent`: a registered icon's body (its `viewBox`, the
/// pack's markup, inserted as written), else the built-in unknown icon.
pub(crate) fn append_icon_svg(dom: &mut Dom, parent: NodeId, size: &str, registered: Option<crate::engine::RegisteredSvg<'_>>) {
    let view_box = match registered {
        Some(crate::engine::RegisteredSvg {
            view_box: (left, top, w, h), ..
        }) => format!("{left} {top} {w} {h}"),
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
    if let Some(crate::engine::RegisteredSvg { body, .. }) = registered {
        // The pack's markup as Mermaid inserts it (`innerHTML`): its
        // spelling (self-closing tags included) is kept.
        dom.append_raw(svg, body.to_owned());
        return;
    }
    dom.append_raw(svg, crate::icons::builtin::builtin_icon("unknown"));
}

//! Mindmap node shapes: circles, clouds, bangs and the default node.
use super::super::rough::{sketch, sketched};
use super::super::style::{css_style, styles_to_strings};
use super::super::{Measure, Outline, Painted};
use super::{ShapeInput, ShapeState};
use crate::output::dom::Fragment;
use crate::svg::common::number as n;
use anyhow::{Context, Result};

impl Measure<'_> {
    /// `mindmapCircle`.
    pub(super) fn mindmap_circle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            bw,
            bh,
            padding,
            neo,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        // `circle(parent, node, {padding: node.padding ?? 0})`.
        let label_radius = (bw * bw + bh * bh).sqrt() / 2.0;
        let radius = label_radius + if neo { 16.0 } else { padding };
        let painted = if hand_drawn {
            // `rc.circle(0, 0, radius * 2)`: class and `cssStyles`.
            let (svg, own) = sketch(crate::svg::sketch::Shape::Circle([0.0, 0.0, radius * 2.0]), &self.rough_paint(node)?)?;
            bounds.add(own);
            *rough_size = Some((own.w, own.h));
            Painted::Sketch {
                svg: sketched(&svg, &[("class", Some("basic label-container")), ("style", css_style(node).as_deref())]),
            }
        } else {
            bounds.rect(-radius, -radius, 2.0 * radius, 2.0 * radius);
            Painted::Circle { r: radius }
        };
        Ok((Outline::Circle(radius), painted))
    }

    /// `cloud | bang`.
    pub(super) fn cloud_or_bang(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            handler,
            label,
            bw,
            bh,
            padding,
            hand_drawn,
            ..
        } = *input;
        let ShapeState {
            bounds,
            rough_size,
            label_translate,
            ..
        } = state;
        let half = padding / 2.0;
        let (d, w, h) = if handler == "cloud" {
            let w = bw + 2.0 * half;
            let h = bh + 2.0 * half;
            let (r1, r2, r3, r4) = (0.15 * w, 0.25 * w, 0.35 * w, 0.2 * w);
            let d = format!(
                "M0 0 \n    a{r1},{r1} 0 0,1 {},{}\n    a{r3},{r3} 1 0,1 {},{}\n    a{r2},{r2} 1 0,1 {},{}\n\n    a{r1},{r1} 1 0,1 {},{}\n    a{r4},{r4} 1 0,1 {},{}\n\n    a{r2},{r1} 1 0,1 {},{}\n    a{r3},{r3} 1 0,1 {},0\n    a{r1},{r1} 1 0,1 {},{}\n\n    a{r1},{r1} 1 0,1 {},{}\n    a{r4},{r4} 1 0,1 {},{}\n  H0 V0 Z",
                n(w * 0.25),
                n(-w * 0.1),
                n(w * 0.4),
                n(-w * 0.1),
                n(w * 0.35),
                n(w * 0.2),
                n(w * 0.15),
                n(h * 0.35),
                n(-w * 0.15),
                n(h * 0.65),
                n(-w * 0.25),
                n(w * 0.15),
                n(-w * 0.5),
                n(-w * 0.25),
                n(-w * 0.15),
                n(-w * 0.1),
                n(-h * 0.35),
                n(w * 0.1),
                n(-h * 0.65),
                r1 = n(r1),
                r2 = n(r2),
                r3 = n(r3),
                r4 = n(r4),
            );
            (d, w, h)
        } else {
            let w0 = bw + 10.0 * half;
            let h0 = bh + 8.0 * half;
            let r2 = 0.15 * w0;
            let w = w0.max(bw + 20.0);
            let h = h0.max(bh + 20.0);
            let r8 = r2 * 0.8;
            let d = format!(
                "M0 0 \n    a{r2},{r2} 1 0,0 {},{}\n    a{r2},{r2} 1 0,0 {},0\n    a{r2},{r2} 1 0,0 {},0\n    a{r2},{r2} 1 0,0 {},{}\n\n    a{r2},{r2} 1 0,0 {},{}\n    a{r8},{r8} 1 0,0 0,{}\n    a{r2},{r2} 1 0,0 {},{}\n\n    a{r2},{r2} 1 0,0 {},{}\n    a{r2},{r2} 1 0,0 {},0\n    a{r2},{r2} 1 0,0 {},0\n    a{r2},{r2} 1 0,0 {},{}\n\n    a{r2},{r2} 1 0,0 {},{}\n    a{r8},{r8} 1 0,0 0,{}\n    a{r2},{r2} 1 0,0 {},{}\n  H0 V0 Z",
                n(w * 0.25),
                n(-h * 0.1),
                n(w * 0.25),
                n(w * 0.25),
                n(w * 0.25),
                n(h * 0.1),
                n(w * 0.15),
                n(h * 0.33),
                n(h * 0.34),
                n(-w * 0.15),
                n(h * 0.33),
                n(-w * 0.25),
                n(h * 0.15),
                n(-w * 0.25),
                n(-w * 0.25),
                n(-w * 0.25),
                n(-h * 0.15),
                n(-w * 0.1),
                n(-h * 0.33),
                n(-h * 0.34),
                n(w * 0.1),
                n(-h * 0.33),
                r2 = n(r2),
                r8 = n(r8),
            );
            (d, w, h)
        };
        let (tx, ty) = (-w / 2.0, -h / 2.0);
        if hand_drawn {
            // `rc.path(path)`: class, `cssStyles`, then the transform.
            let (svg, own) = sketch(crate::svg::sketch::Shape::Path(&d), &self.rough_paint(node)?)?;
            bounds.add(own.translated(tx, ty));
            *rough_size = Some((own.w, own.h));
            // `translate(-bbox.width / 2, -bbox.height / 2)`, for SVG
            // labels too.
            let t = (-bw / 2.0, -bh / 2.0);
            bounds.label_at(label, t.0, t.1);
            *label_translate = Some(t);
            let painted = Painted::Sketch {
                svg: sketched(
                    &svg,
                    &[
                        ("class", Some("basic label-container")),
                        ("style", css_style(node).as_deref()),
                        ("transform", Some(&format!("translate({}, {})", n(tx), n(ty)))),
                    ],
                ),
            };
            return Ok((Outline::Rect, painted));
        }
        let shape = crate::svg::path::bounding_box(&d).translated(tx, ty);
        bounds.add(shape);
        *rough_size = Some((shape.w, shape.h));
        let painted = Painted::ShapePath {
            d,
            transform: format!("translate({}, {})", n(tx), n(ty)),
        };
        Ok((Outline::Rect, painted))
    }

    /// `defaultMindmapNode`.
    pub(super) fn default_mindmap_node(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node, bw, bh, padding, neo, ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let half = padding / 2.0;
        let w = bw + 8.0 * half;
        let h = bh + 2.0 * half;
        let rd = 5.0;
        let d = if neo {
            format!(
                "\n    M{} {}\n    v{}\n    q0,-{rd} {rd},-{rd}\n    h{}\n    q{rd},0 {rd},{rd}\n    v{}\n    H{}\n    Z\n  ",
                n(-w / 2.0),
                n(h / 2.0 - rd),
                n(-h + 2.0 * rd),
                n(w - 2.0 * rd),
                n(h - rd),
                n(-w / 2.0),
                rd = n(rd),
            )
        } else {
            format!(
                "\n    M{} {}\n    v{}\n    q0,-{rd} {rd},-{rd}\n    h{}\n    q{rd},0 {rd},{rd}\n    v{}\n    q0,{rd} {},{rd}\n    h{}\n    q{},0 {},{}\n    Z\n  ",
                n(-w / 2.0),
                n(h / 2.0 - rd),
                n(-h + 2.0 * rd),
                n(w - 2.0 * rd),
                n(h - 2.0 * rd),
                n(-rd),
                n(-(w - 2.0 * rd)),
                n(-rd),
                n(-rd),
                n(-rd),
                rd = n(rd),
            )
        };
        let shape = crate::svg::path::bounding_box(&d);
        bounds.add(shape);
        bounds.rect(-w / 2.0, h / 2.0, w, 0.0);
        *rough_size = Some((shape.w, shape.h));
        let trimmed = d.trim_matches(crate::parse::js_space);
        let (_, node_styles) = styles_to_strings(node);
        let mut before = Fragment::new();
        before.append_with(
            Fragment::ROOT,
            "path",
            &[
                ("id", &format!("{}-bkg", crate::diagrams::graph::measure::DOM_ID)),
                ("class", &format!("node-bkg node-{}", node.node_type.context("mindmap node type")?)),
                ("style", &node_styles),
                ("d", trimmed),
            ],
        );
        before.append_with(
            Fragment::ROOT,
            "line",
            &[
                ("class", "node-line-"),
                ("x1", &n(-w / 2.0)),
                ("y1", &n(h / 2.0)),
                ("x2", &n(w / 2.0)),
                ("y2", &n(h / 2.0)),
            ],
        );
        let painted = Painted::Split {
            before,
            after: Fragment::new(),
        };
        Ok((Outline::Rect, painted))
    }
}

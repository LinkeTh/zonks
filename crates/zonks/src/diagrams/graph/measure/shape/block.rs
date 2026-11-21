//! Block diagram and C4 shapes: person, composite blocks and block arrows.
use super::super::geometry::{block_arrow_points, circle_points_n, label_origin, rounded_rect_path};
use super::super::rough::{sketch, sketch_into};
use super::super::style::css_style;
use super::super::{Measure, Outline, Painted, Rect};
use super::{ShapeInput, ShapeState};
use crate::config::js::number_truthy;
use crate::output::dom::Fragment;
use anyhow::{Context, Result, ensure};

impl Measure<'_> {
    /// `person`.
    pub(super) fn person(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            label,
            bw,
            bh,
            pw,
            ph,
            padding,
            hand_drawn,
            ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        // `node.padding ?? 20`: the C4 adapter always sets it.
        let pad = padding;
        let w = (bw + pad * 2.0).max(pw).max(100.0);
        let head = (w * 0.23).clamp(16.0, 56.0);
        let overlap = head * 0.27;
        let body_h = (bh + pad * 2.0).max(if number_truthy(ph) { ph - (2.0 * head - overlap) } else { 0.0 });
        let body_r = (w * 0.177).min(body_h * 0.45);
        let total = body_h + 2.0 * head - overlap;
        let top = -total / 2.0;
        let body_top = top + 2.0 * head - overlap;
        let painted = if hand_drawn {
            // `rc.path(createRoundedRectPathD(..))` for the body and
            // `rc.circle` for the head, each in its own group (body first)
            // inside the `basic label-container` group, which takes
            // `cssStyles`; its `getBBox()` is the node's size.
            use crate::svg::sketch::Shape;
            let paint = self.rough_paint(node)?;
            let d = rounded_rect_path(-w / 2.0, body_top, w, body_h, body_r);
            let (body, body_box) = sketch(Shape::Path(&d), &paint)?;
            let (head_paths, head_box) = sketch(Shape::Circle([0.0, top + head, head * 2.0]), &paint)?;
            let own = crate::svg::path::union(body_box, head_box);
            bounds.add(own);
            *rough_size = Some((own.w, own.h));
            let mut svg = Fragment::new();
            let group = svg.append_with(Fragment::ROOT, "g", &[("class", "basic label-container")]);
            if let Some(style) = css_style(node) {
                svg.attr(group, "style", style);
            }
            sketch_into(&mut svg, group, &body, &[], None);
            sketch_into(&mut svg, group, &head_paths, &[], None);
            Painted::Sketch { svg }
        } else {
            bounds.rect(-w / 2.0, body_top, w, body_h);
            // A circle's box from its attributes.
            let (cy, r) = (top + head, head);
            bounds.add(Rect {
                x: -r,
                y: cy - r,
                w: r * 2.0,
                h: r * 2.0,
            });
            Painted::Person {
                rect: (-w / 2.0, body_top, w, body_h, body_r),
                head: (top + head, head),
            }
        };
        // The label centred on the body.
        let (lx, ly) = label_origin(label);
        let body_cy = body_top + body_h / 2.0;
        let t = (-(bw / 2.0) - lx, body_cy - bh / 2.0 - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        // The head's exposed arc joined to the body's rounded corners.
        let head_cy = top + head;
        let phi = zonks_num::math::asin(((body_top - head_cy) / head).min(1.0)) * 180.0 / std::f64::consts::PI;
        let mut outline = circle_points_n(0.0, -head_cy, head, 24, 180.0 + phi, -phi);
        outline.extend(circle_points_n(-(-w / 2.0 + body_r), -(body_top + body_r), body_r, 12, 90.0, 0.0));
        outline.extend(circle_points_n(-(-w / 2.0 + body_r), -(total / 2.0 - body_r), body_r, 12, 360.0, 270.0));
        outline.extend(circle_points_n(-(w / 2.0 - body_r), -(total / 2.0 - body_r), body_r, 12, 270.0, 180.0));
        outline.extend(circle_points_n(-(w / 2.0 - body_r), -(body_top + body_r), body_r, 12, 180.0, 90.0));
        Ok((Outline::Polygon(outline), painted))
    }

    /// `composite`.
    pub(super) fn composite(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            preset,
            bw,
            bh,
            pw,
            ph,
            padding,
            ..
        } = *input;
        let ShapeState { bounds, group_class, .. } = state;
        let p = preset.context("composite blocks need the block renderer")?;
        let half = padding / 2.0;
        let (w, h) = if p.positioned { (pw, ph) } else { (bw + padding, bh + padding) };
        let (x, y) = if p.positioned {
            (-w / 2.0, -h / 2.0)
        } else {
            (-bw / 2.0 - half, -bh / 2.0 - half)
        };
        bounds.rect(x, y, w, h);
        ensure!(x == -w / 2.0 && y == -h / 2.0, "composite blocks off their centre are not implemented");
        // `['node', cssClasses, class].filter(Boolean)`: the block
        // renderer gives both the same classes.
        *group_class = Some(
            ["node", node.css_classes.as_str(), node.css_classes.as_str()]
                .into_iter()
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
        );
        let painted = Painted::Rect {
            w,
            h,
            rx: node.rx,
            dash: None,
            class: "basic cluster composite label-container",
        };
        Ok((Outline::Rect, painted))
    }

    /// `block_arrow`.
    pub(super) fn block_arrow(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            preset, bw, bh, pw, padding, ..
        } = *input;
        let ShapeState { bounds, .. } = state;
        let p = preset.context("block arrows need the block renderer")?;
        let height = bh + 2.0 * padding;
        let midpoint = height / 2.0;
        let natural = bw + 2.0 * midpoint + padding;
        let spanning = p.positioned && p.width_in_columns > 1 && pw > natural;
        let width = if spanning { pw } else { natural };
        let points = block_arrow_points(&p.directions, bh, padding, width);
        // A single point: edges would serialize the node object.
        ensure!(points.len() > 1, "block arrows without a known direction are not implemented");
        let translate = (-width / 2.0, height / 2.0);
        bounds.polygon(&points, translate.0, translate.1);
        let painted = Painted::BlockArrow {
            points: points.clone(),
            translate,
            style: p.style.clone(),
        };
        Ok((Outline::Polygon(points), painted))
    }
}

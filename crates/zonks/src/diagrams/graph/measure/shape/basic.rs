//! Classic flowchart shapes: rectangles, diamonds, hexagons, parallelograms
//! and trapezoids, subroutines, cylinders, circles, stadiums and
//! `rect_left_inv_arrow`.
use super::super::geometry::{circle_points, label_origin, stadium_dimensions};
use super::super::rough::{RoughKind, outer, outer_group, outer_group_at};
use super::super::{Measure, Outline, Painted};
use super::{FRAME_WIDTH, ShapeInput, ShapeState};
use crate::config::js::number_truthy;
use crate::svg::common::number as n;
use anyhow::Result;
use serde_json::Value;

impl Measure<'_> {
    /// `squareRect | roundedRect`.
    pub(super) fn rect(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            handler,
            bw,
            bh,
            pw,
            ph,
            padding,
            ..
        } = *input;
        let ShapeState { bounds, .. } = state;
        let (px, py) = if handler == "squareRect" { (16.0, 12.0) } else { (padding, padding) };
        // `Math.max(bbox + padding, node?.width || 0)`.
        let (w, h) = ((bw + px * 2.0).max(pw), (bh + py * 2.0).max(ph));
        let rx = if handler == "roundedRect" {
            match self.config.pointer("/themeVariables/radius") {
                Some(Value::Number(r)) => r.as_f64().filter(|r| *r != 0.0 && !r.is_nan()),
                // Absent or not a number: the default.
                _ => Some(5.0),
            }
        } else {
            // `rx`/`ry` of the node (`handleUndefinedAttr`).
            node.rx
        };
        bounds.rect(-w / 2.0, -h / 2.0, w, h);
        let painted = Painted::Rect {
            w,
            h,
            rx,
            dash: None,
            class: "basic label-container",
        };
        Ok((Outline::Rect, painted))
    }

    /// `question`.
    pub(super) fn question(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, .. } = *input;
        let ShapeState { bounds, .. } = state;
        let s = bw + padding + bh + padding;
        let points = [(s / 2.0, 0.0), (s, -s / 2.0), (s / 2.0, -s), (0.0, -s / 2.0)];
        let (tx, ty) = (-s / 2.0 + 0.5, s / 2.0);
        bounds.polygon(&points, tx, ty);
        let painted = Painted::Polygon {
            points: points.to_vec(),
            translate: (tx, ty),
            spaced: true,
        };
        Ok((Outline::Question, painted))
    }

    /// `hexagon`.
    pub(super) fn hexagon(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, pw, ph, .. } = *input;
        let ShapeState { bounds, .. } = state;
        let f = 3.5;
        let (px, py) = (70.0, 32.0);
        // `(node?.height ? node?.height : bbox.height)`.
        let h = (if number_truthy(ph) { ph } else { bh }) + px;
        let m = h / f;
        let w = (if number_truthy(pw) { pw } else { bw }) + 2.0 * m + py;
        let points = [(m, 0.0), (w - m, 0.0), (w, -h / 2.0), (w - m, -h), (m, -h), (0.0, -h / 2.0)];
        bounds.polygon(&points, -w / 2.0, h / 2.0);
        let painted = Painted::Polygon {
            points: points.to_vec(),
            translate: (-w / 2.0, h / 2.0),
            spaced: false,
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `lean_right | lean_left | trapezoid | inv_trapezoid`.
    pub(super) fn lean_or_trapezoid(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            handler,
            bw,
            bh,
            pw,
            ph,
            padding,
            ..
        } = *input;
        let ShapeState { bounds, .. } = state;
        let px = padding * 2.0;
        let doubled = if handler == "inv_trapezoid" { 2.0 } else { 1.0 };
        let h = (bh + padding * doubled).max(ph);
        let w = (bw + px * doubled).max(pw - h);
        let d = 3.0 * h / 6.0;
        let points = match handler {
            "lean_right" => [(-d, 0.0), (w, 0.0), (w + d, -h), (0.0, -h)],
            "lean_left" => [(0.0, 0.0), (w + d, 0.0), (w, -h), (-d, -h)],
            "trapezoid" => [(-d, 0.0), (w + d, 0.0), (w, -h), (0.0, -h)],
            _ => [(0.0, 0.0), (w, 0.0), (w + d, -h), (-d, -h)],
        };
        bounds.polygon(&points, -w / 2.0, h / 2.0);
        let painted = Painted::Polygon {
            points: points.to_vec(),
            translate: (-w / 2.0, h / 2.0),
            spaced: false,
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `subroutine`.
    pub(super) fn subroutine(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, pw, ph, .. } = *input;
        let ShapeState { bounds, .. } = state;
        let (px, py) = (28.0, 12.0);
        let total = (bw + 2.0 * FRAME_WIDTH + px).max(pw);
        let (w, h) = (total - 2.0 * FRAME_WIDTH, (bh + py).max(ph));
        let points = [
            (0.0, 0.0),
            (w, 0.0),
            (w, -h),
            (0.0, -h),
            (0.0, 0.0),
            (-8.0, 0.0),
            (w + 8.0, 0.0),
            (w + 8.0, -h),
            (-8.0, -h),
            (-8.0, 0.0),
        ];
        bounds.polygon(&points, -w / 2.0, h / 2.0);
        let painted = Painted::Polygon {
            points: points.to_vec(),
            translate: (-w / 2.0, h / 2.0),
            spaced: false,
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `cylinder`.
    pub(super) fn cylinder(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            label,
            bw,
            bh,
            pw,
            ph,
            padding,
            ..
        } = *input;
        let ShapeState { bounds, label_translate, .. } = state;
        let pad = 24.0;
        let w = bw.max(pw) + pad;
        let rx = w / 2.0;
        let ry = rx / (2.5 + w / 50.0);
        let h = bh.max(ph) + pad + ry;
        // createCylinderPathD(0, 0, w, h, rx, ry)
        let d = format!(
            "M0,{ry} a{rx},{ry} 0,0,0 {w},0 a{rx},{ry} 0,0,0 {mw},0 l0,{h} a{rx},{ry} 0,0,0 {w},0 l0,{mh}",
            ry = n(ry),
            rx = n(rx),
            w = n(w),
            mw = n(-w),
            h = n(h),
            mh = n(-h)
        );
        let (tx, ty) = (-w / 2.0, -(h / 2.0 + ry));
        bounds.path(&d, tx, ty);
        let painted = Painted::Path {
            d: d.clone(),
            transform: format!("translate({}, {})", n(tx), n(ty)),
        };
        // translate(-w/2 - (bbox.x - left), -h/2 + padding/1.5 - (bbox.y - top))
        let (x, y) = label_origin(label);
        bounds.label_at(label, -(bw / 2.0) - x, -(bh / 2.0) + padding / 1.5 - y);
        *label_translate = Some((-(bw / 2.0) - x, -(bh / 2.0) + padding / 1.5 - y));
        Ok((Outline::Cylinder { rx, ry }, painted))
    }

    /// `circle | doublecircle`.
    pub(super) fn circle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { handler, bw, bh, pw, .. } = *input;
        let ShapeState { bounds, .. } = state;
        let label_radius = (bw * bw + bh * bh).sqrt() / 2.0;
        // doublecircle: innerRadius = (node.width ? node.width / 2 :
        // labelRadius) + labelPadding, outerRadius = innerRadius + gap
        // (in that order); circle ignores a set size.
        let inner = if number_truthy(pw) { pw / 2.0 } else { label_radius } + 16.0;
        let radius = if handler == "circle" { label_radius + 16.0 } else { inner + 12.0 };
        bounds.rect(-radius, -radius, 2.0 * radius, 2.0 * radius);
        let painted = if handler == "circle" {
            Painted::Circle { r: radius }
        } else {
            Painted::DoubleCircle { outer: radius, inner }
        };
        Ok((Outline::Circle(radius), painted))
    }

    /// `ellipse` (`A(-text-)`): Mermaid 12.4.1 parses it and fails with
    /// `No such shape: ellipse`; Mermaid 13 draws an ellipse of the label
    /// size times 1.3 by 1.2 plus the padding on each side
    /// (`shared/src/shapes/extended.ts`), here as a 64-corner polygon.
    pub(super) fn ellipse(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, .. } = *input;
        let ShapeState { bounds, .. } = state;
        let (rx, ry) = ((bw * 1.3 + 2.0 * padding) / 2.0, (bh * 1.2 + padding) / 2.0);
        let points: Vec<(f64, f64)> = (0..64)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 64.0;
                (rx * zonks_num::math::cos(a), ry * zonks_num::math::sin(a))
            })
            .collect();
        bounds.polygon(&points, 0.0, 0.0);
        let painted = Painted::Rough {
            paths: outer(vec![points.clone()]),
            group: outer_group(),
            kind: RoughKind::Path,
            colors: None,
        };
        Ok((Outline::Polygon(points), painted))
    }

    /// `stadium`.
    pub(super) fn stadium(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, .. } = *input;
        let ShapeState { bounds, .. } = state;
        let (px, py) = (40.0, 24.0);
        let (w, h) = stadium_dimensions(bw, bh, px, py);
        let r = h / 2.0;
        let mut points = vec![(-w / 2.0 + r, -h / 2.0), (w / 2.0 - r, -h / 2.0)];
        points.extend(circle_points(-w / 2.0 + r, 0.0, r, 90.0, 270.0));
        points.push((w / 2.0 - r, h / 2.0));
        points.extend(circle_points(w / 2.0 - r, 0.0, r, 270.0, 450.0));
        bounds.polygon(&points, 0.0, 0.0);
        let painted = Painted::Rough {
            paths: outer(vec![points.clone()]),
            group: outer_group(),
            kind: RoughKind::Path,
            colors: None,
        };
        Ok((Outline::Polygon(points), painted))
    }

    /// `rect_left_inv_arrow`.
    pub(super) fn rect_left_inv_arrow(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { label, bw, bh, pw, ph, .. } = *input;
        let ShapeState { bounds, label_translate, .. } = state;
        let (px, py) = (21.0, 12.0);
        let label_width = bw + px * 2.0;
        let h = (bh + py * 2.0).max(ph);
        let w = label_width.max(pw - h / 4.0);
        let (x, y) = (-w / 2.0, -h / 2.0);
        let notch = y / 2.0;
        let points = [(x + notch, y), (x, 0.0), (x + notch, -y), (-x, -y), (-x, y)];
        bounds.polygon(&points, -notch / 2.0, 0.0);
        // translate(-notch/2 - w/2 - (bbox.x - (bbox.left ?? 0)),
        // -h/2 - (bbox.y - (bbox.top ?? 0))): HTML boxes have
        // `left`/`top`, SVG boxes do not.
        let (x, y) = label_origin(label);
        bounds.label_at(label, -notch / 2.0 - bw / 2.0 - x, -(bh / 2.0) - y);
        *label_translate = Some((-notch / 2.0 - bw / 2.0 - x, -(bh / 2.0) - y));
        let painted = Painted::Rough {
            paths: outer(vec![points.to_vec()]),
            group: outer_group_at(format!("translate({},0)", n(-notch / 2.0))),
            kind: RoughKind::Path,
            colors: None,
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }
}

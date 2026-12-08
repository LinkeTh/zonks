//! Extended (`@{ shape: ... }`) shapes outlined by polygons, cylinders and
//! rounded sides.
use super::super::geometry::{arc_points, circle_points_n, label_origin, point_size};
use super::super::rough::{RoughDrawing, RoughKind, outer, outer_group, outer_group_at};
use super::super::{Measure, Outline, Painted};
use super::{FRAME_WIDTH, NOTCH_SIZE, ShapeInput, ShapeState};
use crate::svg::common::number as n;
use anyhow::{Result, ensure};

impl Measure<'_> {
    /// `shadedProcess`.
    pub(super) fn shaded_process(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, label, bw, bh, .. } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let (px, py) = (16.0, 12.0);
        let frame = FRAME_WIDTH;
        let total_w = bw + px * 2.0 + frame;
        let h = bh + py * 2.0;
        let w = total_w - FRAME_WIDTH;
        let (x, y) = (FRAME_WIDTH - total_w / 2.0, -h / 2.0);
        let points = [
            (x, y),
            (x + w, y),
            (x + w, y + h),
            (x - FRAME_WIDTH, y + h),
            (x - FRAME_WIDTH, y),
            (x, y),
            (x, y + h),
        ];
        let (lx, ly) = label_origin(label);
        let t = (FRAME_WIDTH / 2.0 - bw / 2.0 - lx, -(bh / 2.0) - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        // `rect.attr("style", handleUndefinedAttr(cssStyles))`.
        let mut group = outer_group();
        group.extend(node.css_styles.as_ref().map(|s| ("style", s.join(","))));
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.to_vec()]),
                group,
                kind: RoughKind::ShadedPolygon,
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Rect, painted))
    }

    /// `triangle | flippedTriangle`.
    pub(super) fn triangle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            handler,
            label,
            bw,
            bh,
            padding,
            ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let px = padding * 2.0;
        let w = bw + px;
        let h = w + bh;
        let points = if handler == "triangle" {
            [(0.0, 0.0), (h, 0.0), (h / 2.0, -h)]
        } else {
            [(0.0, -h), (h, -h), (h / 2.0, 0.0)]
        };
        let (lx, ly) = label_origin(label);
        let t = if handler == "triangle" {
            (-bw / 2.0 - lx, h / 2.0 - (bh + padding / 2.0 - ly))
        } else {
            (-bw / 2.0 - lx, -h / 2.0 + padding / 2.0 + ly)
        };
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let (tx, ty) = (-h / 2.0, h / 2.0);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.to_vec()]),
                group: vec![("transform", format!("translate({}, {})", n(tx), n(ty))), ("class", "outer-path".into())],
                kind: RoughKind::Children,
                offset: (tx, ty),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `slopedRect`.
    pub(super) fn sloped_rect(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { label, bw, bh, padding, .. } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let (px, py) = (16.0, 12.0);
        let w = bw + px * 2.0;
        let h = (bh + py * 2.0) * 1.5 / 1.5;
        let (x, y) = (-w / 2.0, -h / 2.0);
        let points = [(x, y), (x, y + h), (x + w, y + h), (x + w, y - h / 2.0)];
        let (lx, ly) = label_origin(label);
        let t = (-w / 2.0 + padding - lx, -h / 4.0 + padding - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.to_vec()]),
                group: vec![
                    ("class", "basic label-container  outer-path".into()),
                    ("transform", format!("translate(0, {})", n(h / 4.0))),
                ],
                kind: RoughKind::Children,
                offset: (0.0, h / 4.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `trapezoidalPentagon`.
    pub(super) fn trapezoidal_pentagon(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = (16.0, 12.0);
        let (w, h) = (bw + px * 2.0, bh + py * 2.0);
        let points = [
            (-w / 2.0 * 0.8, -h / 2.0),
            (w / 2.0 * 0.8, -h / 2.0),
            (w / 2.0, -h / 2.0 * 0.6),
            (w / 2.0, h / 2.0),
            (-w / 2.0, h / 2.0),
            (-w / 2.0, -h / 2.0 * 0.6),
        ];
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.to_vec()]),
                group: outer_group(),
                kind: RoughKind::Children,
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `card`.
    pub(super) fn card(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = (28.0, 24.0);
        let w = bw + px * 2.0;
        let h = bh + py * 2.0;
        let points = [(NOTCH_SIZE, -h), (w, -h), (w, 0.0), (0.0, 0.0), (0.0, -h + NOTCH_SIZE), (NOTCH_SIZE, -h)];
        bounds.polygon(&points, -w / 2.0, h / 2.0);
        *rough_size = Some(point_size(&points));
        let painted = Painted::Polygon {
            points: points.to_vec(),
            translate: (-w / 2.0, h / 2.0),
            spaced: false,
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `tiltedCylinder`.
    pub(super) fn tilted_cylinder(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { label, bw, bh, pw, ph, .. } = *input;
        let ShapeState { bounds, label_translate, .. } = state;
        let pad = 12.0;
        let h = bh.max(ph) + pad;
        let ry = h / 2.0;
        let rx = ry / (2.5 + h / 50.0);
        let w = bw.max(pw) + rx + pad;
        // createCylinderPathD3(0, 0, w, h, rx, ry), line breaks
        // and indentation included.
        let d = format!(
            "M0,0\n    a{rx},{ry} 0,0,1 0,{mh}\n    l{w},0\n    a{rx},{ry} 0,0,1 0,{h}\n    M{w},{mh}\n    a{rx},{ry} 0,0,0 0,{h}\n    l{mw},0",
            rx = n(rx),
            ry = n(ry),
            w = n(w),
            mw = n(-w),
            h = n(h),
            mh = n(-h)
        );
        let (tx, ty) = (-w / 2.0, h / 2.0);
        // `translate(${-w / 2}, ${h / 2} )`.
        let transform = format!("translate({}, {} )", n(tx), n(ty));
        bounds.path(&d, tx, ty);
        let painted = Painted::Path { d, transform };
        let (lx, ly) = label_origin(label);
        let t = (-(bw / 2.0) - rx - lx, -(bh / 2.0) - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        Ok((Outline::TiltedCylinder { rx, ry }, painted))
    }

    /// `linedCylinder`.
    pub(super) fn lined_cylinder(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { label, bw, bh, .. } = *input;
        let ShapeState { bounds, label_translate, .. } = state;
        let (px, py) = (16.0, 24.0);
        let w = bw + px * 2.0;
        let rx = w / 2.0;
        let ry = rx / (2.5 + w / 50.0);
        let h = bh + ry + py * 2.0;
        let outer_offset = h * 0.1;
        // createCylinderPathD2(0, 0, w, h, rx, ry, outerOffset)
        let d = format!(
            "M0,{ry} a{rx},{ry} 0,0,0 {w},0 a{rx},{ry} 0,0,0 {mw},0 l0,{h} a{rx},{ry} 0,0,0 {w},0 l0,{mh} M0,{line} a{rx},{ry} 0,0,0 {w},0",
            ry = n(ry),
            rx = n(rx),
            w = n(w),
            mw = n(-w),
            h = n(h),
            mh = n(-h),
            line = n(ry + outer_offset)
        );
        let (tx, ty) = (-w / 2.0, -(h / 2.0 + ry));
        let transform = format!("translate({}, {})", n(tx), n(ty));
        bounds.path(&d, tx, ty);
        let painted = Painted::Path { d, transform };
        let (lx, ly) = label_origin(label);
        let t = (-(bw / 2.0) - lx, -(bh / 2.0) + ry - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        Ok((Outline::Cylinder { rx, ry }, painted))
    }

    /// `lightningBolt`.
    pub(super) fn lightning_bolt(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeState { bounds, rough_size, .. } = state;
        let (w, h, gap) = (35.0, 35.0, 7.0);
        let points = [
            (w, 0.0),
            (0.0, h + gap / 2.0),
            (w - 2.0 * gap, h + gap / 2.0),
            (0.0, 2.0 * h),
            (w, h - gap / 2.0),
            (2.0 * gap, h - gap / 2.0),
        ];
        // `translate(-${width / 2},${-height})`.
        let group = vec![
            ("class", "outer-path".into()),
            ("transform", format!("translate(-{},{})", n(w / 2.0), n(-h))),
        ];
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.to_vec()]),
                group,
                kind: RoughKind::Path,
                offset: (-w / 2.0, -h),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `curvedTrapezoid`.
    pub(super) fn curved_trapezoid(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = (16.0, 12.0);
        let h = f64::max(5.0, bh + py * 2.0);
        let radius = h / 2.0;
        let cap = radius - f64::max(0.0, radius * radius - (bh / 2.0) * (bh / 2.0)).sqrt();
        let side = f64::max(h / 4.0, cap);
        let w = f64::max(f64::max(20.0, bw + px * 2.0 + side * 2.0), (bw + px * 2.0) * 1.25);
        let rw = w - radius;
        let tw = h / 4.0;
        let mut points = vec![(rw, 0.0), (tw, 0.0), (0.0, h / 2.0), (tw, h), (rw, h)];
        points.extend(circle_points_n(-rw, -h / 2.0, radius, 50, 270.0, 90.0));
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.clone()]),
                group: outer_group_at(format!("translate({}, {})", n(-w / 2.0), n(-h / 2.0))),
                kind: RoughKind::Children,
                offset: (-w / 2.0, -h / 2.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points), painted))
    }

    /// `halfRoundedRectangle`.
    pub(super) fn half_rounded_rectangle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = (16.0, 12.0);
        let h = f64::max(10.0, bh) + py * 2.0;
        let radius = h / 2.0;
        let cap = radius - f64::max(0.0, radius * radius - (bh / 2.0) * (bh / 2.0)).sqrt();
        let w = f64::max(15.0, bw) + cap * 2.0 + px * 2.0;
        let mut points = vec![(-w / 2.0, -h / 2.0), (w / 2.0 - radius, -h / 2.0)];
        points.extend(circle_points_n(-w / 2.0 + radius, 0.0, radius, 50, 90.0, 270.0));
        points.extend([(w / 2.0 - radius, h / 2.0), (-w / 2.0, h / 2.0)]);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.clone()]),
                group: outer_group(),
                kind: RoughKind::Children,
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points), painted))
    }

    /// `dividedRectangle`.
    pub(super) fn divided_rectangle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { label, bw, bh, padding, .. } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let pad = 16.0;
        let (w, h) = (bw + pad, bh + pad);
        let offset = h * 0.2;
        let (x, y) = (-w / 2.0, -h / 2.0 - offset / 2.0);
        let points = [(x, y + offset), (-x, y + offset), (-x, -y), (x, -y), (x, y), (-x, y), (-x, y + offset)];
        let (lx, ly) = label_origin(label);
        let t = (x + padding / 2.0 - lx, y + offset + padding / 2.0 - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.to_vec()]),
                group: outer_group(),
                kind: RoughKind::Polygon,
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Rect, painted))
    }

    /// `hourglass`.
    pub(super) fn hourglass(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { label, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        ensure!(label.width == 0.0, "hourglass labels are not implemented");
        let (w, h) = (30.0, 30.0);
        let points = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)];
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.to_vec()]),
                group: outer_group_at(format!("translate({}, {})", n(-w / 2.0), n(-h / 2.0))),
                kind: RoughKind::Children,
                offset: (-w / 2.0, -h / 2.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `bowTieRect`.
    pub(super) fn bow_tie_rect(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = (16.0, 12.0);
        let h = bh + py;
        let ry = h / 2.0;
        let rx = ry / (2.5 + h / 50.0);
        // `calculateArcSagitta(h, rx, ry)`.
        let (major, minor) = if rx >= ry { (rx, ry) } else { (ry, rx) };
        let sagitta = minor * (1.0 - (1.0 - (h / major / 2.0) * (h / major / 2.0)).sqrt());
        let w = (bw + px * 2.0 + sagitta) - sagitta;
        let mut points = vec![(w / 2.0, -h / 2.0), (-w / 2.0, -h / 2.0)];
        points.extend(arc_points(-w / 2.0, -h / 2.0, -w / 2.0, h / 2.0, rx, ry, false)?);
        points.push((w / 2.0, h / 2.0));
        points.extend(arc_points(w / 2.0, h / 2.0, w / 2.0, -h / 2.0, rx, ry, true)?);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.clone()]),
                group: outer_group_at(format!("translate({}, 0)", n(rx / 2.0))),
                kind: RoughKind::Path,
                offset: (rx / 2.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points), painted))
    }

    /// `datastore`.
    pub(super) fn datastore(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, .. } = *input;
        let ShapeState { bounds, .. } = state;
        // `drawRect` with `labelPaddingX = padding * 2` in every look.
        let (w, h) = (bw + padding * 4.0, bh + padding * 2.0);
        bounds.rect(-w / 2.0, -h / 2.0, w, h);
        let painted = Painted::Rect {
            w,
            h,
            rx: None,
            dash: Some((w, h)),
            class: "basic label-container",
        };
        Ok((Outline::Rect, painted))
    }

    /// `text`.
    pub(super) fn text(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, .. } = *input;
        let ShapeState { bounds, .. } = state;
        let (w, h) = (bw + padding, bh + padding);
        bounds.rect(-w / 2.0, -h / 2.0, w, h);
        let painted = Painted::Rect {
            w,
            h,
            rx: Some(0.0),
            dash: None,
            class: "text",
        };
        Ok((Outline::Rect, painted))
    }

    /// `folder`.
    pub(super) fn folder(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, label, bw, bh, .. } = *input;
        let ShapeState { bounds, label_translate, .. } = state;
        let padding = node.padding.as_f64().unwrap_or(12.0);
        let w = f64::max(bw + padding * 2.0, 90.0);
        let content = bh + padding * 2.0;
        let tab_h = (content * 0.16).clamp(8.0, 14.0);
        let total = content + tab_h;
        let body = total - tab_h;
        let tab_w = f64::max(w * 0.38, 28.0);
        let top = -total / 2.0;
        let points = vec![
            (-w / 2.0, top),
            (-w / 2.0 + tab_w, top),
            (-w / 2.0 + tab_w, top + tab_h),
            (w / 2.0, top + tab_h),
            (w / 2.0, total / 2.0),
            (-w / 2.0, total / 2.0),
        ];
        let mut d = format!("M{},{}", n(points[0].0), n(points[0].1));
        for (x, y) in &points[1..] {
            d.push_str(&format!(" L{},{}", n(*x), n(*y)));
        }
        d.push_str(" Z");
        bounds.polygon(&points, 0.0, 0.0);
        let painted = Painted::PlainPath { d };
        let (lx, ly) = label_origin(label);
        let center = top + tab_h + body / 2.0;
        let t = (-(bw / 2.0) - lx, center - bh / 2.0 - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        Ok((Outline::Polygon(points), painted))
    }
}

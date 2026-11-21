//! Extended (`@{ shape: ... }`) shapes outlined by polygons, cylinders and
//! rounded sides.
use super::super::geometry::{arc_points, circle_points_n, label_origin, point_size};
use super::super::rough::{RoughDrawing, RoughKind, outer, outer_group, outer_group_at, sketch, sketch_into, sketched};
use super::super::style::css_style;
use super::super::{Measure, Outline, Painted};
use super::{FRAME_WIDTH, NOTCH_SIZE, ShapeInput, ShapeState};
use crate::output::dom::Fragment;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};

impl Measure<'_> {
    /// `shadedProcess`.
    pub(super) fn shaded_process(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            label,
            bw,
            bh,
            padding,
            neo,
            ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
        let frame = if neo { FRAME_WIDTH } else { FRAME_WIDTH * 2.0 };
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
                solid: None,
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
            neo,
            ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let px = if neo { padding * 2.0 } else { padding };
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
                solid: None,
                offset: (tx, ty),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `slopedRect`.
    pub(super) fn sloped_rect(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            label, bw, bh, padding, neo, ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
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
                solid: None,
                offset: (0.0, h / 4.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `trapezoidalPentagon`.
    pub(super) fn trapezoidal_pentagon(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, neo, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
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
                solid: None,
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `card`.
    pub(super) fn card(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
        let (px, py) = if neo { (28.0, 24.0) } else { (padding, padding) };
        let w = bw + if neo { px * 2.0 } else { px + NOTCH_SIZE };
        let h = bh + if neo { py * 2.0 } else { py };
        let points = [(NOTCH_SIZE, -h), (w, -h), (w, 0.0), (0.0, 0.0), (0.0, -h + NOTCH_SIZE), (NOTCH_SIZE, -h)];
        let painted = if hand_drawn {
            // `rc.path(createPathFromPoints(points))`: the group takes
            // `cssStyles`, then the node styles.
            self.rough_polygon(node, &points, (-w / 2.0, h / 2.0), bounds, rough_size)?
        } else {
            bounds.polygon(&points, -w / 2.0, h / 2.0);
            *rough_size = Some(point_size(&points));
            Painted::Polygon {
                points: points.to_vec(),
                translate: (-w / 2.0, h / 2.0),
                spaced: false,
            }
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `tiltedCylinder`.
    pub(super) fn tilted_cylinder(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            label,
            bw,
            bh,
            pw,
            ph,
            padding,
            neo,
            hand_drawn,
            ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let pad = if neo { 12.0 } else { padding / 2.0 };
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
        let painted = if hand_drawn {
            // `createOuterCylinderPathD(0, 0, w, h, rx, ry)` and the
            // untransformed inner arc (`createInnerCylinderPathD`, without
            // a fill) in their own groups, the outer one first.
            let outer_d = format!(
                "M0,0 M{w},0 a{rx},{ry} 0,0,0 0,{mh} l{mw},0 a{rx},{ry} 0,0,0 0,{h} l{w},0",
                rx = n(rx),
                ry = n(ry),
                w = n(w),
                mw = n(-w),
                h = n(h),
                mh = n(-h)
            );
            let inner_d = format!("M{},{} a{},{} 0,0,0 0,{}", n(w / 2.0), n(-h / 2.0), n(rx), n(ry), n(h));
            self.cylinder_sketch(
                node,
                (&outer_d, &inner_d),
                CylinderSketch {
                    inner_fill: false,
                    inner_class: None,
                    transform,
                    translate: (tx, ty),
                },
                bounds,
                rough_size,
            )?
        } else {
            bounds.path(&d, tx, ty);
            Painted::Path { d, transform }
        };
        let (lx, ly) = label_origin(label);
        let t = (-(bw / 2.0) - rx - lx, -(bh / 2.0) - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        Ok((Outline::TiltedCylinder { rx, ry }, painted))
    }

    /// `linedCylinder`.
    pub(super) fn lined_cylinder(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            label,
            bw,
            bh,
            padding,
            neo,
            hand_drawn,
            ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let (px, py) = if neo { (16.0, 24.0) } else { (padding, padding) };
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
        let painted = if hand_drawn {
            // `createOuterCylinderPathD(0, 0, w, h, rx, ry, outerOffset)`
            // and the untransformed inner arc
            // (`createInnerCylinderPathD(0, ry, ..)`) of class `line`, both
            // filled, the outer one first.
            let outer_d = format!(
                "M0,{ry} M{w},{ry} a{rx},{ry} 0,0,0 {mw},0 l0,{h} a{rx},{ry} 0,0,0 {w},0 l0,{mh} M0,{line} a{rx},{ry} 0,0,0 {w},0",
                ry = n(ry),
                rx = n(rx),
                w = n(w),
                mw = n(-w),
                h = n(h),
                mh = n(-h),
                line = n(ry + outer_offset)
            );
            let inner_d = format!("M{},{} a{},{} 0,0,0 {},0", n(-w / 2.0), n(-h / 2.0), n(rx), n(ry), n(w));
            self.cylinder_sketch(
                node,
                (&outer_d, &inner_d),
                CylinderSketch {
                    inner_fill: true,
                    inner_class: Some("line"),
                    transform,
                    translate: (tx, ty),
                },
                bounds,
                rough_size,
            )?
        } else {
            bounds.path(&d, tx, ty);
            Painted::Path { d, transform }
        };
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
                solid: None,
                offset: (-w / 2.0, -h),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `curvedTrapezoid`.
    pub(super) fn curved_trapezoid(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, neo, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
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
                solid: None,
                offset: (-w / 2.0, -h / 2.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points), painted))
    }

    /// `halfRoundedRectangle`.
    pub(super) fn half_rounded_rectangle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, neo, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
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
                solid: None,
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points), painted))
    }

    /// `dividedRectangle`.
    pub(super) fn divided_rectangle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            label, bw, bh, padding, neo, ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
        let pad = if neo { 16.0 } else { padding };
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
                solid: None,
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
                solid: None,
                offset: (-w / 2.0, -h / 2.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `bowTieRect`.
    pub(super) fn bow_tie_rect(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, neo, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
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
                solid: None,
                offset: (rx / 2.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points), painted))
    }

    /// `datastore`.
    pub(super) fn datastore(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            bw,
            bh,
            padding,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        // `drawRect` with `labelPaddingX = padding * 2` in every look.
        let (w, h) = (bw + padding * 4.0, bh + padding * 2.0);
        if hand_drawn {
            return Ok((Outline::Rect, self.datastore_sketch(node, (w, h), bounds, rough_size)?));
        }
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

    /// A handDrawn `datastore`: `drawRect`'s rough.js rectangle (sized by
    /// `updateNodeBounds`) loses its stroke path
    /// (`.basic.label-container > path:nth-child(2)`) to two rough lines
    /// along its box's top and bottom, appended after the label (their
    /// `insert` reference, `.basic.label-container g.label`, matches
    /// nothing).
    fn datastore_sketch(
        &self,
        node: &crate::diagrams::graph::data::LayoutNode,
        (w, h): (f64, f64),
        bounds: &mut super::super::geometry::Bounds,
        rough_size: &mut Option<(f64, f64)>,
    ) -> Result<Painted> {
        use crate::svg::sketch::Shape;
        let (x, y) = (-w / 2.0, -h / 2.0);
        let paint = self.rough_paint(node)?;
        // `rx || ry`: the node's own radii (the options' zero ones are
        // falsy).
        let truthy = |r: Option<f64>| r.is_some_and(crate::config::js::number_truthy);
        let rounded;
        let shape = if truthy(node.rx) || truthy(node.ry) {
            rounded = super::super::geometry::rounded_rect_path(x, y, w, h, node.rx.unwrap_or(0.0));
            Shape::Path(&rounded)
        } else {
            Shape::Rectangle([x, y, w, h])
        };
        let (mut paths, own) = sketch(shape, &paint)?;
        *rough_size = Some((own.w, own.h));
        let style = css_style(node);
        let attrs = [("class", Some("basic label-container")), ("style", style.as_deref())];
        let d = |path: &crate::svg::sketch::SketchPath| -> Result<String> {
            Ok(path.attrs.iter().find(|(name, _)| *name == "d").context("sketch path data")?.1.clone())
        };
        if paths.len() < 2 {
            // No stroke path: `return rect` unchanged.
            bounds.add(own);
            return Ok(Painted::Sketch {
                svg: sketched(&paths, &attrs),
            });
        }
        let border = paths.remove(1);
        let b = crate::svg::path::path(&d(&border)?)?;
        for path in &paths {
            bounds.add(crate::svg::path::path(&d(path)?)?);
        }
        let before = sketched(&paths, &attrs);
        let mut after = Fragment::new();
        for (y1, y2) in [(b.y, b.y), (b.y + b.h, b.y + b.h)] {
            let (line, line_box) = sketch(Shape::Line([b.x, y1, b.x + b.w, y2]), &paint)?;
            bounds.add(line_box);
            sketch_into(&mut after, Fragment::ROOT, &line, &[], None);
        }
        Ok(Painted::Split { before, after })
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
        let ShapeInput {
            node,
            label,
            bw,
            bh,
            hand_drawn,
            ..
        } = *input;
        let ShapeState {
            bounds,
            label_translate,
            rough_size,
            ..
        } = state;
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
        let painted = if hand_drawn {
            // `rc.path(pathData)`, sized by its `getBBox()`; the group takes
            // `cssStyles` only.
            let (svg, own) = sketch(crate::svg::sketch::Shape::Path(&d), &self.rough_paint(node)?)?;
            bounds.add(own);
            *rough_size = Some((own.w, own.h));
            Painted::Sketch {
                svg: sketched(&svg, &[("class", Some("basic label-container")), ("style", css_style(node).as_deref())]),
            }
        } else {
            bounds.polygon(&points, 0.0, 0.0);
            Painted::PlainPath { d }
        };
        let (lx, ly) = label_origin(label);
        let center = top + tab_h + body / 2.0;
        let t = (-(bw / 2.0) - lx, center - bh / 2.0 - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        Ok((Outline::Polygon(points), painted))
    }
}

/// How a handDrawn tilted or lined cylinder groups its two drawings.
struct CylinderSketch {
    /// The inner arc keeps the node's fill (else `fill: "none"`).
    inner_fill: bool,
    inner_class: Option<&'static str>,
    transform: String,
    translate: (f64, f64),
}

impl Measure<'_> {
    /// A handDrawn cylinder: the outer drawing's group (class, `cssStyles`,
    /// the transform; its `getBBox()` the
    /// node's size) before the untransformed inner arc's.
    fn cylinder_sketch(
        &self,
        node: &crate::diagrams::graph::data::LayoutNode,
        (outer_d, inner_d): (&str, &str),
        how: CylinderSketch,
        bounds: &mut super::super::geometry::Bounds,
        rough_size: &mut Option<(f64, f64)>,
    ) -> Result<Painted> {
        use crate::svg::sketch::Shape;
        let paint = self.rough_paint(node)?;
        let (outer, outer_box) = sketch(Shape::Path(outer_d), &paint)?;
        let mut inner_paint = paint.clone();
        if !how.inner_fill {
            inner_paint.fill = "none".into();
        }
        let (inner, inner_box) = sketch(Shape::Path(inner_d), &inner_paint)?;
        *rough_size = Some((outer_box.w, outer_box.h));
        bounds.add(outer_box.translated(how.translate.0, how.translate.1));
        bounds.add(inner_box);
        let mut svg = sketched(
            &outer,
            &[
                ("class", Some("basic label-container")),
                ("style", css_style(node).as_deref()),
                ("transform", Some(&how.transform)),
            ],
        );
        sketch_into(&mut svg, Fragment::ROOT, &inner, &[("class", how.inner_class)], None);
        Ok(Painted::Sketch { svg })
    }
}

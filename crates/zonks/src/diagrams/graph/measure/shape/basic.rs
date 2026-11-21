//! Classic flowchart shapes: rectangles, diamonds, hexagons, parallelograms
//! and trapezoids, subroutines, cylinders, circles, stadiums and
//! `rect_left_inv_arrow`.
use super::super::geometry::{circle_points, label_origin, path_from_points, rounded_rect_path, stadium_dimensions};
use super::super::rough::{OUTER, RoughKind, outer, outer_group, outer_group_at, sketch, sketch_into, sketched};
use super::super::style::{css_style, css_then_node_style};
use super::super::{Measure, Outline, Painted};
use super::{FRAME_WIDTH, ShapeInput, ShapeState};
use crate::config::js::number_truthy;
use crate::output::dom::Fragment;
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
            neo,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let painted;
        let (px, py) = match (handler, neo) {
            ("squareRect", true) => (16.0, 12.0),
            ("squareRect", false) => (padding * 2.0, padding),
            _ => (padding, padding),
        };
        // `Math.max(bbox + padding, node?.width || 0)`.
        let (w, h) = ((bw + px * 2.0).max(pw), (bh + py * 2.0).max(ph));
        let rx = if handler == "roundedRect" {
            match self.config.pointer("/themeVariables/radius") {
                None | Some(Value::Null) => Some(5.0),
                Some(Value::Number(r)) => r.as_f64().filter(|r| *r != 0.0 && !r.is_nan()),
                Some(other) => {
                    return Err(crate::diagnostics::unsupported_setting("themeVariables.radius", other));
                }
            }
        } else {
            // `rx`/`ry` of the node (`handleUndefinedAttr`).
            node.rx
        };
        if hand_drawn {
            let (x, y) = (-w / 2.0, -h / 2.0);
            let paint = self.rough_paint(node)?;
            let (svg, rough) = match rx {
                // `rx || ry`: block nodes set a zero radius.
                Some(r) if number_truthy(r) => {
                    let d = rounded_rect_path(x, y, w, h, r);
                    sketch(crate::svg::sketch::Shape::Path(&d), &paint)?
                }
                _ => sketch(crate::svg::sketch::Shape::Rectangle([x, y, w, h]), &paint)?,
            };
            bounds.add(rough);
            *rough_size = Some((rough.w, rough.h));
            // `drawRect`: class, and `style` from the `cssStyles`
            // array's `toString()` (absent when undefined).
            painted = Painted::Sketch {
                svg: sketched(&svg, &[("class", Some("basic label-container")), ("style", css_style(node).as_deref())]),
            };
        } else {
            bounds.rect(-w / 2.0, -h / 2.0, w, h);
            painted = Painted::Rect {
                w,
                h,
                rx,
                dash: None,
                class: "basic label-container",
            };
        }
        Ok((Outline::Rect, painted))
    }

    /// `question`.
    pub(super) fn question(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            bw,
            bh,
            padding,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let painted;
        let s = bw + padding + bh + padding;
        let points = [(s / 2.0, 0.0), (s, -s / 2.0), (s / 2.0, -s), (0.0, -s / 2.0)];
        let (tx, ty) = (-s / 2.0 + 0.5, s / 2.0);
        if hand_drawn {
            // `createDecisionBoxPathD(0, 0, s)`.
            let d = format!(
                "M{},0 L{},{} L{},{} L0,{} Z",
                n(s / 2.0),
                n(s),
                n(-s / 2.0),
                n(s / 2.0),
                n(-s),
                n(-s / 2.0)
            );
            let (svg, rough) = sketch(crate::svg::sketch::Shape::Path(&d), &self.rough_paint(node)?)?;
            // `getBBox()` of the group ignores its own transform.
            *rough_size = Some((rough.w, rough.h));
            bounds.add(rough.translated(tx, ty));
            painted = Painted::Sketch {
                svg: sketched(
                    &svg,
                    &[
                        ("transform", Some(&format!("translate({}, {})", n(tx), n(ty)))),
                        ("style", css_then_node_style(node).as_deref()),
                    ],
                ),
            };
        } else {
            bounds.polygon(&points, tx, ty);
            painted = Painted::Polygon {
                points: points.to_vec(),
                translate: (tx, ty),
                spaced: true,
            };
        }
        Ok((Outline::Question, painted))
    }

    /// `hexagon`.
    pub(super) fn hexagon(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            bw,
            bh,
            pw,
            ph,
            padding,
            neo,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let f = if neo { 3.5 } else { 4.0 };
        let (px, py) = if neo { (70.0, 32.0) } else { (padding, padding) };
        // `(node?.height ? node?.height : bbox.height)`.
        let h = (if number_truthy(ph) { ph } else { bh }) + px;
        let m = h / f;
        let w = (if number_truthy(pw) { pw } else { bw }) + 2.0 * m + py;
        let points = [(m, 0.0), (w - m, 0.0), (w, -h / 2.0), (w - m, -h), (m, -h), (0.0, -h / 2.0)];
        let painted = if hand_drawn {
            // `createHexagonPathD(0, 0, w, h, m)`: the points.
            self.rough_polygon(node, &points, (-w / 2.0, h / 2.0), bounds, rough_size)?
        } else {
            bounds.polygon(&points, -w / 2.0, h / 2.0);
            Painted::Polygon {
                points: points.to_vec(),
                translate: (-w / 2.0, h / 2.0),
                spaced: false,
            }
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `lean_right | lean_left | trapezoid | inv_trapezoid`.
    pub(super) fn lean_or_trapezoid(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            handler,
            bw,
            bh,
            pw,
            ph,
            padding,
            neo,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let px = if neo { padding * 2.0 } else { padding };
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
        let painted = if hand_drawn {
            // `createPathFromPoints(points)`.
            self.rough_polygon(node, &points, (-w / 2.0, h / 2.0), bounds, rough_size)?
        } else {
            bounds.polygon(&points, -w / 2.0, h / 2.0);
            Painted::Polygon {
                points: points.to_vec(),
                translate: (-w / 2.0, h / 2.0),
                spaced: false,
            }
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `subroutine`.
    pub(super) fn subroutine(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            bw,
            bh,
            pw,
            ph,
            padding,
            neo,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let painted;
        let (px, py) = if neo { (28.0, 12.0) } else { (padding, padding) };
        let total = (bw + 2.0 * FRAME_WIDTH + px).max(pw);
        let (w, h) = (total - 2.0 * FRAME_WIDTH, (bh + py).max(ph));
        let (x, y) = (-total / 2.0, -h / 2.0);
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
        if hand_drawn {
            // The rectangle (sized by `updateNodeBounds`), then the
            // two frame lines, each inserted as the first child.
            let paint = self.rough_paint(node)?;
            use crate::svg::sketch::Shape;
            let (rect, rect_box) = sketch(Shape::Rectangle([x, y, w + 16.0, h]), &paint)?;
            let (l1, l1_box) = sketch(Shape::Line([x + FRAME_WIDTH, y, x + FRAME_WIDTH, y + h]), &paint)?;
            let (l2, l2_box) = sketch(Shape::Line([x + FRAME_WIDTH + w, y, x + FRAME_WIDTH + w, y + h]), &paint)?;
            for b in [rect_box, l2_box, l1_box] {
                bounds.add(b);
            }
            *rough_size = Some((rect_box.w, rect_box.h));
            let mut svg = sketched(&rect, &[("class", Some("basic label-container")), ("style", css_style(node).as_deref())]);
            sketch_into(&mut svg, Fragment::ROOT, &l2, &[], None);
            sketch_into(&mut svg, Fragment::ROOT, &l1, &[], None);
            painted = Painted::Sketch { svg };
        } else {
            bounds.polygon(&points, -w / 2.0, h / 2.0);
            painted = Painted::Polygon {
                points: points.to_vec(),
                translate: (-w / 2.0, h / 2.0),
                spaced: false,
            };
        }
        Ok((Outline::Polygon(points.to_vec()), painted))
    }

    /// `cylinder`.
    pub(super) fn cylinder(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
        let painted;
        let pad = if neo { 24.0 } else { padding };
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
        if hand_drawn {
            use crate::svg::sketch::Shape;
            // `createOuterCylinderPathD(0, 0, w, h, rx, ry)` and the
            // untransformed inner arc (`createInnerCylinderPathD`).
            let outer_d = format!(
                "M0,{ry} M{w},{ry} a{rx},{ry} 0,0,0 {mw},0 l0,{h} a{rx},{ry} 0,0,0 {w},0 l0,{mh}",
                ry = n(ry),
                rx = n(rx),
                w = n(w),
                mw = n(-w),
                h = n(h),
                mh = n(-h)
            );
            let inner_d = format!("M{},{} a{},{} 0,0,0 {},0", n(-w / 2.0), n(-h / 2.0), n(rx), n(ry), n(w));
            let paint = self.rough_paint(node)?;
            let (outer, outer_box) = sketch(Shape::Path(&outer_d), &paint)?;
            let mut none = self.rough_paint(node)?;
            none.fill = "none".into();
            let (inner, inner_box) = sketch(Shape::Path(&inner_d), &none)?;
            *rough_size = Some((outer_box.w, outer_box.h));
            bounds.add(outer_box.translated(tx, ty));
            bounds.add(inner_box);
            let mut svg = sketched(
                &outer,
                &[
                    ("class", Some("basic label-container")),
                    ("style", css_style(node).as_deref()),
                    ("transform", Some(&format!("translate({}, {})", n(tx), n(ty)))),
                ],
            );
            sketch_into(&mut svg, Fragment::ROOT, &inner, &[], None);
            painted = Painted::Sketch { svg };
        } else {
            bounds.path(&d, tx, ty);
            painted = Painted::Path {
                d: d.clone(),
                transform: format!("translate({}, {})", n(tx), n(ty)),
            };
        }
        // translate(-w/2 - (bbox.x - left), -h/2 + padding/1.5 - (bbox.y - top))
        let (x, y) = label_origin(label);
        bounds.label_at(label, -(bw / 2.0) - x, -(bh / 2.0) + padding / 1.5 - y);
        *label_translate = Some((-(bw / 2.0) - x, -(bh / 2.0) + padding / 1.5 - y));
        Ok((Outline::Cylinder { rx, ry }, painted))
    }

    /// `circle | doublecircle`.
    pub(super) fn circle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            handler,
            bw,
            bh,
            padding,
            neo,
            hand_drawn,
            ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let painted;
        let label_radius = (bw * bw + bh * bh).sqrt() / 2.0;
        // doublecircle: innerRadius = labelRadius + labelPadding,
        // outerRadius = innerRadius + gap (in that order).
        let inner = label_radius + if neo { 16.0 } else { padding };
        let radius = if handler == "circle" {
            label_radius + if neo { 16.0 } else { padding / 2.0 }
        } else {
            inner + if neo { 12.0 } else { 5.0 }
        };
        if hand_drawn && handler == "circle" {
            let (svg, b) = sketch(crate::svg::sketch::Shape::Circle([0.0, 0.0, radius * 2.0]), &self.rough_paint(node)?)?;
            bounds.add(b);
            *rough_size = Some((b.w, b.h));
            painted = Painted::Sketch {
                svg: sketched(&svg, &[("class", Some("basic label-container")), ("style", css_style(node).as_deref())]),
            };
        } else if hand_drawn {
            // `rc.circle` twice with `userNodeOverrides(node, {roughness:
            // 0.2, strokeWidth})`: 2.5 for the outer ring, 1.5 for the
            // inner, appended to a group with the node's classes and
            // `cssStyles`; its box is the node's size.
            let ring = |r: f64, width: f64| -> Result<_> {
                let mut paint = self.rough_paint(node)?;
                paint.roughness = 0.2;
                paint.width = width;
                sketch(crate::svg::sketch::Shape::Circle([0.0, 0.0, r * 2.0]), &paint)
            };
            let (outer_svg, outer_box) = ring(radius, 2.5)?;
            let (inner_svg, inner_box) = ring(inner, 1.5)?;
            let b = crate::svg::path::union(outer_box, inner_box);
            bounds.add(b);
            *rough_size = Some((b.w, b.h));
            let mut svg = Fragment::new();
            let group = svg.append(Fragment::ROOT, "g");
            // The final DOMPurify pass trims the classes.
            svg.attr(group, "class", node.css_classes.trim_matches(crate::parse::js_space));
            if let Some(style) = css_style(node) {
                svg.attr(group, "style", style);
            }
            for rings in [&outer_svg, &inner_svg] {
                sketch_into(&mut svg, group, rings, &[], None);
            }
            painted = Painted::Sketch { svg };
        } else {
            bounds.rect(-radius, -radius, 2.0 * radius, 2.0 * radius);
            painted = if handler == "circle" {
                Painted::Circle { r: radius }
            } else {
                Painted::DoubleCircle { outer: radius, inner }
            };
        }
        Ok((Outline::Circle(radius), painted))
    }

    /// `stadium`.
    pub(super) fn stadium(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
        let painted;
        let (px, py) = if neo { (40.0, 24.0) } else { (padding, padding) };
        let (w, h) = stadium_dimensions(bw, bh, px, py);
        let r = h / 2.0;
        let mut points = vec![(-w / 2.0 + r, -h / 2.0), (w / 2.0 - r, -h / 2.0)];
        points.extend(circle_points(-w / 2.0 + r, 0.0, r, 90.0, 270.0));
        points.push((w / 2.0 - r, h / 2.0));
        points.extend(circle_points(w / 2.0 - r, 0.0, r, 270.0, 450.0));
        if hand_drawn {
            // `rc.path(createPathFromPoints(points), options)`; the
            // handDrawn look keeps the styles off its paths.
            let (svg, b) = sketch(crate::svg::sketch::Shape::Path(&path_from_points(&points)), &self.rough_paint(node)?)?;
            bounds.add(b);
            *rough_size = Some((b.w, b.h));
            painted = Painted::Sketch {
                svg: sketched(&svg, &[("class", Some("basic label-container outer-path"))]),
            };
        } else {
            bounds.polygon(&points, 0.0, 0.0);
            painted = Painted::Rough {
                paths: outer(vec![points.clone()]),
                group: outer_group(),
                kind: RoughKind::Path,
                colors: None,
            };
        }
        Ok((Outline::Polygon(points), painted))
    }

    /// `rect_left_inv_arrow`.
    pub(super) fn rect_left_inv_arrow(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
        let (px, py) = if neo { (21.0, 12.0) } else { (padding, padding) };
        let label_width = bw + if neo { px * 2.0 } else { px };
        let h = (bh + if neo { py * 2.0 } else { py }).max(ph);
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
        let painted = if hand_drawn {
            // `rc.path(createPathFromPoints(points))` with the
            // handDrawn options; no styles on its paths.
            let (svg, b) = sketch(crate::svg::sketch::Shape::Path(&path_from_points(&points)), &self.rough_paint(node)?)?;
            *rough_size = Some((b.w, b.h));
            bounds.add(b.translated(-notch / 2.0, 0.0));
            Painted::Sketch {
                svg: sketched(
                    &svg,
                    &[("class", Some(OUTER)), ("transform", Some(&format!("translate({},0)", n(-notch / 2.0))))],
                ),
            }
        } else {
            Painted::Rough {
                paths: outer(vec![points.to_vec()]),
                group: outer_group_at(format!("translate({},0)", n(-notch / 2.0))),
                kind: RoughKind::Path,
                colors: None,
            }
        };
        Ok((Outline::Polygon(points.to_vec()), painted))
    }
}

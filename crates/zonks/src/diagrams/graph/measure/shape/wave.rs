//! Extended shapes with curly braces, window panes, wavy edges and
//! stacked rectangles.
use super::super::geometry::{circle_points_n, label_origin, sine_wave};
use super::super::rough::sketched;
use super::super::rough::{RoughDrawing, RoughKind, RoughPath, outer, outer_group, outer_group_at, sketch};
use super::super::style::css_then_node_style;
use super::super::{Measure, Outline, Painted, Rect};
use super::{ShapeInput, ShapeState, TAG_RATIO};
use crate::output::dom::Fragment;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};

impl Measure<'_> {
    /// `curlyBraceLeft | curlyBraceRight | curlyBraces`.
    pub(super) fn curly_brace(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
            label_tight,
            rough_size,
            ..
        } = state;
        let (px, py) = if neo { (18.0, 12.0) } else { (padding, padding) };
        let doubled = if neo && handler != "curlyBraceLeft" { 2.0 } else { 1.0 };
        let (w, h) = (bw + px * doubled, bh + py * doubled);
        let r = f64::max(5.0, h * 0.1);
        let arc = |cx, cy, count, start, end| circle_points_n(cx, cy, r, count, start, end);
        // `generateCirclePoints3` does not negate its points.
        let arc3 = |cx, cy, count, start, end| -> Vec<(f64, f64)> { arc(cx, cy, count, start, end).into_iter().map(|(x, y)| (-x, -y)).collect() };
        let left = |first: usize| {
            let mut p = arc(w / 2.0, -h / 2.0, first, -90.0, 0.0);
            p.push((-w / 2.0 - r, r));
            p.extend(arc(w / 2.0 + r * 2.0, -r, 20, -180.0, -270.0));
            p.extend(arc(w / 2.0 + r * 2.0, r, 20, -90.0, -180.0));
            p.push((-w / 2.0 - r, -h / 2.0));
            p.extend(arc(w / 2.0, h / 2.0, 20, 0.0, 90.0));
            p
        };
        let left_rect = |offset: f64, end: bool| {
            let mut p = vec![(w / 2.0, -h / 2.0 - r), (-w / 2.0, -h / 2.0 - r)];
            p.extend(arc(w / 2.0, -h / 2.0, 20, -90.0, 0.0));
            p.push((-w / 2.0 - r, -r));
            p.extend(arc(w / 2.0 + offset, -r, 20, -180.0, -270.0));
            p.extend(arc(w / 2.0 + offset, r, 20, -90.0, -180.0));
            p.push((-w / 2.0 - r, h / 2.0));
            p.extend(arc(w / 2.0, h / 2.0, 20, 0.0, 90.0));
            p.push((-w / 2.0, h / 2.0 + r));
            if end {
                p.push((w / 2.0, h / 2.0 + r));
            }
            p
        };
        let brace = |points: Vec<(f64, f64)>| RoughPath {
            points,
            nested: Some(vec![]),
            closed: false,
            filled: false,
        };
        let (braces, rect, shift) = match handler {
            "curlyBraceLeft" => (vec![brace(left(30))], left_rect(w * 0.1, true), r),
            "curlyBraceRight" => {
                let mut p = arc3(w / 2.0, -h / 2.0, 20, -90.0, 0.0);
                p.push((w / 2.0 + r, -r));
                p.extend(arc3(w / 2.0 + r * 2.0, -r, 20, -180.0, -270.0));
                p.extend(arc3(w / 2.0 + r * 2.0, r, 20, -90.0, -180.0));
                p.push((w / 2.0 + r, h / 2.0));
                p.extend(arc3(w / 2.0, h / 2.0, 20, 0.0, 90.0));
                let mut rect = vec![(-w / 2.0, -h / 2.0 - r), (w / 2.0, -h / 2.0 - r)];
                rect.extend(arc3(w / 2.0, -h / 2.0, 20, -90.0, 0.0));
                rect.push((w / 2.0 + r, -r));
                rect.extend(arc3(w / 2.0 + r * 2.0, -r, 20, -180.0, -270.0));
                rect.extend(arc3(w / 2.0 + r * 2.0, r, 20, -90.0, -180.0));
                rect.push((w / 2.0 + r, h / 2.0));
                rect.extend(arc3(w / 2.0, h / 2.0, 20, 0.0, 90.0));
                rect.extend([(w / 2.0, h / 2.0 + r), (-w / 2.0, h / 2.0 + r)]);
                (vec![brace(p)], rect, -r)
            }
            _ => {
                let right = || {
                    let mut p = arc(-w / 2.0 + r + r / 2.0, -h / 2.0, 20, -90.0, -180.0);
                    p.push((w / 2.0 - r / 2.0, r));
                    p.extend(arc(-w / 2.0 - r / 2.0, -r, 20, 0.0, 90.0));
                    p.extend(arc(-w / 2.0 - r / 2.0, r, 20, -90.0, 0.0));
                    p.push((w / 2.0 - r / 2.0, -r));
                    p.extend(arc(-w / 2.0 + r + r / 2.0, h / 2.0, 30, -180.0, -270.0));
                    p
                };
                let mut rect = left_rect(r * 2.0, false);
                rect.push((w / 2.0 - r - r / 2.0, h / 2.0 + r));
                rect.extend(right());
                (vec![brace(right()), brace(left(30))], rect, r - r / 4.0)
            }
        };
        let mut paths = braces;
        paths.push(RoughPath {
            points: rect.clone(),
            nested: Some(vec![("stroke-opacity", "0".into())]),
            closed: true,
            filled: false,
        });
        let (lx, ly) = label_origin(label);
        let tx = if handler == "curlyBraceLeft" {
            -w / 2.0 + r
        } else {
            -w / 2.0 + padding / 2.0
        };
        let t = (tx - lx, -h / 2.0 + padding / 2.0 - ly);
        *label_tight = true;
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths,
                group: vec![("class", "text".into()), ("transform", format!("translate({}, 0)", n(shift)))],
                kind: RoughKind::Path,
                solid: None,
                offset: (shift, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(rect), painted))
    }

    /// `windowPane`.
    pub(super) fn window_pane(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
        const OFFSET: f64 = 10.0;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
        let w = bw + px * 2.0 + OFFSET - OFFSET;
        let h = bh + py * 2.0 + OFFSET - OFFSET;
        // `pointsOnPath` simplifies the frame with a 0.5 px
        // tolerance: positive sizes keep all its corners.
        ensure!(
            w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite(),
            "degenerate window panes are not implemented"
        );
        let (x, y) = (-w / 2.0, -h / 2.0);
        let (lx, ly) = label_origin(label);
        let t = (-(bw / 2.0) + OFFSET / 2.0 - lx, -(bh / 2.0) + OFFSET / 2.0 - ly);
        let outline = Outline::Polygon(vec![(x - OFFSET, y - OFFSET), (x - OFFSET, y + h), (x + w, y + h), (x + w, y - OFFSET)]);
        if hand_drawn {
            // `rc.path(path)`, its line breaks and indentation included;
            // no styles on its paths.
            let d = format!(
                "M{x0},{y0} L{x1},{y0} L{x1},{y1} L{x0},{y1} L{x0},{y0}\n                M{x0},{y} L{x1},{y}\n                M{x},{y0} L{x},{y1}",
                x0 = n(x - OFFSET),
                y0 = n(y - OFFSET),
                x1 = n(x + w),
                y1 = n(y + h),
                x = n(x),
                y = n(y),
            );
            let (svg, own) = sketch(crate::svg::sketch::Shape::Path(&d), &self.rough_paint(node)?)?;
            bounds.add(own.translated(OFFSET / 2.0, OFFSET / 2.0));
            *rough_size = Some((own.w, own.h));
            let o = n(OFFSET / 2.0);
            let painted = Painted::Sketch {
                svg: sketched(
                    &svg,
                    &[
                        ("transform", Some(&format!("translate({o}, {o})"))),
                        ("class", Some("basic label-container outer-path")),
                    ],
                ),
            };
            bounds.label_at(label, t.0, t.1);
            *label_translate = Some(t);
            return Ok((outline, painted));
        }
        let mut paint = self.rough_paint(node)?;
        paint.roughness = 0.0;
        ensure!(
            !["none", "transparent", ""].contains(&paint.fill.as_str()) && paint.stroke != "none",
            "window panes without fill or stroke are not implemented"
        );
        // The path's three subpaths: the frame, then the two pane
        // lines; the solid fill keeps only the frame.
        use crate::diagrams::graph::measure::{line_path, polyline};
        let frame = [(x - OFFSET, y - OFFSET), (x + w, y - OFFSET), (x + w, y + h), (x - OFFSET, y + h)];
        let stroke = [
            polyline(&frame, true),
            line_path(x - OFFSET, y, x + w, y),
            line_path(x, y - OFFSET, x, y + h),
        ]
        .join(" ");
        let fill = polyline(&frame, true);
        let mut own: Option<Rect> = None;
        for d in [&fill, &stroke] {
            let r = crate::svg::path::bounding_box(d);
            own = Some(own.map_or(r, |o| crate::svg::path::union(o, r)));
        }
        let own = own.context("window pane box")?;
        bounds.add(own.translated(OFFSET / 2.0, OFFSET / 2.0));
        *rough_size = Some((own.w, own.h));
        let style = css_then_node_style(node);
        let mut svg = Fragment::new();
        let o = n(OFFSET / 2.0);
        let group = svg.append_with(
            Fragment::ROOT,
            "g",
            &[
                ("transform", &format!("translate({o}, {o})")),
                ("class", "basic label-container outer-path"),
            ],
        );
        let width = n(paint.width);
        for attrs in [
            [
                ("d", fill.as_str()),
                ("stroke", "none"),
                ("stroke-width", "0"),
                ("fill", paint.fill.as_str()),
            ]
            .as_slice(),
            &[
                ("d", stroke.as_str()),
                ("stroke", paint.stroke.as_str()),
                ("stroke-width", &width),
                ("fill", "none"),
                ("stroke-dasharray", "0 0"),
            ],
        ] {
            let path = svg.append_with(group, "path", attrs);
            if let Some(style) = &style {
                svg.attr(path, "style", style.as_str());
            }
        }
        let painted = Painted::Sketch { svg };
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        Ok((outline, painted))
    }

    /// `linedWaveEdgedRect`.
    pub(super) fn lined_wave_edged_rect(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
            label_tight,
            rough_size,
            ..
        } = state;
        let painted;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
        let (w, h) = (bw + px * 2.0, bh + py * 2.0);
        let amplitude = if neo { h / 4.0 } else { h / 8.0 };
        let final_h = h + amplitude;
        let left = -w / 2.0 - w / 2.0 * 0.1;
        let right = w / 2.0 + w / 2.0 * 0.1;
        let mut points = vec![(left, -final_h / 2.0), (left, final_h / 2.0)];
        points.extend(sine_wave(left, final_h / 2.0, right, final_h / 2.0, amplitude, 0.8)?);
        points.extend([
            (right, -final_h / 2.0),
            (left, -final_h / 2.0),
            (-w / 2.0, -final_h / 2.0),
            (-w / 2.0, final_h / 2.0 * 1.1),
            (-w / 2.0, -final_h / 2.0),
        ]);
        let (lx, ly) = label_origin(label);
        let t = (-w / 2.0 + padding + w / 2.0 * 0.1 / 2.0 - lx, -h / 2.0 + padding - amplitude - ly);
        *label_tight = true;
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        if hand_drawn {
            // `rc.polygon(points, userNodeOverrides(node, {}))`.
            let corners: Vec<[f64; 2]> = points.iter().map(|&(x, y)| [x, y]).collect();
            let (svg, own) = sketch(crate::svg::sketch::Shape::Polygon(&corners), &self.rough_paint(node)?)?;
            bounds.add(own.translated(0.0, -amplitude / 2.0));
            *rough_size = Some((own.w, own.h));
            painted = Painted::Sketch {
                svg: sketched(
                    &svg,
                    &[
                        ("class", Some("basic label-container outer-path")),
                        ("transform", Some(&format!("translate(0,{})", n(-amplitude / 2.0)))),
                    ],
                ),
            };
        } else {
            painted = self.rough_look(
                input,
                RoughDrawing {
                    paths: outer(vec![points.clone()]),
                    group: outer_group_at(format!("translate(0,{})", n(-amplitude / 2.0))),
                    kind: RoughKind::Polygon,
                    solid: None,
                    offset: (0.0, -amplitude / 2.0),
                },
                bounds,
                rough_size,
            )?;
        }
        Ok((Outline::Polygon(points), painted))
    }

    /// `taggedRect`.
    pub(super) fn tagged_rect(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, neo, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
        let h = bh + py * 2.0;
        let tag = TAG_RATIO * h;
        let w = bw + px * 2.0 + tag - tag;
        let (x, y) = (-w / 2.0, -h / 2.0);
        let rect = vec![
            (x - tag / 2.0, y),
            (x + w + tag / 2.0, y),
            (x + w + tag / 2.0, y + h),
            (x - tag / 2.0, y + h),
        ];
        let tag_points = vec![(x + w - tag / 2.0, y + h), (x + w + tag / 2.0, y + h), (x + w + tag / 2.0, y + h - tag)];
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: vec![
                    RoughPath {
                        points: rect.clone(),
                        nested: Some(vec![]),
                        closed: true,
                        filled: true,
                    },
                    RoughPath {
                        points: tag_points,
                        nested: None,
                        closed: true,
                        filled: true,
                    },
                ],
                group: outer_group(),
                kind: RoughKind::Path,
                solid: Some(1),
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(rect), painted))
    }

    /// `taggedWaveEdgedRectangle`.
    pub(super) fn tagged_wave_edged_rectangle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { label, bw, bh, padding, .. } = *input;
        let ShapeState {
            bounds,
            label_translate,
            label_tight,
            rough_size,
            ..
        } = state;
        let w = bw + padding * 2.0;
        let h = bh + padding * 2.0;
        let amplitude = h / 8.0;
        let (tag_w, tag_h) = (0.2 * w, 0.2 * h);
        let final_h = h + amplitude;
        let left = -w / 2.0 - w / 2.0 * 0.1;
        let right = w / 2.0 + w / 2.0 * 0.1;
        let mut points = vec![(left, final_h / 2.0)];
        points.extend(sine_wave(left, final_h / 2.0, right, final_h / 2.0, amplitude, 0.8)?);
        points.extend([(right, -final_h / 2.0), (left, -final_h / 2.0)]);
        let x = -w / 2.0 + w / 2.0 * 0.1;
        let y = -final_h / 2.0 - tag_h * 0.4;
        let mut tag_points = vec![(x + w - tag_w, (y + h) * 1.3), (x + w, y + h - tag_h), (x + w, (y + h) * 0.9)];
        tag_points.extend(sine_wave(x + w, (y + h) * 1.25, x + w - tag_w, (y + h) * 1.3, -h * 0.02, 0.5)?);
        let (lx, ly) = label_origin(label);
        let t = (-w / 2.0 + padding - lx, -h / 2.0 + padding - amplitude / 2.0 - ly);
        *label_tight = true;
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: vec![
                    RoughPath {
                        points: points.clone(),
                        nested: Some(vec![]),
                        closed: true,
                        filled: true,
                    },
                    RoughPath {
                        points: tag_points,
                        nested: None,
                        closed: true,
                        filled: true,
                    },
                ],
                group: outer_group_at(format!("translate(0,{})", n(-amplitude / 2.0))),
                kind: RoughKind::Path,
                solid: Some(1),
                offset: (0.0, -amplitude / 2.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points), painted))
    }

    /// `waveEdgedRectangle | multiWaveEdgedRectangle`.
    pub(super) fn wave_edged_rectangle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
            label_tight,
            rough_size,
            ..
        } = state;
        let (px, py) = if neo { (16.0, 12.0) } else { (padding, padding) };
        let multi = handler == "multiWaveEdgedRectangle";
        let w = bw + px * 2.0;
        let h = bh + py * if multi { 3.0 } else { 2.0 };
        let amplitude = if neo { h / 4.0 } else { h / 8.0 };
        let (lx, ly) = label_origin(label);
        let (paths, t, outline) = if multi {
            const OFFSET: f64 = 10.0;
            let final_h = h + amplitude / 2.0;
            let (x, y) = (-w / 2.0, -final_h / 2.0);
            let wave = sine_wave(x - OFFSET, y + final_h + OFFSET, x + w - OFFSET, y + final_h + OFFSET, amplitude, 0.8)?;
            let last = wave[wave.len() - 1].1;
            let mut outer = vec![(x - OFFSET, y + OFFSET), (x - OFFSET, y + final_h + OFFSET)];
            outer.extend(&wave);
            outer.extend([
                (x + w - OFFSET, last - OFFSET),
                (x + w, last - OFFSET),
                (x + w, last - 2.0 * OFFSET),
                (x + w + OFFSET, last - 2.0 * OFFSET),
                (x + w + OFFSET, y - OFFSET),
                (x + OFFSET, y - OFFSET),
                (x + OFFSET, y),
                (x, y),
                (x, y + OFFSET),
            ]);
            let inner = vec![
                (x, y + OFFSET),
                (x + w - OFFSET, y + OFFSET),
                (x + w - OFFSET, last - OFFSET),
                (x + w, last - OFFSET),
                (x + w, y),
                (x, y),
            ];
            let t = (-(bw / 2.0) - OFFSET - lx, -(bh / 2.0) + OFFSET - amplitude - ly);
            let paths = vec![
                RoughPath {
                    points: outer.clone(),
                    nested: None,
                    closed: true,
                    filled: true,
                },
                RoughPath {
                    points: inner,
                    nested: Some(vec![]),
                    closed: true,
                    filled: true,
                },
            ];
            (paths, t, outer)
        } else {
            let final_h = h + amplitude;
            let mut points = vec![(-w / 2.0, final_h / 2.0)];
            points.extend(sine_wave(-w / 2.0, final_h / 2.0, w / 2.0, final_h / 2.0, amplitude, 0.8)?);
            points.extend([(w / 2.0, -final_h / 2.0), (-w / 2.0, -final_h / 2.0)]);
            let t = (-w / 2.0 + padding - lx, -h / 2.0 + padding - amplitude - ly);
            *label_tight = true;
            (outer(vec![points.clone()]), t, points)
        };
        ensure!(w >= 14.0 || multi, "narrow wave-edged rectangles are not implemented");
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths,
                group: outer_group_at(format!("translate(0,{})", n(-amplitude / 2.0))),
                kind: RoughKind::Path,
                solid: None,
                offset: (0.0, -amplitude / 2.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(outline), painted))
    }

    /// `waveRectangle`.
    pub(super) fn wave_rectangle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, padding, neo, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let (px, py) = if neo { (16.0, 20.0) } else { (padding, padding) };
        let w = bw + px * 2.0;
        let h = bh + py;
        let amplitude = h / 8.0;
        let final_h = h + amplitude * 2.0;
        let mut points = vec![(-w / 2.0, final_h / 2.0)];
        points.extend(sine_wave(-w / 2.0, final_h / 2.0, w / 2.0, final_h / 2.0, amplitude, 1.0)?);
        points.push((w / 2.0, -final_h / 2.0));
        points.extend(sine_wave(w / 2.0, -final_h / 2.0, -w / 2.0, -final_h / 2.0, amplitude, -1.0)?);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![points.clone()]),
                group: vec![("class", "basic label-container".into())],
                kind: RoughKind::Path,
                solid: None,
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(points), painted))
    }

    /// `multiRect`.
    pub(super) fn multi_rect(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
        let offset = if neo { 10.0 } else { 5.0 };
        let w = (bw + px * 2.0 + 2.0 * offset) - 2.0 * offset;
        let h = (bh + py * 2.0 + 2.0 * offset) - 2.0 * offset;
        let (x, y) = (-w / 2.0, -h / 2.0);
        let outer_points = vec![
            (x - offset, y + offset),
            (x - offset, y + h + offset),
            (x + w - offset, y + h + offset),
            (x + w - offset, y + h),
            (x + w, y + h),
            (x + w, y + h - offset),
            (x + w + offset, y + h - offset),
            (x + w + offset, y - offset),
            (x + offset, y - offset),
            (x + offset, y),
            (x, y),
            (x, y + offset),
        ];
        let inner_points = vec![
            (x, y + offset),
            (x + w - offset, y + offset),
            (x + w - offset, y + h),
            (x + w, y + h),
            (x + w, y),
            (x, y),
        ];
        let (lx, ly) = label_origin(label);
        let t = (-(bw / 2.0) - offset - lx, -(bh / 2.0) + offset - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        let painted = self.rough_look(
            input,
            RoughDrawing {
                paths: outer(vec![outer_points.clone(), inner_points]),
                group: outer_group(),
                kind: RoughKind::Merged,
                solid: None,
                offset: (0.0, 0.0),
            },
            bounds,
            rough_size,
        )?;
        Ok((Outline::Polygon(outer_points), painted))
    }
}

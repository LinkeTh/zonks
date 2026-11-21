//! State diagram pseudo states and small symbols: start, end, fork/join,
//! choice, note, filled and crossed circles and anchors.
use super::super::geometry::{label_origin, path_from_points};
use super::super::rough::{RoughKind, append_paths, outer, outer_group, rough, sketch, sketch_into, sketched};
use super::super::style::{css_style, css_then_node_style, styles_to_strings};
use super::super::{Measure, Outline, Painted};
use super::{ShapeInput, ShapeState};
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};

impl Measure<'_> {
    /// `filledCircle`.
    pub(super) fn filled_circle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, hand_drawn, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        // `userNodeOverrides(node, { fillStyle: "solid" })` with
        // roughness 0 unless handDrawn, a 14 px circle.
        let mut paint = self.rough_paint(node)?;
        if !hand_drawn {
            paint.roughness = 0.0;
        }
        paint.fill_style = crate::svg::sketch::FillStyle::Solid;
        let (svg, b) = sketch(crate::svg::sketch::Shape::Circle([0.0, 0.0, 14.0]), &paint)?;
        bounds.add(b);
        *rough_size = Some((b.w, b.h));
        // Every path: `fill: ${nodeBorder} !important;`, replaced (not
        // handDrawn) by non-empty `cssStyles`, then by the node styles.
        let border = self.config["themeVariables"]["nodeBorder"]
            .as_str()
            .context("themeVariables.nodeBorder")?;
        let (_, node_styles) = styles_to_strings(node);
        let style = if hand_drawn {
            format!("fill: {border} !important;")
        } else if !node_styles.is_empty() {
            node_styles
        } else {
            match node.css_styles.as_deref() {
                Some(css) if !css.is_empty() => css.join(","),
                _ => format!("fill: {border} !important;"),
            }
        };
        let mut fragment = Fragment::new();
        sketch_into(&mut fragment, Fragment::ROOT, &svg, &[], Some(&style));
        let painted = Painted::Sketch { svg: fragment };
        Ok((Outline::Circle(7.0), painted))
    }

    /// `crossedCircle`.
    pub(super) fn crossed_circle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, hand_drawn, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        // `userNodeOverrides(node, {})` with roughness 0 and a solid
        // fill unless handDrawn: a 60 px circle, then `createLine(30)`
        // inserted into its group.
        const R: f64 = 30.0;
        if hand_drawn {
            let paint = self.rough_paint(node)?;
            let (circle, circle_box) = sketch(crate::svg::sketch::Shape::Circle([0.0, 0.0, R * 2.0]), &paint)?;
            let (c, s) = (
                zonks_num::math::cos(std::f64::consts::PI / 4.0),
                zonks_num::math::sin(std::f64::consts::PI / 4.0),
            );
            // `createLine(30)`, its line break and indentation included.
            let d = format!(
                "M {},{} L {},{}\n                   M {},{} L {},{}",
                n(-R * c),
                n(R * s),
                n(R * c),
                n(-R * s),
                n(R * c),
                n(R * s),
                n(-R * c),
                n(-R * s)
            );
            let (line, line_box) = sketch(crate::svg::sketch::Shape::Path(&d), &paint)?;
            let own = crate::svg::path::union(circle_box, line_box);
            bounds.add(own);
            *rough_size = Some((own.w, own.h));
            // No styles on the paths under handDrawn.
            let mut svg = sketched(&circle, &[("class", Some("outer-path"))]);
            let group = svg.children(Fragment::ROOT)[0];
            sketch_into(&mut svg, group, &line, &[], None);
            return Ok((Outline::Circle(R), Painted::Sketch { svg }));
        }
        let mut paint = self.rough_paint(node)?;
        paint.roughness = 0.0;
        paint.fill_style = crate::svg::sketch::FillStyle::Solid;
        ensure!(
            !["none", "transparent", ""].contains(&paint.fill.as_str()) && paint.stroke != "none",
            "crossed circles without fill or stroke are not implemented"
        );
        let (circle, circle_box) = sketch(crate::svg::sketch::Shape::Circle([0.0, 0.0, R * 2.0]), &paint)?;
        let (c, s) = (
            zonks_num::math::cos(std::f64::consts::PI / 4.0),
            zonks_num::math::sin(std::f64::consts::PI / 4.0),
        );
        // `M Q2 L Q4 M Q1 L Q3`: two subpaths of two points, so
        // the solid fill (`solidFillPolygon`) has no operations.
        let stroke = format!(
            "{} {}",
            crate::diagrams::graph::measure::line_path(-R * c, R * s, R * c, -R * s),
            crate::diagrams::graph::measure::line_path(R * c, R * s, -R * c, -R * s)
        );
        let b = crate::svg::path::bounding_box(&stroke);
        let own = crate::svg::path::union(circle_box, b);
        bounds.add(own);
        *rough_size = Some((own.w, own.h));
        let style = css_then_node_style(node);
        let style = style.as_deref();
        let mut svg = Fragment::new();
        let group = svg.append_with(Fragment::ROOT, "g", &[("class", "outer-path")]);
        append_paths(&mut svg, group, &circle, style);
        let lines = svg.append(group, "g");
        let width = n(paint.width);
        for attrs in [
            [("d", ""), ("stroke", "none"), ("stroke-width", "0"), ("fill", paint.fill.as_str())].as_slice(),
            &[
                ("d", stroke.as_str()),
                ("stroke", paint.stroke.as_str()),
                ("stroke-width", &width),
                ("fill", "none"),
                ("stroke-dasharray", "0 0"),
            ],
        ] {
            let path = svg.append_with(lines, "path", attrs);
            if let Some(style) = style {
                svg.attr(path, "style", style);
            }
        }
        let painted = Painted::Sketch { svg };
        Ok((Outline::Circle(R), painted))
    }

    /// `stateEnd`.
    pub(super) fn state_end(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, hand_drawn, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        // `userNodeOverrides(node, {})` with roughness 0 and a solid
        // fill: the 14 px outer circle in the line colour, the 5 px
        // inner one filled with the state border, inserted into it.
        let theme = &self.config["themeVariables"];
        let color = |key: &str| theme[key].as_str().map(str::to_owned);
        // HandDrawn: roughjs's roughness and hachures, the inner
        // circle still solid.
        let mut outer = self.rough_paint(node)?;
        if !hand_drawn {
            outer.roughness = 0.0;
            outer.fill_style = crate::svg::sketch::FillStyle::Solid;
        }
        outer.stroke = color("lineColor").context("themeVariables.lineColor")?;
        outer.width = 2.0;
        let inner_fill = color("stateBorder")
            .or_else(|| color("nodeBorder"))
            .context("themeVariables.nodeBorder")?;
        let mut inner = self.rough_paint(node)?;
        if !hand_drawn {
            inner.roughness = 0.0;
        }
        inner.fill_style = crate::svg::sketch::FillStyle::Solid;
        inner.fill = inner_fill.clone();
        inner.stroke = inner_fill;
        inner.width = 2.0;
        use crate::svg::sketch::Shape;
        let (outer_svg, outer_box) = sketch(Shape::Circle([0.0, 0.0, 14.0]), &outer)?;
        let (inner_svg, inner_box) = sketch(Shape::Circle([0.0, 0.0, 14.0 * 5.0 / 14.0]), &inner)?;
        let own = crate::svg::path::union(outer_box, inner_box);
        bounds.add(own);
        *rough_size = Some((own.w, own.h));
        // `intersect.circle(node, node.width / 2)` after
        // `updateNodeBounds`: the roughjs group's width.
        let radius = own.w / 2.0;
        let style = css_then_node_style(node);
        let style = style.as_deref();
        // The outer circle's paths, then the inner circle in its group.
        let body = |dom: &mut Dom, parent: NodeId| {
            append_paths(dom, parent, &outer_svg, style);
            sketch_into(dom, parent, &inner_svg, &[], style);
        };
        // The handDrawn circle group has no class and no shadow.
        let mut fragment = Fragment::new();
        let painted = if hand_drawn {
            let g = fragment.append(Fragment::ROOT, "g");
            body(&mut fragment, g);
            Painted::Sketch { svg: fragment }
        } else {
            body(&mut fragment, Fragment::ROOT);
            Painted::StateEnd { body: fragment }
        };
        Ok((Outline::Circle(radius), painted))
    }

    /// `stateStart` (handDrawn).
    pub(super) fn state_start_sketch(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        // `rc.circle(0, 0, 14, solidStateFill(lineColor))`: the
        // line colour as fill and stroke, hachures at 120°, roughjs's
        // default stroke width and no line dashes.
        let color = self.config["themeVariables"]["lineColor"]
            .as_str()
            .context("themeVariables.lineColor")?
            .to_owned();
        let paint = crate::svg::sketch::Paint {
            seed: self.rough_paint(node)?.seed,
            roughness: 0.7,
            fill: color.clone(),
            fill_style: crate::svg::sketch::FillStyle::Hachure,
            stroke: color,
            width: 1.0,
            stroke_line_dash: None,
            fill_line_dash: None,
            hachure_angle: 120.0,
            hachure_gap: 1.5,
        };
        let (svg, own) = sketch(crate::svg::sketch::Shape::Circle([0.0, 0.0, 14.0]), &paint)?;
        bounds.add(own);
        *rough_size = Some((own.w, own.h));
        let painted = Painted::Sketch {
            svg: sketched(
                &svg,
                &[
                    ("class", Some("state-start")),
                    ("r", Some("7")),
                    ("width", Some("14")),
                    ("height", Some("14")),
                ],
            ),
        };
        // `intersect.circle(node, node.width / 2)` after
        // `updateNodeBounds`: the roughjs group's width.
        Ok((Outline::Circle(own.w / 2.0), painted))
    }

    /// `stateStart`.
    pub(super) fn state_start(&self, _input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeState { bounds, .. } = state;
        // `node.width`/`node.height` are unset for vertices: 14.
        bounds.rect(-7.0, -7.0, 14.0, 14.0);
        let painted = Painted::StateStart;
        Ok((Outline::Circle(7.0), painted))
    }

    /// `forkJoin`.
    pub(super) fn fork_join(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, dir, hand_drawn, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let mut painted;
        let (w, h) = if matches!(dir, Some("LR" | "RL")) { (10.0, 70.0) } else { (70.0, 10.0) };
        let (x, y) = (-w / 2.0, -h / 2.0);
        let points = vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        let line = self.config["themeVariables"]["lineColor"]
            .as_str()
            .context("themeVariables.lineColor")?
            .to_owned();
        if hand_drawn {
            // `rc.rectangle` with `userNodeOverrides(node, {stroke:
            // lineColor, fill: lineColor})`, no styles on its paths.
            let mut paint = self.rough_paint(node)?;
            (paint.fill, paint.stroke) = (line.clone(), line);
            let (svg, own) = sketch(crate::svg::sketch::Shape::Rectangle([x, y, w, h]), &paint)?;
            bounds.add(own);
            *rough_size = Some((own.w, own.h));
            return Ok((Outline::Rect, Painted::Sketch { svg: sketched(&svg, &[]) }));
        }
        painted = rough(outer(vec![points]), vec![], RoughKind::Rectangle, (0.0, 0.0), bounds, rough_size);
        if let Painted::Rough { colors, .. } = &mut painted {
            *colors = Some((line.clone(), line));
        }
        Ok((Outline::Rect, painted))
    }

    /// `anchor`.
    pub(super) fn anchor(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, hand_drawn, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        // `userNodeOverrides(node, {fill: "black", stroke: "none",
        // fillStyle: "solid"})`, roughness 0 unless handDrawn: a filled
        // 2 px circle.
        let mut paint = self.rough_paint(node)?;
        if !hand_drawn {
            paint.roughness = 0.0;
        }
        paint.fill = "black".into();
        paint.stroke = "none".into();
        paint.fill_style = crate::svg::sketch::FillStyle::Solid;
        let (svg, own) = sketch(crate::svg::sketch::Shape::Circle([0.0, 0.0, 2.0]), &paint)?;
        bounds.add(own);
        *rough_size = Some((own.w, own.h));
        // `class="anchor"`, and the `cssStyles` array's `toString()`.
        let painted = Painted::Sketch {
            svg: sketched(&svg, &[("class", Some("anchor")), ("style", css_style(node).as_deref())]),
        };
        Ok((Outline::Circle(1.0), painted))
    }

    /// `choice`.
    pub(super) fn choice(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeState { bounds, rough_size, .. } = state;
        let node = input.node;
        let s = 28.0;
        let points = vec![(0.0, s / 2.0), (s / 2.0, 0.0), (0.0, -s / 2.0), (-s / 2.0, 0.0)];
        if input.hand_drawn {
            // `rc.path(createPathFromPoints(points))` without styles; the
            // node takes the group's box (`insertMeasuredNode` replaces the
            // handler's 28 px).
            let (svg, own) = sketch(crate::svg::sketch::Shape::Path(&path_from_points(&points)), &self.rough_paint(node)?)?;
            bounds.add(own);
            *rough_size = Some((own.w, own.h));
            return Ok((Outline::Polygon(points), Painted::Sketch { svg: sketched(&svg, &[]) }));
        }
        let painted = rough(outer(vec![points.clone()]), vec![], RoughKind::Path, (0.0, 0.0), bounds, rough_size);
        Ok((Outline::Polygon(points), painted))
    }

    /// `note`.
    pub(super) fn note(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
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
            label_class,
            rough_size,
            ..
        } = state;
        let mut painted;
        let pad = node.padding.as_f64().unwrap_or(0.0);
        let (w, h) = (bw + pad * 2.0, bh + pad * 2.0);
        let (x, y) = (-w / 2.0, -h / 2.0);
        let points = vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        let theme = &self.config["themeVariables"];
        let color = |key: &str| -> Result<String> { Ok(theme[key].as_str().with_context(|| format!("themeVariables.{key}"))?.to_owned()) };
        let colors = (color("noteBkgColor")?, color("noteBorderColor")?);
        let (lx, ly) = label_origin(label);
        let t = (-bw / 2.0 - lx, -(bh / 2.0) - ly);
        bounds.label_at(label, t.0, t.1);
        *label_translate = Some(t);
        *label_class = "label noteLabel";
        if hand_drawn {
            // `userNodeOverrides(node, {fill, stroke})`: the note
            // colours win over the node's styles.
            let mut paint = self.rough_paint(node)?;
            (paint.fill, paint.stroke) = colors;
            let (svg, own) = sketch(crate::svg::sketch::Shape::Rectangle([x, y, w, h]), &paint)?;
            bounds.add(own);
            *rough_size = Some((own.w, own.h));
            painted = Painted::Sketch {
                svg: sketched(&svg, &[("class", Some("basic label-container outer-path"))]),
            };
        } else {
            painted = rough(outer(vec![points]), outer_group(), RoughKind::Rectangle, (0.0, 0.0), bounds, rough_size);
            if let Painted::Rough { colors: c, .. } = &mut painted {
                *c = Some(colors);
            }
        }
        Ok((Outline::Rect, painted))
    }
}

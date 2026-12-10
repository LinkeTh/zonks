//! Shapes drawn from a look's symbols (`crate::looks`), fitted to the
//! measured node: the ordinary shapes, the BPMN elements and the icon frames.
use super::super::geometry::label_origin;
use super::super::rough::{polyline, styles_map};
use super::super::style::styles_to_strings;
use super::{Measure, Outline, Painted, ShapeInput, ShapeState};
use crate::looks::{Style, Symbol};
use crate::output::dom::Fragment;
use anyhow::{Context, Result};

mod bpmn;
mod media;

/// Fit the layout's measured text into the profile's clear label window.
fn fit_label(input: &ShapeInput<'_>, symbol: Symbol, min_width: f64, min_height: f64) -> (f64, f64) {
    let [x0, y0, x1, y1] = symbol.bounds;
    let [l, t, r, b] = symbol.label;
    let padding = input.padding.max(0.0);
    let floor = if input.node.label.is_empty() || matches!(input.handler, "circle" | "doublecircle") {
        min_width
    } else {
        min_width.max(input.node.min_width.as_ref().and_then(|v| v.as_f64()).unwrap_or(0.0))
    };
    (
        (input.bw * (x1 - x0) / (r - l) + padding).max(input.bw + 2.0 * padding).max(floor),
        (input.bh * (y1 - y0) / (b - t) + padding).max(input.bh + 2.0 * padding).max(min_height),
    )
}

fn place_label(input: &ShapeInput<'_>, state: &mut ShapeState, symbol: Symbol, width: f64, height: f64) {
    let [x0, y0, x1, y1] = symbol.bounds;
    let [l, t, r, b] = symbol.label;
    let cx = (l + r - x0 - x1) / (2.0 * (x1 - x0)) * width;
    let cy = (t + b - y0 - y1) / (2.0 * (y1 - y0)) * height;
    position_label(input, state, cx, cy);
}

pub(super) fn position_label(input: &ShapeInput<'_>, state: &mut ShapeState, cx: f64, cy: f64) {
    let (ox, oy) = label_origin(input.label);
    let at = (cx - input.bw / 2.0 - ox, cy - input.bh / 2.0 - oy);
    state.bounds.label_at(input.label, at.0, at.1);
    state.label_translate = Some(at);
}

/// Give open shapes and external captions a clickable surface across their reserved box.
fn hit_area(fragment: &mut Fragment, w: f64, h: f64) {
    use crate::svg::common::number as n;
    fragment.append_with(
        Fragment::ROOT,
        "rect",
        &[
            ("class", "symbol-bounds"),
            ("x", &n(-w / 2.0)),
            ("y", &n(-h / 2.0)),
            ("width", &n(w)),
            ("height", &n(h)),
            ("opacity", "0"),
            ("pointer-events", "all"),
            ("aria-hidden", "true"),
        ],
    );
}

fn vertical_bar(input: &ShapeInput<'_>) -> bool {
    input.handler == "forkJoin" && matches!(input.dir, Some("LR" | "RL"))
}

impl Measure<'_> {
    /// A shape drawn from its symbol: BPMN elements and icon frames keep
    /// their own sizes and captions.
    pub(super) fn symbol_shape(&self, input: &ShapeInput<'_>, state: &mut ShapeState, symbol: Symbol) -> Result<(Outline, Painted)> {
        if input.handler.starts_with("bpmn") {
            return self.symbol_bpmn(input, state, symbol);
        }
        if matches!(input.handler, "icon" | "iconSquare" | "iconRounded" | "iconCircle") {
            return self.symbol_media(input, state, symbol);
        }
        let (w, h) = match input.handler {
            "anchor" => (2.0, 2.0),
            "filledCircle" | "stateStart" | "stateEnd" => (14.0, 14.0),
            "crossedCircle" => (60.0, 60.0),
            "choice" => (28.0, 28.0),
            "hourglass" => (30.0, 30.0),
            "lightningBolt" => (35.0, 70.0),
            "forkJoin" if vertical_bar(input) => (10.0, 70.0),
            "forkJoin" => (70.0, 10.0),
            "person" => (80.0, 60.0),
            _ => {
                let (w, h) = fit_label(input, symbol, input.pw.max(2.0), input.ph.max(2.0));
                if matches!(input.handler, "circle" | "doublecircle") {
                    (w.max(h), w.max(h))
                } else {
                    (w, h)
                }
            }
        };
        let (svg, points) = self.symbol_layers(input, symbol, w, h)?;
        if input.handler == "person" {
            let band = if input.bh > 0.0 && !input.node.label.is_empty() {
                input.bh + 6.0
            } else {
                0.0
            };
            if band > 0.0 {
                position_label(input, state, 0.0, (h + input.bh) / 2.0 + 6.0);
            }
            let (width, height) = (w.max(input.bw), h + 2.0 * band);
            state.bounds.rect(-width / 2.0, -height / 2.0, width, height);
            let mut before = Fragment::new();
            if band > 0.0 {
                hit_area(&mut before, width, height);
            }
            before.append_fragment(Fragment::ROOT, &svg);
            return Ok((
                Outline::BodyPolygon { w, h, points },
                Painted::Split {
                    before,
                    after: Fragment::new(),
                },
            ));
        }
        state.bounds.rect(-w / 2.0, -h / 2.0, w, h);
        if input.handler == "note" {
            state.label_class = "label noteLabel";
        }
        if matches!(input.handler, "stateStart" | "stateEnd") {
            state.group_class = Some(format!("node {}", input.node.css_classes).trim_end().to_owned());
        }
        place_label(input, state, symbol, w, h);
        Ok((Outline::Polygon(points), Painted::Sketch { svg }))
    }

    fn symbol_layers(&self, input: &ShapeInput<'_>, symbol: Symbol, w: f64, h: f64) -> Result<(Fragment, Vec<(f64, f64)>)> {
        let [x0, y0, x1, y1] = symbol.bounds;
        let vertical = vertical_bar(input);
        let transform = |points: &[(f64, f64)]| -> Vec<(f64, f64)> {
            points
                .iter()
                .map(|&(x, y)| {
                    let (u, v) = ((x - x0) / (x1 - x0) - 0.5, (y - y0) / (y1 - y0) - 0.5);
                    if vertical { (-v * w, u * h) } else { (u * w, v * h) }
                })
                .collect()
        };
        let mut svg = Fragment::new();
        if !symbol.layers.is_empty() && symbol.layers.iter().all(|l| l.style == Style::Line) {
            hit_area(&mut svg, w, h);
        }
        let theme = &self.config["themeVariables"];
        let styles = styles_to_strings(input.node).1;
        let style_map = styles_map(input.node);
        let override_color = |key| style_map.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        let note = input.handler == "note";
        let state_color = matches!(input.handler, "stateStart" | "stateEnd" | "forkJoin" | "anchor");
        let stroke_key = if note {
            "noteBorderColor"
        } else if state_color {
            "lineColor"
        } else {
            "nodeBorder"
        };
        let stroke = override_color("stroke")
            .or_else(|| theme[stroke_key].as_str())
            .with_context(|| format!("themeVariables.{stroke_key}"))?;
        let state_border = theme["stateBorder"].as_str().or_else(|| theme["nodeBorder"].as_str()).unwrap_or(stroke);
        let note_fill = if note {
            Some(theme["noteBkgColor"].as_str().context("themeVariables.noteBkgColor")?)
        } else {
            None
        };
        if !styles.is_empty() && classic_sketch(input.handler) {
            // The classic handlers validate the node's styles with the paint parser.
            self.rough_paint(input.node)?;
        }
        let rect = matches!(
            input.handler,
            "squareRect" | "roundedRect" | "datastore" | "text" | "composite" | "bpmnActivity" | "iconSquare" | "iconRounded"
        );
        for (index, layer) in symbol.layers.iter().enumerate() {
            let points = transform(layer.points);
            let class = match layer.style {
                Style::Body if rect => "basic label-container symbol-body symbol-rect",
                Style::Body => "basic label-container symbol-body",
                Style::Solid => "basic label-container symbol-solid",
                Style::Line => "symbol-line",
                Style::Facet => "symbol-facet",
                Style::Ring => "symbol-ring",
            };
            let outline = match (input.handler, layer.style) {
                ("anchor", _) => override_color("stroke").unwrap_or("none"),
                ("stateEnd", Style::Solid) => override_color("stroke").unwrap_or(state_border),
                _ => stroke,
            };
            let fill = match layer.style {
                Style::Line | Style::Ring => Some("none"),
                Style::Facet => Some(stroke),
                Style::Solid if index == 0 => Some(override_color("fill").unwrap_or(stroke)),
                Style::Solid => Some(override_color("fill").unwrap_or(outline)),
                Style::Body => None,
            };
            let element = if layer.style == Style::Line {
                svg.append_with(Fragment::ROOT, "path", &[("class", class), ("d", &polyline(&points, false))])
            } else {
                let mut coords = String::new();
                for (i, (x, y)) in points.iter().enumerate() {
                    if i != 0 {
                        coords.push(' ');
                    }
                    zonks_num::number::push_finite(&mut coords, *x);
                    coords.push(',');
                    zonks_num::number::push_finite(&mut coords, *y);
                }
                svg.append_with(Fragment::ROOT, "polygon", &[("class", class), ("points", &coords)])
            };
            let mut style = String::new();
            if state_color {
                style.push_str(&format!("stroke:{outline};"));
            }
            if let Some(note_fill) = note_fill {
                style.push_str(&format!("fill:{note_fill};stroke:{stroke};"));
            }
            if let Some(width) = match input.handler {
                "stateEnd" => Some("2"),
                "bpmnStart" => Some("1.6"),
                "bpmnIntermediate" | "bpmnBoundary" => Some("1.4"),
                "bpmnEnd" => Some("3.4"),
                _ => None,
            } {
                style.push_str(&format!("stroke-width:{width}px;"));
            }
            style.push_str(&styles);
            if let Some(fill) = fill {
                style.push_str(&format!(";fill:{fill} !important"));
            }
            if layer.style == Style::Facet {
                style.push_str(";fill-opacity:0.4;stroke-width:1.3px");
            }
            if !style.is_empty() {
                svg.attr(element, "style", style.trim_start_matches(';'));
            }
        }
        Ok((svg, transform(symbol.contour)))
    }
}

/// These classic handlers used the seeded sketch paint's style parser as well.
fn classic_sketch(handler: &str) -> bool {
    matches!(
        handler,
        "shadedProcess"
            | "triangle"
            | "flippedTriangle"
            | "slopedRect"
            | "trapezoidalPentagon"
            | "lightningBolt"
            | "curvedTrapezoid"
            | "halfRoundedRectangle"
            | "dividedRectangle"
            | "hourglass"
            | "bowTieRect"
            | "curlyBraceLeft"
            | "curlyBraceRight"
            | "curlyBraces"
            | "linedWaveEdgedRect"
            | "taggedRect"
            | "taggedWaveEdgedRectangle"
            | "waveEdgedRectangle"
            | "multiWaveEdgedRectangle"
            | "waveRectangle"
            | "multiRect"
            | "filledCircle"
            | "crossedCircle"
            | "anchor"
    )
}

#[cfg(test)]
mod tests;

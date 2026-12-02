//! Mermaid's radar diagram (`diagrams/radar`): the radar grammar into
//! `radarDb` (`parser.rs`), drawn as `radar/renderer.ts` does (no text measurement).
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::f64::consts::PI;

mod parser;

use parser::{Axis, Curve};

/// `RadarOptions`.
struct Options {
    show_legend: bool,
    ticks: f64,
    max: Option<f64>,
    min: f64,
    polygon: bool,
}

/// `Required<RadarDiagramConfig>` (the numbers renderer arithmetic uses).
struct Config {
    width: f64,
    height: f64,
    margin_top: f64,
    margin_right: f64,
    margin_bottom: f64,
    margin_left: f64,
    axis_scale_factor: f64,
    axis_label_factor: f64,
    curve_tension: f64,
    use_max_width: bool,
}

impl Config {
    /// `cleanAndMerge({...DEFAULT_RADAR_CONFIG, ...getConfig().radar})`.
    fn new(radar: &Value) -> Result<Self> {
        let number = |key: &str, default: f64| -> Result<f64> {
            match radar.get(key) {
                None | Some(Value::Null) => Ok(default),
                Some(Value::Number(n)) => n.as_f64().context("number"),
                // Strings would concatenate in upstream's arithmetic.
                Some(other) => bail!("non-numeric radar.{key} {other} is not implemented"),
            }
        };
        Ok(Self {
            width: number("width", 600.0)?,
            height: number("height", 600.0)?,
            margin_top: number("marginTop", 50.0)?,
            margin_right: number("marginRight", 50.0)?,
            margin_bottom: number("marginBottom", 50.0)?,
            margin_left: number("marginLeft", 50.0)?,
            axis_scale_factor: number("axisScaleFactor", 1.0)?,
            axis_label_factor: number("axisLabelFactor", 1.05)?,
            curve_tension: number("curveTension", 0.17)?,
            // `config.useMaxWidth ?? true`, then a truthiness test.
            use_max_width: match radar.get("useMaxWidth") {
                None | Some(Value::Null) => true,
                Some(v) => crate::config::js::truthy(v),
            },
        })
    }
}

/// The renderer's view of the parsed options.
fn options(o: &parser::Options) -> Options {
    Options {
        show_legend: o.show_legend,
        ticks: o.ticks,
        max: o.max,
        min: o.min,
        polygon: o.graticule == "polygon",
    }
}

/// `relativeRadius`.
fn relative_radius(value: f64, min: f64, max: f64, radius: f64) -> f64 {
    use zonks_num::math::{max as js_max, min as js_min};
    let clipped = js_min(js_max(value, min), max);
    (radius * (clipped - min)) / (max - min)
}

/// `closedRoundCurve`.
fn closed_round_curve(points: &[(f64, f64)], tension: f64) -> String {
    let n = points.len();
    let mut d = format!("M{},{}", num(points[0].0), num(points[0].1));
    for i in 0..n {
        let p0 = points[(i + n - 1) % n];
        let p1 = points[i];
        let p2 = points[(i + 1) % n];
        let p3 = points[(i + 2) % n];
        let cp1 = (p1.0 + (p2.0 - p0.0) * tension, p1.1 + (p2.1 - p0.1) * tension);
        let cp2 = (p2.0 - (p3.0 - p1.0) * tension, p2.1 - (p3.1 - p1.1) * tension);
        d += &format!(
            " C{},{} {},{} {},{}",
            num(cp1.0),
            num(cp1.1),
            num(cp2.0),
            num(cp2.1),
            num(p2.0),
            num(p2.1)
        );
    }
    format!("{d} Z")
}

fn angle_of(i: usize, count: usize) -> f64 {
    (2.0 * i as f64 * PI) / count as f64 - PI / 2.0
}

/// `(2 * Math.PI * i) / numAxes - Math.PI / 2` (the curves' order).
fn curve_angle(i: usize, count: usize) -> f64 {
    (2.0 * PI * i as f64) / count as f64 - PI / 2.0
}

fn cos(a: f64) -> f64 {
    zonks_num::math::cos(a)
}

fn sin(a: f64) -> f64 {
    zonks_num::math::sin(a)
}

fn draw_graticule(dom: &mut Dom, g: NodeId, count: usize, radius: f64, o: &Options) {
    // Without axes Mermaid writes polygons with `points=""`: draw none.
    if o.polygon && count == 0 {
        return;
    }
    let mut i = 0.0;
    while i < o.ticks {
        let r = (radius * (i + 1.0)) / o.ticks;
        if o.polygon {
            let points = (0..count)
                .map(|j| {
                    let a = angle_of(j, count);
                    format!("{},{}", num(r * cos(a)), num(r * sin(a)))
                })
                .collect::<Vec<_>>()
                .join(" ");
            let p = dom.append(g, "polygon");
            dom.attr(p, "points", points);
            dom.attr(p, "class", "radarGraticule");
        } else {
            let c = dom.append(g, "circle");
            dom.attr(c, "r", num(r));
            dom.attr(c, "class", "radarGraticule");
        }
        i += 1.0;
    }
}

fn draw_axes(dom: &mut Dom, g: NodeId, axes: &[Axis], radius: f64, c: &Config) {
    let count = axes.len();
    for (i, axis) in axes.iter().enumerate() {
        let a = angle_of(i, count);
        let (cos_a, sin_a) = (cos(a), sin(a));
        let l = dom.append(g, "line");
        dom.attr(l, "x1", "0");
        dom.attr(l, "y1", "0");
        dom.attr(l, "x2", num(radius * c.axis_scale_factor * cos_a));
        dom.attr(l, "y2", num(radius * c.axis_scale_factor * sin_a));
        dom.attr(l, "class", "radarAxisLine");
        let anchor = if cos_a > 0.01 {
            "start"
        } else if cos_a < -0.01 {
            "end"
        } else {
            "middle"
        };
        let baseline = if sin_a > 0.01 {
            "hanging"
        } else if sin_a < -0.01 {
            "auto"
        } else {
            "central"
        };
        let pad = 4.0;
        let t = dom.append(g, "text");
        dom.text(t, &axis.label);
        dom.attr(t, "x", num(radius * c.axis_label_factor * cos_a + pad * cos_a));
        dom.attr(t, "y", num(radius * c.axis_label_factor * sin_a + pad * sin_a));
        dom.attr(t, "text-anchor", anchor);
        dom.attr(t, "dominant-baseline", baseline);
        dom.attr(t, "class", "radarAxisLabel");
    }
}

#[expect(clippy::too_many_arguments)]
fn draw_curves(dom: &mut Dom, g: NodeId, count: usize, curves: &[Curve], min: f64, max: f64, polygon: bool, c: &Config) {
    let radius = c.width.min(c.height) / 2.0;
    for (index, curve) in curves.iter().enumerate() {
        if curve.entries.len() != count {
            continue;
        }
        let points: Vec<(f64, f64)> = curve
            .entries
            .iter()
            .enumerate()
            .map(|(i, &entry)| {
                let a = curve_angle(i, count);
                let r = relative_radius(entry, min, max, radius);
                (r * cos(a), r * sin(a))
            })
            .collect();
        if polygon {
            let p = dom.append(g, "polygon");
            dom.attr(
                p,
                "points",
                points.iter().map(|p| format!("{},{}", num(p.0), num(p.1))).collect::<Vec<_>>().join(" "),
            );
            dom.attr(p, "class", format!("radarCurve-{index}"));
        } else {
            let p = dom.append(g, "path");
            dom.attr(p, "d", closed_round_curve(&points, c.curve_tension));
            dom.attr(p, "class", format!("radarCurve-{index}"));
        }
    }
}

fn draw_legend(dom: &mut Dom, g: NodeId, curves: &[Curve], show: bool, c: &Config) {
    if !show {
        return;
    }
    let x = ((c.width / 2.0 + c.margin_right) * 3.0) / 4.0;
    let y = (-(c.height / 2.0 + c.margin_top) * 3.0) / 4.0;
    for (index, curve) in curves.iter().enumerate() {
        let item = dom.append(g, "g");
        dom.attr(item, "transform", format!("translate({}, {})", num(x), num(y + index as f64 * 20.0)));
        let r = dom.append(item, "rect");
        dom.attr(r, "width", "12");
        dom.attr(r, "height", "12");
        dom.attr(r, "class", format!("radarLegendBox-{index}"));
        let t = dom.append(item, "text");
        dom.attr(t, "x", "16");
        dom.attr(t, "y", "0");
        dom.attr(t, "class", "radarLegendText");
        dom.text(t, &curve.label);
    }
}

pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig) -> Result<String> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let (common, axes, curves) = (db.common, db.axes, db.curves);
    let options = options(&db.options);
    let c = Config::new(&cfg["radar"])?;

    let mut dom = crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?;
    let root = Dom::ROOT;
    // `drawFrame`.
    let total_width = c.width + c.margin_left + c.margin_right;
    let total_height = c.height + c.margin_top + c.margin_bottom;
    crate::diagrams::document::configure_size(&mut dom, root, c.use_max_width, total_width, total_height);
    dom.attr(root, "viewBox", format!("0 0 {} {}", num(total_width), num(total_height)));
    dom.attr(root, "overflow", "visible");
    let g = dom.append(root, "g");
    dom.attr(
        g,
        "transform",
        format!(
            "translate({}, {})",
            num(c.margin_left + c.width / 2.0),
            num(c.margin_top + c.height / 2.0)
        ),
    );
    let min = options.min;
    let max = match options.max {
        Some(m) => m,
        None => zonks_num::math::max_of(curves.iter().map(|c| zonks_num::math::max_of(c.entries.iter().copied()))),
    };
    ensure!(
        // draw_curves skips curves whose entry count differs from the axis count
        max != min || !curves.iter().any(|c| !c.entries.is_empty() && c.entries.len() == axes.len()),
        "a radar whose max equals its min ({}) (where Mermaid writes NaN) is not implemented",
        num(max)
    );
    let radius = c.width.min(c.height) / 2.0;
    draw_graticule(&mut dom, g, axes.len(), radius, &options);
    draw_axes(&mut dom, g, &axes, radius, &c);
    draw_curves(&mut dom, g, axes.len(), &curves, min, max, options.polygon, &c);
    draw_legend(&mut dom, g, &curves, options.show_legend, &c);
    let t = dom.append(g, "text");
    dom.attr(t, "class", "radarTitle");
    dom.text(t, &common.title);
    dom.attr(t, "x", "0");
    dom.attr(t, "y", num(-c.height / 2.0 - c.margin_top));

    // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`.
    crate::diagrams::document::a11y(&mut dom, root, id, "radar", &common.acc_title, &common.acc_description);
    Ok(crate::diagrams::document::finish(&dom, root))
}

//! Mermaid's radar diagram (`diagrams/radar`): the radar grammar into
//! `radarDb` (`parser.rs`), drawn as `radar/renderer.ts` does. Unset
//! margins grow with the measured axis labels, legend and title
//! ([`crate::config::zonks_defaults::radar_margin`]).
use crate::config::zonks_defaults::radar_margin;
use crate::diagrams::label::{self, LabelText};
use crate::output::dom::{Dom, NodeId, num};
use crate::output::svg_text::TextLabel;
use crate::svg::Bounds;
use crate::text::fonts::FontBook;
use crate::text::inline;
use anyhow::Result;
use serde_json::Value;
use std::f64::consts::PI;

mod paint;
mod parser;

use paint::Theme;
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
        // A value that is not a number is the default.
        let number = |key: &str, default: f64| crate::config::number_or(radar.get(key), default);
        Ok(Self {
            width: number("width", 600.0),
            height: number("height", 600.0),
            margin_top: number("marginTop", 50.0),
            margin_right: number("marginRight", 50.0),
            margin_bottom: number("marginBottom", 50.0),
            margin_left: number("marginLeft", 50.0),
            axis_scale_factor: number("axisScaleFactor", 1.0),
            axis_label_factor: number("axisLabelFactor", 1.05),
            curve_tension: number("curveTension", 0.17),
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
    // `max = min`: every curve at the centre (Mermaid 13, D356; 12.4.1
    // wrote NaN).
    if max == min {
        return 0.0;
    }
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

fn draw_graticule(dom: &mut Dom, g: NodeId, count: usize, radius: f64, o: &Options, theme: &Theme) {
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
            theme.graticule(dom, p);
        } else {
            let c = dom.append(g, "circle");
            dom.attr_num(c, "r", r);
            dom.attr(c, "class", "radarGraticule");
            theme.graticule(dom, c);
        }
        i += 1.0;
    }
}

/// An axis label's place: position, `text-anchor` and `dominant-baseline`.
struct AxisLabel {
    x: f64,
    y: f64,
    anchor: &'static str,
    baseline: &'static str,
}

impl AxisLabel {
    /// Where a label with inline boxes goes in place of the `<text>`.
    fn placed<'a>(&self, color: Option<&'a str>) -> inline::Placed<'a> {
        inline::Placed {
            x: self.x,
            y: self.y,
            anchor: inline::Anchor::of(self.anchor),
            baseline: inline::Baseline::of(self.baseline),
            class: "radarAxisLabel",
            text_class: "",
            color,
            transform: None,
        }
    }
}

/// The labels with markup, formulas or icons, laid out; `None` for a plain label, which
/// keeps its `<text>`. The text's colour is the root's `textColor`.
struct Boxed<'a> {
    axes: Vec<Option<TextLabel>>,
    legend: Vec<Option<TextLabel>>,
    title: Option<TextLabel>,
    color: Option<&'a str>,
}

impl Boxed<'_> {
    /// The rows of the legend's entries: 20px each, more for a label broken
    /// into lines.
    fn legend_rows(&self) -> Vec<f64> {
        let mut y = 0.0;
        self.legend
            .iter()
            .map(|laid| {
                let row = y;
                y += 20.0 + label::extra_height(laid.as_ref());
                row
            })
            .collect()
    }
}

/// A legend entry's place (its text's `x`, `y` in the item).
fn legend_placed(color: Option<&str>) -> inline::Placed<'_> {
    inline::Placed {
        x: 16.0,
        anchor: inline::Anchor::Start,
        baseline: inline::Baseline::Top,
        class: "radarLegendText",
        color,
        ..Default::default()
    }
}

/// The place of the title `laid`: its last line where a title of one is.
fn title_placed<'a>(c: &Config, laid: &TextLabel, color: Option<&'a str>) -> inline::Placed<'a> {
    inline::Placed {
        y: -c.height / 2.0 - c.margin_top - label::extra_height(Some(laid)),
        anchor: inline::Anchor::Middle,
        baseline: inline::Baseline::Top,
        class: "radarTitle",
        color,
        ..Default::default()
    }
}

fn axis_label(i: usize, count: usize, radius: f64, c: &Config) -> AxisLabel {
    let a = angle_of(i, count);
    let (cos_a, sin_a) = (cos(a), sin(a));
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
    AxisLabel {
        x: radius * c.axis_label_factor * cos_a + pad * cos_a,
        y: radius * c.axis_label_factor * sin_a + pad * sin_a,
        anchor,
        baseline,
    }
}

fn draw_axes(dom: &mut Dom, g: NodeId, axes: &[Axis], radius: f64, c: &Config, boxed: &Boxed, theme: &Theme) -> Result<()> {
    let count = axes.len();
    for (i, axis) in axes.iter().enumerate() {
        let a = angle_of(i, count);
        let (cos_a, sin_a) = (cos(a), sin(a));
        let l = dom.append(g, "line");
        dom.attr(l, "x1", "0");
        dom.attr(l, "y1", "0");
        dom.attr_num(l, "x2", radius * c.axis_scale_factor * cos_a);
        dom.attr_num(l, "y2", radius * c.axis_scale_factor * sin_a);
        dom.attr(l, "class", "radarAxisLine");
        theme.axis_line(dom, l);
        let label = axis_label(i, count, radius, c);
        if let Some(laid) = &boxed.axes[i] {
            let lg = inline::append(dom, g, laid, &label.placed(boxed.color))?;
            theme.axis_label(dom, lg);
            continue;
        }
        let t = dom.append(g, "text");
        dom.text(t, &axis.label);
        dom.attr_num(t, "x", label.x);
        dom.attr_num(t, "y", label.y);
        dom.attr(t, "text-anchor", label.anchor);
        dom.attr(t, "dominant-baseline", label.baseline);
        dom.attr(t, "class", "radarAxisLabel");
        theme.axis_label(dom, t);
    }
    Ok(())
}

#[expect(clippy::too_many_arguments)]
fn draw_curves(dom: &mut Dom, g: NodeId, count: usize, curves: &[Curve], (min, max): (f64, f64), polygon: bool, c: &Config, theme: &Theme) {
    let radius = c.width.min(c.height) / 2.0;
    for (index, curve) in curves.iter().enumerate() {
        if curve.entries.len() != count {
            continue;
        }
        // Twelve colour slots: the 13th curve takes the first's (Mermaid
        // 13, D353; 12.4.1 had no rule for it and filled it black).
        let index = index % 12;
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
            theme.curve(dom, p, index);
        } else {
            let p = dom.append(g, "path");
            dom.attr(p, "d", closed_round_curve(&points, c.curve_tension));
            dom.attr(p, "class", format!("radarCurve-{index}"));
            theme.curve(dom, p, index);
        }
    }
}

/// The legend's origin: Mermaid's place from the configured margins (a
/// grown margin does not move it).
fn legend_origin(c: &Config) -> (f64, f64) {
    (
        ((c.width / 2.0 + c.margin_right) * 3.0) / 4.0,
        (-(c.height / 2.0 + c.margin_top) * 3.0) / 4.0,
    )
}

fn draw_legend(dom: &mut Dom, g: NodeId, curves: &[Curve], show: bool, c: &Config, boxed: &Boxed, theme: &Theme) -> Result<()> {
    if !show {
        return Ok(());
    }
    let (x, y) = legend_origin(c);
    for ((index, curve), row) in curves.iter().enumerate().zip(boxed.legend_rows()) {
        let item = dom.append(g, "g");
        dom.attr(item, "transform", format!("translate({}, {})", num(x), num(y + row)));
        let r = dom.append(item, "rect");
        dom.attr(r, "width", "12");
        dom.attr(r, "height", "12");
        dom.attr(r, "class", format!("radarLegendBox-{}", index % 12));
        theme.legend_box(dom, r, index % 12);
        if let Some(laid) = &boxed.legend[index] {
            let lg = inline::append(dom, item, laid, &legend_placed(boxed.color))?;
            theme.legend_text(dom, lg);
            continue;
        }
        let t = dom.append(item, "text");
        dom.attr(t, "x", "16");
        dom.attr(t, "y", "0");
        dom.attr(t, "class", "radarLegendText");
        dom.text(t, &curve.label);
        theme.legend_text(dom, t);
    }
    Ok(())
}

/// The margins the frame uses: Mermaid's, or for each one the user did not
/// set, grown to the measured text ([`radar_margin`]).
struct Margins {
    top: f64,
    right: f64,
    bottom: f64,
    left: f64,
}

/// The box of everything drawn, in the chart group's coordinates (origin
/// at the centre): graticule (its outermost ring lies beyond the radius
/// for a fractional tick count), axes, axis labels, the `legend` (the
/// curves, or none when it is hidden) and title, measured in `book` with
/// the theme's family and sizes.
#[expect(clippy::too_many_arguments)]
fn content_bounds(
    book: &FontBook,
    theme: &Theme,
    axes: &[Axis],
    legend: &[Curve],
    ticks: f64,
    title: &str,
    c: &Config,
    boxed: &Boxed,
) -> Result<Bounds> {
    let family = theme.family.as_str();
    let radius = c.width.min(c.height) / 2.0;
    let rings = if ticks > 0.0 { radius * ticks.ceil() / ticks } else { 0.0 };
    let reach = (radius * c.axis_scale_factor.max(1.0)).max(rings);
    let mut bounds = Bounds {
        x: -reach,
        y: -reach,
        w: 2.0 * reach,
        h: 2.0 * reach,
    };
    let text = |text: &str, size: f64, x: f64, y: f64, anchor: &str, baseline: &str| -> Result<Option<Bounds>> {
        let font = book.font_or_standard(family, 400, false, size)?;
        let shift = crate::text::measure::dominant_baseline_shift(book, font, baseline)?;
        Ok(crate::text::measure::svg_line_edges(book, font, text, shift)?.map(|edges| edges.bounds(x, y, anchor)))
    };
    for (i, axis) in axes.iter().enumerate() {
        let label = axis_label(i, axes.len(), radius, c);
        match &boxed.axes[i] {
            Some(laid) => bounds.union(label.placed(None).bounds(laid)),
            None => {
                if let Some(b) = text(&axis.label, theme.axis_label_size, label.x, label.y, label.anchor, label.baseline)? {
                    bounds.union(b);
                }
            }
        }
    }
    let (lx, ly) = legend_origin(c);
    for ((index, curve), row) in legend.iter().enumerate().zip(boxed.legend_rows()) {
        let y = ly + row;
        match &boxed.legend[index] {
            Some(laid) => {
                let mut b = legend_placed(None).bounds(laid);
                (b.x, b.y) = (b.x + lx, b.y + y);
                bounds.union(b);
            }
            None => {
                if let Some(b) = text(&curve.label, theme.legend_size, lx + 16.0, y, "start", "hanging")? {
                    bounds.union(b);
                }
            }
        }
    }
    match &boxed.title {
        Some(laid) => bounds.union(title_placed(c, laid, None).bounds(laid)),
        None => {
            if let Some(b) = text(title, theme.title_size, 0.0, -c.height / 2.0 - c.margin_top, "middle", "hanging")? {
                bounds.union(b);
            }
        }
    }
    if !legend.is_empty() {
        bounds.union(Bounds {
            x: lx,
            y: ly,
            w: 12.0,
            h: 12.0 + boxed.legend_rows().get(legend.len() - 1).copied().unwrap_or(0.0),
        });
    }
    Ok(bounds)
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let (common, axes, curves) = (db.common, db.axes, db.curves);
    let options = options(&db.options);
    let c = Config::new(&cfg["radar"])?;
    let theme = config
        .resolved
        .shared("radar", "", &[], crate::config::SHARED_THEME_BYTES, || Theme::new(cfg))?;
    let boxed = {
        let book = fonts.book()?;
        let lay = |text: &LabelText, size: f64| label::label(book, icons, inline::LabelFont::new(&theme.family, size), text, Default::default());
        Boxed {
            axes: axes.iter().map(|a| lay(&a.label, theme.axis_label_size)).collect::<Result<_>>()?,
            legend: curves.iter().map(|c| lay(&c.label, theme.legend_size)).collect::<Result<_>>()?,
            title: lay(&common.title, theme.title_size)?,
            color: theme.text_color.as_deref(),
        }
    };

    // Mermaid's margins where the user set them; else grown to the text.
    let set = |key: &str| config.explicit().contains(&format!("radar.{key}"));
    let margins = if ["marginTop", "marginRight", "marginBottom", "marginLeft"].iter().all(|k| set(k)) {
        Margins {
            top: c.margin_top,
            right: c.margin_right,
            bottom: c.margin_bottom,
            left: c.margin_left,
        }
    } else {
        let legend = if options.show_legend { &curves[..] } else { &[] };
        let b = content_bounds(fonts.book()?, &theme, &axes, legend, options.ticks, &common.title, &c, &boxed)?;
        let grown = |key: &str, mermaid: f64, needed: f64| if set(key) { mermaid } else { radar_margin(mermaid, needed) };
        Margins {
            top: grown("marginTop", c.margin_top, -b.y - c.height / 2.0),
            right: grown("marginRight", c.margin_right, b.x + b.w - c.width / 2.0),
            bottom: grown("marginBottom", c.margin_bottom, b.y + b.h - c.height / 2.0),
            left: grown("marginLeft", c.margin_left, -b.x - c.width / 2.0),
        }
    };

    let mut dom = crate::diagrams::document::painted_root(id)?;
    let root = Dom::ROOT;
    // `drawFrame`.
    let total_width = c.width + margins.left + margins.right;
    let total_height = c.height + margins.top + margins.bottom;
    crate::diagrams::document::configure_size(&mut dom, root, c.use_max_width, total_width, total_height);
    dom.attr(root, "viewBox", format!("0 0 {} {}", num(total_width), num(total_height)));
    dom.attr(root, "overflow", "visible");
    let g = dom.append(root, "g");
    dom.attr(
        g,
        "transform",
        format!("translate({}, {})", num(margins.left + c.width / 2.0), num(margins.top + c.height / 2.0)),
    );
    let min = options.min;
    let max = match options.max {
        Some(m) => m,
        None => zonks_num::math::max_of(curves.iter().map(|c| zonks_num::math::max_of(c.entries.iter().copied()))),
    };
    // Mermaid 13 (D356): curves whose entry count is not the axis count
    // are not drawn, and `max = min` draws the curves at the centre, each
    // with a warning.
    let count = axes.len();
    let skipped: Vec<&Curve> = curves.iter().filter(|c| c.entries.len() != count).collect();
    if let Some(first) = skipped.first() {
        let values = |n: usize| format!("{n} {}", if n == 1 { "value" } else { "values" });
        let k = skipped.len() - 1;
        let more = match k {
            0 => String::new(),
            1 => " (and 1 more curve)".to_owned(),
            k => format!(" (and {k} more curves)"),
        };
        let has = values(first.entries.len());
        let message = if count > 0 {
            let axes = if count == 1 { "axis" } else { "axes" };
            format!(
                "The curve `{}` has {has} for {count} {axes}{more}: it is not drawn. Give it one value per axis.",
                first.name
            )
        } else {
            format!(
                "The curve `{}` has {has} and there is no axis{more}: it is not drawn. Declare the axes with `axis`.",
                first.name
            )
        };
        crate::engine::warn(crate::engine::WarningKind::InvalidValue, message);
    }
    if max == min && curves.iter().any(|c| count > 0 && c.entries.len() == count) {
        crate::engine::warn(
            crate::engine::WarningKind::InvalidValue,
            format!(
                "max and min are the same value ({}), so the chart has no range: every curve is drawn at the centre.",
                num(max)
            ),
        );
    }
    let radius = c.width.min(c.height) / 2.0;
    draw_graticule(&mut dom, g, axes.len(), radius, &options, &theme);
    draw_axes(&mut dom, g, &axes, radius, &c, &boxed, &theme)?;
    draw_curves(&mut dom, g, axes.len(), &curves, (min, max), options.polygon, &c, &theme);
    draw_legend(&mut dom, g, &curves, options.show_legend, &c, &boxed, &theme)?;
    if let Some(laid) = &boxed.title {
        let tg = inline::append(&mut dom, g, laid, &title_placed(&c, laid, boxed.color))?;
        theme.title(&mut dom, tg);
    } else {
        let t = dom.append(g, "text");
        dom.attr(t, "class", "radarTitle");
        dom.text(t, &common.title);
        dom.attr(t, "x", "0");
        dom.attr_num(t, "y", -c.height / 2.0 - c.margin_top);
        theme.title(&mut dom, t);
    }

    // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`.
    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        cfg,
        (id, "mermaid mermaid-radar", "radar"),
        &common.acc_title,
        &common.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(root, true))
}

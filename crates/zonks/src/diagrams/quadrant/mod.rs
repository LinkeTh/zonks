//! Mermaid's quadrant chart (`diagrams/quadrant-chart`): its grammar
//! (`parser.rs`) into `quadrantDb`, `QuadrantBuilder.build()` and `quadrantRenderer.ts`
//! (no text measurement there; the view box is the chart size). zonks grows
//! the view box to the measured text, as Mermaid 13 does
//! ([`crate::config::zonks_defaults::quadrant_margin`]), and a point label
//! that collides with other text moves to another side of its point
//! ([`crate::config::zonks_defaults::quadrant_point_label_place`]). An
//! axis label wider than its half of the axis wraps, its lines stacked away
//! from the quadrants
//! ([`crate::config::zonks_defaults::quadrant_axis_label_lines`]).
mod builder;
mod parser;
#[cfg(test)]
mod tests;

use crate::config::zonks_defaults::{QUADRANT_AXIS_LINE_PITCH, quadrant_axis_label_lines, quadrant_margin, quadrant_point_label_place};
use crate::diagrams::label::{self, LabelText, Reader};
use crate::output::dom::{Dom, NodeId, num};
use crate::svg::Bounds;
use crate::text::measure::LineEdges;
use anyhow::{Context, Result};
use builder::{Config, Layout, PointShape, axis_labels, borders, points, quadrants};
use serde_json::Value;

/// `StylesObject`.
#[derive(Clone, Debug, Default)]
struct Styles {
    radius: Option<f64>,
    color: Option<String>,
    stroke_color: Option<String>,
    stroke_width: Option<String>,
}

#[derive(Debug)]
struct Point {
    x: f64,
    y: f64,
    text: LabelText,
    class_name: String,
    styles: Styles,
}

#[derive(Debug)]
pub(super) struct Db<'c> {
    config: &'c Value,
    title: LabelText,
    acc_title: String,
    acc_description: String,
    quadrants: [LabelText; 4],
    x_left: LabelText,
    x_right: LabelText,
    y_bottom: LabelText,
    y_top: LabelText,
    points: Vec<Point>,
    classes: Vec<(String, Styles)>,
}

/// A label as written: its text, and whether it is a Markdown string (its
/// text is the inside of its backticks).
pub(super) struct Text {
    pub(super) text: String,
    pub(super) markdown: bool,
}

/// `InvalidStyleError`.
fn invalid(style: &str, value: &str, kind: &str) -> String {
    format!("value for {style} {value} is invalid, please use a valid {kind}")
}

impl Db<'_> {
    /// `textSanitizer`: trimmed, then sanitized.
    pub(super) fn text(&self, t: &Text) -> Result<LabelText, String> {
        let text = t.text.trim_matches(crate::parse::js_space);
        let labels = Reader::new(self.config, "quadrantChart");
        let read = if t.markdown { labels.markdown(text) } else { labels.text(text) };
        read.map_err(|e| format!("{e:#}"))
    }

    pub(super) fn set_diagram_title(&mut self, t: &str) -> Result<(), String> {
        self.title = Reader::new(self.config, "quadrantChart").label(t).map_err(|e| format!("{e:#}"))?;
        Ok(())
    }

    pub(super) fn set_acc_title(&mut self, t: &str) -> Result<(), String> {
        self.acc_title = crate::parse::common::acc_title(t);
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, t: &str) -> Result<(), String> {
        self.acc_description = crate::parse::common::acc_description(t);
        Ok(())
    }

    /// `parseStyles`.
    fn parse_styles(styles: &[String]) -> Result<Styles, String> {
        let mut out = Styles::default();
        let digits = |v: &str| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
        let hex = |v: &str| {
            let h = v.strip_prefix('#').unwrap_or(v);
            matches!(h.len(), 3 | 6) && h.bytes().all(|b| b.is_ascii_hexdigit())
        };
        for style in styles {
            // `style.trim().split(/\s*:\s*/)`, then `[key, value]`.
            let trimmed = style.trim_matches(crate::parse::js_space);
            // Each `\s*:\s*` takes the white space around its colon.
            let mut parts = trimmed.split(':').map(|part| part.trim_matches(crate::parse::js_space));
            let key = parts.next().unwrap_or("");
            let value = parts.next();
            match key {
                "radius" => {
                    let v = value.unwrap_or("undefined");
                    if !digits(v) {
                        return Err(invalid(key, v, "number"));
                    }
                    // `parseInt(value)`.
                    out.radius = Some(v.parse::<f64>().map_err(|e| e.to_string())?);
                }
                "color" | "stroke-color" => {
                    let v = value.unwrap_or("undefined");
                    if !hex(v) {
                        return Err(invalid(key, v, "hex code"));
                    }
                    if key == "color" {
                        out.color = Some(v.to_owned());
                    } else {
                        out.stroke_color = Some(v.to_owned());
                    }
                }
                "stroke-width" => {
                    let v = value.unwrap_or("undefined");
                    let px = v.strip_suffix("px").is_some_and(digits);
                    if !px {
                        return Err(invalid(key, v, "number of pixels (eg. 10px)"));
                    }
                    out.stroke_width = Some(v.to_owned());
                }
                _ => return Err(format!("style named {key} is not supported.")),
            }
        }
        Ok(out)
    }

    pub(super) fn add_point(&mut self, text: &Text, class_name: &str, x: &str, y: &str, styles: &[String]) -> Result<(), String> {
        let styles = Self::parse_styles(styles)?;
        // Mermaid 13 (D226): a coordinate the lexer took that is no number
        // from 0 to 1 (`0x5`, `0 5`; the grammar's `0(.\d+)?` has an
        // unescaped `.`) leaves the point out of the drawing with a warning.
        // It still counts as a point for the layout (the x axis moves
        // below the square), as Mermaid 12.4.1 drew it off the chart.
        let number = |v: &str| v.parse::<f64>().ok().filter(|n| (0.0..=1.0).contains(n));
        let (x_value, y_value) = match (number(x), number(y)) {
            (Some(x), Some(y)) => (x, y),
            _ => {
                crate::engine::warn(
                    crate::engine::WarningKind::InvalidValue,
                    format!("Left out point \"{}\": its coordinates [{x}, {y}] are not numbers from 0 to 1", text.text),
                );
                (f64::NAN, f64::NAN)
            }
        };
        let point = Point {
            x: x_value,
            y: y_value,
            text: self.text(text)?,
            class_name: class_name.to_owned(),
            styles,
        };
        // `addPoints`: `[...points, ...this.data.points]`.
        self.points.insert(0, point);
        Ok(())
    }

    pub(super) fn add_class(&mut self, name: &str, styles: &[String]) -> Result<(), String> {
        let styles = Self::parse_styles(styles)?;
        match self.classes.iter_mut().find(|(n, _)| n == name) {
            Some(c) => c.1 = styles,
            None => self.classes.push((name.to_owned(), styles)),
        }
        Ok(())
    }
}

/// A label's `text-anchor`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Anchor {
    Start,
    Middle,
    /// Only zonks' point labels left of their point use it.
    End,
}

impl Anchor {
    /// `getTextAnchor(verticalPos)`: `start` for `verticalPos === 'left'`.
    fn left_or_middle(middle: bool) -> Self {
        if middle { Anchor::Middle } else { Anchor::Start }
    }

    fn as_str(self) -> &'static str {
        match self {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
            Anchor::End => "end",
        }
    }
}

/// One `QuadrantTextType`.
struct Label {
    text: LabelText,
    fill: String,
    x: f64,
    y: f64,
    font_size: f64,
    anchor: Anchor,
    /// `horizontalPos === 'top'` (else middle).
    top: bool,
    rotation: f64,
    /// zonks' wrapped lines of an axis label (jdi #332); empty: `text` on
    /// one line, as Mermaid draws every label.
    lines: Vec<String>,
    /// Whether the wrapped lines stack up (toward −y before the rotation),
    /// so that the last line keeps Mermaid's place; else down from it.
    stack_up: bool,
    /// The label laid out with its markup, formulas and icons; `None` for
    /// plain text.
    boxed: Option<crate::output::svg_text::TextLabel>,
}

impl Label {
    /// Each drawn line and its offset along the label's own y axis
    /// (before the rotation).
    fn drawn_lines(&self) -> Vec<(&str, f64)> {
        if self.lines.is_empty() {
            return vec![(self.text.as_str(), 0.0)];
        }
        let pitch = QUADRANT_AXIS_LINE_PITCH * self.font_size;
        let last = self.lines.len() - 1;
        self.lines
            .iter()
            .enumerate()
            .map(|(k, line)| {
                let step = if self.stack_up { k as f64 - last as f64 } else { k as f64 };
                (line.as_str(), step * pitch)
            })
            .collect()
    }

    /// How far the wrapped lines reach past Mermaid's one line.
    fn added_height(&self) -> f64 {
        self.lines.len().saturating_sub(1) as f64 * QUADRANT_AXIS_LINE_PITCH * self.font_size
    }
}

/// `themeVariables[key]` as `String(value)` writes it (absent is empty).
fn theme(tv: &Value, key: &str) -> String {
    match tv.get(key) {
        Some(Value::Number(n)) => n.as_f64().map(num).unwrap_or_default(),
        other => other.map(crate::config::js::string).unwrap_or_default(),
    }
}

fn text_node(dom: &mut Dom, parent: NodeId, l: &Label, text_first: bool, cfg: &Value) -> Result<()> {
    if let Some(boxed) = &l.boxed {
        use crate::text::inline;
        let transform = format!(
            "translate({}, {}) rotate({})",
            num(l.x),
            num(l.y),
            num(if l.rotation == 0.0 || l.rotation.is_nan() { 0.0 } else { l.rotation })
        );
        let at = inline::Placed {
            anchor: inline::Anchor::of(l.anchor.as_str()),
            baseline: if l.top { inline::Baseline::Top } else { inline::Baseline::Middle },
            color: Some(&l.fill),
            transform: Some(&transform),
            ..Default::default()
        };
        let g = inline::append(dom, parent, boxed, &at)?;
        // `styles.ts`'s `svg{…}` reaches a nested icon `<svg>`.
        let svg = crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?;
        crate::output::paint::inline_styles(dom, g, &|d, n| (d.tag(n) == Some("svg")).then(|| svg.clone()));
        return Ok(());
    }
    let t = dom.append(parent, "text");
    dom.attr(t, "x", "0");
    dom.attr(t, "y", "0");
    if text_first {
        label_text(dom, t, l);
    }
    dom.attr(t, "fill", l.fill.as_str());
    dom.attr_num(t, "font-size", l.font_size);
    dom.attr(t, "dominant-baseline", if l.top { "hanging" } else { "middle" });
    dom.attr(t, "text-anchor", l.anchor.as_str());
    dom.attr(
        t,
        "transform",
        format!(
            "translate({}, {}) rotate({})",
            num(l.x),
            num(l.y),
            // `data.rotation || 0`.
            num(if l.rotation == 0.0 || l.rotation.is_nan() { 0.0 } else { l.rotation })
        ),
    );
    if !text_first {
        label_text(dom, t, l);
    }
    Ok(())
}

/// The text of `l` in its `<text>` element `t`: Mermaid's one line, or a
/// `<tspan>` per wrapped line.
fn label_text(dom: &mut Dom, t: NodeId, l: &Label) {
    if l.lines.is_empty() {
        dom.text(t, &l.text);
        return;
    }
    for (line, y) in l.drawn_lines() {
        let s = dom.append(t, "tspan");
        dom.attr(s, "x", "0");
        dom.attr_num(s, "y", y);
        dom.text(s, line);
    }
}

/// The database of a quadrant chart source.
pub(super) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<Db<'c>> {
    let mut db = Db {
        config: cfg,
        title: LabelText::default(),
        acc_title: String::new(),
        acc_description: String::new(),
        quadrants: Default::default(),
        x_left: LabelText::default(),
        x_right: LabelText::default(),
        y_bottom: LabelText::default(),
        y_top: LabelText::default(),
        points: vec![],
        classes: vec![],
    };
    // `Diagram.fromText`: the front matter title first.
    if let Some(t) = &code.title {
        db.set_diagram_title(t).map_err(anyhow::Error::msg)?;
    }
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

/// The measured line of `l` relative to its position (`None` for blank
/// text or a size or position that draws nothing), in `font`'s book and
/// family.
fn label_edges(font: (&crate::text::fonts::FontBook, &str), l: &Label) -> Result<Option<LineEdges>> {
    line_edges(font, l, &l.text)
}

/// The measured `text` as a line of `l`, relative to the line's position.
fn line_edges(font: (&crate::text::fonts::FontBook, &str), l: &Label, text: &str) -> Result<Option<LineEdges>> {
    let (book, family) = font;
    if !(l.font_size > 0.0 && l.font_size.is_finite() && l.x.is_finite() && l.y.is_finite()) {
        return Ok(None);
    }
    if let Some(boxed) = &l.boxed {
        // A label laid out with its markup is one block (never wrapped here).
        let top = if l.top { 0.0 } else { -boxed.height / 2.0 };
        return Ok(Some(LineEdges {
            start_x: 0.0,
            width: boxed.width,
            logical: boxed.width,
            top,
            bottom: top + boxed.height,
        }));
    }
    let face = book.font_or_standard(family, 400, false, l.font_size)?;
    let baseline = if l.top { "hanging" } else { "middle" };
    let shift = crate::text::measure::dominant_baseline_shift(book, face, baseline)?;
    crate::text::measure::svg_line_edges(book, face, text, shift)
}

/// The measured box of `l` in the chart's coordinates (`None` for blank
/// text or a size that draws nothing), in `font`'s book and family.
fn label_bounds(font: (&crate::text::fonts::FontBook, &str), l: &Label) -> Result<Option<Bounds>> {
    let mut text: Option<Bounds> = None;
    for (line, y) in l.drawn_lines() {
        if let Some(edges) = line_edges(font, l, line)? {
            let b = edges.bounds(0.0, y, l.anchor.as_str());
            text.get_or_insert(b).union(b);
        }
    }
    let Some(b) = text else {
        return Ok(None);
    };
    // The labels turn by 0 or -90 degrees: `rotate(-90)` maps (u, v) to (v, -u).
    Ok(Some(if l.rotation == -90.0 {
        Bounds {
            x: l.x + b.y,
            y: l.y - b.x - b.w,
            w: b.h,
            h: b.w,
        }
    } else {
        b.translated(l.x, l.y)
    }))
}

/// Wraps the axis labels wider than their part of the axis
/// ([`quadrant_axis_label_lines`]); the y labels' lines stack sideways, the
/// x labels' up or down.
fn wrap_axis_labels(font: (&crate::text::fonts::FontBook, &str), l: &Layout, axis: &mut [Label]) -> Result<()> {
    for label in axis.iter_mut() {
        if label.boxed.is_some() {
            continue;
        }
        let width = |t: &str| Ok(line_edges(font, label, t)?.map_or(0.0, |e| e.width));
        label.lines = quadrant_axis_label_lines(&label.text, l.axis_extent(label), &width)?;
    }
    Ok(())
}

/// The places a point label may take, Mermaid's first: below the point
/// (`pointTextPadding` under its centre, as Mermaid), above it (the box's
/// bottom `pointTextPadding` above the circle), right and left of it (the
/// box centred on the point's height, `pointTextPadding` beside the
/// circle), and last below it again, moved down until its box clears the
/// `obstacles` that Mermaid's place overlaps (a point just under a
/// quadrant's top edge, whose title spans both sides of it, has no other
/// clear place). Each is the label's position and anchor; `edges` is its
/// measured line.
fn point_label_candidates(c: &Config, point: (f64, f64, f64), mermaid: &Label, edges: &LineEdges, obstacles: &[Bounds]) -> [(f64, f64, Anchor); 5] {
    let (x, y, radius) = point;
    let gap = c.point_text_padding;
    let beside = y - (edges.top + edges.bottom) / 2.0;
    let below = edges.bounds(mermaid.x, mermaid.y, mermaid.anchor.as_str());
    let overlaps = |o: &&Bounds| below.x < o.x + o.w && o.x < below.x + below.w && below.y < o.y + o.h && o.y < below.y + below.h;
    let clear_of = obstacles.iter().filter(overlaps).map(|o| o.y + o.h).fold(below.y, f64::max);
    [
        (mermaid.x, mermaid.y, mermaid.anchor),
        (x, y - radius - gap - edges.bottom, Anchor::Middle),
        (x + radius + gap, beside, Anchor::Start),
        (x - radius - gap, beside, Anchor::End),
        (mermaid.x, mermaid.y + clear_of - below.y, mermaid.anchor),
    ]
}

/// Moves the point labels that collide with the chart title, a quadrant
/// title, an axis label or a point label placed before to the first clear
/// place around their point ([`quadrant_point_label_place`]); points and
/// all other text stay where Mermaid puts them.
fn place_point_labels(
    font: (&crate::text::fonts::FontBook, &str),
    c: &Config,
    area: Bounds,
    fixed: &[&Label],
    points: &mut [PointShape],
) -> Result<()> {
    let mut obstacles = vec![];
    for l in fixed {
        obstacles.extend(label_bounds(font, l)?);
    }
    for (x, y, _, radius, label, _, _) in points.iter_mut() {
        let Some(edges) = label_edges(font, label)? else { continue };
        let places = point_label_candidates(c, (*x, *y, *radius), label, &edges, &obstacles);
        let boxes = places.map(|(px, py, anchor)| edges.bounds(px, py, anchor.as_str()));
        let i = quadrant_point_label_place(&boxes, area, &obstacles);
        (label.x, label.y, label.anchor) = places[i];
        obstacles.push(boxes[i]);
    }
    Ok(())
}

/// The font book and family the quadrant text is measured in.
fn measure_font<'f>(
    config: &'f crate::config::RenderConfig,
    fonts: &'f crate::fonts::RenderFonts,
) -> Result<(&'f crate::text::fonts::FontBook<'f>, &'f str)> {
    let family = config.resolved.config["themeVariables"]["fontFamily"]
        .as_str()
        .context("themeVariables.fontFamily")?;
    Ok((fonts.book()?, family))
}

/// The view box margins `[left, top, right, bottom]` beyond Mermaid's
/// `chartWidth` × `chartHeight`, grown to the measured text
/// ([`quadrant_margin`]).
fn margins(config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts, c: &Config, labels: &[&Label]) -> Result<[f64; 4]> {
    let font = measure_font(config, fonts)?;
    let mut text: Option<Bounds> = None;
    for l in labels {
        if let Some(b) = label_bounds(font, l)? {
            text.get_or_insert(b).union(b);
        }
    }
    let Some(b) = text else { return Ok([0.0; 4]) };
    let (w, h) = (c.chart_width, c.chart_height);
    Ok([
        quadrant_margin(w, -b.x),
        quadrant_margin(h, -b.y),
        quadrant_margin(w, b.x + b.w - w),
        quadrant_margin(h, b.y + b.h - h),
    ])
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;

    let qc = &cfg["quadrantChart"];
    let c = Config::new(qc)?;
    let (width, height) = (c.chart_width, c.chart_height);
    let tv = &cfg["themeVariables"];
    let l = Layout::new(&db, &c, qc);
    let mut points = points(&db, &c, tv, &l)?;
    let quadrants = quadrants(&db, &c, tv, &l)?;
    let mut axis = axis_labels(&db, &c, tv, &l)?;
    let mut quadrants = quadrants;
    let lay = |label: &mut Label| -> Result<()> {
        let (book, family) = measure_font(config, fonts)?;
        let font = crate::text::inline::LabelFont::new(family, label.font_size);
        if label.font_size > 0.0 && label.font_size.is_finite() {
            label.boxed = label::label(book, icons, font, &label.text, Default::default())?;
        }
        Ok(())
    };
    for label in axis
        .iter_mut()
        .chain(quadrants.iter_mut().map(|q| &mut q.3))
        .chain(points.iter_mut().map(|p| &mut p.4))
    {
        lay(label)?;
    }
    if !axis.is_empty() {
        wrap_axis_labels(measure_font(config, fonts)?, &l, &mut axis)?;
    }
    // A chart title above a top x axis moves up by its labels' added lines.
    let rise = axis
        .iter()
        .filter(|a| a.rotation == 0.0 && a.stack_up)
        .map(Label::added_height)
        .fold(0.0, f64::max);
    let ext = theme(tv, "quadrantExternalBorderStrokeFill");
    let int = theme(tv, "quadrantInternalBorderStrokeFill");
    let borders = borders(&c, &l, &ext, &int);
    let mut title = l.show_title.then(|| Label {
        text: db.title.clone(),
        fill: theme(tv, "quadrantTitleFill"),
        x: c.chart_width / 2.0,
        y: c.title_padding - rise,
        font_size: c.title_font_size,
        anchor: Anchor::Middle,
        top: true,
        rotation: 0.0,
        lines: vec![],
        stack_up: false,
        boxed: None,
    });
    if let Some(title) = &mut title {
        lay(title)?;
        // Its last line keeps the title's place.
        title.y -= label::extra_height(title.boxed.as_ref());
    }
    if !points.is_empty() {
        let fixed: Vec<&Label> = title.iter().chain(quadrants.iter().map(|q| &q.3)).chain(&axis).collect();
        place_point_labels(measure_font(config, fonts)?, &c, l.quadrant_area(), &fixed, &mut points)?;
    }
    let labels: Vec<&Label> = title
        .iter()
        .chain(quadrants.iter().map(|q| &q.3))
        .chain(&axis)
        .chain(points.iter().map(|p| &p.4))
        .collect();
    let [left, top, right, bottom] = margins(config, fonts, &c, &labels)?;
    let (width, height) = (width + left + right, height + top + bottom);

    // The DOM.
    // No stylesheet rules of its own (v12's `quadrantDiagram.ts` has
    // none): the root's paint and the attributes below.
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let root = Dom::ROOT;
    let group = dom.append(root, "g");
    dom.attr(group, "class", "main");
    // `configureSvgSize(svg, height, width, useMaxWidth ?? true)`.
    let use_max_width = match qc.get("useMaxWidth") {
        None | Some(Value::Null) => true,
        Some(v) => crate::config::js::truthy(v),
    };
    crate::diagrams::document::configure_size(&mut dom, root, use_max_width, width, height);
    dom.attr(root, "viewBox", format!("{} {} {} {}", num(-left), num(-top), num(width), num(height)));
    let quadrants_g = dom.append(group, "g");
    dom.attr(quadrants_g, "class", "quadrants");
    let border_g = dom.append(group, "g");
    dom.attr(border_g, "class", "border");
    let points_g = dom.append(group, "g");
    dom.attr(points_g, "class", "data-points");
    let labels_g = dom.append(group, "g");
    dom.attr(labels_g, "class", "labels");
    let title_g = dom.append(group, "g");
    dom.attr(title_g, "class", "title");
    if let Some(title) = &title {
        text_node(&mut dom, title_g, title, false, cfg)?;
    }
    for (fill, w, x1, y1, x2, y2) in borders {
        let l = dom.append(border_g, "line");
        dom.attr_num(l, "x1", x1);
        dom.attr_num(l, "y1", y1);
        dom.attr_num(l, "x2", x2);
        dom.attr_num(l, "y2", y2);
        crate::output::paint::Paint::inline(&[("stroke", fill), ("stroke-width", &num(w))]).write(&mut dom, l, None);
    }
    for (x, y, fill, _) in &quadrants {
        let g = dom.append(quadrants_g, "g");
        dom.attr(g, "class", "quadrant");
        let r = dom.append(g, "rect");
        dom.attr_num(r, "x", *x);
        dom.attr_num(r, "y", *y);
        dom.attr_num(r, "width", l.q_half_w);
        dom.attr_num(r, "height", l.q_half_h);
        dom.attr(r, "fill", fill.as_str());
    }
    for (i, (_, _, _, label)) in quadrants.iter().enumerate() {
        let g = dom.children(quadrants_g)[i];
        text_node(&mut dom, g, label, false, cfg)?;
    }
    for l in &axis {
        let g = dom.append(labels_g, "g");
        dom.attr(g, "class", "label");
        text_node(&mut dom, g, l, true, cfg)?;
    }
    for (x, y, fill, radius, _, stroke, stroke_width) in &points {
        let g = dom.append(points_g, "g");
        dom.attr(g, "class", "data-point");
        let ci = dom.append(g, "circle");
        dom.attr_num(ci, "cx", *x);
        dom.attr_num(ci, "cy", *y);
        dom.attr_num(ci, "r", *radius);
        dom.attr(ci, "fill", fill.as_str());
        if let Some(stroke) = stroke {
            dom.attr(ci, "stroke", stroke.as_str());
        }
        dom.attr(ci, "stroke-width", stroke_width.as_str());
    }
    for (i, (_, _, _, _, label, _, _)) in points.iter().enumerate() {
        let g = dom.children(points_g)[i];
        text_node(&mut dom, g, label, true, cfg)?;
    }

    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        &config.resolved.config,
        (id, "mermaid mermaid-quadrant", "quadrantChart"),
        &db.acc_title,
        &db.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(root, true))
}

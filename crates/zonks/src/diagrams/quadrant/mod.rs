//! Mermaid's quadrant chart (`diagrams/quadrant-chart`): its grammar
//! (`parser.rs`) into `quadrantDb`, `QuadrantBuilder.build()` and `quadrantRenderer.ts`
//! (no text measurement; the view box is the chart size).
mod builder;
mod parser;

use crate::output::dom::{Dom, NodeId, num};
use anyhow::Result;
use builder::{Config, Layout, axis_labels, borders, points, quadrants};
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
    text: String,
    class_name: String,
    styles: Styles,
}

#[derive(Debug)]
pub(super) struct Db<'c> {
    config: &'c Value,
    title: String,
    acc_title: String,
    acc_description: String,
    quadrants: [String; 4],
    x_left: String,
    x_right: String,
    y_bottom: String,
    y_top: String,
    points: Vec<Point>,
    classes: Vec<(String, Styles)>,
}

/// `InvalidStyleError`.
fn invalid(style: &str, value: &str, kind: &str) -> String {
    format!("value for {style} {value} is invalid, please use a valid {kind}")
}

impl Db<'_> {
    fn sanitize(&self, t: &str) -> Result<String, String> {
        crate::text::sanitize::sanitize_text(t, self.config)
            .map(|t| crate::text::sanitize::text_value(&t))
            .map_err(String::from)
    }

    /// `textSanitizer`: trimmed, then sanitized.
    pub(super) fn text(&self, t: &str) -> Result<String, String> {
        self.sanitize(t.trim_matches(crate::parse::js_space))
    }

    pub(super) fn set_diagram_title(&mut self, t: &str) -> Result<(), String> {
        self.title = self.sanitize(t)?;
        Ok(())
    }

    pub(super) fn set_acc_title(&mut self, t: &str) -> Result<(), String> {
        self.acc_title = self.sanitize(t)?.trim_start_matches(crate::parse::js_space).to_owned();
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, t: &str) -> Result<(), String> {
        let d = self.sanitize(t)?;
        let mut out = String::new();
        let mut chars = d.chars().peekable();
        while let Some(c) = chars.next() {
            out.push(c);
            if c == '\n' {
                while chars.peek().is_some_and(|c| crate::parse::js_space(*c)) {
                    chars.next();
                }
            }
        }
        self.acc_description = out;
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

    pub(super) fn add_point(&mut self, text: &str, class_name: &str, x: &str, y: &str, styles: &[String]) -> Result<(), String> {
        let styles = Self::parse_styles(styles)?;
        let number = |v: &str| v.parse::<f64>().map_err(|e| format!("point {v:?}: {e}"));
        let point = Point {
            x: number(x)?,
            y: number(y)?,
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

/// One `QuadrantTextType`.
struct Label {
    text: String,
    fill: String,
    x: f64,
    y: f64,
    font_size: f64,
    /// `verticalPos === 'left'` (else centered).
    left: bool,
    /// `horizontalPos === 'top'` (else middle).
    top: bool,
    rotation: f64,
}

/// `themeVariables[key]` as `String(value)` writes it (absent is empty).
fn theme(tv: &Value, key: &str) -> String {
    match tv.get(key) {
        Some(Value::Number(n)) => n.as_f64().map(num).unwrap_or_default(),
        other => other.map(crate::config::js::string).unwrap_or_default(),
    }
}

fn text_node(dom: &mut Dom, parent: NodeId, l: &Label, text_first: bool) {
    let t = dom.append(parent, "text");
    dom.attr(t, "x", "0");
    dom.attr(t, "y", "0");
    if text_first {
        dom.text(t, &l.text);
    }
    dom.attr(t, "fill", l.fill.as_str());
    dom.attr_num(t, "font-size", l.font_size);
    dom.attr(t, "dominant-baseline", if l.top { "hanging" } else { "middle" });
    dom.attr(t, "text-anchor", if l.left { "start" } else { "middle" });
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
        dom.text(t, &l.text);
    }
}

/// The database of a quadrant chart source.
pub(super) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<Db<'c>> {
    let mut db = Db {
        config: cfg,
        title: String::new(),
        acc_title: String::new(),
        acc_description: String::new(),
        quadrants: Default::default(),
        x_left: String::new(),
        x_right: String::new(),
        y_bottom: String::new(),
        y_top: String::new(),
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

pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;

    let qc = &cfg["quadrantChart"];
    let c = Config::new(qc)?;
    let (width, height) = (c.chart_width, c.chart_height);
    let tv = &cfg["themeVariables"];
    let l = Layout::new(&db, &c, qc);
    let points = points(&db, &c, tv, &l)?;
    let quadrants = quadrants(&db, &c, tv, &l)?;
    let axis = axis_labels(&db, &c, tv, &l)?;
    let ext = theme(tv, "quadrantExternalBorderStrokeFill");
    let int = theme(tv, "quadrantInternalBorderStrokeFill");
    let borders = borders(&c, &l, &ext, &int);

    // The DOM.
    let mut dom = crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?;
    let root = Dom::ROOT;
    let group = dom.append(root, "g");
    dom.attr(group, "class", "main");
    // `configureSvgSize(svg, height, width, useMaxWidth ?? true)`.
    let use_max_width = match qc.get("useMaxWidth") {
        None | Some(Value::Null) => true,
        Some(v) => crate::config::js::truthy(v),
    };
    crate::diagrams::document::configure_size(&mut dom, root, use_max_width, width, height);
    dom.attr(root, "viewBox", format!("0 0 {} {}", num(width), num(height)));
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
    if l.show_title {
        let l = Label {
            text: db.title.clone(),
            fill: theme(tv, "quadrantTitleFill"),
            x: c.chart_width / 2.0,
            y: c.title_padding,
            font_size: c.title_font_size,
            left: false,
            top: true,
            rotation: 0.0,
        };
        text_node(&mut dom, title_g, &l, false);
    }
    for (fill, w, x1, y1, x2, y2) in borders {
        let l = dom.append(border_g, "line");
        dom.attr_num(l, "x1", x1);
        dom.attr_num(l, "y1", y1);
        dom.attr_num(l, "x2", x2);
        dom.attr_num(l, "y2", y2);
        dom.style(l, "stroke", Some(fill))?;
        dom.style(l, "stroke-width", Some(&num(w)))?;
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
        text_node(&mut dom, g, label, false);
    }
    for l in &axis {
        let g = dom.append(labels_g, "g");
        dom.attr(g, "class", "label");
        text_node(&mut dom, g, l, true);
    }
    for (x, y, fill, radius, _, stroke, stroke_width) in &points {
        let g = dom.append(points_g, "g");
        dom.attr(g, "class", "data-point");
        let ci = dom.append(g, "circle");
        dom.attr_num(ci, "cx", *x);
        dom.attr_num(ci, "cy", *y);
        dom.attr_num(ci, "r", *radius);
        dom.attr(ci, "fill", fill.as_str());
        dom.attr(ci, "stroke", stroke.as_str());
        dom.attr(ci, "stroke-width", stroke_width.as_str());
    }
    for (i, (_, _, _, _, label, _, _)) in points.iter().enumerate() {
        let g = dom.children(points_g)[i];
        text_node(&mut dom, g, label, true);
    }

    crate::diagrams::document::a11y(&mut dom, root, id, "quadrantChart", &db.acc_title, &db.acc_description);
    Ok(crate::diagrams::document::finish(&dom, root))
}

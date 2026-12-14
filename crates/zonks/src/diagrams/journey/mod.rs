//! Mermaid's user journey: its grammar (`parser.rs`), `journeyDb.js`,
//! `journeyRenderer.ts` and its `svgDraw.js`.
mod draw;
mod parser;

use crate::output::dom::{Dom, num};
use crate::text::fonts::{Font, FontBook};
use anyhow::{Context, Result, ensure};
use draw::{Bounds, actor_legend, draw_tasks, init_graphics};
#[cfg(test)]
use serde::Serialize;
use serde_json::Value;

/// A raw task.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Serialize))]
struct Task {
    section: String,
    people: Vec<String>,
    task: String,
    score: f64,
}

/// `journeyDb.js` with the common db fields.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct Db<'c> {
    #[cfg_attr(test, serde(skip))]
    config: &'c Value,
    #[cfg_attr(test, serde(skip))]
    current_section: String,
    sections: Vec<String>,
    tasks: Vec<Task>,
    title: String,
    acc_title: String,
    acc_description: String,
}

use crate::config::js::number_text as js_number;

impl<'c> Db<'c> {
    fn new(config: &'c Value) -> Self {
        Self {
            config,
            current_section: String::new(),
            sections: vec![],
            tasks: vec![],
            title: String::new(),
            acc_title: String::new(),
            acc_description: String::new(),
        }
    }

    fn sanitize(&self, t: &str) -> Result<String, String> {
        crate::text::sanitize::sanitize_text(t, self.config)
            .map(|t| crate::text::sanitize::text_value(&t))
            .map_err(String::from)
    }

    fn set_title(&mut self, t: &str) -> Result<(), String> {
        self.title = self.sanitize(t)?;
        Ok(())
    }

    fn set_acc_title(&mut self, t: &str) -> Result<(), String> {
        self.acc_title = self.sanitize(t)?.trim_start_matches(crate::parse::js_space).to_owned();
        Ok(())
    }

    fn set_acc_description(&mut self, t: &str) -> Result<(), String> {
        let t = self.sanitize(t)?;
        let mut out = String::new();
        let mut chars = t.chars().peekable();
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

    fn add_section(&mut self, t: &str) {
        self.current_section = t.to_owned();
        self.sections.push(t.to_owned());
    }

    /// `addTask(descr, taskData)`.
    fn add_task(&mut self, descr: &str, data: &str) {
        // `taskData.substr(1)`: without its `:`.
        let rest = &data[1..];
        let pieces: Vec<&str> = rest.split(':').collect();
        let score = js_number(pieces[0]);
        let people = if pieces.len() == 1 {
            vec![]
        } else {
            pieces[1].split(',').map(|p| p.trim_matches(crate::parse::js_space).to_owned()).collect()
        };
        self.tasks.push(Task {
            section: self.current_section.clone(),
            people,
            task: descr.to_owned(),
            score,
        });
    }

    /// `getActors()`: the people, unique, sorted by UTF-16 code units.
    fn actors(&self) -> Vec<String> {
        let mut all: Vec<String> = vec![];
        for t in &self.tasks {
            for p in &t.people {
                if !all.contains(p) {
                    all.push(p.clone());
                }
            }
        }
        crate::parse::js_sort(&mut all);
        all
    }
}

/// The database of a journey source: the front matter title, then the
/// parse.
pub(crate) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<Db<'c>> {
    let mut db = Db::new(cfg);
    if let Some(t) = &code.title {
        db.set_title(t).map_err(anyhow::Error::msg)?;
    }
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

/// `journey` settings (after `setConf(cnf.journey)`).
struct Conf {
    left_margin: f64,
    max_label_width: f64,
    box_text_margin: f64,
    width: f64,
    height: f64,
    diagram_margin_x: f64,
    diagram_margin_y: f64,
    task_margin: f64,
    task_font_size: f64,
    task_font_family: String,
    text_placement: String,
    actor_colours: Vec<String>,
    section_fills: Vec<String>,
    section_colours: Vec<String>,
    use_max_width: bool,
}

struct Draw<'a> {
    dom: Dom,
    book: &'a FontBook<'a>,
    /// The page font (`themeVariables.fontFamily` and `fontSize`).
    family: String,
    font: Font,
    conf: Conf,
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let jc = &cfg["journey"];
    let conf = Conf::new(jc)?;
    let tv = &cfg["themeVariables"];
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned();
    let size: f64 = tv["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    let book = fonts.book()?;
    let font = book.font_or_standard(&family, 400, false, size)?;
    let mut d = Draw {
        dom: crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?,
        book,
        family,
        font,
        conf,
    };
    let root = Dom::ROOT;
    // `initGraphics(diagram, id)`.
    init_graphics(&mut d, id);
    // The actors in sorted order give the colours and positions; the legend
    // lists `Object.keys(actors)`: array-index names first in numeric order,
    // and no `__proto__`, whose assignment sets the object's prototype (its
    // tasks still find it there).
    let names = db.actors();
    let index = |a: &str| a.parse::<u32>().ok().filter(|&n| n != u32::MAX && n.to_string() == a);
    let mut legend: Vec<usize> = (0..names.len()).filter(|&i| names[i] != "__proto__").collect();
    legend.sort_by_key(|&i| index(&names[i]).map_or((1, 0), |n| (0, n)));
    let colours: Vec<String> = (0..names.len())
        .map(|i| d.conf.actor_colours[i % d.conf.actor_colours.len()].clone())
        .collect();
    // `drawActorLegend`.
    let max_width = actor_legend(&mut d, &names, &legend, &colours)?;
    let left_margin = d.conf.left_margin + max_width;
    let mut bounds = Bounds::default();
    bounds.insert(0.0, 0.0, left_margin, legend.len() as f64 * 50.0);
    // `drawTasks`.
    let tasks = db.tasks.clone();
    draw_tasks(&mut d, &tasks, &names, &colours, left_margin, id, &mut bounds)?;
    let (ch, mx, my) = (d.conf.height, d.conf.diagram_margin_x, d.conf.diagram_margin_y);
    // The axis arrow below (stroke width 4) at `height * 4`: Mermaid's
    // bounds miss it when there are no tasks.
    bounds.insert(0.0, 0.0, left_margin, ch * 4.0 + 2.0);
    let box_ = bounds.0.expect("bounds");
    // `.attr('fill', titleColor)`: `String(value)`, absent removes it.
    let title_color = match &jc["titleColor"] {
        Value::Null => None,
        Value::Bool(b) => Some(b.to_string()),
        _ => Some(js_attr(jc, "titleColor")),
    };
    if !db.title.is_empty() {
        let t = d.dom.append(root, "text");
        d.dom.text(t, &db.title);
        d.dom.attr_num(t, "x", left_margin);
        d.dom.attr(t, "font-size", js_attr(jc, "titleFontSize"));
        d.dom.attr(t, "font-weight", "bold");
        d.dom.attr(t, "y", "25");
        if let Some(c) = title_color {
            d.dom.attr(t, "fill", c);
        }
        d.dom.attr(t, "font-family", js_attr(jc, "titleFontFamily"));
    }
    let height = box_[3] - box_[1] + 2.0 * my;
    let width = left_margin + box_[2] + 2.0 * mx;
    if d.conf.use_max_width {
        d.dom.attr(root, "style", format!("max-width: {}px;", num(width)));
    } else {
        d.dom.attr_num(root, "height", height);
        d.dom.attr_num(root, "width", width);
    }
    let l = d.dom.append(root, "line");
    d.dom.attr_num(l, "x1", left_margin);
    d.dom.attr_num(l, "y1", ch * 4.0);
    d.dom.attr_num(l, "x2", width - left_margin - 4.0);
    d.dom.attr_num(l, "y2", ch * 4.0);
    d.dom.attr(l, "stroke-width", "4");
    d.dom.attr(l, "stroke", "black");
    d.dom.attr(l, "marker-end", format!("url(#{id}-arrowhead)"));
    let extra = if db.title.is_empty() { 0.0 } else { 70.0 };
    // Mermaid's viewBox starts at y = -25 whatever the margin, so without
    // a title it ends 5 px above the drawing's bottom; it is extended to
    // reach it.
    let view_height = (height + extra).max(box_[3] + 25.0);
    d.dom
        .attr(root, "viewBox", format!("{} -25 {} {}", num(box_[0]), num(width), num(view_height)));
    d.dom.attr(root, "preserveAspectRatio", "xMinYMin meet");
    d.dom.attr_num(root, "height", view_height + 25.0);
    crate::diagrams::document::a11y(&mut d.dom, root, id, "journey", &db.acc_title, &db.acc_description);
    Ok(crate::diagrams::document::finish(&d.dom, root))
}

impl Conf {
    /// Reads `journey`; the colour lists must not be empty.
    fn new(jc: &Value) -> Result<Self> {
        let n = |k: &str| crate::config::number_or_default(jc.get(k), &format!("journey.{k}"));
        let strings = |k: &str| -> Result<Vec<String>> {
            jc.get(k)
                .and_then(Value::as_array)
                .with_context(|| format!("journey.{k}"))?
                .iter()
                .map(|v| v.as_str().map(str::to_owned).with_context(|| format!("journey.{k}")))
                .collect()
        };
        let conf = Conf {
            left_margin: n("leftMargin"),
            max_label_width: n("maxLabelWidth"),
            // `conf.boxTextMargin ?? 5`, used as `x + textMargin * 2`.
            box_text_margin: match jc.get("boxTextMargin") {
                Some(Value::Number(n)) => n.as_f64().unwrap_or(5.0),
                Some(Value::String(s)) => js_number(s),
                Some(Value::Bool(b)) => f64::from(u8::from(*b)),
                _ => 5.0,
            },
            width: n("width"),
            height: n("height"),
            diagram_margin_x: n("diagramMarginX"),
            diagram_margin_y: n("diagramMarginY"),
            task_margin: n("taskMargin"),
            task_font_size: n("taskFontSize"),
            task_font_family: jc["taskFontFamily"].as_str().context("journey.taskFontFamily")?.to_owned(),
            text_placement: jc["textPlacement"].as_str().unwrap_or("").to_owned(),
            actor_colours: strings("actorColours")?,
            section_fills: strings("sectionFills")?,
            section_colours: strings("sectionColours")?,
            use_max_width: jc.get("useMaxWidth").is_some_and(crate::config::js::truthy),
        };
        ensure!(
            !conf.actor_colours.is_empty() && !conf.section_fills.is_empty() && !conf.section_colours.is_empty(),
            "journey colour lists must not be empty"
        );
        Ok(conf)
    }
}

/// `journey.<key>` written as an attribute (`String(value)`); a value that
/// is neither text nor a number is the default.
fn js_attr(jc: &Value, key: &str) -> String {
    match &jc[key] {
        v @ (Value::String(_) | Value::Number(_)) => crate::config::js::string(v),
        _ => crate::config::default_value(&format!("journey.{key}"))
            .map(crate::config::js::string)
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests;

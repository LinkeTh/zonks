//! Mermaid's user journey: its grammar (`parser.rs`), `journeyDb.js`,
//! `journeyRenderer.ts` and its `svgDraw.js`.
mod draw;
mod paint;
mod parser;

use crate::diagrams::label::{LabelText, Reader};
use crate::output::dom::{Dom, num};
use crate::text::fonts::{Font, FontBook};
use anyhow::{Context, Result, ensure};
use draw::{Bounds, actor_legend, content_height, content_width, draw_tasks};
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
    title: LabelText,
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
            title: LabelText::default(),
            acc_title: String::new(),
            acc_description: String::new(),
        }
    }

    fn set_title(&mut self, t: &str) -> Result<(), String> {
        self.title = Reader::new(self.config, "journey").label(t).map_err(|e| format!("{e:#}"))?;
        Ok(())
    }

    fn set_acc_title(&mut self, t: &str) -> Result<(), String> {
        self.acc_title = crate::parse::common::acc_title(t);
        Ok(())
    }

    fn set_acc_description(&mut self, t: &str) -> Result<(), String> {
        self.acc_description = crate::parse::common::acc_description(t);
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
    /// The height of the section and task boxes: `height`, or the zonks
    /// default grown to their text
    /// ([`crate::config::zonks_defaults::journey_task_height`]).
    box_height: f64,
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
    /// How the labels are read.
    labels: Reader<'a>,
    /// The render's icon packs (label icons).
    icons: &'a crate::engine::IconPacks,
    /// The theme values of the stylesheet's rules.
    theme: paint::Theme,
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let jc = &cfg["journey"];
    let conf = Conf::new(jc)?;
    let tv = &cfg["themeVariables"];
    let theme = paint::Theme::new(cfg)?;
    tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let family = theme.family.clone();
    let size: f64 = theme.size.context("themeVariables.fontSize in px")?;
    let book = fonts.book()?;
    let font = book.font_or_standard(&family, 400, false, size)?;
    let mut d = Draw {
        dom: crate::diagrams::document::painted_root(id)?,
        book,
        family,
        font,
        conf,
        labels: Reader::new(cfg, "journey"),
        icons,
        theme,
    };
    let root = Dom::ROOT;
    // `initGraphics(diagram, id)`'s arrowhead is drawn in place
    // ([`draw::ARROWHEAD`]).
    // The actors in sorted order give the colours and positions; the legend
    // lists `Object.keys(actors)`: array-index names first in numeric order,
    // and no `__proto__`, whose assignment sets the object's prototype (its
    // tasks still find it there).
    let names = db.actors();
    let index = |a: &str| a.parse::<u32>().ok().filter(|&n| n != u32::MAX && n.to_string() == a);
    let mut legend: Vec<usize> = (0..names.len()).filter(|&i| names[i] != "__proto__").collect();
    legend.sort_by_key(|&i| index(&names[i]).map_or((1, 0), |n| (0, n)));
    let colours = actor_colours(&d.conf.actor_colours, config.explicit().get("journey.actorColours"), names.len());
    // `drawActorLegend`.
    let max_width = actor_legend(&mut d, &names, &legend, &colours)?;
    let left_margin = d.conf.left_margin + max_width;
    let mut bounds = Bounds::default();
    bounds.insert(0.0, 0.0, left_margin, legend.len() as f64 * 50.0);
    // `drawTasks`.
    let tasks = db.tasks.clone();
    if !config.explicit().contains("journey.width") {
        d.conf.width = crate::config::zonks_defaults::journey_task_width(content_width(&d, &tasks)?);
    }
    if !config.explicit().contains("journey.height") {
        d.conf.box_height = crate::config::zonks_defaults::journey_task_height(d.conf.height, content_height(&d, &tasks)?);
    }
    // What the boxes grew by moves each row below them by as much.
    let grow = d.conf.box_height - d.conf.height;
    draw_tasks(&mut d, &tasks, &names, &colours, left_margin, &mut bounds)?;
    let (ch, mx, my) = (d.conf.height, d.conf.diagram_margin_x, d.conf.diagram_margin_y);
    // The axis arrow below (stroke width 4) at `height * 4`: Mermaid's
    // bounds miss it when there are no tasks.
    let axis_y = ch * 4.0 + 2.0 * grow;
    bounds.insert(0.0, 0.0, left_margin, axis_y + 2.0);
    let box_ = bounds.0.expect("bounds");
    // `.attr('fill', titleColor)`: `String(value)`, absent removes it. An
    // empty value (the default `titleColor: ""`) is left out (jdi #470):
    // Mermaid writes `fill=""`, which browsers ignore (the title takes the
    // diagram's `fill: textColor`) but resvg paints black, unreadable on a
    // dark theme.
    let title_color = match &jc["titleColor"] {
        Value::Null => None,
        Value::Bool(b) => Some(b.to_string()),
        _ => Some(js_attr(jc, "titleColor")).filter(|c| !c.is_empty()),
    };
    // The title's box: left, top, right, bottom.
    let mut title_box = None;
    if !db.title.is_empty() {
        let (size, family) = (js_attr(jc, "titleFontSize"), js_attr(jc, "titleFontFamily"));
        let px = title_font_size(&size, d.book, d.font);
        let drawn_family = if crate::text::fonts::parse_family_list(&family).is_ok() {
            family.as_str()
        } else {
            d.family.as_str()
        };
        let font = crate::text::inline::LabelFont {
            weight: 700,
            ..crate::text::inline::LabelFont::new(drawn_family, px)
        };
        let laid = if px <= TITLE_SIZE_MAX {
            crate::diagrams::label::label(d.book, d.icons, font, &db.title, Default::default())?
        } else {
            None
        };
        if let Some(laid) = laid {
            let at = crate::text::inline::Placed {
                x: left_margin,
                // Its last line keeps the title's place.
                y: 25.0 - crate::diagrams::label::extra_height(Some(&laid)),
                color: title_color.as_deref(),
                ..Default::default()
            };
            let g = crate::text::inline::append(&mut d.dom, root, &laid, &at)?;
            crate::output::paint::inline_styles(&mut d.dom, g, &|dom, n| d.theme.label_rules(dom, n));
            let b = at.bounds(&laid);
            title_box = Some([b.x, b.y, b.x + b.w, b.y + b.h]);
        } else {
            let t = d.dom.append(root, "text");
            d.dom.text(t, &db.title);
            d.dom.attr_num(t, "x", left_margin);
            d.dom.attr(t, "font-size", &size);
            d.dom.attr(t, "font-weight", "bold");
            d.dom.attr(t, "y", "25");
            if let Some(c) = title_color {
                d.dom.attr(t, "fill", c);
            }
            d.dom.attr(t, "font-family", &family);
            title_box = measure_title(d.book, (d.font, &d.family), &db.title, &size, &family, left_margin)?;
        }
    }
    let height = box_[3] - box_[1] + 2.0 * my;
    let width = left_margin + box_[2] + 2.0 * mx;
    let extra = if db.title.is_empty() { 0.0 } else { 70.0 };
    // Mermaid's viewBox starts at y = -25 whatever the margin, so without
    // a title it ends 5 px above the drawing's bottom; it is extended to
    // reach it, and the axis arrow's head (without tasks the lowest part).
    let bottom = box_[3].max(axis_y + draw::ARROWHEAD_HALF_HEIGHT);
    let mut view = [box_[0], -25.0, width, (height + extra).max(bottom + 25.0)];
    if let Some([left, top, right, bottom]) = title_box {
        // Mermaid's view box leaves the title out; zonks grows it to
        // hold the title, moving nothing inside.
        let grow = crate::config::zonks_defaults::journey_title_overflow;
        let (l, t) = (grow(view[0] - left), grow(view[1] - top));
        let r = grow(right - (view[0] + view[2]));
        let b = grow(bottom - (view[1] + view[3]));
        view = [view[0] - l, view[1] - t, view[2] + l + r, view[3] + t + b];
    }
    let [view_x, view_y, view_width, view_height] = view;
    if d.conf.use_max_width {
        d.dom.attr(root, "style", format!("max-width: {}px;", num(view_width)));
    } else {
        d.dom.attr_num(root, "height", height);
        d.dom.attr_num(root, "width", view_width);
    }
    let l = d.dom.append(root, "line");
    d.dom.attr_num(l, "x1", left_margin);
    d.dom.attr_num(l, "y1", axis_y);
    d.dom.attr_num(l, "x2", width - left_margin - 4.0);
    d.dom.attr_num(l, "y2", axis_y);
    d.dom.attr(l, "stroke-width", "4");
    d.dom.attr(l, "stroke", "black");
    d.theme.line().write(&mut d.dom, l, None);
    draw::arrowhead(&mut d.dom, l, width - left_margin - 4.0, axis_y);
    d.dom.attr(
        root,
        "viewBox",
        format!("{} {} {} {}", num(view_x), num(view_y), num(view_width), num(view_height)),
    );
    d.dom.attr(root, "preserveAspectRatio", "xMinYMin meet");
    d.dom.attr_num(root, "height", view_height + 25.0);
    crate::diagrams::document::mermaid13_root(
        &mut d.dom,
        root,
        &config.resolved.config,
        (id, "mermaid mermaid-journey", "journey"),
        &db.acc_title,
        &db.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(d.dom.document(root, true))
}

/// Mermaid 12.4.1's `journey.actorColours` default.
const DEFAULT_ACTOR_COLOURS: [&str; 6] = ["#8FBC8F", "#7CFC00", "#00FFFF", "#20B2AA", "#B0E0E6", "#FFFFE0"];

/// The colour of each of `count` actors. An `actorColours` list the user
/// wrote replaces the defaults and cycles from the first actor (Mermaid 13;
/// a non-string entry takes the default of its slot). Mermaid 12.4.1's
/// configuration merge appended it to the six defaults (`merged`), so it
/// reached actor 7 on.
fn actor_colours(merged: &[String], authored: Option<&Value>, count: usize) -> Vec<String> {
    let authored = authored.and_then(Value::as_array).filter(|list| !list.is_empty());
    (0..count)
        .map(|i| match authored {
            Some(list) => list[i % list.len()]
                .as_str()
                .unwrap_or(DEFAULT_ACTOR_COLOURS[i % DEFAULT_ACTOR_COLOURS.len()])
                .to_owned(),
            None => merged[i % merged.len()].clone(),
        })
        .collect()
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
            box_height: n("height"),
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

/// The largest title font size zonks grows the view box for; a larger
/// title keeps Mermaid's view box rather than an absurd one.
const TITLE_SIZE_MAX: f64 = 1e4;

/// The box (left, top, right, bottom) of the title `text` drawn at `x`
/// with baseline 25 in bold `family` at the `font-size` attribute `size`;
/// `page` is the SVG's font and `page_family` its family, which a
/// `font-family` attribute a browser ignores leaves the title. `None`
/// when the title has no width or is larger than [`TITLE_SIZE_MAX`].
fn measure_title(book: &FontBook, (page, page_family): (Font, &str), text: &str, size: &str, family: &str, x: f64) -> Result<Option<[f64; 4]>> {
    let size = title_font_size(size, book, page);
    if size > TITLE_SIZE_MAX {
        return Ok(None);
    }
    let family = if crate::text::fonts::parse_family_list(family).is_ok() {
        family
    } else {
        page_family
    };
    let font = book.font_or_standard(family, 700, false, size)?;
    let b = crate::text::measure::svg_text_box_at(book, &[(font, text.to_owned())], 25.0)?;
    Ok((b.width > 0.0).then_some([x + b.start_x, b.y, x + b.start_x + b.width, b.y + b.height]))
}

/// The title's font size from its `font-size` attribute (`value`, e.g.
/// `4ex` or `5rem`) as a browser resolves it, `page` being the SVG's font
/// (`themeVariables.fontFamily` and `fontSize`, which the title inherits):
/// a plain number and `px` as given, the absolute units in CSS pixels,
/// `em` and `%` against the page font's size, `ex` against its x-height
/// (usvg takes half the size instead, so the PNG title can be slightly
/// smaller), `rem` against the root's 16 px. A value a browser ignores
/// (no number, a negative one, another unit) inherits the page size.
fn title_font_size(value: &str, book: &FontBook, page: Font) -> f64 {
    let text = value.trim();
    let unit_at = text.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '+')).unwrap_or(text.len());
    let (number, unit) = text.split_at(unit_at);
    let valid = !number.is_empty() && !number.ends_with('.') && number.matches('.').count() <= 1;
    let Some(n) = number.parse::<f64>().ok().filter(|n| valid && n.is_finite()) else {
        return page.size;
    };
    match unit.to_ascii_lowercase().as_str() {
        "" | "px" => n,
        "pt" => n * 4.0 / 3.0,
        "pc" => n * 16.0,
        "in" => n * 96.0,
        "cm" => n * 96.0 / 2.54,
        "mm" => n * 96.0 / 25.4,
        "q" => n * 96.0 / 101.6,
        "em" => n * page.size,
        "%" => n / 100.0 * page.size,
        // CSS: a font without an x-height takes 0.5 em.
        "ex" => n * crate::text::measure::x_height(book, page).unwrap_or(page.size / 2.0),
        "rem" => n * 16.0,
        _ => page.size,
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

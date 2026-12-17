//! Mermaid's Gantt chart: `ganttDb`, `ganttRenderer` and the grammar
//! (`parser.rs`). Dates
//! are calendar times in UTC on the `time` crate ([`calendar`]); `dateFormat` follows
//! dayjs's tokens ([`dateformat`]), `axisFormat` and the ticks d3's
//! ([`ticks`]). The clock and the default width come from the session.
mod axis;
mod calendar;
mod dateformat;
mod db;
mod draw;
mod parser;
mod ticks;

use crate::config::zonks_defaults::gantt_left_padding;
use crate::output::dom::{Dom, num};
use anyhow::{Context, Result, bail, ensure};
use db::{Db, max_intersections};
use draw::{Chart, Conf, conf};
use serde_json::Value;
use ticks::TimeScale;

/// The session inputs of a render.
pub(crate) struct Host {
    /// The chart's width without `gantt.useWidth`.
    pub(crate) width: f64,
    /// The clock, in milliseconds since the Unix epoch.
    pub(crate) now: i64,
}

/// The database of a Gantt source at the clock `now`.
fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value, now: i64) -> Result<Db<'c>> {
    let mut db = Db::new(cfg, now);
    if let Some(t) = &code.title {
        db.set_title(t).map_err(anyhow::Error::msg)?;
    }
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

/// [`parse_db_with`] with `source` preprocessed here (tests; a render
/// passes its own preprocessing).
#[cfg(test)]
fn parse_db<'c>(source: &str, cfg: &'c Value, now: i64) -> Result<Db<'c>> {
    let code = crate::config::preprocess_diagram(source).map_err(anyhow::Error::msg)?;
    parse_db_with(&code, cfg, now)
}

/// Parses `source` and draws it as `ganttRenderer.draw` does.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    host: Host,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let Host { width, now } = host;
    let mut db = parse_db_with(&*config.code_for(source)?, cfg, now)?;
    let mut conf = conf(&cfg["gantt"])?;

    // `draw`.
    let w = conf.use_width.unwrap_or(width);
    db.compile()?;
    ensure!(
        db.tasks.iter().all(|t| t.start_time.is_some() && t.end_time.is_some()),
        "gantt tasks without valid start and end dates are not implemented"
    );
    let non_vert: Vec<usize> = (0..db.tasks.len()).filter(|&i| !db.tasks[i].vert).collect();
    // The compact mode's `categoryElements[section].push` throws for an
    // `Object.prototype` member (it finds the inherited member).
    if conf.compact
        && let Some(s) = non_vert
            .iter()
            .map(|&i| &db.tasks[i].section)
            .find(|s| crate::diagrams::venn::OBJECT_PROTOTYPE_MEMBERS.contains(&s.as_str()))
    {
        bail!("categoryElements[element.section].push is not a function (gantt section {s:?})");
    }
    // `checkUnique(categories)`: `hash.__proto__ = true` sets nothing, so
    // every `__proto__` task adds another entry.
    let mut categories: Vec<String> = vec![];
    for &i in &non_vert {
        let s = &db.tasks[i].section;
        if s == "__proto__" || !categories.contains(s) {
            categories.push(s.clone());
        }
    }
    let gap = conf.bar_height + conf.bar_gap;
    let (h, heights) = category_heights(&mut db, &conf, &non_vert, &categories, gap);
    if !config.explicit().contains("gantt.leftPadding") {
        let widest = widest_section_label(&heights, &conf, cfg, fonts)?;
        conf.left_padding = gantt_left_padding(conf.left_padding, widest, w);
    }

    let mut dom = svg_root(id, config, w, h)?;
    let svg = Dom::ROOT;

    // The domain (NaN without tasks).
    let d0 = db.tasks.iter().filter_map(|t| t.start_time).min().map_or(f64::NAN, |t| t as f64);
    let d1 = db.tasks.iter().filter_map(|t| t.end_time).max().map_or(f64::NAN, |t| t as f64);
    let scale = TimeScale {
        d0,
        d1,
        r0: 0.0,
        r1: w - conf.left_padding - conf.right_padding,
    };
    // `taskArray.sort(taskCompare)` (stable; the dates are all valid).
    let mut order: Vec<usize> = (0..db.tasks.len()).collect();
    order.sort_by_key(|&i| db.tasks[i].start_time);

    let (ids, task_ids) = draw::task_ids(id, &db);
    let chart = Chart {
        id,
        svg,
        conf: &conf,
        scale,
        gap,
        page_width: w,
        page_height: h,
        categories,
        task_ids,
        ids: std::cell::RefCell::new(ids),
    };
    chart.draw_exclude_days(&mut dom, &db, &order)?;
    chart.make_grid(&mut dom, &db)?;
    // `drawRects`: the vertical markers last.
    order.sort_by_key(|&i| db.tasks[i].vert);
    let non_vert_sorted: Vec<usize> = order.iter().copied().filter(|&i| !db.tasks[i].vert).collect();
    chart.draw_section_rects(&mut dom, &db, &non_vert_sorted);
    let tasks_g = dom.append(svg, "g");
    let rows = non_vert_sorted.len() as f64;
    chart.draw_task_rects(&mut dom, tasks_g, &db, &order, rows);
    chart.draw_task_labels(&mut dom, tasks_g, &db, &order, rows, cfg, fonts)?;
    chart.vert_labels(&mut dom, &heights);
    chart.draw_today(&mut dom, &db, now);

    finish(dom, &conf, &db, id, w, h)
}

/// The widest line of the section titles `vertLabels` draws (at x = 10,
/// in the `sectionFontSize` attribute's size, unwrapped).
fn widest_section_label(heights: &[(String, f64)], conf: &Conf, cfg: &Value, fonts: &crate::fonts::RenderFonts) -> Result<f64> {
    if heights.is_empty() {
        return Ok(0.0);
    }
    let size = crate::config::js::parse_font_size(&Value::String(conf.section_font_size.clone())).unwrap_or(conf.font_size);
    let family = cfg["themeVariables"]["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let book = fonts.book()?;
    let font = book.font_or_standard(family, 400, false, size)?;
    heights
        .iter()
        .flat_map(|(category, _)| crate::text::measure::split_line_breaks(category))
        .try_fold(0.0_f64, |widest, row| {
            let text = crate::text::sanitize::text_value(row);
            let width = crate::text::measure::svg_line_edges(book, font, &text, 0.0)?.map_or(0.0, |e| e.width);
            Ok(widest.max(width))
        })
}

/// The svg root (`appendDivSvgG`) with the stylesheet and its viewBox.
fn svg_root(id: &str, config: &crate::config::RenderConfig, w: f64, h: f64) -> Result<Dom> {
    let mut dom = crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?;
    let svg = Dom::ROOT;
    dom.attr(svg, "viewBox", format!("0 0 {} {}", num(w), num(h)));
    Ok(dom)
}

/// `configureSvgSize`, the title, the accessibility attributes and the
/// serialized document.
fn finish(mut dom: Dom, conf: &Conf, db: &Db, id: &str, w: f64, h: f64) -> Result<crate::output::Rendered> {
    let svg = Dom::ROOT;
    // `configureSvgSize(svg, h, w, useMaxWidth)`.
    crate::diagrams::document::configure_size(&mut dom, svg, conf.use_max_width, w, h);
    let title = dom.append(svg, "text");
    dom.text(title, &db.title);
    dom.attr_num(title, "x", w / 2.0);
    dom.attr_num(title, "y", conf.title_top_margin);
    dom.attr(title, "class", "titleText");

    crate::diagrams::document::a11y(&mut dom, svg, id, "gantt", &db.acc_title, &db.acc_description);
    Ok(crate::diagrams::document::finish(&dom, svg))
}

/// The svg height and `categoryHeights` (section → rows, in JavaScript key
/// order); the compact mode assigns the task rows.
fn category_heights(db: &mut Db, conf: &Conf, non_vert: &[usize], categories: &[String], gap: f64) -> (f64, Vec<(String, f64)>) {
    let mut h = 2.0 * conf.top_padding;
    // `categoryHeights` (a plain object: its keys in JavaScript order).
    let mut heights: Vec<(String, f64)> = vec![];
    if conf.compact {
        let mut elements: Vec<(String, Vec<usize>)> = vec![];
        for &i in non_vert {
            let s = &db.tasks[i].section;
            match elements.iter_mut().find(|e| e.0 == *s) {
                Some(e) => e.1.push(i),
                None => elements.push((s.clone(), vec![i])),
            }
        }
        let keys: Vec<String> = elements.iter().map(|e| e.0.clone()).collect();
        let mut intersections = 0.0;
        for k in crate::diagrams::venn::vennjs::key_order(&keys) {
            let (category, members) = &elements[k];
            let height = max_intersections(&mut db.tasks, members, intersections) + 1.0;
            intersections += height;
            h += height * gap;
            heights.push((category.clone(), height));
        }
    } else {
        h += non_vert.len() as f64 * gap;
        for c in categories {
            let count = non_vert.iter().filter(|&&i| db.tasks[i].section == *c).count();
            heights.push((c.clone(), count as f64));
        }
    }
    // `categoryHeights.__proto__ = n` sets no key.
    heights.retain(|e| e.0 != "__proto__");
    let keys: Vec<String> = heights.iter().map(|e| e.0.clone()).collect();
    let heights = crate::diagrams::venn::vennjs::key_order(&keys)
        .into_iter()
        .map(|k| heights[k].clone())
        .collect();
    (h, heights)
}

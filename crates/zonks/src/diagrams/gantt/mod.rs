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
mod paint;
mod parser;
mod ticks;

use crate::config::zonks_defaults::gantt_left_padding;
use crate::output::dom::{Dom, num};
use anyhow::{Context, Result, bail};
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
    icons: &crate::engine::IconPacks,
    host: Host,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let Host { width, now } = host;
    let mut db = parse_db_with(&*config.code_for(source)?, cfg, now)?;
    let mut conf = conf(cfg);
    cfg["themeVariables"]["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let theme = config
        .resolved
        .shared("gantt", "", &[], crate::config::SHARED_THEME_BYTES, || paint::Theme::new(cfg))?;

    // `draw`.
    let w = conf.use_width.unwrap_or(width);
    db.compile()?;
    // Tasks whose `after`/`until` lists wait for each other keep their row
    // but draw no bar and no label (Mermaid 13, #4424).
    let unresolved: Vec<&str> = db
        .tasks
        .iter()
        .filter(|t| t.start_time.is_none() || t.end_time.is_none())
        .map(|t| t.id.as_deref().unwrap_or("undefined"))
        .collect();
    if !unresolved.is_empty() {
        crate::engine::warn(
            crate::engine::WarningKind::ConflictingConstraint,
            format!(
                "no dates could be worked out for gantt task(s) {}: their `after`/`until` ids wait for each other; drawn without a bar",
                unresolved.iter().map(|id| format!("\"{id}\"")).collect::<Vec<_>>().join(", ")
            ),
        );
    }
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
        let widest = widest_section_label(&heights, &conf, (&theme, cfg), fonts, icons)?;
        conf.left_padding = gantt_left_padding(conf.left_padding, widest, w);
    }

    let mut dom = svg_root(id, w, h)?;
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
        theme: &theme,
    };
    let resolved = |order: &[usize]| -> Vec<usize> {
        order
            .iter()
            .copied()
            .filter(|&i| db.tasks[i].start_time.is_some() && db.tasks[i].end_time.is_some())
            .collect()
    };
    chart.draw_exclude_days(&mut dom, &db, &resolved(&order))?;
    chart.make_grid(&mut dom, &db)?;
    // `drawRects`: the vertical markers last.
    order.sort_by_key(|&i| db.tasks[i].vert);
    let non_vert_sorted: Vec<usize> = order.iter().copied().filter(|&i| !db.tasks[i].vert).collect();
    chart.draw_section_rects(&mut dom, &db, &non_vert_sorted);
    let tasks_g = dom.append(svg, "g");
    let rows = non_vert_sorted.len() as f64;
    let drawn = resolved(&order);
    chart.draw_task_rects(&mut dom, tasks_g, &db, &drawn, rows);
    let text = draw::Text::new(&theme, cfg, fonts, icons)?;
    chart.draw_task_labels(&mut dom, tasks_g, &db, &drawn, rows, &text)?;
    chart.link_tasks(&mut dom, tasks_g, &db, &drawn);
    chart.vert_labels(&mut dom, &heights, &text)?;
    chart.draw_today(&mut dom, &db, now);

    finish(dom, (&conf, cfg), &db, id, w, h, &text, &theme)
}

/// The widest line of the section titles `vertLabels` draws (at x = 10,
/// in the `sectionFontSize` attribute's size, unwrapped).
fn widest_section_label(
    heights: &[(String, f64)],
    conf: &Conf,
    (theme, cfg): (&paint::Theme, &Value),
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<f64> {
    if heights.is_empty() {
        return Ok(0.0);
    }
    let size = crate::config::js::parse_font_size(&Value::String(conf.section_font_size.clone())).unwrap_or(conf.font_size);
    let book = fonts.book()?;
    let font = book.font_or_standard(&theme.family, 400, false, size)?;
    let text = draw::Text::new(theme, cfg, fonts, icons)?;
    let mut widest = 0.0_f64;
    for (category, _) in heights {
        if let Some(label) = text.section(category, conf)? {
            widest = widest.max(label.width);
            continue;
        }
        for row in crate::text::measure::split_line_breaks(category) {
            let text = crate::text::sanitize::text_value(row);
            let width = crate::text::measure::svg_line_edges(book, font, &text, 0.0)?.map_or(0.0, |e| e.width);
            widest = widest.max(width);
        }
    }
    Ok(widest)
}

/// The svg root (`appendDivSvgG`) with its paint and its viewBox.
fn svg_root(id: &str, w: f64, h: f64) -> Result<Dom> {
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let svg = Dom::ROOT;
    dom.attr(svg, "viewBox", format!("0 0 {} {}", num(w), num(h)));
    Ok(dom)
}

/// `configureSvgSize`, the title, the accessibility attributes and the
/// serialized document.
#[expect(clippy::too_many_arguments)]
fn finish(
    mut dom: Dom,
    (conf, cfg): (&Conf, &Value),
    db: &Db,
    id: &str,
    w: f64,
    h: f64,
    text: &draw::Text,
    theme: &paint::Theme,
) -> Result<crate::output::Rendered> {
    let svg = Dom::ROOT;
    // `configureSvgSize(svg, h, w, useMaxWidth)`.
    crate::diagrams::document::configure_size(&mut dom, svg, conf.use_max_width, w, h);
    if let Some(label) = text.title(&db.title)? {
        let extra = crate::diagrams::label::extra_height(Some(&label));
        if extra > 0.0 {
            crate::diagrams::document::configure_size(&mut dom, svg, conf.use_max_width, w, h + extra);
            dom.attr(svg, "viewBox", format!("0 {} {} {}", num(-extra), num(w), num(h + extra)));
        }
        let at = crate::text::inline::Placed {
            x: w / 2.0,
            // Its last line keeps the title's place, the view grows above.
            y: conf.title_top_margin - extra,
            anchor: crate::text::inline::Anchor::Middle,
            class: "titleText",
            text_class: "titleText",
            ..Default::default()
        };
        let g = crate::text::inline::append(&mut dom, svg, &label, &at)?;
        // `.titleText` on the group and on the label's text.
        crate::output::paint::inline_styles(&mut dom, g, &|d, n| {
            if n == g {
                Some(theme.title().clone())
            } else {
                theme.label_rules(d, n, Some(theme.title()))
            }
        });
    } else {
        let title = dom.append(svg, "text");
        dom.text(title, &db.title);
        dom.attr_num(title, "x", w / 2.0);
        dom.attr_num(title, "y", conf.title_top_margin);
        dom.attr(title, "class", "titleText");
        theme.title().write(&mut dom, title, None);
    }

    crate::diagrams::document::mermaid13_root(
        &mut dom,
        svg,
        cfg,
        (id, "mermaid mermaid-gantt", "gantt"),
        &db.acc_title,
        &db.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(svg, true))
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

#[cfg(test)]
mod tests;

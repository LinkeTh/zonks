//! `ganttRenderer.draw`'s configuration, axes and drawing steps.
use super::axis::{custom_ticks, draw_axis};
use super::calendar::{self, MS_PER_DAY};
use super::dateformat;
use super::db::{Db, Task};
use super::ticks::{TickArg, TimeScale};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Context, Result, bail};
use serde_json::Value;

/// The `gantt` configuration values the renderer reads.
pub(super) struct Conf {
    pub(super) title_top_margin: f64,
    pub(super) bar_height: f64,
    pub(super) bar_gap: f64,
    pub(super) top_padding: f64,
    pub(super) right_padding: f64,
    pub(super) left_padding: f64,
    pub(super) grid_line_start_padding: f64,
    pub(super) font_size: f64,
    pub(super) section_font_size: f64,
    pub(super) number_section_styles: f64,
    pub(super) axis_format: Option<String>,
    pub(super) tick_interval: Option<String>,
    pub(super) top_axis: bool,
    pub(super) compact: bool,
    pub(super) weekday: String,
    pub(super) use_max_width: bool,
    pub(super) use_width: Option<f64>,
}

pub(super) fn conf(gc: &Value) -> Result<Conf> {
    let n = |k: &str| -> Result<f64> {
        gc.get(k)
            .and_then(Value::as_f64)
            .with_context(|| format!("non-numeric gantt.{k} is not implemented"))
    };
    let s = |k: &str| -> Result<Option<String>> {
        match gc.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(v)) => Ok(Some(v.clone())),
            Some(other) => bail!("the gantt.{k} value {other} is not implemented"),
        }
    };
    let truthy = |k: &str| gc.get(k).is_some_and(crate::config::js::truthy);
    Ok(Conf {
        title_top_margin: n("titleTopMargin")?,
        bar_height: n("barHeight")?,
        bar_gap: n("barGap")?,
        top_padding: n("topPadding")?,
        right_padding: n("rightPadding")?,
        left_padding: n("leftPadding")?,
        grid_line_start_padding: n("gridLineStartPadding")?,
        font_size: n("fontSize")?,
        section_font_size: n("sectionFontSize")?,
        number_section_styles: n("numberSectionStyles")?,
        axis_format: s("axisFormat")?,
        tick_interval: s("tickInterval")?,
        top_axis: truthy("topAxis"),
        compact: gc.get("displayMode").and_then(Value::as_str) == Some("compact"),
        weekday: s("weekday")?.unwrap_or_else(|| "sunday".into()),
        use_max_width: gc.get("useMaxWidth").is_none_or(crate::config::js::truthy),
        use_width: match gc.get("useWidth") {
            None | Some(Value::Null) => None,
            Some(Value::Number(v)) => v.as_f64(),
            Some(other) => bail!("the gantt.useWidth value {other} is not implemented"),
        },
    })
}

/// `lineBreakRegex` (`/<br\s*\/?>/gi`) splitting.
fn split_breaks(text: &str) -> Vec<String> {
    let lower: Vec<char> = text.chars().map(|c| c.to_ascii_lowercase()).collect();
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut current = String::new();
    let mut i = 0;
    while i < chars.len() {
        if lower[i..].starts_with(&['<', 'b', 'r']) {
            let mut j = i + 3;
            while j < chars.len() && crate::parse::js_space(chars[j]) {
                j += 1;
            }
            if chars.get(j) == Some(&'/') {
                j += 1;
            }
            if chars.get(j) == Some(&'>') {
                out.push(std::mem::take(&mut current));
                i = j + 1;
                continue;
            }
        }
        current.push(chars[i]);
        i += 1;
    }
    out.push(current);
    out
}

/// The geometry `ganttRenderer.draw` shares between its drawing steps.
pub(super) struct Chart<'c> {
    pub(super) id: &'c str,
    pub(super) svg: NodeId,
    pub(super) conf: &'c Conf,
    pub(super) scale: TimeScale,
    /// `barHeight + barGap`.
    pub(super) gap: f64,
    pub(super) page_width: f64,
    pub(super) page_height: f64,
    /// The unique sections of the non-vertical tasks (`categories`).
    pub(super) categories: Vec<String>,
    /// Each task's bar and text element ids ([`task_ids`]).
    pub(super) task_ids: Vec<(String, String)>,
    /// The SVG's id allocator, for the ids drawn after the tasks'.
    pub(super) ids: std::cell::RefCell<crate::svg::ids::Ids>,
}

impl Chart<'_> {
    /// The section style number of `section` (its last category index).
    fn section_of(&self, section: &str) -> Option<f64> {
        let mut found = None;
        for (i, c) in self.categories.iter().enumerate() {
            if c == section {
                found = Some(js_rem(i as f64, self.conf.number_section_styles));
            }
        }
        found
    }

    /// `drawExcludeDays`.
    pub(super) fn draw_exclude_days(&self, dom: &mut Dom, db: &Db, order: &[usize]) -> Result<()> {
        if db.excludes.is_empty() && db.includes.is_empty() {
            return Ok(());
        }
        let conf = self.conf;
        let (side_pad, top_pad) = (conf.left_padding, conf.top_padding);
        let mut min: Option<i64> = None;
        let mut max: Option<i64> = None;
        for &i in order {
            let (s, e) = (db.tasks[i].start_time.unwrap(), db.tasks[i].end_time.unwrap());
            if min.is_none_or(|m| s < m) {
                min = Some(s);
            }
            if max.is_none_or(|m| e > m) {
                max = Some(e);
            }
        }
        let (Some(min), Some(max)) = (min, max) else {
            return Ok(());
        };
        // Spans of six years or more draw no excluded days.
        if max >= calendar::add_months(min, 72)? {
            return Ok(());
        }
        // The group follows the span checks.
        let mut ranges: Vec<(i64, i64)> = vec![];
        let mut range: Option<(i64, i64)> = None;
        let mut d = min;
        while d <= max {
            if db.is_invalid_date(d)? {
                range = Some(match range {
                    None => (d, d),
                    Some((s, _)) => (s, d),
                });
            } else if let Some(r) = range.take() {
                ranges.push(r);
            }
            d += MS_PER_DAY;
        }
        let scale = &self.scale;
        let g = dom.append(self.svg, "g");
        for (i, (start, end)) in ranges.iter().enumerate() {
            let r = dom.append(g, "rect");
            dom.attr(
                r,
                "id",
                self.ids
                    .borrow_mut()
                    .derive(&format!("{}-exclude-{}", self.id, dateformat::format(*start, "YYYY-MM-DD")?)),
            );
            // The excluded days, clipped to the chart's range: Mermaid
            // starts a range at its first day's midnight, which can lie
            // before the first task (left of the chart, over the labels).
            let (r0, r1) = (scale.r0.min(scale.r1), scale.r0.max(scale.r1));
            let x0 = scale.scale(calendar::start_of_day(*start)).max(r0);
            let x1 = scale.scale(calendar::end_of_day(*end)).min(r1);
            dom.attr(r, "x", num(x0 + side_pad));
            dom.attr(r, "y", num(conf.grid_line_start_padding));
            dom.attr(r, "width", num(x1 - x0));
            dom.attr(r, "height", num(self.page_height - top_pad - conf.grid_line_start_padding));
            let (sx, ex) = (scale.scale(*start), scale.scale(*end));
            dom.attr(
                r,
                "transform-origin",
                format!(
                    "{}px {}px",
                    num(sx + side_pad + 0.5 * (ex - sx)),
                    num(i as f64 * self.gap + 0.5 * self.page_height)
                ),
            );
            dom.attr(r, "class", "exclude-range");
        }
        Ok(())
    }

    /// `makeGrid`: the bottom axis and the optional top axis.
    pub(super) fn make_grid(&self, dom: &mut Dom, db: &Db) -> Result<()> {
        let conf = self.conf;
        let (side_pad, top_pad) = (conf.left_padding, conf.top_padding);
        let axis_format = if !db.axis_format.is_empty() {
            db.axis_format.clone()
        } else if db.date_format == "D" {
            "%d".into()
        } else {
            conf.axis_format.clone().unwrap_or_else(|| "%Y-%m-%d".into())
        };
        let interval_text = match &db.tick_interval {
            Some(t) if !t.is_empty() => Some(t.clone()),
            _ => conf.tick_interval.clone(),
        };
        let weekday = if db.weekday.is_empty() {
            conf.weekday.clone()
        } else {
            db.weekday.clone()
        };
        let custom = custom_ticks(interval_text.as_deref(), &weekday, (self.scale.d0, self.scale.d1))?;
        let tick_arg = match custom {
            // `axis.ticks(interval)`: a `null` interval counts as no argument.
            Some(Some(interval)) => TickArg::Interval(interval),
            _ => TickArg::Count(10.0),
        };
        // d3-axis' offset on high-density displays: ticks on the dates.
        let offset = 0.0;
        let tick_size = -self.page_height + top_pad + conf.grid_line_start_padding;
        let bottom = dom.append(self.svg, "g");
        dom.attr(bottom, "class", "grid");
        dom.attr(
            bottom,
            "transform",
            format!("translate({}, {})", num(side_pad), num(self.page_height - 50.0)),
        );
        for t in draw_axis(dom, bottom, false, &self.scale, tick_size, &axis_format, &tick_arg, offset)? {
            dom.style(t, "text-anchor", Some("middle"))?;
            dom.attr(t, "fill", "#000");
            dom.attr(t, "stroke", "none");
            dom.attr(t, "font-size", "10");
            dom.attr(t, "dy", "1em");
        }
        if conf.top_axis {
            let top = dom.append(self.svg, "g");
            dom.attr(top, "class", "grid");
            dom.attr(top, "transform", format!("translate({}, {})", num(side_pad), num(top_pad)));
            for t in draw_axis(dom, top, true, &self.scale, tick_size, &axis_format, &tick_arg, offset)? {
                dom.style(t, "text-anchor", Some("middle"))?;
                dom.attr(t, "fill", "#000");
                dom.attr(t, "stroke", "none");
                dom.attr(t, "font-size", "10");
            }
        }
        Ok(())
    }

    /// The section background rows, one per distinct task row.
    pub(super) fn draw_section_rects(&self, dom: &mut Dom, db: &Db, non_vert_sorted: &[usize]) {
        let (gap, top_pad) = (self.gap, self.conf.top_padding);
        let sections_g = dom.append(self.svg, "g");
        let mut seen_orders: Vec<f64> = vec![];
        for &i in non_vert_sorted {
            let t = &db.tasks[i];
            if seen_orders.contains(&t.order) {
                continue;
            }
            seen_orders.push(t.order);
            let r = dom.append(sections_g, "rect");
            dom.attr(r, "x", "0");
            dom.attr(r, "y", num(t.order * gap + top_pad - 2.0));
            dom.attr(r, "width", num(self.page_width - self.conf.right_padding / 2.0));
            dom.attr(r, "height", num(gap));
            let class = match self.section_of(&t.section) {
                Some(n) => format!("section section{}", num(n)),
                None => "section section0".into(),
            };
            dom.attr(r, "class", class);
        }
    }

    /// The task bars; `rows` is the number of non-vertical tasks.
    pub(super) fn draw_task_rects(&self, dom: &mut Dom, tasks_g: NodeId, db: &Db, order: &[usize], rows: f64) {
        let conf = self.conf;
        let (gap, side_pad, top_pad) = (self.gap, conf.left_padding, conf.top_padding);
        let scale = &self.scale;
        let bar = conf.bar_height;
        let vert_height = rows * gap + bar * 2.0;
        for &i in order {
            let t = &db.tasks[i];
            let (s, e) = (scale.scale(t.start_time.unwrap()), scale.scale(t.end_time.unwrap()));
            let render_end = scale.scale(t.render_end_time.or(t.end_time).unwrap());
            let r = dom.append(tasks_g, "rect");
            dom.attr(r, "id", self.task_ids[i].0.as_str());
            dom.attr(r, "rx", "3");
            dom.attr(r, "ry", "3");
            let x = if t.milestone {
                s + side_pad + 0.5 * (e - s) - 0.5 * bar
            } else {
                s + side_pad
            };
            dom.attr(r, "x", num(x));
            let y = if t.vert { conf.grid_line_start_padding } else { t.order * gap + top_pad };
            dom.attr(r, "y", num(y));
            let width = if t.milestone {
                bar
            } else if t.vert {
                0.08 * bar
            } else {
                render_end - s
            };
            dom.attr(r, "width", num(width));
            dom.attr(r, "height", num(if t.vert { vert_height } else { bar }));
            dom.attr(
                r,
                "transform-origin",
                format!("{}px {}px", num(s + side_pad + 0.5 * (e - s)), num(t.order * gap + top_pad + 0.5 * bar)),
            );
            let sec = self.section_of(&t.section).unwrap_or(0.0);
            dom.attr(r, "class", format!("task{}{} {}", task_class(t), num(sec), t.classes.join(" ")));
        }
    }

    /// The task labels: measured before their classes apply (the root
    /// font); `rows` is the number of non-vertical tasks.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn draw_task_labels(
        &self,
        dom: &mut Dom,
        tasks_g: NodeId,
        db: &Db,
        order: &[usize],
        rows: f64,
        cfg: &Value,
        fonts: &crate::fonts::RenderFonts,
    ) -> Result<()> {
        let conf = self.conf;
        let (gap, side_pad, top_pad) = (self.gap, conf.left_padding, conf.top_padding);
        let scale = &self.scale;
        let bar = conf.bar_height;
        let book = fonts.book()?;
        let family = cfg["themeVariables"]["fontFamily"].as_str().context("themeVariables.fontFamily")?;
        let font = book.font_or_standard(family, 400, false, conf.font_size)?;
        let measure = |text: &str| -> Result<f64> {
            let collapsed = crate::text::measure::svg_collapse(&[text.to_owned()])?;
            let line = collapsed.first().map(|(_, s)| s.as_str()).unwrap_or("");
            Ok(crate::text::measure::svg_line_edges(book, font, line, 0.0)?.map_or(0.0, |e| e.width))
        };
        for &i in order {
            let t = &db.tasks[i];
            let text = dom.append(tasks_g, "text");
            dom.attr(text, "id", self.task_ids[i].1.as_str());
            dom.text(text, &t.task);
            dom.attr(text, "font-size", num(conf.font_size));
            let (s, e) = (scale.scale(t.start_time.unwrap()), scale.scale(t.end_time.unwrap()));
            let text_width = if t.vert { 0.0 } else { measure(&t.task)? };
            let x = if t.vert {
                s + side_pad
            } else {
                let mut start_x = s;
                let mut end_x = scale.scale(t.render_end_time.or(t.end_time).unwrap());
                if t.milestone {
                    start_x += 0.5 * (e - s) - 0.5 * bar;
                    end_x = start_x + bar;
                }
                if text_width > end_x - start_x {
                    if end_x + text_width + 1.5 * conf.left_padding > self.page_width {
                        start_x + side_pad - 5.0
                    } else {
                        end_x + side_pad + 5.0
                    }
                } else {
                    (end_x - start_x) / 2.0 + start_x + side_pad
                }
            };
            dom.attr(text, "x", num(x));
            let y = if t.vert {
                conf.grid_line_start_padding + rows * gap + 60.0
            } else {
                t.order * gap + conf.bar_height / 2.0 + (conf.font_size / 2.0 - 2.0) + top_pad
            };
            dom.attr(text, "y", num(y));
            // The class: the end without `renderEndTime`, milestones unshifted.
            let text_width = if t.vert { measure(&t.task)? } else { text_width };
            let start_x = s;
            let end_x = if t.milestone { start_x + bar } else { e };
            let class_str = t.classes.join(" ");
            let sec = num(self.section_of(&t.section).unwrap_or(0.0));
            let kind = text_kind(t, &sec);
            let class = if text_width > end_x - start_x {
                if end_x + text_width + 1.5 * conf.left_padding > self.page_width {
                    format!("{class_str} taskTextOutsideLeft taskTextOutside{sec} {kind}")
                } else {
                    format!("{class_str} taskTextOutsideRight taskTextOutside{sec} {kind} width-{}", num(text_width))
                }
            } else {
                format!("{class_str} taskText taskText{sec} {kind} width-{}", num(text_width))
            };
            dom.attr(text, "class", class);
        }
        Ok(())
    }

    /// `vertLabels`: the section titles.
    pub(super) fn vert_labels(&self, dom: &mut Dom, heights: &[(String, f64)]) {
        let conf = self.conf;
        let (gap, top_pad) = (self.gap, conf.top_padding);
        let labels = dom.append(self.svg, "g");
        let mut prev_gap = 0.0;
        for (i, (category, height)) in heights.iter().enumerate() {
            let rows = split_breaks(category);
            let text = dom.append(labels, "text");
            let dy = -(rows.len() as f64 - 1.0) / 2.0;
            dom.attr(text, "dy", format!("{}em", num(dy)));
            for (j, row) in rows.iter().enumerate() {
                let tspan = dom.append(text, "tspan");
                dom.attr(tspan, "alignment-baseline", "central");
                dom.attr(tspan, "x", "10");
                if j > 0 {
                    dom.attr(tspan, "dy", "1em");
                }
                dom.text(tspan, &crate::text::sanitize::text_value(row));
            }
            dom.attr(text, "x", "10");
            let y = if i > 0 {
                prev_gap += heights[i - 1].1;
                height * gap / 2.0 + prev_gap * gap + top_pad
            } else {
                height * gap / 2.0 + top_pad
            };
            dom.attr(text, "y", num(y));
            dom.attr(text, "font-size", num(conf.section_font_size));
            let class = match self.categories.iter().position(|c| c == category) {
                Some(n) => format!("sectionTitle sectionTitle{}", num(js_rem(n as f64, conf.number_section_styles))),
                None => "sectionTitle".into(),
            };
            dom.attr(text, "class", class);
        }
    }

    /// `drawToday`, only when today lies in the chart's time range: Mermaid
    /// also draws it far outside the chart (at any distance) and at `NaN`
    /// without tasks.
    pub(super) fn draw_today(&self, dom: &mut Dom, db: &Db, now: i64) {
        let (d0, d1) = (self.scale.d0.min(self.scale.d1), self.scale.d0.max(self.scale.d1));
        if db.today_marker == "off" || !(d0..=d1).contains(&(now as f64)) {
            return;
        }
        let conf = self.conf;
        let g = dom.append(self.svg, "g");
        dom.attr(g, "class", "today");
        let line = dom.append(g, "line");
        let x = self.scale.scale(now) + conf.left_padding;
        dom.attr(line, "x1", num(x));
        dom.attr(line, "x2", num(x));
        dom.attr(line, "y1", num(conf.title_top_margin));
        dom.attr(line, "y2", num(self.page_height - conf.title_top_margin));
        dom.attr(line, "class", "today");
        if !db.today_marker.is_empty() {
            dom.attr(line, "style", db.today_marker.replace(',', ";"));
        }
    }
}

/// A task bar's state classes (` active`, ` doneCrit`, ` milestone  task`…).
/// Each task's bar and text element ids, and the SVG's id allocator: the
/// diagram's id and the task's (repeats get `-2`, `-3`, ...), and that id
/// with `-text`; every id written as the source gives it (the root, the
/// accessibility elements, each task's first bar) is reserved first, so no
/// suffixed or derived id takes one (`a, a, a-2`; `x` beside `x-text`).
pub(super) fn task_ids(id: &str, db: &Db) -> (crate::svg::ids::Ids, Vec<(String, String)>) {
    let mut ids = crate::svg::ids::Ids::new();
    let base = |t: &super::db::Task| format!("{id}-{}", t.id.as_deref().unwrap_or("undefined"));
    for reserved in [id.to_owned(), format!("chart-desc-{id}"), format!("chart-title-{id}")] {
        ids.reserve(reserved);
    }
    for t in &db.tasks {
        ids.reserve(base(t));
    }
    let bars: Vec<String> = db.tasks.iter().map(|t| ids.claim(&base(t))).collect();
    let pairs = bars
        .into_iter()
        .map(|bar| {
            let text = ids.derive(&format!("{bar}-text"));
            (bar, text)
        })
        .collect();
    (ids, pairs)
}

fn task_class(t: &Task) -> String {
    let mut task_class = String::new();
    if t.active {
        task_class = if t.crit { " activeCrit".into() } else { " active".into() };
    } else if t.done {
        task_class = if t.crit { " doneCrit".into() } else { " done".into() };
    } else if t.crit {
        task_class = " crit".into();
    }
    if task_class.is_empty() {
        task_class = " task".into();
    }
    if t.milestone {
        task_class = format!(" milestone {task_class}");
    }
    if t.vert {
        task_class = format!(" vert {task_class}");
    }
    task_class
}

/// A task label's state classes for section number `sec`.
fn text_kind(t: &Task, sec: &str) -> String {
    let mut kind = String::new();
    if t.active {
        kind = if t.crit {
            format!("activeCritText{sec}")
        } else {
            format!("activeText{sec}")
        };
    }
    if t.done {
        kind = if t.crit {
            format!("{kind} doneCritText{sec}")
        } else {
            format!("{kind} doneText{sec}")
        };
    } else if t.crit {
        kind = format!("{kind} critText{sec}");
    }
    if t.milestone {
        kind.push_str(" milestoneText");
    }
    if t.vert {
        kind.push_str(" vertText");
    }
    kind
}

/// JavaScript `%`.
fn js_rem(a: f64, b: f64) -> f64 {
    a % b
}

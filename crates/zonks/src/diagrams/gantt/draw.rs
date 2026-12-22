//! `ganttRenderer.draw`'s configuration, axes and drawing steps.
use super::axis::{custom_ticks, draw_axis};
use super::calendar::{self, MS_PER_DAY};
use super::dateformat;
use super::db::{Db, Task};
use super::paint::Place;
use super::ticks::{TickArg, TimeScale};
use crate::diagrams::label::{self, LabelText, Reader};
use crate::output::dom::{Dom, NodeId, num};
use crate::output::svg_text::TextLabel;
use crate::text::inline::{LabelFont, Lines};
use anyhow::Result;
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
    /// The `font-size` attribute (a string as given).
    pub(super) section_font_size: String,
    pub(super) number_section_styles: f64,
    pub(super) axis_format: Option<String>,
    pub(super) tick_interval: Option<String>,
    pub(super) top_axis: bool,
    pub(super) compact: bool,
    pub(super) weekday: String,
    pub(super) use_max_width: bool,
    pub(super) use_width: Option<f64>,
}

pub(super) fn conf(cfg: &Value) -> Conf {
    let gc = &cfg["gantt"];
    // A value of the wrong type or below `min` falls back to its default,
    // with a warning (Mermaid 13).
    let at_least = |k: &str, min: f64| {
        let path = format!("gantt.{k}");
        let v = crate::config::number_or_default(gc.get(k), &path);
        if v >= min {
            return v;
        }
        let default = crate::config::number_or_default(None, &path);
        below(&path, v, min, &num(default));
        default
    };
    let n = |k: &str| at_least(k, 0.0);
    let s = |k: &str| gc.get(k).and_then(Value::as_str).map(str::to_owned);
    let truthy = |k: &str| gc.get(k).is_some_and(crate::config::js::truthy);
    Conf {
        title_top_margin: n("titleTopMargin"),
        bar_height: n("barHeight"),
        bar_gap: n("barGap"),
        top_padding: n("topPadding"),
        right_padding: n("rightPadding"),
        left_padding: n("leftPadding"),
        grid_line_start_padding: n("gridLineStartPadding"),
        font_size: font_size(cfg, "fontSize"),
        section_font_size: match gc.get("sectionFontSize") {
            // Written as given where it is a size in px.
            Some(Value::String(s)) if s.strip_suffix("px").is_some_and(|n| n.parse().is_ok_and(|n: f64| n > 0.0)) => s.clone(),
            _ => num(font_size(cfg, "sectionFontSize")),
        },
        number_section_styles: at_least("numberSectionStyles", 1.0).floor(),
        axis_format: s("axisFormat"),
        tick_interval: s("tickInterval"),
        top_axis: truthy("topAxis"),
        compact: gc.get("displayMode").and_then(Value::as_str) == Some("compact"),
        weekday: s("weekday").unwrap_or_else(|| "sunday".into()),
        use_max_width: gc.get("useMaxWidth").is_none_or(crate::config::js::truthy),
        use_width: gc.get("useWidth").and_then(Value::as_f64).filter(|w| {
            if *w < 0.0 {
                below("gantt.useWidth", *w, 0.0, "the default width");
            }
            *w >= 0.0
        }),
    }
}

/// Warns that the setting `path` is `v`, below `min`.
fn below(path: &str, v: f64, min: f64, used: &str) {
    crate::engine::warn(
        crate::engine::WarningKind::OutOfRangeSetting,
        format!("`{path}` is {}, below {}; {used} is used", num(v), num(min)),
    );
}

/// `gantt.<key>`, a font size, in px: a number, or a CSS size (`14px`,
/// `1.5em`; relative units against the theme's font size) as Mermaid 13
/// reads it. Anything else, and 0 or less, is the default with a warning.
fn font_size(cfg: &Value, key: &str) -> f64 {
    let path = format!("gantt.{key}");
    let default = crate::config::number_or_default(None, &path);
    let value = match cfg["gantt"].get(key) {
        None | Some(Value::Null) => return default,
        Some(v) => v,
    };
    let base = || crate::config::js::parse_font_size(&cfg["themeVariables"]["fontSize"]).unwrap_or(16.0);
    let size = match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let s = s.trim();
            let unit_at = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
            let (number, unit) = s.split_at(unit_at);
            number.parse::<f64>().ok().and_then(|n| {
                Some(match unit.to_ascii_lowercase().as_str() {
                    "" | "px" => n,
                    "pt" => n * 4.0 / 3.0,
                    "em" => n * base(),
                    "%" => n / 100.0 * base(),
                    "rem" => n * 16.0,
                    _ => return None,
                })
            })
        }
        _ => None,
    };
    size.filter(|s| s.is_finite() && *s > 0.0).unwrap_or_else(|| {
        crate::engine::warn(
            crate::engine::WarningKind::InvalidSetting,
            format!("`{path}` is {value}, not a font size; {default} is used"),
        );
        default
    })
}

/// The chart's labels with markup, formulas or icons: the title, the
/// section titles and the task labels.
pub(super) struct Text<'a> {
    book: &'a crate::text::fonts::FontBook<'a>,
    family: &'a str,
    icons: &'a crate::engine::IconPacks,
    labels: Reader<'a>,
}

impl<'a> Text<'a> {
    pub(super) fn new(
        theme: &'a super::paint::Theme,
        cfg: &'a Value,
        fonts: &'a crate::fonts::RenderFonts,
        icons: &'a crate::engine::IconPacks,
    ) -> Result<Self> {
        Ok(Self {
            book: fonts.book()?,
            family: &theme.family,
            icons,
            labels: Reader::new(cfg, "gantt"),
        })
    }

    fn label(&self, text: &LabelText, size: f64) -> Result<Option<TextLabel>> {
        label::label(self.book, self.icons, LabelFont::new(self.family, size), text, Lines::default())
    }

    /// The title (`.titleText`: 18px).
    pub(super) fn title(&self, title: &LabelText) -> Result<Option<TextLabel>> {
        self.label(title, 18.0)
    }

    /// A task's label at `fontSize`.
    pub(super) fn task(&self, task: &LabelText, conf: &Conf) -> Result<Option<TextLabel>> {
        self.label(task, conf.font_size)
    }

    /// A section title: its lines 1em apart at `sectionFontSize`.
    pub(super) fn section(&self, category: &str, conf: &Conf) -> Result<Option<TextLabel>> {
        let size = crate::config::js::parse_font_size(&Value::String(conf.section_font_size.clone())).unwrap_or(conf.font_size);
        let how = Lines {
            height: Some(size),
            ..Lines::default()
        };
        self.labels.lines(self.book, self.icons, LabelFont::new(self.family, size), category, how)
    }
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
    /// The theme values of the stylesheet's rules.
    pub(super) theme: &'c super::paint::Theme,
}

/// A section style number as a class names it (`section{n}`): rules
/// exist for the whole numbers 0 to 3.
fn style_number(n: f64) -> Option<usize> {
    (n.fract() == 0.0 && (0.0..4.0).contains(&n)).then_some(n as usize)
}

/// A task's state as its classes name it.
fn state(t: &Task) -> super::paint::State {
    super::paint::State {
        active: t.active,
        done: t.done,
        crit: t.crit,
        milestone: t.milestone,
        vert: t.vert,
        clickable: t.classes.iter().any(|c| c == "clickable"),
    }
}

impl Chart<'_> {
    /// The element's `data-id`: the id it had, without the render id's
    /// prefix (Mermaid 13 writes no inner ids nothing refers to).
    fn data_id(&self, dom: &mut Dom, node: NodeId, id: &str) {
        let short = id.strip_prefix(self.id).and_then(|r| r.strip_prefix(['-', '_'])).unwrap_or(id);
        crate::output::paint::data_id(dom, node, short);
    }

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
            crate::engine::warn(
                crate::engine::WarningKind::IgnoredStatement,
                "the gantt chart spans six years or more: its excluded days are not drawn (they still move the task ends)",
            );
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
            let id = self
                .ids
                .borrow_mut()
                .derive(&format!("{}-exclude-{}", self.id, dateformat::format(*start, "YYYY-MM-DD")?));
            self.data_id(dom, r, &id);
            // The excluded days, clipped to the chart's range: Mermaid
            // starts a range at its first day's midnight, which can lie
            // before the first task (left of the chart, over the labels).
            let (r0, r1) = (scale.r0.min(scale.r1), scale.r0.max(scale.r1));
            let x0 = scale.scale(calendar::start_of_day(*start)).max(r0);
            let x1 = scale.scale(calendar::end_of_day(*end)).min(r1);
            dom.attr_num(r, "x", x0 + side_pad);
            dom.attr_num(r, "y", conf.grid_line_start_padding);
            dom.attr_num(r, "width", x1 - x0);
            dom.attr_num(r, "height", self.page_height - top_pad - conf.grid_line_start_padding);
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
            self.theme.exclude().write(dom, r, None);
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
            dom.attr(t, "fill", "#000");
            dom.attr(t, "stroke", "none");
            dom.attr(t, "font-size", "10");
            dom.attr(t, "dy", "1em");
            self.tick_text(dom, t);
        }
        self.grid(dom, bottom);
        if conf.top_axis || db.top_axis {
            let top = dom.append(self.svg, "g");
            dom.attr(top, "class", "grid");
            dom.attr(top, "transform", format!("translate({}, {})", num(side_pad), num(top_pad)));
            for t in draw_axis(dom, top, true, &self.scale, tick_size, &axis_format, &tick_arg, offset)? {
                dom.attr(t, "fill", "#000");
                dom.attr(t, "stroke", "none");
                dom.attr(t, "font-size", "10");
                self.tick_text(dom, t);
            }
            self.grid(dom, top);
        }
        Ok(())
    }

    /// An axis tick's text: `.grid .tick text` under its inline
    /// `text-anchor: middle`.
    fn tick_text(&self, dom: &mut Dom, t: NodeId) {
        self.theme
            .tick_text()
            .clone()
            .over(&crate::output::paint::Paint::inline(&[("text-anchor", "middle")]))
            .write(dom, t, None);
    }

    /// An axis group's ticks (`.grid .tick`) and domain path (`.grid path`).
    fn grid(&self, dom: &mut Dom, g: NodeId) {
        for c in dom.children(g).to_vec() {
            match dom.tag(c) {
                Some("g") => self.theme.tick().write(dom, c, None),
                Some("path") => self.theme.domain().write(dom, c, None),
                _ => {}
            }
        }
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
            dom.attr_num(r, "y", t.order * gap + top_pad - 2.0);
            dom.attr_num(r, "width", self.page_width - self.conf.right_padding / 2.0);
            dom.attr_num(r, "height", gap);
            let n = self.section_of(&t.section).unwrap_or(0.0);
            dom.attr(r, "class", format!("section section{}", num(n)));
            self.theme.section(style_number(n)).write(dom, r, None);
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
            self.data_id(dom, r, &self.task_ids[i].0);
            dom.attr(r, "rx", "3");
            dom.attr(r, "ry", "3");
            let x = if t.milestone {
                s + side_pad + 0.5 * (e - s) - 0.5 * bar
            } else {
                s + side_pad
            };
            dom.attr_num(r, "x", x);
            let y = if t.vert { conf.grid_line_start_padding } else { t.order * gap + top_pad };
            dom.attr_num(r, "y", y);
            let width = if t.milestone {
                bar
            } else if t.vert {
                0.08 * bar
            } else {
                render_end - s
            };
            dom.attr_num(r, "width", width);
            dom.attr_num(r, "height", if t.vert { vert_height } else { bar });
            dom.attr(
                r,
                "transform-origin",
                format!("{}px {}px", num(s + side_pad + 0.5 * (e - s)), num(t.order * gap + top_pad + 0.5 * bar)),
            );
            let sec = self.section_of(&t.section).unwrap_or(0.0);
            dom.attr(r, "class", format!("task{}{} {}", task_class(t), num(sec), t.classes.join(" ")));
            self.theme.task(state(t), style_number(sec)).write(dom, r, None);
        }
    }

    /// Moves the bar and the label of each linked task into one `<a>` after
    /// the others (Mermaid 13). A URL the link policy refuses leaves the task
    /// unlinked. `tasks_g` holds the bars of `order`, then its labels.
    pub(super) fn link_tasks(&self, dom: &mut Dom, tasks_g: NodeId, db: &Db, order: &[usize]) {
        let drawn = dom.children(tasks_g).to_vec();
        let (bars, labels) = drawn.split_at(order.len());
        for ((&i, &bar), &label) in order.iter().zip(bars).zip(labels) {
            let Some(href) = db.tasks[i].link.as_deref().and_then(crate::text::sanitize::checked_link) else {
                continue;
            };
            let a = dom.append(tasks_g, "a");
            dom.attr(a, "xlink:href", href);
            dom.adopt(a, bar);
            dom.adopt(a, label);
            if dom.unwrap_links(a) {
                crate::engine::warn(
                    crate::engine::WarningKind::UnsupportedMarkup,
                    "a link in the label of a linked task is drawn as its text: links do not nest",
                );
            }
        }
    }

    /// The task labels: measured before their classes apply (the root
    /// font); `rows` is the number of non-vertical tasks.
    pub(super) fn draw_task_labels(&self, dom: &mut Dom, tasks_g: NodeId, db: &Db, order: &[usize], rows: f64, inline: &Text) -> Result<()> {
        let conf = self.conf;
        let (gap, side_pad, top_pad) = (self.gap, conf.left_padding, conf.top_padding);
        let scale = &self.scale;
        let bar = conf.bar_height;
        let book = inline.book;
        let font = book.font_or_standard(inline.family, 400, false, conf.font_size)?;
        let measure = |text: &str| -> Result<f64> {
            let collapsed = crate::text::measure::svg_collapse(&[text.to_owned()])?;
            let line = collapsed.first().map(|(_, s)| s.as_str()).unwrap_or("");
            Ok(crate::text::measure::svg_line_edges(book, font, line, 0.0)?.map_or(0.0, |e| e.width))
        };
        for &i in order {
            let t = &db.tasks[i];
            // Mermaid 13 lays the label out with its inline boxes; its
            // width decides where it goes.
            let boxed = inline.task(&t.task, conf)?;
            let measure = |text: &str| -> Result<f64> {
                match &boxed {
                    Some(label) => Ok(label.width),
                    None => measure(text),
                }
            };
            let text = if boxed.is_some() {
                dom.append(tasks_g, "g")
            } else {
                let text = dom.append(tasks_g, "text");
                self.data_id(dom, text, &self.task_ids[i].1);
                dom.text(text, &t.task);
                dom.attr_num(text, "font-size", conf.font_size);
                text
            };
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
            let y = if t.vert {
                conf.grid_line_start_padding + rows * gap + 60.0
            } else {
                t.order * gap + conf.bar_height / 2.0 + (conf.font_size / 2.0 - 2.0) + top_pad
            };
            // The class: the end without `renderEndTime`, milestones unshifted.
            let text_width = if t.vert { measure(&t.task)? } else { text_width };
            let start_x = s;
            let end_x = if t.milestone { start_x + bar } else { e };
            let class_str = t.classes.join(" ");
            let sec_number = self.section_of(&t.section).unwrap_or(0.0);
            let sec = num(sec_number);
            let kind = text_kind(t, &sec);
            let (class, place) = if text_width > end_x - start_x {
                if end_x + text_width + 1.5 * conf.left_padding > self.page_width {
                    (format!("{class_str} taskTextOutsideLeft taskTextOutside{sec} {kind}"), Place::Left)
                } else {
                    (
                        format!("{class_str} taskTextOutsideRight taskTextOutside{sec} {kind} width-{}", num(text_width)),
                        Place::Right,
                    )
                }
            } else {
                (
                    format!("{class_str} taskText taskText{sec} {kind} width-{}", num(text_width)),
                    Place::Inside,
                )
            };
            let paint = self.theme.task_text(state(t), place, style_number(sec_number));
            match &boxed {
                Some(label) => {
                    use crate::text::inline::{Anchor, Placed, append};
                    // The anchor the class's `text-anchor` gives (vertical
                    // markers' labels: `taskText`, centred).
                    let anchor = if class.contains("taskTextOutsideLeft") {
                        Anchor::End
                    } else if class.contains("taskTextOutsideRight") {
                        Anchor::Start
                    } else {
                        Anchor::Middle
                    };
                    let at = Placed {
                        x,
                        y,
                        anchor,
                        text_class: &class,
                        ..Default::default()
                    };
                    let g = append(dom, text, label, &at)?;
                    self.data_id(dom, g, &self.task_ids[i].1);
                    crate::output::paint::inline_styles(dom, g, &|d, n| self.theme.label_rules(d, n, Some(&paint)));
                }
                None => {
                    dom.attr_num(text, "x", x);
                    dom.attr_num(text, "y", y);
                    dom.attr(text, "class", class);
                    paint.write(dom, text, None);
                }
            }
        }
        Ok(())
    }

    /// `vertLabels`: the section titles.
    pub(super) fn vert_labels(&self, dom: &mut Dom, heights: &[(String, f64)], inline: &Text) -> Result<()> {
        let conf = self.conf;
        let (gap, top_pad) = (self.gap, conf.top_padding);
        let labels = dom.append(self.svg, "g");
        let mut prev_gap = 0.0;
        for (i, (category, height)) in heights.iter().enumerate() {
            let number = self
                .categories
                .iter()
                .position(|c| c == category)
                .map(|n| js_rem(n as f64, conf.number_section_styles));
            let class = match number {
                Some(n) => format!("sectionTitle sectionTitle{}", num(n)),
                None => "sectionTitle".into(),
            };
            let paint = self.theme.section_title(number.and_then(style_number));
            let y = if i > 0 {
                prev_gap += heights[i - 1].1;
                height * gap / 2.0 + prev_gap * gap + top_pad
            } else {
                height * gap / 2.0 + top_pad
            };
            // A title with markup, formulas or icons is centred on its rows.
            if let Some(label) = inline.section(category, conf)? {
                use crate::text::inline::{Baseline, Placed, append};
                let at = Placed {
                    x: 10.0,
                    y,
                    baseline: Baseline::Middle,
                    text_class: &class,
                    ..Default::default()
                };
                let g = append(dom, labels, &label, &at)?;
                crate::output::paint::inline_styles(dom, g, &|d, n| self.theme.label_rules(d, n, Some(&paint)));
                continue;
            }
            let rows = crate::text::measure::split_line_breaks(category);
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
            dom.attr_num(text, "y", y);
            dom.attr(text, "font-size", &conf.section_font_size);
            dom.attr(text, "class", class);
            paint.write(dom, text, None);
        }
        Ok(())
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
        self.theme.today().write(dom, g, None);
        let line = dom.append(g, "line");
        let x = self.scale.scale(now) + conf.left_padding;
        dom.attr_num(line, "x1", x);
        dom.attr_num(line, "x2", x);
        dom.attr_num(line, "y1", conf.title_top_margin);
        dom.attr_num(line, "y2", self.page_height - conf.title_top_margin);
        dom.attr(line, "class", "today");
        if !db.today_marker.is_empty() {
            dom.attr(line, "style", db.today_marker.replace(',', ";"));
        }
        // `.today` under the marker's own declarations.
        crate::output::paint::inline_styles(dom, line, &|_, _| Some(self.theme.today().clone()));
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

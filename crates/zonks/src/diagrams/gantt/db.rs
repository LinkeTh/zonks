//! `ganttDb`: the tasks, their dates and the compact rows.
use super::calendar::{self, MS_PER_DAY};
use super::dateformat;
use anyhow::{Result, bail};
use serde_json::Value;
use std::collections::HashMap;
use zonks_num::string::trim as js_trim;

/// A bound on the days `excludes` checks one at a time over all tasks of a
/// chart in one compile pass (about 274 years), so huge task spans fail instead of looping for minutes.
const EXCLUDES_SPAN_LIMIT_DAYS: i64 = 100_000;

/// A task's `raw.startTime`.
#[derive(Clone, Debug)]
enum RawStart {
    PrevTaskEnd {
        id: Option<String>,
    },
    StartDate(String),
    /// More than three data fields: no start.
    Missing,
}

#[derive(Clone, Debug)]
pub(super) struct Task {
    pub(super) section: String,
    processed: bool,
    manual_end_time: bool,
    pub(super) render_end_time: Option<i64>,
    raw_start: RawStart,
    raw_end: Option<String>,
    pub(super) task: String,
    pub(super) classes: Vec<String>,
    pub(super) id: Option<String>,
    pub(super) active: bool,
    pub(super) done: bool,
    pub(super) crit: bool,
    pub(super) milestone: bool,
    pub(super) vert: bool,
    pub(super) order: f64,
    pub(super) start_time: Option<i64>,
    pub(super) end_time: Option<i64>,
}

/// `ganttDb` for one render.
#[derive(Debug)]
pub(crate) struct Db<'c> {
    config: &'c Value,
    now: i64,
    pub(super) date_format: String,
    pub(super) axis_format: String,
    pub(super) tick_interval: Option<String>,
    pub(super) today_marker: String,
    pub(super) includes: Vec<String>,
    pub(super) excludes: Vec<String>,
    /// Task days `excludes` has checked in this compile pass, against `EXCLUDES_SPAN_LIMIT_DAYS`.
    excludes_checked_days: i64,
    /// [`Self::is_invalid_date`] by date: the settings it reads are fixed
    /// once the source is parsed, and tasks overlapping a day ask again.
    invalid_dates: std::cell::RefCell<rustc_hash::FxHashMap<i64, bool>>,
    pub(super) sections: Vec<String>,
    pub(super) current_section: String,
    pub(super) inclusive_end_dates: bool,
    pub(super) weekday: String,
    pub(super) weekend: String,
    last_order: f64,
    pub(super) title: String,
    pub(super) acc_title: String,
    pub(super) acc_description: String,
    pub(super) tasks: Vec<Task>,
    task_cnt: usize,
    last_task_id: Option<String>,
    /// `taskDb`: task id -> position. Mermaid never clears it, so its
    /// entries outlive a render; here it belongs to one render.
    task_db: HashMap<String, usize>,
}

/// `^(after|until)\s+(?<ids>[\d\w- ]+)`: the ids.
fn dependency<'s>(keyword: &str, text: &'s str) -> Option<&'s str> {
    let rest = text.strip_prefix(keyword)?;
    let ws = rest.len() - rest.trim_start_matches(crate::parse::js_space).len();
    if ws == 0 {
        return None;
    }
    let rest = &rest[ws..];
    let n = rest
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b' '))
        .count();
    (n > 0).then(|| &rest[..n])
}

/// `parseDuration(str)`: `[value, unit]`, `None` when not a duration.
fn parse_duration(text: &str) -> Option<(f64, &str)> {
    let t = js_trim(text);
    let b = t.as_bytes();
    let mut i = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if i == 0 {
        return None;
    }
    if b.get(i) == Some(&b'.') {
        let f = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if f > 0 {
            i += 1 + f;
        }
    }
    let unit = &t[i..];
    if matches!(unit, "M" | "d" | "h" | "m" | "s" | "w" | "y" | "ms") {
        Some((t[..i].parse().ok()?, unit))
    } else {
        None
    }
}

impl<'c> Db<'c> {
    pub(super) fn new(config: &'c Value, now: i64) -> Self {
        Db {
            config,
            now,
            date_format: String::new(),
            axis_format: String::new(),
            tick_interval: None,
            today_marker: String::new(),
            includes: vec![],
            excludes: vec![],
            excludes_checked_days: 0,
            invalid_dates: Default::default(),
            sections: vec![],
            current_section: String::new(),
            inclusive_end_dates: false,
            weekday: "sunday".into(),
            weekend: "saturday".into(),
            last_order: 0.0,
            title: String::new(),
            acc_title: String::new(),
            acc_description: String::new(),
            tasks: vec![],
            task_cnt: 0,
            last_task_id: None,
            task_db: HashMap::new(),
        }
    }

    pub(super) fn sanitize(&self, t: &str) -> Result<String, String> {
        crate::text::sanitize::sanitize_text(t, self.config)
            .map(|t| crate::text::sanitize::text_value(&t))
            .map_err(String::from)
    }

    pub(super) fn set_title(&mut self, t: &str) -> Result<(), String> {
        self.title = self.sanitize(t)?;
        Ok(())
    }

    pub(super) fn set_acc_title(&mut self, t: &str) -> Result<(), String> {
        self.acc_title = self.sanitize(t)?.trim_start_matches(crate::parse::js_space).to_owned();
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, t: &str) -> Result<(), String> {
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

    /// `findTaskById(id)`: `rawTasks[taskDb[id]]`.
    pub(super) fn find(&self, id: Option<&str>) -> Option<usize> {
        self.task_db.get(id.unwrap_or("undefined")).copied()
    }

    /// Midnight of the clock's day.
    pub(super) fn today(&self) -> i64 {
        calendar::start_of_day(self.now)
    }

    pub(super) fn parse_strict(&self, text: &str, format: &str) -> Result<Option<i64>> {
        dateformat::parse_strict(text, format, self.now)
    }

    /// `parseData(prevTaskId, dataStr)` with `getTaskTags`.
    #[expect(clippy::type_complexity)]
    fn parse_data(&mut self, prev: Option<String>, data: &str) -> Result<([bool; 5], Option<String>, RawStart, Option<String>), String> {
        let ds = data.strip_prefix(':').unwrap_or(data);
        let mut fields: Vec<String> = ds.split(',').map(str::to_owned).collect();
        let mut tags = [false; 5];
        const TAGS: [&str; 5] = ["active", "done", "crit", "milestone", "vert"];
        let mut found = true;
        while found {
            found = false;
            for (i, t) in TAGS.iter().enumerate() {
                let Some(first) = fields.first() else {
                    return Err("Cannot read properties of undefined (reading 'match')".into());
                };
                if js_trim(first) == *t {
                    tags[i] = true;
                    fields.remove(0);
                    found = true;
                }
            }
        }
        let fields: Vec<String> = fields.iter().map(|f| js_trim(f).to_owned()).collect();
        let mut parse_id = |id: Option<&String>| match id {
            Some(id) => Some(id.clone()),
            None => {
                self.task_cnt += 1;
                Some(format!("task{}", self.task_cnt))
            }
        };
        Ok(match fields.len() {
            1 => (tags, parse_id(None), RawStart::PrevTaskEnd { id: prev }, Some(fields[0].clone())),
            2 => (tags, parse_id(None), RawStart::StartDate(fields[0].clone()), Some(fields[1].clone())),
            3 => (
                tags,
                parse_id(Some(&fields[0])),
                RawStart::StartDate(fields[1].clone()),
                Some(fields[2].clone()),
            ),
            _ => (tags, None, RawStart::Missing, None),
        })
    }

    /// `addTask(descr, data)`.
    pub(super) fn add_task(&mut self, descr: &str, data: &str) -> Result<(), String> {
        let (tags, id, raw_start, raw_end) = self.parse_data(self.last_task_id.clone(), data)?;
        let [active, done, crit, milestone, vert] = tags;
        let order = if vert {
            -1.0
        } else {
            let o = self.last_order;
            self.last_order += 1.0;
            o
        };
        self.tasks.push(Task {
            section: self.current_section.clone(),
            processed: false,
            manual_end_time: false,
            render_end_time: None,
            raw_start,
            raw_end,
            task: crate::text::sanitize::text_value(descr),
            classes: vec![],
            id: id.clone(),
            active,
            done,
            crit,
            milestone,
            vert,
            order,
            start_time: None,
            end_time: None,
        });
        self.last_task_id = id.clone();
        let key = id.unwrap_or_else(|| "undefined".into());
        // `taskDb.__proto__ = n` sets nothing.
        if key != "__proto__" {
            self.task_db.insert(key, self.tasks.len() - 1);
        }
        Ok(())
    }

    /// `setClass(ids, className)`.
    pub(super) fn set_class(&mut self, ids: &str, class: &str) {
        for id in ids.split(',') {
            if let Some(pos) = self.find(Some(id)) {
                self.tasks[pos].classes.push(class.to_owned());
            }
        }
    }

    /// `setClickEvent(ids, …)`: the callbacks only bind events.
    pub(super) fn set_click_event(&mut self, ids: &str) {
        self.set_class(ids, "clickable");
    }

    /// `setLink(ids, link)`: links only matter in the sandbox iframe.
    pub(super) fn set_link(&mut self, ids: &str) {
        self.set_class(ids, "clickable");
    }

    /// `getStartDate(prevTime, dateFormat, str)`; `None` is `undefined`.
    fn get_start_date(&self, text: &str) -> Result<Option<i64>> {
        let text = js_trim(text);
        let format = js_trim(&self.date_format);
        if matches!(format, "x" | "X") && !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
            // `new Date(Number(text))`: milliseconds for `X` too.
            let t = text.parse::<i64>().ok().filter(|&t| calendar::fields(t).is_ok());
            let Some(t) = t else {
                bail!("the gantt date {text} is outside the supported calendar range");
            };
            return Ok(Some(t));
        }
        if let Some(ids) = dependency("after", text) {
            let mut latest: Option<usize> = None;
            for id in ids.split(' ').filter(|i| !i.is_empty()) {
                let Some(pos) = self.find(Some(id)) else {
                    continue;
                };
                let later = match latest {
                    None => true,
                    Some(l) => gt(self.tasks[pos].end_time, self.tasks[l].end_time),
                };
                if later {
                    latest = Some(pos);
                }
            }
            return Ok(match latest {
                Some(l) => self.tasks[l].end_time,
                None => Some(self.today()),
            });
        }
        if let Some(t) = self.parse_strict(text, format)? {
            return Ok(Some(t));
        }
        // Mermaid's `new Date(text)`: the format's fields without the
        // strict check, else an ISO date, else V8's legacy forms.
        if let Some(t) = dateformat::parse_lenient(text, format, self.now)? {
            return Ok(Some(t));
        }
        match calendar::parse_iso(text).or_else(|| calendar::parse_legacy(text)) {
            Some(t) => Ok(Some(t)),
            None => bail!("Invalid date:{text}"),
        }
    }

    /// `getEndDate(prevTime, dateFormat, str, inclusive)`.
    fn get_end_date(&self, prev: i64, text: &str) -> Result<Option<i64>> {
        let text = js_trim(text);
        if let Some(ids) = dependency("until", text) {
            let mut earliest: Option<usize> = None;
            for id in ids.split(' ').filter(|i| !i.is_empty()) {
                let Some(pos) = self.find(Some(id)) else {
                    continue;
                };
                let earlier = match earliest {
                    None => true,
                    Some(e) => lt(self.tasks[pos].start_time, self.tasks[e].start_time),
                };
                if earlier {
                    earliest = Some(pos);
                }
            }
            return Ok(match earliest {
                Some(e) => self.tasks[e].start_time,
                None => Some(self.today()),
            });
        }
        if let Some(t) = self.parse_strict(text, js_trim(&self.date_format))? {
            return Ok(Some(if self.inclusive_end_dates { calendar::add(t, 1.0, "d")? } else { t }));
        }
        // A duration after the start; anything else ends at the start.
        Ok(Some(match parse_duration(text) {
            Some((value, unit)) => calendar::add(prev, value, unit)?,
            None => prev,
        }))
    }

    /// `isInvalidDate(date, dateFormat, excludes, includes)`.
    pub(super) fn is_invalid_date(&self, date: i64) -> Result<bool> {
        if let Some(&invalid) = self.invalid_dates.borrow().get(&date) {
            return Ok(invalid);
        }
        let invalid = self.check_invalid_date(date)?;
        self.invalid_dates.borrow_mut().insert(date, invalid);
        Ok(invalid)
    }

    /// [`Self::is_invalid_date`] computed.
    fn check_invalid_date(&self, date: i64) -> Result<bool> {
        let formatted = dateformat::format(date, js_trim(&self.date_format))?;
        let date_only = dateformat::format(date, "YYYY-MM-DD")?;
        let has = |list: &[String], s: &str| list.iter().any(|x| x == s);
        if has(&self.includes, &formatted) || has(&self.includes, &date_only) {
            return Ok(false);
        }
        // ISO weekdays: Monday 1 to Sunday 7.
        let start = match self.weekend.as_str() {
            "friday" => 5,
            _ => 6,
        };
        let w = match calendar::weekday(date) {
            0 => 7,
            w => w,
        };
        if has(&self.excludes, "weekends") && (w == start || w == start + 1) {
            return Ok(true);
        }
        if has(&self.excludes, &dateformat::format(date, "dddd")?.to_lowercase()) {
            return Ok(true);
        }
        Ok(has(&self.excludes, &formatted) || has(&self.excludes, &date_only))
    }

    /// `checkTaskDates(task, …)` with `fixTaskDates`.
    fn check_task_dates(&mut self, pos: usize) -> Result<()> {
        let task = &self.tasks[pos];
        if self.excludes.is_empty() || task.manual_end_time {
            return Ok(());
        }
        let (Some(start), Some(end)) = (task.start_time, task.end_time) else {
            bail!("gantt tasks without dates in checkTaskDates are not implemented");
        };
        self.excludes_checked_days = self.excludes_checked_days.saturating_add(((end - start) / MS_PER_DAY).max(0));
        if self.excludes_checked_days > EXCLUDES_SPAN_LIMIT_DAYS {
            return Err(crate::diagnostics::input_limit(
                "gantt excludes",
                format!("gantt tasks spanning more than {EXCLUDES_SPAN_LIMIT_DAYS} days in total with `excludes` are not implemented"),
            ));
        }
        let mut start = start + MS_PER_DAY;
        let mut end = end;
        let mut invalid = false;
        let mut render_end = None;
        let max_end = end + 10_000 * MS_PER_DAY;
        while start <= end {
            if !invalid {
                render_end = Some(end);
            }
            invalid = self.is_invalid_date(start)?;
            if invalid {
                end = calendar::add(end, 1.0, "d")?;
                if end > max_end {
                    bail!("Failed to find a valid date that was not excluded by `excludes` after 10,000 iterations.");
                }
            }
            start = calendar::add(start, 1.0, "d")?;
        }
        let task = &mut self.tasks[pos];
        task.end_time = Some(end);
        task.render_end_time = render_end;
        Ok(())
    }

    /// One `compileTask(pos)`.
    fn compile_task(&mut self, pos: usize) -> Result<bool> {
        match self.tasks[pos].raw_start.clone() {
            RawStart::PrevTaskEnd { id } => {
                let Some(prev) = self.find(id.as_deref()) else {
                    bail!("Cannot read properties of undefined (reading 'endTime')");
                };
                self.tasks[pos].start_time = self.tasks[prev].end_time;
            }
            RawStart::StartDate(data) => {
                if let Some(start) = self.get_start_date(&data)? {
                    self.tasks[pos].start_time = Some(start);
                }
            }
            RawStart::Missing => bail!("Cannot read properties of undefined (reading 'type')"),
        }
        if let Some(start) = self.tasks[pos].start_time {
            let data = self.tasks[pos].raw_end.clone().unwrap_or_default();
            let end = self.get_end_date(start, &data)?;
            self.tasks[pos].end_time = end;
            if end.is_some() {
                self.tasks[pos].processed = true;
                self.tasks[pos].manual_end_time = self.parse_strict(&data, "YYYY-MM-DD")?.is_some();
                self.check_task_dates(pos)?;
            }
        }
        Ok(self.tasks[pos].processed)
    }

    /// `getTasks()`: `compileTasks` until every task is processed (ten
    /// retries at most).
    pub(super) fn compile(&mut self) -> Result<()> {
        let mut all = self.compile_all()?;
        let mut iterations = 0;
        while !all && iterations < 10 {
            all = self.compile_all()?;
            iterations += 1;
        }
        Ok(())
    }

    fn compile_all(&mut self) -> Result<bool> {
        let mut all = true;
        // Each pass checks every task again, so the day bound holds per pass.
        self.excludes_checked_days = 0;
        for i in 0..self.tasks.len() {
            self.compile_task(i)?;
            all = all && self.tasks[i].processed;
        }
        Ok(all)
    }
}

/// Date `>` with `undefined` (always false).
pub(super) fn gt(a: Option<i64>, b: Option<i64>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a > b)
}

pub(super) fn lt(a: Option<i64>, b: Option<i64>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a < b)
}

/// `getMaxIntersections(tasks, orderOffset)`: assigns compact rows.
pub(super) fn max_intersections(tasks: &mut [Task], members: &[usize], offset: f64) -> f64 {
    // Each row's end (NaN after a task without an end: the row stays taken).
    let mut timeline = vec![f64::NEG_INFINITY; members.len()];
    let mut sorted = members.to_vec();
    sorted.sort_by(|&a, &b| {
        let (x, y) = (&tasks[a], &tasks[b]);
        // Tasks without a start sort last.
        let start = |t: &Task| t.start_time.map_or(f64::NAN, |s| s as f64);
        zonks_num::order::num(start(x), start(y)).then(zonks_num::order::num(x.order, y.order))
    });
    let mut max = 0.0;
    for &e in &sorted {
        for (j, slot) in timeline.iter_mut().enumerate() {
            if tasks[e].start_time.is_some_and(|s| s as f64 >= *slot) {
                *slot = tasks[e].end_time.map_or(f64::NAN, |t| t as f64);
                tasks[e].order = j as f64 + offset;
                if j as f64 > max {
                    max = j as f64;
                }
                break;
            }
        }
    }
    max
}

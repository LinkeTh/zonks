//! `ganttDb`: the tasks, their dates and the compact rows.
use super::calendar::{self, MS_PER_DAY};
use super::dateformat;
use crate::diagrams::label::{LabelText, Reader};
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
    pub(super) task: LabelText,
    pub(super) classes: Vec<String>,
    /// The last `click … href` URL, as written (unchecked).
    pub(super) link: Option<String>,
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
    /// Task days `excludes` has checked in this compile, against `EXCLUDES_SPAN_LIMIT_DAYS`.
    excludes_checked_days: i64,
    /// [`Self::is_invalid_date`] by date: the settings it reads are fixed
    /// once the source is parsed, and tasks overlapping a day ask again.
    invalid_dates: std::cell::RefCell<rustc_hash::FxHashMap<i64, bool>>,
    pub(super) sections: Vec<String>,
    pub(super) current_section: String,
    pub(super) inclusive_end_dates: bool,
    /// The `topAxis` statement (Mermaid 13, D273): draws the top axis as
    /// `gantt.topAxis` does.
    pub(super) top_axis: bool,
    /// The `weekday` statement's day; empty without one (`gantt.weekday`
    /// applies then, Mermaid 13, D279).
    pub(super) weekday: String,
    pub(super) weekend: String,
    last_order: f64,
    pub(super) title: LabelText,
    pub(super) acc_title: String,
    pub(super) acc_description: String,
    pub(super) tasks: Vec<Task>,
    task_cnt: usize,
    last_task_id: Option<String>,
    /// `taskDb`: task id -> position. Mermaid never clears it, so its
    /// entries outlive a render; here it belongs to one render.
    task_db: HashMap<String, usize>,
    /// What the statements name or write that no task or date gives.
    unmet: Unmet,
}

/// The ids and end fields that resolved to a fallback, in the order found
/// ([`Db::warn_unmet`]).
#[derive(Debug, Default)]
struct Unmet {
    /// Ids no task has, named by `after`, `until` and (no task written
    /// before it) `click`.
    after: Vec<String>,
    until: Vec<String>,
    click: Vec<String>,
    /// End fields that are neither a date nor a duration.
    ends: Vec<String>,
}

/// Appends `text` unless `list` holds it.
fn note(list: &mut Vec<String>, text: &str) {
    if !list.iter().any(|t| t == text) {
        list.push(text.to_owned());
    }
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
            top_axis: false,
            weekday: String::new(),
            weekend: "saturday".into(),
            last_order: 0.0,
            title: LabelText::default(),
            acc_title: String::new(),
            acc_description: String::new(),
            tasks: vec![],
            task_cnt: 0,
            last_task_id: None,
            task_db: HashMap::new(),
            unmet: Unmet::default(),
        }
    }

    /// The label `source` as written.
    fn label(&self, source: &str) -> Result<LabelText, String> {
        Reader::new(self.config, "gantt").label(source).map_err(|e| format!("{e:#}"))
    }

    pub(super) fn set_title(&mut self, t: &str) -> Result<(), String> {
        self.title = self.label(t)?;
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
            task: self.label(descr)?,
            classes: vec![],
            link: None,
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
            } else {
                note(&mut self.unmet.click, id);
            }
        }
    }

    /// `setClickEvent(ids, …)`: the callbacks only bind events.
    pub(super) fn set_click_event(&mut self, ids: &str) {
        self.set_class(ids, "clickable");
    }

    /// `setLink(ids, link)`: a link of the tasks written before it.
    pub(super) fn set_link(&mut self, ids: &str, url: &str) {
        self.set_class(ids, "clickable");
        for id in ids.split(',') {
            if let Some(pos) = self.find(Some(id)) {
                self.tasks[pos].link = Some(url.to_owned());
            }
        }
    }

    /// `getStartDate(prevTime, dateFormat, str)` as Mermaid 13 resolves it:
    /// an `after` list waits for the end of every task it names.
    fn get_start_date(&mut self, text: &str) -> Result<Resolved> {
        let text = js_trim(text);
        let format = js_trim(&self.date_format);
        if matches!(format, "x" | "X") && !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
            // `new Date(Number(text))`: milliseconds for `X` too.
            let t = text.parse::<i64>().ok().filter(|&t| calendar::fields(t).is_ok());
            let Some(t) = t else {
                bail!("the gantt date {text} is outside the supported calendar range");
            };
            return Ok(Resolved::At(t));
        }
        if let Some(ids) = dependency("after", text) {
            return Ok(self.referenced(ids, Field::End));
        }
        if let Some(t) = self.parse_strict(text, format)? {
            return Ok(Resolved::At(t));
        }
        // Mermaid's `new Date(text)`: the format's fields without the
        // strict check, else an ISO date, else V8's legacy forms.
        if let Some(t) = dateformat::parse_lenient(text, format, self.now)? {
            return Ok(Resolved::At(t));
        }
        match calendar::parse_iso(text).or_else(|| calendar::parse_legacy(text)) {
            Some(t) => Ok(Resolved::At(t)),
            None => bail!("Invalid date:{text}"),
        }
    }

    /// `getEndDate(prevTime, dateFormat, str, inclusive)` as Mermaid 13
    /// resolves it: an `until` list waits for the start of every task it
    /// names.
    fn get_end_date(&mut self, prev: i64, text: &str) -> Result<Resolved> {
        let text = js_trim(text);
        if let Some(ids) = dependency("until", text) {
            return Ok(self.referenced(ids, Field::Start));
        }
        if let Some(t) = self.parse_strict(text, js_trim(&self.date_format))? {
            return Ok(Resolved::At(if self.inclusive_end_dates { calendar::add(t, 1.0, "d")? } else { t }));
        }
        // A duration after the start; anything else ends at the start.
        Ok(Resolved::At(match parse_duration(text) {
            Some((value, unit)) => calendar::add(prev, value, unit)?,
            None => {
                note(&mut self.unmet.ends, text);
                prev
            }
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

    /// The tasks an `after` (`Field::End`) or `until` (`Field::Start`) list
    /// names (blank-separated; unknown ids are noted and skipped, none
    /// known is today's midnight): the latest end or earliest start, or the
    /// tasks still without one.
    fn referenced(&mut self, ids: &str, which: Field) -> Resolved {
        let mut refs: Vec<usize> = vec![];
        for id in ids.split(' ').filter(|i| !i.is_empty()) {
            match (self.find(Some(id)), which) {
                (Some(at), _) => refs.push(at),
                (None, Field::End) => note(&mut self.unmet.after, id),
                (None, Field::Start) => note(&mut self.unmet.until, id),
            }
        }
        let field = |t: &Task| match which {
            Field::Start => t.start_time,
            Field::End => t.end_time,
        };
        if refs.is_empty() {
            return Resolved::At(self.today());
        }
        let pending: Vec<usize> = refs.iter().copied().filter(|&at| field(&self.tasks[at]).is_none()).collect();
        if !pending.is_empty() {
            return Resolved::Wait(pending);
        }
        let dates = refs.iter().filter_map(|&at| field(&self.tasks[at]));
        let best = match which {
            Field::Start => dates.min(),
            Field::End => dates.max(),
        };
        Resolved::At(best.expect("every referenced task has the field"))
    }

    /// Warns for the ids and end fields that fell back ([`Unmet`]), as
    /// Mermaid 13 does (D276, D727).
    fn warn_unmet(&self) {
        use crate::engine::{WarningKind, warn};
        let quoted = |list: &[String]| list.iter().map(|t| format!("{t:?}")).collect::<Vec<_>>().join(", ");
        let Unmet { after, until, click, ends } = &self.unmet;
        for (list, by, effect) in [
            (after, "`after`", "with no other task named, the task starts at midnight today"),
            (until, "`until`", "with no other task named, the task ends at midnight today"),
        ] {
            if !list.is_empty() {
                warn(
                    WarningKind::UnknownTarget,
                    format!("no gantt task has the id {} named by {by}; {effect}", quoted(list)),
                );
            }
        }
        if !click.is_empty() {
            warn(
                WarningKind::UnknownTarget,
                format!("no gantt task before the `click` has the id {}; the click has no effect", quoted(click)),
            );
        }
        if !ends.is_empty() {
            warn(
                WarningKind::InvalidValue,
                format!(
                    "gantt task end {}: neither a date in the `dateFormat` nor a duration such as `3d`; the task has no duration",
                    quoted(ends)
                ),
            );
        }
    }

    /// `compileTask(pos)` as Mermaid 13 runs it: a start or end that waits
    /// for other tasks registers the task with them and returns.
    fn compile_task(&mut self, pos: usize, waits: &mut Waits) -> Result<()> {
        if self.tasks[pos].processed {
            return Ok(());
        }
        if self.tasks[pos].start_time.is_none() {
            let start = match self.tasks[pos].raw_start.clone() {
                RawStart::PrevTaskEnd { id } => {
                    let Some(prev) = self.find(id.as_deref()) else {
                        bail!("Cannot read properties of undefined (reading 'endTime')");
                    };
                    match self.tasks[prev].end_time {
                        Some(end) => end,
                        None => {
                            waits.defer(pos, &[prev], Field::End);
                            return Ok(());
                        }
                    }
                }
                RawStart::StartDate(data) => match self.get_start_date(&data)? {
                    Resolved::At(start) => start,
                    Resolved::Wait(deps) => {
                        waits.defer(pos, &deps, Field::End);
                        return Ok(());
                    }
                },
                RawStart::Missing => bail!("Cannot read properties of undefined (reading 'type')"),
            };
            self.tasks[pos].start_time = Some(start);
            waits.wake(pos, Field::Start);
        }
        let start = self.tasks[pos].start_time.expect("the start was just resolved");
        let data = self.tasks[pos].raw_end.clone().unwrap_or_default();
        let end = match self.get_end_date(start, &data)? {
            Resolved::At(end) => end,
            Resolved::Wait(deps) => {
                waits.defer(pos, &deps, Field::Start);
                return Ok(());
            }
        };
        let manual = self.parse_strict(&data, "YYYY-MM-DD")?.is_some();
        let task = &mut self.tasks[pos];
        task.end_time = Some(end);
        task.processed = true;
        task.manual_end_time = manual;
        self.check_task_dates(pos)?;
        waits.wake(pos, Field::End);
        Ok(())
    }

    /// `getTasks()` as Mermaid 13 schedules (#4424): one pass in source
    /// order, then the tasks that waited, in waves, until nothing is left
    /// to wake (Mermaid 12.4.1 stopped after ten passes and took the
    /// latest end of the referenced tasks found so far). A task in a cycle
    /// keeps no start or no end.
    pub(super) fn compile(&mut self) -> Result<()> {
        self.excludes_checked_days = 0;
        let mut waits = Waits::default();
        for i in 0..self.tasks.len() {
            self.compile_task(i, &mut waits)?;
        }
        while !waits.next.is_empty() {
            let mut wave = std::mem::take(&mut waits.next);
            wave.sort_unstable();
            for i in wave {
                self.compile_task(i, &mut waits)?;
            }
        }
        self.warn_unmet();
        Ok(())
    }
}

/// A start or end date, or the tasks it waits for.
#[derive(Debug)]
enum Resolved {
    At(i64),
    Wait(Vec<usize>),
}

#[derive(Clone, Copy)]
enum Field {
    Start,
    End,
}

/// The scheduler's queues: the tasks waiting for a task's start or end,
/// how many dependencies each still waits for, and the next wave.
#[derive(Default)]
struct Waits {
    start: HashMap<usize, Vec<usize>>,
    end: HashMap<usize, Vec<usize>>,
    remaining: HashMap<usize, usize>,
    next: Vec<usize>,
}

impl Waits {
    fn table(&mut self, field: Field) -> &mut HashMap<usize, Vec<usize>> {
        match field {
            Field::Start => &mut self.start,
            Field::End => &mut self.end,
        }
    }

    fn defer(&mut self, waiter: usize, deps: &[usize], field: Field) {
        let mut unique = deps.to_vec();
        unique.sort_unstable();
        unique.dedup();
        for &dep in &unique {
            self.table(field).entry(dep).or_default().push(waiter);
        }
        self.remaining.insert(waiter, unique.len());
    }

    fn wake(&mut self, target: usize, field: Field) {
        let Some(waiters) = self.table(field).remove(&target) else {
            return;
        };
        for w in waiters {
            let left = self.remaining.get(&w).map_or(0, |n| n.saturating_sub(1));
            if left == 0 {
                self.remaining.remove(&w);
                self.next.push(w);
            } else {
                self.remaining.insert(w, left);
            }
        }
    }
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

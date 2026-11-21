//! The Gantt grammar (`gantt.jison`): its lexer rules in order with the
//! lexer states (accessibility values, `click`, `href`, `call`), and its
//! statements. Most statements are single tokens (a keyword and the rest
//! of its line); a task is a `taskTxt` (`[^:\n]+`) and its `taskData`.
//!
//! ```text
//! start: "gantt" (statement | NL | EOF)* EOF
//! statement: dateFormat | inclusiveEndDates | topAxis | axisFormat | tickInterval
//!          | excludes | includes | todayMarker | weekday | weekend | title
//!          | accTitle | accDescr | section | click | taskTxt taskData
//! click: "click" ID (callbackname callbackargs? href? | href (callbackname callbackargs?)?)
//! ```
use super::Db;
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Tokens, line_len, run, spaces_len, word};
use crate::parse::lines::keyword;
use crate::parse::{failure_at, js_space};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    /// `%%{`: its state has no rules (Mermaid fails on the next token).
    OpenDirective,
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultiline,
    Nl,
    Href,
    CallbackName,
    CallbackArgs,
    Click,
    Gantt,
    /// A keyword statement: its kind and the UTF-16 length of the prefix
    /// `substr` drops.
    Setting(Setting, usize),
    Weekday(&'static str),
    Weekend(&'static str),
    /// Tokens the grammar has no rule for (`date`, `accDescription`, `:`,
    /// `INVALID`).
    Unused,
    TaskTxt,
    TaskData,
    /// The `<<EOF>>` rule's token.
    Eof,
    /// `$end`.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setting {
    DateFormat,
    InclusiveEndDates,
    TopAxis,
    AxisFormat,
    TickInterval,
    Includes,
    Excludes,
    TodayMarker,
    Title,
    Section,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    OpenDirective,
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    Href,
    CallbackName,
    CallbackArgs,
    Click,
}

/// `kw\s+`: the length.
fn spaced_keyword(rest: &str, kw: &str) -> Option<usize> {
    if !keyword(rest, kw) {
        return None;
    }
    let gap = spaces_len(&rest[kw.len()..]);
    (gap > 0).then_some(kw.len() + gap)
}

/// `kw\s[^…]+` with the stop characters `stop`: the length.
fn line_keyword(rest: &str, kw: &str, stop: &[char]) -> Option<usize> {
    if !keyword(rest, kw) {
        return None;
    }
    let space = rest[kw.len()..].chars().next().filter(|&c| js_space(c))?;
    let start = kw.len() + space.len_utf8();
    let len = run(&rest[start..], |c| !stop.contains(&c));
    (len > 0).then_some(start + len)
}

/// `kw\s*` followed by `sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    if !keyword(rest, kw) {
        return None;
    }
    let at = kw.len() + spaces_len(&rest[kw.len()..]);
    rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
}

/// `\d\d\d\d-\d\d-\d\d\b`.
fn date(rest: &str) -> bool {
    let b = rest.as_bytes();
    b.len() >= 10
        && [0, 1, 2, 3, 5, 6, 8, 9].iter().all(|&i| b[i].is_ascii_digit())
        && b[4] == b'-'
        && b[7] == b'-'
        && !b.get(10).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

fn rules<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    if let Some(state) = lx.state() {
        return state_rules(lx, state, rest);
    }
    let Some(first) = rest.chars().next() else {
        return Some((0, Some(K::Eof)));
    };
    if rest.starts_with("%%{") {
        lx.begin(S::OpenDirective);
        return Some((3, Some(K::OpenDirective)));
    }
    if let Some(len) = spaced(rest, "accTitle", ':') {
        lx.begin(S::AccTitle);
        return Some((len, Some(K::AccTitle)));
    }
    if let Some(len) = spaced(rest, "accDescr", ':') {
        lx.begin(S::AccDescr);
        return Some((len, Some(K::AccDescr)));
    }
    if let Some(len) = spaced(rest, "accDescr", '{') {
        lx.begin(S::AccDescrMultiline);
        return Some((len, None));
    }
    if rest.starts_with("%%") {
        return Some((line_len(rest), None));
    }
    // `[^\}]%%*[^\n]*`: one UTF-16 unit, then a `%`.
    let after = &rest[first.len_utf8()..];
    if first != '}' && first.len_utf16() == 1 && after.starts_with('%') {
        return Some((first.len_utf8() + line_len(after), None));
    }
    // `%%*[^\n]*[\n]*`.
    if first == '%' {
        let line = line_len(rest);
        return Some((line + run(&rest[line..], |c| c == '\n'), None));
    }
    if first == '\n' {
        return Some((run(rest, |c| c == '\n'), Some(K::Nl)));
    }
    if js_space(first) {
        return Some((spaces_len(rest), None));
    }
    if let Some(len) = spaced_keyword(rest, "href")
        && rest[len..].starts_with('"')
    {
        lx.begin(S::Href);
        return Some((len + 1, None));
    }
    if let Some(len) = spaced_keyword(rest, "call") {
        lx.begin(S::CallbackName);
        return Some((len, None));
    }
    if let Some(len) = spaced_keyword(rest, "click") {
        lx.begin(S::Click);
        return Some((len, None));
    }
    if word(rest, "gantt") {
        return Some((5, Some(K::Gantt)));
    }
    const NO_HASH: &[char] = &['#', '\n', ';'];
    const LINE: &[char] = &['\n'];
    let setting = |kw: &str, stop: &[char], s: Setting| line_keyword(rest, kw, stop).map(|len| (len, Some(K::Setting(s, kw.len() + 1))));
    if let Some(r) = setting("dateFormat", NO_HASH, Setting::DateFormat) {
        return Some(r);
    }
    for (kw, s) in [("inclusiveEndDates", Setting::InclusiveEndDates), ("topAxis", Setting::TopAxis)] {
        if word(rest, kw) {
            return Some((kw.len(), Some(K::Setting(s, kw.len() + 1))));
        }
    }
    for (kw, s) in [
        ("axisFormat", Setting::AxisFormat),
        ("tickInterval", Setting::TickInterval),
        ("includes", Setting::Includes),
        ("excludes", Setting::Excludes),
    ] {
        if let Some(r) = setting(kw, NO_HASH, s) {
            return Some(r);
        }
    }
    if let Some(r) = setting("todayMarker", &['\n', ';'], Setting::TodayMarker) {
        return Some(r);
    }
    for (kw, days) in [
        (
            "weekday",
            &["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"][..],
        ),
        ("weekend", &["friday", "saturday"][..]),
    ] {
        let Some(len) = spaced_keyword(rest, kw) else {
            continue;
        };
        for &day in days {
            if word(&rest[len..], day) {
                let kind = if kw == "weekday" { K::Weekday(day) } else { K::Weekend(day) };
                return Some((len + day.len(), Some(kind)));
            }
        }
    }
    if date(rest) {
        return Some((10, Some(K::Unused)));
    }
    if let Some(r) = setting("title", LINE, Setting::Title) {
        return Some(r);
    }
    if let Some(len) = line_keyword(rest, "accDescription", NO_HASH) {
        return Some((len, Some(K::Unused)));
    }
    if let Some(r) = setting("section", LINE, Setting::Section) {
        return Some(r);
    }
    let len = run(rest, |c| c != ':' && c != '\n');
    if len > 0 {
        return Some((len, Some(K::TaskTxt)));
    }
    let data = run(after, |c| !NO_HASH.contains(&c));
    if data > 0 {
        return Some((1 + data, Some(K::TaskData)));
    }
    Some((1, Some(K::Unused)))
}

fn state_rules<'a>(lx: &mut Lexer<'a, S>, state: S, rest: &'a str) -> Rule<K> {
    match state {
        S::OpenDirective => None,
        S::AccTitle | S::AccDescr => {
            lx.pop();
            let kind = if state == S::AccTitle { K::AccTitleValue } else { K::AccDescrValue };
            Some((line_len(rest), Some(kind)))
        }
        S::AccDescrMultiline => {
            if rest.starts_with('}') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('}').unwrap_or(rest.len()), Some(K::AccDescrMultiline)))
        }
        S::Href => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('"').unwrap_or(rest.len()), Some(K::Href)))
        }
        S::CallbackName => {
            if let Some(after) = rest.strip_prefix('(') {
                let gap = spaces_len(after);
                lx.pop();
                if after[gap..].starts_with(')') {
                    return Some((gap + 2, None));
                }
                lx.begin(S::CallbackArgs);
                return Some((1, None));
            }
            Some((rest.find('(').unwrap_or(rest.len()), Some(K::CallbackName)))
        }
        S::CallbackArgs => {
            if rest.starts_with(')') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find(')').unwrap_or(rest.len()), Some(K::CallbackArgs)))
        }
        S::Click => {
            if rest.chars().next().is_some_and(js_space) {
                lx.pop();
                return Some((rest.chars().next().map_or(0, char::len_utf8), None));
            }
            Some((run(rest, |c| !js_space(c)), Some(K::Click)))
        }
    }
}

type P<'a> = Tokens<'a, S, K>;

fn trim(s: &str) -> String {
    s.trim_matches(js_space).to_owned()
}

/// `text.substr(n)` in UTF-16 units.
fn substr(text: &str, n: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16_lossy(&units[n.min(units.len())..])
}

/// `mergeTokens(existing, txt)`: lower-cased tokens split on white space
/// and commas, without duplicates, in first-seen order.
fn merge_tokens(existing: &[String], text: &str) -> Vec<String> {
    let mut out: Vec<String> = existing.to_vec();
    let lower = text.to_lowercase();
    for token in lower.split(|c: char| c == ',' || js_space(c)) {
        if !token.is_empty() && !out.iter().any(|t| t == token) {
            out.push(token.to_owned());
        }
    }
    out
}

fn setting(db: &mut Db, s: Setting, text: &str) -> Result<(), String> {
    match s {
        Setting::DateFormat => db.date_format = text.to_owned(),
        Setting::InclusiveEndDates => db.inclusive_end_dates = true,
        // `yy.TopAxis()`: ganttDb has no such function.
        Setting::TopAxis => return Err("yy.TopAxis is not a function".into()),
        Setting::AxisFormat => db.axis_format = text.to_owned(),
        Setting::TickInterval => db.tick_interval = Some(text.to_owned()),
        Setting::Includes => db.includes = merge_tokens(&db.includes, text),
        Setting::Excludes => db.excludes = merge_tokens(&db.excludes, text),
        Setting::TodayMarker => db.today_marker = text.to_owned(),
        Setting::Title => db.set_title(text)?,
        Setting::Section => {
            db.current_section = text.to_owned();
            db.sections.push(text.to_owned());
        }
    }
    Ok(())
}

/// `clickStatement` after `click ID`.
fn click(p: &mut P<'_>, db: &mut Db, id: &str) -> Result<(), ParseFailure> {
    let t = p.bump()?;
    match t.kind {
        K::CallbackName => {
            if p.peek()?.kind == K::CallbackArgs {
                p.bump()?;
            }
            let href = p.peek()?.kind == K::Href;
            if href {
                p.bump()?;
            }
            db.set_click_event(id);
            if href {
                db.set_link(id);
            }
        }
        K::Href => {
            let callback = p.peek()?.kind == K::CallbackName;
            if callback {
                p.bump()?;
                if p.peek()?.kind == K::CallbackArgs {
                    p.bump()?;
                }
                db.set_click_event(id);
            }
            db.set_link(id);
        }
        _ => return Err(p.expected(&t, "`href` or `call`")),
    }
    Ok(())
}

fn statement(p: &mut P<'_>, db: &mut Db) -> Result<(), ParseFailure> {
    let t = p.bump()?;
    let db_error = |m: String| failure_at(t.at, m);
    match t.kind {
        K::Setting(s, prefix) => setting(db, s, &substr(t.text, prefix)).map_err(db_error)?,
        K::Weekday(day) => db.weekday = day.into(),
        K::Weekend(day) => db.weekend = day.into(),
        K::AccTitle => {
            let v = p.bump()?;
            if v.kind != K::AccTitleValue {
                return Err(p.expected(&v, "an accessible title"));
            }
            db.set_acc_title(&trim(v.text)).map_err(db_error)?;
        }
        K::AccDescr => {
            let v = p.bump()?;
            if v.kind != K::AccDescrValue {
                return Err(p.expected(&v, "an accessible description"));
            }
            db.set_acc_description(&trim(v.text)).map_err(db_error)?;
        }
        K::AccDescrMultiline => db.set_acc_description(&trim(t.text)).map_err(db_error)?,
        K::Click => click(p, db, t.text)?,
        K::TaskTxt => {
            let data = p.bump()?;
            if data.kind != K::TaskData {
                return Err(p.expected(&data, "`:` and the task data"));
            }
            db.add_task(t.text, data.text).map_err(db_error)?;
        }
        _ => return Err(p.expected(&t, "a statement")),
    }
    Ok(())
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut Db) -> Result<(), ParseFailure> {
    let mut p = Tokens::new(input, rules, K::End, "Gantt chart");
    let header = p.bump()?;
    if header.kind != K::Gantt {
        return Err(p.expected(&header, "`gantt`"));
    }
    loop {
        match p.peek()?.kind {
            K::Nl => {
                p.bump()?;
            }
            K::Eof => {
                p.bump()?;
                if p.peek()?.kind == K::End {
                    return Ok(());
                }
            }
            _ => statement(&mut p, db)?,
        }
    }
}

#[cfg(test)]
mod tests;

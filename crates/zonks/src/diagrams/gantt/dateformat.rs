//! Mermaid's `dateFormat` syntax (dayjs with the plugins Mermaid loads:
//! customParseFormat, advancedFormat, isoWeek; en locale): formatting for
//! `excludes`/`includes` and element ids, the strict parse of task dates,
//! and the engine's lenient reading where Mermaid uses `new Date`.
//!
//! Formatting runs dayjs's two passes: advancedFormat's tokens
//! (`Q Do W WW GGGG X x k kk`; `[text]` and `S` stay) and then the core's
//! (`YYYY YY M… D DD d… H HH h hh a A m mm s ss SSS Z ZZ`, `[text]` is
//! literal). Each pass matches its tokens leftmost and longest first, so
//! other runs split (`YYY` is `YY` and a literal `Y`, `DDD` is `DD` `D`);
//! letters no pass takes (`Y`, `S`, `L`, …) stand for themselves.
//! advancedFormat's `w`, `ww`, `wo`, `gggg`, `z` and `zzz` call plugins
//! Mermaid does not load (weekOfYear, weekYear, timezone): Mermaid throws a
//! `TypeError` and the engine fails with an error naming the token.
use super::calendar;
use anyhow::{Result, bail};

mod lenient;
mod strict;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// `value` left-padded with zeros to `width` characters (dayjs's
/// `padStart`: `-5` to width 4 is `00-5`).
fn pad(value: i64, width: usize) -> String {
    format!("{value:0>width$}")
}

/// The en locale's ordinal (`1st`, `2nd`, …).
fn ordinal(n: i64) -> String {
    let suffix = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// The length of a `[text]` escape at `chars[i..]` (dayjs's
/// `\[([^\]]+)]`), if one starts there.
fn escape_len(chars: &[char], i: usize) -> Option<usize> {
    if chars[i] != '[' {
        return None;
    }
    let close = chars[i + 1..].iter().position(|&c| c == ']')?;
    (close > 0).then_some(close + 2)
}

/// The length of the run of `c` at `chars[i..]`, at most `max`.
fn run(chars: &[char], i: usize, c: char, max: usize) -> usize {
    chars[i..].iter().take(max).take_while(|&&x| x == c).count()
}

/// `t` in `format` (an empty format is `YYYY-MM-DDTHH:mm:ssZ`).
pub(super) fn format(t: i64, format: &str) -> Result<String> {
    let format = if format.is_empty() { "YYYY-MM-DDTHH:mm:ssZ" } else { format };
    let f = calendar::fields(t)?;
    let (year, month, day, hour) = (f.year(), f.month(), f.day(), f.hour);
    let weekday = f.weekday() as usize;
    // advancedFormat's pass.
    let chars: Vec<char> = format.chars().collect();
    let mut advanced = String::with_capacity(format.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if let Some(len) = escape_len(&chars, i) {
            advanced.extend(&chars[i..i + len]);
            i += len;
            continue;
        }
        let next = chars.get(i + 1).copied();
        let (text, len) = match chars[i] {
            'Q' => (((month + 2) / 3).to_string(), 1),
            'w' => bail!("the gantt date format token \"w\" needs dayjs's weekOfYear plugin, which Mermaid does not load"),
            'W' => {
                let n = run(&chars, i, 'W', 2);
                (pad(i64::from(f.date.iso_week()), n), n)
            }
            'z' => bail!("the gantt date format token \"z\" needs dayjs's timezone plugin, which Mermaid does not load"),
            'g' if run(&chars, i, 'g', 4) == 4 => {
                bail!("the gantt date format token \"gggg\" needs dayjs's weekYear plugin, which Mermaid does not load")
            }
            'G' if run(&chars, i, 'G', 4) == 4 => (f.date.to_iso_week_date().0.to_string(), 4),
            'D' if next == Some('o') => (format!("[{}]", ordinal(day)), 2),
            'X' => (t.div_euclid(1000).to_string(), 1),
            'x' => (t.to_string(), 1),
            'k' => {
                let n = run(&chars, i, 'k', 2);
                (pad(if hour == 0 { 24 } else { hour }, n), n)
            }
            c => {
                advanced.push(c);
                i += 1;
                continue;
            }
        };
        advanced.push_str(&text);
        i += len;
    }
    // The core's pass.
    let chars: Vec<char> = advanced.chars().collect();
    let h12 = match hour % 12 {
        0 => 12,
        h => h,
    };
    let mut out = String::with_capacity(advanced.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        if let Some(len) = escape_len(&chars, i) {
            out.extend(&chars[i + 1..i + len - 1]);
            i += len;
            continue;
        }
        let c = chars[i];
        let n = |max| run(&chars, i, c, max);
        let (text, len) = match c {
            'Y' if n(4) == 4 => (pad(year, 4), 4),
            'Y' if n(2) == 2 => {
                let y = year.to_string();
                (y[y.len().saturating_sub(2)..].to_owned(), 2)
            }
            'M' => match n(4) {
                1 => (month.to_string(), 1),
                2 => (pad(month, 2), 2),
                3 => (MONTHS[month as usize - 1][..3].to_owned(), 3),
                _ => (MONTHS[month as usize - 1].to_owned(), 4),
            },
            'D' => match n(2) {
                1 => (day.to_string(), 1),
                _ => (pad(day, 2), 2),
            },
            'd' => match n(4) {
                1 => (weekday.to_string(), 1),
                2 => (WEEKDAYS[weekday][..2].to_owned(), 2),
                3 => (WEEKDAYS[weekday][..3].to_owned(), 3),
                _ => (WEEKDAYS[weekday].to_owned(), 4),
            },
            'H' => match n(2) {
                1 => (hour.to_string(), 1),
                _ => (pad(hour, 2), 2),
            },
            'h' => match n(2) {
                1 => (h12.to_string(), 1),
                _ => (pad(h12, 2), 2),
            },
            'a' => (if hour < 12 { "am" } else { "pm" }.to_owned(), 1),
            'A' => (if hour < 12 { "AM" } else { "PM" }.to_owned(), 1),
            'm' => match n(2) {
                1 => (f.minute.to_string(), 1),
                _ => (pad(f.minute, 2), 2),
            },
            's' => match n(2) {
                1 => (f.second.to_string(), 1),
                _ => (pad(f.second, 2), 2),
            },
            'S' if n(3) == 3 => (pad(f.millis, 3), 3),
            // The engine's local time is UTC.
            'Z' => match n(2) {
                1 => ("+00:00".to_owned(), 1),
                _ => ("+0000".to_owned(), 2),
            },
            c => {
                out.push(c);
                i += 1;
                continue;
            }
        };
        out.push_str(&text);
        i += len;
    }
    Ok(out)
}

/// `dayjs(input, format, true)`: the time of `input` in `format`, `None`
/// when dayjs's strict parse rejects it (see [`strict`]). Fields the format
/// lacks come from `now`. Fails where Mermaid throws: a date that parses
/// but does not format back in a format with an unloaded plugin's token.
pub(super) fn parse_strict(input: &str, format_text: &str, now: i64) -> Result<Option<i64>> {
    strict::parse(input, format_text, now)
}

/// The engine's reading of a date the strict parse rejects (see
/// [`lenient`]): Mermaid hands it to `new Date(text)`.
pub(super) fn parse_lenient(input: &str, format_text: &str, now: i64) -> Result<Option<i64>> {
    lenient::parse(input, format_text, now)
}

#[cfg(test)]
mod tests;

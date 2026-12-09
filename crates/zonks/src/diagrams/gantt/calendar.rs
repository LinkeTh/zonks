//! Gantt times on the `time` crate: a time is a number of milliseconds since
//! the Unix epoch, read as a naive calendar date-time in UTC. Mermaid
//! computes in the page's local zone; this engine has no host zone, so
//! local time is UTC (a `Z`/`±hh:mm` offset in an input converts to UTC).
//! Calendar operations cover years -999,999 to 999,999 (beyond JavaScript's
//! `Date` range) and fail explicitly outside.
use anyhow::{Context, Result, bail};
use time::{Date, Month};

pub(super) const MS_PER_SECOND: i64 = 1000;
pub(super) const MS_PER_MINUTE: i64 = 60_000;
pub(super) const MS_PER_HOUR: i64 = 3_600_000;
pub(super) const MS_PER_DAY: i64 = 86_400_000;
/// The Julian day of 1970-01-01.
const EPOCH_JULIAN_DAY: i64 = 2_440_588;

/// The calendar fields of a time.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fields {
    pub(super) date: Date,
    pub(super) hour: i64,
    pub(super) minute: i64,
    pub(super) second: i64,
    pub(super) millis: i64,
}

impl Fields {
    pub(super) fn year(&self) -> i64 {
        i64::from(self.date.year())
    }

    /// 1 to 12.
    pub(super) fn month(&self) -> i64 {
        i64::from(u8::from(self.date.month()))
    }

    pub(super) fn day(&self) -> i64 {
        i64::from(self.date.day())
    }

    /// 0 (Sunday) to 6.
    pub(super) fn weekday(&self) -> i64 {
        i64::from(self.date.weekday().number_days_from_sunday())
    }
}

/// The calendar fields of `t`.
pub(super) fn fields(t: i64) -> Result<Fields> {
    let days = t.div_euclid(MS_PER_DAY);
    let within = t.rem_euclid(MS_PER_DAY);
    let date = i32::try_from(days + EPOCH_JULIAN_DAY)
        .ok()
        .and_then(|jd| Date::from_julian_day(jd).ok())
        .with_context(|| out_of_range(t))?;
    Ok(Fields {
        date,
        hour: within / MS_PER_HOUR,
        minute: within / MS_PER_MINUTE % 60,
        second: within / MS_PER_SECOND % 60,
        millis: within % MS_PER_SECOND,
    })
}

fn out_of_range(t: i64) -> String {
    format!("the gantt time {t} ms is outside the supported calendar range (years -999999 to 999999)")
}

/// The time of a date at midnight plus `ms` milliseconds; `None` when a
/// field is out of range (February 30, month 13, …).
pub(super) fn from_fields(year: i64, month: i64, day: i64, ms: i64) -> Option<i64> {
    let month = Month::try_from(u8::try_from(month).ok()?).ok()?;
    let date = Date::from_calendar_date(i32::try_from(year).ok()?, month, u8::try_from(day).ok()?).ok()?;
    Some((i64::from(date.to_julian_day()) - EPOCH_JULIAN_DAY) * MS_PER_DAY + ms)
}

/// Midnight of `t`'s day.
pub(super) fn start_of_day(t: i64) -> i64 {
    t - t.rem_euclid(MS_PER_DAY)
}

/// The last millisecond of `t`'s day.
pub(super) fn end_of_day(t: i64) -> i64 {
    start_of_day(t) + MS_PER_DAY - 1
}

/// The weekday of `t`, 0 (Sunday) to 6.
pub(super) fn weekday(t: i64) -> i64 {
    // 1970-01-01 was a Thursday.
    (t.div_euclid(MS_PER_DAY) + 4).rem_euclid(7)
}

/// The first day of a month (`month` may lie outside 1–12: it carries into
/// the year).
pub(super) fn month_start(year: i64, month: i64) -> Result<i64> {
    let total = year * 12 + month - 1;
    from_fields(total.div_euclid(12), total.rem_euclid(12) + 1, 1, 0).with_context(|| format!("the gantt year {year} is outside the supported range"))
}

/// `t` plus `n` calendar months, the day clamped to the target month's
/// length (dayjs's `add(n, 'month')`).
pub(super) fn add_months(t: i64, n: i64) -> Result<i64> {
    let f = fields(t)?;
    let first = month_start(f.year(), f.month() + n)?;
    let target = fields(first)?.date;
    let days = i64::from(target.month().length(target.year()));
    checked(first, f.day().min(days) - 1, MS_PER_DAY).map(|d| d + t.rem_euclid(MS_PER_DAY))
}

/// `t` plus `value` of a dayjs unit (`dayjs(t).add(value, unit)`): months
/// and years in whole calendar units (the fraction dropped), days and weeks
/// rounded to whole days, shorter units exact to the millisecond.
pub(super) fn add(t: i64, value: f64, unit: &str) -> Result<i64> {
    let whole = |v: f64| -> Result<i64> {
        if v.is_finite() && v.abs() < 1e15 {
            Ok(v as i64)
        } else {
            bail!("the gantt duration {value}{unit} is outside the supported range")
        }
    };
    let round = |v: f64| whole(zonks_num::math::round(v));
    let step = match unit {
        "M" | "month" => return add_months(t, whole(value.trunc())?),
        "y" | "year" => return add_months(t, 12 * whole(value.trunc())?),
        "d" | "day" => return checked(t, round(value)?, MS_PER_DAY),
        "w" | "week" => return checked(t, round(7.0 * value)?, MS_PER_DAY),
        "h" | "hour" => MS_PER_HOUR,
        "m" | "minute" => MS_PER_MINUTE,
        "s" | "second" => MS_PER_SECOND,
        "ms" | "millisecond" => 1,
        other => bail!("the gantt duration unit {other:?} is not implemented"),
    };
    // Truncated to whole milliseconds.
    checked(t, whole((value * step as f64).trunc())?, 1)
}

/// `t + n * unit`, inside the calendar range.
pub(super) fn checked(t: i64, n: i64, unit: i64) -> Result<i64> {
    let r = n.checked_mul(unit).and_then(|d| t.checked_add(d)).with_context(|| out_of_range(t))?;
    fields(r)?;
    Ok(r)
}

/// The length of `value` units for estimating tick counts
/// (`dayjs.duration({[unit]: value}).asMilliseconds()`: a month is 30.42
/// days).
pub(super) fn duration_ms(unit: &str, value: f64) -> Result<f64> {
    let per = match unit {
        "millisecond" => 1.0,
        "second" => 1e3,
        "minute" => 6e4,
        "hour" => 3.6e6,
        "day" => 8.64e7,
        "week" => 6.048e8,
        "month" => 2.628e9,
        other => bail!("the gantt duration unit {other:?} is not implemented"),
    };
    Ok(value * per)
}

/// A date that matches no `dateFormat`: Mermaid hands it to `new Date(text)`.
/// The engine accepts the ISO-like forms instead: a 3- or 4-digit year,
/// month and day separated by `-` or `/` (`YYYY-M-D`), optionally followed
/// by `T` or spaces and `H:mm`, `H:mm:ss` or `H:mm:ss.SSS`, and an optional
/// `Z` or `±hh:mm` / `±hhmm` offset. `None` for anything else
/// ([`parse_legacy`] reads the rest).
pub(super) fn parse_iso(text: &str) -> Option<i64> {
    let mut s = Cursor { b: text.as_bytes(), i: 0 };
    let year = s.digits(3, 4)?;
    let sep = s.peek().filter(|c| matches!(c, b'-' | b'/'))?;
    s.i += 1;
    let month = s.digits(1, 2)?;
    if !s.eat(sep) {
        return None;
    }
    let day = s.digits(1, 2)?;
    let mut ms = 0;
    let mut offset = 0;
    if s.i < s.b.len() {
        let before = s.i;
        if !s.eat(b'T') {
            while s.eat(b' ') {}
        }
        if s.i == before {
            return None;
        }
        let h = s.digits(1, 2)?;
        if !s.eat(b':') {
            return None;
        }
        let m = s.digits(2, 2)?;
        let (mut sec, mut frac) = (0, 0);
        if s.eat(b':') {
            sec = s.digits(2, 2)?;
            if s.eat(b'.') {
                frac = s.digits(3, 3)?;
            }
        }
        if h > 23 || m > 59 || sec > 59 {
            return None;
        }
        ms = h * MS_PER_HOUR + m * MS_PER_MINUTE + sec * MS_PER_SECOND + frac;
        if !s.eat(b'Z')
            && let Some(sign @ (b'+' | b'-')) = s.peek()
        {
            s.i += 1;
            let oh = s.digits(2, 2)?;
            s.eat(b':');
            let om = s.digits(2, 2)?;
            if oh > 23 || om > 59 {
                return None;
            }
            let o = oh * MS_PER_HOUR + om * MS_PER_MINUTE;
            offset = if sign == b'+' { o } else { -o };
        }
        if s.i != s.b.len() {
            return None;
        }
    }
    from_fields(year, month, day, ms).map(|t| t - offset)
}

/// A token of V8's legacy date parser.
#[derive(Clone, Copy, PartialEq)]
enum Legacy {
    /// The value of up to nine significant digits and the digit count.
    Number(i64, usize),
    Symbol(char),
    Word(Word),
    Space,
    Other,
}

#[derive(Clone, Copy, PartialEq)]
enum Word {
    Month(i64),
    /// `am` 0, `pm` 12.
    Meridiem(i64),
    /// A zone's offset in hours.
    Zone(i64),
    /// `z`, the one zone that may follow a time directly.
    Z,
    Other,
}

/// A word of V8's `KeywordTable`: month names by their first three letters,
/// the other keywords whole.
fn keyword(word: &str) -> Word {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let lower = word.to_ascii_lowercase();
    if let Some(m) = MONTHS.iter().position(|m| lower.starts_with(m)) {
        return Word::Month(m as i64 + 1);
    }
    match lower.as_str() {
        "am" => Word::Meridiem(0),
        "pm" => Word::Meridiem(12),
        "z" => Word::Z,
        "ut" | "utc" | "gmt" => Word::Zone(0),
        "edt" => Word::Zone(-4),
        "est" | "cdt" => Word::Zone(-5),
        "cst" | "mdt" => Word::Zone(-6),
        "mst" | "pdt" => Word::Zone(-7),
        "pst" => Word::Zone(-8),
        _ => Word::Other,
    }
}

/// `DateStringTokenizer`.
fn legacy_tokens(text: &str) -> Vec<Legacy> {
    let c: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        let start = i;
        let token = if c[i].is_ascii_digit() {
            let digits = c[i..].iter().take_while(|c| c.is_ascii_digit()).count();
            i += digits;
            let significant = c[start..i].iter().skip_while(|&&d| d == '0').take(9);
            Legacy::Number(significant.fold(0, |n, d| n * 10 + i64::from(*d as u8 - b'0')), digits)
        } else if ":-+.)".contains(c[i]) {
            i += 1;
            Legacy::Symbol(c[i - 1])
        } else if c[i] >= 'A' && !c[i].is_whitespace() {
            i += c[i..].iter().take_while(|&&x| x >= 'A' && !x.is_whitespace()).count();
            Legacy::Word(keyword(&c[start..i].iter().collect::<String>()))
        } else if c[i].is_whitespace() {
            i += c[i..].iter().take_while(|x| x.is_whitespace()).count();
            Legacy::Space
        } else if c[i] == '(' {
            // A parenthesized comment, nested.
            let mut depth = 0;
            while i < c.len() {
                depth += i32::from(c[i] == '(') - i32::from(c[i] == ')');
                i += 1;
                if depth == 0 {
                    break;
                }
            }
            Legacy::Other
        } else {
            i += 1;
            Legacy::Other
        };
        out.push(token);
    }
    out
}

/// A date that neither the `dateFormat` nor [`parse_iso`] reads: V8's
/// legacy `Date` parser (`DateParser::Parse`), as `new Date(text)` reads
/// `5/1/24`, `May 1, 2024`, `1 May 2024 10:30 PM` or `Wed May 01 2024
/// 10:00 GMT+0200`. Numbers fill month, day and year (a first number that is
/// no day starts with the year; years 0–49 are 20xx, 50–99 19xx), `h:mm`
/// with optional seconds and fraction the time; month names count by their
/// first three letters; unknown words may only precede the first number.
/// Local time is UTC; `None` where V8 reads an invalid date, or where
/// Mermaid rejects the year (beyond ±10000).
pub(super) fn parse_legacy(text: &str) -> Option<i64> {
    let tokens = legacy_tokens(text);
    let peek = |k: usize| tokens.get(k).copied();
    let (mut day, mut time) = (Vec::with_capacity(3), Vec::with_capacity(4));
    let mut named_month = None;
    let mut hour_offset = None;
    // `TimeZoneComposer`: sign, hours, minutes.
    let (mut sign, mut tz_hour, mut tz_minute) = (None, None, None);
    let mut has_read_number = false;
    let minute = |n: i64| (0..60).contains(&n);
    let expecting = |time: &Vec<i64>, n: i64| match time.len() {
        1 | 2 => minute(n),
        3 => (0..1000).contains(&n),
        _ => false,
    };
    // `ParseES5DateTime`'s date part: `YYYY[-MM[-DD]]` or `±YYYYYY[-MM[-DD]]`.
    let mut k = 0;
    // Whether the whole text is that date (then no two-digit years).
    let mut iso = false;
    let year = match (peek(0), peek(1)) {
        (Some(Legacy::Number(year, 4)), _) => Some((year, 1)),
        // `-000000` is invalid.
        (Some(Legacy::Symbol('-')), Some(Legacy::Number(0, 6))) => return None,
        (Some(Legacy::Symbol(s @ ('+' | '-'))), Some(Legacy::Number(year, 6))) => Some((if s == '-' { -year } else { year }, 2)),
        _ => None,
    };
    if let Some((year, len)) = year {
        day.push(year);
        has_read_number = true;
        k = len;
        iso = true;
        for valid in [1..=12, 1..=31] {
            if peek(k) != Some(Legacy::Symbol('-')) {
                break;
            }
            k += 1;
            match peek(k) {
                Some(Legacy::Number(n, 2)) if valid.contains(&n) => {
                    day.push(n);
                    k += 1;
                }
                _ => {
                    iso = false;
                    break;
                }
            }
        }
        iso &= k == tokens.len();
    }
    while let Some(token) = peek(k) {
        k += 1;
        let mut skip = |c: char| {
            let ok = peek(k) == Some(Legacy::Symbol(c));
            k += usize::from(ok);
            ok
        };
        match token {
            Legacy::Number(n, _) => {
                has_read_number = true;
                if skip(':') {
                    if skip(':') {
                        if !time.is_empty() {
                            return None;
                        }
                        time.extend([n, 0]);
                    } else {
                        if time.len() == 4 {
                            return None;
                        }
                        time.push(n);
                        skip('.');
                    }
                } else if skip('.') && expecting(&time, n) {
                    time.push(n);
                    let Some(Legacy::Number(ms, digits)) = peek(k) else {
                        return None;
                    };
                    k += 1;
                    // The first three digits.
                    let digits = digits.min(9);
                    time.push(if digits <= 3 {
                        ms * 10_i64.pow(3 - digits as u32)
                    } else {
                        ms / 10_i64.pow(digits as u32 - 3)
                    });
                    time.resize(4, 0);
                } else if tz_hour.is_some() && tz_minute.is_none() && minute(n) {
                    tz_minute = Some(n);
                } else if expecting(&time, n) {
                    time.push(n);
                    time.resize(4, 0);
                    if !matches!(peek(k), None | Some(Legacy::Space | Legacy::Symbol('+' | '-') | Legacy::Word(Word::Z))) {
                        return None;
                    }
                } else {
                    if day.len() == 3 {
                        return None;
                    }
                    day.push(n);
                    skip('-');
                }
            }
            Legacy::Word(Word::Meridiem(offset)) if !time.is_empty() => hour_offset = Some(offset),
            Legacy::Word(Word::Month(m)) => {
                named_month = Some(m);
                skip('-');
            }
            Legacy::Word(zone @ (Word::Zone(_) | Word::Z)) if has_read_number => {
                let hours = if let Word::Zone(h) = zone { h } else { 0 };
                sign = Some(if hours < 0 { -1 } else { 1 });
                (tz_hour, tz_minute) = (Some(hours.abs()), Some(0));
            }
            // Other words only before the first number, apart from it.
            Legacy::Word(_) => {
                if has_read_number || matches!(peek(k), Some(Legacy::Number(..))) {
                    return None;
                }
            }
            Legacy::Symbol(s @ ('+' | '-')) if (tz_hour == Some(0) && tz_minute == Some(0)) || !time.is_empty() => {
                sign = Some(if s == '+' { 1 } else { -1 });
                let (n, digits) = match peek(k) {
                    Some(Legacy::Number(n, digits)) => {
                        k += 1;
                        (n, digits)
                    }
                    _ => (0, 0),
                };
                has_read_number = true;
                (tz_hour, tz_minute) = match digits {
                    _ if peek(k) == Some(Legacy::Symbol(':')) => (Some(n), None),
                    1 | 2 => (Some(n), Some(0)),
                    3 | 4 => (Some(n / 100), Some(n % 100)),
                    _ => return None,
                };
            }
            Legacy::Symbol('+' | '-' | ')') if has_read_number => return None,
            _ => {}
        }
    }
    // `DayComposer::Write`: missing day and month are 1.
    if day.is_empty() {
        return None;
    }
    day.resize(3, 1);
    let is_day = |n: i64| (1..=31).contains(&n);
    let (mut year, month, d) = match named_month {
        None if iso || !is_day(day[0]) => (day[0], day[1], day[2]),
        None => (day[2], day[0], day[1]),
        Some(m) if !is_day(day[0]) => (day[0], m, day[1]),
        Some(m) => (day[1], m, day[0]),
    };
    year += match year {
        _ if iso => 0,
        0..=49 => 2000,
        50..=99 => 1900,
        _ => 0,
    };
    if !(1..=12).contains(&month) || !is_day(d) {
        return None;
    }
    // `TimeComposer::Write`.
    time.resize(4, 0);
    let (mut hour, min, sec, ms) = (time[0], time[1], time[2], time[3]);
    if let Some(offset) = hour_offset {
        if !(0..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + offset;
    }
    let valid = (0..24).contains(&hour) && minute(min) && minute(sec) && (0..1000).contains(&ms);
    if !valid && (hour, min, sec, ms) != (24, 0, 0, 0) {
        return None;
    }
    let offset = sign.map_or(0, |s| s * (tz_hour.unwrap_or(0) * MS_PER_HOUR + tz_minute.unwrap_or(0) * MS_PER_MINUTE));
    // `MakeDay` lets the day overflow its month (February 30 is March 1).
    let t = from_fields(year, month, 1, 0)? + (d - 1) * MS_PER_DAY + hour * MS_PER_HOUR + min * MS_PER_MINUTE + sec * MS_PER_SECOND + ms - offset;
    fields(t).ok().filter(|f| (-10_000..=10_000).contains(&f.year())).map(|_| t)
}

struct Cursor<'a> {
    b: &'a [u8],
    i: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        let ok = self.peek() == Some(c);
        self.i += usize::from(ok);
        ok
    }

    /// `min` to `max` ASCII digits.
    fn digits(&mut self, min: usize, max: usize) -> Option<i64> {
        let n = self.b[self.i..].iter().take(max).take_while(|c| c.is_ascii_digit()).count();
        if n < min {
            return None;
        }
        let v = self.b[self.i..self.i + n].iter().fold(0, |v, c| v * 10 + i64::from(c - b'0'));
        self.i += n;
        Some(v)
    }
}

#[cfg(test)]
mod tests;

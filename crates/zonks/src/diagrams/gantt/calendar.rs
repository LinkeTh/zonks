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
/// `Z` or `±hh:mm` / `±hhmm` offset. `None` for anything else (Mermaid
/// reports `Invalid date`).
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

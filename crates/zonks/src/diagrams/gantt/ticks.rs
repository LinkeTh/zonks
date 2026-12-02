//! The time axis: tick intervals and ticks (d3-time's algorithm, reduced to
//! the intervals Mermaid uses), the linear time scale and the `axisFormat`
//! directives (d3-time-format's syntax, en-US). Times are UTC
//! ([`super::calendar`]).
use super::calendar::{self, MS_PER_DAY, MS_PER_HOUR, MS_PER_MINUTE, MS_PER_SECOND};
use anyhow::{Result, bail};

const WEEK: i64 = 7 * MS_PER_DAY;
/// A bound on the dates of one tick range.
const RANGE_LIMIT: usize = 1_000_000;

/// A calendar unit of an interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Unit {
    Millisecond,
    Second,
    Minute,
    Hour,
    Day,
    /// Weeks starting on a weekday, 0 (Sunday) to 6.
    Week(i64),
    Month,
    Year,
}

impl Unit {
    /// The start of the unit containing `t`.
    fn floor(self, t: i64) -> Result<i64> {
        let within = |n: i64| t - t.rem_euclid(n);
        Ok(match self {
            Unit::Millisecond => t,
            Unit::Second => within(MS_PER_SECOND),
            Unit::Minute => within(MS_PER_MINUTE),
            Unit::Hour => within(MS_PER_HOUR),
            Unit::Day => within(MS_PER_DAY),
            Unit::Week(first) => {
                let back = (calendar::weekday(t) - first).rem_euclid(7);
                within(MS_PER_DAY) - back * MS_PER_DAY
            }
            Unit::Month => {
                let f = calendar::fields(t)?;
                calendar::month_start(f.year(), f.month())?
            }
            Unit::Year => calendar::month_start(calendar::fields(t)?.year(), 1)?,
        })
    }

    /// `t` plus `n` units.
    fn offset(self, t: i64, n: i64) -> Result<i64> {
        let ms = |unit: i64| calendar::checked(t, n, unit);
        match self {
            Unit::Millisecond => ms(1),
            Unit::Second => ms(MS_PER_SECOND),
            Unit::Minute => ms(MS_PER_MINUTE),
            Unit::Hour => ms(MS_PER_HOUR),
            Unit::Day => ms(MS_PER_DAY),
            Unit::Week(_) => ms(WEEK),
            Unit::Month => calendar::add_months(t, n),
            Unit::Year => calendar::add_months(t, 12 * n),
        }
    }

    /// The field an interval of several units counts in (d3's `field`):
    /// seconds of the minute, …, months of the year; weeks count from the
    /// epoch.
    fn field(self, t: i64) -> Result<i64> {
        let f = calendar::fields(t)?;
        Ok(match self {
            Unit::Millisecond => t,
            Unit::Second => f.second,
            Unit::Minute => f.minute,
            Unit::Hour => f.hour,
            Unit::Day => f.day() - 1,
            Unit::Week(_) => (self.floor(t)? - self.floor(0)?) / WEEK,
            Unit::Month => f.month() - 1,
            Unit::Year => f.year(),
        })
    }
}

/// An interval: every `step`-th unit (d3's `interval.every(step)`).
/// Milliseconds and years step from zero; the other units keep the units
/// whose field is a multiple of `step` (days restart each month, hours
/// each day, …).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Interval {
    unit: Unit,
    step: i64,
}

impl Interval {
    /// `unit.every(step)`: `None` for a step below 1 (d3's `null`).
    pub(super) fn every(unit: Unit, step: f64) -> Option<Interval> {
        let step = step.floor();
        (1.0..1e15).contains(&step).then_some(Interval { unit, step: step as i64 })
    }

    fn keeps(&self, t: i64) -> Result<bool> {
        Ok(self.unit.field(t)?.rem_euclid(self.step) == 0)
    }

    fn floor(&self, t: i64) -> Result<i64> {
        let k = self.step;
        match self.unit {
            Unit::Millisecond => Ok(t.div_euclid(k) * k),
            Unit::Year => {
                let y = calendar::fields(t)?.year();
                calendar::month_start(y.div_euclid(k) * k, 1)
            }
            unit if k == 1 => unit.floor(t),
            // Weeks count linearly from the epoch: step back to the multiple
            // directly rather than one week at a time.
            unit @ Unit::Week(_) => {
                let t = unit.floor(t)?;
                unit.offset(t, -unit.field(t)?.rem_euclid(k))
            }
            unit => {
                let mut t = unit.floor(t)?;
                for _ in 0..=k {
                    if self.keeps(t)? {
                        return Ok(t);
                    }
                    t = unit.floor(t - 1)?;
                }
                bail!("the gantt tick interval {self:?} found no start")
            }
        }
    }

    /// The next interval start after the start `t`.
    fn next(&self, t: i64) -> Result<i64> {
        let k = self.step;
        match self.unit {
            Unit::Millisecond | Unit::Year => self.unit.offset(t, k),
            unit if k == 1 => unit.offset(t, 1),
            unit @ Unit::Week(_) => unit.offset(t, k - unit.field(t)?.rem_euclid(k)),
            unit => {
                let mut t = t;
                for _ in 0..=k {
                    t = unit.offset(t, 1)?;
                    if self.keeps(t)? {
                        return Ok(t);
                    }
                }
                bail!("the gantt tick interval {self:?} found no next start")
            }
        }
    }

    /// The interval starts in `[start, stop)` (`interval.range`).
    fn range(&self, start: i64, stop: i64) -> Result<Vec<i64>> {
        let mut out = vec![];
        // `ceil(start)`.
        let mut t = self.floor(start - 1)?;
        t = self.floor(self.next(t)?)?;
        while t < stop {
            out.push(t);
            if out.len() > RANGE_LIMIT {
                return Err(crate::diagnostics::input_limit(
                    "gantt axis",
                    format!("a gantt axis with more than {RANGE_LIMIT} ticks is not implemented"),
                ));
            }
            t = self.next(t)?;
        }
        Ok(out)
    }
}

/// `timeSunday` … `timeSaturday` for Mermaid's `weekday` names.
pub(super) fn weekday_unit(name: &str) -> Result<Unit> {
    const NAMES: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
    match NAMES.iter().position(|d| *d == name) {
        Some(i) => Ok(Unit::Week(i as i64)),
        None => bail!("the gantt weekday {name:?} is not implemented"),
    }
}

/// d3-array's `tickStep(start, stop, count)`.
fn tick_step(start: f64, stop: f64, count: f64) -> f64 {
    let reverse = stop < start;
    let inc = if reverse {
        crate::diagrams::xychart::tick_spec(stop, start, count).2
    } else {
        crate::diagrams::xychart::tick_spec(start, stop, count).2
    };
    (if reverse { -1.0 } else { 1.0 }) * if inc < 0.0 { 1.0 / -inc } else { inc }
}

/// The interval for about `count` ticks over `[start, stop]` (d3's
/// `tickInterval` of the local time scale).
fn tick_interval(start: f64, stop: f64, count: f64) -> Option<Interval> {
    const S: f64 = MS_PER_SECOND as f64;
    const MI: f64 = MS_PER_MINUTE as f64;
    const H: f64 = MS_PER_HOUR as f64;
    const D: f64 = MS_PER_DAY as f64;
    const MONTH: f64 = 30.0 * D;
    const YEAR: f64 = 365.0 * D;
    let steps: [(Unit, f64, f64); 18] = [
        (Unit::Second, 1.0, S),
        (Unit::Second, 5.0, 5.0 * S),
        (Unit::Second, 15.0, 15.0 * S),
        (Unit::Second, 30.0, 30.0 * S),
        (Unit::Minute, 1.0, MI),
        (Unit::Minute, 5.0, 5.0 * MI),
        (Unit::Minute, 15.0, 15.0 * MI),
        (Unit::Minute, 30.0, 30.0 * MI),
        (Unit::Hour, 1.0, H),
        (Unit::Hour, 3.0, 3.0 * H),
        (Unit::Hour, 6.0, 6.0 * H),
        (Unit::Hour, 12.0, 12.0 * H),
        (Unit::Day, 1.0, D),
        (Unit::Day, 2.0, 2.0 * D),
        (Unit::Week(0), 1.0, 7.0 * D),
        (Unit::Month, 1.0, MONTH),
        (Unit::Month, 3.0, 3.0 * MONTH),
        (Unit::Year, 1.0, YEAR),
    ];
    let target = (stop - start).abs() / count;
    let i = steps.iter().take_while(|e| e.2 <= target).count();
    if i == steps.len() {
        return Interval::every(Unit::Year, tick_step(start / YEAR, stop / YEAR, count));
    }
    if i == 0 {
        return Interval::every(Unit::Millisecond, tick_step(start, stop, count).max(1.0));
    }
    let (unit, step, _) = if target / steps[i - 1].2 < steps[i].2 / target {
        steps[i - 1]
    } else {
        steps[i]
    };
    Interval::every(unit, step)
}

/// What the axis's ticks come from: a count or an interval.
pub(super) enum TickArg {
    Count(f64),
    Interval(Interval),
}

/// The tick times over `[start, stop]` (the time scale's `ticks`); none for
/// an empty (NaN) domain.
pub(super) fn ticks(start: f64, stop: f64, arg: &TickArg) -> Result<Vec<i64>> {
    if !(start.is_finite() && stop.is_finite()) {
        return Ok(vec![]);
    }
    let reverse = stop < start;
    let (start, stop) = if reverse { (stop, start) } else { (start, stop) };
    let interval = match arg {
        TickArg::Interval(i) => Some(*i),
        TickArg::Count(c) => tick_interval(start, stop, *c),
    };
    let mut out = match interval {
        Some(i) => i.range(start as i64, stop as i64 + 1)?,
        None => vec![],
    };
    if reverse {
        out.reverse();
    }
    Ok(out)
}

/// `scaleTime().domain([d0, d1]).rangeRound([r0, r1])`.
#[derive(Clone, Copy, Debug)]
pub(super) struct TimeScale {
    pub(super) d0: f64,
    pub(super) d1: f64,
    pub(super) r0: f64,
    pub(super) r1: f64,
}

impl TimeScale {
    /// The rounded position of `x`; NaN for an empty domain.
    pub(super) fn scale(&self, x: i64) -> f64 {
        let x = x as f64;
        let (d0, d1, r0, r1) = if self.d1 < self.d0 {
            (self.d1, self.d0, self.r1, self.r0)
        } else {
            (self.d0, self.d1, self.r0, self.r1)
        };
        let b = d1 - d0;
        let t = if b.is_nan() {
            return f64::NAN;
        } else if b != 0.0 {
            (x - d0) / b
        } else {
            0.5
        };
        zonks_num::math::round(r0 * (1.0 - t) + r1 * t)
    }
}

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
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

/// `value` padded with `fill` to `width` (the sign before the padding).
fn pad(value: i64, fill: &str, width: usize) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let s = value.unsigned_abs().to_string();
    let n = s.len();
    if n < width {
        format!("{sign}{}{s}", fill.repeat(width - n))
    } else {
        format!("{sign}{s}")
    }
}

/// `t` in an `axisFormat` (d3-time-format's directives: `%a %A %b %B %c %d
/// %e %f %g %G %H %I %j %L %m %M %p %q %Q %s %S %u %U %V %w %W %x %X %y %Y
/// %Z %%`, with the `-`, `_` and `0` padding flags; other characters after
/// `%` stand for themselves).
pub(super) fn format_axis(specifier: &str, t: i64) -> Result<String> {
    let mut out = String::new();
    let mut chars = specifier.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let flag = match chars.peek() {
            Some('-') => Some(""),
            Some('_') => Some(" "),
            Some('0') => Some("0"),
            _ => None,
        };
        if flag.is_some() {
            chars.next();
        }
        let Some(d) = chars.next() else {
            break;
        };
        let fill = flag.unwrap_or(if d == 'e' { " " } else { "0" });
        match directive(d, t, fill)? {
            Some(s) => out.push_str(&s),
            None => out.push(d),
        }
    }
    Ok(out)
}

fn directive(c: char, t: i64, p: &str) -> Result<Option<String>> {
    let f = calendar::fields(t)?;
    let (year, month, hour, millis) = (f.year(), f.month(), f.hour, f.millis);
    let weekday = f.weekday();
    let yday = i64::from(f.date.ordinal()) - 1;
    let (iso_year, iso_week, _) = f.date.to_iso_week_date();
    let iso_year = i64::from(iso_year);
    Ok(Some(match c {
        'a' => DAYS[weekday as usize][..3].to_owned(),
        'A' => DAYS[weekday as usize].to_owned(),
        'b' => MONTHS[month as usize - 1][..3].to_owned(),
        'B' => MONTHS[month as usize - 1].to_owned(),
        'c' => format_axis("%x, %X", t)?,
        'd' | 'e' => pad(f.day(), p, 2),
        'f' => pad(millis, p, 3) + "000",
        'g' => pad(iso_year % 100, p, 2),
        'G' => pad(iso_year % 10_000, p, 4),
        'H' => pad(hour, p, 2),
        'I' => pad(if hour % 12 == 0 { 12 } else { hour % 12 }, p, 2),
        'j' => pad(yday + 1, p, 3),
        'L' => pad(millis, p, 3),
        'm' => pad(month, p, 2),
        'M' => pad(f.minute, p, 2),
        'p' => if hour >= 12 { "PM" } else { "AM" }.to_owned(),
        'q' => ((month + 2) / 3).to_string(),
        'Q' => t.to_string(),
        's' => t.div_euclid(1000).to_string(),
        'S' => pad(f.second, p, 2),
        'u' => if weekday == 0 { 7 } else { weekday }.to_string(),
        // Weeks of the year starting on Sunday / Monday; the days before
        // the first are week 0.
        'U' => pad((yday + 7 - weekday) / 7, p, 2),
        'V' => pad(i64::from(iso_week), p, 2),
        'w' => weekday.to_string(),
        'W' => pad((yday + 7 - (weekday + 6) % 7) / 7, p, 2),
        'x' => format_axis("%-m/%-d/%Y", t)?,
        'X' => format_axis("%-I:%M:%S %p", t)?,
        'y' => pad(year % 100, p, 2),
        'Y' => pad(year % 10_000, p, 4),
        'Z' => "+0000".into(),
        '%' => "%".into(),
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests;

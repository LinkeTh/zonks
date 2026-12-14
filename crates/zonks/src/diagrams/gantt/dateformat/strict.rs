//! dayjs's strict parse, `dayjs(input, format, true)` with the
//! customParseFormat plugin (en locale), step by step:
//!
//! - The format splits into `[…]` escapes, runs of separators
//!   (`-_:/.,()` and white space) and tokens (`A a Q YYYY YY Y ww w MMMM MMM
//!   MM M Do DD D hh h HH H mm m ss s SSS SS S z ZZ Z`, leftmost and longest
//!   first); other characters drop out (`dddd`, `T`, `W`, …). `z` is a
//!   one-character literal; `L`/`l` outside an escape make every date
//!   invalid.
//! - A literal only advances a position by its length, its text is not
//!   compared. A token searches its pattern anywhere from that position
//!   (unanchored), reads the match and removes the match's first occurrence
//!   from the whole input; the position does not move.
//! - The date is the local time of the fields read (defaults from `now`),
//!   with a `Z`/`ZZ` offset its UTC time; a week (`w`) needs a plugin
//!   Mermaid does not load and makes the date invalid.
//! - The strict check: the date must format back to the input.
//!
//! Positions and lengths count UTF-16 code units, as in JavaScript.
use super::super::calendar::{self, MS_PER_DAY};
use super::{MONTHS, format, ordinal};
use anyhow::Result;

/// A token's pattern.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pattern {
    /// Exactly this many digits (`\d`, `\d\d`, `\d{3}`, `\d{4}`).
    Digits(usize),
    /// One or two digits (`\d\d?`).
    OneOrTwo,
    /// `[+-]?\d+`.
    Signed,
    /// `\d*[^-_:/,()\s\d]+`.
    Word,
    /// `[+-]\d\d:?(\d\d)?|Z`.
    Offset,
}

/// What a token's match sets.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    /// `A` (`PM`) or `a` (`pm`).
    Afternoon {
        lower: bool,
    },
    Quarter,
    /// Milliseconds: the number times this.
    Millis(f64),
    Seconds,
    Minutes,
    Hours,
    Day,
    DayOrdinal,
    Week,
    Month,
    MonthName {
        short: bool,
    },
    Year,
    Year2,
    Offset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Element {
    /// A literal's length in UTF-16 code units.
    Literal(usize),
    Token(Pattern, Field),
}

fn is_js_space(c: u16) -> bool {
    matches!(c, 0x09..=0x0d | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

fn is_digit(c: u16) -> bool {
    (u16::from(b'0')..=u16::from(b'9')).contains(&c)
}

/// Whether `c` is one of `chars` (ASCII).
fn is_one_of(c: u16, chars: &str) -> bool {
    u8::try_from(c).is_ok_and(|b| chars.as_bytes().contains(&b))
}

/// The run of `c` at `s[i..]`, at most `max`.
fn run(s: &[u16], i: usize, c: char, max: usize) -> usize {
    s[i..].iter().take(max).take_while(|&&x| u32::from(x) == c as u32).count()
}

/// Whether the format holds `L`/`l` outside a `\[[^\]]+]` escape (dayjs
/// expands them from the locale's formats, which en lacks: a `TypeError`).
fn has_localized(s: &[u16]) -> bool {
    let mut i = 0;
    while i < s.len() {
        if s[i] == u16::from(b'[')
            && let Some(close) = s[i + 1..].iter().position(|&c| c == u16::from(b']'))
            && close > 0
        {
            i += close + 2;
            continue;
        }
        if is_one_of(s[i], "Ll") {
            return true;
        }
        i += 1;
    }
    false
}

/// The format's elements (`format.match(r)`).
fn elements(s: &[u16]) -> Vec<Element> {
    use Field as F;
    use Pattern as P;
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        // `\[[^[]*\]`: up to the last `]` before the next `[`.
        if s[i] == u16::from(b'[') {
            let stop = s[i + 1..].iter().position(|&c| c == u16::from(b'[')).map_or(s.len(), |p| i + 1 + p);
            if let Some(close) = s[i + 1..stop].iter().rposition(|&c| c == u16::from(b']')) {
                out.push(Element::Literal(close));
                i += close + 2;
                continue;
            }
        }
        let separators = s[i..].iter().take_while(|&&c| is_one_of(c, "-_:/.,()") || is_js_space(c)).count();
        if separators > 0 {
            out.push(Element::Literal(separators));
            i += separators;
            continue;
        }
        let Ok(c) = u8::try_from(s[i]) else {
            i += 1;
            continue;
        };
        let c = char::from(c);
        let n = |max| run(s, i, c, max);
        let (element, len) = match c {
            'A' => (Element::Token(P::Word, F::Afternoon { lower: false }), 1),
            'a' => (Element::Token(P::Word, F::Afternoon { lower: true }), 1),
            'Q' => (Element::Token(P::Digits(1), F::Quarter), 1),
            'Y' => match n(4) {
                4 => (Element::Token(P::Digits(4), F::Year), 4),
                1 => (Element::Token(P::Signed, F::Year), 1),
                _ => (Element::Token(P::Digits(2), F::Year2), 2),
            },
            'w' => match n(2) {
                1 => (Element::Token(P::OneOrTwo, F::Week), 1),
                _ => (Element::Token(P::Digits(2), F::Week), 2),
            },
            'M' => match n(4) {
                1 => (Element::Token(P::OneOrTwo, F::Month), 1),
                2 => (Element::Token(P::Digits(2), F::Month), 2),
                3 => (Element::Token(P::Word, F::MonthName { short: true }), 3),
                _ => (Element::Token(P::Word, F::MonthName { short: false }), 4),
            },
            'D' if s.get(i + 1) == Some(&u16::from(b'o')) => (Element::Token(P::Word, F::DayOrdinal), 2),
            'D' => match n(2) {
                1 => (Element::Token(P::OneOrTwo, F::Day), 1),
                _ => (Element::Token(P::Digits(2), F::Day), 2),
            },
            'h' | 'H' => (Element::Token(P::OneOrTwo, F::Hours), n(2)),
            'm' => (Element::Token(P::OneOrTwo, F::Minutes), n(2)),
            's' => (Element::Token(P::OneOrTwo, F::Seconds), n(2)),
            'S' => match n(3) {
                1 => (Element::Token(P::Digits(1), F::Millis(100.0)), 1),
                2 => (Element::Token(P::Digits(2), F::Millis(10.0)), 2),
                _ => (Element::Token(P::Digits(3), F::Millis(1.0)), 3),
            },
            'z' => (Element::Literal(1), 1),
            'Z' => (Element::Token(P::Offset, F::Offset), n(2)),
            _ => {
                i += 1;
                continue;
            }
        };
        out.push(element);
        i += len;
    }
    out
}

/// The leftmost match of `pattern` in `s`: its start and end.
fn search(pattern: Pattern, s: &[u16]) -> Option<(usize, usize)> {
    let digits = |from: usize| s[from..].iter().take_while(|&&c| is_digit(c)).count();
    (0..s.len()).find_map(|p| {
        let end = match pattern {
            Pattern::Digits(n) => (digits(p) >= n).then_some(p + n)?,
            Pattern::OneOrTwo => (digits(p) > 0).then(|| p + digits(p).min(2))?,
            Pattern::Signed => {
                let sign = usize::from(is_one_of(s[p], "+-"));
                let d = digits(p + sign);
                (d > 0).then_some(p + sign + d)?
            }
            Pattern::Word => {
                let d = digits(p);
                let w = s[p + d..]
                    .iter()
                    .take_while(|&&c| !(is_one_of(c, "-_:/,()") || is_js_space(c) || is_digit(c)))
                    .count();
                (w > 0).then_some(p + d + w)?
            }
            Pattern::Offset => {
                if s[p] == u16::from(b'Z') {
                    p + 1
                } else {
                    (is_one_of(s[p], "+-") && digits(p + 1) >= 2).then_some(())?;
                    let mut end = p + 3;
                    if s.get(end) == Some(&u16::from(b':')) {
                        end += 1;
                    }
                    if digits(end) >= 2 {
                        end += 2;
                    }
                    end
                }
            }
        };
        Some((p, end))
    })
}

/// The fields read, JavaScript values (`None`: not set).
#[derive(Default)]
struct Fields {
    year: Option<f64>,
    month: Option<f64>,
    day: Option<f64>,
    /// `Do` sets the day as text, true even when zero.
    day_text: bool,
    hours: Option<f64>,
    minutes: Option<f64>,
    seconds: Option<f64>,
    millis: Option<f64>,
    week: Option<f64>,
    /// Minutes (west positive, as `getTimezoneOffset`).
    offset: Option<f64>,
    afternoon: Option<bool>,
}

/// JavaScript truthiness of a number field.
fn truthy(v: Option<f64>) -> bool {
    v.is_some_and(|v| v != 0.0)
}

/// `+text` of a match (digits, maybe signed).
fn number(text: &[u16]) -> f64 {
    String::from_utf16_lossy(text).parse().unwrap_or(f64::NAN)
}

/// Sets a token's field from its match; `None` where dayjs throws.
fn set(field: Field, text: &[u16], f: &mut Fields) -> Option<()> {
    let string = String::from_utf16_lossy(text);
    match field {
        Field::Afternoon { lower } => f.afternoon = Some(string == if lower { "pm" } else { "PM" }),
        Field::Quarter => f.month = Some(3.0 * (number(text) - 1.0) + 1.0),
        Field::Millis(scale) => f.millis = Some(scale * number(text)),
        Field::Seconds => f.seconds = Some(number(text)),
        Field::Minutes => f.minutes = Some(number(text)),
        Field::Hours => f.hours = Some(number(text)),
        Field::Day => {
            f.day = Some(number(text));
            f.day_text = false;
        }
        Field::DayOrdinal => {
            // The first digits, unless the text is an ordinal.
            let start = text.iter().position(|&c| is_digit(c))?;
            let len = text[start..].iter().take_while(|&&c| is_digit(c)).count();
            f.day = Some(number(&text[start..start + len]));
            f.day_text = true;
            if let Some(d) = (1..=31).find(|&d| ordinal(d) == string) {
                f.day = Some(d as f64);
            }
        }
        Field::Week => f.week = Some(number(text)),
        Field::Month => f.month = Some(number(text)),
        Field::MonthName { short } => {
            let i = MONTHS.iter().position(|m| if short { m[..3] == string } else { *m == string })? + 1;
            f.month = Some(if i == 12 { 12.0 } else { i as f64 });
        }
        Field::Year => f.year = Some(number(text)),
        Field::Year2 => {
            let v = number(text);
            f.year = Some(v + if v > 68.0 { 1900.0 } else { 2000.0 });
        }
        Field::Offset => {
            f.offset = Some(if string == "Z" {
                0.0
            } else {
                let hours = number(&text[1..3]);
                let minutes = if text.len() >= 5 { number(&text[text.len() - 2..]) } else { 0.0 };
                let total = 60.0 * hours + minutes;
                if total == 0.0 {
                    0.0
                } else if text[0] == u16::from(b'+') {
                    -total
                } else {
                    total
                }
            });
        }
    }
    Some(())
}

/// The days from 1970-01-01 to the first of a month (proleptic Gregorian;
/// `month` 0 to 11).
fn days_from_civil(year: i64, month: i64) -> i64 {
    let (y, m) = if month < 2 { (year - 1, month + 13) } else { (year, month + 1) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m - 3) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `Date.UTC(year, month, day, hours, minutes, seconds, ms)` as V8 computes
/// it (integral arguments; years 0 to 99 are 1900s); `None` for an invalid
/// date.
fn make_date(year: f64, month: f64, day: f64, hours: f64, minutes: f64, seconds: f64, ms: f64) -> Option<i64> {
    let year = if (0.0..=99.0).contains(&year) { 1900.0 + year } else { year };
    // V8's `MakeDay` limits.
    if !(-1_000_000.0..=1_000_000.0).contains(&year) || !(-10_000_000.0..=10_000_000.0).contains(&month) || !day.is_finite() {
        return None;
    }
    let (year, month) = (year as i64 + (month as i64).div_euclid(12), (month as i64).rem_euclid(12));
    let days = days_from_civil(year, month) as f64 + day - 1.0;
    let time = hours * 3.6e6 + minutes * 6e4 + seconds * 1e3 + ms;
    let t = days * MS_PER_DAY as f64 + time;
    (t.is_finite() && t.abs() <= 8.64e15).then_some(t as i64)
}

/// The time dayjs reads (`None`: an invalid date).
fn read(input: &[u16], format_text: &[u16], now: i64) -> Result<Option<i64>> {
    if has_localized(format_text) {
        return Ok(None);
    }
    let elements = elements(format_text);
    if elements.is_empty() {
        // `format.match(r)` is null.
        return Ok(None);
    }
    let mut rest = input.to_vec();
    let mut f = Fields::default();
    let mut at = 0;
    for element in elements {
        let (pattern, field) = match element {
            Element::Literal(len) => {
                at += len;
                continue;
            }
            Element::Token(p, field) => (p, field),
        };
        let from = at.min(rest.len());
        let Some((start, end)) = search(pattern, &rest[from..]) else {
            return Ok(None);
        };
        let matched = rest[from + start..from + end].to_vec();
        if set(field, &matched, &mut f).is_none() {
            return Ok(None);
        }
        let first = rest
            .windows(matched.len())
            .position(|w| w == matched)
            .expect("the match occurs in the input");
        rest.drain(first..first + matched.len());
    }
    if let Some(afternoon) = f.afternoon {
        match f.hours {
            Some(h) if afternoon && h < 12.0 => f.hours = Some(h + 12.0),
            Some(h) if !afternoon && h == 12.0 => f.hours = Some(0.0),
            _ => {}
        }
    }
    let now = calendar::fields(now)?;
    let day = if f.day_text || truthy(f.day) {
        f.day.unwrap_or(0.0)
    } else if truthy(f.year) || truthy(f.month) {
        1.0
    } else {
        now.day() as f64
    };
    let year = if truthy(f.year) { f.year.unwrap_or(0.0) } else { now.year() as f64 };
    let month = match f.month {
        _ if truthy(f.year) && !truthy(f.month) => 0.0,
        Some(m) if m > 0.0 => m - 1.0,
        _ => (now.month() - 1) as f64,
    };
    let value = |v: Option<f64>| v.filter(|&v| v != 0.0).unwrap_or(0.0);
    let (hours, minutes, seconds, millis) = (value(f.hours), value(f.minutes), value(f.seconds), value(f.millis));
    Ok(match f.offset {
        Some(offset) => make_date(year, month, day, hours, minutes, seconds, millis + 60.0 * offset * 1000.0),
        // `dayjs(date).week(w)`: weekOfYear is not loaded.
        None if truthy(f.week) => None,
        // The engine's local time is UTC.
        None => make_date(year, month, day, hours, minutes, seconds, millis),
    })
}

/// `dayjs(input, format, true)`: the time, `None` when invalid.
pub(super) fn parse(input: &str, format_text: &str, now: i64) -> Result<Option<i64>> {
    let t = if let "x" | "X" = format_text {
        // `new Date(Number(input) * unit)`; the round trip leaves integers.
        let scale = if format_text == "X" { 1000 } else { 1 };
        input
            .parse::<i64>()
            .ok()
            .and_then(|v| v.checked_mul(scale))
            .filter(|t| t.abs() <= 8_640_000_000_000_000)
    } else {
        let input: Vec<u16> = input.encode_utf16().collect();
        let format_text: Vec<u16> = format_text.encode_utf16().collect();
        read(&input, &format_text, now)?
    };
    let Some(t) = t else {
        return Ok(None);
    };
    Ok((format(t, format_text)? == input).then_some(t))
}

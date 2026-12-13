//! Mermaid's `dateFormat` syntax (the dayjs tokens): strict parsing of task
//! dates and formatting for `excludes`/`includes` and element ids.
//!
//! Tokens (dayjs's core, customParseFormat and advancedFormat, en locale):
//! `YYYY YY M MM MMM MMMM D DD Do H HH h hh m mm s ss SSS A a Z ZZ Q` parse
//! and format; `d dd ddd dddd k kk W WW GGGG X x` format, and a parse only
//! skips their text (the round trip of the strict parse checks it; `x` and
//! `X` alone are millisecond and second timestamps both ways). `[text]` is
//! literal text, other characters stand for themselves. `Y`, `S`, `SS` and
//! the localized `L`/`l` format as text and never parse (dayjs's strict
//! parse rejects them, so Mermaid falls back to `new Date`). The tokens of
//! plugins Mermaid does not load (`w`, `gggg`, `z`) and other run lengths of
//! token letters (`YYY`, `DDD`, …) fail explicitly.
use super::calendar::{self, MS_PER_HOUR, MS_PER_MINUTE, MS_PER_SECOND};
use anyhow::{Result, bail};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Year4,
    Year2,
    Month,
    Month2,
    MonthShort,
    MonthLong,
    Day,
    Day2,
    DayOrdinal,
    Weekday,
    WeekdayMin,
    WeekdayShort,
    WeekdayLong,
    Hour,
    Hour2,
    Hour12,
    Hour12Pad,
    Hour24,
    Hour24Pad,
    Minute,
    Minute2,
    Second,
    Second2,
    Millis,
    Lower,
    Upper,
    Offset,
    OffsetCompact,
    Quarter,
    IsoWeek,
    IsoWeek2,
    IsoYear,
    UnixSeconds,
    UnixMillis,
}

impl Token {
    /// Whether parsing reads a date field from this token (the others only
    /// skip their text).
    fn sets_field(self) -> bool {
        !matches!(
            self,
            Token::Weekday
                | Token::WeekdayMin
                | Token::WeekdayShort
                | Token::WeekdayLong
                | Token::Hour24
                | Token::Hour24Pad
                | Token::IsoWeek
                | Token::IsoWeek2
                | Token::IsoYear
                | Token::UnixSeconds
                | Token::UnixMillis
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Literal(String),
    Token(Token),
    /// Text in a format that no parse accepts.
    Unparsable(String),
}

/// The parts of a format.
fn tokenize(format: &str) -> Result<Vec<Part>> {
    let chars: Vec<char> = format.chars().collect();
    let mut parts = vec![];
    let mut literal = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '['
            && let Some(close) = chars[i + 1..].iter().position(|&x| x == ']')
            && close > 0
        {
            literal.extend(&chars[i + 1..i + 1 + close]);
            i += close + 2;
            continue;
        }
        let run = chars[i..].iter().take_while(|&&x| x == c).count();
        let pair = (c, chars.get(i + 1).copied());
        let (token, len) = match (c, run) {
            _ if pair == ('D', Some('o')) => (Token::DayOrdinal, 2),
            ('Y', 4) => (Token::Year4, 4),
            ('Y', 2) => (Token::Year2, 2),
            ('M', 1) => (Token::Month, 1),
            ('M', 2) => (Token::Month2, 2),
            ('M', 3) => (Token::MonthShort, 3),
            ('M', 4) => (Token::MonthLong, 4),
            ('D', 1) => (Token::Day, 1),
            ('D', 2) => (Token::Day2, 2),
            ('d', 1) => (Token::Weekday, 1),
            ('d', 2) => (Token::WeekdayMin, 2),
            ('d', 3) => (Token::WeekdayShort, 3),
            ('d', 4) => (Token::WeekdayLong, 4),
            ('H', 1) => (Token::Hour, 1),
            ('H', 2) => (Token::Hour2, 2),
            ('h', 1) => (Token::Hour12, 1),
            ('h', 2) => (Token::Hour12Pad, 2),
            ('k', 1) => (Token::Hour24, 1),
            ('k', 2) => (Token::Hour24Pad, 2),
            ('m', 1) => (Token::Minute, 1),
            ('m', 2) => (Token::Minute2, 2),
            ('s', 1) => (Token::Second, 1),
            ('s', 2) => (Token::Second2, 2),
            ('S', 3) => (Token::Millis, 3),
            ('a', 1) => (Token::Lower, 1),
            ('A', 1) => (Token::Upper, 1),
            ('Z', 1) => (Token::Offset, 1),
            ('Z', 2) => (Token::OffsetCompact, 2),
            ('Q', 1) => (Token::Quarter, 1),
            ('W', 1) => (Token::IsoWeek, 1),
            ('W', 2) => (Token::IsoWeek2, 2),
            ('G', 4) => (Token::IsoYear, 4),
            ('X', 1) => (Token::UnixSeconds, 1),
            ('x', 1) => (Token::UnixMillis, 1),
            ('Y', 1) | ('S', 1 | 2) | ('L' | 'l', _) => {
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                parts.push(Part::Unparsable(chars[i..i + run].iter().collect()));
                i += run;
                continue;
            }
            ('Y' | 'M' | 'D' | 'd' | 'H' | 'h' | 'k' | 'm' | 's' | 'S' | 'a' | 'A' | 'Z' | 'Q' | 'W' | 'G' | 'X' | 'x' | 'w' | 'g' | 'z', _) => {
                let text: String = chars[i..i + run].iter().collect();
                bail!("the gantt date format token {text:?} is not supported")
            }
            _ => {
                literal.push(c);
                i += 1;
                continue;
            }
        };
        if !literal.is_empty() {
            parts.push(Part::Literal(std::mem::take(&mut literal)));
        }
        parts.push(Part::Token(token));
        i += len;
    }
    if !literal.is_empty() {
        parts.push(Part::Literal(literal));
    }
    Ok(parts)
}

/// A format and its parts.
type Remembered = (Box<str>, Rc<[Part]>);

/// [`tokenize`] remembered per format: a render formats and parses many
/// dates in a handful of formats. Failures are not remembered.
fn parts(format: &str) -> Result<Rc<[Part]>> {
    /// The formats remembered; more replace the oldest.
    const KEEP: usize = 16;
    thread_local! {
        static PARTS: RefCell<Vec<Remembered>> = const { RefCell::new(Vec::new()) };
    }
    if let Some(hit) = PARTS.with_borrow(|m| m.iter().find(|e| &*e.0 == format).map(|e| Rc::clone(&e.1))) {
        return Ok(hit);
    }
    let parts: Rc<[Part]> = tokenize(format)?.into();
    PARTS.with_borrow_mut(|m| {
        if m.len() == KEEP {
            m.remove(0);
        }
        m.push((format.into(), Rc::clone(&parts)));
    });
    Ok(parts)
}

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

/// `value` left-padded with zeros to `width` characters.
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

/// `t` in `format` (an empty format is `YYYY-MM-DDTHH:mm:ssZ`).
pub(super) fn format(t: i64, format: &str) -> Result<String> {
    let format = if format.is_empty() { "YYYY-MM-DDTHH:mm:ssZ" } else { format };
    let f = calendar::fields(t)?;
    let (year, month, day, hour) = (f.year(), f.month(), f.day(), f.hour);
    let weekday = f.weekday() as usize;
    let (iso_year, iso_week, _) = f.date.to_iso_week_date();
    let h12 = match hour % 12 {
        0 => 12,
        h => h,
    };
    let mut out = String::new();
    for part in parts(format)?.iter() {
        let token = match part {
            Part::Literal(l) | Part::Unparsable(l) => {
                out.push_str(l);
                continue;
            }
            Part::Token(t) => *t,
        };
        let text = match token {
            Token::Year4 => pad(year, 4),
            Token::Year2 => pad(year.rem_euclid(100), 2),
            Token::Month => month.to_string(),
            Token::Month2 => pad(month, 2),
            Token::MonthShort => MONTHS[month as usize - 1][..3].to_owned(),
            Token::MonthLong => MONTHS[month as usize - 1].to_owned(),
            Token::Day => day.to_string(),
            Token::Day2 => pad(day, 2),
            Token::DayOrdinal => ordinal(day),
            Token::Weekday => weekday.to_string(),
            Token::WeekdayMin => WEEKDAYS[weekday][..2].to_owned(),
            Token::WeekdayShort => WEEKDAYS[weekday][..3].to_owned(),
            Token::WeekdayLong => WEEKDAYS[weekday].to_owned(),
            Token::Hour => hour.to_string(),
            Token::Hour2 => pad(hour, 2),
            Token::Hour12 => h12.to_string(),
            Token::Hour12Pad => pad(h12, 2),
            Token::Hour24 => if hour == 0 { 24 } else { hour }.to_string(),
            Token::Hour24Pad => pad(if hour == 0 { 24 } else { hour }, 2),
            Token::Minute => f.minute.to_string(),
            Token::Minute2 => pad(f.minute, 2),
            Token::Second => f.second.to_string(),
            Token::Second2 => pad(f.second, 2),
            Token::Millis => pad(f.millis, 3),
            Token::Lower => if hour < 12 { "am" } else { "pm" }.to_owned(),
            Token::Upper => if hour < 12 { "AM" } else { "PM" }.to_owned(),
            Token::Offset => "+00:00".to_owned(),
            Token::OffsetCompact => "+0000".to_owned(),
            Token::Quarter => ((month + 2) / 3).to_string(),
            Token::IsoWeek => iso_week.to_string(),
            Token::IsoWeek2 => pad(i64::from(iso_week), 2),
            Token::IsoYear => pad(i64::from(iso_year), 4),
            Token::UnixSeconds => t.div_euclid(1000).to_string(),
            Token::UnixMillis => t.to_string(),
        };
        out.push_str(&text);
    }
    Ok(out)
}

/// The fields a strict parse read.
#[derive(Default)]
struct Fields {
    year: Option<i64>,
    month: Option<i64>,
    day: Option<i64>,
    hours: Option<i64>,
    minutes: i64,
    seconds: i64,
    millis: i64,
    /// The input's UTC offset in milliseconds.
    offset: Option<i64>,
    afternoon: Option<bool>,
}

struct Input<'a> {
    chars: &'a [char],
    i: usize,
    /// Fixed-width numbers may be shorter.
    lenient: bool,
}

impl Input<'_> {
    /// `min` to `max` ASCII digits.
    fn digits(&mut self, min: usize, max: usize) -> Option<i64> {
        let min = if self.lenient { 1 } else { min };
        let n = self.chars[self.i..].iter().take(max).take_while(|c| c.is_ascii_digit()).count();
        if n < min {
            return None;
        }
        let v = self.chars[self.i..self.i + n].iter().fold(0, |v, c| v * 10 + i64::from(*c as u8 - b'0'));
        self.i += n;
        Some(v)
    }

    /// A word: digits, then characters other than separators and digits
    /// (dayjs's `\d*[^-_:/,()\s\d]+`).
    fn word(&mut self) -> Option<String> {
        let rest = &self.chars[self.i..];
        let d = rest.iter().take_while(|c| c.is_ascii_digit()).count();
        let w = rest[d..]
            .iter()
            .take_while(|&&c| !("-_:/,()".contains(c) || c.is_whitespace() || c.is_ascii_digit()))
            .count();
        (w > 0).then(|| {
            self.i += d + w;
            rest[..d + w].iter().collect()
        })
    }

    fn eat(&mut self, c: char) -> bool {
        let ok = self.chars.get(self.i) == Some(&c);
        self.i += usize::from(ok);
        ok
    }
}

/// Reads one token at the input's position; `None` when it does not match.
fn read(token: Token, s: &mut Input, f: &mut Fields) -> Option<()> {
    match token {
        Token::Year4 => f.year = Some(s.digits(4, 4)?),
        Token::Year2 => {
            let v = s.digits(2, 2)?;
            f.year = Some(v + if v > 68 { 1900 } else { 2000 });
        }
        Token::Month | Token::Month2 => f.month = Some(s.digits(if token == Token::Month { 1 } else { 2 }, 2)?),
        Token::MonthShort | Token::MonthLong => {
            let w = s.word()?;
            let i = MONTHS
                .iter()
                .position(|m| if token == Token::MonthShort { m[..3] == w } else { *m == w })?;
            f.month = Some(i as i64 + 1);
        }
        Token::Day | Token::Day2 => f.day = Some(s.digits(if token == Token::Day { 1 } else { 2 }, 2)?),
        Token::DayOrdinal => {
            let w = s.word()?;
            let d = (1..=31).find(|&d| ordinal(d) == w)?;
            f.day = Some(d);
        }
        Token::Hour | Token::Hour2 | Token::Hour12 | Token::Hour12Pad => f.hours = Some(s.digits(1, 2)?),
        Token::Minute | Token::Minute2 => f.minutes = s.digits(1, 2)?,
        Token::Second | Token::Second2 => f.seconds = s.digits(1, 2)?,
        Token::Millis => f.millis = s.digits(3, 3)?,
        Token::Lower | Token::Upper => {
            let w = s.word()?;
            f.afternoon = Some(w == if token == Token::Upper { "PM" } else { "pm" });
        }
        Token::Offset | Token::OffsetCompact => {
            if s.eat('Z') {
                f.offset = Some(0);
            } else {
                let sign = if s.eat('+') {
                    1
                } else if s.eat('-') {
                    -1
                } else {
                    return None;
                };
                let h = s.digits(2, 2)?;
                s.eat(':');
                let m = s.digits(2, 2).unwrap_or(0);
                f.offset = Some(sign * (h * MS_PER_HOUR + m * MS_PER_MINUTE));
            }
        }
        Token::Quarter => f.month = Some(3 * (s.digits(1, 1)? - 1) + 1),
        Token::Weekday => _ = s.digits(1, 1)?,
        Token::WeekdayMin | Token::WeekdayShort | Token::WeekdayLong => _ = s.word()?,
        Token::Hour24 | Token::Hour24Pad | Token::IsoWeek | Token::IsoWeek2 => _ = s.digits(1, 2)?,
        Token::IsoYear => _ = s.digits(4, 4)?,
        Token::UnixSeconds | Token::UnixMillis => _ = s.digits(1, 18)?,
    }
    Some(())
}

/// `dayjs(input, format, true)`: the time of `input` in `format`, `None`
/// when it does not match strictly (the date must format back to the
/// input). Fields the format lacks come from `now` as in dayjs: the
/// current year, month and day unless a larger unit is given (then the
/// first), midnight.
pub(super) fn parse_strict(input: &str, format_text: &str, now: i64) -> Result<Option<i64>> {
    parse(input, format_text, now, true)
}

/// [`parse_strict`] without the check that the date formats back to the
/// input, fixed-width numbers also shorter (`0` for `ss`, `2024-1-5` for
/// `YYYY-MM-DD`). Mermaid hands such
/// dates to `new Date(text)`; the engine reads them in the `dateFormat`
/// instead.
pub(super) fn parse_lenient(input: &str, format_text: &str, now: i64) -> Result<Option<i64>> {
    parse(input, format_text, now, false)
}

fn parse(input: &str, format_text: &str, now: i64, strict: bool) -> Result<Option<i64>> {
    if let "x" | "X" = format_text {
        let Ok(v) = input.parse::<i64>() else {
            return Ok(None);
        };
        let t = if format_text == "X" { v.checked_mul(1000) } else { Some(v) };
        let Some(t) = t else {
            return Ok(None);
        };
        calendar::fields(t)?;
        return Ok((!strict || format(t, format_text)? == input).then_some(t));
    }
    let parts = parts(format_text)?;
    let reads_field = parts.iter().any(|p| matches!(p, Part::Token(t) if t.sets_field()));
    if !reads_field || parts.iter().any(|p| matches!(p, Part::Unparsable(_))) {
        return Ok(None);
    }
    let chars: Vec<char> = input.chars().collect();
    let mut s = Input {
        chars: &chars,
        i: 0,
        lenient: !strict,
    };
    let mut f = Fields::default();
    for part in parts.iter() {
        let ok = match part {
            Part::Literal(l) => l.chars().all(|c| s.eat(c)),
            Part::Token(t) => read(*t, &mut s, &mut f).is_some(),
            Part::Unparsable(_) => false,
        };
        if !ok {
            return Ok(None);
        }
    }
    if s.i != chars.len() {
        return Ok(None);
    }
    // `correctHours`.
    if let (Some(afternoon), Some(h)) = (f.afternoon, f.hours) {
        if afternoon && h < 12 {
            f.hours = Some(h + 12);
        } else if !afternoon && h == 12 {
            f.hours = Some(0);
        }
    }
    let now = calendar::fields(now)?;
    let year = f.year.unwrap_or(now.year());
    let month = match (f.year, f.month) {
        (_, Some(m)) => m,
        (Some(_), None) => 1,
        (None, None) => now.month(),
    };
    let day = match f.day {
        Some(d) => d,
        None if f.year.is_some() || f.month.is_some() => 1,
        None => now.day(),
    };
    let hours = f.hours.unwrap_or(0);
    if hours > 23 || f.minutes > 59 || f.seconds > 59 {
        return Ok(None);
    }
    let ms = hours * MS_PER_HOUR + f.minutes * MS_PER_MINUTE + f.seconds * MS_PER_SECOND + f.millis;
    let Some(t) = calendar::from_fields(year, month, day, ms) else {
        return Ok(None);
    };
    let t = t - f.offset.unwrap_or(0);
    calendar::fields(t)?;
    Ok((!strict || format(t, format_text)? == input).then_some(t))
}

#[cfg(test)]
mod tests;

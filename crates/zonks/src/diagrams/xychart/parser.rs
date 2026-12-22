//! The XY chart grammar (`xychart.jison`): its lexer rules in order with
//! the lexer states (axis and plot data are inclusive states that add the
//! number and bracket rules), and its statements.
//!
//! ```text
//! start: (eol | "xychart" ("vertical" | "horizontal")?)* statement* $end
//! statement: (title text | "x-axis" xAxis | "y-axis" yAxis
//!          | ("line" | "bar") text? "[" point ("," point)* "]"
//!          | "accTitle:" TEXT | "accDescr:" TEXT | "accDescr{" TEXT "}") eol*
//! xAxis: text ("[" text ("," text)* "]" | NUMBER "-->" NUMBER)? | the data alone
//! yAxis: text (NUMBER "-->" NUMBER)? | NUMBER "-->" NUMBER
//! eol: NEWLINE | ";" | EOF
//! ```
//!
//! White space is skipped (a run starting with a blank swallows its line
//! breaks). A text outside quotes joins its tokens with one space where
//! blanks lay between them (Mermaid 13, #683; 12.4.1 joined them with
//! none), so `title Sales Report` reads `Sales Report`.
use super::db::{Text, XyDb};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, line_len, run, spaces_len, word};
use crate::parse::lines::keyword;
use crate::parse::{failure_at, js_space};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Newline,
    Title,
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultiline,
    XyChart,
    Orientation,
    XAxis,
    YAxis,
    BracketOpen,
    Arrow,
    Line,
    Bar,
    Number,
    BracketClose,
    Str,
    Alpha,
    Colon,
    Plus,
    Comma,
    Equals,
    Mult,
    Brkt,
    Underscore,
    Dot,
    Amp,
    Minus,
    Num,
    Semi,
    /// The `<<EOF>>` rule's token.
    Eof,
    /// `$end`.
    End,
}

impl K {
    fn eol(self) -> bool {
        matches!(self, K::Newline | K::Semi | K::Eof)
    }

    /// `alphaNumToken`.
    fn alpha_num(self) -> bool {
        matches!(
            self,
            K::Amp | K::Num | K::Alpha | K::Plus | K::Equals | K::Mult | K::Dot | K::Brkt | K::Minus | K::Underscore
        )
    }

    fn text_start(self) -> bool {
        self.alpha_num() || self == K::Str
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    String,
    /// The inclusive states.
    AxisData,
    AxisBandData,
    Data,
    DataInner,
}

/// The `md_string` rules as jison read them: one literal (popping the
/// state) instead of three rules.
const MD_STRING_LITERAL: &str = concat!(
    "`)                                    { this.pushState(md_string); }\n",
    "<md_string>(?:(?!`\").)+                  { return MD_STR; }\n",
    "<md_string>(?:`"
);

/// `[+-]?(?:\d+(?:\.\d+)?|\.\d+)`: a number's length.
fn number(rest: &str) -> Option<usize> {
    let sign = usize::from(rest.starts_with(['+', '-']));
    let digits = |s: &str| run(s, |c| c.is_ascii_digit());
    let body = &rest[sign..];
    let whole = digits(body);
    let fraction = |at: usize| body[at..].strip_prefix('.').map(digits).filter(|&d| d > 0).map_or(0, |d| d + 1);
    let len = if whole > 0 { whole + fraction(whole) } else { fraction(0) };
    (len > 0).then_some(sign + len)
}

/// `kw\s*` followed by `sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    if !keyword(rest, kw) {
        return None;
    }
    let at = kw.len() + spaces_len(&rest[kw.len()..]);
    rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
}

/// `\r?\n`.
fn line_break(rest: &str) -> Option<usize> {
    if rest.starts_with('\n') {
        Some(1)
    } else {
        rest.starts_with("\r\n").then_some(2)
    }
}

fn rules<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    let state = lx.state();
    match state {
        Some(S::AccTitle | S::AccDescr) => {
            lx.pop();
            let kind = if state == Some(S::AccTitle) {
                K::AccTitleValue
            } else {
                K::AccDescrValue
            };
            return Some((line_len(rest), Some(kind)));
        }
        Some(S::AccDescrMultiline) => {
            if rest.starts_with('}') {
                lx.pop();
                return Some((1, None));
            }
            let len = rest.find('}').unwrap_or(rest.len());
            return Some((len, Some(K::AccDescrMultiline)));
        }
        Some(S::String) => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, None));
            }
            return Some((rest.find('"').unwrap_or(rest.len()), Some(K::Str)));
        }
        _ => {}
    }
    let Some(first) = rest.chars().next() else {
        return Some((0, Some(K::Eof)));
    };
    if let Some(tail) = rest.strip_prefix("%%")
        && !tail.starts_with('{')
    {
        return Some((line_len(rest), None));
    }
    // `[^\}]%%[^\n]*`: one UTF-16 unit before the comment.
    let after = &rest[first.len_utf8()..];
    if first != '}' && first.len_utf16() == 1 && after.starts_with("%%") {
        let start = first.len_utf8() + 2;
        return Some((start + line_len(&rest[start..]), None));
    }
    if matches!(state, Some(S::AxisData | S::Data))
        && let Some(len) = line_break(rest)
    {
        lx.pop();
        return Some((len, Some(K::Newline)));
    }
    if matches!(first, '\n' | '\r') {
        return Some((run(rest, |c| matches!(c, '\n' | '\r')), Some(K::Newline)));
    }
    if rest.starts_with("%%") {
        return Some((line_len(rest), None));
    }
    if word(rest, "title") {
        return Some((5, Some(K::Title)));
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
    for kw in ["xychart-beta", "xychart"] {
        if word(rest, kw) {
            return Some((kw.len(), Some(K::XyChart)));
        }
    }
    for kw in ["vertical", "horizontal"] {
        if keyword(rest, kw) {
            return Some((kw.len(), Some(K::Orientation)));
        }
    }
    for (kw, kind) in [("x-axis", K::XAxis), ("y-axis", K::YAxis)] {
        if word(rest, kw) {
            lx.begin(S::AxisData);
            return Some((6, Some(kind)));
        }
    }
    if state == Some(S::AxisData) {
        if first == '[' {
            lx.begin(S::AxisBandData);
            return Some((1, Some(K::BracketOpen)));
        }
        if rest.starts_with("-->") {
            return Some((3, Some(K::Arrow)));
        }
    }
    for (kw, kind) in [("line", K::Line), ("bar", K::Bar)] {
        if word(rest, kw) {
            lx.begin(S::Data);
            return Some((kw.len(), Some(kind)));
        }
    }
    if state == Some(S::Data) && first == '[' {
        lx.begin(S::DataInner);
        return Some((1, Some(K::BracketOpen)));
    }
    if matches!(state, Some(S::AxisData | S::DataInner))
        && let Some(len) = number(rest)
    {
        return Some((len, Some(K::Number)));
    }
    if matches!(state, Some(S::DataInner | S::AxisBandData)) && first == ']' {
        lx.pop();
        return Some((1, Some(K::BracketClose)));
    }
    if keyword(rest, MD_STRING_LITERAL) {
        lx.pop();
        return Some((MD_STRING_LITERAL.len(), None));
    }
    if first == '"' {
        lx.begin(S::String);
        return Some((1, None));
    }
    if first.is_ascii_alphabetic() {
        return Some((run(rest, |c| c.is_ascii_alphabetic()), Some(K::Alpha)));
    }
    if first.is_ascii_digit() {
        return Some((run(rest, |c| c.is_ascii_digit()), Some(K::Num)));
    }
    if js_space(first) {
        return Some((spaces_len(rest), None));
    }
    let kind = match first {
        '[' => K::BracketOpen,
        ']' => K::BracketClose,
        ':' => K::Colon,
        '+' => K::Plus,
        ',' => K::Comma,
        '=' => K::Equals,
        '*' => K::Mult,
        '#' => K::Brkt,
        '_' => K::Underscore,
        '.' => K::Dot,
        '&' => K::Amp,
        '-' => K::Minus,
        ';' => K::Semi,
        _ => return None,
    };
    Some((1, Some(kind)))
}

type P<'a> = Tokens<'a, S, K>;

fn expect<'a>(p: &mut P<'a>, kind: K, what: &str) -> Result<Token<'a, K>, ParseFailure> {
    let t = p.bump()?;
    if t.kind == kind { Ok(t) } else { Err(p.expected(&t, what)) }
}

/// `text`: a string, or `alphaNumToken`s joined with one space where
/// blanks lay between two of them (a line break after a blank is one of
/// the blanks).
fn text(p: &mut P<'_>) -> Result<Text, ParseFailure> {
    let t = p.bump()?;
    if !t.kind.text_start() {
        return Err(p.expected(&t, "a text"));
    }
    let mut out = t.text.to_owned();
    if t.kind != K::Str {
        let mut end = t.at + t.text.len();
        while p.peek()?.kind.alpha_num() {
            let next = p.bump()?;
            if p.text()[end..next.at].starts_with(js_space) {
                out.push(' ');
            }
            out.push_str(next.text);
            end = next.at + next.text.len();
        }
    }
    Ok(Text { text: out })
}

/// JavaScript `Number(text)` of a `NUMBER_WITH_DECIMAL` token.
fn value(p: &P<'_>, t: &Token<'_, K>) -> Result<f64, ParseFailure> {
    t.text.parse().map_err(|_| p.expected(t, "a number"))
}

/// `NUMBER_WITH_DECIMAL ARROW_DELIMITER NUMBER_WITH_DECIMAL`.
fn range(p: &mut P<'_>) -> Result<(f64, f64), ParseFailure> {
    let min = expect(p, K::Number, "a number")?;
    expect(p, K::Arrow, "`-->`")?;
    let max = expect(p, K::Number, "a number")?;
    Ok((value(p, &min)?, value(p, &max)?))
}

fn empty() -> Text {
    Text { text: String::new() }
}

/// `parseXAxis`.
fn x_axis(p: &mut P<'_>, db: &mut XyDb, db_error: impl Fn(String) -> ParseFailure) -> Result<(), ParseFailure> {
    let title = if p.peek()?.kind.text_start() { Some(text(p)?) } else { None };
    match p.peek()?.kind {
        K::BracketOpen => {
            p.bump()?;
            let mut categories = vec![text(p)?];
            while p.peek()?.kind == K::Comma {
                p.bump()?;
                categories.push(text(p)?);
            }
            expect(p, K::BracketClose, "`,` or `]`")?;
            db.set_x_axis_band(&categories).map_err(&db_error)?;
        }
        K::Number => {
            let (min, max) = range(p)?;
            db.set_x_axis_range(min, max);
        }
        _ if title.is_some() => {}
        _ => {
            let t = p.bump()?;
            return Err(p.expected(&t, "an axis title or data"));
        }
    }
    db.set_x_axis_title(&title.unwrap_or_else(empty)).map_err(&db_error)
}

/// `parseYAxis`.
fn y_axis(p: &mut P<'_>, db: &mut XyDb, db_error: impl Fn(String) -> ParseFailure) -> Result<(), ParseFailure> {
    let title = if p.peek()?.kind.text_start() { Some(text(p)?) } else { None };
    if p.peek()?.kind == K::Number || title.is_none() {
        let (min, max) = range(p)?;
        db.set_y_axis_range(min, max);
    }
    db.set_y_axis_title(&title.unwrap_or_else(empty)).map_err(&db_error)
}

/// `plotData`: `[value "label"?, …]`.
fn plot_data(p: &mut P<'_>) -> Result<Vec<(f64, String)>, ParseFailure> {
    expect(p, K::BracketOpen, "`[`")?;
    let mut points = vec![];
    loop {
        let n = expect(p, K::Number, "a number")?;
        let label = if p.peek()?.kind == K::Str {
            p.bump()?.text.to_owned()
        } else {
            String::new()
        };
        points.push((value(p, &n)?, label));
        let t = p.bump()?;
        match t.kind {
            K::Comma => {}
            K::BracketClose => return Ok(points),
            _ => return Err(p.expected(&t, "`,` or `]`")),
        }
    }
}

fn statement(p: &mut P<'_>, db: &mut XyDb) -> Result<(), ParseFailure> {
    let t = p.bump()?;
    let db_error = |m: String| failure_at(t.at, m);
    let trim = |s: &str| s.trim_matches(js_space).to_owned();
    match t.kind {
        K::Title => {
            let title = text(p)?;
            db.set_diagram_title(&trim(&title.text)).map_err(db_error)
        }
        K::XAxis => x_axis(p, db, db_error),
        K::YAxis => y_axis(p, db, db_error),
        K::Line | K::Bar => {
            let title = if p.peek()?.kind.text_start() { text(p)? } else { empty() };
            let data = plot_data(p)?;
            if t.kind == K::Line {
                db.set_line_data(&title, &data)
            } else {
                db.set_bar_data(&title, &data)
            }
            .map_err(db_error)
        }
        K::AccTitle => {
            let v = expect(p, K::AccTitleValue, "an accessible title")?;
            db.set_acc_title(&trim(v.text)).map_err(db_error)
        }
        K::AccDescr => {
            let v = expect(p, K::AccDescrValue, "an accessible description")?;
            db.set_acc_description(&trim(v.text)).map_err(db_error)
        }
        K::AccDescrMultiline => db.set_acc_description(&trim(t.text)).map_err(db_error),
        _ => Err(p.expected(&t, "a statement")),
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut XyDb) -> Result<(), ParseFailure> {
    let mut p = Tokens::new(input, rules, K::End, "XY chart");
    loop {
        match p.peek()?.kind {
            k if k.eol() => {}
            K::XyChart => {
                p.bump()?;
                if p.peek()?.kind == K::Orientation {
                    db.set_orientation(p.bump()?.text);
                }
                continue;
            }
            _ => break,
        }
        p.bump()?;
    }
    while p.peek()?.kind != K::End {
        statement(&mut p, db)?;
        while p.peek()?.kind.eol() {
            p.bump()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

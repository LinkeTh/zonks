//! The radar grammar (`radar.langium`) and `radarDb`:
//!
//! ```text
//! Radar: NEWLINE* ("radar-beta" | "radar-beta:" | ("radar-beta" | "radar") ":"?) NEWLINE*
//!        (TitleAndAccessibilities | "axis" Axis ("," Axis)* | "curve" Curve ("," Curve)*
//!         | Option ("," Option)* | NEWLINE)*
//! Axis: ID ("[" STRING "]")?
//! Curve: ID ("[" STRING "]")? "{" Entries "}"
//! Entries: NEWLINE* Entry ("," NEWLINE* Entry)* NEWLINE*   (all NUMBER, or all ID ":"? NUMBER)
//! Option: "showLegend" BOOLEAN | ("ticks" | "max" | "min") NUMBER | "graticule" ("circle" | "polygon")
//! ```
//!
//! The lexer applies the tokens in Langium's order (keywords give way to a
//! longer `ID`), so `axis circleX` is `circle` and `X`, as in Mermaid.
//! Mermaid 13 also takes a bare `radar` (followed by a blank, `:`, `%%` or
//! the end) as the header, only before any other token (D946).
use crate::diagnostics::ParseFailure;
use crate::diagrams::label::{LabelText, Reader};
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::{convert_string, failure_at, found, keyword_end, string_len};
use anyhow::{Result, bail, ensure};
use serde::Serialize;
use serde_json::Value;

/// `MAX_TICKS`.
const MAX_TICKS: f64 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Header,
    HeaderColon,
    /// `showLegend`, `graticule`, `curve`, `ticks`, `axis`, `max`, `min`.
    Keyword(&'static str),
    Punct(char),
    Graticule,
    Boolean,
    Common(common::Kind),
    Number,
    String,
    Id,
    Newline,
}

#[derive(Debug)]
struct Token<'a> {
    kind: Kind,
    text: &'a str,
    at: usize,
}

const KEYWORDS: [&str; 7] = ["showLegend", "graticule", "curve", "ticks", "axis", "max", "min"];

/// `ID`: `[\w]([-\w]*\w)?`.
fn id_len(rest: &str) -> usize {
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let b = rest.as_bytes();
    if !b.first().is_some_and(|&c| word(c)) {
        return 0;
    }
    let run = b.iter().take_while(|&&c| word(c) || c == b'-').count();
    // The match ends on a word character.
    (1..=run).rev().find(|&n| word(b[n - 1])).unwrap_or(1)
}

/// `NUMBER`: `[0-9]+\.[0-9]+(?!\.)` or `0|[1-9][0-9]*(?!\.)`.
fn number_len(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let int = digits(0);
    if int == 0 {
        return None;
    }
    if b.get(int) == Some(&b'.') {
        let frac = digits(int + 1);
        let end = int + 1 + frac;
        match (frac, b.get(end)) {
            (0, _) | (1, Some(b'.')) => {}
            (_, Some(b'.')) => return Some(end - 1),
            _ => return Some(end),
        }
    }
    if b[0] == b'0' {
        return Some(1);
    }
    if b.get(int) != Some(&b'.') {
        Some(int)
    } else {
        (int >= 2).then_some(int - 1)
    }
}

/// The tokens of the input (hidden ones dropped).
fn lex(input: &str) -> Result<Vec<Token<'_>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        let id = id_len(rest);
        let (kind, len) = if rest.starts_with("radar-beta:") {
            (Kind::HeaderColon, 11)
        } else if rest.starts_with("radar-beta") && keyword_end(&rest[10..]) && id <= 10 {
            (Kind::Header, 10)
        } else if out.iter().all(|t: &Token<'_>| t.kind == Kind::Newline)
            && let Some(after) = rest.strip_prefix("radar")
            && (after.starts_with(':') || keyword_end(after))
        {
            (Kind::Header, 5)
        } else if let Some(kw) = KEYWORDS.into_iter().find(|kw| rest.starts_with(kw) && id <= kw.len()) {
            (Kind::Keyword(kw), kw.len())
        } else if let Some(c) = rest.chars().next().filter(|c| ":,[]{}".contains(*c)) {
            (Kind::Punct(c), 1)
        } else if let Some(w) = ["circle", "polygon"].into_iter().find(|w| rest.starts_with(w)) {
            (Kind::Graticule, w.len())
        } else if let Some(w) = ["true", "false"].into_iter().find(|w| rest.starts_with(w)) {
            (Kind::Boolean, w.len())
        } else if let Some((k, len)) = common::token(rest) {
            (Kind::Common(k), len)
        } else if let Some(len) = number_len(rest) {
            (Kind::Number, len)
        } else if let Some(len) = string_len(rest) {
            (Kind::String, len)
        } else if id > 0 {
            (Kind::Id, id)
        } else if rest.starts_with('\n') {
            (Kind::Newline, 1)
        } else if rest.starts_with("\r\n") {
            (Kind::Newline, 2)
        } else {
            let mut s = crate::parse::Scanner::new(rest);
            s.skip_hidden();
            if s.pos == 0 {
                return Err(failure_at(at, format!("unexpected {} in a radar chart", found(rest))));
            }
            at += s.pos;
            continue;
        };
        out.push(Token {
            kind,
            text: &rest[..len],
            at,
        });
        at += len;
    }
    Ok(out)
}

#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Axis {
    pub(crate) name: String,
    pub(crate) label: LabelText,
}

#[derive(Debug, Serialize)]
pub(crate) struct Curve {
    pub(crate) name: String,
    pub(crate) label: LabelText,
    pub(crate) entries: Vec<f64>,
}

/// `RadarOptions`.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct Options {
    pub(crate) show_legend: bool,
    pub(crate) ticks: f64,
    pub(crate) max: Option<f64>,
    pub(crate) min: f64,
    pub(crate) graticule: String,
}

/// `radarDb` after the parse.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Db {
    #[cfg_attr(test, serde(flatten))]
    pub(crate) common: CommonDb,
    pub(crate) axes: Vec<Axis>,
    pub(crate) curves: Vec<Curve>,
    pub(crate) options: Options,
}

/// An entry as written: a value, or an axis name and a value.
#[derive(Debug)]
enum Entry {
    Value(f64),
    Axis(String, f64),
}

#[derive(Debug)]
struct AstCurve {
    name: String,
    label: Option<String>,
    entries: Vec<Entry>,
}

#[derive(Debug, Default)]
pub(crate) struct Ast {
    common: Statements,
    axes: Vec<(String, Option<String>)>,
    curves: Vec<AstCurve>,
    /// `(name, value)`.
    options: Vec<(&'static str, Value)>,
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    i: usize,
    end: usize,
    input: &'a str,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<Kind> {
        self.tokens.get(self.i).map(|t| t.kind)
    }

    fn bump(&mut self) -> &Token<'a> {
        self.i += 1;
        &self.tokens[self.i - 1]
    }

    fn eat(&mut self, kind: Kind) -> bool {
        if self.peek() == Some(kind) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn newlines(&mut self) {
        while self.eat(Kind::Newline) {}
    }

    fn expected(&self, what: &str) -> ParseFailure {
        let at = self.tokens.get(self.i).map_or(self.end, |t| t.at);
        failure_at(at, format!("expected {what}, found {}", found(&self.input[at..])))
    }

    fn expect(&mut self, kind: Kind, what: &str) -> Result<&Token<'a>, ParseFailure> {
        if self.peek() == Some(kind) {
            Ok(self.bump())
        } else {
            Err(self.expected(what))
        }
    }

    fn number(&mut self) -> Result<f64, ParseFailure> {
        let t = self.expect(Kind::Number, "a number")?;
        let (text, at) = (t.text, t.at);
        text.parse().map_err(|_| failure_at(at, format!("invalid number {text}")))
    }

    fn label(&mut self) -> Result<Option<String>, ParseFailure> {
        if !self.eat(Kind::Punct('[')) {
            return Ok(None);
        }
        let text = self.expect(Kind::String, "a quoted label")?.text;
        let label = convert_string(text);
        self.expect(Kind::Punct(']'), "`]`")?;
        Ok(Some(label))
    }

    fn entries(&mut self) -> Result<Vec<Entry>, ParseFailure> {
        self.newlines();
        let detailed = match self.peek() {
            Some(Kind::Number) => false,
            Some(Kind::Id) => true,
            _ => return Err(self.expected("a curve entry (a number or `axis: number`)")),
        };
        let mut entries = vec![];
        loop {
            if detailed {
                let axis = self.expect(Kind::Id, "an axis name")?.text.to_owned();
                self.eat(Kind::Punct(':'));
                entries.push(Entry::Axis(axis, self.number()?));
            } else {
                entries.push(Entry::Value(self.number()?));
            }
            if !self.eat(Kind::Punct(',')) {
                break;
            }
            self.newlines();
        }
        self.newlines();
        Ok(entries)
    }

    fn option(&mut self, name: &'static str) -> Result<(&'static str, Value), ParseFailure> {
        let value = match name {
            "showLegend" => Value::Bool(self.expect(Kind::Boolean, "`true` or `false`")?.text == "true"),
            "graticule" => Value::from(self.expect(Kind::Graticule, "`circle` or `polygon`")?.text),
            _ => Value::from(self.number()?),
        };
        Ok((name, value))
    }

    fn eol(&mut self) -> bool {
        if self.i == self.tokens.len() {
            return true;
        }
        let newline = self.eat(Kind::Newline);
        self.newlines();
        newline
    }
}

/// Parses the parser input.
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut p = Parser {
        tokens: lex(input)?,
        i: 0,
        end: input.len(),
        input,
    };
    let mut ast = Ast::default();
    p.newlines();
    match p.peek() {
        Some(Kind::HeaderColon) => p.i += 1,
        Some(Kind::Header) => {
            p.i += 1;
            p.eat(Kind::Punct(':'));
        }
        _ => return Err(p.expected("`radar` or `radar-beta`")),
    }
    p.newlines();
    while let Some(kind) = p.peek() {
        match kind {
            Kind::Newline => p.i += 1,
            Kind::Common(k) => {
                let text = p.bump().text;
                ast.common.set(k, common::value(k, text));
                if !p.eol() {
                    return Err(p.expected("a line break after the statement"));
                }
            }
            Kind::Keyword("axis") => {
                p.i += 1;
                loop {
                    let name = p.expect(Kind::Id, "an axis name")?.text.to_owned();
                    ast.axes.push((name, p.label()?));
                    if !p.eat(Kind::Punct(',')) {
                        break;
                    }
                }
            }
            Kind::Keyword("curve") => {
                p.i += 1;
                loop {
                    let name = p.expect(Kind::Id, "a curve name")?.text.to_owned();
                    let label = p.label()?;
                    p.expect(Kind::Punct('{'), "`{` before the curve's entries")?;
                    let entries = p.entries()?;
                    p.expect(Kind::Punct('}'), "`,` or `}` after the curve's entries")?;
                    ast.curves.push(AstCurve { name, label, entries });
                    if !p.eat(Kind::Punct(',')) {
                        break;
                    }
                }
            }
            Kind::Keyword(name) => {
                p.i += 1;
                ast.options.push(p.option(name)?);
                while p.eat(Kind::Punct(',')) {
                    let Some(Kind::Keyword(name)) = p.peek().filter(|k| matches!(k, Kind::Keyword(n) if !matches!(*n, "axis" | "curve"))) else {
                        return Err(p.expected("an option"));
                    };
                    p.i += 1;
                    ast.options.push(p.option(name)?);
                }
            }
            _ => return Err(p.expected("a statement (`axis`, `curve`, an option or a title)")),
        }
    }
    Ok(ast)
}

/// `populate`: `setAxes`, `setCurves` (`computeCurveEntries`) and
/// `setOptions` (the last option of each name wins).
pub(crate) fn db(ast: Ast, frontmatter_title: Option<&str>, config: &Value) -> Result<Db> {
    let common = common::populate(&ast.common, frontmatter_title, Some(Reader::new(config, "radar")))?;
    let labels = Reader::new(config, "radar");
    let read = |label: &str| labels.quoted(label);
    let axes = ast
        .axes
        .into_iter()
        .map(|(name, label)| {
            Ok(Axis {
                label: read(label.as_ref().unwrap_or(&name))?,
                name,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut curves = vec![];
    for c in ast.curves {
        let entries = match c.entries.first() {
            Some(Entry::Axis(..)) => {
                ensure!(!axes.is_empty(), "Axes must be populated before curves for reference entries");
                let mut values = vec![];
                for axis in &axes {
                    let value = c.entries.iter().find_map(|e| match e {
                        Entry::Axis(name, v) if *name == axis.name => Some(*v),
                        _ => None,
                    });
                    match value {
                        Some(v) => values.push(v),
                        None => bail!("Missing entry for axis {}", axis.label),
                    }
                }
                values
            }
            _ => c
                .entries
                .iter()
                .map(|e| match e {
                    Entry::Value(v) | Entry::Axis(_, v) => *v,
                })
                .collect(),
        };
        curves.push(Curve {
            label: read(c.label.as_ref().unwrap_or(&c.name))?,
            name: c.name,
            entries,
        });
    }
    let option = |name: &str| ast.options.iter().rev().find(|(n, _)| *n == name).map(|(_, v)| v);
    let number = |name: &str| option(name).and_then(Value::as_f64);
    let ticks = number("ticks").unwrap_or(5.0);
    if ticks > MAX_TICKS {
        crate::engine::warn(
            crate::engine::WarningKind::OutOfRangeSetting,
            format!(
                "`ticks {}` is more than {MAX_TICKS}: the chart draws {MAX_TICKS} rings.",
                crate::svg::common::number(ticks)
            ),
        );
    }
    let options = Options {
        show_legend: option("showLegend").and_then(Value::as_bool).unwrap_or(true),
        ticks: ticks.min(MAX_TICKS),
        max: number("max"),
        min: number("min").unwrap_or(0.0),
        graticule: option("graticule").and_then(Value::as_str).unwrap_or("circle").to_owned(),
    };
    Ok(Db {
        common,
        axes,
        curves,
        options,
    })
}

/// The database of a radar source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    let ast = crate::parse::langium_input_with(code, config, parse)?.0;
    db(ast, code.title.as_deref(), config)
}

#[cfg(test)]
mod tests;

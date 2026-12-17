//! A user `fill-opacity` or `stroke-width` through CSSOM's `setProperty`,
//! as Chromium parses and serializes it (checked against Mermaid 12.4.1 in
//! Chromium, jdi #99).
//!
//! The value is tokenized as CSS Syntax 3 does: comments vanish, escapes
//! are decoded. A single number, percentage, dimension or CSS-wide keyword
//! serializes in six significant digits (clamped to the `float` range),
//! `stroke-width` lengths with their lowercase unit, `fill-opacity`
//! percentages as numbers. `calc()`, `min()`, `max()` and `clamp()` are
//! simplified as Chromium does: absolute lengths become `px`, terms of one
//! unit are summed, the sum is sorted (percentage, then units
//! alphabetically) and written as `calc(…)`. A value with `var()` is kept as
//! written, trimmed. What CSSOM rejects is `None` (Mermaid draws without
//! it); what Chromium keeps unsimplified (`min(1px, 2em)`, percentages or
//! relative lengths in `min()`/`max()`, typed division, constants such as `pi`), other functions
//! and odd tokens fail explicitly.

use crate::svg::values::css_number;
use anyhow::{Result, bail};

/// Why a value is not serialized.
#[derive(Debug, PartialEq)]
enum Fail {
    /// CSSOM rejects it: the declaration is not set.
    Invalid,
    /// Chromium's handling is not emulated.
    Unsupported,
}

type R<T> = std::result::Result<T, Fail>;

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ws,
    Num(f64),
    Pct(f64),
    Dim(f64, String),
    Ident(String),
    Func(String),
    Str,
    LParen,
    RParen,
    Comma,
    Delim(char),
}

#[derive(Debug)]
struct Token {
    tok: Tok,
    start: usize,
    end: usize,
}

/// The relative lengths Chromium takes for `stroke-width`.
const RELATIVE: [&str; 42] = [
    "em", "rem", "ex", "rex", "ch", "rch", "ic", "ric", "cap", "rcap", "lh", "rlh", "vw", "vh", "vi", "vb", "vmin", "vmax", "svw", "svh", "svi",
    "svb", "svmin", "svmax", "lvw", "lvh", "lvi", "lvb", "lvmin", "lvmax", "dvw", "dvh", "dvi", "dvb", "dvmin", "dvmax", "cqw", "cqh", "cqi", "cqb",
    "cqmin", "cqmax",
];

/// Absolute lengths and their size in `px`, as `calc()` converts them.
fn absolute(unit: &str) -> Option<f64> {
    Some(match unit {
        "px" => 1.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "q" => 96.0 / 101.6,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        _ => return None,
    })
}

fn is_length(unit: &str) -> bool {
    absolute(unit).is_some() || RELATIVE.contains(&unit)
}

fn ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

fn newline(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\x0c')
}

fn ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || !c.is_ascii()
}

fn ident_char(c: char) -> bool {
    ident_start(c) || c.is_ascii_digit() || c == '-'
}

/// CSS Syntax 3's tokenizer (comments dropped, escapes decoded).
struct Lexer {
    chars: Vec<(usize, char)>,
    len: usize,
    i: usize,
}

impl Lexer {
    fn at(&self, k: usize) -> Option<char> {
        self.chars.get(self.i + k).map(|c| c.1)
    }
    fn offset(&self) -> usize {
        self.chars.get(self.i).map_or(self.len, |c| c.0)
    }
    /// A backslash at `k` that starts an escape (end of input included).
    fn escape_at(&self, k: usize) -> bool {
        self.at(k) == Some('\\') && !self.at(k + 1).is_some_and(newline)
    }
    fn ident_at(&self, k: usize) -> bool {
        match self.at(k) {
            Some('-') => self.at(k + 1).is_some_and(|c| ident_start(c) || c == '-') || self.escape_at(k + 1),
            Some('\\') => self.escape_at(k),
            Some(c) => ident_start(c),
            None => false,
        }
    }
    fn number_at(&self) -> bool {
        let digit = |k: usize| self.at(k).is_some_and(|c| c.is_ascii_digit());
        match self.at(0) {
            Some('+' | '-') => digit(1) || (self.at(1) == Some('.') && digit(2)),
            Some('.') => digit(1),
            Some(c) => c.is_ascii_digit(),
            None => false,
        }
    }
    /// After the backslash.
    fn escape(&mut self) -> char {
        let Some(c) = self.at(0) else {
            return '\u{FFFD}';
        };
        if !c.is_ascii_hexdigit() {
            self.i += 1;
            return c;
        }
        let mut v = 0u32;
        let mut n = 0;
        while n < 6 && self.at(0).is_some_and(|c| c.is_ascii_hexdigit()) {
            v = v * 16 + self.at(0).and_then(|c| c.to_digit(16)).unwrap_or(0);
            self.i += 1;
            n += 1;
        }
        if self.at(0) == Some('\r') && self.at(1) == Some('\n') {
            self.i += 2;
        } else if self.at(0).is_some_and(ws) {
            self.i += 1;
        }
        match char::from_u32(v) {
            Some(c) if v != 0 => c,
            _ => '\u{FFFD}',
        }
    }
    fn name(&mut self) -> String {
        let mut out = String::new();
        loop {
            match self.at(0) {
                Some(c) if ident_char(c) => {
                    out.push(c);
                    self.i += 1;
                }
                Some('\\') if self.escape_at(0) => {
                    self.i += 1;
                    out.push(self.escape());
                }
                _ => return out,
            }
        }
    }
    fn number(&mut self) -> f64 {
        let start = self.i;
        let digit = |l: &Self, k: usize| l.at(k).is_some_and(|c| c.is_ascii_digit());
        if matches!(self.at(0), Some('+' | '-')) {
            self.i += 1;
        }
        while digit(self, 0) {
            self.i += 1;
        }
        if self.at(0) == Some('.') && digit(self, 1) {
            self.i += 1;
            while digit(self, 0) {
                self.i += 1;
            }
        }
        if matches!(self.at(0), Some('e' | 'E')) && (digit(self, 1) || (matches!(self.at(1), Some('+' | '-')) && digit(self, 2))) {
            self.i += 2;
            while digit(self, 0) {
                self.i += 1;
            }
        }
        let text: String = self.chars[start..self.i].iter().map(|c| c.1).collect();
        // A number token is clamped to the `float` range.
        let limit = f64::from(f32::MAX);
        text.parse::<f64>().map_or(0.0, |v| v.clamp(-limit, limit))
    }
    fn string(&mut self, quote: char) {
        self.i += 1;
        while let Some(c) = self.at(0) {
            self.i += 1;
            if c == quote || newline(c) {
                return;
            }
            if c == '\\' && self.at(0).is_some() {
                self.i += 1;
            }
        }
    }
    fn tokens(value: &str) -> Vec<Token> {
        let mut lx = Lexer {
            chars: value.char_indices().collect(),
            len: value.len(),
            i: 0,
        };
        let mut out = vec![];
        while let Some(c) = lx.at(0) {
            let start = lx.offset();
            let tok = if c == '/' && lx.at(1) == Some('*') {
                lx.i += 2;
                while lx.at(0).is_some() && !(lx.at(0) == Some('*') && lx.at(1) == Some('/')) {
                    lx.i += 1;
                }
                lx.i = (lx.i + 2).min(lx.chars.len());
                continue;
            } else if ws(c) {
                while lx.at(0).is_some_and(ws) {
                    lx.i += 1;
                }
                Tok::Ws
            } else if c == '"' || c == '\'' {
                lx.string(c);
                Tok::Str
            } else if lx.number_at() {
                let v = lx.number();
                if lx.ident_at(0) {
                    Tok::Dim(v, lx.name())
                } else if lx.at(0) == Some('%') {
                    lx.i += 1;
                    Tok::Pct(v)
                } else {
                    Tok::Num(v)
                }
            } else if lx.ident_at(0) {
                let name = lx.name();
                if lx.at(0) == Some('(') {
                    lx.i += 1;
                    Tok::Func(name)
                } else {
                    Tok::Ident(name)
                }
            } else {
                lx.i += 1;
                match c {
                    '(' => Tok::LParen,
                    ')' => Tok::RParen,
                    ',' => Tok::Comma,
                    c => Tok::Delim(c),
                }
            };
            out.push(Token {
                tok,
                start,
                end: lx.offset(),
            });
        }
        out
    }
}

/// A `calc()` value: its terms by canonical unit (`""` a number, `"%"`).
#[derive(Clone, Debug)]
struct Sum(Vec<(String, f64)>);

impl Sum {
    fn number(&self) -> Option<f64> {
        match self.0.as_slice() {
            [(u, v)] if u.is_empty() => Some(*v),
            _ => None,
        }
    }
    fn is_number(&self) -> bool {
        self.number().is_some()
    }
    fn add(mut self, other: Self, sign: f64) -> R<Self> {
        if self.is_number() != other.is_number() {
            return Err(Fail::Invalid);
        }
        for (u, v) in other.0 {
            match self.0.iter_mut().find(|t| t.0 == u) {
                Some(t) => t.1 += sign * v,
                None => self.0.push((u, sign * v)),
            }
        }
        Ok(self)
    }
    fn map(mut self, f: impl Fn(f64) -> f64) -> Self {
        for t in &mut self.0 {
            t.1 = f(t.1);
        }
        self
    }
}

/// A math function's argument parser over the tokens.
struct Calc<'t> {
    toks: &'t [Token],
    i: usize,
}

impl Calc<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i).map(|t| &t.tok)
    }
    fn skip_ws(&mut self) -> bool {
        // Comments between white space leave several white space tokens.
        let at = self.i;
        while self.peek() == Some(&Tok::Ws) {
            self.i += 1;
        }
        self.i > at
    }
    /// The end of a block: `)` or the end of input (closed implicitly).
    fn close(&mut self) -> R<()> {
        self.skip_ws();
        match self.peek() {
            None => Ok(()),
            Some(Tok::RParen) => {
                self.i += 1;
                Ok(())
            }
            Some(_) => Err(Fail::Invalid),
        }
    }
    fn sum(&mut self) -> R<Sum> {
        self.skip_ws();
        let mut acc = self.product()?;
        loop {
            let before = self.skip_ws();
            let sign = match self.peek() {
                None | Some(Tok::RParen | Tok::Comma) => return Ok(acc),
                Some(Tok::Delim('+')) => 1.0,
                Some(Tok::Delim('-')) => -1.0,
                Some(_) => return Err(Fail::Invalid),
            };
            self.i += 1;
            // `+` and `-` need white space on both sides.
            if !before || !self.skip_ws() {
                return Err(Fail::Invalid);
            }
            let next = self.product()?;
            acc = acc.add(next, sign)?;
        }
    }
    fn product(&mut self) -> R<Sum> {
        let mut acc = self.value()?;
        loop {
            let at = self.i;
            self.skip_ws();
            let op = match self.peek() {
                Some(Tok::Delim(op @ ('*' | '/'))) => *op,
                _ => {
                    self.i = at;
                    return Ok(acc);
                }
            };
            self.i += 1;
            self.skip_ws();
            let rhs = self.value()?;
            acc = match (op, acc.number(), rhs.number()) {
                ('*', Some(k), _) => rhs.map(|v| k * v),
                ('*', None, Some(k)) => acc.map(|v| v * k),
                ('/', _, Some(k)) if k != 0.0 => acc.map(|v| v / k),
                // Typed products and quotients, infinities.
                _ => return Err(Fail::Unsupported),
            };
        }
    }
    fn value(&mut self) -> R<Sum> {
        let Some(tok) = self.peek().cloned() else {
            return Err(Fail::Invalid);
        };
        self.i += 1;
        match tok {
            Tok::Num(v) => Ok(Sum(vec![(String::new(), v)])),
            Tok::Pct(v) => Ok(Sum(vec![("%".into(), v)])),
            Tok::Dim(v, unit) => {
                let unit = unit.to_ascii_lowercase();
                match absolute(&unit) {
                    Some(px) => Ok(Sum(vec![("px".into(), v * px)])),
                    None if RELATIVE.contains(&unit.as_str()) => Ok(Sum(vec![(unit, v)])),
                    None => Err(Fail::Invalid),
                }
            }
            Tok::LParen => {
                let s = self.sum()?;
                self.close()?;
                Ok(s)
            }
            Tok::Func(name) => self.function(&name),
            // `pi`, `e`, `infinity` and other keywords.
            Tok::Ident(_) => Err(Fail::Unsupported),
            _ => Err(Fail::Invalid),
        }
    }
    /// After a function token.
    fn function(&mut self, name: &str) -> R<Sum> {
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "calc" => {
                let s = self.sum()?;
                self.close()?;
                Ok(s)
            }
            "min" | "max" | "clamp" => {
                let mut args = vec![self.sum()?];
                self.skip_ws();
                while self.peek() == Some(&Tok::Comma) {
                    self.i += 1;
                    args.push(self.sum()?);
                    self.skip_ws();
                }
                self.close()?;
                // Chromium resolves them only for numbers and absolute
                // lengths (`max(1em, 2em)` stays as written).
                let unit = &args[0].0.first().map(|t| t.0.clone()).unwrap_or_default();
                let single: Option<Vec<f64>> = args
                    .iter()
                    .map(|a| match a.0.as_slice() {
                        [(u, v)] if u == unit && (u.is_empty() || u == "px") => Some(*v),
                        _ => None,
                    })
                    .collect();
                let values = single.ok_or(Fail::Unsupported)?;
                let v = match (name.as_str(), values.as_slice()) {
                    ("min", vs) => vs.iter().copied().fold(f64::INFINITY, f64::min),
                    ("max", vs) => vs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    (_, [lo, v, hi]) => lo.max(v.min(*hi)),
                    _ => return Err(Fail::Unsupported),
                };
                Ok(Sum(vec![(unit.clone(), v)]))
            }
            _ => Err(Fail::Unsupported),
        }
    }
}

/// `calc(…)` of a simplified sum for `property`.
fn serialize_calc(property: &str, sum: Sum) -> R<String> {
    if sum.0.iter().any(|t| !t.1.is_finite()) {
        return Err(Fail::Unsupported);
    }
    if let Some(v) = sum.number() {
        return Ok(format!("calc({})", css_number(v)));
    }
    if property == "fill-opacity" {
        return match sum.0.as_slice() {
            [(u, v)] if u == "%" => Ok(format!("calc({}%)", css_number(*v))),
            _ => Err(Fail::Invalid),
        };
    }
    let mut terms = sum.0;
    terms.sort_by(|a, b| (a.0 != "%", &a.0).cmp(&(b.0 != "%", &b.0)));
    let mut out = String::from("calc(");
    for (i, (unit, v)) in terms.iter().enumerate() {
        if i == 0 {
            out.push_str(&css_number(*v));
        } else if *v < 0.0 {
            out.push_str(" - ");
            out.push_str(&css_number(-v));
        } else {
            out.push_str(" + ");
            out.push_str(&css_number(*v));
        }
        out.push_str(unit);
    }
    out.push(')');
    Ok(out)
}

/// A value with `var()`: kept as written without the white space and
/// comments around it, if each `var()` names a custom property.
fn substituted(value: &str, toks: &[Token]) -> R<String> {
    let mut depth = 0usize;
    for (k, t) in toks.iter().enumerate() {
        match &t.tok {
            Tok::Func(name) => {
                depth += 1;
                if name.eq_ignore_ascii_case("var") {
                    let mut rest = toks[k + 1..].iter().filter(|t| t.tok != Tok::Ws);
                    match rest.next().map(|t| &t.tok) {
                        Some(Tok::Ident(p)) if p.starts_with("--") && p.len() > 2 => {}
                        Some(Tok::Ident(p)) if p == "--" => return Err(Fail::Unsupported),
                        None => return Err(Fail::Unsupported),
                        Some(_) => return Err(Fail::Invalid),
                    }
                    match rest.next().map(|t| &t.tok) {
                        Some(Tok::RParen | Tok::Comma) => {}
                        None => return Err(Fail::Unsupported),
                        Some(_) => return Err(Fail::Invalid),
                    }
                }
            }
            Tok::LParen => depth += 1,
            Tok::RParen if depth == 0 => return Err(Fail::Invalid),
            Tok::RParen => depth -= 1,
            Tok::Delim(';' | '}') => return Err(Fail::Invalid),
            Tok::Delim('{' | '[' | ']') | Tok::Str => return Err(Fail::Unsupported),
            _ => {}
        }
    }
    if depth > 0 {
        return Err(Fail::Unsupported);
    }
    let mut kept = toks.iter().filter(|t| t.tok != Tok::Ws);
    let first = kept.next().map_or(0, |t| t.start);
    let last = toks.iter().rev().find(|t| t.tok != Tok::Ws).map_or(0, |t| t.end);
    Ok(value[first..last].to_owned())
}

fn parse(property: &str, value: &str) -> R<String> {
    let width = property == "stroke-width";
    let toks = Lexer::tokens(value);
    if toks.iter().any(|t| matches!(&t.tok, Tok::Func(n) if n.eq_ignore_ascii_case("var"))) {
        return substituted(value, &toks);
    }
    let trimmed: Vec<&Token> = {
        let s = toks.iter().position(|t| t.tok != Tok::Ws).unwrap_or(toks.len());
        let e = toks.iter().rposition(|t| t.tok != Tok::Ws).map_or(s, |e| e + 1);
        toks[s..e].iter().collect()
    };
    let Some(first) = trimmed.first() else {
        // Only comments.
        return Err(Fail::Unsupported);
    };
    if let Tok::Func(name) = &first.tok {
        let start = toks.iter().position(|t| std::ptr::eq(t, *first)).unwrap_or(0);
        let mut calc = Calc { toks: &toks, i: start + 1 };
        let sum = calc.function(name)?;
        calc.skip_ws();
        if calc.peek().is_some() {
            return Err(Fail::Invalid);
        }
        return serialize_calc(property, sum);
    }
    if trimmed.len() > 1 {
        return Err(Fail::Invalid);
    }
    match &first.tok {
        Tok::Ident(k) => {
            let k = k.to_ascii_lowercase();
            if ["inherit", "initial", "unset", "revert", "revert-layer"].contains(&k.as_str()) {
                Ok(k)
            } else {
                Err(Fail::Invalid)
            }
        }
        Tok::Num(x) if !(width && *x < 0.0) => Ok(css_number(*x)),
        Tok::Pct(x) if !width => Ok(css_number(x / 100.0)),
        Tok::Pct(x) if *x >= 0.0 => Ok(format!("{}%", css_number(*x))),
        Tok::Dim(x, unit) if width && *x >= 0.0 => {
            let unit = unit.to_ascii_lowercase();
            if is_length(&unit) {
                Ok(format!("{}{unit}", css_number(*x)))
            } else {
                Err(Fail::Invalid)
            }
        }
        _ => Err(Fail::Invalid),
    }
}

/// The declaration CSSOM keeps of `property: value`, `None` with a warning
/// when it rejects the value; unemulated values fail.
pub(super) fn cssom_value(property: &str, value: &str) -> Result<Option<String>> {
    match parse(property, value) {
        Ok(v) => Ok(Some(v)),
        Err(Fail::Unsupported) => bail!("the venn style {property}:{value:?} is not implemented"),
        Err(Fail::Invalid) => {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedStyle,
                format!("the venn style {property}:{value:?} is no valid CSS value; it is dropped as in Mermaid"),
            );
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests;

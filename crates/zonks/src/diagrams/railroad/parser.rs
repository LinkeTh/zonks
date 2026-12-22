//! The railroad grammars (`railroad.langium` and its ABNF, EBNF and PEG
//! dialects), transformed into `railroadDb`'s rules as `parser/*Parser.ts`
//! do (`transformExpression` and friends), and `railroadDb`:
//!
//! ```text
//! IR:   Rule: ID "=" Expr ";"
//!       Expr: ("sequence" | "choice") "(" Expr ("," Expr)* ")"
//!           | ("optional" | "oneOrMore" | "zeroOrMore") "(" Expr ")"
//!           | ("terminal" | "nonterminal" | "special") "(" STRING ")"
//! ABNF: Rule: RULENAME "=" Alt ";"   Alt: Concat ("/" Concat)*   Concat: Element+
//!       Element: (REPEAT | EXACT_REPEAT)? (STRING | NUMVAL | RULENAME | "(" Alt ")" | "[" Alt "]")
//! EBNF: Rule: ID ("=" | "::=") Choice ";"   Choice: Seq ("|" Seq)*   Seq: Term (","? Term)*
//!       Term: Primary ("?" | "*" | "+" | "-" Primary)*
//!       Primary: STRING | SPECIAL | ID | "(" Choice ")" | "[" Choice "]" | "{" Choice "}"
//! PEG:  Rule: ID "<-" Choice ";"   Choice: Seq ("/" Seq)*   Seq: Prefix+
//!       Prefix: ("&" | "!")? Primary ("?" | "*" | "+")?
//!       Primary: STRING | ID | "(" Choice ")" | "."
//! ```
//!
//! Each grammar starts with its header and `(title | accTitle | accDescr)*`.
//! The header is `<bare>-beta`, or (Mermaid 13, D946) the bare word
//! (`railroad`, `railroad-ebnf`, …) before any other token.
//! White space and line breaks are hidden.
use super::Dialect;
use crate::diagnostics::ParseFailure;
use crate::diagrams::label::{LabelText, Reader};
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::tokens::{Token, Tokens, unexpected};
use crate::parse::{js_space, keyword_end, string_len};
use crate::text::sanitize::text_value;
use anyhow::Result;
#[cfg(test)]
use serde::Serialize;
#[cfg(test)]
use serde::ser::SerializeMap;
use serde_json::Value;

/// How deep groups may nest (deeper input fails explicitly): the parser
/// and the tree's walks (reading, drawing, dropping) recurse on them. A
/// 1 MiB stack (the WebAssembly module's) holds about 74 levels of groups
/// with choices in debug builds and over 126 in release builds
/// (`tests/deep_nesting.rs`).
const MAX_DEPTH: usize = 48;

/// How tall an EBNF term's tree may grow by its postfixes (`?`, `*`, `+`)
/// and exceptions (`-`), which wrap a term without nesting a group: as
/// tall as [`MAX_DEPTH`] groups of any dialect make it (a choice, a sequence
/// and a wrapper each), so the tree's walks (reading, drawing, dropping)
/// stay as deep as for nested groups.
const MAX_HEIGHT: usize = 3 * MAX_DEPTH;

/// The stage the nesting limits name (`LimitExceeded`).
const LIMIT_STAGE: &str = "railroad parsing";

/// `ASTNode`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ast {
    Terminal(String),
    NonTerminal(String),
    Special(LabelText),
    Sequence(Vec<Ast>),
    Choice(Vec<Ast>),
    Optional(Box<Ast>),
    /// `max` is infinite for unbounded repetitions.
    Repetition {
        element: Box<Ast>,
        min: f64,
        max: f64,
    },
}

#[cfg(test)]
impl Serialize for Ast {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        match self {
            Ast::Terminal(v) => {
                m.serialize_entry("type", "terminal")?;
                m.serialize_entry("value", v)?;
            }
            Ast::NonTerminal(n) => {
                m.serialize_entry("type", "nonterminal")?;
                m.serialize_entry("name", n)?;
            }
            Ast::Special(t) => {
                m.serialize_entry("type", "special")?;
                m.serialize_entry("text", t)?;
            }
            Ast::Sequence(e) => {
                m.serialize_entry("type", "sequence")?;
                m.serialize_entry("elements", e)?;
            }
            Ast::Choice(a) => {
                m.serialize_entry("type", "choice")?;
                m.serialize_entry("alternatives", a)?;
            }
            Ast::Optional(e) => {
                m.serialize_entry("type", "optional")?;
                m.serialize_entry("element", e)?;
            }
            Ast::Repetition { element, min, max } => {
                m.serialize_entry("type", "repetition")?;
                m.serialize_entry("element", element)?;
                m.serialize_entry("min", min)?;
                // `JSON.stringify(Infinity)` is `null`.
                m.serialize_entry("max", &max.is_finite().then_some(*max))?;
            }
        }
        m.end()
    }
}

/// One element, or the `kind` of all of them.
fn collapse(mut items: Vec<Ast>, kind: fn(Vec<Ast>) -> Ast) -> Ast {
    if items.len() == 1 { items.pop().expect("one item") } else { kind(items) }
}

fn repetition(element: Ast, min: f64) -> Ast {
    Ast::Repetition {
        element: Box::new(element),
        min,
        max: f64::INFINITY,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Header,
    /// A keyword or punctuation (`sequence`, `(`, `::=`, …).
    Keyword(&'static str),
    Common(common::Kind),
    Id,
    String,
    /// EBNF's `? … ?`.
    Special,
    /// ABNF's `%x41-5A`.
    NumVal,
    /// ABNF's `2*3` or `3`.
    Repeat,
}

impl Dialect {
    /// The `-beta` header keyword.
    fn header(self) -> &'static str {
        match self {
            Dialect::Ir => "railroad-beta",
            Dialect::Abnf => "railroad-abnf-beta",
            Dialect::Ebnf => "railroad-ebnf-beta",
            Dialect::Peg => "railroad-peg-beta",
        }
    }

    /// Mermaid 13's bare header keyword (D946).
    fn bare_header(self) -> &'static str {
        let header = self.header();
        &header[..header.len() - "-beta".len()]
    }

    /// The keyword tokens in the lexer's order.
    fn keywords(self) -> &'static [&'static str] {
        match self {
            Dialect::Ir => &[
                "nonterminal",
                "zeroOrMore",
                "oneOrMore",
                "sequence",
                "optional",
                "terminal",
                "special",
                "choice",
                "=",
                ";",
                "(",
                ",",
                ")",
            ],
            Dialect::Abnf => &["=", ";", "/", "(", ")", "[", "]"],
            Dialect::Ebnf => &["::=", "=", ";", "|", ",", "(", ")", "[", "]", "{", "}", "?", "*", "+", "-"],
            Dialect::Peg => &["<-", ";", "/", "&", "!", "?", "*", "+", "(", ")", "."],
        }
    }

    /// The identifier token: `[A-Z_a-z][\w-]*`, ABNF's `[A-Za-z][A-Za-z0-9-]*`.
    fn id_len(self, rest: &str) -> usize {
        let abnf = self == Dialect::Abnf;
        let b = rest.as_bytes();
        let first = |c: u8| c.is_ascii_alphabetic() || (!abnf && c == b'_');
        if !b.first().is_some_and(|&c| first(c)) {
            return 0;
        }
        b.iter()
            .take_while(|&&c| c.is_ascii_alphanumeric() || c == b'-' || (!abnf && c == b'_'))
            .count()
    }
}

/// `---…---` (YAML), `%%{…}%%` and `%%` comments: the shared hidden tokens
/// at the start of `rest` (after white space).
fn shared_hidden_len(rest: &str) -> usize {
    if !rest.starts_with("---") && !rest.starts_with("%%") {
        return 0;
    }
    let mut s = crate::parse::Scanner::new(rest);
    s.skip_hidden();
    s.pos
}

/// EBNF's `EBNF_SPECIAL_SEQUENCE`:
/// `\?(?=[^?;]*[^?\s;][^?;]*\?)[^?;]*\?`.
fn special_len(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix('?')?;
    let close = body.find(['?', ';'])?;
    (body[close..].starts_with('?') && body[..close].chars().any(|c| !js_space(c))).then_some(close + 2)
}

/// ABNF's `ABNF_NUMVAL`: `%[xXdDbB][0-9A-Fa-f]+(?:-[0-9A-Fa-f]+|\.[0-9A-Fa-f]+)*`.
fn numval_len(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    if b.first() != Some(&b'%') || !b.get(1).is_some_and(|c| b"xXdDbB".contains(c)) {
        return None;
    }
    let hex = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
    let mut end = 2 + hex(2);
    if end == 2 {
        return None;
    }
    while matches!(b.get(end), Some(b'-' | b'.')) && hex(end + 1) > 0 {
        end += 1 + hex(end + 1);
    }
    Some(end)
}

/// ABNF's `ABNF_REPEAT` (`[0-9]*\*[0-9]*`) or `ABNF_EXACT_REPEAT` (`[0-9]+`).
fn repeat_len(rest: &str) -> Option<usize> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let min = digits(rest);
    if rest[min..].starts_with('*') {
        return Some(min + 1 + digits(&rest[min + 1..]));
    }
    (min > 0).then_some(min)
}

/// What the lexer makes of the input at a position.
enum Lexed {
    Token(Kind, usize),
    /// A hidden token of this length.
    Hidden(usize),
}

/// The token (or hidden token) at the start of `rest`, in the dialect
/// lexer's order.
/// `seen`: a token came before (the bare header is only the first one).
fn next(rest: &str, d: Dialect, seen: bool) -> Option<Lexed> {
    let id = d.id_len(rest);
    for header in [Some(d.header()), (!seen).then(|| d.bare_header())].into_iter().flatten() {
        if rest.starts_with(header) && keyword_end(&rest[header.len()..]) && id <= header.len() {
            return Some(Lexed::Token(Kind::Header, header.len()));
        }
    }
    // Alphabetic keywords give way to a longer identifier.
    let keyword = d
        .keywords()
        .iter()
        .copied()
        .find(|kw| rest.starts_with(kw) && (!kw.as_bytes()[0].is_ascii_alphabetic() || id <= kw.len()));
    if let Some(kw) = keyword {
        // Longer alternatives: ABNF's `;` comment, EBNF's `(* *)` comment,
        // `? ?` special sequence and `---` YAML block.
        return Some(match (d, kw) {
            (Dialect::Abnf, ";") => match rest.find(['\n', '\r']).unwrap_or(rest.len()) {
                1 => Lexed::Token(Kind::Keyword(kw), 1),
                len => Lexed::Hidden(len),
            },
            (Dialect::Ebnf, "(") if rest.starts_with("(*") => match rest[2..].find("*)") {
                Some(i) => Lexed::Hidden(i + 4),
                None => Lexed::Token(Kind::Keyword(kw), 1),
            },
            (Dialect::Ebnf, "?") => match special_len(rest) {
                Some(len) => Lexed::Token(Kind::Special, len),
                None => Lexed::Token(Kind::Keyword(kw), 1),
            },
            (Dialect::Ebnf, "-") => match shared_hidden_len(rest) {
                len @ 2.. => Lexed::Hidden(len),
                _ => Lexed::Token(Kind::Keyword(kw), 1),
            },
            _ => Lexed::Token(Kind::Keyword(kw), kw.len()),
        });
    }
    // The railroad grammars' title tokens have no leading blanks.
    if !rest.starts_with([' ', '\t'])
        && let Some((k, len)) = common::token(rest)
    {
        return Some(Lexed::Token(Kind::Common(k), len));
    }
    if id > 0 {
        return Some(Lexed::Token(Kind::Id, id));
    }
    let string = match d {
        // `"[^"]*"`.
        Dialect::Abnf => rest.strip_prefix('"').and_then(|r| r.find('"')).map(|i| i + 2),
        _ => string_len(rest),
    };
    if let Some(len) = string {
        return Some(Lexed::Token(Kind::String, len));
    }
    if d == Dialect::Abnf {
        if let Some(len) = numval_len(rest) {
            return Some(Lexed::Token(Kind::NumVal, len));
        }
        if let Some(len) = repeat_len(rest) {
            return Some(Lexed::Token(Kind::Repeat, len));
        }
    }
    let blank = rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
    let len = if blank > 0 {
        blank
    } else if let len @ 1.. = shared_hidden_len(rest) {
        len
    } else if rest.starts_with("/*") && matches!(d, Dialect::Ir | Dialect::Ebnf) {
        rest[2..].find("*/").map_or(0, |i| i + 4)
    } else if rest.starts_with('#') && d == Dialect::Peg {
        rest.find(['\n', '\r']).unwrap_or(rest.len())
    } else {
        0
    };
    (len > 0).then_some(Lexed::Hidden(len))
}

/// The tokens of the input (hidden ones dropped).
fn lex(input: &str, d: Dialect) -> Result<Vec<Token<'_, Kind>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        match next(rest, d, !out.is_empty()) {
            Some(Lexed::Token(kind, len)) => {
                out.push(Token {
                    kind,
                    text: &rest[..len],
                    at,
                });
                at += len;
            }
            Some(Lexed::Hidden(len)) => at += len,
            None => return Err(unexpected(input, at, "a railroad diagram")),
        }
    }
    Ok(out)
}

/// The railroad converters' `decodeEscapedString`: the quotes dropped,
/// `\n`/`\r`/`\t` and `\x` (any other character itself) unescaped.
fn decode(token: &str) -> String {
    let inner = &token[1..token.len() - 1];
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            // A trailing `\` stays.
            None => out.push('\\'),
        }
    }
    out
}

/// A rule of the parse.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Rule {
    pub(crate) name: String,
    pub(crate) definition: Ast,
}

/// The parsed diagram.
#[derive(Debug, Default)]
pub(crate) struct Parsed {
    common: Statements,
    rules: Vec<Rule>,
}

/// `railroadDb` after the parse.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Db {
    #[cfg_attr(test, serde(flatten))]
    pub(crate) common: CommonDb,
    pub(crate) rules: Vec<Rule>,
}

struct Parser<'a> {
    p: Tokens<'a, Kind>,
    d: Dialect,
    depth: usize,
}

impl Parser<'_> {
    fn is(&self, kw: &str) -> bool {
        matches!(self.p.peek(), Some(Kind::Keyword(k)) if k == kw)
    }

    fn keyword(&mut self, kw: &'static str) -> Result<(), ParseFailure> {
        if self.is(kw) {
            self.p.bump();
            Ok(())
        } else {
            Err(self.p.expected(&format!("`{kw}`")))
        }
    }

    fn eat(&mut self, kw: &str) -> bool {
        let is = self.is(kw);
        if is {
            self.p.bump();
        }
        is
    }

    /// A string token's value.
    fn string(&mut self) -> Result<String, ParseFailure> {
        let t = self.p.expect(Kind::String, "a quoted string")?;
        Ok(match self.d {
            Dialect::Abnf => t.text[1..t.text.len() - 1].to_owned(),
            _ => decode(t.text),
        })
    }

    fn enter(&mut self) -> Result<(), ParseFailure> {
        self.depth += 1;
        // The rule's own expression is the first level: groups nest below it.
        if self.depth > MAX_DEPTH + 1 {
            return Err(self.p.expected(&format!("at most {MAX_DEPTH} nested groups")).input_limit(LIMIT_STAGE));
        }
        Ok(())
    }

    /// IR's `RailroadExpression`.
    fn ir(&mut self) -> Result<Ast, ParseFailure> {
        self.enter()?;
        let Some(Kind::Keyword(kw)) = self.p.peek() else {
            return Err(self.p.expected("an expression"));
        };
        self.p.bump();
        self.keyword("(")?;
        let node = match kw {
            "sequence" | "choice" => {
                let mut items = vec![self.ir()?];
                while self.eat(",") {
                    items.push(self.ir()?);
                }
                collapse(items, if kw == "sequence" { Ast::Sequence } else { Ast::Choice })
            }
            "optional" => Ast::Optional(Box::new(self.ir()?)),
            "oneOrMore" => repetition(self.ir()?, 1.0),
            "zeroOrMore" => repetition(self.ir()?, 0.0),
            "terminal" => Ast::Terminal(self.string()?),
            "nonterminal" => Ast::NonTerminal(self.string()?),
            "special" => Ast::Special(self.string()?.into()),
            _ => return Err(self.p.expected("an expression")),
        };
        self.keyword(")")?;
        self.depth -= 1;
        Ok(node)
    }

    /// ABNF's `AbnfAlternation`.
    fn abnf_alternation(&mut self) -> Result<Ast, ParseFailure> {
        self.enter()?;
        let mut alts = vec![];
        loop {
            let mut elements = vec![];
            loop {
                let starts = matches!(self.p.peek(), Some(Kind::Repeat | Kind::String | Kind::NumVal | Kind::Id)) || self.is("(") || self.is("[");
                if !starts {
                    break;
                }
                elements.push(self.abnf_element()?);
            }
            if elements.is_empty() {
                return Err(self.p.expected("an element"));
            }
            alts.push(collapse(elements, Ast::Sequence));
            if !self.eat("/") {
                break;
            }
        }
        self.depth -= 1;
        Ok(collapse(alts, Ast::Choice))
    }

    /// ABNF's `AbnfElement` (`parseRepeat`: `0*1` is optional).
    fn abnf_element(&mut self) -> Result<Ast, ParseFailure> {
        let repeat = self.p.eat(Kind::Repeat).map(|t| t.text);
        let inner = match self.p.peek() {
            Some(Kind::String) => Ast::Terminal(self.string()?),
            Some(Kind::NumVal) => Ast::Terminal(self.p.bump().text.to_owned()),
            Some(Kind::Id) => Ast::NonTerminal(self.p.bump().text.to_owned()),
            _ if self.eat("(") => {
                let a = self.abnf_alternation()?;
                self.keyword(")")?;
                a
            }
            _ if self.eat("[") => {
                let a = self.abnf_alternation()?;
                self.keyword("]")?;
                Ast::Optional(Box::new(a))
            }
            _ => return Err(self.p.expected("an element")),
        };
        let Some(repeat) = repeat.filter(|r| !r.is_empty()) else {
            return Ok(inner);
        };
        // `parseInt(text, 10)` of digits.
        let int = |t: &str| t.parse::<f64>().unwrap_or(f64::NAN);
        let (min, max) = match repeat.split_once('*') {
            Some((a, b)) => (if a.is_empty() { 0.0 } else { int(a) }, if b.is_empty() { f64::INFINITY } else { int(b) }),
            None => (int(repeat), int(repeat)),
        };
        Ok(if min == 0.0 && max == 1.0 {
            Ast::Optional(Box::new(inner))
        } else {
            Ast::Repetition {
                element: Box::new(inner),
                min,
                max,
            }
        })
    }

    /// EBNF's `EbnfChoice`, and an upper bound of its tree's height (the
    /// EBNF functions return one: [`MAX_HEIGHT`] bounds its terms).
    fn ebnf_choice(&mut self) -> Result<(Ast, usize), ParseFailure> {
        self.enter()?;
        let mut alts = vec![];
        let mut height = 0;
        loop {
            let mut elements = vec![];
            loop {
                let (term, h) = self.ebnf_term()?;
                elements.push(term);
                height = height.max(h);
                // `(","? Term)*`.
                if !(self.eat(",") || self.ebnf_starts()) {
                    break;
                }
            }
            alts.push(collapse(elements, Ast::Sequence));
            if !self.eat("|") {
                break;
            }
        }
        self.depth -= 1;
        // At most a choice of sequences above the terms.
        Ok((collapse(alts, Ast::Choice), height + 2))
    }

    fn ebnf_starts(&self) -> bool {
        matches!(self.p.peek(), Some(Kind::String | Kind::Special | Kind::Id)) || self.is("(") || self.is("[") || self.is("{")
    }

    /// EBNF's `EbnfPrimary` and its height bound.
    fn ebnf_primary(&mut self) -> Result<(Ast, usize), ParseFailure> {
        Ok(match self.p.peek() {
            Some(Kind::String) => (Ast::Terminal(self.string()?), 1),
            Some(Kind::Special) => {
                let t = self.p.bump().text;
                let text = t[1..t.len() - 1].trim_matches(js_space).to_owned();
                (Ast::Special(text.into()), 1)
            }
            Some(Kind::Id) => (Ast::NonTerminal(self.p.bump().text.to_owned()), 1),
            _ => {
                let (close, kind): (&'static str, fn(Ast) -> Ast) = if self.eat("(") {
                    (")", |a| a)
                } else if self.eat("[") {
                    ("]", |a| Ast::Optional(Box::new(a)))
                } else if self.eat("{") {
                    ("}", |a| repetition(a, 0.0))
                } else {
                    return Err(self.p.expected("a term"));
                };
                let (a, height) = self.ebnf_choice()?;
                self.keyword(close)?;
                (kind(a), height + 1)
            }
        })
    }

    /// EBNF's `EbnfTerm`: the primary and its postfixes, each a level of
    /// the tree, which may not grow beyond [`MAX_HEIGHT`].
    fn ebnf_term(&mut self) -> Result<(Ast, usize), ParseFailure> {
        let (mut node, mut height) = self.ebnf_primary()?;
        loop {
            node = if self.eat("?") {
                Ast::Optional(Box::new(node))
            } else if self.eat("*") {
                repetition(node, 0.0)
            } else if self.eat("+") {
                repetition(node, 1.0)
            } else if self.eat("-") {
                let (except, except_height) = self.ebnf_primary()?;
                height = height.max(except_height);
                Ast::Sequence(vec![node, Ast::Terminal("-".into()), except])
            } else {
                return Ok((node, height));
            };
            height += 1;
            if height > MAX_HEIGHT {
                return Err(self
                    .p
                    .expected(&format!("a term at most {MAX_HEIGHT} levels deep"))
                    .input_limit(LIMIT_STAGE));
            }
        }
    }

    /// PEG's `PegOrderedChoice`.
    fn peg_choice(&mut self) -> Result<Ast, ParseFailure> {
        self.enter()?;
        let mut alts = vec![];
        loop {
            let mut elements = vec![];
            loop {
                let starts = matches!(self.p.peek(), Some(Kind::String | Kind::Id)) || ["&", "!", "(", "."].iter().any(|k| self.is(k));
                if !starts {
                    break;
                }
                elements.push(self.peg_prefix()?);
            }
            if elements.is_empty() {
                return Err(self.p.expected("an expression"));
            }
            alts.push(collapse(elements, Ast::Sequence));
            if !self.eat("/") {
                break;
            }
        }
        self.depth -= 1;
        Ok(collapse(alts, Ast::Choice))
    }

    /// PEG's `PegPrefix`: lookaheads become special nodes (`nodeToLabel`).
    fn peg_prefix(&mut self) -> Result<Ast, ParseFailure> {
        let lookahead = if self.eat("&") {
            Some('&')
        } else if self.eat("!") {
            Some('!')
        } else {
            None
        };
        let primary = match self.p.peek() {
            Some(Kind::String) => Ast::Terminal(self.string()?),
            Some(Kind::Id) => Ast::NonTerminal(self.p.bump().text.to_owned()),
            _ if self.eat("(") => {
                let a = self.peg_choice()?;
                self.keyword(")")?;
                a
            }
            _ if self.eat(".") => Ast::Special(".".into()),
            _ => return Err(self.p.expected("an expression")),
        };
        let inner = if self.eat("?") {
            Ast::Optional(Box::new(primary))
        } else if self.eat("*") {
            repetition(primary, 0.0)
        } else if self.eat("+") {
            repetition(primary, 1.0)
        } else {
            primary
        };
        Ok(match lookahead {
            None => inner,
            Some(op) => {
                let label = match &inner {
                    Ast::Terminal(v) => format!("\"{v}\""),
                    Ast::NonTerminal(n) => n.clone(),
                    Ast::Special(t) => t.to_string(),
                    _ => "(...)".into(),
                };
                Ast::Special(format!("{op}{label}").into())
            }
        })
    }

    fn rule(&mut self) -> Result<Rule, ParseFailure> {
        let name = self.p.expect(Kind::Id, "a rule name")?.text.to_owned();
        let definition = match self.d {
            Dialect::Ir => {
                self.keyword("=")?;
                self.ir()?
            }
            Dialect::Abnf => {
                self.keyword("=")?;
                self.abnf_alternation()?
            }
            Dialect::Ebnf => {
                if !self.eat("=") && !self.eat("::=") {
                    return Err(self.p.expected("`=` or `::=`"));
                }
                self.ebnf_choice()?.0
            }
            Dialect::Peg => {
                self.keyword("<-")?;
                self.peg_choice()?
            }
        };
        self.keyword(";")?;
        Ok(Rule { name, definition })
    }
}

/// Parses the parser input in dialect `d`.
pub(crate) fn parse(input: &str, d: Dialect) -> Result<Parsed, ParseFailure> {
    let mut parser = Parser {
        p: Tokens::new(lex(input, d)?, input),
        d,
        depth: 0,
    };
    let mut parsed = Parsed::default();
    parser.p.expect(Kind::Header, &format!("`{}` or `{}`", d.bare_header(), d.header()))?;
    while let Some(Kind::Common(k)) = parser.p.peek() {
        let text = parser.p.bump().text;
        let mut value = common::value(k, text);
        // The railroad converters unquote a quoted title.
        if k == common::Kind::Title {
            let t = value.trim_matches(js_space);
            let quoted = |q: char| t.starts_with(q) && t.ends_with(q);
            if quoted('"') || quoted('\'') {
                value = if t.len() < 2 {
                    String::new()
                } else if d == Dialect::Abnf {
                    t[1..t.len() - 1].to_owned()
                } else {
                    decode(t)
                };
            }
        }
        parsed.common.set(k, value);
    }
    while !parser.p.at_end() {
        parsed.rules.push(parser.rule()?);
    }
    Ok(parsed)
}

/// `node` with its texts as they are drawn: a terminal, a nonterminal (and
/// a rule's name) as written, each `#name;` code its character, a tag or an
/// `&name;` text (Mermaid 13's `written`, D710); a special's text
/// (`specials`) is a label.
fn drawn(node: Ast, specials: Option<Reader>) -> Result<Ast> {
    let all = |v: Vec<Ast>| v.into_iter().map(|n| drawn(n, specials)).collect::<Result<Vec<_>>>();
    Ok(match node {
        Ast::Terminal(v) => Ast::Terminal(text_value(&v)),
        Ast::NonTerminal(n) => Ast::NonTerminal(text_value(&n)),
        Ast::Special(t) => Ast::Special(match specials {
            Some(labels) => labels.label(&t)?,
            None => text_value(&t).into(),
        }),
        Ast::Sequence(e) => Ast::Sequence(all(e)?),
        Ast::Choice(a) => Ast::Choice(all(a)?),
        Ast::Optional(e) => Ast::Optional(Box::new(drawn(*e, specials)?)),
        Ast::Repetition { element, min, max } => Ast::Repetition {
            element: Box::new(drawn(*element, specials)?),
            min,
            max,
        },
    })
}

/// `populateDb`: `db.clear()` first (the front matter title is dropped),
/// the common statements, then `addRule` for each rule.
pub(crate) fn db(parsed: Parsed, d: Dialect, config: &Value) -> Result<Db> {
    // PEG's specials (`&X`, `!X`, `.`) are tokens, drawn as written.
    let specials = (d != Dialect::Peg).then(|| Reader::new(config, "railroad"));
    let common = common::populate(&parsed.common, None, None)?;
    let rules = parsed
        .rules
        .into_iter()
        .map(|r| {
            Ok(Rule {
                name: text_value(&r.name),
                definition: drawn(r.definition, specials)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Db { common, rules })
}

/// The database of a railroad source in dialect `d`.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, d: Dialect, config: &Value) -> Result<Db> {
    let (parsed, _) = crate::parse::langium_input_with(code, config, |input| parse(input, d))?;
    db(parsed, d, config)
}

#[cfg(test)]
mod tests;

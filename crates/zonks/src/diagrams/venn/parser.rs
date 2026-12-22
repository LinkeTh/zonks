//! The venn grammar (`venn.jison`): its lexer rules in order, with the
//! line-start state (`bol`) and the indentation flags the lexer shares with
//! the grammar actions, and its statements.
//!
//! ```text
//! start: NEWLINE* ("venn-beta" | "venn") (NEWLINE | statement)* EOF
//! statement: TITLE | "set" id label? (":" NUMERIC)? | "union" ids label? (":" NUMERIC)?
//!          | "text" ids (IDENTIFIER | STRING | NUMERIC) label? | INDENT_TEXT text
//!          | "style" ids field ("," field)*
//! field: IDENTIFIER ":" (STRING | value+)
//! ```
//!
//! After a `set` or `union`, an indented `text` line (`INDENT_TEXT`)
//! labels that subset; any other line start ends the indentation mode.
//!
//! Mermaid 13 also takes a bare `venn` as the header (D946); it is the
//! header only there, an ordinary identifier after it.
use super::Db;
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, line_len, run, spaces_len, word};
use crate::parse::lines::keyword;
use crate::parse::{failure_at, found};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    IndentText,
    Newline,
    /// The `<<EOF>>` rule's token.
    Eof,
    Title,
    Venn,
    Set,
    Union,
    Text,
    Style,
    BracketLabel,
    Numeric,
    HexColor,
    RgbaColor,
    RgbColor,
    Identifier,
    String,
    Comma,
    Colon,
    /// `$end`.
    End,
}

/// The start conditions: `bol` (inclusive) and `INITIAL`, which the
/// actions `begin` (push) without ever popping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    Initial,
    Bol,
}

/// The `yy` flags: `getIndentMode()` and `consumeIndentText`.
#[derive(Default)]
struct Flags {
    indent_mode: bool,
    consume_indent_text: bool,
}

fn blanks(rest: &str) -> usize {
    run(rest, |c| c == ' ' || c == '\t')
}

/// `rgba?\(\s*[0-9.]+\s*[,]\s*…\s*\)` with `n` numbers: the length.
fn color_function(rest: &str, name: &str, n: usize) -> Option<usize> {
    if !keyword(rest, name) || !rest[name.len()..].starts_with('(') {
        return None;
    }
    let mut at = name.len() + 1;
    for i in 0..n {
        at += spaces_len(&rest[at..]);
        let digits = run(&rest[at..], |c| c.is_ascii_digit() || c == '.');
        if digits == 0 {
            return None;
        }
        at += digits;
        at += spaces_len(&rest[at..]);
        let sep = if i + 1 < n { ',' } else { ')' };
        if !rest[at..].starts_with(sep) {
            return None;
        }
        at += 1;
    }
    Some(at)
}

/// `[+-]?(\d+(\.\d+)?|\.\d+)`: a number's length.
fn numeric(rest: &str) -> Option<usize> {
    let sign = usize::from(rest.starts_with(['+', '-']));
    let body = &rest[sign..];
    let digits = |s: &str| run(s, |c| c.is_ascii_digit());
    let fraction = |at: usize| body[at..].strip_prefix('.').map(digits).filter(|&d| d > 0).map_or(0, |d| d + 1);
    let whole = digits(body);
    let len = if whole > 0 { whole + fraction(whole) } else { fraction(0) };
    (len > 0).then_some(sign + len)
}

fn rules<'a>(lx: &mut Lexer<'a, S>, flags: &mut Flags, rest: &'a str) -> Rule<K> {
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
    if lx.state() == Some(S::Bol) {
        let lead = blanks(rest);
        if lead > 0 {
            let next = &rest[lead..];
            if next.starts_with(['\n', '\r']) {
                return Some((lead, None));
            }
            if word(next, "text") && flags.indent_mode {
                flags.consume_indent_text = true;
                lx.begin(S::Initial);
                return Some((lead, Some(K::IndentText)));
            }
            return Some((lead, None));
        }
        if !matches!(first, '\n' | '\r') {
            // `setIndentMode(false); begin('INITIAL'); unput(yytext)`.
            flags.indent_mode = false;
            lx.begin(S::Initial);
            return Some((0, None));
        }
    }
    if matches!(first, '\n' | '\r') {
        lx.begin(S::Bol);
        return Some((run(rest, |c| matches!(c, '\n' | '\r')), Some(K::Newline)));
    }
    if rest.starts_with("%%") {
        return Some((line_len(rest), None));
    }
    let lead = blanks(rest);
    if lead > 0 {
        return Some((lead, None));
    }
    // `title\s[^#\n;]+`.
    if keyword(rest, "title")
        && let Some(space) = rest[5..].chars().next().filter(|&c| crate::parse::js_space(c))
    {
        let start = 5 + space.len_utf8();
        let len = run(&rest[start..], |c| !matches!(c, '#' | '\n' | ';'));
        if len > 0 {
            return Some((start + len, Some(K::Title)));
        }
    }
    for (kw, kind) in [("venn-beta", K::Venn), ("set", K::Set), ("union", K::Union)] {
        if word(rest, kw) {
            return Some((kw.len(), Some(kind)));
        }
    }
    if word(rest, "text") {
        if flags.consume_indent_text {
            flags.consume_indent_text = false;
            return Some((4, None));
        }
        return Some((4, Some(K::Text)));
    }
    if word(rest, "style") {
        return Some((5, Some(K::Style)));
    }
    if let Some(inner) = rest.strip_prefix("[\"")
        && let Some(close) = inner.find('"')
        && inner[close + 1..].starts_with(']')
    {
        return Some((close + 4, Some(K::BracketLabel)));
    }
    if let Some(inner) = rest.strip_prefix('[') {
        let len = run(inner, |c| c != ']' && c != '"');
        if len > 0 && inner[len..].starts_with(']') {
            return Some((len + 2, Some(K::BracketLabel)));
        }
    }
    if let Some(len) = numeric(rest) {
        return Some((len, Some(K::Numeric)));
    }
    if first == '#' {
        let hex = run(&rest[1..], |c| c.is_ascii_hexdigit()).min(8);
        if hex >= 3 {
            return Some((1 + hex, Some(K::HexColor)));
        }
    }
    if let Some(len) = color_function(rest, "rgba", 4) {
        return Some((len, Some(K::RgbaColor)));
    }
    if let Some(len) = color_function(rest, "rgb", 3) {
        return Some((len, Some(K::RgbColor)));
    }
    if first.is_ascii_alphabetic() || first == '_' {
        let len = 1 + run(&rest[1..], |c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        return Some((len, Some(K::Identifier)));
    }
    if let Some(inner) = rest.strip_prefix('"')
        && let Some(close) = inner.find('"')
    {
        return Some((close + 2, Some(K::String)));
    }
    match first {
        ',' => Some((1, Some(K::Comma))),
        ':' => Some((1, Some(K::Colon))),
        _ => None,
    }
}

type Tok<'a> = Token<'a, K>;

struct Parser<'a> {
    lexer: Lexer<'a, S>,
    flags: Flags,
    peeked: Option<Tok<'a>>,
}

impl<'a> Parser<'a> {
    fn peek(&mut self) -> Result<Tok<'a>, ParseFailure> {
        if let Some(t) = self.peeked {
            return Ok(t);
        }
        let at = self.lexer.pos;
        let flags = &mut self.flags;
        let t = match self.lexer.next(|lx, rest| rules(lx, flags, rest)) {
            Ok(Some(t)) => t,
            Ok(None) => Tok { kind: K::End, text: "", at },
            Err(at) => {
                let rest = &self.lexer.text[at..];
                return Err(failure_at(at, format!("unexpected {} in a venn diagram", found(rest))));
            }
        };
        self.peeked = Some(t);
        Ok(t)
    }

    fn bump(&mut self) -> Result<Tok<'a>, ParseFailure> {
        let t = self.peek()?;
        self.peeked = None;
        Ok(t)
    }

    fn expected(&self, t: &Tok<'_>, what: &str) -> ParseFailure {
        let found = found(&self.lexer.text[t.at..]);
        failure_at(t.at, format!("expected {what}, found {found}"))
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.expected(&t, what)) }
    }

    /// `identifier`: an `IDENTIFIER` or a `STRING`.
    fn identifier(&mut self) -> Result<String, ParseFailure> {
        let t = self.bump()?;
        match t.kind {
            K::Identifier | K::String => Ok(t.text.to_owned()),
            _ => Err(self.expected(&t, "a set identifier")),
        }
    }

    /// `identifierList`.
    fn identifiers(&mut self) -> Result<Vec<String>, ParseFailure> {
        let mut ids = vec![self.identifier()?];
        while self.peek()?.kind == K::Comma {
            self.bump()?;
            ids.push(self.identifier()?);
        }
        Ok(ids)
    }

    /// `BRACKET_LABEL?`: `["…"]` unquoted, `[…]` trimmed.
    fn label(&mut self) -> Result<Option<String>, ParseFailure> {
        if self.peek()?.kind != K::BracketLabel {
            return Ok(None);
        }
        let t = self.bump()?.text;
        Ok(Some(match t.strip_prefix("[\"") {
            Some(inner) => inner[..inner.len() - 2].to_owned(),
            None => t[1..t.len() - 1].trim_matches(crate::parse::js_space).to_owned(),
        }))
    }

    /// `(COLON NUMERIC)?`: `parseFloat`.
    fn size(&mut self) -> Result<Option<f64>, ParseFailure> {
        if self.peek()?.kind != K::Colon {
            return Ok(None);
        }
        self.bump()?;
        let n = self.expect(K::Numeric, "a size")?;
        crate::parse::parse_float(n.text).map(Some).ok_or_else(|| self.expected(&n, "a size"))
    }

    /// A text node's id and optional label (`NUMERIC` takes none).
    fn text_tail(&mut self) -> Result<(String, Option<String>), ParseFailure> {
        let t = self.bump()?;
        match t.kind {
            K::Identifier | K::String => Ok((t.text.to_owned(), self.label()?)),
            K::Numeric => Ok((t.text.to_owned(), None)),
            _ => Err(self.expected(&t, "a text")),
        }
    }

    /// `stylesOpt`.
    fn styles(&mut self) -> Result<Vec<(String, String)>, ParseFailure> {
        let mut fields = vec![];
        loop {
            let key = self.expect(K::Identifier, "a style property")?;
            self.expect(K::Colon, "`:`")?;
            let first = self.bump()?;
            let value = match first.kind {
                K::String => first.text.to_owned(),
                k if value_token(k) => {
                    let mut values = vec![first.text];
                    while value_token(self.peek()?.kind) {
                        values.push(self.bump()?.text);
                    }
                    values.join(" ")
                }
                _ => return Err(self.expected(&first, "a style value")),
            };
            fields.push((key.text.to_owned(), value));
            if self.peek()?.kind != K::Comma {
                return Ok(fields);
            }
            self.bump()?;
        }
    }

    fn statement(&mut self, db: &mut Db) -> Result<(), ParseFailure> {
        let t = self.bump()?;
        let db_error = |m: String| failure_at(t.at, m);
        match t.kind {
            K::Title => {
                // After the keyword and one white space character. A pair of
                // quotes around the title is not text (Mermaid 13, D416); a
                // Markdown string needs its quotes.
                let mut title: String = t.text.chars().skip(6).collect();
                if crate::diagrams::label::quoted_markdown(&title).is_none() {
                    title = super::normalize_text(&title);
                }
                db.set_title(&title).map_err(db_error)?;
            }
            K::Set => {
                let id = self.identifier()?;
                let label = self.label()?;
                let size = self.size()?;
                db.add_subset(vec![id], label, size).map_err(db_error)?;
                self.flags.indent_mode = true;
            }
            K::Union => {
                let ids = self.identifiers()?;
                let label = self.label()?;
                let size = self.size()?;
                if ids.len() < 2 {
                    return Err(db_error("union requires multiple identifiers".into()));
                }
                db.validate_union(&ids).map_err(db_error)?;
                db.add_subset(ids, label, size).map_err(db_error)?;
                self.flags.indent_mode = true;
            }
            K::Text => {
                let ids = self.identifiers()?;
                let (id, label) = self.text_tail()?;
                db.add_text(ids, &id, label).map_err(db_error)?;
            }
            K::IndentText => {
                let (id, label) = self.text_tail()?;
                let sets = db.current_sets.clone().ok_or_else(|| db_error("text requires set".into()))?;
                db.add_text(sets, &id, label).map_err(db_error)?;
            }
            K::Style => {
                let ids = self.identifiers()?;
                let styles = self.styles()?;
                db.add_style(ids, styles).map_err(db_error)?;
            }
            _ => return Err(self.expected(&t, "a statement")),
        }
        Ok(())
    }
}

/// `valueToken`.
fn value_token(k: K) -> bool {
    matches!(k, K::Identifier | K::Numeric | K::HexColor | K::RgbColor | K::RgbaColor)
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut Db) -> Result<(), ParseFailure> {
    let mut p = Parser {
        lexer: Lexer::new(input),
        flags: Flags::default(),
        peeked: None,
    };
    while p.peek()?.kind == K::Newline {
        p.bump()?;
    }
    let head = p.bump()?;
    if !(head.kind == K::Venn || head.kind == K::Identifier && head.text == "venn") {
        return Err(p.expected(&head, "`venn` or `venn-beta`"));
    }
    loop {
        match p.peek()?.kind {
            K::Newline => {
                p.bump()?;
            }
            K::Eof => break,
            _ => p.statement(db)?,
        }
    }
    p.bump()?;
    p.expect(K::End, "the end of the input")?;
    Ok(())
}

#[cfg(test)]
mod tests;

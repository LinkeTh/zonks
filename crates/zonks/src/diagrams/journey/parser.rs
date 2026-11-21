//! The user journey grammar (`journey.jison`): its lexer rules in order
//! (the first rule matching at the position wins) and its statements.
//!
//! ```text
//! start: "journey" (statement | NEWLINE)* EOF
//! statement: "title" TEXT | "accTitle:" TEXT | "accDescr:" TEXT | "accDescr{" TEXT "}"
//!          | "section" TEXT | taskName ":" taskData
//! ```
use super::Db;
use crate::diagnostics::ParseFailure;
use crate::parse::lines::{Acc, Lead, acc, keyword, keyword_bounded, lead};
use crate::parse::{failure_at, found, js_space};

#[derive(Debug, PartialEq)]
enum Token<'a> {
    Newline,
    Journey,
    Title(&'a str),
    Acc(Acc<'a>),
    Section(&'a str),
    TaskName(&'a str),
    TaskData(&'a str),
    Eof,
}

/// `[^#\n;]` and `[^#:\n;]` runs.
fn text_len(rest: &str, colon: bool) -> usize {
    rest.find(|c| matches!(c, '#' | '\n' | ';') || colon && c == ':').unwrap_or(rest.len())
}

/// The next token and its offset.
fn next<'a>(text: &'a str, pos: &mut usize) -> Result<(usize, Token<'a>), ParseFailure> {
    loop {
        let at = *pos;
        let rest = &text[at..];
        if rest.is_empty() {
            return Ok((at, Token::Eof));
        }
        match lead(rest) {
            Some(Lead::Skip(len)) => {
                *pos += len;
                continue;
            }
            Some(Lead::Newline(len)) => {
                *pos += len;
                return Ok((at, Token::Newline));
            }
            None => {}
        }
        let (token, len) = token(rest).ok_or_else(|| failure_at(at, format!("unexpected {} in a journey", found(rest))))?;
        *pos += len;
        if token != Token::Acc(Acc::Descr(None)) {
            return Ok((at, token));
        }
    }
}

/// `kw\s` followed by a non-empty text run: the text and the length.
/// (`substr(6)` and `substr(8)` drop the keyword and one space.)
fn keyword_text<'a>(rest: &'a str, kw: &str, colon: bool) -> Option<(&'a str, usize)> {
    if !keyword(rest, kw) {
        return None;
    }
    let space = rest[kw.len()..].chars().next().filter(|&c| js_space(c))?;
    let start = kw.len() + space.len_utf8();
    let len = text_len(&rest[start..], colon);
    (len > 0).then(|| (&rest[start..start + len], start + len))
}

/// The rules after the leading ones: `journey\b`, `title\s[^#\n;]+`, the
/// accessibility statements, `section\s[^#:\n;]+`, `[^#:\n;]+` (a task
/// name) and `:[^#\n;]+` (its data).
fn token(rest: &str) -> Option<(Token<'_>, usize)> {
    if keyword_bounded(rest, "journey") {
        return Some((Token::Journey, 7));
    }
    if let Some((t, len)) = keyword_text(rest, "title", false) {
        return Some((Token::Title(t), len));
    }
    if let Some((a, len)) = acc(rest) {
        return Some((Token::Acc(a), len));
    }
    if let Some((t, len)) = keyword_text(rest, "section", true) {
        return Some((Token::Section(t), len));
    }
    let len = text_len(rest, true);
    if len > 0 {
        return Some((Token::TaskName(&rest[..len]), len));
    }
    let data = rest.strip_prefix(':')?;
    let len = text_len(data, false);
    (len > 0).then(|| (Token::TaskData(&rest[..1 + len]), 1 + len))
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut Db) -> Result<(), ParseFailure> {
    let mut pos = 0;
    let (at, first) = next(input, &mut pos)?;
    if first != Token::Journey {
        return Err(failure_at(at, format!("expected `journey`, found {}", found(&input[at..]))));
    }
    let sanitized = |r: Result<(), String>, at: usize| r.map_err(|m| failure_at(at, m));
    loop {
        let (at, token) = next(input, &mut pos)?;
        match token {
            Token::Eof => return Ok(()),
            Token::Newline => {}
            Token::Title(t) => sanitized(db.set_title(t), at)?,
            Token::Acc(Acc::Title(t)) => sanitized(db.set_acc_title(t.trim_matches(js_space)), at)?,
            Token::Acc(Acc::Descr(t)) => sanitized(db.set_acc_description(t.unwrap_or_default().trim_matches(js_space)), at)?,
            Token::Section(t) => db.add_section(t),
            Token::TaskName(name) => match next(input, &mut pos)? {
                (_, Token::TaskData(data)) => db.add_task(name, data),
                (at, _) => {
                    return Err(failure_at(
                        at,
                        format!(
                            "expected `:` and the task's score after task `{}`, found {}",
                            name.trim_matches(js_space),
                            found(&input[at..])
                        ),
                    ));
                }
            },
            Token::TaskData(_) | Token::Journey => {
                return Err(failure_at(at, format!("unexpected {}", found(&input[at..]))));
            }
        }
    }
}

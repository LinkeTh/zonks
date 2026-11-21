//! The timeline grammar (`timeline.jison`): its lexer rules in order (the
//! first rule matching at the position wins) and its statements.
//!
//! ```text
//! start: ("timeline" | "timeline LR" | "timeline TD") (statement | NEWLINE)* EOF
//! statement: "title" TEXT | "accTitle:" TEXT | "accDescr:" TEXT | "accDescr{" TEXT "}"
//!          | "section" TEXT | period | ": " event
//! ```
use super::db::Db;
use crate::diagnostics::ParseFailure;
use crate::parse::lines::{Acc, Lead, acc, keyword, keyword_bounded, lead};
use crate::parse::{failure_at, found, js_space};

#[derive(Debug, PartialEq)]
enum Token<'a> {
    Newline,
    Header(Option<&'static str>),
    Title(&'a str),
    Acc(Acc<'a>),
    Section(&'a str),
    Event(&'a str),
    Period(&'a str),
    Eof,
}

/// `timeline[ \t]+LR\b`, `timeline[ \t]+TD\b`, `timeline\b`.
fn header(rest: &str) -> Option<(Option<&'static str>, usize)> {
    if !keyword(rest, "timeline") {
        return None;
    }
    let after = &rest[8..];
    let blanks = after.len() - after.trim_start_matches([' ', '\t']).len();
    if blanks > 0 {
        for dir in ["LR", "TD"] {
            if keyword_bounded(&after[blanks..], dir) {
                return Some((Some(dir), 8 + blanks + 2));
            }
        }
    }
    keyword_bounded(rest, "timeline").then_some((None, 8))
}

/// `:\s(?:[^:\n]|:(?!\s))+`: an event and the token length.
fn event(rest: &str) -> Option<(&str, usize)> {
    let after = rest.strip_prefix(':')?;
    let space = after.chars().next().filter(|&c| js_space(c))?;
    let start = 1 + space.len_utf8();
    let body = &rest[start..];
    let mut len = 0;
    let mut chars = body.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let ok = match c {
            '\n' => false,
            ':' => !chars.peek().is_some_and(|&(_, n)| js_space(n)),
            _ => true,
        };
        if !ok {
            break;
        }
        len = i + c.len_utf8();
    }
    (len > 0).then(|| (&body[..len], start + len))
}

/// The rules after the leading ones, in order.
fn token(rest: &str) -> Option<(Token<'_>, usize)> {
    if let Some((dir, len)) = header(rest) {
        return Some((Token::Header(dir), len));
    }
    // `title\s[^\n]+`; `substr(6)` drops the keyword and one space.
    if keyword(rest, "title")
        && let Some(space) = rest[5..].chars().next().filter(|&c| js_space(c))
    {
        let start = 5 + space.len_utf8();
        let len = rest[start..].find('\n').unwrap_or(rest.len() - start);
        if len > 0 {
            return Some((Token::Title(&rest[start..start + len]), start + len));
        }
    }
    if let Some((a, len)) = acc(rest) {
        return Some((Token::Acc(a), len));
    }
    // `section\s[^:\n]+`.
    if keyword(rest, "section")
        && let Some(space) = rest[7..].chars().next().filter(|&c| js_space(c))
    {
        let start = 7 + space.len_utf8();
        let len = rest[start..].find([':', '\n']).unwrap_or(rest.len() - start);
        if len > 0 {
            return Some((Token::Section(&rest[start..start + len]), start + len));
        }
    }
    if let Some((e, len)) = event(rest) {
        return Some((Token::Event(e), len));
    }
    // `[^#:\n]+`: a period.
    let len = rest.find(['#', ':', '\n']).unwrap_or(rest.len());
    (len > 0).then(|| (Token::Period(&rest[..len]), len))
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
        let (token, len) = token(rest).ok_or_else(|| failure_at(at, format!("unexpected {} in a timeline", found(rest))))?;
        *pos += len;
        if token != Token::Acc(Acc::Descr(None)) {
            return Ok((at, token));
        }
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut Db) -> Result<(), ParseFailure> {
    let mut pos = 0;
    let (at, first) = next(input, &mut pos)?;
    let Token::Header(direction) = first else {
        return Err(failure_at(at, format!("expected `timeline`, found {}", found(&input[at..]))));
    };
    if let Some(d) = direction {
        db.direction = d.into();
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
            Token::Period(t) => db.add_task(t),
            Token::Event(e) => {
                if !db.add_event(e) {
                    return Err(failure_at(at, "an event (`: …`) needs a time period before it"));
                }
            }
            Token::Header(_) => {
                return Err(failure_at(at, "unexpected second `timeline` header"));
            }
        }
    }
}

#[cfg(test)]
mod tests;

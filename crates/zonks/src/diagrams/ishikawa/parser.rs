//! The Ishikawa grammar (`ishikawa.jison`): its lexer rules in order and
//! its line structure.
//!
//! ```text
//! start: (SPACELINE (SPACELINE | NL)*)? "ishikawa" NL? (statement stop)+
//! statement: SPACELIST? TEXT | SPACELINE | SPACELIST
//! stop: (NL | EOF | SPACELINE) (NL | EOF)*
//! ```
//!
//! `SPACELINE` is a comment (`\s*%%.*`) or white space ending in a line
//! break (`[\s]+[\n]`), so a blank line directly after the header is a
//! statement that needs a line break after it, as in Mermaid.
use super::Db;
use crate::diagnostics::ParseFailure;
use crate::parse::lines::keyword_bounded;
use crate::parse::{failure_at, found, js_space};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token<'a> {
    SpaceLine,
    Ishikawa,
    Nl,
    SpaceList(&'a str),
    Text(&'a str),
    Eof,
    End,
}

/// JavaScript's `.`: any character but a line terminator.
fn line_char(c: char) -> bool {
    !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

struct Lexer<'a> {
    text: &'a str,
    pos: usize,
    eof: bool,
}

impl<'a> Lexer<'a> {
    fn next(&mut self) -> (usize, Token<'a>) {
        let at = self.pos;
        let rest = &self.text[at..];
        if rest.is_empty() {
            let t = if self.eof { Token::End } else { Token::Eof };
            self.eof = true;
            return (at, t);
        }
        let ws = rest.find(|c| !js_space(c)).unwrap_or(rest.len());
        let (token, len) = if rest[ws..].starts_with("%%") {
            // `\s*%%.*`.
            let tail = &rest[ws + 2..];
            let line = tail.find(|c| !line_char(c)).unwrap_or(tail.len());
            (Token::SpaceLine, ws + 2 + line)
        } else if keyword_bounded(rest, "ishikawa-beta") {
            (Token::Ishikawa, 13)
        } else if keyword_bounded(rest, "ishikawa") {
            (Token::Ishikawa, 8)
        } else if let Some(k) = rest[..ws].rfind('\n').filter(|&k| k > 0) {
            // `[\s]+[\n]`: the longest white space ending in a line break.
            (Token::SpaceLine, k + 1)
        } else if rest.starts_with('\n') {
            (Token::Nl, rest.len() - rest.trim_start_matches('\n').len())
        } else if ws > 0 {
            (Token::SpaceList(&rest[..ws]), ws)
        } else {
            let len = rest.find('\n').unwrap_or(rest.len());
            (Token::Text(&rest[..len]), len)
        };
        self.pos += len;
        (at, token)
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut Db<'_>) -> Result<(), ParseFailure> {
    let mut lx = Lexer {
        text: input,
        pos: 0,
        eof: false,
    };
    let unexpected = |at: usize, what: &str| failure_at(at, format!("expected {what}, found {}", found(&input[at..])));
    let (mut at, mut token) = lx.next();
    if token == Token::SpaceLine {
        while matches!(token, Token::SpaceLine | Token::Nl) {
            (at, token) = lx.next();
        }
    }
    if token != Token::Ishikawa {
        return Err(unexpected(at, "`ishikawa`"));
    }
    (at, token) = lx.next();
    if token == Token::Nl {
        (at, token) = lx.next();
    }
    let add =
        |db: &mut Db<'_>, level: usize, text: &str, at: usize| db.add_node(level as f64, text.trim_matches(js_space)).map_err(|m| failure_at(at, m));
    loop {
        // A statement; a lone `SPACELIST` leaves its lookahead as the stop.
        let mut lookahead = None;
        match token {
            Token::Text(t) => add(db, 0, t, at)?,
            Token::SpaceList(s) => match lx.next() {
                (next_at, Token::Text(t)) => add(db, s.encode_utf16().count(), t, next_at)?,
                other => lookahead = Some(other),
            },
            Token::SpaceLine => {}
            _ => return Err(unexpected(at, "a cause or the effect")),
        }
        // Its stop.
        (at, token) = lookahead.unwrap_or_else(|| lx.next());
        if !matches!(token, Token::Nl | Token::Eof | Token::SpaceLine) {
            return Err(unexpected(at, "a line break"));
        }
        (at, token) = lx.next();
        while matches!(token, Token::Nl | Token::Eof) {
            (at, token) = lx.next();
        }
        if token == Token::End {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests;

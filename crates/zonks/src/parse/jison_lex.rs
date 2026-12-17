//! jison-lex's scanning loop for the hand-written lexers of the jison
//! grammars: the rules of the current start condition are tried in order
//! and the first one matching at the position wins (no longest match), a
//! rule may skip its match, and start conditions form a stack.
//!
//! The end follows jison-lex's `done` flag: the rules run once more on the
//! empty input (an `<<EOF>>` or `$` rule, or a state rule matching the
//! empty string, still yields a token there), after which the lexer only
//! returns the end (`$end`).
use super::{failure_at, found};
use crate::diagnostics::ParseFailure;

/// What the first matching rule made of the input: its length in bytes and
/// its token (`None`: the match is skipped). `None` when no rule matches.
pub(crate) type Rule<K> = Option<(usize, Option<K>)>;

/// A token: its kind, matched text and byte offset.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Token<'a, K> {
    pub(crate) kind: K,
    pub(crate) text: &'a str,
    pub(crate) at: usize,
}

/// The lexer position and its start condition stack (`INITIAL` is the
/// empty stack).
pub(crate) struct Lexer<'a, S> {
    pub(crate) text: &'a str,
    pub(crate) pos: usize,
    states: Vec<S>,
    done: bool,
}

impl<'a, S: Copy> Lexer<'a, S> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            text,
            pos: 0,
            states: vec![],
            done: false,
        }
    }

    /// The current start condition (`None`: `INITIAL`).
    pub(crate) fn state(&self) -> Option<S> {
        self.states.last().copied()
    }

    /// `this.begin(state)`.
    pub(crate) fn begin(&mut self, state: S) {
        self.states.push(state);
    }

    /// `this.popState()` (`INITIAL` stays).
    pub(crate) fn pop(&mut self) {
        self.states.pop();
    }

    /// The next token, `Ok(None)` at the end, or `Err(offset)` where no
    /// rule matches. `rules` tries the rules of the current state at the
    /// remaining input.
    pub(crate) fn next<K: Copy>(&mut self, mut rules: impl FnMut(&mut Self, &'a str) -> Rule<K>) -> Result<Option<Token<'a, K>>, usize> {
        loop {
            let at = self.pos;
            if self.done {
                return Ok(None);
            }
            let rest = &self.text[at..];
            if rest.is_empty() {
                self.done = true;
            }
            match rules(self, rest) {
                Some((len, kind)) => {
                    self.pos += len;
                    if let Some(kind) = kind {
                        return Ok(Some(Token {
                            kind,
                            text: &rest[..len],
                            at,
                        }));
                    }
                }
                None if rest.is_empty() => return Ok(None),
                None => return Err(at),
            }
        }
    }
}

/// The length of the longest prefix of `rest` whose characters satisfy `f`.
pub(crate) fn run(rest: &str, f: impl Fn(char) -> bool) -> usize {
    rest.find(|c| !f(c)).unwrap_or(rest.len())
}

/// The length of `rest`'s line (`[^\n]*`).
pub(crate) fn line_len(rest: &str) -> usize {
    rest.find('\n').unwrap_or(rest.len())
}

/// The length of `.*`: up to a JavaScript line terminator.
pub(crate) fn dot_len(rest: &str) -> usize {
    // On the bytes: U+2028 and U+2029 are `E2 80 A8` and `E2 80 A9`, and
    // `E2` only ever starts a character.
    let bytes = rest.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\n' | b'\r' => return at,
            0xE2 if bytes.get(at + 1) == Some(&0x80) && matches!(bytes.get(at + 2), Some(0xA8 | 0xA9)) => return at,
            _ => at += 1,
        }
    }
    bytes.len()
}

/// The length of the `\s*` run at the start of `rest` (JavaScript's `\s`).
pub(crate) fn spaces_len(rest: &str) -> usize {
    run(rest, super::js_space)
}

/// Whether `rest` starts with `kw` (ASCII case-insensitively, the grammars'
/// `case-insensitive` option) followed by a word boundary (`kw\b`).
pub(crate) use super::lines::keyword_bounded as word;

/// `.*direction\s+<dir>[^\n]*`: the length (`ci`: the grammar is
/// case-insensitive).
/// `.*` backtracks from the end of the line, so the last `direction` on it
/// followed by the value wins; `\s+` may cross line breaks.
pub(crate) fn direction_len(rest: &str, dir: &str, ci: bool) -> Option<usize> {
    let keyword = |s: &str, kw: &str| {
        if ci { super::lines::keyword(s, kw) } else { s.starts_with(kw) }
    };
    (0..=dot_len(rest))
        .rev()
        .filter(|&p| rest.is_char_boundary(p) && keyword(&rest[p..], "direction"))
        .find_map(|p| {
            let after = p + "direction".len();
            let gap = spaces_len(&rest[after..]);
            let value = after + gap;
            (gap > 0 && keyword(&rest[value..], dir)).then(|| {
                let end = value + dir.len();
                end + line_len(&rest[end..])
            })
        })
}

/// A token stream with one token of lookahead for a recursive-descent
/// parser: `rules` is the family's lexer, `end` the kind standing for
/// `$end`, and `what` names the diagram in lexical errors.
pub(crate) struct Tokens<'a, S, K> {
    lexer: Lexer<'a, S>,
    rules: fn(&mut Lexer<'a, S>, &'a str) -> Rule<K>,
    end: K,
    what: &'static str,
    peeked: Option<Token<'a, K>>,
}

impl<'a, S: Copy, K: Copy> Tokens<'a, S, K> {
    pub(crate) fn new(text: &'a str, rules: fn(&mut Lexer<'a, S>, &'a str) -> Rule<K>, end: K, what: &'static str) -> Self {
        Self {
            lexer: Lexer::new(text),
            rules,
            end,
            what,
            peeked: None,
        }
    }

    /// The parser input.
    pub(crate) fn text(&self) -> &'a str {
        self.lexer.text
    }

    pub(crate) fn peek(&mut self) -> Result<Token<'a, K>, ParseFailure> {
        if let Some(t) = self.peeked {
            return Ok(t);
        }
        let at = self.lexer.pos;
        let t = match self.lexer.next(self.rules) {
            Ok(Some(t)) => t,
            Ok(None) => Token {
                kind: self.end,
                text: "",
                at,
            },
            Err(at) => {
                let rest = &self.lexer.text[at..];
                return Err(failure_at(at, format!("unexpected {} in a {}", found(rest), self.what)));
            }
        };
        self.peeked = Some(t);
        Ok(t)
    }

    pub(crate) fn bump(&mut self) -> Result<Token<'a, K>, ParseFailure> {
        let t = self.peek()?;
        self.peeked = None;
        Ok(t)
    }

    /// A failure at `t` naming what was expected and the token's text.
    pub(crate) fn expected(&self, t: &Token<'_, K>, what: &str) -> ParseFailure {
        let found = found(&self.lexer.text[t.at..]);
        failure_at(t.at, format!("expected {what}, found {found}"))
    }
}

//! A cursor over the tokens of a Langium grammar's lexer (hidden tokens
//! dropped), for the hand-written recursive descent parsers.
use super::{failure_at, found};
use crate::diagnostics::ParseFailure;

/// A lexed token: its kind, text and byte offset in the parser input.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Token<'a, K> {
    pub(crate) kind: K,
    pub(crate) text: &'a str,
    pub(crate) at: usize,
}

/// The token stream of one parse.
pub(crate) struct Tokens<'a, K> {
    pub(crate) tokens: Vec<Token<'a, K>>,
    pub(crate) i: usize,
    input: &'a str,
}

impl<'a, K: Copy + PartialEq> Tokens<'a, K> {
    pub(crate) fn new(tokens: Vec<Token<'a, K>>, input: &'a str) -> Self {
        Self { tokens, i: 0, input }
    }

    /// The kind of the next token.
    pub(crate) fn peek(&self) -> Option<K> {
        self.nth(0)
    }

    /// The kind of the token `n` after the next one.
    pub(crate) fn nth(&self, n: usize) -> Option<K> {
        self.tokens.get(self.i + n).map(|t| t.kind)
    }

    pub(crate) fn at_end(&self) -> bool {
        self.i >= self.tokens.len()
    }

    /// Consumes the next token.
    pub(crate) fn bump(&mut self) -> Token<'a, K> {
        self.i += 1;
        self.tokens[self.i - 1]
    }

    /// Consumes the next token if it is a `kind`.
    pub(crate) fn eat(&mut self, kind: K) -> Option<Token<'a, K>> {
        (self.peek() == Some(kind)).then(|| self.bump())
    }

    /// Whether the next token is a `kind`.
    pub(crate) fn is(&self, kind: K) -> bool {
        self.peek() == Some(kind)
    }

    /// Consumes `kind` tokens while there are some.
    pub(crate) fn skip(&mut self, kind: K) -> usize {
        let mut n = 0;
        while self.eat(kind).is_some() {
            n += 1;
        }
        n
    }

    /// The next token, which must be a `kind` (`what` names it in the
    /// failure).
    pub(crate) fn expect(&mut self, kind: K, what: &str) -> Result<Token<'a, K>, ParseFailure> {
        self.eat(kind).ok_or_else(|| self.expected(what))
    }

    /// The byte offset of the next token (the input end after the last).
    pub(crate) fn offset(&self) -> usize {
        self.tokens.get(self.i).map_or(self.input.len(), |t| t.at)
    }

    /// A failure at the next token naming what was expected.
    pub(crate) fn expected(&self, what: &str) -> ParseFailure {
        let at = self.offset();
        failure_at(at, format!("expected {what}, found {}", found(&self.input[at..])))
    }
}

/// A lexer failure at byte `at`: no token type matches there (`family`
/// names the input, `a treemap`).
pub(crate) fn unexpected(input: &str, at: usize, family: &str) -> ParseFailure {
    failure_at(at, format!("unexpected {} in {family}", found(&input[at..])))
}

/// The length of the hidden tokens most grammars share (blanks, `%%`
/// comments, directives and YAML blocks) at the start of `rest`.
pub(crate) fn hidden_len(rest: &str) -> usize {
    let mut s = super::Scanner::new(rest);
    s.skip_hidden();
    s.pos
}

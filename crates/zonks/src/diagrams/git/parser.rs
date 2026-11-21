//! The git graph grammar (`gitGraph.langium`):
//!
//! ```text
//! GitGraph: NEWLINE* ("gitGraph" | "gitGraph" ":" | "gitGraph:" | "gitGraph" Direction ":")
//!           (NEWLINE | TitleAndAccessibilities | Statement)*
//! Direction: dir=("LR" | "TB" | "BT")
//! Commit: "commit" ("id:" STRING | "msg:"? STRING | "tag:" STRING | "type:" Type)* EOL
//! Branch: "branch" name=(REFERENCE | STRING) ("order:" INT)? EOL
//! Merge: "merge" branch=(REFERENCE | STRING) ("id:" STRING | "tag:" STRING | "type:" Type)* EOL
//! Checkout: ("checkout" | "switch") branch=(REFERENCE | STRING) EOL
//! CherryPicking: "cherry-pick" ("id:" STRING | "tag:" STRING | "parent:" STRING)* EOL
//! Type: "NORMAL" | "REVERSE" | "HIGHLIGHT"
//! ```
//!
//! Keywords give way to a longer `REFERENCE` (`\w([-\./\w]*[-\w])?`), which
//! is the last token type: `INT` splits `0x` into `0` and `x`, as in Mermaid.
use crate::diagnostics::ParseFailure;
use crate::parse::common::{self, Statements};
use crate::parse::tokens::{Token, Tokens, hidden_len, unexpected};
use crate::parse::{convert_string, keyword_end, string_len};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Keyword(&'static str),
    Common(common::Kind),
    Int,
    String,
    Newline,
    Reference,
}

/// The keywords in the lexer's order (`gitGraph` has its own pattern).
const KEYWORDS: [&str; 21] = [
    "cherry-pick",
    "gitGraph:",
    "HIGHLIGHT",
    "gitGraph",
    "checkout",
    "REVERSE",
    "parent:",
    "commit",
    "NORMAL",
    "branch",
    "order:",
    "switch",
    "type:",
    "merge",
    "msg:",
    "tag:",
    "id:",
    "LR",
    "TB",
    "BT",
    ":",
];

/// `REFERENCE`: `\w([-\./\w]*[-\w])?`.
fn reference_len(rest: &str) -> usize {
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let b = rest.as_bytes();
    if !b.first().is_some_and(|&c| word(c)) {
        return 0;
    }
    let run = b.iter().take_while(|&&c| word(c) || matches!(c, b'-' | b'.' | b'/')).count();
    (1..=run).rev().find(|&n| n == 1 || word(b[n - 1]) || b[n - 1] == b'-').unwrap_or(1)
}

/// `INT`: `0|[1-9][0-9]*(?!\.)`.
fn int_len(rest: &str) -> Option<usize> {
    let n = rest.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 {
        return None;
    }
    if rest.starts_with('0') {
        return Some(1);
    }
    if !rest[n..].starts_with('.') {
        Some(n)
    } else {
        (n >= 2).then_some(n - 1)
    }
}

/// The tokens of the input, in the lexer's order (hidden ones dropped).
fn lex(input: &str) -> Result<Vec<Token<'_, Kind>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        let reference = reference_len(rest);
        let keyword = KEYWORDS.iter().find(|kw| {
            rest.starts_with(**kw)
                && (**kw != "gitGraph" || keyword_end(&rest[8..]))
                // Keywords but `:`-ending ones and `:` give way to a
                // longer `REFERENCE`.
                && (kw.ends_with(':') || reference <= kw.len())
        });
        let (kind, len) = if let Some(kw) = keyword {
            (Kind::Keyword(kw), kw.len())
        } else if let Some((k, len)) = common::token(rest) {
            (Kind::Common(k), len)
        } else if let Some(len) = int_len(rest) {
            (Kind::Int, len)
        } else if let Some(len) = string_len(rest) {
            (Kind::String, len)
        } else if rest.starts_with('\n') {
            (Kind::Newline, 1)
        } else if rest.starts_with("\r\n") {
            (Kind::Newline, 2)
        } else if let len @ 1.. = hidden_len(rest) {
            at += len;
            continue;
        } else if reference > 0 {
            (Kind::Reference, reference)
        } else {
            return Err(unexpected(input, at, "a git graph"));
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

/// A git graph statement.
#[derive(Debug)]
pub(crate) enum Statement {
    Commit {
        id: Option<String>,
        message: Option<String>,
        tags: Vec<String>,
        kind: Option<String>,
    },
    Branch {
        name: String,
        order: Option<f64>,
    },
    Merge {
        branch: String,
        id: Option<String>,
        tags: Vec<String>,
        kind: Option<String>,
    },
    Checkout {
        branch: String,
    },
    CherryPicking {
        id: Option<String>,
        tags: Vec<String>,
        parent: Option<String>,
    },
}

/// The parsed git graph.
#[derive(Debug, Default)]
pub(crate) struct Ast {
    pub(crate) common: Statements,
    pub(crate) dir: Option<String>,
    pub(crate) statements: Vec<Statement>,
}

type P<'a> = Tokens<'a, Kind>;

fn string(p: &mut P<'_>) -> Result<String, ParseFailure> {
    Ok(convert_string(p.expect(Kind::String, "a quoted string")?.text))
}

/// `(REFERENCE | STRING)`.
fn branch_name(p: &mut P<'_>) -> Result<String, ParseFailure> {
    match p.peek() {
        Some(Kind::Reference) => Ok(p.bump().text.to_owned()),
        Some(Kind::String) => string(p),
        _ => Err(p.expected("a branch name")),
    }
}

/// `"NORMAL" | "REVERSE" | "HIGHLIGHT"`.
fn commit_type(p: &mut P<'_>) -> Result<String, ParseFailure> {
    match p.peek() {
        Some(Kind::Keyword(k @ ("NORMAL" | "REVERSE" | "HIGHLIGHT"))) => {
            p.bump();
            Ok(k.to_owned())
        }
        _ => Err(p.expected("`NORMAL`, `REVERSE` or `HIGHLIGHT`")),
    }
}

/// `EOL`: `NEWLINE+ | EOF`.
fn eol(p: &mut P<'_>) -> Result<(), ParseFailure> {
    if p.at_end() || p.skip(Kind::Newline) > 0 {
        Ok(())
    } else {
        Err(p.expected("a line break"))
    }
}

fn statement(p: &mut P<'_>, kw: &str) -> Result<Statement, ParseFailure> {
    let (mut id, mut message, mut tags, mut kind, mut parent) = (None, None, vec![], None, None);
    let statement = match kw {
        "commit" => {
            loop {
                if p.eat(Kind::Keyword("id:")).is_some() {
                    id = Some(string(p)?);
                } else if p.eat(Kind::Keyword("tag:")).is_some() {
                    tags.push(string(p)?);
                } else if p.eat(Kind::Keyword("type:")).is_some() {
                    kind = Some(commit_type(p)?);
                } else if p.eat(Kind::Keyword("msg:")).is_some() || p.is(Kind::String) {
                    message = Some(string(p)?);
                } else {
                    break;
                }
            }
            Statement::Commit { id, message, tags, kind }
        }
        "branch" => {
            let name = branch_name(p)?;
            let order = match p.eat(Kind::Keyword("order:")) {
                Some(_) => {
                    let t = p.expect(Kind::Int, "an integer")?;
                    Some(
                        t.text
                            .parse()
                            .map_err(|_| crate::parse::failure_at(t.at, format!("invalid number {}", t.text)))?,
                    )
                }
                None => None,
            };
            Statement::Branch { name, order }
        }
        "merge" => {
            let branch = branch_name(p)?;
            loop {
                if p.eat(Kind::Keyword("id:")).is_some() {
                    id = Some(string(p)?);
                } else if p.eat(Kind::Keyword("tag:")).is_some() {
                    tags.push(string(p)?);
                } else if p.eat(Kind::Keyword("type:")).is_some() {
                    kind = Some(commit_type(p)?);
                } else {
                    break;
                }
            }
            Statement::Merge { branch, id, tags, kind }
        }
        "checkout" | "switch" => Statement::Checkout { branch: branch_name(p)? },
        _ => {
            loop {
                if p.eat(Kind::Keyword("id:")).is_some() {
                    id = Some(string(p)?);
                } else if p.eat(Kind::Keyword("tag:")).is_some() {
                    tags.push(string(p)?);
                } else if p.eat(Kind::Keyword("parent:")).is_some() {
                    parent = Some(string(p)?);
                } else {
                    break;
                }
            }
            Statement::CherryPicking { id, tags, parent }
        }
    };
    eol(p)?;
    Ok(statement)
}

/// Parses the parser input.
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut p = Tokens::new(lex(input)?, input);
    let mut ast = Ast::default();
    p.skip(Kind::Newline);
    if p.eat(Kind::Keyword("gitGraph:")).is_none() {
        if p.eat(Kind::Keyword("gitGraph")).is_none() {
            return Err(p.expected("`gitGraph`"));
        }
        match p.peek() {
            Some(Kind::Keyword(d @ ("LR" | "TB" | "BT"))) => {
                p.bump();
                ast.dir = Some(d.to_owned());
                if p.eat(Kind::Keyword(":")).is_none() {
                    return Err(p.expected("`:` after the direction"));
                }
            }
            _ => {
                p.eat(Kind::Keyword(":"));
            }
        }
    }
    while let Some(kind) = p.peek() {
        match kind {
            Kind::Newline => {
                p.bump();
            }
            Kind::Common(k) => {
                let text = p.bump().text;
                ast.common.set(k, common::value(k, text));
                eol(&mut p)?;
            }
            Kind::Keyword(kw @ ("commit" | "branch" | "merge" | "checkout" | "switch" | "cherry-pick")) => {
                p.bump();
                ast.statements.push(statement(&mut p, kw)?);
            }
            _ => return Err(p.expected("a statement")),
        }
    }
    Ok(ast)
}

#[cfg(test)]
mod tests;

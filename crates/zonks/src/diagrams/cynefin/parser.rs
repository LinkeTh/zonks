//! The Cynefin grammar (`cynefin.langium`) and `cynefinDb`:
//!
//! ```text
//! Cynefin: NEWLINE* ("cynefin-beta" | "cynefin-beta:" | "cynefin" | "cynefin:") NEWLINE*
//!          (TitleAndAccessibilities | DomainBlock | Transition | NEWLINE)*
//! DomainBlock: domain=DOMAIN_NAME NEWLINE* (label=STRING NEWLINE*)*
//! Transition: from=DOMAIN_NAME "-->" to=DOMAIN_NAME (":" label=STRING)? EOL
//! ```
//!
//! `DOMAIN_NAME` (`complex|complicated|clear|chaotic|confusion`) matches
//! inside longer words too, as in Mermaid (the rest then fails to lex).
//! The bare `cynefin` headers are Mermaid 13's (D946).
use crate::diagnostics::ParseFailure;
use crate::diagrams::label::{LabelText, Reader};
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::tokens::{Token, Tokens, hidden_len, unexpected};
use crate::parse::{convert_string, keyword_end, string_len};
use anyhow::Result;
#[cfg(test)]
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Header,
    Arrow,
    Colon,
    Domain,
    Common(common::Kind),
    String,
    Newline,
}

const DOMAINS: [&str; 5] = ["complex", "complicated", "clear", "chaotic", "confusion"];

/// The tokens of the input, in the lexer's order (hidden ones dropped).
fn lex(input: &str) -> Result<Vec<Token<'_, Kind>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        let (kind, len) = if rest.starts_with("cynefin-beta:") {
            (Kind::Header, 13)
        } else if rest.starts_with("cynefin-beta") && keyword_end(&rest[12..]) {
            (Kind::Header, 12)
        } else if rest.starts_with("cynefin:") {
            (Kind::Header, 8)
        } else if rest.starts_with("cynefin") && keyword_end(&rest[7..]) {
            (Kind::Header, 7)
        } else if rest.starts_with("-->") {
            (Kind::Arrow, 3)
        } else if rest.starts_with(':') {
            (Kind::Colon, 1)
        } else if let Some(d) = DOMAINS.iter().find(|d| rest.starts_with(*d)) {
            (Kind::Domain, d.len())
        } else if let Some((k, len)) = common::token(rest) {
            (Kind::Common(k), len)
        } else if let Some(len) = string_len(rest) {
            (Kind::String, len)
        } else if rest.starts_with('\n') {
            (Kind::Newline, 1)
        } else if rest.starts_with("\r\n") {
            (Kind::Newline, 2)
        } else {
            match hidden_len(rest) {
                0 => return Err(unexpected(input, at, "a Cynefin diagram")),
                len => {
                    at += len;
                    continue;
                }
            }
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

/// A domain's item.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Item {
    pub(crate) label: LabelText,
}

/// `CynefinDomain`.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Domain {
    pub(crate) name: String,
    pub(crate) items: Vec<Item>,
}

/// `CynefinTransition`.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Transition {
    pub(crate) from: String,
    pub(crate) to: String,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) label: Option<LabelText>,
}

/// `cynefinDb` after the parse.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Db {
    #[cfg_attr(test, serde(flatten))]
    pub(crate) common: CommonDb,
    pub(crate) domains: Vec<Domain>,
    pub(crate) transitions: Vec<Transition>,
}

/// The parsed diagram.
#[derive(Debug, Default)]
pub(crate) struct Ast {
    common: Statements,
    domains: Vec<Domain>,
    transitions: Vec<Transition>,
}

/// `EOL`: `NEWLINE+ | EOF`.
fn eol(p: &mut Tokens<'_, Kind>) -> Result<(), ParseFailure> {
    if p.at_end() || p.skip(Kind::Newline) > 0 {
        Ok(())
    } else {
        Err(p.expected("a line break"))
    }
}

/// Parses the parser input.
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut p = Tokens::new(lex(input)?, input);
    let mut ast = Ast::default();
    p.skip(Kind::Newline);
    p.expect(Kind::Header, "`cynefin` or `cynefin-beta`")?;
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
            Kind::Domain if p.nth(1) == Some(Kind::Arrow) => {
                let from = p.bump().text.to_owned();
                p.bump();
                let to = p.expect(Kind::Domain, "a domain name")?.text.to_owned();
                let label = match p.eat(Kind::Colon) {
                    Some(_) => Some(convert_string(p.expect(Kind::String, "a quoted label")?.text).into()),
                    None => None,
                };
                eol(&mut p)?;
                ast.transitions.push(Transition { from, to, label });
            }
            Kind::Domain => {
                let name = p.bump().text.to_owned();
                let mut items = vec![];
                p.skip(Kind::Newline);
                while let Some(t) = p.eat(Kind::String) {
                    items.push(Item {
                        label: convert_string(t.text).into(),
                    });
                    p.skip(Kind::Newline);
                }
                ast.domains.push(Domain { name, items });
            }
            _ => return Err(p.expected("a domain, a transition or a title")),
        }
    }
    Ok(ast)
}

/// `populate`: `setDomains` (a later block of a domain replaces the
/// earlier one in its place) and `setTransitions` (self-loops dropped,
/// empty labels unset).
pub(crate) fn db(ast: Ast, frontmatter_title: Option<&str>, config: &Value) -> Result<Db> {
    let common = common::populate(&ast.common, frontmatter_title, Some(Reader::new(config, "cynefin")))?;
    let labels = Reader::new(config, "cynefin");
    let read = |label: &LabelText| labels.quoted(label);
    let mut domains: Vec<Domain> = vec![];
    for mut block in ast.domains {
        for item in &mut block.items {
            item.label = read(&item.label)?;
        }
        match domains.iter_mut().find(|d| d.name == block.name) {
            Some(d) => d.items = block.items,
            None => domains.push(block),
        }
    }
    let transitions = ast
        .transitions
        .into_iter()
        .filter(|t| t.from != t.to)
        .map(|t| {
            Ok(Transition {
                label: t.label.as_ref().filter(|l| !l.is_empty()).map(read).transpose()?,
                ..t
            })
        })
        .collect::<Result<_>>()?;
    Ok(Db {
        common,
        domains,
        transitions,
    })
}

/// The database of a Cynefin source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    let (ast, title) = crate::parse::langium_input_with(code, config, parse)?;
    db(ast, title.as_deref(), config)
}

#[cfg(test)]
mod tests;

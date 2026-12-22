//! The architecture grammar (`architecture.langium`):
//!
//! ```text
//! Architecture: NEWLINE* ("architecture-beta" | "architecture") (NEWLINE | TitleAndAccessibilities | Statement)*
//! Group: "group" id=ID icon=ARCH_ICON? title=ARCH_TITLE? ("in" in=ID)? EOL
//! Service: "service" id=ID (iconText=STRING | icon=ARCH_ICON)? title=ARCH_TITLE? ("in" in=ID)? EOL
//! Junction: "junction" id=ID ("in" in=ID)? EOL
//! Edge: lhsId=ID "{group}"? ":" ARROW_DIRECTION ("<" | ">")? ("--" | "-" ARCH_TITLE "-")
//!       ("<" | ">")? ARROW_DIRECTION ":" rhsId=ID "{group}"? EOL
//! Alignment: "align" ("row" | "column") ID ID+ EOL
//! ```
//!
//! `ARROW_DIRECTION` (`L|R|T|B`) comes before `ID` and has no longer
//! alternative, so an id starting with one of these letters does not lex
//! as an `ID` (`Bob` is `B` and `ob`), as in Mermaid. Mermaid 13 also
//! takes a bare `architecture` as the header, as the first word only (D812,
//! D902); later it is an `ID`.
use crate::diagnostics::ParseFailure;
use crate::diagrams::label::quoted_markdown;
use crate::parse::common::{self, Statements};
use crate::parse::tokens::{Token, Tokens, hidden_len, unexpected};
use crate::parse::{convert_string, js_space, string_len};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Keyword(&'static str),
    Direction,
    Group,
    Into,
    Common(common::Kind),
    String,
    Id,
    Newline,
    Icon,
    Title,
}

/// The keywords in the lexer's order (the alphabetic ones give way to a
/// longer `ID`, `--` and `-` to a YAML block).
const KEYWORDS: [&str; 12] = [
    "architecture-beta",
    "architecture",
    "junction",
    "service",
    "column",
    "group",
    "align",
    "row",
    "--",
    "in",
    ":",
    "-",
];

/// `ID`: `[\w]([-\w]*\w)?`.
fn id_len(rest: &str) -> usize {
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let b = rest.as_bytes();
    if !b.first().is_some_and(|&c| word(c)) {
        return 0;
    }
    let run = b.iter().take_while(|&&c| word(c) || c == b'-').count();
    (1..=run).rev().find(|&n| word(b[n - 1])).unwrap_or(1)
}

/// `ARCH_ICON`: `\([\w-:]+\)`.
fn icon_len(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix('(')?;
    let n = body
        .bytes()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b':'))
        .count();
    (n > 0 && body[n..].starts_with(')')).then_some(n + 2)
}

/// `ARCH_TITLE`: `\[(?:"([^"\\]|\\.)*"|'([^'\\]|\\.)*'|[^\[\]\r\n]+)\]`.
fn title_len(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix('[')?;
    if let Some(len) = string_len(body)
        && body[len..].starts_with(']')
    {
        return Some(len + 2);
    }
    let n = body.find(['[', ']', '\r', '\n']).unwrap_or(body.len());
    (n > 0 && body[n..].starts_with(']')).then_some(n + 2)
}

/// The tokens of the input, in the lexer's order (hidden ones dropped).
fn lex(input: &str) -> Result<Vec<Token<'_, Kind>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        let id = id_len(rest);
        let keyword = KEYWORDS
            .iter()
            .find(|kw| rest.starts_with(**kw) && (!kw.as_bytes()[0].is_ascii_alphabetic() || id <= kw.len()));
        let (kind, len) = if let Some(kw) = keyword {
            if kw.starts_with('-') && rest.starts_with("---") && hidden_len(rest) > kw.len() {
                at += hidden_len(rest);
                continue;
            }
            if *kw == "architecture" && out.iter().any(|t: &Token<'_, Kind>| t.kind != Kind::Newline) {
                (Kind::Id, id)
            } else {
                (Kind::Keyword(kw), kw.len())
            }
        } else if rest.starts_with(['L', 'R', 'T', 'B']) {
            (Kind::Direction, 1)
        } else if rest.starts_with("{group}") {
            (Kind::Group, 7)
        } else if rest.starts_with(['<', '>']) {
            (Kind::Into, 1)
        } else if let Some((k, len)) = common::token(rest) {
            (Kind::Common(k), len)
        } else if let Some(len) = string_len(rest) {
            (Kind::String, len)
        } else if id > 0 {
            (Kind::Id, id)
        } else if rest.starts_with('\n') {
            (Kind::Newline, 1)
        } else if rest.starts_with("\r\n") {
            (Kind::Newline, 2)
        } else if let len @ 1.. = hidden_len(rest) {
            at += len;
            continue;
        } else if let Some(len) = icon_len(rest) {
            (Kind::Icon, len)
        } else if let Some(len) = title_len(rest) {
            (Kind::Title, len)
        } else {
            return Err(unexpected(input, at, "an architecture diagram"));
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

/// A `group`, `service` or `junction` statement.
#[derive(Debug, Default)]
pub(crate) struct Element {
    pub(crate) id: String,
    pub(crate) icon: Option<String>,
    pub(crate) icon_text: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) parent: Option<String>,
}

/// An edge statement.
#[derive(Debug, Default)]
pub(crate) struct Edge {
    pub(crate) lhs: String,
    pub(crate) lhs_dir: String,
    pub(crate) lhs_into: bool,
    pub(crate) lhs_group: bool,
    pub(crate) rhs: String,
    pub(crate) rhs_dir: String,
    pub(crate) rhs_into: bool,
    pub(crate) rhs_group: bool,
    /// The byte offsets of the `{group}` modifiers in the parser input (lhs, rhs).
    pub(crate) group_at: [Option<usize>; 2],
    pub(crate) title: Option<String>,
}

/// An `align` statement.
#[derive(Debug)]
pub(crate) struct Alignment {
    pub(crate) direction: String,
    pub(crate) members: Vec<String>,
    /// The byte offset of its `align` keyword in the parser input.
    pub(crate) at: usize,
}

/// The parsed diagram.
#[derive(Debug, Default)]
pub(crate) struct Ast {
    pub(crate) common: Statements,
    pub(crate) groups: Vec<Element>,
    pub(crate) services: Vec<Element>,
    pub(crate) junctions: Vec<Element>,
    pub(crate) edges: Vec<Edge>,
    pub(crate) alignments: Vec<Alignment>,
}

type P<'a> = Tokens<'a, Kind>;

fn keyword(p: &mut P<'_>, kw: &'static str) -> bool {
    p.eat(Kind::Keyword(kw)).is_some()
}

fn id(p: &mut P<'_>) -> Result<String, ParseFailure> {
    Ok(p.expect(Kind::Id, "an id")?.text.to_owned())
}

/// `ArchitectureValueConverter`'s `ARCH_ICON`: the parentheses dropped,
/// trimmed.
fn icon(token: &str) -> String {
    token.replace(['(', ')'], "").trim_matches(js_space).to_owned()
}

/// `ArchitectureValueConverter`'s `ARCH_TITLE`: the brackets dropped,
/// trimmed, outer quotes dropped and `\"`/`\'` unescaped, trimmed. A
/// Markdown string keeps its quotes, which tell it from a code span.
fn title(token: &str) -> String {
    let inner = token.strip_prefix('[').unwrap_or(token);
    let inner = inner.strip_suffix(']').unwrap_or(inner);
    let mut result = inner.trim_matches(js_space).to_owned();
    if quoted_markdown(&result).is_some() {
        return result;
    }
    let quoted = |q: char| result.starts_with(q) && result.ends_with(q);
    if quoted('"') || quoted('\'') {
        result = if result.len() < 2 {
            String::new()
        } else {
            result[1..result.len() - 1].replace("\\\"", "\"").replace("\\'", "'")
        };
    }
    result.trim_matches(js_space).to_owned()
}

/// `EOL`: `NEWLINE+ | EOF`.
fn eol(p: &mut P<'_>) -> Result<(), ParseFailure> {
    if p.at_end() || p.skip(Kind::Newline) > 0 {
        Ok(())
    } else {
        Err(p.expected("a line break"))
    }
}

/// `("in" in=ID)? EOL`.
fn parent(p: &mut P<'_>) -> Result<Option<String>, ParseFailure> {
    let parent = if keyword(p, "in") { Some(id(p)?) } else { None };
    eol(p)?;
    Ok(parent)
}

fn edge(p: &mut P<'_>) -> Result<Edge, ParseFailure> {
    let lhs = id(p)?;
    let lhs_group = p.eat(Kind::Group).map(|t| t.at);
    let mut e = Edge {
        lhs,
        lhs_group: lhs_group.is_some(),
        group_at: [lhs_group, None],
        ..Edge::default()
    };
    if !keyword(p, ":") {
        return Err(p.expected("`:` and a direction"));
    }
    e.lhs_dir = p.expect(Kind::Direction, "`L`, `R`, `T` or `B`")?.text.to_owned();
    e.lhs_into = p.eat(Kind::Into).is_some();
    if !keyword(p, "--") {
        if !keyword(p, "-") {
            return Err(p.expected("`--` or `-[title]-`"));
        }
        e.title = Some(title(p.expect(Kind::Title, "an edge title")?.text));
        if !keyword(p, "-") {
            return Err(p.expected("`-`"));
        }
    }
    e.rhs_into = p.eat(Kind::Into).is_some();
    e.rhs_dir = p.expect(Kind::Direction, "`L`, `R`, `T` or `B`")?.text.to_owned();
    if !keyword(p, ":") {
        return Err(p.expected("`:`"));
    }
    e.rhs = id(p)?;
    e.group_at[1] = p.eat(Kind::Group).map(|t| t.at);
    e.rhs_group = e.group_at[1].is_some();
    eol(p)?;
    Ok(e)
}

/// Parses the parser input.
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut p = Tokens::new(lex(input)?, input);
    let mut ast = Ast::default();
    p.skip(Kind::Newline);
    if !keyword(&mut p, "architecture-beta") && !keyword(&mut p, "architecture") {
        return Err(p.expected("`architecture` or `architecture-beta`"));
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
            Kind::Keyword("group") => {
                p.bump();
                let mut g = Element {
                    id: id(&mut p)?,
                    ..Element::default()
                };
                g.icon = p.eat(Kind::Icon).map(|t| icon(t.text));
                g.title = p.eat(Kind::Title).map(|t| title(t.text));
                g.parent = parent(&mut p)?;
                ast.groups.push(g);
            }
            Kind::Keyword("service") => {
                p.bump();
                let mut s = Element {
                    id: id(&mut p)?,
                    ..Element::default()
                };
                if let Some(t) = p.eat(Kind::String) {
                    s.icon_text = Some(if quoted_markdown(t.text).is_some() {
                        t.text.to_owned()
                    } else {
                        convert_string(t.text)
                    });
                } else {
                    s.icon = p.eat(Kind::Icon).map(|t| icon(t.text));
                }
                s.title = p.eat(Kind::Title).map(|t| title(t.text));
                s.parent = parent(&mut p)?;
                ast.services.push(s);
            }
            Kind::Keyword("junction") => {
                p.bump();
                let mut j = Element {
                    id: id(&mut p)?,
                    ..Element::default()
                };
                j.parent = parent(&mut p)?;
                ast.junctions.push(j);
            }
            Kind::Keyword("align") => {
                let at = p.bump().at;
                let direction = match p.peek() {
                    Some(Kind::Keyword(d @ ("row" | "column"))) => {
                        p.bump();
                        d.to_owned()
                    }
                    _ => return Err(p.expected("`row` or `column`")),
                };
                let mut members = vec![id(&mut p)?, id(&mut p)?];
                while let Some(t) = p.eat(Kind::Id) {
                    members.push(t.text.to_owned());
                }
                eol(&mut p)?;
                ast.alignments.push(Alignment { direction, members, at });
            }
            Kind::Id => ast.edges.push(edge(&mut p)?),
            _ => return Err(p.expected("a statement")),
        }
    }
    Ok(ast)
}

#[cfg(test)]
mod tests;

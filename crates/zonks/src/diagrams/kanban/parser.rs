//! The kanban grammar (`kanban.jison`): its lexer rules in order with the
//! lexer states (node shapes and descriptions, strings, icons, classes,
//! shape data), and its statements.
//!
//! ```text
//! start: (SPACELINE (SPACELINE | NL)*)? "kanban" NL? (statement stop)+ $end
//! statement: SPACELIST? (node shapeData? | ICON | CLASS) | SPACELINE | SPACELIST
//! node: NODE_ID | NODE_ID? NODE_DSTART NODE_DESCR NODE_DEND
//! stop: (NL | EOF | SPACELINE) (NL | EOF)*
//! ```
use super::db::KanbanDb;
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, dot_len, run, word};
use crate::parse::{failure_at, js_space};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    /// `@{` (its text is empty).
    ShapeOpen,
    /// A shape data piece or a quote inside it.
    ShapeData,
    /// A shape data string's text (line breaks become `<br/>`).
    ShapeDataText,
    SpaceLine,
    Kanban,
    Class,
    Nl,
    Icon,
    NodeStart,
    SpaceList,
    NodeId,
    /// The `<<EOF>>` rule's token.
    Eof,
    NodeDescr,
    NodeEnd,
    /// `accTitle: …` at a line start, to the line end (Mermaid 13, D742;
    /// Mermaid 12 read the line as an item).
    AccTitle,
    /// `accDescr: …` to the line end, or `accDescr { … }` to its `}`
    /// (D742).
    AccDescr,
    /// `$end`.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    Node,
    Nstr,
    Nstr2,
    Icon,
    Class,
    ShapeData,
    ShapeDataStr,
}

/// `[\s]+[\n]`: a white space run up to its last line feed after the first
/// character.
fn space_line(rest: &str) -> Option<usize> {
    let len = run(rest, js_space);
    let last = rest[..len].rfind('\n')?;
    (last > 0).then_some(last + 1)
}

fn rules<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    let Some(state) = lx.state() else {
        return initial(lx, rest);
    };
    match state {
        S::ShapeData => {
            if rest.starts_with('"') {
                lx.begin(S::ShapeDataStr);
                return Some((1, Some(K::ShapeData)));
            }
            let len = run(rest, |c| !matches!(c, '}' | '^' | '"'));
            if len > 0 {
                return Some((len, Some(K::ShapeData)));
            }
            rest.starts_with('}').then(|| {
                lx.pop();
                (1, None)
            })
        }
        S::ShapeDataStr => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, Some(K::ShapeData)));
            }
            let len = run(rest, |c| c != '"');
            (len > 0).then_some((len, Some(K::ShapeDataText)))
        }
        S::Class => {
            let len = dot_len(rest);
            if len > 0 {
                lx.pop();
                return Some((len, Some(K::Class)));
            }
            rest.starts_with('\n').then(|| {
                lx.pop();
                (1, None)
            })
        }
        S::Icon => {
            let len = run(rest, |c| c != ')');
            if len > 0 {
                return Some((len, Some(K::Icon)));
            }
            rest.starts_with(')').then(|| {
                lx.pop();
                (1, None)
            })
        }
        S::Nstr2 => {
            let len = run(rest, |c| !matches!(c, '`' | '"'));
            if len > 0 {
                return Some((len, Some(K::NodeDescr)));
            }
            rest.starts_with("`\"").then(|| {
                lx.pop();
                (2, None)
            })
        }
        S::Nstr => {
            let len = run(rest, |c| c != '"');
            if len > 0 {
                return Some((len, Some(K::NodeDescr)));
            }
            rest.starts_with('"').then(|| {
                lx.pop();
                (1, None)
            })
        }
        S::Node => node(lx, rest),
    }
}

fn initial<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    if rest.starts_with("@{") {
        lx.begin(S::ShapeData);
        return Some((2, Some(K::ShapeOpen)));
    }
    // `\s*%%.*`.
    let lead = run(rest, js_space);
    if rest[lead..].starts_with("%%") {
        return Some((lead + 2 + dot_len(&rest[lead + 2..]), Some(K::SpaceLine)));
    }
    if word(rest, "kanban") {
        return Some((6, Some(K::Kanban)));
    }
    if rest.starts_with(":::") {
        lx.begin(S::Class);
        return Some((3, None));
    }
    if rest.starts_with("::icon(") {
        lx.begin(S::Icon);
        return Some((7, None));
    }
    if let Some(len) = space_line(rest) {
        return Some((len, Some(K::SpaceLine)));
    }
    let breaks = run(rest, |c| c == '\n');
    if breaks > 0 {
        return Some((breaks, Some(K::Nl)));
    }
    for open in ["-)", "(-", "))", ")", "((", "{{", "(", "["] {
        if rest.starts_with(open) {
            lx.begin(S::Node);
            return Some((open.len(), Some(K::NodeStart)));
        }
    }
    if lead > 0 {
        return Some((lead, Some(K::SpaceList)));
    }
    if let Some(acc) = accessibility(lx, rest) {
        return Some(acc);
    }
    let id = run(rest, |c| !matches!(c, '(' | '[' | '\n' | ')' | '{' | '}' | '@'));
    if id > 0 {
        return Some((id, Some(K::NodeId)));
    }
    rest.is_empty().then_some((0, Some(K::Eof)))
}

/// `accTitle[\t ]*:` or `accDescr[\t ]*:` to the line end, or
/// `accDescr[\t ]*{` to the next `}` (to the end of the text without one),
/// without regard to case, with only blanks before it on its line (Mermaid
/// 13, D742).
fn accessibility(lx: &Lexer<'_, S>, rest: &str) -> Rule<K> {
    let title = crate::parse::lines::keyword(rest, "accTitle");
    if !title && !crate::parse::lines::keyword(rest, "accDescr") {
        return None;
    }
    let before = &lx.text[..lx.pos];
    let line = before.rfind('\n').map_or(before, |i| &before[i + 1..]);
    if !line.chars().all(|c| matches!(c, ' ' | '\t')) {
        return None;
    }
    let r = 8 + run(&rest[8..], |c| matches!(c, ' ' | '\t'));
    match rest[r..].chars().next() {
        Some(':') => Some((r + 1 + dot_len(&rest[r + 1..]), Some(if title { K::AccTitle } else { K::AccDescr }))),
        Some('{') if !title => Some((rest[r..].find('}').map_or(rest.len(), |c| r + c + 1), Some(K::AccDescr))),
        _ => None,
    }
}

fn node<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    if rest.starts_with("\"`") {
        lx.begin(S::Nstr2);
        return Some((2, None));
    }
    if rest.starts_with('"') {
        lx.begin(S::Nstr);
        return Some((1, None));
    }
    for close in ["))", ")", "]", "}}", "(-", "-)", "((", "("] {
        if rest.starts_with(close) {
            lx.pop();
            return Some((close.len(), Some(K::NodeEnd)));
        }
    }
    let len = run(rest, |c| !matches!(c, ')' | ']' | '(' | '}'));
    if len > 0 {
        return Some((len, Some(K::NodeDescr)));
    }
    // `.+(?!\(\()`: the rest of the line (never followed by `((`).
    let len = dot_len(rest);
    (len > 0).then_some((len, Some(K::NodeDescr)))
}

type P<'a> = Tokens<'a, S, K>;

/// `$1.length`: UTF-16 units.
fn level(t: &Token<'_, K>) -> usize {
    t.text.encode_utf16().count()
}

/// The text of a shape data token.
fn shape_data(t: &Token<'_, K>) -> String {
    match t.kind {
        // `@{` sets `yytext = ""`.
        K::ShapeOpen => String::new(),
        // `yytext.replace(/\n\s*/g, "<br/>")`.
        K::ShapeDataText => {
            let mut out = String::new();
            let mut rest = t.text;
            while let Some(i) = rest.find('\n') {
                out.push_str(&rest[..i]);
                out.push_str("<br/>");
                rest = &rest[i + 1..];
                rest = &rest[run(rest, js_space)..];
            }
            out + rest
        }
        _ => t.text.to_owned(),
    }
}

/// A `node`: its id, its description and whether it has a shape.
fn node_rule<'a>(p: &mut P<'a>) -> Result<(&'a str, &'a str, bool), ParseFailure> {
    let first = p.bump()?;
    let id = match first.kind {
        K::NodeId if p.peek()?.kind != K::NodeStart => return Ok((first.text, first.text, false)),
        K::NodeId => {
            p.bump()?;
            Some(first.text)
        }
        _ => None,
    };
    let descr = p.bump()?;
    if descr.kind != K::NodeDescr {
        return Err(p.expected(&descr, "a node description"));
    }
    let end = p.bump()?;
    if end.kind != K::NodeEnd {
        return Err(p.expected(&end, "the end of the node shape"));
    }
    Ok((id.unwrap_or(descr.text), descr.text, true))
}

fn statement(p: &mut P<'_>, db: &mut KanbanDb<'_>) -> Result<(), ParseFailure> {
    let first = p.peek()?;
    let db_error = |m: String| failure_at(first.at, m);
    let level = if first.kind == K::SpaceList {
        p.bump()?;
        level(&first)
    } else if first.kind == K::SpaceLine {
        p.bump()?;
        return Ok(());
    } else {
        0
    };
    let t = p.peek()?;
    match t.kind {
        K::AccTitle | K::AccDescr => {
            p.bump()?;
            let (kind, keyword) = if t.kind == K::AccTitle {
                (crate::parse::common::Kind::AccTitle, "accTitle")
            } else {
                (crate::parse::common::Kind::AccDescr, "accDescr")
            };
            // The keyword as the value reader finds it: the lexer reads it
            // without regard to case.
            let image = format!("{keyword}{}", &t.text[keyword.len()..]);
            if kind == crate::parse::common::Kind::AccDescr && !image.ends_with('}') && image[8..].trim_start_matches([' ', '\t']).starts_with('{') {
                return Err(failure_at(t.at, "Unclosed description: the `accDescr {` has no closing `}`"));
            }
            db.statements.set(kind, crate::parse::common::value(kind, &image));
            Ok(())
        }
        K::Icon => {
            p.bump()?;
            db.decorate_node(Some(t.text), None).map_err(db_error)
        }
        K::Class => {
            p.bump()?;
            db.decorate_node(None, Some(t.text)).map_err(db_error)
        }
        K::NodeId | K::NodeStart => {
            let (id, descr, shaped) = node_rule(p)?;
            let mut data = None::<String>;
            while matches!(p.peek()?.kind, K::ShapeOpen | K::ShapeData | K::ShapeDataText) {
                let piece = shape_data(&p.bump()?);
                data.get_or_insert_default().push_str(&piece);
            }
            db.add_node(level, id, descr, shaped, data.as_deref()).map_err(db_error)
        }
        // `statement -> SPACELIST`.
        _ if level > 0 => Ok(()),
        _ => Err(p.expected(&t, "a kanban item")),
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut KanbanDb<'_>) -> Result<(), ParseFailure> {
    let mut p = Tokens::new(input, rules, K::End, "kanban diagram");
    let first = p.bump()?;
    let header = if first.kind == K::SpaceLine {
        loop {
            let t = p.bump()?;
            if !matches!(t.kind, K::SpaceLine | K::Nl) {
                break t;
            }
        }
    } else {
        first
    };
    if header.kind != K::Kanban {
        return Err(p.expected(&header, "`kanban`"));
    }
    if p.peek()?.kind == K::Nl {
        p.bump()?;
    }
    loop {
        statement(&mut p, db)?;
        let stop = p.bump()?;
        if !matches!(stop.kind, K::Nl | K::Eof | K::SpaceLine) {
            return Err(p.expected(&stop, "a line break"));
        }
        while matches!(p.peek()?.kind, K::Nl | K::Eof) {
            p.bump()?;
        }
        if p.peek()?.kind == K::End {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests;

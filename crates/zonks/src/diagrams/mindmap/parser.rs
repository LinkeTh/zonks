//! The mindmap grammar (`mindmap.jison`): its lexer rules in order with
//! the lexer states (node shapes and descriptions, strings, icons,
//! classes), and its statements.
//!
//! ```text
//! start: (SPACELINE (SPACELINE | NL)*)? "mindmap" NL? (statement stop)+ $end
//! statement: SPACELIST? (node | ICON | CLASS) | SPACELINE | SPACELIST
//! node: NODE_ID | NODE_ID? NODE_DSTART NODE_DESCR NODE_DEND
//! stop: (NL | EOF | SPACELINE) (NL | EOF)*
//! ```
use super::db::{DEFAULT, MindmapDb};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Tokens, dot_len, run, word};
use crate::parse::{failure_at, js_space};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    SpaceLine,
    Mindmap,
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
    let (len, close, close_len) = match state {
        S::Class => {
            let len = dot_len(rest);
            if len > 0 {
                lx.pop();
                return Some((len, Some(K::Class)));
            }
            (0, rest.starts_with('\n'), 1)
        }
        S::Icon => (run(rest, |c| c != ')'), rest.starts_with(')'), 1),
        S::Nstr2 => (run(rest, |c| !matches!(c, '`' | '"')), rest.starts_with("`\""), 2),
        S::Nstr => (run(rest, |c| c != '"'), rest.starts_with('"'), 1),
        S::Node => return node(lx, rest),
    };
    if len > 0 {
        let kind = if state == S::Icon { K::Icon } else { K::NodeDescr };
        return Some((len, Some(kind)));
    }
    close.then(|| {
        lx.pop();
        (close_len, None)
    })
}

fn initial<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    // `\s*%%.*`.
    let lead = run(rest, js_space);
    if rest[lead..].starts_with("%%") {
        return Some((lead + 2 + dot_len(&rest[lead + 2..]), Some(K::SpaceLine)));
    }
    if word(rest, "mindmap") {
        return Some((7, Some(K::Mindmap)));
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
    let id = run(rest, |c| !matches!(c, '(' | '[' | '\n' | ')' | '{' | '}'));
    if id > 0 {
        return Some((id, Some(K::NodeId)));
    }
    rest.is_empty().then_some((0, Some(K::Eof)))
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

/// A `node`: its id, description and type.
fn node_rule<'a>(p: &mut P<'a>) -> Result<(&'a str, &'a str, u8), ParseFailure> {
    let first = p.bump()?;
    let (id, start) = match first.kind {
        K::NodeId if p.peek()?.kind != K::NodeStart => {
            return Ok((first.text, first.text, DEFAULT));
        }
        K::NodeId => (Some(first.text), p.bump()?.text),
        _ => (None, first.text),
    };
    let descr = p.bump()?;
    if descr.kind != K::NodeDescr {
        return Err(p.expected(&descr, "a node description"));
    }
    let end = p.bump()?;
    if end.kind != K::NodeEnd {
        return Err(p.expected(&end, "the end of the node shape"));
    }
    let kind = MindmapDb::get_type(start, end.text);
    Ok((id.unwrap_or(descr.text), descr.text, kind))
}

fn statement(p: &mut P<'_>, db: &mut MindmapDb) -> Result<(), ParseFailure> {
    let first = p.peek()?;
    let db_error = |m: String| failure_at(first.at, m);
    let level = match first.kind {
        K::SpaceList => {
            p.bump()?;
            // `$1.length`: UTF-16 units.
            first.text.encode_utf16().count()
        }
        K::SpaceLine => {
            p.bump()?;
            return Ok(());
        }
        _ => 0,
    };
    let t = p.peek()?;
    match t.kind {
        K::Icon => {
            p.bump()?;
            db.decorate_node(Some(t.text), None).map_err(db_error)
        }
        K::Class => {
            p.bump()?;
            db.decorate_node(None, Some(t.text)).map_err(db_error)
        }
        K::NodeId | K::NodeStart => {
            let (id, descr, kind) = node_rule(p)?;
            db.add_node(level, id, descr, kind, t.at).map_err(db_error)
        }
        // `statement -> SPACELIST`.
        _ if level > 0 => Ok(()),
        _ => Err(p.expected(&t, "a mindmap node")),
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut MindmapDb) -> Result<(), ParseFailure> {
    let mut p = Tokens::new(input, rules, K::End, "mindmap");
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
    if header.kind != K::Mindmap {
        return Err(p.expected(&header, "`mindmap`"));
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

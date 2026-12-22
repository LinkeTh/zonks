//! The block grammar (`block.jison`): its lexer rules in order (the
//! grammar is case-sensitive; white space is skipped everywhere outside
//! the states) with the lexer states (node shapes, strings, block arrows
//! and their directions, link labels, `classDef`/`class`/`style`), and its
//! statements, built into the statement objects the grammar's actions
//! build and handed to `setHierarchy`.
//!
//! ```text
//! start: ("block-beta" | "block") document EOF
//! document: statement+
//! statement: nodeStatement | COLUMNS | SPACE_BLOCK | "block:" nodeStatement document "end"
//!          | "block" document "end" | classDef ID STYLE | class IDS CLASS | style IDS STYLE
//! nodeStatement: node SIZE? (link node)*
//! node: NODE_ID (NODE_DSTART STR NODE_DEND | "<[" STR DIR+ "]>(…)")?
//! link: LINK | START_LINK LINK_LABEL STR LINK
//! ```
use super::db::{BlockDb, Children, Item, Raw};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, line_len, run, spaces_len, word};
use crate::parse::{failure_at, js_space};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    BlockKey,
    IdBlock,
    Columns,
    MdStr,
    Str,
    SpaceBlock,
    /// `default`, `linkStyle`, `interpolate`, the accessibility tokens and
    /// `DEFAULT_CLASSDEF_ID`: tokens no statement starts with.
    Unused,
    ClassDef,
    ClassDefId,
    ClassDefStyle,
    Class,
    ClassIds,
    StyleClass,
    Style,
    StyleIds,
    StyleData,
    End,
    NodeEnd,
    NodeStart,
    ArrowStart,
    NodeId,
    /// The `<<EOF>>` rule's token.
    Eof,
    Dir,
    ArrowEnd,
    Link,
    StartLink,
    LinkLabel,
    Size,
    /// `$end`.
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    String,
    MdString,
    Node,
    BlockArrow,
    ArrowDir,
    LinkLabel,
    Class,
    ClassStyle,
    ClassDef,
    ClassDefId,
    StyleStmt,
    StyleDefinition,
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `(\w+)+((,\s*\w+)*)`: a comma separated id list's length.
fn ids(rest: &str) -> Option<usize> {
    let mut len = run(rest, is_word);
    if len == 0 {
        return None;
    }
    while let Some(after) = rest[len..].strip_prefix(',') {
        let gap = spaces_len(after);
        let w = run(&after[gap..], is_word);
        if w == 0 {
            break;
        }
        len += 1 + gap + w;
    }
    Some(len)
}

/// `kw\s+`: the length.
fn spaced_keyword(rest: &str, kw: &str) -> Option<usize> {
    let after = rest.strip_prefix(kw)?;
    let gap = spaces_len(after);
    (gap > 0).then_some(kw.len() + gap)
}

/// `kw\s*` followed by `sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    let after = rest.strip_prefix(kw)?;
    let at = kw.len() + spaces_len(after);
    rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
}

/// The link rules: `\s*[xo<]?--+[-xo>]\s*`, `\s*[xo<]?==+[=xo>]\s*`,
/// `\s*[xo<]?-?\.+-[xo>]?\s*` (and, outside link labels, `\s*~~~+\s*`),
/// then the link starts `\s*[xo<]?--\s*`, `==`, `-.`.
fn link(rest: &str, starts: bool) -> Option<(usize, K)> {
    let lead = spaces_len(rest);
    let body = &rest[lead..];
    let marker = usize::from(body.starts_with(['x', 'o', '<']));
    let b = &body[marker..];
    let tail = |len: usize| lead + marker + len + spaces_len(&b[len..]);
    for (c, ends) in [('-', "-xo>"), ('=', "=xo>")] {
        let n = run(b, |x| x == c);
        if n >= 3 && b[n..].starts_with(|x: char| ends.contains(x)) {
            return Some((tail(n + 1), K::Link));
        }
        // `--+` gives one back for the end character.
        if n >= 2 && b[n..].starts_with(|x: char| ends.contains(x) && x != c) {
            return Some((tail(n + 1), K::Link));
        }
        if n >= 3 {
            return Some((tail(n), K::Link));
        }
    }
    let dash = usize::from(b.starts_with('-'));
    let dots = run(&b[dash..], |x| x == '.');
    if dots > 0 && b[dash + dots..].starts_with('-') {
        let at = dash + dots + 1;
        let end = usize::from(b[at..].starts_with(['x', 'o', '>']));
        return Some((tail(at + end), K::Link));
    }
    if !starts {
        return None;
    }
    if marker == 0 && body.starts_with("~~") {
        let n = run(body, |x| x == '~');
        if n >= 3 {
            return Some((lead + n + spaces_len(&body[n..]), K::Link));
        }
    }
    for start in ["--", "==", "-."] {
        if b.starts_with(start) {
            return Some((tail(2), K::StartLink));
        }
    }
    None
}

fn rules<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    if let Some(state) = lx.state() {
        return state_rules(lx, state, rest);
    }
    let Some(first) = rest.chars().next() else {
        return Some((0, Some(K::Eof)));
    };
    if word(rest, "block-beta") && rest.starts_with("block-beta") {
        return Some((10, Some(K::BlockKey)));
    }
    if rest.starts_with("block:") {
        return Some((6, Some(K::IdBlock)));
    }
    if rest.starts_with("block") && word(rest, "block") {
        return Some((5, Some(K::BlockKey)));
    }
    if js_space(first) {
        return Some((spaces_len(rest), None));
    }
    if let Some(len) = spaced_keyword(rest, "columns") {
        if rest[len..].starts_with("auto") && word(&rest[len..], "auto") {
            return Some((len + 4, Some(K::Columns)));
        }
        let digits = run(&rest[len..], |c| c.is_ascii_digit());
        if digits > 0 {
            return Some((len + digits, Some(K::Columns)));
        }
    }
    if rest.starts_with("\"`") {
        lx.begin(S::MdString);
        return Some((2, None));
    }
    if first == '"' {
        lx.begin(S::String);
        return Some((1, None));
    }
    if let Some(after) = rest.strip_prefix("space:") {
        let digits = run(after, |c| c.is_ascii_digit());
        if digits > 0 {
            return Some((6 + digits, Some(K::SpaceBlock)));
        }
    }
    if rest.starts_with("space") && word(rest, "space") {
        return Some((5, Some(K::SpaceBlock)));
    }
    for kw in ["default", "linkStyle", "interpolate"] {
        if rest.starts_with(kw) && word(rest, kw) {
            return Some((kw.len(), Some(K::Unused)));
        }
    }
    for (kw, state, kind) in [
        ("classDef", S::ClassDef, K::ClassDef),
        ("class", S::Class, K::Class),
        ("style", S::StyleStmt, K::Style),
    ] {
        if let Some(len) = spaced_keyword(rest, kw) {
            lx.begin(state);
            return Some((len, Some(kind)));
        }
    }
    for (kw, sep, state) in [
        ("accTitle", ':', S::AccTitle),
        ("accDescr", ':', S::AccDescr),
        ("accDescr", '{', S::AccDescrMultiline),
    ] {
        if let Some(len) = spaced(rest, kw, sep) {
            lx.begin(state);
            let kind = (state != S::AccDescrMultiline).then_some(K::Unused);
            return Some((len, kind));
        }
    }
    if rest.starts_with("end") && word(rest, "end") {
        return Some((3 + spaces_len(&rest[3..]), Some(K::End)));
    }
    for open in [
        "-)", "(-", "))", ")", "(((", "((", "{{", "{", ">", "([", "(", "[[", "[|", "[(", "[\\", "[/", "[",
    ] {
        if rest.starts_with(open) {
            lx.begin(S::Node);
            return Some((open.len(), Some(K::NodeStart)));
        }
    }
    if rest.starts_with("<[") {
        lx.begin(S::BlockArrow);
        return Some((2, Some(K::ArrowStart)));
    }
    let id = run(rest, |c| {
        !matches!(c, '(' | '[' | '\n' | '-' | ')' | '{' | '}' | '<' | '>' | ':' | '=') && !js_space(c)
    });
    if id > 0 {
        return Some((id, Some(K::NodeId)));
    }
    if let Some((len, kind)) = link(rest, true) {
        if kind == K::StartLink {
            lx.begin(S::LinkLabel);
        }
        return Some((len, Some(kind)));
    }
    if let Some(after) = rest.strip_prefix(':') {
        let digits = run(after, |c| c.is_ascii_digit());
        if digits > 0 {
            return Some((1 + digits, Some(K::Size)));
        }
    }
    None
}

fn state_rules<'a>(lx: &mut Lexer<'a, S>, state: S, rest: &'a str) -> Rule<K> {
    let pop_then = |lx: &mut Lexer<'a, S>, next: S| {
        lx.pop();
        lx.begin(next);
    };
    match state {
        S::AccTitle | S::AccDescr => {
            lx.pop();
            Some((line_len(rest), Some(K::Unused)))
        }
        S::AccDescrMultiline => {
            if rest.starts_with('}') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('}').unwrap_or(rest.len()), Some(K::Unused)))
        }
        S::MdString => {
            let len = run(rest, |c| c != '`' && c != '"');
            if len > 0 {
                return Some((len, Some(K::MdStr)));
            }
            rest.starts_with("`\"").then(|| {
                lx.pop();
                (2, None)
            })
        }
        S::String => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('"').unwrap_or(rest.len()), Some(K::Str)))
        }
        S::Node => {
            for close in [
                "(((", ")))", "))", "}}", "}", "(-", "-)", "((", "]]", "(", "])", "\\]", "/]", ")]", ")", "]>", "]",
            ] {
                if rest.starts_with(close) {
                    lx.pop();
                    return Some((close.len(), Some(K::NodeEnd)));
                }
            }
            open_string(lx, rest)
        }
        S::BlockArrow => {
            if let Some(r) = open_string(lx, rest) {
                return Some(r);
            }
            let after = rest.strip_prefix("]>")?;
            let gap = spaces_len(after);
            after[gap..].starts_with('(').then(|| {
                lx.begin(S::ArrowDir);
                (2 + gap + 1, None)
            })
        }
        S::ArrowDir => {
            let comma = usize::from(rest.starts_with(','));
            let lead = comma + spaces_len(&rest[comma..]);
            for dir in ["right", "left", "x", "y", "up", "down"] {
                if rest[lead..].starts_with(dir) {
                    let end = lead + dir.len();
                    return Some((end + spaces_len(&rest[end..]), Some(K::Dir)));
                }
            }
            rest.starts_with(')').then(|| {
                lx.pop();
                lx.pop();
                (1 + spaces_len(&rest[1..]), Some(K::ArrowEnd))
            })
        }
        S::LinkLabel => {
            if rest.starts_with("\"`") {
                lx.begin(S::MdString);
                return Some((2, None));
            }
            if rest.starts_with('"') {
                lx.begin(S::String);
                return Some((1, Some(K::LinkLabel)));
            }
            link(rest, false).map(|(len, kind)| {
                lx.pop();
                (len, Some(kind))
            })
        }
        S::ClassDef => {
            if let Some(len) = spaced_keyword(rest, "DEFAULT") {
                pop_then(lx, S::ClassDefId);
                return Some((len, Some(K::Unused)));
            }
            let w = run(rest, is_word);
            let gap = spaces_len(&rest[w..]);
            (w > 0 && gap > 0).then(|| {
                pop_then(lx, S::ClassDefId);
                (w + gap, Some(K::ClassDefId))
            })
        }
        S::ClassDefId | S::ClassStyle | S::StyleDefinition => {
            lx.pop();
            let kind = match state {
                S::ClassDefId => K::ClassDefStyle,
                S::ClassStyle => K::StyleClass,
                _ => K::StyleData,
            };
            Some((line_len(rest), Some(kind)))
        }
        S::Class | S::StyleStmt => ids(rest).map(|len| {
            let (next, kind) = if state == S::Class {
                (S::ClassStyle, K::ClassIds)
            } else {
                (S::StyleDefinition, K::StyleIds)
            };
            pop_then(lx, next);
            (len, Some(kind))
        }),
    }
}

/// `["][`]` and `["]` inside a node or block arrow.
fn open_string<'a>(lx: &mut Lexer<'a, S>, rest: &str) -> Rule<K> {
    if rest.starts_with("\"`") {
        lx.begin(S::MdString);
        return Some((2, None));
    }
    rest.starts_with('"').then(|| {
        lx.begin(S::String);
        (1, None)
    })
}

/// A `node`: its id, label, `typeStr` and directions.
struct Node {
    id: String,
    label: Option<String>,
    type_str: Option<String>,
    directions: Option<Vec<String>>,
}

/// `{edgeTypeStr, label}`.
struct Link {
    edge_type: String,
    label: String,
}

struct Parser<'a> {
    tokens: Tokens<'a, S, K>,
    /// The ids generated so far.
    generated: usize,
}

type Tok<'a> = Token<'a, K>;

impl<'a> Parser<'a> {
    fn peek(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.peek()
    }

    fn bump(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.bump()
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.tokens.expected(&t, what)) }
    }

    /// The id of an anonymous block: `id-` and a per-diagram counter
    /// (Mermaid's `generateId()` adds `Math.random` digits). Block ids
    /// cannot contain `-`, so it never meets a declared one.
    fn generate_id(&mut self) -> String {
        self.generated += 1;
        format!("id-{}", self.generated)
    }

    fn node(&mut self) -> Result<Node, ParseFailure> {
        let id = self.expect(K::NodeId, "a block id")?.text.to_owned();
        let t = self.peek()?;
        match t.kind {
            K::NodeStart => {
                self.bump()?;
                let label = self.expect(K::Str, "a quoted label")?.text.to_owned();
                let end = self.expect(K::NodeEnd, "the end of the block shape")?;
                Ok(Node {
                    id,
                    label: Some(label),
                    type_str: Some(format!("{}{}", t.text, end.text)),
                    directions: None,
                })
            }
            K::ArrowStart => {
                self.bump()?;
                let label = self.expect(K::Str, "a quoted label")?.text.to_owned();
                let mut dirs = vec![];
                loop {
                    let d = self.bump()?;
                    match d.kind {
                        K::Dir => {
                            // `yytext.replace(/^,\s*/, '')`, trimmed (Mermaid
                            // 13, D445: `( right , left )` draws).
                            let text = d.text.strip_prefix(',').unwrap_or(d.text);
                            dirs.push(text.trim_matches(js_space).to_owned());
                        }
                        // `yytext = ']>'`.
                        K::ArrowEnd if !dirs.is_empty() => break,
                        _ => return Err(self.tokens.expected(&d, "a block arrow direction")),
                    }
                }
                Ok(Node {
                    id,
                    label: Some(label),
                    type_str: Some(format!("{}]>", t.text)),
                    directions: Some(dirs),
                })
            }
            _ => Ok(Node {
                id,
                label: None,
                type_str: None,
                directions: None,
            }),
        }
    }

    fn link(&mut self) -> Result<Link, ParseFailure> {
        let t = self.bump()?;
        match t.kind {
            K::Link => Ok(Link {
                edge_type: t.text.to_owned(),
                label: String::new(),
            }),
            _ => {
                self.expect(K::LinkLabel, "a link label")?;
                let label = self.expect(K::Str, "a link label")?.text.to_owned();
                let end = self.expect(K::Link, "the end of the link")?;
                Ok(Link {
                    edge_type: end.text.to_owned(),
                    label,
                })
            }
        }
    }

    /// `nodeStatement`: a block, or a chain of blocks and the edges between
    /// them (Mermaid 13 declares every block and edge of `a --> b --> c`,
    /// D442; Mermaid 12 kept only an unnamed block, an undrawn edge and `c`).
    /// As in Mermaid 12, a span after the first block only counts when no
    /// link follows.
    fn node_statement(&mut self) -> Result<Item, ParseFailure> {
        let first = self.node()?;
        let width = if self.peek()?.kind == K::Size {
            let t = self.bump()?;
            span(parse_count(&t.text[1..]))
        } else {
            1
        };
        let first = Raw {
            id: Some(first.id),
            label: first.label,
            kind: type_str_to_type(first.type_str.as_deref()).to_owned(),
            directions: first.directions,
            width_in_columns: Some(width),
            ..Raw::default()
        };
        if !matches!(self.peek()?.kind, K::Link | K::StartLink) {
            return Ok(Item::One(first));
        }
        let mut prev = first.id.clone().unwrap_or_default();
        let mut raws = vec![Raw {
            width_in_columns: None,
            ..first
        }];
        while matches!(self.peek()?.kind, K::Link | K::StartLink) {
            let link = self.link()?;
            let end = self.node()?;
            let next = end.id.clone();
            raws.extend(edge(&prev, link, end));
            prev = next;
        }
        Ok(Item::Many(raws))
    }

    /// `document`: statements up to the end of the input. Composite
    /// blocks nest on an explicit stack of the open ones (each with its
    /// statements up to its `end`), so nesting depth is not bounded by the
    /// call stack.
    fn document(&mut self) -> Result<Vec<Item>, ParseFailure> {
        // The open blocks, innermost last, with their statements so far;
        // the document itself is the first and has no block.
        let mut stack: Vec<(Option<Open>, Vec<Item>)> = vec![(None, vec![])];
        loop {
            let until = if stack.len() > 1 { K::End } else { K::Eof };
            let t = self.peek()?;
            let top = &stack.last().expect("the document").1;
            if t.kind == until && !top.is_empty() {
                let (open, items) = stack.pop().expect("a document");
                let Some(open) = open else {
                    return Ok(items);
                };
                self.bump()?;
                let item = self.close(open, items)?;
                stack.last_mut().expect("the document").1.push(item);
                continue;
            }
            match self.statement()? {
                // A lone array statement is the document itself.
                Line::Item(item) => stack.last_mut().expect("the document").1.push(item),
                Line::Open(open) => stack.push((Some(open), vec![])),
            }
        }
    }

    /// The composite block `open` whose statements were `children`, after
    /// its `end`.
    fn close(&mut self, open: Open, children: Vec<Item>) -> Result<Item, ParseFailure> {
        let children = Some(Children::new(children));
        Ok(Item::One(match open {
            // `{ ...$2, type: 'composite' }`: the header's first block; the
            // rest of a chain stands beside it (Mermaid 13, D442).
            Open::Named { header } => {
                let (first, rest) = match *header {
                    Item::One(raw) => (raw, vec![]),
                    Item::Many(mut raws) => {
                        let rest = raws.split_off(1);
                        (raws.pop().unwrap_or_default(), rest)
                    }
                };
                Raw {
                    kind: "composite".into(),
                    children,
                    header_rest: rest,
                    ..first
                }
            }
            Open::Anonymous { id } => Raw {
                id: Some(id),
                kind: "composite".into(),
                label: Some(String::new()),
                children,
                ..Raw::default()
            },
        }))
    }

    /// A statement, or the opening of a composite block whose statements
    /// and `end` follow.
    fn statement(&mut self) -> Result<Line, ParseFailure> {
        let t = self.peek()?;
        let trimmed = |s: &str| s.trim_matches(js_space).to_owned();
        Ok(Line::Item(Item::One(match t.kind {
            K::NodeId => return self.node_statement().map(Line::Item),
            K::Columns => {
                self.bump()?;
                let c = t.text["columns".len()..].trim_start_matches(js_space);
                let columns = match c {
                    "auto" => -1,
                    _ => match parse_int(c).map_err(|m| failure_at(t.at, m))? {
                        // Mermaid 13 (D445); Mermaid 12 drew `NaN`.
                        0 => {
                            warn_size_invalid();
                            -1
                        }
                        n => n,
                    },
                };
                Raw {
                    kind: "column-setting".into(),
                    columns: Some(columns),
                    ..Raw::default()
                }
            }
            K::SpaceBlock => {
                self.bump()?;
                let num = match t.text.strip_prefix("space:") {
                    Some(n) => {
                        let n = parse_count(n);
                        if n > MAX_SPACE_CELLS {
                            warn_truncated();
                            MAX_SPACE_CELLS
                        } else {
                            n
                        }
                    }
                    None => 1,
                };
                Raw {
                    id: Some(self.generate_id()),
                    kind: "space".into(),
                    label: Some(String::new()),
                    width: Some(num),
                    ..Raw::default()
                }
            }
            K::IdBlock => {
                self.bump()?;
                let header = self.node_statement()?;
                return Ok(Line::Open(Open::Named { header: Box::new(header) }));
            }
            K::BlockKey => {
                self.bump()?;
                // Generated ids are numbered in source order (Mermaid 13).
                let id = self.generate_id();
                return Ok(Line::Open(Open::Anonymous { id }));
            }
            K::ClassDef => {
                self.bump()?;
                let id = self.expect(K::ClassDefId, "a class name")?;
                let css = self.expect(K::ClassDefStyle, "the class styles")?;
                Raw {
                    kind: "classDef".into(),
                    id: Some(trimmed(id.text)),
                    css: Some(trimmed(css.text)),
                    ..Raw::default()
                }
            }
            K::Class => {
                self.bump()?;
                let ids = self.expect(K::ClassIds, "block ids")?;
                let class = self.expect(K::StyleClass, "a class name")?;
                Raw {
                    kind: "applyClass".into(),
                    id: Some(trimmed(ids.text)),
                    style_class: Some(trimmed(class.text)),
                    ..Raw::default()
                }
            }
            K::Style => {
                self.bump()?;
                let ids = self.expect(K::StyleIds, "block ids")?;
                let styles = self.expect(K::StyleData, "the styles")?;
                Raw {
                    kind: "applyStyles".into(),
                    id: Some(trimmed(ids.text)),
                    styles_str: Some(trimmed(styles.text)),
                    ..Raw::default()
                }
            }
            _ => return Err(self.tokens.expected(&t, "a block statement")),
        })))
    }
}

/// A composite block whose statements are being read: `id-block` with its
/// header, or `block` with its generated id.
enum Open {
    Named { header: Box<Item> },
    Anonymous { id: String },
}

/// A line of a document: a statement, or a composite block's opening.
// A short-lived return value: boxing would allocate per line.
#[expect(clippy::large_enum_variant)]
enum Line {
    Item(Item),
    Open(Open),
}

/// `link node` after block `start`: the edge and the end block.
fn edge(start: &str, link: Link, end: Node) -> [Raw; 2] {
    let edge_type = link.edge_type;
    [
        Raw {
            id: Some(format!("{start}-{}", end.id)),
            start: Some(start.to_owned()),
            end: Some(end.id.clone()),
            label: Some(link.label),
            kind: "edge".into(),
            thickness: Some(if edge_type.contains("==") { "thick" } else { "normal" }.into()),
            pattern: Some(if edge_type.contains(".-") { "dotted" } else { "solid" }.into()),
            arrow_type_end: Some(edge_end(&edge_type).into()),
            arrow_type_start: Some(edge_start(&edge_type).into()),
            ..Raw::default()
        },
        Raw {
            id: Some(end.id),
            label: end.label,
            kind: type_str_to_type(end.type_str.as_deref()).into(),
            directions: end.directions,
            ..Raw::default()
        },
    ]
}

/// The largest span (Mermaid 13, D445).
const MAX_SPAN: i64 = 1_000;
/// The most cells of one `space:n` (Mermaid 13, D445).
const MAX_SPACE_CELLS: i64 = 100_000;

/// A span as Mermaid 13 reads it (D445): `:0` is 1 and one over
/// [`MAX_SPAN`] is the cap, each with a warning.
fn span(n: i64) -> i64 {
    if n == 0 {
        warn_size_invalid();
        1
    } else if n > MAX_SPAN {
        warn_truncated();
        MAX_SPAN
    } else {
        n
    }
}

fn warn_size_invalid() {
    crate::engine::warn(
        crate::engine::WarningKind::OutOfRangeSetting,
        "a block diagram has `columns 0` or a span `:0`; they are read as `columns auto` and `:1`",
    );
}

fn warn_truncated() {
    crate::engine::warn(
        crate::engine::WarningKind::OutOfRangeSetting,
        format!("a block diagram has a span over {MAX_SPAN} columns or a `space` over {MAX_SPACE_CELLS} cells; it is cut to that"),
    );
}

/// A digit string's value, saturating (a span or a space size, capped
/// later).
fn parse_count(s: &str) -> i64 {
    s.bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0i64, |n, d| n.saturating_mul(10).saturating_add(i64::from(d - b'0')))
}

/// `typeStr2Type(typeStr)`.
fn type_str_to_type(type_str: Option<&str>) -> &'static str {
    match type_str.unwrap_or("") {
        "[]" => "square",
        "()" => "round",
        "(())" => "circle",
        ">]" => "rect_left_inv_arrow",
        "{}" => "diamond",
        "{{}}" => "hexagon",
        "([])" => "stadium",
        "[[]]" => "subroutine",
        "[()]" => "cylinder",
        "((()))" => "doublecircle",
        "[//]" => "lean_right",
        "[\\\\]" => "lean_left",
        "[/\\]" => "trapezoid",
        "[\\/]" => "inv_trapezoid",
        "<[]>" => "block_arrow",
        _ => "na",
    }
}

/// `edgeStrToEdgeData`: the last character's end marker.
fn edge_end(s: &str) -> &'static str {
    match s.trim_matches(js_space).chars().last() {
        Some('x') => "arrow_cross",
        Some('o') => "arrow_circle",
        Some('>') => "arrow_point",
        _ => "",
    }
}

/// `edgeStrToEdgeStartData`: the first character's start marker.
fn edge_start(s: &str) -> &'static str {
    match s.trim_matches(js_space).chars().next() {
        Some('x') => "arrow_cross",
        Some('o') => "arrow_circle",
        Some('<') => "arrow_point",
        _ => "arrow_open",
    }
}

/// JavaScript `parseInt(s)` for the digit strings the lexer produces.
fn parse_int(s: &str) -> Result<i64, String> {
    let digits = run(s, |c| c.is_ascii_digit());
    let v: i64 = s[..digits].parse().map_err(|_| format!("block number {s:?} is not implemented"))?;
    // Spans and column counts beyond this would overflow the layout's
    // integer sums (and JavaScript's exact integers).
    if v > 1_000_000 {
        return Err(format!("block number {s:?} is not implemented"));
    }
    Ok(v)
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut BlockDb) -> Result<(), ParseFailure> {
    let mut p = Parser {
        tokens: Tokens::new(input, rules, K::Finish, "block diagram"),
        generated: 0,
    };
    p.expect(K::BlockKey, "`block-beta`")?;
    let document = p.document()?;
    p.expect(K::Eof, "the end of the input")?;
    let end = p.peek()?;
    if end.kind != K::Finish {
        return Err(p.tokens.expected(&end, "the end of the input"));
    }
    db.set_hierarchy(document).map_err(|e| failure_at(end.at, format!("{e:#}")))
}

#[cfg(test)]
mod tests;

//! The state diagram grammar (`stateDiagram.jison`): its lexer rules in
//! order (the first rule matching at the position wins, keywords compare
//! ASCII letters without case) with the lexer states, its `processId`
//! (an id's text from a `%%` on is lexed again; an id starting with `%%`
//! is skipped), and its statements, which build the statement tree
//! `setRootDoc` receives.
//!
//! ```text
//! start: NL* SD document $end          document: (statement | NL)*
//! statement: idStatement (DESCR | "-->" idStatement DESCR?)?
//!          | "state" NAME ("{" document "}")? | "state" "\"descr\"" "as" ID ("{" document "}")?
//!          | "state" X "<<fork>>" | … | "--" | "note" ("left of" | "right of") ID NOTE_TEXT
//!          | "note" "\"text\"" "as" ID | "classDef" ID STYLES | "style" IDS STYLES
//!          | "class" IDS CLASS | "click" idStatement (STRING | "href") STRING NL
//!          | "hide empty description" | "scale" WIDTH "width" | direction | accTitle | accDescr
//! idStatement: (ID | "[*]") (":::" ID)?
//! ```
use super::db::{Description, Doc, Link, Note, StateDb, StateStmt, Stmt};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, dot_len, line_len, run, spaces_len, word};
use crate::parse::lines::keyword;
use crate::parse::{failure_at, found, js_space, trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Nl,
    /// The lexer's end (`$end`).
    End,
    Sd,
    Click,
    Href,
    String,
    Default,
    Direction(&'static str),
    Scale,
    Width,
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultiline,
    ClassDef,
    ClassDefId,
    ClassDefStyles,
    Class,
    ClassIds,
    StyleClass,
    Style,
    StyleIds,
    StyleStyles,
    /// `<<fork>>`/`[[fork]]` and the like: the kind and the marker's length.
    Special(&'static str, usize),
    StateDescr,
    As,
    Id,
    CompositState,
    StructStart,
    StructStop,
    Note,
    LeftOf,
    RightOf,
    /// `\s*:[^:\n;]+` (`substr(2)`).
    NoteTextLine,
    /// `…\n end note` (`slice(0, -8)`).
    NoteTextBlock,
    /// A floating note's text.
    NoteTextFloating,
    HideEmpty,
    EdgeState,
    Descr,
    Arrow,
    Concurrent,
    StyleSeparator,
    /// An embedded diagram block, its body blanked: from `mermaid` to its
    /// closing `}` (Mermaid 13, ADR-15).
    Embed,
    /// `id@{ … }` folding a block.
    Fold,
    /// A token no production reads (`INVALID`, `DEFAULT_CLASSDEF_ID`), or
    /// the error a rule throws.
    Invalid,
}

/// The exclusive lexer states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cond {
    Struct,
    Scale,
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    ClassDef,
    ClassDefId,
    Class,
    ClassStyle,
    Style,
    StyleDefStyles,
    State,
    StateString,
    StateId,
    Note,
    NoteId,
    NoteText,
    FloatingNote,
    FloatingNoteId,
}

type Lx<'a> = Lexer<'a, Cond>;

/// `kw\s+`: the length.
fn spaced_kw(rest: &str, kw: &str) -> Option<usize> {
    if !keyword(rest, kw) {
        return None;
    }
    let ws = spaces_len(&rest[kw.len()..]);
    (ws > 0).then_some(kw.len() + ws)
}

/// `kw\s*` followed by `sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    if !keyword(rest, kw) {
        return None;
    }
    let at = kw.len() + spaces_len(&rest[kw.len()..]);
    rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
}

/// `processId()` on a match of `len`: `None` when it starts with `%%`
/// (skipped), else the length up to a `%%`.
fn process_id(rest: &str, len: usize) -> Option<usize> {
    match rest[..len].find("%%") {
        Some(0) => None,
        Some(i) => Some(i),
        None => Some(len),
    }
}

/// An id rule's result.
fn id_rule(rest: &str, len: usize) -> Rule<K> {
    Some(match process_id(rest, len) {
        Some(len) => (len, Some(K::Id)),
        None => (len, None),
    })
}

/// `((?!\n)\s)+`, `#[^\n]*`, `%%(?!\{)[^\n]*`: a skipped run's length.
fn skipped(rest: &str, same_line: bool) -> Option<usize> {
    if same_line {
        let len = run(rest, |c| c != '\n' && js_space(c));
        if len > 0 {
            return Some(len);
        }
    }
    if rest.starts_with('#') || (rest.starts_with("%%") && !rest[2..].starts_with('{')) {
        return Some(line_len(rest));
    }
    None
}

fn direction(rest: &str) -> Rule<K> {
    for dir in ["TB", "BT", "RL", "LR"] {
        if let Some(len) = crate::parse::jison_lex::direction_len(rest, dir, true) {
            return Some((len, Some(K::Direction(dir))));
        }
    }
    None
}

/// `classDef\s+`, `class\s+`, `style\s+`, `state\s+` (in `INITIAL` and
/// `struct`).
fn statement_keywords(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    let rules: [(&str, Cond, Option<K>); 4] = [
        ("classDef", Cond::ClassDef, Some(K::ClassDef)),
        ("class", Cond::Class, Some(K::Class)),
        ("style", Cond::Style, Some(K::Style)),
        ("state", Cond::State, None),
    ];
    for (kw, state, kind) in rules {
        if let Some(len) = spaced_kw(rest, kw) {
            lx.begin(state);
            return Some((len, kind));
        }
    }
    None
}

/// `\s*:(?:[^:\n;]|:[^:\n;])+`: the length.
fn descr(rest: &str) -> Option<usize> {
    let lead = spaces_len(rest);
    let body = rest[lead..].strip_prefix(':')?;
    let stop = |c: char| matches!(c, ':' | '\n' | ';');
    let mut chars = body.char_indices().peekable();
    let mut end = 0;
    while let Some((i, c)) = chars.next() {
        if !stop(c) {
            end = i + c.len_utf8();
        } else if c == ':' {
            match chars.peek() {
                Some(&(j, d)) if !stop(d) => {
                    chars.next();
                    end = j + d.len_utf8();
                }
                _ => break,
            }
        } else {
            break;
        }
    }
    (end > 0).then_some(lead + 1 + end)
}

/// The id, `[*]`, description, `-->` and `:::` rules (72-77; `struct`:
/// with `--`).
fn ids(rest: &str, in_struct: bool) -> Rule<K> {
    if rest.starts_with("[*]") {
        return Some((3, Some(K::EdgeState)));
    }
    let id = run(rest, |c| !matches!(c, ':' | '\n' | '-' | '{') && !js_space(c));
    if id > 0 {
        return id_rule(rest, id);
    }
    if let Some(len) = descr(rest) {
        return Some((len, Some(K::Descr)));
    }
    if rest.starts_with("-->") {
        return Some((3, Some(K::Arrow)));
    }
    if in_struct && rest.starts_with("--") {
        return Some((2, Some(K::Concurrent)));
    }
    rest.starts_with(":::").then_some((3, Some(K::StyleSeparator)))
}

/// Whether the lexer is first on its line (blanks before it).
fn line_start(lx: &Lx<'_>) -> bool {
    let start = lx.text[..lx.pos].rfind('\n').map_or(0, |i| i + 1);
    lx.text[start..lx.pos].chars().all(|c| c == ' ' || c == '\t')
}

/// An embedded diagram block (its body blanked by
/// `graph::embed::extract`): from its `mermaid` to its closing `}`; or a
/// fold, `id@{…}` up to the first `}` on the line (or its end).
fn embedded(lx: &Lx<'_>, rest: &str) -> Rule<K> {
    if !line_start(lx) {
        return None;
    }
    let line = &rest[..line_len(rest)];
    if rest.starts_with("mermaid") && crate::diagrams::graph::embed::opener(line).is_some() {
        let mut at = line.len();
        while at < rest.len() {
            let next = &rest[at + 1..];
            let len = line_len(next);
            if next[..len].trim_start().starts_with('}') {
                return Some((at + 1 + (len - next[..len].trim_start().len()) + 1, Some(K::Embed)));
            }
            at += 1 + len;
        }
        return Some((rest.len(), Some(K::Embed)));
    }
    let id = run(rest, |c| !matches!(c, '@' | '{' | '}' | ':' | '\n') && !js_space(c));
    if id > 0 && rest[id..].starts_with("@{") {
        let data = &line[id..];
        let len = data.find('}').map_or(data.len(), |i| i + 1);
        return Some((id + len, Some(K::Fold)));
    }
    None
}

fn initial(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    if let Some(r) = embedded(lx, rest) {
        return Some(r);
    }
    if rest.is_empty() {
        // `$`: a line break.
        return Some((0, Some(K::Nl)));
    }
    if word(rest, "click") {
        return Some((5, Some(K::Click)));
    }
    if word(rest, "href") {
        return Some((4, Some(K::Href)));
    }
    if let Some(body) = rest.strip_prefix('"')
        && let Some(close) = body.find('"')
    {
        return Some((close + 2, Some(K::String)));
    }
    if word(rest, "default") {
        return Some((7, Some(K::Default)));
    }
    if let Some(r) = direction(rest) {
        return Some(r);
    }
    let breaks = run(rest, |c| c == '\n');
    if breaks > 0 {
        return Some((breaks, Some(K::Nl)));
    }
    let ws = spaces_len(rest);
    if ws > 0 {
        return Some((ws, None));
    }
    if let Some(len) = skipped(rest, false) {
        return Some((len, None));
    }
    if let Some(len) = spaced_kw(rest, "scale") {
        lx.begin(Cond::Scale);
        return Some((len, Some(K::Scale)));
    }
    if let Some(len) = spaced(rest, "accTitle", ':') {
        lx.begin(Cond::AccTitle);
        return Some((len, Some(K::AccTitle)));
    }
    if let Some(len) = spaced(rest, "accDescr", ':') {
        lx.begin(Cond::AccDescr);
        return Some((len, Some(K::AccDescr)));
    }
    if let Some(len) = spaced(rest, "accDescr", '{') {
        lx.begin(Cond::AccDescrMultiline);
        return Some((len, None));
    }
    if let Some(r) = statement_keywords(lx, rest) {
        return Some(r);
    }
    if rest.starts_with('{') {
        lx.pop();
        lx.begin(Cond::Struct);
        return Some((1, Some(K::StructStart)));
    }
    if let Some(len) = spaced_kw(rest, "note") {
        lx.begin(Cond::Note);
        return Some((len, Some(K::Note)));
    }
    for header in ["stateDiagram", "stateDiagram-v2"] {
        if let Some(len) = spaced_kw(rest, header) {
            return Some((len, Some(K::Sd)));
        }
    }
    if word(rest, "hide empty description") {
        return Some((22, Some(K::HideEmpty)));
    }
    if let Some(r) = ids(rest, false) {
        return Some(r);
    }
    // `.`: one character, a line terminator excepted.
    let c = rest.chars().next().filter(|c| !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))?;
    Some((c.len_utf8(), Some(K::Invalid)))
}

fn in_struct(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    if let Some(r) = embedded(lx, rest) {
        return Some(r);
    }
    if let Some(len) = skipped(rest, true) {
        return Some((len, None));
    }
    if let Some(r) = statement_keywords(lx, rest) {
        return Some(r);
    }
    if let Some(r) = direction(rest) {
        return Some(r);
    }
    if rest.starts_with('}') {
        lx.pop();
        return Some((1, Some(K::StructStop)));
    }
    if rest.starts_with('\n') {
        return Some((1, None));
    }
    if let Some(len) = spaced_kw(rest, "note") {
        lx.begin(Cond::Note);
        return Some((len, Some(K::Note)));
    }
    ids(rest, true)
}

/// `.*<marker>` (the last marker on the line): the length.
fn special(rest: &str, marker: &str) -> Option<usize> {
    let line = &rest[..dot_len(rest)];
    let lower = line.to_ascii_lowercase();
    lower.rfind(marker).map(|i| i + marker.len())
}

fn state_rules(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    if let Some(len) = skipped(rest, true) {
        return Some((len, None));
    }
    let specials: [(&str, &str); 6] = [
        ("<<fork>>", "fork"),
        ("<<join>>", "join"),
        ("<<choice>>", "choice"),
        ("[[fork]]", "fork"),
        ("[[join]]", "join"),
        ("[[choice]]", "choice"),
    ];
    for (marker, kind) in specials {
        if let Some(len) = special(rest, marker) {
            lx.pop();
            return Some((len, Some(K::Special(kind, marker.len()))));
        }
    }
    if rest.starts_with('"') {
        lx.begin(Cond::StateString);
        return Some((1, None));
    }
    // `\s*as\s+`.
    let lead = spaces_len(rest);
    if let Some(len) = spaced_kw(&rest[lead..], "as") {
        lx.begin(Cond::StateId);
        return Some((lead + len, Some(K::As)));
    }
    // `\w+\s+\w+.*?\{`: thrown (`State name must be a single word`).
    let word_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let first = run(rest, word_char);
    if first > 0 {
        let gap = spaces_len(&rest[first..]);
        let second = run(&rest[first + gap..], word_char);
        if gap > 0 && second > 0 {
            let at = first + gap + second;
            if rest[at..at + dot_len(&rest[at..])].contains('{') {
                return Some((at, Some(K::Invalid)));
            }
        }
    }
    let name = run(rest, |c| c != '\n' && c != '{' && !js_space(c));
    if name > 0 {
        return Some((name, Some(K::CompositState)));
    }
    if rest.starts_with('\n') {
        lx.pop();
        return Some((1, None));
    }
    if rest.starts_with('{') {
        lx.pop();
        lx.begin(Cond::Struct);
        return Some((1, Some(K::StructStart)));
    }
    None
}

fn rules<'a>(lx: &mut Lx<'a>, rest: &'a str) -> Rule<K> {
    let Some(state) = lx.state() else {
        return initial(lx, rest);
    };
    let to_line = |lx: &mut Lx<'_>, kind: K| {
        lx.pop();
        Some((line_len(rest), Some(kind)))
    };
    match state {
        Cond::Struct => in_struct(lx, rest),
        Cond::Scale => {
            let digits = run(rest, |c| c.is_ascii_digit());
            if digits > 0 {
                return Some((digits, Some(K::Width)));
            }
            let ws = spaces_len(rest);
            (ws > 0 && word(&rest[ws..], "width")).then(|| {
                lx.pop();
                (ws + 5, None)
            })
        }
        Cond::AccTitle => to_line(lx, K::AccTitleValue),
        Cond::AccDescr => to_line(lx, K::AccDescrValue),
        Cond::AccDescrMultiline => {
            if rest.starts_with('}') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('}').unwrap_or(rest.len()), Some(K::AccDescrMultiline)))
        }
        Cond::ClassDef => {
            if let Some(len) = spaced_kw(rest, "DEFAULT") {
                lx.pop();
                lx.begin(Cond::ClassDefId);
                return Some((len, Some(K::Invalid)));
            }
            let w = run(rest, |c| c.is_ascii_alphanumeric() || c == '_');
            let ws = spaces_len(&rest[w..]);
            (w > 0 && ws > 0).then(|| {
                lx.pop();
                lx.begin(Cond::ClassDefId);
                (w + ws, Some(K::ClassDefId))
            })
        }
        Cond::ClassDefId => to_line(lx, K::ClassDefStyles),
        Cond::Class => {
            // `(\w+)+((,\s*\w+)*)`.
            let w = |s: &str| run(s, |c| c.is_ascii_alphanumeric() || c == '_');
            let mut len = w(rest);
            if len == 0 {
                return None;
            }
            while rest[len..].starts_with(',') {
                let gap = spaces_len(&rest[len + 1..]);
                let next = w(&rest[len + 1 + gap..]);
                if next == 0 {
                    break;
                }
                len += 1 + gap + next;
            }
            lx.pop();
            lx.begin(Cond::ClassStyle);
            Some((len, Some(K::ClassIds)))
        }
        Cond::ClassStyle => to_line(lx, K::StyleClass),
        Cond::Style => {
            let ids = run(rest, |c| c.is_ascii_alphanumeric() || c == '_' || c == ',');
            let ws = spaces_len(&rest[ids..]);
            (ids > 0 && ws > 0).then(|| {
                lx.pop();
                lx.begin(Cond::StyleDefStyles);
                (ids + ws, Some(K::StyleIds))
            })
        }
        Cond::StyleDefStyles => to_line(lx, K::StyleStyles),
        Cond::State => state_rules(lx, rest),
        Cond::StateString => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('"').unwrap_or(rest.len()), Some(K::StateDescr)))
        }
        Cond::StateId => {
            let len = rest.find(['\n', '{']).unwrap_or(rest.len());
            let r = id_rule(rest, len);
            if r.is_some_and(|r| r.1.is_some()) {
                lx.pop();
            }
            r
        }
        Cond::Note => {
            for (kw, kind) in [("left of", K::LeftOf), ("right of", K::RightOf)] {
                if word(rest, kw) {
                    lx.pop();
                    lx.begin(Cond::NoteId);
                    return Some((kw.len(), Some(kind)));
                }
            }
            rest.starts_with('"').then(|| {
                lx.pop();
                lx.begin(Cond::FloatingNote);
                (1, None)
            })
        }
        Cond::FloatingNote => {
            // `\s*as\s*`.
            let lead = spaces_len(rest);
            if keyword(&rest[lead..], "as") {
                lx.pop();
                lx.begin(Cond::FloatingNoteId);
                let len = lead + 2 + spaces_len(&rest[lead + 2..]);
                return Some((len, Some(K::As)));
            }
            if rest.starts_with('"') {
                return Some((1, None));
            }
            Some((rest.find('"').unwrap_or(rest.len()), Some(K::NoteTextFloating)))
        }
        Cond::FloatingNoteId => {
            let r = id_rule(rest, line_len(rest));
            if r.is_some_and(|r| r.1.is_some()) {
                lx.pop();
            }
            r
        }
        Cond::NoteId => {
            // `\s*[^:\n\s\-]+`.
            let lead = spaces_len(rest);
            let id = run(&rest[lead..], |c| !matches!(c, ':' | '\n' | '-') && !js_space(c));
            if id == 0 {
                return None;
            }
            let r = id_rule(rest, lead + id);
            if r.is_some_and(|r| r.1.is_some()) {
                lx.pop();
                lx.begin(Cond::NoteText);
            }
            r
        }
        Cond::NoteText => {
            // `\s*:[^:\n;]+`.
            let lead = spaces_len(rest);
            if let Some(body) = rest[lead..].strip_prefix(':') {
                let len = body.find([':', '\n', ';']).unwrap_or(body.len());
                if len > 0 {
                    lx.pop();
                    return Some((lead + 1 + len, Some(K::NoteTextLine)));
                }
            }
            // `[\s\S]*?\n\s*end note\b`.
            for (i, _) in rest.match_indices('\n') {
                let at = i + 1 + spaces_len(&rest[i + 1..]);
                if word(&rest[at..], "end note") {
                    lx.pop();
                    return Some((at + 8, Some(K::NoteTextBlock)));
                }
            }
            None
        }
    }
}

type Tok<'a> = Token<'a, K>;

/// `String.prototype.substr(2)`: from the third UTF-16 unit (a split pair
/// would leave a lone surrogate, which a Rust string cannot hold).
fn substr2(s: &str) -> Option<&str> {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        if units == 2 {
            return Some(&s[i..]);
        }
        units += c.len_utf16();
        if units > 2 {
            return None;
        }
    }
    Some("")
}

struct Parser<'a> {
    tokens: Tokens<'a, Cond, K>,
}

impl<'a> Parser<'a> {
    fn peek(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.peek()
    }

    fn bump(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.bump()
    }

    fn at(&mut self, kind: K) -> Result<bool, ParseFailure> {
        Ok(self.peek()?.kind == kind)
    }

    fn error(&self, t: &Tok<'_>, what: &str) -> ParseFailure {
        let found = match t.kind {
            K::End => "the end of the input".into(),
            _ => found(&self.tokens.text()[t.at..]),
        };
        failure_at(t.at, format!("expected {what}, found {found}"))
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.error(&t, what)) }
    }

    /// `idStatement`.
    fn id_statement(&mut self) -> Result<StateStmt, ParseFailure> {
        let t = self.bump()?;
        if !matches!(t.kind, K::Id | K::EdgeState) {
            return Err(self.error(&t, "a state id"));
        }
        let classes = if self.at(K::StyleSeparator)? {
            self.bump()?;
            Some(vec![trim(self.expect(K::Id, "a class name")?.text).to_owned()])
        } else {
            None
        };
        Ok(StateStmt {
            id: trim(t.text).to_owned(),
            kind: Some("default".into()),
            description: Some(Description::One(String::new())),
            classes,
            at: Some(t.at),
            ..StateStmt::default()
        })
    }

    /// Whether a composite state's `STRUCT_START document STRUCT_STOP`
    /// follows; consumes the `{`.
    fn body(&mut self) -> Result<bool, ParseFailure> {
        if !self.at(K::StructStart)? {
            return Ok(false);
        }
        self.bump()?;
        Ok(true)
    }

    /// The lines up to the end of the input, consumed. Composite states
    /// nest on an explicit stack of the open ones (each with its lines up
    /// to its `}`), so nesting depth is not bounded by the call stack.
    fn document(&mut self, db: &mut StateDb) -> Result<Vec<Stmt>, ParseFailure> {
        // The open composite states, innermost last, with their lines so
        // far; the document itself is the first and has no state.
        let mut stack: Vec<(Option<StateStmt>, Vec<Stmt>)> = vec![(None, vec![])];
        loop {
            let until = if stack.len() > 1 { K::StructStop } else { K::End };
            let t = self.peek()?;
            if t.kind == until {
                self.bump()?;
                let (state, doc) = stack.pop().expect("an open document");
                let Some(state) = state else {
                    return Ok(doc);
                };
                let parent = &mut stack.last_mut().expect("the document").1;
                parent.push(Stmt::State(StateStmt {
                    doc: Some(Doc::new(doc)),
                    ..state
                }));
                continue;
            }
            if t.kind == K::Nl {
                self.bump()?;
                continue;
            }
            // `if ($$[$0] != 'nl') push`.
            match self.statement(db)? {
                Line::Stmt(Stmt::Other(s)) if s == "nl" => {}
                Line::Stmt(stmt) => stack.last_mut().expect("the document").1.push(stmt),
                Line::Composite(state) => stack.push((Some(state), vec![])),
            }
        }
    }

    fn statement(&mut self, db: &mut StateDb) -> Result<Line, ParseFailure> {
        let t = self.peek()?;
        let fail = |m: String| failure_at(t.at, m);
        // A `state` statement's token starts after its keyword: the
        // statement starts with the line's text.
        let at = match t.kind {
            K::CompositState | K::StateDescr => {
                let text = self.tokens.text();
                let line = text[..t.at].rfind('\n').map_or(0, |i| i + 1);
                line + (text[line..t.at].len() - text[line..t.at].trim_start().len())
            }
            _ => t.at,
        };
        let state = |id: String, kind: &str| StateStmt {
            id,
            kind: Some(kind.to_owned()),
            at: Some(at),
            ..StateStmt::default()
        };
        if matches!(t.kind, K::Id | K::EdgeState) {
            let mut first = self.id_statement()?;
            if self.at(K::Descr)? {
                let d = self.bump()?;
                first.description = Some(Description::One(db.trim_colon(trim(d.text))));
                return Ok(Line::Stmt(Stmt::State(first)));
            }
            if !self.at(K::Arrow)? {
                return Ok(Line::Stmt(Stmt::State(first)));
            }
            self.bump()?;
            let second = self.id_statement()?;
            let description = if self.at(K::Descr)? {
                Some(db.trim_colon(trim(self.bump()?.text)))
            } else {
                None
            };
            return Ok(Line::Stmt(Stmt::Relation {
                state1: first,
                state2: second,
                description,
            }));
        }
        self.bump()?;
        Ok(Line::Stmt(match t.kind {
            K::ClassDef => {
                let id = self.expect(K::ClassDefId, "a class name")?;
                let styles = self.expect(K::ClassDefStyles, "styles")?;
                Stmt::ClassDef {
                    id: trim(id.text).to_owned(),
                    classes: trim(styles.text).to_owned(),
                }
            }
            K::Style => {
                let ids = self.expect(K::StyleIds, "state ids")?;
                let styles = self.expect(K::StyleStyles, "styles")?;
                Stmt::Style {
                    id: trim(ids.text).to_owned(),
                    style_class: trim(styles.text).to_owned(),
                }
            }
            K::Class => {
                let ids = self.expect(K::ClassIds, "state ids")?;
                let class = self.expect(K::StyleClass, "a class name")?;
                Stmt::ApplyClass {
                    id: trim(ids.text).to_owned(),
                    style_class: trim(class.text).to_owned(),
                }
            }
            K::HideEmpty => Stmt::Other(t.text.to_owned()),
            K::Scale => {
                self.expect(K::Width, "a width")?;
                Stmt::Other(t.text.to_owned())
            }
            K::CompositState => {
                if self.body()? {
                    return Ok(Line::Composite(StateStmt {
                        description: Some(Description::One(String::new())),
                        ..state(t.text.to_owned(), "default")
                    }));
                }
                Stmt::Other(t.text.to_owned())
            }
            K::StateDescr => {
                self.expect(K::As, "`as`")?;
                let id = self.expect(K::Id, "a state id")?.text;
                if self.body()? {
                    return Ok(Line::Composite(StateStmt {
                        description: Some(Description::One(t.text.to_owned())),
                        ..state(id.to_owned(), "default")
                    }));
                } else {
                    let first = trim(t.text).to_owned();
                    let description = match id.split_once(':') {
                        Some((id, rest)) => {
                            let second = rest.split(':').next().unwrap_or("");
                            return Ok(Line::Stmt(Stmt::State(StateStmt {
                                description: Some(Description::Many(vec![first, second.to_owned()])),
                                ..state(id.to_owned(), "default")
                            })));
                        }
                        None => Description::One(first),
                    };
                    Stmt::State(StateStmt {
                        description: Some(description),
                        ..state(id.to_owned(), "default")
                    })
                }
            }
            K::Special(kind, marker) => {
                let id = trim(&t.text[..t.text.len() - marker]).to_owned();
                Stmt::State(state(id, kind))
            }
            K::Concurrent => Stmt::State(state(db.get_divider_id(), "divider")),
            K::Note => {
                let next = self.bump()?;
                match next.kind {
                    K::LeftOf | K::RightOf => {
                        let id = self.expect(K::Id, "a state id")?.text;
                        let text = self.bump()?;
                        let text = match text.kind {
                            K::NoteTextLine => substr2(text.text).ok_or_else(|| failure_at(text.at, "a note text splitting a surrogate pair"))?,
                            K::NoteTextBlock => &text.text[..text.text.len() - 8],
                            _ => return Err(self.error(&text, "`:` and a note text")),
                        };
                        Stmt::State(StateStmt {
                            id: trim(id).to_owned(),
                            note: Some(Note {
                                position: Some(trim(next.text).to_owned()),
                                text: trim(text).to_owned(),
                            }),
                            at: Some(t.at),
                            ..StateStmt::default()
                        })
                    }
                    K::NoteTextFloating => {
                        self.expect(K::As, "`as`")?;
                        self.expect(K::Id, "a note id")?;
                        Stmt::Other(t.text.to_owned())
                    }
                    _ => return Err(self.error(&next, "`left of`, `right of` or a note text")),
                }
            }
            K::Embed => {
                let line = &t.text[..line_len(t.text)];
                let Some(id) = crate::diagrams::graph::embed::opener(line) else {
                    return Err(self.error(&t, "an embedded diagram block"));
                };
                if db.embeds.iter().any(|(e, _)| e == id) {
                    return Err(fail(format!(
                        "Duplicate block id `{id}`: another `mermaid {id}` block has it. Give each block its own id."
                    )));
                }
                let title = crate::diagrams::graph::embed::opener_title(line).filter(|t| !t.is_empty());
                db.embeds.push((id.to_owned(), title));
                Stmt::State(StateStmt {
                    description: Some(Description::One(String::new())),
                    ..state(id.to_owned(), "default")
                })
            }
            K::Fold => {
                let (id, data) = t.text.split_once("@{").expect("a fold token");
                let collapsed = data
                    .strip_suffix('}')
                    .and_then(|d| d.trim().strip_prefix("view"))
                    .and_then(|d| d.trim_start().strip_prefix(':'))
                    .map(|v| v.trim().trim_matches(['"', '\'']))
                    == Some("collapsed");
                if !data.ends_with('}') {
                    return Err(fail("Unclosed `@{`: add `}` at the end of the line to close it.".into()));
                }
                if !collapsed {
                    return Err(fail(
                        "`@{ … }` in a state diagram takes only `view: collapsed`, which folds a `mermaid` block.".into(),
                    ));
                }
                db.folds.push((id.to_owned(), t.at));
                Stmt::Other(t.text.to_owned())
            }
            K::Direction(dir) => Stmt::Dir(dir.to_owned()),
            K::AccTitle | K::AccDescr | K::AccDescrMultiline => {
                let value = match t.kind {
                    K::AccTitle => self.expect(K::AccTitleValue, "an accessible title")?,
                    K::AccDescr => self.expect(K::AccDescrValue, "an accessible description")?,
                    _ => t,
                };
                let text = trim(value.text).to_owned();
                if t.kind == K::AccTitle {
                    db.set_acc_title(&text)
                } else {
                    db.set_acc_description(&text)
                }
                .map_err(fail)?;
                Stmt::Other(text)
            }
            K::Click => {
                let target = self.id_statement()?;
                let next = self.bump()?;
                let (url, tooltip) = match next.kind {
                    K::String => {
                        let tooltip = self.expect(K::String, "a tooltip")?;
                        (next.text, tooltip.text)
                    }
                    K::Href => (self.expect(K::String, "a link")?.text, ""),
                    _ => return Err(self.error(&next, "a string or `href`")),
                };
                self.expect(K::Nl, "a line break")?;
                Stmt::Click(Link {
                    state: target.id,
                    url: url.to_owned(),
                    tooltip: tooltip.to_owned(),
                })
            }
            _ => return Err(self.error(&t, "a statement")),
        }))
    }
}

/// A line of a document: a statement, or the opening of a composite state
/// (without its document) whose lines and `}` follow.
// A short-lived return value: boxing would allocate per line.
#[cfg_attr(target_pointer_width = "64", expect(clippy::large_enum_variant))]
enum Line {
    Stmt(Stmt),
    Composite(StateStmt),
}

/// Parses the parser input into `db` (`setRootDoc` with the statement
/// tree).
pub(super) fn parse(input: &str, db: &mut StateDb) -> Result<(), ParseFailure> {
    let mut p = Parser {
        tokens: Tokens::new(input, rules, K::End, "state diagram"),
    };
    while p.at(K::Nl)? {
        p.bump()?;
    }
    let header = p.expect(K::Sd, "`stateDiagram`")?;
    let doc = p.document(db)?;
    db.set_root_doc(doc).map_err(|m| failure_at(header.at, m))
}

#[cfg(test)]
mod tests;

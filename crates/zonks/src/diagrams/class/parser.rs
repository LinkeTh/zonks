//! The class diagram grammar (`classDiagram.jison`): its lexer rules in
//! order (the first rule matching at the position wins; the grammar is
//! case-sensitive) with the lexer states, and its statements.
//!
//! ```text
//! start: "classDiagram" NEWLINE statement (NEWLINE statement)* NEWLINE? EOF
//! statement: className STR? relation STR? className LABEL? | className LABEL?
//!          | "namespace" namespaceName label? "{" NEWLINE? item (NEWLINE item)* NEWLINE? "}"
//!          | "class" className label? (":::" alnum | "<<" alnum ">>")? ("{" MEMBER* "}")?
//!          | "<<" alnum ">>" className | click | "style" ALPHA styles
//!          | "cssClass" STR ALPHA | ("note for" className | "note") STR
//!          | "classDef" ALPHA ("," ALPHA)* styles | direction | accTitle | accDescr
//! item: class statement | note | namespace
//! className: alnum ("."? alnum)* (BQUOTE_STR | alnum) GENERICTYPE?
//! relation: relationType? ("--" | "..") relationType?
//! ```
use super::db::{ClassDb, End, Relation};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, line_len, run, spaces_len};
use crate::parse::{failure_at, found, js_space, trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Header,
    Newline,
    /// The `$` rule's token.
    Eof,
    /// The lexer's end (`$end`).
    End,
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultiline,
    Direction(&'static str),
    Str,
    Style,
    ClassDef,
    Namespace,
    Class,
    StructStart,
    StructStop,
    Member,
    CssClass,
    Callback,
    Link,
    Click,
    NoteFor,
    Note,
    AnnotationStart,
    AnnotationEnd,
    Href,
    GenericType,
    BquoteStr,
    LinkTarget,
    RelationType(u8),
    LineType(u8),
    Label,
    StyleSeparator,
    Minus,
    Dot,
    Colon,
    Comma,
    Brkt,
    Pct,
    Alpha,
    Sqs,
    Sqe,
    UnicodeText,
    Space,
    CallbackName,
    CallbackArgs,
    /// A token no production reads (`PLUS`, `EQUALS`, `PUNCTUATION`,
    /// `EDGE_STATE`, `EOF_IN_STRUCT`, `OPEN_IN_STRUCT`).
    Invalid,
}

impl K {
    /// `alphaNumToken`.
    fn alnum(self) -> bool {
        matches!(self, K::UnicodeText | K::Alpha | K::Minus)
    }

    fn class_name(self) -> bool {
        self.alnum() || self == K::BquoteStr
    }

    /// `styleComponent` (of the produced tokens).
    fn style(self) -> bool {
        matches!(self, K::Alpha | K::Colon | K::Space | K::Brkt | K::Style | K::Pct | K::Label)
    }

    fn relation(self) -> bool {
        matches!(self, K::RelationType(_) | K::LineType(_))
    }
}

/// The exclusive lexer states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    CallbackName,
    CallbackArgs,
    String,
    Generic,
    BqString,
    Class,
    ClassBody,
    Namespace,
    NamespaceBody,
}

type Lx<'a> = Lexer<'a, State>;

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `kw\b` (case-sensitive).
fn word(rest: &str, kw: &str) -> bool {
    rest.starts_with(kw) && !rest[kw.len()..].chars().next().is_some_and(word_char)
}

/// `kw\s*` followed by `sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    let after = rest.strip_prefix(kw)?;
    let at = kw.len() + spaces_len(after);
    rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
}

/// `\s*(\r?\n)+`: the white space up to its last line feed.
fn breaks(rest: &str) -> Option<usize> {
    let ws = spaces_len(rest);
    rest[..ws].rfind('\n').map(|i| i + 1)
}

/// Rules 50-58, which every state shares.
fn keywords(rest: &str) -> Option<(usize, K)> {
    const WORDS: [(&str, K); 6] = [
        ("cssClass", K::CssClass),
        ("callback", K::Callback),
        ("link", K::Link),
        ("click", K::Click),
        ("note for", K::NoteFor),
        ("note", K::Note),
    ];
    for (kw, kind) in WORDS {
        if word(rest, kw) {
            return Some((kw.len(), kind));
        }
    }
    if rest.starts_with("<<") {
        return Some((2, K::AnnotationStart));
    }
    if rest.starts_with(">>") {
        return Some((2, K::AnnotationEnd));
    }
    word(rest, "href").then_some((4, K::Href))
}

/// The shared rules from 61 on (`initial`: with `INITIAL`'s own `:`, `,`
/// and `#`).
fn tail(lx: &mut Lx<'_>, rest: &str, initial: bool) -> Rule<K> {
    let Some(first) = rest.chars().next() else {
        return Some((0, Some(K::Eof)));
    };
    match first {
        '~' => {
            lx.begin(State::Generic);
            return Some((1, None));
        }
        '`' => {
            lx.begin(State::BqString);
            return Some((1, None));
        }
        _ => {}
    }
    for target in ["_self", "_blank", "_parent", "_top"] {
        if word(rest, target) {
            return Some((target.len(), Some(K::LinkTarget)));
        }
    }
    // `\s*<\|`, `\s*\|>`, `\s*>`, `\s*<`, `\s*\*`, `\s*o\b`, `\s*\(\)`.
    let lead = spaces_len(rest);
    let after = &rest[lead..];
    let relations: [(&str, u8); 7] = [("<|", 1), ("|>", 1), (">", 3), ("<", 3), ("*", 2), ("o", 0), ("()", 4)];
    for (symbol, kind) in relations {
        if after.starts_with(symbol) && (symbol != "o" || word(after, "o")) {
            return Some((lead + symbol.len(), Some(K::RelationType(kind))));
        }
    }
    if rest.starts_with("--") {
        return Some((2, Some(K::LineType(0))));
    }
    if rest.starts_with("..") {
        return Some((2, Some(K::LineType(1))));
    }
    if let Some(label) = rest.strip_prefix(':') {
        let len = label.find([':', '\n', ';']).unwrap_or(label.len());
        if len > 0 {
            return Some((1 + len, Some(K::Label)));
        }
        if rest.starts_with(":::") {
            return Some((3, Some(K::StyleSeparator)));
        }
    }
    let kind = match first {
        '-' => K::Minus,
        '.' => K::Dot,
        '+' => K::Invalid,
        ':' if initial => K::Colon,
        ',' if initial => K::Comma,
        '#' if initial => K::Brkt,
        '%' => K::Pct,
        '=' => K::Invalid,
        c if word_char(c) => return Some((run(rest, word_char), Some(K::Alpha))),
        '[' => K::Sqs,
        ']' => K::Sqe,
        '!' | '"' | '#' | '$' | '&' | '\'' | '*' | ',' | '?' | '\\' | '/' => K::Invalid,
        c if crate::parse::letters::letter(c) => K::UnicodeText,
        c if js_space(c) => K::Space,
        _ => return None,
    };
    Some((first.len_utf8(), Some(kind)))
}

/// `"` (rule 26, in every state): a string.
fn quote(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    rest.starts_with('"').then(|| {
        lx.begin(State::String);
        (1, None)
    })
}

/// Keywords and the shared rules.
fn shared(lx: &mut Lx<'_>, rest: &str, initial: bool) -> Rule<K> {
    if let Some((len, kind)) = keywords(rest) {
        return Some((len, Some(kind)));
    }
    tail(lx, rest, initial)
}

fn initial(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    for dir in ["TB", "BT", "RL", "LR"] {
        if let Some(len) = crate::parse::jison_lex::direction_len(rest, dir, false) {
            return Some((len, Some(K::Direction(dir))));
        }
    }
    // `%%[^\n]*(\r?\n?)+`.
    if rest.starts_with("%%") {
        let line = line_len(rest);
        return Some((line + run(&rest[line..], |c| matches!(c, '\r' | '\n')), None));
    }
    if let Some(len) = spaced(rest, "accTitle", ':') {
        lx.begin(State::AccTitle);
        return Some((len, Some(K::AccTitle)));
    }
    if let Some(len) = spaced(rest, "accDescr", ':') {
        lx.begin(State::AccDescr);
        return Some((len, Some(K::AccDescr)));
    }
    if let Some(len) = spaced(rest, "accDescr", '{') {
        lx.begin(State::AccDescrMultiline);
        return Some((len, None));
    }
    if let Some(len) = breaks(rest) {
        return Some((len, Some(K::Newline)));
    }
    let ws = spaces_len(rest);
    if ws > 0 {
        return Some((ws, None));
    }
    for header in ["classDiagram-v2", "classDiagram"] {
        if word(rest, header) {
            return Some((header.len(), Some(K::Header)));
        }
    }
    if rest.starts_with("[*]") {
        return Some((3, Some(K::Invalid)));
    }
    // `call[\s]+`.
    if let Some(after) = rest.strip_prefix("call") {
        let ws = spaces_len(after);
        if ws > 0 {
            lx.begin(State::CallbackName);
            return Some((4 + ws, None));
        }
    }
    if let Some(r) = quote(lx, rest) {
        return Some(r);
    }
    if word(rest, "style") {
        return Some((5, Some(K::Style)));
    }
    if word(rest, "classDef") {
        return Some((8, Some(K::ClassDef)));
    }
    if word(rest, "namespace") {
        lx.begin(State::Namespace);
        return Some((9, Some(K::Namespace)));
    }
    if word(rest, "class") {
        lx.begin(State::Class);
        return Some((5, Some(K::Class)));
    }
    shared(lx, rest, true)
}

fn rules<'a>(lx: &mut Lx<'a>, rest: &'a str) -> Rule<K> {
    let Some(state) = lx.state() else {
        return initial(lx, rest);
    };
    match state {
        State::AccTitle | State::AccDescr => {
            lx.pop();
            let kind = if state == State::AccTitle { K::AccTitleValue } else { K::AccDescrValue };
            Some((line_len(rest), Some(kind)))
        }
        State::AccDescrMultiline => {
            if rest.starts_with('}') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('}').unwrap_or(rest.len()), Some(K::AccDescrMultiline)))
        }
        State::CallbackName => {
            if let Some(after) = rest.strip_prefix('(') {
                let ws = spaces_len(after);
                lx.pop();
                if after[ws..].starts_with(')') {
                    return Some((ws + 2, None));
                }
                lx.begin(State::CallbackArgs);
                return Some((1, None));
            }
            Some((rest.find('(').unwrap_or(rest.len()), Some(K::CallbackName)))
        }
        State::CallbackArgs => {
            if rest.starts_with(')') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find(')').unwrap_or(rest.len()), Some(K::CallbackArgs)))
        }
        State::String => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('"').unwrap_or(rest.len()), Some(K::Str)))
        }
        State::Generic => {
            if let Some(r) = quote(lx, rest) {
                return Some(r);
            }
            if let Some((len, kind)) = keywords(rest) {
                return Some((len, Some(kind)));
            }
            if rest.starts_with('~') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('~').unwrap_or(rest.len()), Some(K::GenericType)))
        }
        State::BqString => {
            if let Some(r) = quote(lx, rest) {
                return Some(r);
            }
            if let Some((len, kind)) = keywords(rest) {
                return Some((len, Some(kind)));
            }
            if rest.starts_with('~') {
                lx.begin(State::Generic);
                return Some((1, None));
            }
            if rest.starts_with('`') {
                lx.pop();
                return Some((1, None));
            }
            let len = rest.find('`').unwrap_or(rest.len());
            if len > 0 {
                return Some((len, Some(K::BquoteStr)));
            }
            tail(lx, rest, false)
        }
        State::Class => {
            if let Some(r) = quote(lx, rest) {
                return Some(r);
            }
            if let Some(len) = breaks(rest) {
                lx.pop();
                return Some((len, Some(K::Newline)));
            }
            let ws = spaces_len(rest);
            if ws > 0 {
                return Some((ws, None));
            }
            if rest.starts_with('}') {
                lx.pop();
                lx.pop();
                return Some((1, Some(K::StructStop)));
            }
            if rest.starts_with('{') {
                lx.begin(State::ClassBody);
                return Some((1, Some(K::StructStart)));
            }
            shared(lx, rest, false)
        }
        State::ClassBody => {
            if let Some(r) = quote(lx, rest) {
                return Some(r);
            }
            match rest.chars().next() {
                Some('}') => {
                    lx.pop();
                    Some((1, Some(K::StructStop)))
                }
                None | Some('{') => Some((usize::from(!rest.is_empty()), Some(K::Invalid))),
                Some('\n') => Some((1, None)),
                Some(_) if rest.starts_with("[*]") => Some((3, Some(K::Invalid))),
                Some(_) => Some((rest.find(['{', '}', '\n']).unwrap_or(rest.len()), Some(K::Member))),
            }
        }
        State::Namespace | State::NamespaceBody => {
            if let Some(r) = quote(lx, rest) {
                return Some(r);
            }
            if word(rest, "namespace") {
                lx.begin(State::Namespace);
                return Some((9, Some(K::Namespace)));
            }
            if state == State::Namespace {
                if let Some(len) = breaks(rest) {
                    lx.pop();
                    return Some((len, Some(K::Newline)));
                }
                let ws = spaces_len(rest);
                if ws > 0 {
                    return Some((ws, None));
                }
                if rest.starts_with('{') {
                    lx.begin(State::NamespaceBody);
                    return Some((1, Some(K::StructStart)));
                }
                if rest.starts_with('}') {
                    // `this.popState(); this.less(0)`: lexed again.
                    lx.pop();
                    return Some((0, None));
                }
            } else {
                if rest.starts_with('}') {
                    lx.pop();
                    return Some((1, Some(K::StructStop)));
                }
                if rest.is_empty() {
                    return Some((0, Some(K::Invalid)));
                }
                if let Some(len) = breaks(rest) {
                    return Some((len, Some(K::Newline)));
                }
                let ws = spaces_len(rest);
                if ws > 0 {
                    return Some((ws, None));
                }
                if rest.starts_with("[*]") {
                    return Some((3, Some(K::Invalid)));
                }
                if word(rest, "class") {
                    lx.begin(State::Class);
                    return Some((5, Some(K::Class)));
                }
            }
            shared(lx, rest, false)
        }
    }
}

type Tok<'a> = Token<'a, K>;

struct Parser<'a> {
    tokens: Tokens<'a, State, K>,
}

/// A namespace being read: where it starts, its id, and its classes and
/// notes so far.
struct OpenNamespace {
    start: usize,
    id: String,
    classes: Vec<String>,
    notes: Vec<String>,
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
        let at = if t.kind == K::Str { t.at - 1 } else { t.at };
        let found = match t.kind {
            K::Eof | K::End => "the end of the input".into(),
            K::Str => "a string".into(),
            _ => found(&self.tokens.text()[t.at..]),
        };
        failure_at(at, format!("expected {what}, found {found}"))
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.error(&t, what)) }
    }

    fn alnum(&mut self) -> Result<&'a str, ParseFailure> {
        let t = self.bump()?;
        if t.kind.alnum() { Ok(t.text) } else { Err(self.error(&t, "a name")) }
    }

    /// `className` (`generic`: a `GENERICTYPE` may end it; `namespaceName`
    /// has none).
    fn name(&mut self, generic: bool) -> Result<String, ParseFailure> {
        let mut out = String::new();
        loop {
            let t = self.bump()?;
            if !t.kind.class_name() {
                return Err(self.error(&t, "a class name"));
            }
            out.push_str(t.text);
            let next = self.peek()?.kind;
            if generic && next == K::GenericType {
                out = format!("{out}~{}~", self.bump()?.text);
                return Ok(out);
            }
            if t.kind == K::BquoteStr {
                return Ok(out);
            }
            if next == K::Dot {
                self.bump()?;
                out.push('.');
            } else if !next.class_name() {
                return Ok(out);
            }
        }
    }

    /// `classLabel`: `[` STR `]`, if the input continues with it.
    fn label(&mut self) -> Result<Option<String>, ParseFailure> {
        if !self.at(K::Sqs)? {
            return Ok(None);
        }
        self.bump()?;
        let s = self.expect(K::Str, "a label string")?.text.to_owned();
        self.expect(K::Sqe, "`]`")?;
        Ok(Some(s))
    }

    /// `{` `members` `}` (or `{}` when `empty`), after the class's other
    /// actions: the members in their order.
    fn members(&mut self, empty: bool) -> Result<Vec<String>, ParseFailure> {
        self.expect(K::StructStart, "`{`")?;
        let mut members = vec![];
        while self.at(K::Member)? {
            members.push(self.bump()?.text.to_owned());
        }
        let t = self.bump()?;
        if t.kind != K::StructStop || (members.is_empty() && !empty) {
            return Err(self.error(&t, "a member or `}`"));
        }
        Ok(members)
    }

    /// `stylesOpt`.
    fn styles(&mut self) -> Result<Vec<String>, ParseFailure> {
        let mut styles = vec![];
        loop {
            let t = self.bump()?;
            if !t.kind.style() {
                return Err(self.error(&t, "a style"));
            }
            let mut style = t.text.to_owned();
            while self.peek()?.kind.style() {
                style.push_str(self.bump()?.text);
            }
            styles.push(style);
            if !self.at(K::Comma)? {
                return Ok(styles);
            }
            self.bump()?;
        }
    }

    /// `relationType? lineType relationType?`.
    fn relation(&mut self) -> Result<(End, End, u8), ParseFailure> {
        let mut t = self.bump()?;
        let mut type1 = End::None;
        if let K::RelationType(n) = t.kind {
            type1 = End::Type(n);
            t = self.bump()?;
        }
        let K::LineType(line) = t.kind else {
            return Err(self.error(&t, "`--` or `..`"));
        };
        let mut type2 = End::None;
        if let K::RelationType(n) = self.peek()?.kind {
            self.bump()?;
            type2 = End::Type(n);
        }
        Ok((type1, type2, line))
    }

    /// A `class` statement: the class name.
    fn class_statement(&mut self, db: &mut ClassDb) -> Result<String, ParseFailure> {
        let start = self.expect(K::Class, "`class`")?;
        db.offset = start.at;
        let fail = |m: String| failure_at(start.at, m);
        let name = self.name(true)?;
        let label = self.label()?;
        db.add_class(&name).map_err(fail)?;
        if let Some(label) = label {
            db.set_class_label(&name, &label).map_err(fail)?;
        }
        let t = self.peek()?;
        let members = match t.kind {
            K::StyleSeparator => {
                self.bump()?;
                let class = self.alnum()?;
                db.set_css_class(&name, class).map_err(fail)?;
                if self.at(K::StructStart)? { self.members(false)? } else { vec![] }
            }
            K::AnnotationStart => {
                self.bump()?;
                let annotation = self.alnum()?;
                self.expect(K::AnnotationEnd, "`>>`")?;
                db.add_annotation(&name, annotation).map_err(fail)?;
                if self.at(K::StructStart)? { self.members(true)? } else { vec![] }
            }
            K::StructStart => self.members(true)?,
            _ => vec![],
        };
        if !members.is_empty() {
            // `members -> MEMBER members` collects them last first.
            db.add_members(&name, members.into_iter().rev().collect()).map_err(fail)?;
        }
        Ok(name)
    }

    /// A note statement: the note's id.
    fn note(&mut self, db: &mut ClassDb) -> Result<String, ParseFailure> {
        let t = self.bump()?;
        db.offset = t.at;
        let class = if t.kind == K::NoteFor { Some(self.name(true)?) } else { None };
        let text = self.expect(K::Str, "a note text")?.text;
        Ok(db.add_note(text, class.as_deref()))
    }

    /// A namespace statement. Nested namespaces are read on an explicit
    /// stack of the open ones, so nesting depth is not bounded by the call
    /// stack; a closed namespace is an item of the one around it.
    fn namespace(&mut self, db: &mut ClassDb) -> Result<(), ParseFailure> {
        let mut open = vec![self.namespace_start(db)?];
        loop {
            let t = self.peek()?;
            let top = open.last_mut().expect("an open namespace");
            match t.kind {
                K::Class => top.classes.push(self.class_statement(db)?),
                K::Note | K::NoteFor => top.notes.push(self.note(db)?),
                K::Namespace => {
                    open.push(self.namespace_start(db)?);
                    continue;
                }
                _ => return Err(self.error(&t, "a class, note or namespace")),
            }
            // After an item: `item | item NEWLINE | item NEWLINE
            // classStatements`; a `}` closes the namespace, itself an item
            // of the enclosing one.
            loop {
                let newline = self.at(K::Newline)?;
                if newline {
                    self.bump()?;
                }
                if self.at(K::StructStop)? {
                    self.bump()?;
                    let ns = open.pop().expect("an open namespace");
                    db.add_classes_to_namespace(&ns.id, &ns.classes, &ns.notes)
                        .map_err(|m| failure_at(ns.start, m))?;
                    db.pop_namespace();
                    if open.is_empty() {
                        return Ok(());
                    }
                    continue;
                }
                if !newline {
                    let t = self.peek()?;
                    return Err(self.error(&t, "a line break or `}`"));
                }
                break;
            }
        }
    }

    /// A namespace's header up to its `{` (and line break).
    fn namespace_start(&mut self, db: &mut ClassDb) -> Result<OpenNamespace, ParseFailure> {
        let start = self.expect(K::Namespace, "`namespace`")?;
        db.offset = start.at;
        let name = self.name(false)?;
        let label = self.label()?;
        let id = db.add_namespace(&name, label.as_deref());
        self.expect(K::StructStart, "`{`")?;
        if self.at(K::Newline)? {
            self.bump()?;
        }
        Ok(OpenNamespace {
            start: start.at,
            id,
            classes: vec![],
            notes: vec![],
        })
    }

    fn statement(&mut self, db: &mut ClassDb) -> Result<(), ParseFailure> {
        let t = self.peek()?;
        db.offset = t.at;
        let fail = |m: String| failure_at(t.at, m);
        match t.kind {
            K::AccTitle | K::AccDescr | K::AccDescrMultiline => {
                self.bump()?;
                let value = match t.kind {
                    K::AccTitle => self.expect(K::AccTitleValue, "an accessible title")?,
                    K::AccDescr => self.expect(K::AccDescrValue, "an accessible description")?,
                    _ => t,
                };
                let text = trim(value.text);
                if t.kind == K::AccTitle {
                    db.set_acc_title(text)
                } else {
                    db.set_acc_description(text)
                }
                .map_err(fail)?;
            }
            K::Direction(dir) => {
                self.bump()?;
                db.direction = dir.to_owned();
            }
            K::Namespace => self.namespace(db)?,
            K::Class => {
                self.class_statement(db)?;
            }
            K::AnnotationStart => {
                self.bump()?;
                let annotation = self.alnum()?;
                self.expect(K::AnnotationEnd, "`>>`")?;
                let name = self.name(true)?;
                db.add_annotation(&name, annotation).map_err(fail)?;
            }
            K::Callback | K::Link | K::Click => self.click(db)?,
            K::Style => {
                self.bump()?;
                let id = self.expect(K::Alpha, "a class name")?.text;
                let styles = self.styles()?;
                db.set_css_style(id, &styles);
            }
            K::CssClass => {
                self.bump()?;
                let ids = self.expect(K::Str, "a string of class names")?.text;
                let class = self.expect(K::Alpha, "a class name")?.text;
                db.set_css_class(ids, class).map_err(fail)?;
            }
            K::Note | K::NoteFor => {
                self.note(db)?;
            }
            K::ClassDef => {
                self.bump()?;
                let mut ids = vec![self.expect(K::Alpha, "a class name")?.text.to_owned()];
                while self.at(K::Comma)? {
                    self.bump()?;
                    ids.push(self.expect(K::Alpha, "a class name")?.text.to_owned());
                }
                let styles = self.styles()?;
                db.define_class(&ids, &styles);
            }
            K::Member => {
                self.bump()?;
            }
            k if k.class_name() => {
                let first = self.name(true)?;
                let next = self.peek()?.kind;
                if next == K::Str || next.relation() {
                    let title1 = if next == K::Str { self.bump()?.text.to_owned() } else { "none".into() };
                    let (type1, type2, line_type) = self.relation()?;
                    let title2 = if self.at(K::Str)? { self.bump()?.text.to_owned() } else { "none".into() };
                    let second = self.name(true)?;
                    let title = if self.at(K::Label)? {
                        Some(db.cleanup_label(self.bump()?.text).map_err(fail)?)
                    } else {
                        None
                    };
                    db.add_relation(Relation {
                        id1: first,
                        id2: second,
                        relation_title1: title1,
                        relation_title2: title2,
                        type1,
                        type2,
                        line_type,
                        title,
                        at: t.at,
                    })
                    .map_err(fail)?;
                } else if next == K::Label {
                    let label = db.cleanup_label(self.bump()?.text).map_err(fail)?;
                    db.add_member(&first, &label).map_err(fail)?;
                }
            }
            _ => return Err(self.error(&t, "a statement")),
        }
        Ok(())
    }

    fn click(&mut self, db: &mut ClassDb) -> Result<(), ParseFailure> {
        let t = self.bump()?;
        let fail = |m: String| failure_at(t.at, m);
        let name = self.name(true)?;
        let str_opt = |p: &mut Self| -> Result<Option<&'a str>, ParseFailure> { Ok(if p.at(K::Str)? { Some(p.bump()?.text) } else { None }) };
        let link = |p: &mut Self, db: &mut ClassDb| -> Result<(), ParseFailure> {
            let url = p.expect(K::Str, "a link")?.text;
            let tooltip = str_opt(p)?;
            let target = if p.at(K::LinkTarget)? { Some(p.bump()?.text) } else { None };
            db.set_link(&name, url, target).map_err(fail)?;
            if let Some(tooltip) = tooltip {
                db.set_tooltip(&name, tooltip).map_err(fail)?;
            }
            Ok(())
        };
        match t.kind {
            K::Callback => {
                self.expect(K::Str, "a callback name")?;
                let tooltip = str_opt(self)?;
                db.set_click_event(&name).map_err(fail)?;
                if let Some(tooltip) = tooltip {
                    db.set_tooltip(&name, tooltip).map_err(fail)?;
                }
            }
            K::Link => link(self, db)?,
            _ => {
                let next = self.bump()?;
                match next.kind {
                    K::Href => link(self, db)?,
                    K::CallbackName => {
                        if self.at(K::CallbackArgs)? {
                            self.bump()?;
                        }
                        let tooltip = str_opt(self)?;
                        db.set_click_event(&name).map_err(fail)?;
                        if let Some(tooltip) = tooltip {
                            db.set_tooltip(&name, tooltip).map_err(fail)?;
                        }
                    }
                    _ => return Err(self.error(&next, "`call` or `href`")),
                }
            }
        }
        Ok(())
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut ClassDb) -> Result<(), ParseFailure> {
    let mut p = Parser {
        tokens: Tokens::new(input, rules, K::End, "class diagram"),
    };
    p.expect(K::Header, "`classDiagram`")?;
    p.expect(K::Newline, "a line break")?;
    loop {
        p.statement(db)?;
        if !p.at(K::Newline)? {
            break;
        }
        p.bump()?;
        if p.at(K::Eof)? {
            break;
        }
    }
    p.expect(K::Eof, "a line break")?;
    p.expect(K::End, "the end of the input")?;
    Ok(())
}

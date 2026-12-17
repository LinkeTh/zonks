//! The ER diagram grammar (`erDiagram.jison`): its lexer rules in order
//! (the first rule matching at the position wins, keywords compare ASCII
//! letters without case) with the lexer states, and its statements.
//!
//! ```text
//! start: "erDiagram" document EOF
//! document: (statement | NEWLINE)*
//! statement: entity classes? relSpec entity classes? ":" role
//!          | entity ("[" entity "]")? classes? ("{" attribute* "}")?
//!          | "subgraph" entity ("[" entity+ "]")? separator document "end"
//!          | "classDef" idList styles separator | "class" idList idList
//!          | "style" idList styles separator | direction | accTitle | accDescr
//! classes: ":::" idList     relSpec: cardinality relType cardinality
//! attribute: WORD "?"? WORD (KEY ("," KEY)*)? COMMENT?
//! ```
use super::db::{Attribute, ErDb, Item, RelSpec};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, dot_len, line_len, run, spaces_len, word};
use crate::parse::lines::keyword;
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
    EntityName,
    Word,
    BlockStart,
    BlockStop,
    Brkt,
    Comma,
    StyleSeparator,
    Colon,
    Sqs,
    Sqe,
    Style,
    ClassDef,
    Class,
    Subgraph,
    EndKw,
    Cardinality(&'static str),
    Identification(&'static str),
    DecimalNum,
    EntityOne,
    Num,
    UnicodeText,
    StyleText,
    Semi,
    AttributeWord,
    AttributeKey,
    Comment,
    /// `return yy_.yytext[0]`: a one-character token.
    Char(char),
}

impl K {
    fn entity(self) -> bool {
        matches!(self, K::EntityName | K::UnicodeText | K::Num | K::DecimalNum | K::EntityOne)
    }

    fn style(self) -> bool {
        matches!(self, K::StyleText | K::Num | K::Colon | K::Brkt)
    }

    fn separator(self) -> bool {
        matches!(self, K::Semi | K::Newline | K::Eof)
    }
}

/// The exclusive lexer states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    Block,
    BlockBq,
    Style,
}

type Lx<'a> = Lexer<'a, State>;

/// `kw\s*` followed by `sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    if !keyword(rest, kw) {
        return None;
    }
    let at = kw.len() + spaces_len(&rest[kw.len()..]);
    rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
}

/// `\b` after a match: the next character is no word character.
fn bounded(rest: &str, len: usize) -> bool {
    !rest[len..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A quoted token at the start of `rest`: `"[^"%\r\n\v\b\\]+"` (an entity
/// name) or `"[^"]*"` (a word).
fn quoted(rest: &str) -> Option<(usize, K)> {
    let body = rest.strip_prefix('"')?;
    let close = body.find('"')?;
    let inner = &body[..close];
    let kind = if !inner.is_empty() && !inner.contains(['%', '\r', '\n', '\u{b}', '\u{8}', '\\']) {
        K::EntityName
    } else {
        K::Word
    };
    Some((close + 2, kind))
}

/// The cardinality and identification words and symbols (rules 45-77), in
/// order.
fn relation_token(rest: &str) -> Option<(usize, K)> {
    use K::{Cardinality as C, Identification as I};
    const ZERO_OR_ONE: K = C("ZERO_OR_ONE");
    const ZERO_OR_MORE: K = C("ZERO_OR_MORE");
    const ONE_OR_MORE: K = C("ONE_OR_MORE");
    const ONLY_ONE: K = C("ONLY_ONE");
    let words: [(&str, bool, K); 16] = [
        ("one or zero", true, ZERO_OR_ONE),
        ("one or more", true, ONE_OR_MORE),
        ("one or many", true, ONE_OR_MORE),
        ("1+", false, ONE_OR_MORE),
        ("|o", true, ZERO_OR_ONE),
        ("zero or one", true, ZERO_OR_ONE),
        ("zero or more", true, ZERO_OR_MORE),
        ("zero or many", true, ZERO_OR_MORE),
        ("0+", false, ZERO_OR_MORE),
        ("}o", true, ZERO_OR_MORE),
        ("many(0)", false, ZERO_OR_MORE),
        ("many(1)", false, ONE_OR_MORE),
        ("many", true, ZERO_OR_MORE),
        ("}|", false, ONE_OR_MORE),
        ("one", true, ONLY_ONE),
        ("only one", true, ONLY_ONE),
    ];
    for (kw, boundary, kind) in words {
        if keyword(rest, kw) && (!boundary || bounded(rest, kw.len())) {
            return Some((kw.len(), kind));
        }
    }
    // `[0-9]+\.[0-9]+`.
    let digits = run(rest, |c| c.is_ascii_digit());
    if digits > 0 && rest[digits..].starts_with('.') {
        let fraction = run(&rest[digits + 1..], |c| c.is_ascii_digit());
        if fraction > 0 {
            return Some((digits + 1 + fraction, K::DecimalNum));
        }
    }
    if let Some(after) = rest.strip_prefix('1') {
        // `1(?=\s+[A-Za-z_"'])`, `1(?=\s+[0-9])`.
        let gap = spaces_len(after);
        if gap > 0
            && after[gap..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '"' | '\''))
        {
            return Some((1, ONLY_ONE));
        }
        // `1(?=(--|\.\.|\.-|-\.))`.
        if ["--", "..", ".-", "-."].iter().any(|p| after.starts_with(p)) {
            return Some((1, ONLY_ONE));
        }
        if bounded(rest, 1) {
            return Some((1, K::EntityOne));
        }
    }
    if digits > 0 {
        return Some((digits, K::Num));
    }
    let symbols: [(&str, K); 4] = [("||", ONLY_ONE), ("o|", ZERO_OR_ONE), ("o{", ZERO_OR_MORE), ("|{", ONE_OR_MORE)];
    for (kw, kind) in symbols {
        if keyword(rest, kw) {
            return Some((2, kind));
        }
    }
    // `u(?=[\.\-\|])`.
    if keyword(rest, "u") && rest[1..].starts_with(['.', '-', '|']) {
        return Some((1, C("MD_PARENT")));
    }
    let links: [(&str, bool, K); 6] = [
        ("..", false, I("NON_IDENTIFYING")),
        ("--", false, I("IDENTIFYING")),
        ("to", true, I("IDENTIFYING")),
        ("optionally to", true, I("NON_IDENTIFYING")),
        (".-", false, I("NON_IDENTIFYING")),
        ("-.", false, I("NON_IDENTIFYING")),
    ];
    links
        .into_iter()
        .find(|(kw, boundary, _)| keyword(rest, kw) && (!boundary || bounded(rest, kw.len())))
        .map(|(kw, _, kind)| (kw.len(), kind))
}

/// A character of `([^\x00-\x7F]|\w|-|\*)`.
fn style_char(c: char) -> bool {
    !c.is_ascii() || c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*')
}

/// `.`: one character, a line terminator excepted.
fn any_char(rest: &str) -> Rule<K> {
    let c = rest.chars().next().filter(|c| !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))?;
    Some((c.len_utf8(), Some(K::Char(c))))
}

fn initial(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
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
    for dir in ["TB", "BT", "RL", "LR"] {
        if let Some(len) = crate::parse::jison_lex::direction_len(rest, dir, true) {
            return Some((len, Some(K::Direction(dir))));
        }
    }
    let blanks = run(rest, |c| matches!(c, ' ' | '\t' | '\r'));
    if blanks > 0 {
        return Some((blanks, None));
    }
    let breaks = run(rest, |c| c == '\n');
    if breaks > 0 {
        return Some((breaks, Some(K::Newline)));
    }
    if let Some((len, kind)) = quoted(rest) {
        return Some((len, Some(kind)));
    }
    if word(rest, "erDiagram") {
        return Some((9, Some(K::Header)));
    }
    let first = rest.chars().next()?;
    let single = match first {
        '{' => {
            lx.begin(State::Block);
            Some(K::BlockStart)
        }
        '#' => Some(K::Brkt),
        ',' => Some(K::Comma),
        _ => None,
    };
    if let Some(kind) = single {
        return Some((1, Some(kind)));
    }
    if rest.starts_with(":::") {
        return Some((3, Some(K::StyleSeparator)));
    }
    match first {
        ':' => return Some((1, Some(K::Colon))),
        '[' => return Some((1, Some(K::Sqs))),
        ']' => return Some((1, Some(K::Sqe))),
        _ => {}
    }
    if word(rest, "style") {
        lx.begin(State::Style);
        return Some((5, Some(K::Style)));
    }
    if word(rest, "classDef") {
        lx.begin(State::Style);
        return Some((8, Some(K::ClassDef)));
    }
    if word(rest, "class") {
        return Some((5, Some(K::Class)));
    }
    if word(rest, "subgraph") {
        return Some((8, Some(K::Subgraph)));
    }
    // `end\b\s*`.
    if word(rest, "end") {
        return Some((3 + spaces_len(&rest[3..]), Some(K::EndKw)));
    }
    if let Some((len, kind)) = relation_token(rest) {
        return Some((len, Some(kind)));
    }
    // `([^\x00-\x7F]|\w|-|\*|\.)+`.
    let text = run(rest, |c| style_char(c) || c == '.');
    if text > 0 {
        return Some((text, Some(K::UnicodeText)));
    }
    any_char(rest)
}

/// `([^\s]*)[~].*[~]([^\s]*)`: a `~` in the leading run of non-space
/// characters and a later one on the line (the last there).
fn generic_word(rest: &str) -> Option<usize> {
    let word = run(rest, |c| !js_space(c));
    let first = rest[..word].find('~')?;
    let last = rest[..dot_len(rest)].rfind('~')?;
    (last > first).then(|| last + 1 + run(&rest[last + 1..], |c| !js_space(c)))
}

fn block(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    let blanks = spaces_len(rest);
    if blanks > 0 {
        return Some((blanks, None));
    }
    for key in ["PK", "FK", "UK"] {
        if keyword(rest, key) && bounded(rest, 2) {
            return Some((2, Some(K::AttributeKey)));
        }
    }
    if let Some(len) = generic_word(rest) {
        return Some((len, Some(K::AttributeWord)));
    }
    let first = rest.chars().next()?;
    let wide = |c: char| c >= '\u{C0}';
    if first.is_ascii_alphabetic() || matches!(first, '*' | '_') || wide(first) {
        let len = first.len_utf8()
            + run(&rest[first.len_utf8()..], |c| {
                c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '[' | ']' | '(' | ')' | '.' | ',' | '*') || wide(c)
            });
        return Some((len, Some(K::AttributeWord)));
    }
    match first {
        '`' => {
            lx.begin(State::BlockBq);
            return Some((1, None));
        }
        '"' => {
            if let Some(close) = rest[1..].find('"') {
                return Some((close + 2, Some(K::Comment)));
            }
        }
        '}' => {
            lx.pop();
            return Some((1, Some(K::BlockStop)));
        }
        _ => {}
    }
    any_char(rest)
}

fn rules<'a>(lx: &mut Lx<'a>, rest: &'a str) -> Rule<K> {
    let Some(state) = lx.state() else {
        if rest.is_empty() {
            return Some((0, Some(K::Eof)));
        }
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
        State::Block => block(lx, rest),
        State::BlockBq => {
            if rest.starts_with('`') {
                lx.pop();
                return Some((1, None));
            }
            let len = rest.find('`').unwrap_or(rest.len());
            (len > 0).then_some((len, Some(K::AttributeWord)))
        }
        State::Style => {
            let breaks = run(rest, |c| c == '\n');
            if breaks > 0 {
                lx.pop();
                return Some((breaks, Some(K::Newline)));
            }
            let blanks = spaces_len(rest);
            if blanks > 0 {
                return Some((blanks, None));
            }
            let kind = match rest.chars().next()? {
                ':' => K::Colon,
                ',' => K::Comma,
                '#' => K::Brkt,
                ';' => K::Semi,
                _ => {
                    let len = run(rest, style_char);
                    return (len > 0).then_some((len, Some(K::StyleText)));
                }
            };
            Some((1, Some(kind)))
        }
    }
}

type Tok<'a> = Token<'a, K>;

struct Parser<'a> {
    tokens: Tokens<'a, State, K>,
}

impl<'a> Parser<'a> {
    fn peek(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.peek()
    }

    fn bump(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.bump()
    }

    fn error(&self, t: &Tok<'_>, what: &str) -> ParseFailure {
        let found = match t.kind {
            K::Eof | K::End => "the end of the input".into(),
            _ => found(&self.tokens.text()[t.at..]),
        };
        failure_at(t.at, format!("expected {what}, found {found}"))
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.error(&t, what)) }
    }

    /// `entityName`: its value (quotes removed).
    fn entity(&mut self) -> Result<String, ParseFailure> {
        let t = self.bump()?;
        match t.kind {
            K::EntityName => Ok(t.text.replace('"', "")),
            k if k.entity() => Ok(t.text.to_owned()),
            _ => Err(self.error(&t, "an entity name")),
        }
    }

    /// `idList`.
    fn id_list(&mut self) -> Result<Vec<String>, ParseFailure> {
        let mut ids = vec![];
        loop {
            let t = self.bump()?;
            if !matches!(t.kind, K::UnicodeText | K::StyleText) {
                return Err(self.error(&t, "a class name"));
            }
            ids.push(t.text.to_owned());
            if self.peek()?.kind != K::Comma {
                return Ok(ids);
            }
            self.bump()?;
        }
    }

    /// `:::` and an `idList`, if the input continues with them.
    fn classes(&mut self) -> Result<Option<Vec<String>>, ParseFailure> {
        if self.peek()?.kind != K::StyleSeparator {
            return Ok(None);
        }
        self.bump()?;
        self.id_list().map(Some)
    }

    /// `stylesOpt` and its `separator`.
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
            if self.peek()?.kind != K::Comma {
                break;
            }
            self.bump()?;
        }
        self.separator()?;
        Ok(styles)
    }

    fn separator(&mut self) -> Result<(), ParseFailure> {
        let t = self.bump()?;
        if t.kind.separator() {
            Ok(())
        } else {
            Err(self.error(&t, "a line break or `;`"))
        }
    }

    /// `cardinality relType cardinality`.
    fn rel_spec(&mut self) -> Result<RelSpec, ParseFailure> {
        let mut parts = [""; 3];
        for (i, part) in parts.iter_mut().enumerate() {
            let t = self.bump()?;
            *part = match (i, t.kind) {
                (0 | 2, K::Cardinality(c)) => c,
                (1, K::Identification(r)) => r,
                (1, _) => return Err(self.error(&t, "`--` or `..`")),
                _ => return Err(self.error(&t, "a cardinality")),
            };
        }
        Ok(RelSpec {
            card_a: parts[2].to_owned(),
            rel_type: parts[1].to_owned(),
            card_b: parts[0].to_owned(),
        })
    }

    /// The attributes of a block after its `{`, up to `}`.
    fn attributes(&mut self) -> Result<Vec<Attribute>, ParseFailure> {
        let mut out = vec![];
        loop {
            let t = self.bump()?;
            match t.kind {
                K::BlockStop => return Ok(out),
                K::AttributeWord => {}
                _ => return Err(self.error(&t, "an attribute or `}`")),
            }
            let mut kind = t.text.to_owned();
            if self.peek()?.kind == K::Char('?') {
                kind.push('?');
                self.bump()?;
            }
            let name = self.expect(K::AttributeWord, "an attribute name")?.text;
            let mut a = Attribute {
                kind,
                name: name.to_owned(),
                keys: None,
                comment: None,
            };
            if self.peek()?.kind == K::AttributeKey {
                let mut keys = vec![self.bump()?.text.to_owned()];
                while self.peek()?.kind == K::Char(',') {
                    self.bump()?;
                    keys.push(self.expect(K::AttributeKey, "a key (PK, FK, UK)")?.text.to_owned());
                }
                a.keys = Some(keys);
            }
            if self.peek()?.kind == K::Comment {
                a.comment = Some(self.bump()?.text.replace('"', ""));
            }
            out.push(a);
        }
    }

    /// The statements up to `until` (`EOF` or `end`), consumed, and the
    /// values the document concatenates.
    fn document(&mut self, db: &mut ErDb, until: K) -> Result<Vec<Item>, ParseFailure> {
        let mut items = vec![];
        loop {
            let t = self.peek()?;
            if t.kind == until {
                self.bump()?;
                return Ok(items);
            }
            if t.kind == K::Newline {
                self.bump()?;
                continue;
            }
            items.extend(self.statement(db)?);
        }
    }

    fn statement(&mut self, db: &mut ErDb) -> Result<Vec<Item>, ParseFailure> {
        let t = self.peek()?;
        db.offset = t.at;
        let db_error = |m: String| failure_at(t.at, m);
        let name = |s: &str| vec![Item::Name(s.to_owned())];
        Ok(match t.kind {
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
                .map_err(db_error)?;
                name(text)
            }
            K::Direction(dir) => {
                self.bump()?;
                if db.subgraph_depth == 0 {
                    db.direction = dir.to_owned();
                    vec![]
                } else {
                    vec![Item::Dir(dir.to_owned())]
                }
            }
            K::ClassDef | K::Style => {
                self.bump()?;
                let ids = self.id_list()?;
                let styles = self.styles()?;
                if t.kind == K::ClassDef {
                    db.add_class(&ids, &styles);
                } else {
                    db.add_css_styles(&ids, &styles);
                }
                name(t.text)
            }
            K::Class => {
                self.bump()?;
                let ids = self.id_list()?;
                let classes = self.id_list()?;
                db.set_class(&ids, &classes);
                name(t.text)
            }
            K::Subgraph => {
                self.bump()?;
                let id = self.entity()?;
                let mut title = id.clone();
                if self.peek()?.kind == K::Sqs {
                    self.bump()?;
                    title = self.entity()?;
                    while self.peek()?.kind != K::Sqe {
                        title = format!("{title} {}", self.entity()?);
                    }
                    self.bump()?;
                }
                self.separator()?;
                db.subgraph_depth += 1;
                let items = self.document(db, K::EndKw)?;
                db.subgraph_depth = db.subgraph_depth.max(1) - 1;
                // The document's statements moved the offset on.
                db.offset = t.at;
                name(&db.add_sub_graph(&id, &items, &title).map_err(db_error)?)
            }
            k if k.entity() => {
                let a = self.entity()?;
                if self.peek()?.kind == K::Sqs {
                    self.bump()?;
                    let alias = self.entity()?;
                    self.expect(K::Sqe, "`]`")?;
                    let classes = self.classes()?;
                    let attributes = if self.peek()?.kind == K::BlockStart {
                        self.bump()?;
                        Some(self.attributes()?)
                    } else {
                        None
                    };
                    db.add_entity(&a, &alias).map_err(db_error)?;
                    if let Some(attributes) = attributes {
                        db.add_attributes(&a, attributes.into_iter().rev().collect()).map_err(db_error)?;
                    }
                    if let Some(classes) = classes {
                        db.set_class(std::slice::from_ref(&a), &classes);
                    }
                    return Ok(name(&a));
                }
                let classes = self.classes()?;
                let next = self.peek()?.kind;
                if matches!(next, K::Cardinality(_)) {
                    let spec = self.rel_spec()?;
                    let b = self.entity()?;
                    let classes_b = self.classes()?;
                    self.expect(K::Colon, "`:`")?;
                    let r = self.bump()?;
                    let role = match r.kind {
                        K::Word | K::EntityName => r.text.replace('"', ""),
                        K::UnicodeText => r.text.to_owned(),
                        _ => return Err(self.error(&r, "a relationship label")),
                    };
                    db.add_entity(&a, "").map_err(db_error)?;
                    db.add_entity(&b, "").map_err(db_error)?;
                    db.add_relationship(&a, &role, &b, spec).map_err(db_error)?;
                    if let Some(classes) = classes {
                        db.set_class(std::slice::from_ref(&a), &classes);
                    }
                    if let Some(classes) = classes_b {
                        db.set_class(std::slice::from_ref(&b), &classes);
                    }
                    return Ok(vec![Item::Name(a), Item::Name(b)]);
                }
                let attributes = if next == K::BlockStart {
                    self.bump()?;
                    Some(self.attributes()?)
                } else {
                    None
                };
                db.add_entity(&a, "").map_err(db_error)?;
                if let Some(attributes) = attributes {
                    db.add_attributes(&a, attributes.into_iter().rev().collect()).map_err(db_error)?;
                }
                if let Some(classes) = classes {
                    db.set_class(std::slice::from_ref(&a), &classes);
                }
                name(&a)
            }
            _ => return Err(self.error(&t, "a statement")),
        })
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut ErDb) -> Result<(), ParseFailure> {
    let mut p = Parser {
        tokens: Tokens::new(input, rules, K::End, "ER diagram"),
    };
    p.expect(K::Header, "`erDiagram`")?;
    p.document(db, K::Eof)?;
    p.expect(K::End, "the end of the input")?;
    Ok(())
}

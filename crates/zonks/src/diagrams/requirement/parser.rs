//! The requirement diagram grammar (`requirementDiagram.jison`): its lexer
//! rules in order (the first rule matching at the position wins, keywords
//! compare ASCII letters without case) with the lexer states, and its
//! statements.
//!
//! ```text
//! start: (directive NEWLINE?)* "requirementDiagram" NEWLINE diagram EOF
//! diagram: (requirementDef | elementDef | relationshipDef | directive | direction
//!          | style | classDef | class | NEWLINE)*
//! requirementDef: requirementType name (":::" idList)? "{" NEWLINE
//!                 (field ":" value NEWLINE | NEWLINE)* "}"
//! elementDef: "element" name (":::" idList)? "{" NEWLINE (field ":" value NEWLINE | NEWLINE)* "}"
//! relationshipDef: id "<-" relationship "-" id | id "-" relationship "->" id
//! style: "style" idList styles   classDef: "classDef" idList styles
//! class: "class" idList idList | id ":::" idList
//! idList: (ALPHA | id) ("," (ALPHA | id))*   id: unqString | qString
//! ```
use super::db::RequirementDb;
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, line_len, run, spaces_len, word};
use crate::parse::lines::keyword;
use crate::parse::{failure_at, found, js_space, trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Newline,
    /// A line break after blanks that follow other text on its line
    /// (Mermaid 13, D431): a line break where the grammar needs one, skipped
    /// anywhere else (where Mermaid 12's `\s+` swallowed it).
    NewlineAfterBlank,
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
    Header,
    StructStart,
    StructStop,
    StyleSeparator,
    ColonSep,
    Id,
    Text,
    Risk,
    VerifyMethod,
    RequirementType(&'static str),
    RiskLevel(&'static str),
    VerifyType(&'static str),
    Element,
    Relationship(&'static str),
    Type,
    DocRef,
    Style,
    ClassDef,
    Class,
    ArrowLeft,
    ArrowRight,
    Line,
    QString,
    UnqString,
    Alpha,
    Comma,
    Colon,
    Semicolon,
    Minus,
    Brkt,
    /// A token no production reads (`title …`, `%` in a style).
    Invalid,
}

impl K {
    /// `styleComponent` (of the produced tokens).
    fn style(self) -> bool {
        matches!(self, K::Alpha | K::Colon | K::Brkt | K::Minus | K::Semicolon)
    }

    fn directive(self) -> bool {
        matches!(self, K::AccTitle | K::AccDescr | K::AccDescrMultiline)
    }
}

/// The exclusive lexer states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    Style,
    String,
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

const KEYWORDS: [(&str, K); 30] = [
    ("id", K::Id),
    ("text", K::Text),
    ("risk", K::Risk),
    ("verifyMethod", K::VerifyMethod),
    ("requirement", K::RequirementType("Requirement")),
    ("functionalRequirement", K::RequirementType("Functional Requirement")),
    ("interfaceRequirement", K::RequirementType("Interface Requirement")),
    ("performanceRequirement", K::RequirementType("Performance Requirement")),
    ("physicalRequirement", K::RequirementType("Physical Requirement")),
    ("designConstraint", K::RequirementType("Design Constraint")),
    ("low", K::RiskLevel("Low")),
    ("medium", K::RiskLevel("Medium")),
    ("high", K::RiskLevel("High")),
    ("analysis", K::VerifyType("Analysis")),
    ("demonstration", K::VerifyType("Demonstration")),
    ("inspection", K::VerifyType("Inspection")),
    ("test", K::VerifyType("Test")),
    ("element", K::Element),
    ("contains", K::Relationship("contains")),
    ("copies", K::Relationship("copies")),
    ("derives", K::Relationship("derives")),
    ("satisfies", K::Relationship("satisfies")),
    ("verifies", K::Relationship("verifies")),
    ("refines", K::Relationship("refines")),
    ("traces", K::Relationship("traces")),
    ("type", K::Type),
    ("docref", K::DocRef),
    ("style", K::Style),
    ("classDef", K::ClassDef),
    ("class", K::Class),
];

/// Whether only blanks stand between the last line feed (or the start) and
/// the lexer position.
fn at_line_start(lx: &Lx<'_>) -> bool {
    let before = &lx.text[..lx.pos];
    let line = before.rfind('\n').map_or(before, |i| &before[i + 1..]);
    line.chars().all(js_space)
}

/// `direction`, blanks (no line break) and `TB`, `BT`, `RL` or `LR`
/// (without regard to case, then `\b`), read at a line start only
/// (Mermaid 13, D432; Mermaid 12's `.*direction\s+(TB|BT|RL|LR)[^\n]*` took
/// the whole line wherever `direction` stood on it): the length and value.
fn direction(rest: &str) -> Option<(usize, &'static str)> {
    if !crate::parse::lines::keyword(rest, "direction") {
        return None;
    }
    let after = &rest["direction".len()..];
    let gap = run(after, |c| js_space(c) && !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'));
    if gap == 0 {
        return None;
    }
    let value = ["TB", "BT", "RL", "LR"].into_iter().find(|d| word(&after[gap..], d))?;
    Some(("direction".len() + gap + 2, value))
}

/// The rules every state shares (`\w+`, `[0-9]+`, `,`).
fn shared(rest: &str) -> Rule<K> {
    let w = run(rest, |c| c.is_ascii_alphanumeric() || c == '_');
    if w > 0 {
        return Some((w, Some(K::Alpha)));
    }
    rest.starts_with(',').then_some((1, Some(K::Comma)))
}

fn initial(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    // `title\s[^#\n;]+`.
    if keyword(rest, "title") {
        let after = &rest[5..];
        if let Some(c) = after.chars().next().filter(|&c| js_space(c)) {
            let body = &after[c.len_utf8()..];
            let len = body.find(['#', '\n', ';']).unwrap_or(body.len());
            if len > 0 {
                return Some((5 + c.len_utf8() + len, Some(K::Invalid)));
            }
        }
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
    let clean = at_line_start(lx);
    if clean && let Some((len, value)) = direction(rest) {
        return Some((len, Some(K::Direction(value))));
    }
    // `(\r?\n)+`.
    let mut breaks = 0;
    while let Some(len) = ["\n", "\r\n"].iter().find(|b| rest[breaks..].starts_with(**b)).map(|b| b.len()) {
        breaks += len;
    }
    if breaks > 0 {
        return Some((breaks, Some(K::Newline)));
    }
    let first = rest.chars().next()?;
    if js_space(first) {
        // `\s+` (D431): skipped whole at a line start, line breaks included;
        // after other text it ends at its first line break, and the line
        // breaks there are a token of their own.
        let len = spaces_len(rest);
        if clean {
            return Some((len, None));
        }
        return Some(match rest[..len].find('\n') {
            Some(lf) => (lf + run(&rest[lf..], |c| c == '\n' || c == '\r'), Some(K::NewlineAfterBlank)),
            None => (len, None),
        });
    }
    if first == '#' || first == '%' {
        return Some((line_len(rest), None));
    }
    if word(rest, "requirementDiagram") {
        return Some(("requirementDiagram".len(), Some(K::Header)));
    }
    match first {
        '{' => return Some((1, Some(K::StructStart))),
        '}' => return Some((1, Some(K::StructStop))),
        _ => {}
    }
    if rest.starts_with(":::") {
        return Some((3, Some(K::StyleSeparator)));
    }
    if first == ':' {
        return Some((1, Some(K::ColonSep)));
    }
    for (kw, kind) in KEYWORDS {
        if word(rest, kw) {
            if matches!(kind, K::Style | K::ClassDef | K::Class) {
                lx.begin(State::Style);
            }
            return Some((kw.len(), Some(kind)));
        }
    }
    if rest.starts_with("<-") {
        return Some((2, Some(K::ArrowLeft)));
    }
    if rest.starts_with("->") {
        return Some((2, Some(K::ArrowRight)));
    }
    if first == '-' {
        return Some((1, Some(K::Line)));
    }
    if first == '"' {
        lx.begin(State::String);
        return Some((1, None));
    }
    // `[\w][^:,\r\n\{\<\>\-\=]*` (trimmed by the action).
    if first.is_ascii_alphanumeric() || first == '_' {
        let len = 1 + rest[1..].find([':', ',', '\r', '\n', '{', '<', '>', '-', '=']).unwrap_or(rest.len() - 1);
        return Some((len, Some(K::UnqString)));
    }
    shared(rest)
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
            let len = rest.find('}').unwrap_or(rest.len());
            Some((len, Some(K::AccDescrMultiline)))
        }
        State::Style => {
            let kind = match rest.chars().next()? {
                ':' => K::Colon,
                ';' => K::Semicolon,
                '%' => K::Invalid,
                '-' => K::Minus,
                '#' => K::Brkt,
                ' ' => return Some((1, None)),
                '"' => {
                    lx.begin(State::String);
                    return Some((1, None));
                }
                '\n' => {
                    lx.pop();
                    return Some((1, None));
                }
                _ => return shared(rest),
            };
            Some((1, Some(kind)))
        }
        State::String => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('"').unwrap_or(rest.len()), Some(K::QString)))
        }
    }
}

type Tok<'a> = Token<'a, K>;

struct Parser<'a> {
    tokens: Tokens<'a, State, K>,
}

impl<'a> Parser<'a> {
    /// The next token past any line break after blanks (D431: where the
    /// grammar needs no line break, Mermaid 12's `\s+` swallowed it).
    fn peek(&mut self) -> Result<Tok<'a>, ParseFailure> {
        loop {
            let t = self.tokens.peek()?;
            if t.kind != K::NewlineAfterBlank {
                return Ok(t);
            }
            self.tokens.bump()?;
        }
    }

    /// `nl`: a line break, after blanks or not.
    fn newline(&mut self) -> Result<(), ParseFailure> {
        let t = self.tokens.bump()?;
        if matches!(t.kind, K::Newline | K::NewlineAfterBlank) {
            Ok(())
        } else {
            Err(self.error(&t, "a line break"))
        }
    }

    fn bump(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.peek()?;
        self.tokens.bump()
    }

    fn error(&self, t: &Tok<'_>, what: &str) -> ParseFailure {
        let at = if t.kind == K::QString { t.at - 1 } else { t.at };
        let found = match t.kind {
            K::Eof | K::End => "the end of the input".into(),
            K::QString => "a string".into(),
            _ => found(&self.tokens.text()[t.at..]),
        };
        failure_at(at, format!("expected {what}, found {found}"))
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.error(&t, what)) }
    }

    /// `id` (and the other `unqString | qString` symbols): its value.
    fn id(&mut self, what: &str) -> Result<String, ParseFailure> {
        let t = self.bump()?;
        match t.kind {
            K::UnqString => Ok(trim(t.text).to_owned()),
            K::QString => Ok(t.text.to_owned()),
            _ => Err(self.error(&t, what)),
        }
    }

    /// `idList`.
    fn id_list(&mut self) -> Result<Vec<String>, ParseFailure> {
        let mut ids = vec![];
        loop {
            let t = self.peek()?;
            if t.kind == K::Alpha {
                self.bump()?;
                ids.push(t.text.to_owned());
            } else {
                ids.push(self.id("a name")?);
            }
            if self.peek()?.kind != K::Comma {
                return Ok(ids);
            }
            self.bump()?;
        }
    }

    /// `stylesOpt`: each style its components' texts.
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
                return Ok(styles);
            }
            self.bump()?;
        }
    }

    /// `directive`: an accessibility statement.
    fn directive(&mut self, db: &mut RequirementDb) -> Result<(), ParseFailure> {
        let t = self.bump()?;
        let value = match t.kind {
            K::AccTitle => self.expect(K::AccTitleValue, "an accessible title")?,
            K::AccDescr => self.expect(K::AccDescrValue, "an accessible description")?,
            _ => t,
        };
        let text = trim(value.text);
        let result = if t.kind == K::AccTitle {
            db.set_acc_title(text)
        } else {
            db.set_acc_description(text)
        };
        result.map_err(|m| failure_at(t.at, m))
    }

    /// The `{` (after an optional `:::` class list), the line break and
    /// the body's `field: value` lines (`fields`: the field keywords) up to
    /// `}`, in their order.
    #[expect(clippy::type_complexity)]
    fn body(
        &mut self,
        fields: &[K],
        value: impl Fn(&mut Self, K) -> Result<String, ParseFailure>,
    ) -> Result<(Option<Vec<String>>, Vec<(K, String)>), ParseFailure> {
        let classes = if self.peek()?.kind == K::StyleSeparator {
            self.bump()?;
            Some(self.id_list()?)
        } else {
            None
        };
        self.expect(K::StructStart, "`{`")?;
        self.newline()?;
        let mut lines = vec![];
        loop {
            let t = self.bump()?;
            match t.kind {
                K::StructStop => return Ok((classes, lines)),
                K::Newline => {}
                field if fields.contains(&field) => {
                    self.expect(K::ColonSep, "`:`")?;
                    let v = value(self, field)?;
                    self.newline()?;
                    lines.push((field, v));
                }
                _ => return Err(self.error(&t, "a field or `}`")),
            }
        }
    }

    fn statement(&mut self, db: &mut RequirementDb) -> Result<(), ParseFailure> {
        let t = self.peek()?;
        // A quoted name's token starts after its quote.
        db.offset = if t.kind == K::QString { t.at - 1 } else { t.at };
        match t.kind {
            K::Newline => {
                self.bump()?;
            }
            k if k.directive() => self.directive(db)?,
            K::Direction(dir) => {
                self.bump()?;
                // A direction statement ends its line (D432).
                if self.tokens.peek()?.kind != K::Eof {
                    self.newline()?;
                }
                db.set_direction(dir);
            }
            K::RequirementType(kind) => {
                self.bump()?;
                let name = self.id("a requirement name")?;
                let fields = [K::Id, K::Text, K::Risk, K::VerifyMethod];
                let (classes, fields) = self.body(&fields, |p, field| {
                    let t = p.peek()?;
                    match (field, t.kind) {
                        (K::Risk, K::RiskLevel(v)) | (K::VerifyMethod, K::VerifyType(v)) => {
                            p.bump()?;
                            Ok(v.to_owned())
                        }
                        (K::Risk, _) => Err(p.error(&t, "a risk level")),
                        (K::VerifyMethod, _) => Err(p.error(&t, "a verification method")),
                        _ => p.id("a value"),
                    }
                })?;
                // The body is right-recursive: its last line's action runs first.
                for (field, value) in fields.into_iter().rev() {
                    let latest = &mut db.latest_requirement;
                    *match field {
                        K::Id => &mut latest.requirement_id,
                        K::Text => &mut latest.text,
                        K::Risk => &mut latest.risk,
                        _ => &mut latest.verify_method,
                    } = value;
                }
                db.add_requirement(&name, kind);
                if let Some(classes) = classes {
                    db.set_class(&[name], &classes);
                }
            }
            K::Element => {
                self.bump()?;
                let name = self.id("an element name")?;
                let (classes, fields) = self.body(&[K::Type, K::DocRef], |p, _| p.id("a value"))?;
                for (field, value) in fields.into_iter().rev() {
                    let latest = &mut db.latest_element;
                    *if field == K::Type { &mut latest.kind } else { &mut latest.doc_ref } = value;
                }
                db.add_element(&name);
                if let Some(classes) = classes {
                    db.set_class(&[name], &classes);
                }
            }
            K::UnqString | K::QString => {
                let first = self.id("a name")?;
                let t = self.bump()?;
                match t.kind {
                    K::StyleSeparator => {
                        let classes = self.id_list()?;
                        db.set_class(&[first], &classes);
                    }
                    K::ArrowLeft | K::Line => {
                        let r = self.bump()?;
                        let K::Relationship(kind) = r.kind else {
                            return Err(self.error(&r, "a relationship"));
                        };
                        let (closing, what) = if t.kind == K::Line { (K::ArrowRight, "`->`") } else { (K::Line, "`-`") };
                        self.expect(closing, what)?;
                        let second = self.id("a name")?;
                        if t.kind == K::Line {
                            db.add_relationship(kind, &first, &second);
                        } else {
                            db.add_relationship(kind, &second, &first);
                        }
                    }
                    _ => return Err(self.error(&t, "`-`, `<-` or `:::`")),
                }
            }
            K::Style | K::ClassDef => {
                self.bump()?;
                let ids = self.id_list()?;
                let styles = self.styles()?;
                if t.kind == K::Style {
                    db.set_css_style(&ids, &styles);
                } else {
                    db.define_class(&ids, &styles);
                }
            }
            K::Class => {
                self.bump()?;
                let ids = self.id_list()?;
                let classes = self.id_list()?;
                db.set_class(&ids, &classes);
            }
            _ => return Err(self.error(&t, "a statement")),
        }
        Ok(())
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut RequirementDb) -> Result<(), ParseFailure> {
    let mut p = Parser {
        tokens: Tokens::new(input, rules, K::End, "requirement diagram"),
    };
    // `start: directive NEWLINE? start | RD NEWLINE diagram EOF`.
    loop {
        let t = p.peek()?;
        if t.kind == K::Header {
            p.bump()?;
            break;
        }
        if !t.kind.directive() {
            return Err(p.error(&t, "`requirementDiagram`"));
        }
        p.directive(db)?;
        if p.peek()?.kind == K::Newline {
            p.bump()?;
        }
    }
    p.newline()?;
    while p.peek()?.kind != K::Eof {
        p.statement(db)?;
    }
    p.bump()?;
    p.expect(K::End, "the end of the input")?;
    Ok(())
}

#[cfg(test)]
mod tests;

//! The C4 grammar (`c4Diagram.jison`): its lexer rules in order (the
//! grammar is case-sensitive) with the lexer states (an element's
//! parentheses, its attributes, quoted strings and `$key="value"` pairs,
//! accessibility values), and its statements, applied to `c4Db` as the
//! grammar's actions do.
//!
//! ```text
//! start: C4_HEADER NEWLINE statements EOF
//! statements: (other NEWLINE? | diagram NEWLINE)+   (other other and
//!             diagram diagram need the line break between them)
//! diagram: ELEMENT attribute+ | boundary
//! boundary: BOUNDARY attribute+ (LBRACE NEWLINE | NEWLINE LBRACE NEWLINE?)
//!           diagram NEWLINE? statements? RBRACE
//! attribute: STR | STR_KEY STR_VALUE | ATTRIBUTE_EMPTY
//! ```
//!
//! Mermaid 13's changes (D452, #683, #730): `direction TB|BT|RL|LR` is a
//! statement where a token starts (Mermaid 12 refused any line holding the
//! words); an unquoted argument stops at `)` and at the line end, and a line
//! break leaves the arguments; a tab may come before an opening quote; a
//! trailing `%%` comment keeps its line break; a lone `title` is an empty
//! title; `title` and `accDescription` run over a `#`.
use super::db::{Attr, C4Db, Direction};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, line_len, run, spaces_len, word};
use crate::parse::{failure_at, js_space, substring, trim};

/// The statements that take an attribute list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum E {
    /// `addPersonOrSystem(type, …)`.
    PersonOrSystem(&'static str),
    /// `addContainer`/`addComponent(type, …)`.
    Container(&'static str),
    /// `addRel(type, …)`.
    Rel(&'static str),
    RelIndex,
    UpdateElStyle,
    UpdateRelStyle,
    UpdateLayoutConfig,
    /// `addPersonOrSystemBoundary`/`addContainerBoundary` with the type
    /// spliced in (`None`: plain `Boundary`) and the default type.
    Boundary(Option<&'static str>, &'static str),
    /// `addDeploymentNode(nodeType, …)`.
    Node(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Direction,
    Header,
    Newline,
    /// The `EOF` token (`$` outside the element states).
    Eof,
    Title,
    AccDescription,
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultilineValue,
    Element(E),
    LBrace,
    RBrace,
    /// `EOF_IN_STRUCT`: a token no rule accepts.
    EofInStruct,
    AttributeEmpty,
    Str,
    StrKey,
    StrValue,
    /// `$end`.
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    /// After an element keyword (`person`, `rel`, …: the same rules).
    Element,
    Attribute,
    String,
    StringKv,
    StringKvKey,
    StringKvValue,
}

/// The element keywords in rule order.
const ELEMENTS: &[(&str, E)] = &[
    ("Person_Ext", E::PersonOrSystem("external_person")),
    ("Person", E::PersonOrSystem("person")),
    ("SystemQueue_Ext", E::PersonOrSystem("external_system_queue")),
    ("SystemDb_Ext", E::PersonOrSystem("external_system_db")),
    ("System_Ext", E::PersonOrSystem("external_system")),
    ("SystemQueue", E::PersonOrSystem("system_queue")),
    ("SystemDb", E::PersonOrSystem("system_db")),
    ("System", E::PersonOrSystem("system")),
    ("Boundary", E::Boundary(None, "system")),
    ("Enterprise_Boundary", E::Boundary(Some("ENTERPRISE"), "system")),
    ("System_Boundary", E::Boundary(Some("SYSTEM"), "system")),
    ("ContainerQueue_Ext", E::Container("external_container_queue")),
    ("ContainerDb_Ext", E::Container("external_container_db")),
    ("Container_Ext", E::Container("external_container")),
    ("ContainerQueue", E::Container("container_queue")),
    ("ContainerDb", E::Container("container_db")),
    ("Container", E::Container("container")),
    ("Container_Boundary", E::Boundary(Some("CONTAINER"), "container")),
    ("ComponentQueue_Ext", E::Container("external_component_queue")),
    ("ComponentDb_Ext", E::Container("external_component_db")),
    ("Component_Ext", E::Container("external_component")),
    ("ComponentQueue", E::Container("component_queue")),
    ("ComponentDb", E::Container("component_db")),
    ("Component", E::Container("component")),
    ("Deployment_Node", E::Node("node")),
    ("Node", E::Node("node")),
    ("Node_L", E::Node("nodeL")),
    ("Node_R", E::Node("nodeR")),
    ("Rel", E::Rel("rel")),
    ("BiRel", E::Rel("birel")),
    ("Rel_Up", E::Rel("rel_u")),
    ("Rel_U", E::Rel("rel_u")),
    ("Rel_Down", E::Rel("rel_d")),
    ("Rel_D", E::Rel("rel_d")),
    ("Rel_Left", E::Rel("rel_l")),
    ("Rel_L", E::Rel("rel_l")),
    ("Rel_Right", E::Rel("rel_r")),
    ("Rel_R", E::Rel("rel_r")),
    ("Rel_Back", E::Rel("rel_b")),
    ("RelIndex", E::RelIndex),
    ("UpdateElementStyle", E::UpdateElStyle),
    ("UpdateRelStyle", E::UpdateRelStyle),
    ("UpdateLayoutConfig", E::UpdateLayoutConfig),
];

/// `kw\b`, case-sensitively.
fn keyword(rest: &str, kw: &str) -> bool {
    rest.starts_with(kw) && word(rest, kw)
}

/// `direction[ \t]+(TB|BT|RL|LR)\b`: the length and the direction.
fn direction(rest: &str) -> Option<(usize, Direction)> {
    let after = rest.strip_prefix("direction")?;
    let gap = run(after, |c| matches!(c, ' ' | '\t'));
    if gap == 0 {
        return None;
    }
    let value = after[gap..].get(..2)?;
    let direction = Direction::parse(value)?;
    let len = "direction".len() + gap + 2;
    word(rest, &rest[..len]).then_some((len, direction))
}

/// `kw\s*sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    let after = rest.strip_prefix(kw)?;
    let at = kw.len() + spaces_len(after);
    rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
}

/// `kw\s[^\n;]+`: the length (Mermaid 12.2.0 stopped at a `#`).
fn line_statement(rest: &str, kw: &str) -> Option<usize> {
    let after = rest.strip_prefix(kw)?;
    let space = after.chars().next().filter(|&c| js_space(c))?;
    let start = kw.len() + space.len_utf8();
    let len = run(&rest[start..], |c| !matches!(c, '\n' | ';'));
    (len > 0).then_some(start + len)
}

fn rules<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    if let Some(state) = lx.state() {
        return state_rules(lx, state, rest);
    }
    if let Some((len, _)) = direction(rest) {
        return Some((len, Some(K::Direction)));
    }
    // `title(?=\n)`: a lone `title` is an empty title.
    if rest.strip_prefix("title").is_some_and(|after| after.starts_with('\n')) {
        return Some(("title".len(), Some(K::Title)));
    }
    if let Some(len) = line_statement(rest, "title") {
        return Some((len, Some(K::Title)));
    }
    if let Some(len) = line_statement(rest, "accDescription") {
        return Some((len, Some(K::AccDescription)));
    }
    if let Some(len) = spaced(rest, "accTitle", ':') {
        lx.begin(S::AccTitle);
        return Some((len, Some(K::AccTitle)));
    }
    if let Some(len) = spaced(rest, "accDescr", ':') {
        lx.begin(S::AccDescr);
        return Some((len, Some(K::AccDescr)));
    }
    if let Some(len) = spaced(rest, "accDescr", '{') {
        lx.begin(S::AccDescrMultiline);
        return Some((len, None));
    }
    if let Some(after) = rest.strip_prefix("%%") {
        // An empty `%%` line between statements is one more line break
        // (Mermaid 13's `nl = [ COMMENT ] NEWLINE { COMMENT NEWLINE }`; the
        // preprocessing removes only comments with text): it takes its line
        // break along.
        let before = &lx.text[..lx.pos];
        let line_start = before.trim_end_matches([' ', '\t']).ends_with('\n');
        if line_start && !before.trim().is_empty() && after.trim_start_matches([' ', '\t', '\r']).starts_with('\n') {
            let len = 2 + after.find('\n').expect("checked") + 1;
            return Some((len, None));
        }
        // `%%[^\n]*`: the line break after it stays (Mermaid 12 took it).
        return Some((line_len(rest), None));
    }
    // `\s*(\r?\n)+`: through the white space run's last line feed.
    let blank = spaces_len(rest);
    if let Some(last) = rest[..blank].rfind('\n') {
        return Some((last + 1, Some(K::Newline)));
    }
    if blank > 0 {
        return Some((blank, None));
    }
    // Every header and element keyword starts with an ASCII capital.
    if rest.as_bytes().first().is_some_and(u8::is_ascii_uppercase) {
        for kw in ["C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment"] {
            if keyword(rest, kw) {
                return Some((kw.len(), Some(K::Header)));
            }
        }
        for &(kw, e) in ELEMENTS {
            if keyword(rest, kw) {
                lx.begin(S::Element);
                return Some((kw.len(), Some(K::Element(e))));
            }
        }
    }
    match rest.chars().next() {
        Some('{') => Some((1, Some(K::LBrace))),
        Some('}') => Some((1, Some(K::RBrace))),
        None => Some((0, Some(K::Eof))),
        Some(_) => None,
    }
}

/// `[(]`, `[(][ ]*[,]` and `[)]` (shared by the element and attribute
/// states).
fn paren<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    if rest.starts_with(')') {
        lx.pop();
        lx.pop();
        return Some((1, None));
    }
    None
}

fn state_rules<'a>(lx: &mut Lexer<'a, S>, state: S, rest: &'a str) -> Rule<K> {
    match state {
        S::AccTitle | S::AccDescr => {
            lx.pop();
            let kind = if state == S::AccTitle { K::AccTitleValue } else { K::AccDescrValue };
            Some((line_len(rest), Some(kind)))
        }
        S::AccDescrMultiline => {
            if rest.starts_with('}') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('}').unwrap_or(rest.len()), Some(K::AccDescrMultilineValue)))
        }
        S::Element => {
            if rest.is_empty() {
                return Some((0, Some(K::EofInStruct)));
            }
            if let Some(after) = rest.strip_prefix('(') {
                lx.begin(S::Attribute);
                let gap = run(after, |c| c == ' ');
                if after[gap..].starts_with(',') {
                    return Some((gap + 2, Some(K::AttributeEmpty)));
                }
                return Some((1, None));
            }
            paren(lx, rest)
        }
        S::Attribute => {
            if let Some(r) = paren(lx, rest) {
                return Some(r);
            }
            if rest.starts_with(",,") {
                return Some((2, Some(K::AttributeEmpty)));
            }
            if rest.starts_with(',') {
                return Some((1, None));
            }
            let gap = run(rest, |c| matches!(c, ' ' | '\t'));
            let after = &rest[gap..];
            if after.starts_with("\"\"") {
                return Some((gap + 2, Some(K::AttributeEmpty)));
            }
            if after.starts_with('"') {
                lx.begin(S::String);
                return Some((gap + 1, None));
            }
            let spaces = run(rest, |c| c == ' ');
            if rest[spaces..].starts_with('$') {
                lx.begin(S::StringKv);
                return Some((spaces + 1, None));
            }
            // `(?=\n)`: a line break leaves the arguments (and the macro).
            if rest.starts_with('\n') {
                lx.pop();
                lx.pop();
                return Some((0, None));
            }
            // `[^,)\n]+`: Mermaid 12's `[^,]+` ran over `)` and line breaks.
            let len = run(rest, |c| !matches!(c, ',' | ')' | '\n'));
            (len > 0).then_some((len, Some(K::Str)))
        }
        S::String => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, None));
            }
            Some((run(rest, |c| c != '"'), Some(K::Str)))
        }
        S::StringKv => {
            lx.begin(S::StringKvKey);
            Some((run(rest, |c| c != '='), Some(K::StrKey)))
        }
        S::StringKvKey => {
            let after = rest.strip_prefix('=')?;
            let gap = run(after, |c| c == ' ');
            after[gap..].starts_with('"').then(|| {
                lx.pop();
                lx.begin(S::StringKvValue);
                (gap + 2, None)
            })
        }
        S::StringKvValue => {
            if rest.starts_with('"') {
                lx.pop();
                lx.pop();
                return Some((1, None));
            }
            let len = run(rest, |c| c != '"');
            (len > 0).then_some((len, Some(K::StrValue)))
        }
    }
}

/// What preceded the next statement.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prev {
    Start,
    /// A line break (or the boundary's opening).
    Break,
    Other,
    Diagram,
}

struct Parser<'a, 'd> {
    tokens: Tokens<'a, S, K>,
    db: &'d mut C4Db,
}

type Tok<'a> = Token<'a, K>;

impl<'a> Parser<'a, '_> {
    fn peek(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.peek()
    }

    fn bump(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.bump()
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.unexpected(&t, what)) }
    }

    fn unexpected(&self, t: &Tok<'_>, what: &str) -> ParseFailure {
        self.tokens.expected(t, what)
    }

    /// A db call's failure at token `t`.
    fn at(t: &Tok<'_>, r: anyhow::Result<()>) -> Result<(), ParseFailure> {
        r.map_err(|e| failure_at(t.at, format!("{e:#}")))
    }

    /// `statements`: until a token no statement starts with. A boundary's
    /// body (whose first statement is a diagram statement) is read the same
    /// way up to its `}`; open bodies are counted rather than recursed into,
    /// so nesting depth is not bounded by the call stack.
    fn statements(&mut self) -> Result<(), ParseFailure> {
        let mut prev = Prev::Start;
        let mut open_bodies = 0usize;
        loop {
            let diagram_first = open_bodies > 0;
            let t = self.peek()?;
            let other = matches!(
                t.kind,
                K::Title | K::AccDescription | K::AccTitle | K::AccDescr | K::AccDescrMultilineValue
            );
            let diagram = matches!(t.kind, K::Element(_));
            // `direction` on a line of its own, also before a boundary's
            // first statement (which stays a diagram statement).
            if t.kind == K::Direction && matches!(prev, Prev::Start | Prev::Break) {
                self.bump()?;
                let direction = Direction::parse(&t.text[t.text.len() - 2..]).expect("lexed as a direction");
                self.db.set_direction(direction);
                prev = if self.peek()?.kind != K::Newline {
                    Prev::Diagram
                } else {
                    self.bump()?;
                    // A boundary's body still needs its first diagram statement.
                    if prev == Prev::Start && diagram_first {
                        Prev::Start
                    } else {
                        Prev::Break
                    }
                };
                continue;
            }
            let allowed = match prev {
                Prev::Start => diagram || (other && !diagram_first),
                Prev::Break => diagram || other,
                Prev::Other => diagram,
                Prev::Diagram => false,
            };
            if !allowed {
                if prev == Prev::Start || (prev == Prev::Other && other) {
                    return Err(self.unexpected(&t, "a statement"));
                }
                if open_bodies == 0 {
                    return Ok(());
                }
                // The end of a boundary's body: its `}`, then the boundary
                // statement is done in the enclosing statements.
                self.expect(K::RBrace, "`}`")?;
                self.db.pop_boundary();
                open_bodies -= 1;
                prev = self.after(false)?;
                continue;
            }
            if other {
                self.other()?;
            } else if self.diagram()? {
                open_bodies += 1;
                prev = Prev::Start;
                continue;
            }
            prev = self.after(other)?;
        }
    }

    /// The state after a statement (`other` or a diagram statement): its
    /// line break, if one follows, is consumed.
    fn after(&mut self, other: bool) -> Result<Prev, ParseFailure> {
        Ok(if self.peek()?.kind == K::Newline {
            self.bump()?;
            Prev::Break
        } else if other {
            Prev::Other
        } else {
            Prev::Diagram
        })
    }

    fn other(&mut self) -> Result<(), ParseFailure> {
        let t = self.bump()?;
        match t.kind {
            K::Title => Self::at(&t, self.db.set_title(&substring(t.text, 6, None))),
            K::AccDescription => {
                self.db.set_acc_description(&substring(t.text, 15, None));
                Ok(())
            }
            K::AccTitle => {
                let v = self.expect(K::AccTitleValue, "the accessibility title")?;
                self.db.set_acc_title(trim(v.text));
                Ok(())
            }
            K::AccDescr => {
                let v = self.expect(K::AccDescrValue, "the accessibility description")?;
                self.db.set_acc_description(trim(v.text));
                Ok(())
            }
            _ => {
                self.db.set_acc_description(trim(t.text));
                Ok(())
            }
        }
    }

    /// `attributes`.
    fn attributes(&mut self) -> Result<Vec<Attr>, ParseFailure> {
        let mut attrs = vec![];
        loop {
            let t = self.peek()?;
            attrs.push(match t.kind {
                K::Str => Attr::Str(trim(self.bump()?.text).to_owned()),
                K::AttributeEmpty => {
                    self.bump()?;
                    Attr::Str(String::new())
                }
                K::StrKey => {
                    self.bump()?;
                    let v = self.expect(K::StrValue, "a quoted value")?;
                    Attr::Kv(trim(t.text).to_owned(), trim(v.text).to_owned())
                }
                _ if attrs.is_empty() => return Err(self.unexpected(&t, "an attribute")),
                _ => return Ok(attrs),
            });
        }
    }

    /// A diagram statement; `true` when it is a boundary whose body (its
    /// statements and `}`) follows.
    fn diagram(&mut self) -> Result<bool, ParseFailure> {
        let t = self.bump()?;
        let K::Element(e) = t.kind else {
            return Err(self.unexpected(&t, "a C4 element"));
        };
        let mut a = self.attributes()?;
        let db = &mut *self.db;
        let r = match e {
            E::PersonOrSystem(kind) => db.add_person_or_system(kind, &a),
            E::Container(kind) => db.add_container(kind, &a),
            E::Rel(kind) => db.add_rel(kind, &a),
            // `$2.splice(0, 1)`.
            E::RelIndex => db.add_rel("rel", a.get(1..).unwrap_or(&[])),
            E::UpdateElStyle => db.update_el_style(&a),
            E::UpdateRelStyle => db.update_rel_style(&a),
            E::UpdateLayoutConfig => {
                db.update_layout_config(&a);
                Ok(())
            }
            E::Boundary(kind, default) => {
                // `splice(2, 0, kind)`: at the end when shorter.
                if let Some(kind) = kind {
                    a.insert(a.len().min(2), Attr::Str(kind.into()));
                }
                db.add_boundary(default, &a)
            }
            E::Node(kind) => db.add_deployment_node(kind, &a),
        };
        Self::at(&t, r)?;
        if matches!(e, E::Boundary(..) | E::Node(_)) {
            self.boundary_start()?;
            return Ok(true);
        }
        Ok(false)
    }

    /// `boundaryStartStatement`'s braces, up to the body.
    fn boundary_start(&mut self) -> Result<(), ParseFailure> {
        if self.peek()?.kind == K::LBrace {
            self.bump()?;
            self.expect(K::Newline, "a line break")?;
        } else {
            self.expect(K::Newline, "`{` or a line break")?;
            self.expect(K::LBrace, "`{`")?;
            if self.peek()?.kind == K::Newline {
                self.bump()?;
            }
        }
        Ok(())
    }
}

/// `parser.parse(input)` into `db`.
pub(super) fn parse(input: &str, db: &mut C4Db) -> Result<(), ParseFailure> {
    let mut p = Parser {
        tokens: Tokens::new(input, rules, K::Finish, "C4 diagram"),
        db,
    };
    // `[ nl ] header`: an empty `%%` line may leave a line break before it.
    if p.peek()?.kind == K::Newline {
        p.bump()?;
    }
    let header = p.expect(K::Header, "a C4 diagram type")?;
    p.expect(K::Newline, "a line break")?;
    p.statements()?;
    p.expect(K::Eof, "a statement or the end of the input")?;
    p.expect(K::Finish, "the end of the input")?;
    Parser::at(&header, p.db.set_c4_type(header.text))
}

#[cfg(test)]
mod tests;

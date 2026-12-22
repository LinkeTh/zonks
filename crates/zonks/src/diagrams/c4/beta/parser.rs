//! Mermaid 13's `c4-beta` grammar (`packages/diagram-c4/grammar/c4beta.ebnf`,
//! `src/beta/{lexer,parser}.ts`): a lexer that reads the whole input into
//! tokens, and a recursive-descent parser into the statement tree.
//!
//! Mermaid 13 reports every error and draws nothing when there is one; zonks
//! stops at the first. A `style` line whose value cannot be read is dropped
//! with a warning, not an error, as in Mermaid 13.
use crate::diagnostics::ParseFailure;
use crate::parse::{failure_at, found};

/// What follows `c4-beta`; `context` when it is left out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DiagramKind {
    #[default]
    Context,
    Container,
    Component,
    Dynamic,
    Deployment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElementKind {
    Person,
    SoftwareSystem,
    Container,
    Component,
    Group,
    DeploymentNode,
    InfrastructureNode,
}

impl ElementKind {
    /// The kind as a `style` target names it.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::SoftwareSystem => "softwareSystem",
            Self::Container => "container",
            Self::Component => "component",
            Self::Group => "group",
            Self::DeploymentNode => "deploymentNode",
            Self::InfrastructureNode => "infrastructureNode",
        }
    }
}

/// An element statement and the elements of its body.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ElementNode {
    pub(crate) kind: ElementKind,
    pub(crate) id: String,
    /// The id's offset in the parser input.
    pub(crate) at: usize,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) technology: Option<String>,
    pub(crate) instances: Option<String>,
    pub(crate) tags: Vec<String>,
    pub(crate) children: Vec<ElementNode>,
}

/// A relation statement. `a <-- b` is stored as `b → a`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RelationNode {
    pub(crate) from: String,
    pub(crate) from_at: usize,
    pub(crate) to: String,
    pub(crate) to_at: usize,
    /// Whether the start and the end carry an arrowhead.
    pub(crate) start: bool,
    pub(crate) end: bool,
    pub(crate) step: Option<u64>,
    pub(crate) description: Option<String>,
    pub(crate) technology: Option<String>,
    pub(crate) tags: Vec<String>,
}

/// `style <target> key:value, …`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StyleNode {
    pub(crate) target: String,
    pub(crate) entries: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Statement {
    Title(String),
    AccTitle(String),
    AccDescr(String),
    Direction(crate::diagrams::c4::db::Direction),
    Legend(bool),
    Style(StyleNode),
    Element(ElementNode),
    Relation(RelationNode),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Document {
    pub(crate) kind: DiagramKind,
    pub(crate) statements: Vec<Statement>,
    /// The `style` lines dropped for a value the lexer cannot read, as
    /// written (`fill:#12`).
    pub(crate) unreadable: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kw {
    Header,
    Context,
    Container,
    Component,
    Dynamic,
    Deployment,
    Person,
    SoftwareSystem,
    Group,
    DeploymentNode,
    InfrastructureNode,
    Instances,
    On,
    Off,
    Tb,
    Bt,
    Lr,
    Rl,
    Direction,
    Legend,
    Style,
}

fn keyword(word: &str) -> Option<Kw> {
    Some(match word {
        "c4-beta" => Kw::Header,
        "context" => Kw::Context,
        "container" => Kw::Container,
        "component" => Kw::Component,
        "dynamic" => Kw::Dynamic,
        "deployment" => Kw::Deployment,
        "person" => Kw::Person,
        "softwareSystem" => Kw::SoftwareSystem,
        "group" => Kw::Group,
        "deploymentNode" => Kw::DeploymentNode,
        "infrastructureNode" => Kw::InfrastructureNode,
        "instances" => Kw::Instances,
        "on" => Kw::On,
        "off" => Kw::Off,
        "TB" => Kw::Tb,
        "BT" => Kw::Bt,
        "LR" => Kw::Lr,
        "RL" => Kw::Rl,
        "direction" => Kw::Direction,
        "legend" => Kw::Legend,
        "style" => Kw::Style,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tok {
    /// A word: a keyword, or an id (`None`).
    Word(Option<Kw>),
    Title,
    AccTitle,
    AccDescr,
    ArrowRight,
    ArrowLeft,
    ArrowBoth,
    ArrowUndirected,
    Tag,
    Colon,
    Comma,
    LBrace,
    RBrace,
    Step,
    Hex,
    ColorFunction,
    Str,
    Newline,
    Eof,
    /// Characters no rule reads (an unclosed text among them).
    Error,
}

#[derive(Clone, Copy, Debug)]
struct Token {
    tok: Tok,
    start: usize,
    end: usize,
}

/// `\w`.
fn word_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// `[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)*` at `at`: its length.
fn word_len(b: &[u8], at: usize) -> usize {
    let mut i = at;
    while i < b.len() && word_char(b[i]) {
        i += 1;
    }
    if i == at {
        return 0;
    }
    while i + 1 < b.len() && b[i] == b'-' && word_char(b[i + 1]) {
        i += 1;
        while i < b.len() && word_char(b[i]) {
            i += 1;
        }
    }
    i - at
}

/// The end of the line from `at`, stopping before `%%` (the text of
/// `title` and `accTitle:`).
fn line_text_end(s: &str, at: usize) -> usize {
    let rest = &s[at..];
    let line = rest.find(['\n', '\r']).unwrap_or(rest.len());
    at + rest[..line].find("%%").unwrap_or(line)
}

fn lex(src: &str) -> Vec<Token> {
    let b = src.as_bytes();
    let mut out = vec![];
    // Before the header, any `\s` is a blank (a byte-order mark, a no-break
    // space); after it, only tabs and spaces.
    let mut i = src.len() - src.trim_start_matches(crate::parse::js_space).len();
    let mut line_start = true;
    while i < b.len() {
        let start = i;
        let c = b[i];
        let rest = &src[i..];
        let push = |out: &mut Vec<Token>, tok, end| out.push(Token { tok, start, end });
        if c == b' ' || c == b'\t' {
            i += 1;
            continue;
        }
        if rest.starts_with("%%") {
            i = line_text_end(src, i).max(i + 2);
            i += src[i..].find(['\n', '\r']).unwrap_or(src.len() - i);
            continue;
        }
        if c == b'\n' || c == b'\r' {
            i += if rest.starts_with("\r\n") { 2 } else { 1 };
            push(&mut out, Tok::Newline, i);
            line_start = true;
            continue;
        }
        let at_line_start = line_start;
        line_start = false;
        // Words: keywords first, then `title`, `accTitle`, `accDescr`, then
        // a step (digits at the start of a line before `:`), then an id.
        let w = word_len(b, i);
        if w > 0 {
            let word = &src[i..i + w];
            if word == "title" {
                i = line_text_end(src, i + w);
                push(&mut out, Tok::Title, i);
                continue;
            }
            if word == "accTitle" || word == "accDescr" {
                let after = &src[i + w..];
                let gap = after.len() - after.trim_start_matches([' ', '\t']).len();
                if after[gap..].starts_with(':') {
                    i = line_text_end(src, i + w + gap + 1);
                    push(&mut out, if word == "accTitle" { Tok::AccTitle } else { Tok::AccDescr }, i);
                    continue;
                }
                let blank = after.len() - after.trim_start_matches(crate::parse::js_space).len();
                if word == "accDescr" && after[blank..].starts_with('{') {
                    match after[blank..].find('}') {
                        Some(close) => {
                            i += w + blank + close + 1;
                            push(&mut out, Tok::AccDescr, i);
                        }
                        None => {
                            i = src.len();
                            push(&mut out, Tok::Error, i);
                        }
                    }
                    continue;
                }
                i += w;
                push(&mut out, Tok::Error, i);
                continue;
            }
            if let Some(kw) = keyword(word) {
                i += w;
                push(&mut out, Tok::Word(Some(kw)), i);
                continue;
            }
            let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
            if at_line_start && digits > 0 && src[i + digits..].trim_start_matches([' ', '\t']).starts_with(':') {
                i += digits;
                push(&mut out, Tok::Step, i);
                continue;
            }
            if ["rgb(", "rgba(", "hsl(", "hsla("].iter().any(|f| rest.starts_with(f))
                && let Some(len) = color_function_len(rest)
            {
                i += len;
                push(&mut out, Tok::ColorFunction, i);
                continue;
            }
            i += w;
            push(&mut out, Tok::Word(None), i);
            continue;
        }
        let (tok, len) = if rest.starts_with("<-->") {
            (Tok::ArrowBoth, 4)
        } else if rest.starts_with("-->") {
            (Tok::ArrowRight, 3)
        } else if rest.starts_with("<--") {
            (Tok::ArrowLeft, 3)
        } else if rest.starts_with("---") && !rest[3..].starts_with(['-', '>']) {
            (Tok::ArrowUndirected, 3)
        } else if rest.starts_with(":::") && word_len(b, i + 3) > 0 {
            (Tok::Tag, 3 + word_len(b, i + 3))
        } else if c == b':' {
            (Tok::Colon, 1)
        } else if c == b',' {
            (Tok::Comma, 1)
        } else if c == b'{' {
            (Tok::LBrace, 1)
        } else if c == b'}' {
            (Tok::RBrace, 1)
        } else if c == b'#' {
            let n = b[i + 1..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
            let next = b.get(i + 1 + n).copied();
            if matches!(n, 3 | 4 | 6 | 8) && !next.is_some_and(word_char) {
                (Tok::Hex, 1 + n)
            } else {
                (Tok::Error, 1)
            }
        } else if c == b'"' || c == b'\'' {
            match string_len(rest, c) {
                Some(len) => (Tok::Str, len),
                // An unclosed text runs to the end of its line.
                None => (Tok::Error, rest.find(['\n', '\r']).unwrap_or(rest.len())),
            }
        } else {
            (Tok::Error, rest.chars().next().map_or(1, char::len_utf8))
        };
        i += len;
        push(&mut out, tok, i);
    }
    out.push(Token {
        tok: Tok::Eof,
        start: src.len(),
        end: src.len(),
    });
    out
}

/// `"(?:[^"\\\r\n]|\\.)*"` (or with `'`): the length, quotes included.
fn string_len(rest: &str, quote: u8) -> Option<usize> {
    let b = rest.as_bytes();
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            c if c == quote => return Some(i + 1),
            b'\n' | b'\r' => return None,
            b'\\' => {
                // `.`: any character but a line terminator.
                let next = rest[i + 1..].chars().next()?;
                if matches!(next, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                    return None;
                }
                i += 1 + next.len_utf8();
            }
            _ => i += 1,
        }
    }
    None
}

/// `(?:rgba?|hsla?)\((?:[^()\n\r%]|%(?!%))*\)`: the length.
fn color_function_len(rest: &str) -> Option<usize> {
    let open = rest.find('(')?;
    let body = &rest[open + 1..];
    let b = body.as_bytes();
    for (j, &c) in b.iter().enumerate() {
        match c {
            b')' => return Some(open + 1 + j + 1),
            b'(' | b'\n' | b'\r' => return None,
            b'%' if b.get(j + 1) == Some(&b'%') => return None,
            _ => {}
        }
    }
    None
}

/// The text inside the quotes, `\` escapes resolved: `\n` is a line break,
/// any other character stands for itself.
fn unquote(raw: &str) -> String {
    let inner = &raw[1..raw.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether a word may be an id: any but the six statement words.
fn id_kind(tok: Tok) -> bool {
    matches!(tok, Tok::Word(kw) if !matches!(kw, Some(Kw::Direction | Kw::Legend | Kw::Style)))
}

fn element_kind(tok: Tok) -> Option<ElementKind> {
    Some(match tok {
        Tok::Word(Some(Kw::Person)) => ElementKind::Person,
        Tok::Word(Some(Kw::SoftwareSystem)) => ElementKind::SoftwareSystem,
        Tok::Word(Some(Kw::Container)) => ElementKind::Container,
        Tok::Word(Some(Kw::Component)) => ElementKind::Component,
        Tok::Word(Some(Kw::Group)) => ElementKind::Group,
        Tok::Word(Some(Kw::DeploymentNode)) => ElementKind::DeploymentNode,
        Tok::Word(Some(Kw::InfrastructureNode)) => ElementKind::InfrastructureNode,
        _ => return None,
    })
}

fn is_arrow(tok: Tok) -> bool {
    matches!(tok, Tok::ArrowRight | Tok::ArrowLeft | Tok::ArrowBoth | Tok::ArrowUndirected)
}

/// How a parse step ends early: an error, or a `style` line to drop.
enum Stop {
    Fail(ParseFailure),
    Drop,
}

impl From<ParseFailure> for Stop {
    fn from(f: ParseFailure) -> Self {
        Stop::Fail(f)
    }
}

type Step<T> = Result<T, Stop>;

struct Parser<'a> {
    src: &'a str,
    t: Vec<Token>,
    i: usize,
    doc: Document,
    /// The bodies being read, innermost last: their elements so far.
    open: Vec<ElementNode>,
}

/// Parses a `c4-beta` diagram's parser input.
pub(crate) fn parse(src: &str) -> Result<Document, ParseFailure> {
    let mut p = Parser {
        src,
        t: lex(src),
        i: 0,
        doc: Document::default(),
        open: vec![],
    };
    p.header().map_err(|e| match e {
        Stop::Fail(f) => f,
        Stop::Drop => failure_at(0, "expected `c4-beta`"),
    })?;
    loop {
        match p.tok() {
            Tok::Eof => break,
            Tok::Newline => p.i += 1,
            k => match p.statement(k) {
                Ok(()) => {}
                Err(Stop::Fail(f)) => return Err(f),
                Err(Stop::Drop) => {
                    while !matches!(p.tok(), Tok::Newline | Tok::Eof) {
                        p.i += 1;
                    }
                }
            },
        }
    }
    if let Some(node) = p.open.last() {
        return Err(failure_at(
            node.at,
            format!("unclosed body: the `{{` of `{}` has no closing `}}`", node.id),
        ));
    }
    Ok(p.doc)
}

impl<'a> Parser<'a> {
    fn tok(&self) -> Tok {
        self.tok_at(self.i)
    }

    fn tok_at(&self, j: usize) -> Tok {
        self.t.get(j).map_or(Tok::Eof, |t| t.tok)
    }

    fn raw(&self, j: usize) -> &'a str {
        let t = self.t[j];
        &self.src[t.start..t.end]
    }

    fn start(&self) -> usize {
        self.t.get(self.i).map_or(self.src.len(), |t| t.start)
    }

    /// An error at the current token: what it is, and what was `expected`.
    fn fail(&self, expected: &str) -> ParseFailure {
        let at = self.start();
        if self.tok() == Tok::Error {
            let raw = self.raw(self.i);
            if raw.starts_with(['"', '\'']) {
                let q = &raw[..1];
                return failure_at(at, format!("unclosed text: the `{q}` has no closing `{q}`"));
            }
            if raw.starts_with("accDescr") {
                return failure_at(
                    at,
                    "unclosed accessible description: `accDescr` needs a `:` and a line, or a `{` and a closing `}`",
                );
            }
        }
        failure_at(at, format!("expected {expected}, found {}", found(&self.src[at..])))
    }

    fn expect(&mut self, tok: Tok, what: &str) -> Step<usize> {
        if self.tok() != tok {
            return Err(self.fail(what).into());
        }
        self.i += 1;
        Ok(self.i - 1)
    }

    fn id(&mut self) -> Step<usize> {
        if !id_kind(self.tok()) {
            return Err(self.fail("an id").into());
        }
        self.i += 1;
        Ok(self.i - 1)
    }

    /// The end of a statement: a line break or the end of the text.
    fn eol(&mut self) -> Step<()> {
        match self.tok() {
            Tok::Eof => Ok(()),
            Tok::Newline => {
                self.i += 1;
                Ok(())
            }
            _ => Err(self.fail("a line break").into()),
        }
    }

    fn header(&mut self) -> Step<()> {
        while self.tok() == Tok::Newline {
            self.i += 1;
        }
        if self.tok() != Tok::Word(Some(Kw::Header)) {
            return Err(self.fail("`c4-beta`").into());
        }
        self.i += 1;
        let kind = match self.tok() {
            Tok::Word(Some(Kw::Context)) => Some(DiagramKind::Context),
            Tok::Word(Some(Kw::Container)) => Some(DiagramKind::Container),
            Tok::Word(Some(Kw::Component)) => Some(DiagramKind::Component),
            Tok::Word(Some(Kw::Dynamic)) => Some(DiagramKind::Dynamic),
            Tok::Word(Some(Kw::Deployment)) => Some(DiagramKind::Deployment),
            t if id_kind(t) => {
                return Err(failure_at(
                    self.start(),
                    format!(
                        "unknown diagram kind `{}`: use `context`, `container`, `component`, `dynamic` or `deployment`",
                        self.raw(self.i)
                    ),
                )
                .into());
            }
            _ => None,
        };
        if let Some(kind) = kind {
            self.doc.kind = kind;
            self.i += 1;
        }
        self.eol()
    }

    fn place(&mut self, node: ElementNode) {
        match self.open.last_mut() {
            Some(parent) => parent.children.push(node),
            None => self.doc.statements.push(Statement::Element(node)),
        }
    }

    fn statement(&mut self, k: Tok) -> Step<()> {
        if !self.open.is_empty() {
            return match k {
                Tok::RBrace => {
                    self.i += 1;
                    let node = self.open.pop().expect("an open body");
                    self.place(node);
                    self.eol()
                }
                _ if element_kind(k).is_some() && !is_arrow(self.tok_at(self.i + 1)) => self.element(),
                _ => Err(self
                    .fail("an element or `}` (a body holds elements only; relations, styles and the rest go outside)")
                    .into()),
            };
        }
        if (id_kind(k) && is_arrow(self.tok_at(self.i + 1))) || k == Tok::Step {
            return self.relation();
        }
        if element_kind(k).is_some() {
            return self.element();
        }
        match k {
            Tok::Title | Tok::AccTitle | Tok::AccDescr => self.text(k),
            Tok::Word(Some(Kw::Direction)) => self.direction(),
            Tok::Word(Some(Kw::Legend)) => self.legend(),
            Tok::Word(Some(Kw::Style)) => self.style(),
            Tok::RBrace => Err(self.fail("a statement (no `{` is open to close)").into()),
            _ if id_kind(k) && id_kind(self.tok_at(self.i + 1)) => Err(failure_at(
                self.start(),
                format!(
                    "unknown element kind `{}`: use `person`, `softwareSystem`, `container`, `component`, `group`, `deploymentNode` or `infrastructureNode`",
                    self.raw(self.i)
                ),
            )
            .into()),
            _ if id_kind(k) => {
                self.i += 1;
                Err(self.fail("an arrow such as `-->`").into())
            }
            _ => Err(self.fail("a statement").into()),
        }
    }

    /// `elemKind id STRING (STRING STRING?)? ("instances" STRING)? TAG* body?`
    fn element(&mut self) -> Step<()> {
        let kind = element_kind(self.tok()).expect("an element kind");
        self.i += 1;
        let id_at = self.id()?;
        let at = self.t[id_at].start;
        let name_at = self.expect(Tok::Str, "a name in quotes, as in `\"Name\"`")?;
        let mut node = ElementNode {
            kind,
            id: self.raw(id_at).to_owned(),
            at,
            name: unquote(self.raw(name_at)),
            description: None,
            technology: None,
            instances: None,
            tags: vec![],
            children: vec![],
        };
        if self.tok() == Tok::Str {
            node.description = Some(unquote(self.raw(self.i)));
            self.i += 1;
            if self.tok() == Tok::Str {
                node.technology = Some(unquote(self.raw(self.i)));
                self.i += 1;
            }
        }
        if self.tok() == Tok::Word(Some(Kw::Instances)) {
            self.i += 1;
            let n = self.expect(Tok::Str, "a number in quotes, as in `instances \"3\"`")?;
            node.instances = Some(unquote(self.raw(n)));
        }
        while self.tok() == Tok::Tag {
            node.tags.push(self.raw(self.i)[3..].to_owned());
            self.i += 1;
        }
        if self.tok() != Tok::LBrace {
            self.place(node);
            return self.eol();
        }
        self.i += 1;
        if self.tok() == Tok::RBrace {
            self.i += 1;
            self.place(node);
            return self.eol();
        }
        if self.tok() != Tok::Eof {
            self.expect(Tok::Newline, "a line break (start the body on the next line)")?;
        }
        self.open.push(node);
        Ok(())
    }

    /// `(STEP ":")? id arrow id (":" STRING STRING?)? TAG*`
    fn relation(&mut self) -> Step<()> {
        let mut step = None;
        if self.tok() == Tok::Step {
            step = Some(self.raw(self.i).parse::<u64>().unwrap_or(u64::MAX));
            self.i += 1;
            self.expect(Tok::Colon, "`:` after a step number")?;
        }
        let left = self.id()?;
        let arrow = self.tok();
        if !is_arrow(arrow) {
            return Err(self.fail("an arrow such as `-->`").into());
        }
        self.i += 1;
        let right = self.id()?;
        let (from, to) = if arrow == Tok::ArrowLeft { (right, left) } else { (left, right) };
        let mut node = RelationNode {
            from: self.raw(from).to_owned(),
            from_at: self.t[from].start,
            to: self.raw(to).to_owned(),
            to_at: self.t[to].start,
            start: arrow == Tok::ArrowBoth,
            end: arrow != Tok::ArrowUndirected,
            step,
            description: None,
            technology: None,
            tags: vec![],
        };
        if self.tok() == Tok::Colon {
            self.i += 1;
            let d = self.expect(Tok::Str, "a relation label in quotes, as in `a --> b : \"Uses\"`")?;
            node.description = Some(unquote(self.raw(d)));
            if self.tok() == Tok::Str {
                node.technology = Some(unquote(self.raw(self.i)));
                self.i += 1;
            }
        }
        while self.tok() == Tok::Tag {
            node.tags.push(self.raw(self.i)[3..].to_owned());
            self.i += 1;
        }
        self.doc.statements.push(Statement::Relation(node));
        self.eol()
    }

    /// `title …`, `accTitle: …` and `accDescr …`.
    fn text(&mut self, k: Tok) -> Step<()> {
        let raw = self.raw(self.i);
        self.i += 1;
        let statement = match k {
            Tok::Title => Statement::Title(crate::parse::trim(&raw["title".len()..]).to_owned()),
            Tok::AccTitle => Statement::AccTitle(acc_value(raw)),
            _ => Statement::AccDescr(acc_value(raw)),
        };
        self.doc.statements.push(statement);
        self.eol()
    }

    fn direction(&mut self) -> Step<()> {
        use crate::diagrams::c4::db::Direction as D;
        self.i += 1;
        let d = match self.tok() {
            Tok::Word(Some(Kw::Tb)) => D::TB,
            Tok::Word(Some(Kw::Bt)) => D::BT,
            Tok::Word(Some(Kw::Lr)) => D::LR,
            Tok::Word(Some(Kw::Rl)) => D::RL,
            _ => return Err(self.fail("a direction: `TB`, `BT`, `LR` or `RL`").into()),
        };
        self.i += 1;
        self.doc.statements.push(Statement::Direction(d));
        self.eol()
    }

    fn legend(&mut self) -> Step<()> {
        self.i += 1;
        let on = match self.tok() {
            Tok::Word(Some(Kw::On)) => true,
            Tok::Word(Some(Kw::Off)) => false,
            _ => return Err(self.fail("`on` or `off`").into()),
        };
        self.i += 1;
        self.doc.statements.push(Statement::Legend(on));
        self.eol()
    }

    /// `style id entry ("," entry)*`
    fn style(&mut self) -> Step<()> {
        self.i += 1;
        let target = self.id()?;
        let target = self.raw(target).to_owned();
        let mut entries = vec![self.entry()?];
        while self.tok() == Tok::Comma {
            self.i += 1;
            entries.push(self.entry()?);
        }
        self.doc.statements.push(Statement::Style(StyleNode { target, entries }));
        self.eol()
    }

    /// `id ":" (HEX | COLOR_FUNCTION | id)`
    fn entry(&mut self) -> Step<(String, String)> {
        let key = self.id()?;
        self.expect(Tok::Colon, "`:` (a style entry is `key:value`, as in `fill:#1f2937`)")?;
        if self.unreadable_value() {
            let start = self.t[key].start;
            let end = self.value_end(self.start());
            self.doc.unreadable.push(self.src[start..end].to_owned());
            return Err(Stop::Drop);
        }
        let value = match self.tok() {
            Tok::Hex | Tok::ColorFunction => {
                self.i += 1;
                self.i - 1
            }
            _ => self.id()?,
        };
        Ok((self.raw(key).to_owned(), self.raw(value).to_owned()))
    }

    /// A style value the lexer cannot read: stray characters (`#12`), or a
    /// word they follow with no blank between (`rgb(1, 2` with no `)`). An
    /// unclosed text is an error as elsewhere.
    fn unreadable_value(&self) -> bool {
        let stray = |j: usize| self.tok_at(j) == Tok::Error && !self.raw(j).starts_with(['"', '\'']);
        let glued = id_kind(self.tok()) && self.t.get(self.i + 1).is_some_and(|n| n.start == self.t[self.i].end);
        stray(self.i) || (glued && stray(self.i + 1))
    }

    /// The end of a style value from `at`: a blank or `,` outside
    /// parentheses, `%%` or the line end.
    fn value_end(&self, at: usize) -> usize {
        let b = self.src.as_bytes();
        let mut depth = 0i32;
        let mut i = at;
        while i < b.len() {
            let c = b[i];
            if c == b'\n' || c == b'\r' || (c == b'%' && b.get(i + 1) == Some(&b'%')) {
                break;
            }
            if c == b'(' {
                depth += 1;
            } else if c == b')' {
                depth -= 1;
            } else if depth <= 0 && (c == b' ' || c == b'\t' || c == b',') {
                break;
            }
            i += 1;
        }
        i
    }
}

/// The text of an `accTitle:` or `accDescr` token: after the `:`, trimmed,
/// or the lines between the braces, each trimmed.
fn acc_value(raw: &str) -> String {
    let at = raw.find([':', '{']).unwrap_or(raw.len());
    let rest = &raw[at..];
    match rest.strip_prefix('{') {
        None => crate::parse::trim(rest.get(1..).unwrap_or("")).to_owned(),
        Some(body) => {
            let body = body.strip_suffix('}').unwrap_or(body);
            let lines: Vec<&str> = body.split(['\n', '\r']).map(crate::parse::trim).collect();
            crate::parse::trim(&lines.join("\n")).to_owned()
        }
    }
}

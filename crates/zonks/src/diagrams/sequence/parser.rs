//! The sequence grammar (`sequenceDiagram.jison`): its lexer rules in
//! order (the grammar is `case-insensitive`) with the lexer states
//! (participant ids and aliases, participant configuration, the rest of a
//! block's line, accessibility values), and its statements, built into the
//! statement objects the grammar's actions build and handed to `yy.apply`.
//! The objects stay JSON values, as in the grammar.
//!
//! ```text
//! start: NEWLINE* SD line* EOF
//! line: statement | NEWLINE | INVALID
//! statement: participant_statement | "create" participant_statement
//!          | "box" restOfLine (participant_statement | NEWLINE)* "end"
//!          | signal NEWLINE | "autonumber" (NUM NUM? | "off")? NEWLINE
//!          | ("activate" | "deactivate") actor NEWLINE
//!          | "note" (placement actor | "over" actor ("," actor)?) TXT NEWLINE
//!          | ("links" | "link" | "properties" | "details") actor TXT NEWLINE
//!          | title | legacy_title | acc_title acc_title_value
//!          | acc_descr acc_descr_value | acc_descr_multiline_value
//!          | ("loop" | "rect" | "opt" | "break") restOfLine line* "end"
//!          | "alt" restOfLine line* ("else" restOfLine line*)* "end"
//!          | ("par" | "par_over") restOfLine line* ("and" restOfLine line*)* "end"
//!          | "critical" restOfLine line* ("option" restOfLine line*)* "end"
//! participant_statement: ("participant" | "actor") ACTOR config? ("as" restOfLine)? NEWLINE
//!          | "destroy" actor NEWLINE
//! signal: actor "()"? signaltype ("+" | "-" | "()")? actor TXT
//! actor: ACTOR | "link"
//! ```
use super::db::{LineType, Placement, SequenceDb};
use super::statement::{ActorTextKind, Draw, NoteActors, Participant, Statement, Text};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, line_len, run, spaces_len, word};
use crate::parse::{failure_at, js_space, substring, trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Newline,
    Sd,
    Invalid,
    Create,
    Box,
    RestOfLine,
    End,
    Autonumber,
    Num,
    Off,
    Activate,
    Deactivate,
    Title,
    LegacyTitle,
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultilineValue,
    Loop,
    Rect,
    Opt,
    Alt,
    Else,
    Par,
    ParOver,
    And,
    Critical,
    Option,
    Break,
    Participant,
    ParticipantActor,
    Destroy,
    As,
    Note,
    Over,
    LeftOf,
    RightOf,
    Links,
    Link,
    Properties,
    Details,
    Comma,
    Plus,
    Minus,
    /// `()`.
    Central,
    Actor,
    ConfigStart,
    ConfigContent,
    ConfigEnd,
    Arrow(LineType),
    Txt,
    /// `$end`.
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    Id,
    Alias,
    Line,
    Config,
    /// Right after an arrow (Mermaid 13, D875): a `-` or `+` is the
    /// activation shortcut, never the start of another arrow.
    ArrowEnd,
}

/// `[^\n]` length of one character as JavaScript's `.`/`[^…]` match it: a
/// code unit, so an astral character is never followed by an ASCII one.
fn bmp(c: char) -> bool {
    c.len_utf16() == 1
}

/// The arrows in rule order, with their line types.
const ARROWS: &[(&str, LineType)] = &[
    ("->>", LineType::Solid),
    ("<<->>", LineType::BidirectionalSolid),
    ("-->>", LineType::Dotted),
    ("<<-->>", LineType::BidirectionalDotted),
    ("->", LineType::SolidOpen),
    ("-->", LineType::DottedOpen),
    ("-x", LineType::SolidCross),
    ("--x", LineType::DottedCross),
    ("-)", LineType::SolidPoint),
    ("--)", LineType::DottedPoint),
    ("--|\\", LineType::SolidTopDotted),
    ("--|/", LineType::SolidBottomDotted),
    ("--\\\\", LineType::StickTopDotted),
    ("--//", LineType::StickBottomDotted),
    ("/|--", LineType::SolidArrowTopReverseDotted),
    ("\\|--", LineType::SolidArrowBottomReverseDotted),
    ("//--", LineType::StickArrowTopReverseDotted),
    ("\\\\--", LineType::StickArrowBottomReverseDotted),
    ("-|\\", LineType::SolidTop),
    ("-|/", LineType::SolidBottom),
    ("-\\\\", LineType::StickTop),
    ("-//", LineType::StickBottom),
    ("/|-", LineType::SolidArrowTopReverse),
    ("\\|-", LineType::SolidArrowBottomReverse),
    ("//-", LineType::StickArrowTopReverse),
    ("\\\\-", LineType::StickArrowBottomReverse),
];

/// `([0-9]+(\.[0-9]{1,2})?|\.[0-9]{1,2})(?=[ \n]+)`: the length.
fn num(rest: &str) -> Option<usize> {
    let digits = |s: &str| run(s, |c| c.is_ascii_digit());
    let ahead = |at: usize| rest[at..].starts_with([' ', '\n']);
    let fraction = |at: usize| -> Option<usize> {
        let after = rest[at..].strip_prefix('.')?;
        let n = digits(after).min(2);
        (1..=n).rev().map(|k| at + 1 + k).find(|&end| ahead(end))
    };
    let int = digits(rest);
    if int > 0 {
        return fraction(int).or_else(|| ahead(int).then_some(int));
    }
    fraction(0)
}

/// The characters `[^\/\\\+\()\+<\->\->:\n,;]` excludes (an actor's first
/// run) and `[^\+<\->\->:\n,;]` (its later runs).
fn actor_head(c: char) -> bool {
    !matches!(c, '/' | '\\' | '+' | '(' | ')' | '<' | '-' | '>' | ':' | '\n' | ',' | ';')
}

fn actor_tail(c: char) -> bool {
    !matches!(c, '+' | '<' | '-' | '>' | ':' | '\n' | ',' | ';')
}

/// The arrow-like starts after which an actor ends (the rule's negative
/// lookahead, case-insensitively).
fn arrow_ahead(rest: &str) -> bool {
    ["-x", "-)", "-|\\", "-\\", "-/", "-|/", "/|-", "\\|-", "//-", "\\\\-", "--", "()"]
        .iter()
        .any(|p| crate::parse::lines::keyword(rest, p))
}

/// The `ACTOR` rule: `[^…]+((?!arrow)[\-]*[^…]+)*`.
fn actor_len(rest: &str) -> Option<usize> {
    let mut len = run(rest, actor_head);
    if len == 0 {
        return None;
    }
    loop {
        let at = &rest[len..];
        if arrow_ahead(at) {
            return Some(len);
        }
        let dashes = run(at, |c| c == '-');
        let tail = run(&at[dashes..], actor_tail);
        if tail == 0 {
            return Some(len);
        }
        len += dashes + tail;
    }
}

/// `kw\s*sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    if !crate::parse::lines::keyword(rest, kw) {
        return None;
    }
    let at = kw.len() + spaces_len(&rest[kw.len()..]);
    rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
}

/// `(?=\s+as\s)`.
fn alias_ahead(rest: &str) -> bool {
    let gap = spaces_len(rest);
    gap > 0 && crate::parse::lines::keyword(&rest[gap..], "as") && rest[gap + 2..].starts_with(js_space)
}

/// `[^#\n;]*`.
fn text_len(rest: &str) -> usize {
    run(rest, |c| !matches!(c, '#' | '\n' | ';'))
}

/// `((?!\n)\s)+`: same-line white space.
fn blanks(rest: &str) -> usize {
    run(rest, |c| c != '\n' && js_space(c))
}

fn rules<'a>(lx: &mut Lexer<'a, S>, rest: &'a str) -> Rule<K> {
    if let Some(state) = lx.state() {
        return state_rules(lx, state, rest);
    }
    let Some(first) = rest.chars().next() else {
        // `$`.
        return Some((0, Some(K::Newline)));
    };
    if first == '\n' {
        return Some((run(rest, |c| c == '\n'), Some(K::Newline)));
    }
    if js_space(first) {
        return Some((spaces_len(rest), None));
    }
    if first == '#' || (first == '%' && !rest[1..].starts_with('{')) {
        return Some((line_len(rest), None));
    }
    let after = &rest[first.len_utf8()..];
    if first != '}' && bmp(first) && after.starts_with("%%") {
        return Some((first.len_utf8() + line_len(after), None));
    }
    if let Some(len) = num(rest) {
        return Some((len, Some(K::Num)));
    }
    for (kw, state, kind) in [
        ("box", Some(S::Line), K::Box),
        ("participant", Some(S::Id), K::Participant),
        ("actor", Some(S::Id), K::ParticipantActor),
        ("create", None, K::Create),
        ("destroy", Some(S::Id), K::Destroy),
        ("loop", Some(S::Line), K::Loop),
        ("rect", Some(S::Line), K::Rect),
        ("opt", Some(S::Line), K::Opt),
        ("alt", Some(S::Line), K::Alt),
        ("else", Some(S::Line), K::Else),
        ("par", Some(S::Line), K::Par),
        ("par_over", Some(S::Line), K::ParOver),
        ("and", Some(S::Line), K::And),
        ("critical", Some(S::Line), K::Critical),
        ("option", Some(S::Line), K::Option),
        ("break", Some(S::Line), K::Break),
        ("end", None, K::End),
        ("left of", None, K::LeftOf),
        ("right of", None, K::RightOf),
    ] {
        if word(rest, kw) {
            if let Some(state) = state {
                lx.begin(state);
            }
            return Some((kw.len(), Some(kind)));
        }
    }
    for (kw, kind) in [
        ("links", K::Links),
        ("link", K::Link),
        ("properties", K::Properties),
        ("details", K::Details),
    ] {
        // `kw(?=[ \t]+[^\/\\\+\(\)<>:\n,;\s\-])`.
        if crate::parse::lines::keyword(rest, kw) {
            let gap = run(&rest[kw.len()..], |c| c == ' ' || c == '\t');
            let next = rest[kw.len() + gap..].chars().next();
            if gap > 0 && next.is_some_and(|c| !js_space(c) && !matches!(c, '/' | '\\' | '+' | '(' | ')' | '<' | '>' | ':' | '\n' | ',' | ';' | '-'))
            {
                return Some((kw.len(), Some(kind)));
            }
        }
    }
    for (kw, kind, state) in [
        ("over", K::Over, None),
        ("note", K::Note, None),
        ("activate", K::Activate, Some(S::Id)),
        ("deactivate", K::Deactivate, Some(S::Id)),
    ] {
        if word(rest, kw) {
            if let Some(state) = state {
                lx.begin(state);
            }
            return Some((kw.len(), Some(kind)));
        }
    }
    // `title\s[^#\n;]+` and `title:\s[^#\n;]+`.
    for (head, kind) in [("title", K::Title), ("title:", K::LegacyTitle)] {
        if crate::parse::lines::keyword(rest, head)
            && let Some(space) = rest[head.len()..].chars().next().filter(|&c| js_space(c))
        {
            let start = head.len() + space.len_utf8();
            let len = text_len(&rest[start..]);
            if len > 0 {
                return Some((start + len, Some(kind)));
            }
        }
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
    for (kw, kind) in [("sequenceDiagram", K::Sd), ("autonumber", K::Autonumber), ("off", K::Off)] {
        if word(rest, kw) {
            return Some((kw.len(), Some(kind)));
        }
    }
    match first {
        ',' => return Some((1, Some(K::Comma))),
        ';' => return Some((1, Some(K::Newline))),
        _ => {}
    }
    if let Some(len) = actor_len(rest) {
        return Some((len, Some(K::Actor)));
    }
    for &(arrow, kind) in ARROWS {
        if crate::parse::lines::keyword(rest, arrow) {
            lx.begin(S::ArrowEnd);
            return Some((arrow.len(), Some(K::Arrow(kind))));
        }
    }
    match first {
        ':' => Some((1 + text_len(after), Some(K::Txt))),
        '+' => Some((1, Some(K::Plus))),
        '-' => Some((1, Some(K::Minus))),
        '(' if after.starts_with(')') => Some((2, Some(K::Central))),
        '\r' | '\u{2028}' | '\u{2029}' => None,
        c => Some((c.len_utf8(), Some(K::Invalid))),
    }
}

fn state_rules<'a>(lx: &mut Lexer<'a, S>, state: S, rest: &'a str) -> Rule<K> {
    let skip = |rest: &str| -> Option<usize> {
        let b = blanks(rest);
        if b > 0 {
            return Some(b);
        }
        rest.starts_with('#').then(|| line_len(rest))
    };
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
        S::Line => {
            if let Some(len) = skip(rest) {
                return Some((len, None));
            }
            lx.pop();
            Some((text_len(rest), Some(K::RestOfLine)))
        }
        S::Alias => {
            if let Some(len) = skip(rest) {
                return Some((len, None));
            }
            lx.pop();
            lx.pop();
            if word(rest, "as") {
                lx.begin(S::Line);
                return Some((2, Some(K::As)));
            }
            Some((0, Some(K::Newline)))
        }
        S::Config => {
            let content = run(rest, |c| c != '}');
            if content > 0 {
                return Some((content, Some(K::ConfigContent)));
            }
            if !rest.starts_with('}') {
                return None;
            }
            lx.pop();
            if alias_ahead(&rest[1..]) {
                lx.begin(S::Alias);
            } else {
                lx.pop();
            }
            Some((1, Some(K::ConfigEnd)))
        }
        S::Id => id_rules(lx, rest, skip),
        S::ArrowEnd => {
            // `(?!\n)\s+` is skipped whole (a run of `\s` that does not
            // start with a line break); anything else leaves the state
            // without reading, and the initial state reads it.
            if rest.starts_with(|c: char| c != '\n' && js_space(c)) {
                return Some((spaces_len(rest), None));
            }
            lx.pop();
            match rest.chars().next() {
                Some('-') => Some((1, Some(K::Minus))),
                Some('+') => Some((1, Some(K::Plus))),
                _ => rules(lx, rest),
            }
        }
    }
}

/// The participant id state's rules.
fn id_rules<'a>(lx: &mut Lexer<'a, S>, rest: &'a str, skip: impl Fn(&str) -> Option<usize>) -> Rule<K> {
    if let Some(len) = skip(rest) {
        return Some((len, None));
    }
    if rest.starts_with("@{") {
        lx.begin(S::Config);
        return Some((2, Some(K::ConfigStart)));
    }
    // `[^<>:\n,;@\s]+` followed by `\s*@\{` or `\s+as\s`.
    let id = run(rest, |c| !matches!(c, '<' | '>' | ':' | '\n' | ',' | ';' | '@') && !js_space(c));
    if id > 0 {
        let after = &rest[id..];
        if after[spaces_len(after)..].starts_with("@{") {
            return Some((id, Some(K::Actor)));
        }
        if alias_ahead(after) {
            lx.begin(S::Alias);
            return Some((id, Some(K::Actor)));
        }
    }
    // `[^<>:\n,;@]+(?=\s*[\n;#]|$)`: the longest such run.
    let class = |c: char| !matches!(c, '<' | '>' | ':' | '\n' | ',' | ';' | '@');
    let full = run(rest, class);
    let ahead = |at: usize| {
        let tail = &rest[at..];
        let gap = spaces_len(tail);
        tail.is_empty() || tail[..gap].contains('\n') || tail[gap..].starts_with([';', '#'])
    };
    let mut ends: Vec<usize> = rest[..full].char_indices().map(|(i, _)| i).skip(1).collect();
    ends.push(full);
    if full > 0
        && let Some(&len) = ends.iter().rev().find(|&&end| ahead(end))
    {
        lx.pop();
        return Some((len, Some(K::Actor)));
    }
    // `[^<>:\n,;@]*<[^\n]*` and `[^\n]+`: invalid to the line end.
    let len = line_len(rest);
    if len == 0 {
        return None;
    }
    lx.pop();
    Some((len, Some(K::Invalid)))
}

/// `Number(text)` for a `NUM` token (digits with an optional fraction);
/// `None` where the JSON value would not hold it (not finite).
fn js_number(text: &str) -> Option<f64> {
    Some(crate::config::js::number_text(text)).filter(|v| v.is_finite())
}

/// `parseMessage(str)`: `{text, wrap}` with the `wrap:`/`nowrap:` prefix
/// removed (`wrap` absent when neither is given).
fn parse_message(text: &str) -> Text {
    let (text, wrap) = extract_wrap(trim(text));
    Text { text, wrap }
}

/// `extractWrap(text)`: the text without a leading `:?wrap:`/`:?nowrap:`.
pub(super) fn extract_wrap(text: &str) -> (String, Option<bool>) {
    let text = trim(text);
    let body = text.strip_prefix(':').unwrap_or(text);
    let (wrap, rest) = if let Some(rest) = body.strip_prefix("wrap:") {
        (Some(true), rest)
    } else if let Some(rest) = body.strip_prefix("nowrap:") {
        (Some(false), rest)
    } else {
        (None, text)
    };
    (trim(rest).to_owned(), wrap)
}

struct Parser<'a, 'd> {
    tokens: Tokens<'a, S, K>,
    db: &'d mut SequenceDb,
}

type Tok<'a> = Token<'a, K>;

/// What `participant_statement` declares: a participant, or a destroyed
/// one.
enum Declared {
    Add(Participant),
    Destroy(String),
}

impl Declared {
    /// The statement as written (`addParticipant`, `destroyParticipant`).
    fn statement(self) -> Statement {
        match self {
            Self::Add(p) => Statement::AddParticipant(p),
            Self::Destroy(actor) => Statement::DestroyParticipant(actor),
        }
    }
}

/// A block whose lines are being read: the token of its next section, if
/// it has sections, and its closing line type.
struct OpenBlock {
    separator: Option<K>,
    end: LineType,
}

impl<'a> Parser<'a, '_> {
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

    fn newline(&mut self) -> Result<(), ParseFailure> {
        self.expect(K::Newline, "a line break").map(|_| ())
    }

    /// `actor`: `{type: 'addParticipant', actor}`, its key.
    fn actor(&mut self) -> Result<String, ParseFailure> {
        let t = self.bump()?;
        match t.kind {
            K::Actor | K::Link => Ok(trim(t.text).to_owned()),
            _ => Err(self.tokens.expected(&t, "a participant")),
        }
    }

    /// `text2`: the message after `:`.
    fn text(&mut self) -> Result<Text, ParseFailure> {
        let t = self.expect(K::Txt, "`:` and a text")?;
        Ok(parse_message(&substring(trim(t.text), 1, None)))
    }

    fn rest_of_line(&mut self) -> Result<&'a str, ParseFailure> {
        Ok(self.expect(K::RestOfLine, "the rest of the line")?.text)
    }

    /// A db call's failure at token `t`.
    fn at<T>(t: &Tok<'_>, r: Result<T, String>) -> Result<T, ParseFailure> {
        r.map_err(|m| failure_at(t.at, m))
    }

    /// `line*`: the statements up to a token no line starts with, appended
    /// to `doc` in source order. Blocks (`loop`, `alt`, …) nest on an
    /// explicit stack of the open ones, so nesting depth is not bounded by
    /// the call stack: a token no line starts with ends the innermost open
    /// block's section (its next section or its `end`), or the document.
    fn document(&mut self, doc: &mut Vec<Statement>) -> Result<(), ParseFailure> {
        let mut open: Vec<OpenBlock> = vec![];
        loop {
            let t = self.peek()?;
            match t.kind {
                K::Newline | K::Invalid => {
                    self.bump()?;
                }
                K::Title => {
                    self.bump()?;
                    let title = substring(t.text, 6, None);
                    Self::at(&t, self.db.set_diagram_title(&title))?;
                }
                K::LegacyTitle => {
                    self.bump()?;
                    let title = substring(t.text, 7, None);
                    Self::at(&t, self.db.set_diagram_title(&title))?;
                }
                K::AccTitle => {
                    self.bump()?;
                    let v = self.expect(K::AccTitleValue, "the accessibility title")?;
                    Self::at(&v, self.db.set_acc_title(trim(v.text)))?;
                }
                K::AccDescr => {
                    self.bump()?;
                    let v = self.expect(K::AccDescrValue, "the accessibility description")?;
                    Self::at(&v, self.db.set_acc_description(trim(v.text)))?;
                }
                K::AccDescrMultilineValue => {
                    self.bump()?;
                    Self::at(&t, self.db.set_acc_description(trim(t.text)))?;
                }
                K::Participant | K::ParticipantActor | K::Destroy => {
                    doc.push(self.participant()?.statement());
                }
                K::Create => {
                    self.bump()?;
                    let next = self.peek()?;
                    if !matches!(next.kind, K::Participant | K::ParticipantActor | K::Destroy) {
                        return Err(self.tokens.expected(&next, "a participant statement"));
                    }
                    // The statement's `type` becomes `createParticipant`.
                    doc.push(Statement::CreateParticipant(match self.participant()? {
                        Declared::Add(p) => p,
                        Declared::Destroy(actor) => Participant::named(actor),
                    }));
                }
                K::Box => self.boxed(doc)?,
                K::Autonumber => doc.push(self.autonumber()?),
                K::Activate | K::Deactivate => {
                    self.bump()?;
                    let actor = self.actor()?;
                    self.newline()?;
                    let line = if t.kind == K::Activate {
                        LineType::ActiveStart
                    } else {
                        LineType::ActiveEnd
                    };
                    doc.push(Statement::ActorSignal { line, actor });
                }
                K::Note => {
                    self.note(doc)?;
                    self.newline()?;
                }
                K::Links | K::Properties | K::Details => {
                    self.bump()?;
                    self.actor_text(t.kind, doc)?;
                    self.newline()?;
                }
                K::Link => {
                    self.bump()?;
                    // `link actor text2`, or `link` as the actor of a signal.
                    if matches!(self.peek()?.kind, K::Actor | K::Link) {
                        self.actor_text(K::Link, doc)?;
                    } else {
                        self.signal(trim(t.text).to_owned(), doc)?;
                    }
                    self.newline()?;
                }
                K::Actor => {
                    let from = self.actor()?;
                    self.signal(from, doc)?;
                    self.newline()?;
                }
                K::Loop | K::Rect | K::Opt | K::Break => open.push(self.block(t.kind, doc)?),
                K::Alt => open.push(self.sections(K::Else, doc)?),
                K::Par | K::ParOver => open.push(self.sections(K::And, doc)?),
                K::Critical => open.push(self.sections(K::Option, doc)?),
                _ => {
                    let Some(block) = open.last() else {
                        return Ok(());
                    };
                    match block.separator {
                        Some(separator) if t.kind == separator => {
                            self.bump()?;
                            let text = parse_message(self.rest_of_line()?);
                            let line = match separator {
                                K::Else => LineType::AltElse,
                                K::And => LineType::ParAnd,
                                _ => LineType::CriticalOption,
                            };
                            doc.push(Statement::BlockStart { line, text });
                        }
                        _ => {
                            self.expect(K::End, "`end`")?;
                            doc.push(Statement::BlockEnd {
                                line: block.end,
                                anchor: None,
                            });
                            open.pop();
                        }
                    }
                }
            }
        }
    }

    /// `participant_statement`.
    fn participant(&mut self) -> Result<Declared, ParseFailure> {
        let kw = self.bump()?;
        let actor = self.actor()?;
        if kw.kind == K::Destroy {
            self.newline()?;
            return Ok(Declared::Destroy(actor));
        }
        let mut participant = Participant::named(actor);
        if self.peek()?.kind == K::ConfigStart {
            self.bump()?;
            let content = self.expect(K::ConfigContent, "the participant configuration")?;
            self.expect(K::ConfigEnd, "`}`")?;
            participant.config = Some(trim(content.text).to_owned());
        }
        participant.draw = Some(if kw.kind == K::Participant { Draw::Participant } else { Draw::Actor });
        if self.peek()?.kind == K::As {
            self.bump()?;
            participant.description = Some(parse_message(self.rest_of_line()?));
        }
        self.newline()?;
        Ok(Declared::Add(participant))
    }

    /// `box restOfLine box_section end`.
    fn boxed(&mut self, doc: &mut Vec<Statement>) -> Result<(), ParseFailure> {
        let t = self.bump()?;
        let text = self.rest_of_line()?;
        let data = Self::at(&t, self.db.parse_box_data(text))?;
        doc.push(Statement::BoxStart(data));
        loop {
            match self.peek()?.kind {
                K::Newline => {
                    self.bump()?;
                }
                K::Participant | K::ParticipantActor | K::Destroy => {
                    doc.push(self.participant()?.statement());
                }
                _ => break,
            }
        }
        self.expect(K::End, "`end`")?;
        doc.push(Statement::BoxEnd);
        Ok(())
    }

    fn autonumber(&mut self) -> Result<Statement, ParseFailure> {
        self.bump()?;
        let t = self.bump()?;
        let stmt = match t.kind {
            K::Newline => {
                return Ok(Statement::SequenceIndex {
                    start: None,
                    step: None,
                    visible: true,
                });
            }
            K::Off => Statement::SequenceIndex {
                start: None,
                step: None,
                visible: false,
            },
            K::Num => {
                let step = if self.peek()?.kind == K::Num {
                    js_number(self.bump()?.text)
                } else {
                    Some(1.0)
                };
                Statement::SequenceIndex {
                    start: js_number(t.text),
                    step,
                    visible: true,
                }
            }
            _ => return Err(self.tokens.expected(&t, "a number, `off` or a line break")),
        };
        self.newline()?;
        Ok(stmt)
    }

    /// `note placement actor text2` and `note over actor_pair text2`: the
    /// actors, then the note.
    fn note(&mut self, doc: &mut Vec<Statement>) -> Result<(), ParseFailure> {
        self.bump()?;
        let t = self.bump()?;
        let placement = match t.kind {
            K::LeftOf => Placement::LeftOf,
            K::RightOf => Placement::RightOf,
            K::Over => {
                let first = self.actor()?;
                let second = if self.peek()?.kind == K::Comma {
                    self.bump()?;
                    Some(self.actor()?)
                } else {
                    None
                };
                let text = self.text()?;
                doc.push(Statement::AddParticipant(Participant::named(first.clone())));
                if let Some(second) = &second {
                    doc.push(Statement::AddParticipant(Participant::named(second.clone())));
                }
                // `[].concat(pair, pair).slice(0, 2)`: one actor twice.
                let second = second.unwrap_or_else(|| first.clone());
                doc.push(Statement::AddNote {
                    actors: NoteActors::Over(first, second),
                    placement: Placement::Over,
                    text,
                });
                return Ok(());
            }
            _ => return Err(self.tokens.expected(&t, "`left of`, `right of` or `over`")),
        };
        let actor = self.actor()?;
        let text = self.text()?;
        doc.push(Statement::AddParticipant(Participant::named(actor.clone())));
        doc.push(Statement::AddNote {
            actors: NoteActors::Beside(actor),
            placement,
            text,
        });
        Ok(())
    }

    /// `links`/`link`/`properties`/`details` `actor text2`.
    fn actor_text(&mut self, kind: K, doc: &mut Vec<Statement>) -> Result<(), ParseFailure> {
        let actor = self.actor()?;
        let text = self.text()?;
        let kind = match kind {
            K::Links => ActorTextKind::Links,
            K::Link => ActorTextKind::Link,
            K::Properties => ActorTextKind::Properties,
            _ => ActorTextKind::Details,
        };
        doc.push(Statement::AddParticipant(Participant::named(actor.clone())));
        doc.push(Statement::ActorText { kind, actor, text });
        Ok(())
    }

    fn signal_type(&mut self) -> Result<LineType, ParseFailure> {
        let t = self.bump()?;
        match t.kind {
            K::Arrow(kind) => Ok(kind),
            _ => Err(self.tokens.expected(&t, "an arrow")),
        }
    }

    /// `signal` after its first actor `from`: both actors, the message, and
    /// the activation or central connection it implies.
    fn signal(&mut self, from: String, doc: &mut Vec<Statement>) -> Result<(), ParseFailure> {
        // `()` before the arrow: a central connection, `()` after it too a
        // dual one; otherwise `+`, `-` or `()` after the arrow.
        let central_start = self.peek()?.kind == K::Central;
        if central_start {
            self.bump()?;
        }
        let line = self.signal_type()?;
        let modifier = self.peek()?.kind;
        let modified = if central_start {
            modifier == K::Central
        } else {
            matches!(modifier, K::Plus | K::Minus | K::Central)
        };
        if modified {
            self.bump()?;
        }
        let to = self.actor()?;
        let msg = self.text()?;
        // The message's activation and central connection, and the signals
        // of one actor that follow it.
        use LineType::{ActiveEnd, ActiveStart, CentralConnection, CentralConnectionReverse};
        let (activate, central, follow) = match (central_start, modified.then_some(modifier)) {
            (true, Some(_)) => (
                true,
                Some(LineType::CentralConnectionDual),
                vec![(CentralConnection, &to), (CentralConnectionReverse, &from)],
            ),
            (true, None) => (false, Some(CentralConnectionReverse), vec![(CentralConnectionReverse, &from)]),
            (false, Some(K::Plus)) => (true, None, vec![(ActiveStart, &to)]),
            (false, Some(K::Minus)) => (false, None, vec![(ActiveEnd, &from)]),
            (false, Some(_)) => (true, Some(CentralConnection), vec![(CentralConnection, &to)]),
            (false, None) => (false, None, vec![]),
        };
        let follow: Vec<Statement> = follow
            .into_iter()
            .map(|(line, actor)| Statement::ActorSignal { line, actor: actor.clone() })
            .collect();
        doc.push(Statement::AddParticipant(Participant::named(from.clone())));
        doc.push(Statement::AddParticipant(Participant::named(to.clone())));
        doc.push(Statement::AddMessage {
            from,
            to,
            line,
            msg,
            activate,
            central,
        });
        doc.extend(follow);
        Ok(())
    }

    /// The opening `loop`/`rect`/`opt`/`break` `restOfLine` of a block
    /// whose `document end` follows ([`Self::document`]).
    fn block(&mut self, kind: K, doc: &mut Vec<Statement>) -> Result<OpenBlock, ParseFailure> {
        self.bump()?;
        let text = self.rest_of_line()?;
        let (start, end) = match kind {
            K::Loop => (LineType::LoopStart, LineType::LoopEnd),
            K::Rect => (LineType::RectStart, LineType::RectEnd),
            K::Opt => (LineType::OptStart, LineType::OptEnd),
            _ => (LineType::BreakStart, LineType::BreakEnd),
        };
        doc.push(Statement::BlockStart {
            line: start,
            text: parse_message(text),
        });
        Ok(OpenBlock { separator: None, end })
    }

    /// The opening `alt`/`par`/`par_over`/`critical` `restOfLine` of a
    /// block whose sections, separated by `separator restOfLine`, and `end`
    /// follow ([`Self::document`]).
    fn sections(&mut self, separator: K, doc: &mut Vec<Statement>) -> Result<OpenBlock, ParseFailure> {
        let kw = self.bump()?;
        let text = parse_message(self.rest_of_line()?);
        let (start, end) = match kw.kind {
            K::Alt => (LineType::AltStart, LineType::AltEnd),
            K::Par => (LineType::ParStart, LineType::ParEnd),
            K::ParOver => (LineType::ParOverStart, LineType::ParEnd),
            _ => (LineType::CriticalStart, LineType::CriticalEnd),
        };
        doc.push(Statement::BlockStart { line: start, text });
        Ok(OpenBlock {
            separator: Some(separator),
            end,
        })
    }
}

/// `parser.parse(input)` into `db`: the statements, then `yy.apply`.
pub(super) fn parse(input: &str, db: &mut SequenceDb) -> Result<(), ParseFailure> {
    let mut p = Parser {
        tokens: Tokens::new(input, rules, K::Finish, "sequence diagram"),
        db,
    };
    while p.peek()?.kind == K::Newline {
        p.bump()?;
    }
    p.expect(K::Sd, "`sequenceDiagram`")?;
    let mut document = vec![];
    p.document(&mut document)?;
    let end = p.expect(K::Finish, "a statement")?;
    p.db.apply(document).map_err(|m| failure_at(end.at, m))
}

#[cfg(test)]
mod tests;

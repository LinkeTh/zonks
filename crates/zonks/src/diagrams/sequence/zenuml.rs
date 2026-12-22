//! ZenUML, the second syntax of sequence diagrams: its statements become the
//! sequence grammar's statement objects, which `SequenceDb::apply` applies
//! as for `sequenceDiagram` text. ZenUML diagrams so take the sequence
//! diagrams' look, configuration (`sequence.*`) and themes.
//!
//! ```text
//! document: "zenuml" (statement ";"?)*
//! statement: "title" restOfLine                               (at a line's start)
//!          | "accTitle" ":" restOfLine | "accDescr" (":" restOfLine | "{" … "}")
//!          | declaration+                     (on one line; a bare name only in the head)
//!          | "@Starter" "(" name? ")"             (before the messages: drawn first)
//!          | ("@return" | "@reply") name ("->" | "-->") name (":" restOfLine)?
//!          | name ("->" | "-->") name (":" restOfLine)? | name ":" restOfLine
//!          | assign? call block? | assign? (name "->")? "new" ID args? block?
//!          | "return" expression
//!          | "if" cond? block ("else" "if" cond block)* ("else" block)?
//!          | ("opt" | "par" | "while" | "for" | "forEach" | "foreach" | "loop") cond? block
//!          | "try" block ("catch" cond? block)* ("finally" block)?
//!          | "group" (ID | STRING | shortcode | colour)* "{" declaration* "}"     (a box)
//!          | "ref" "(" name ("," name)* ")" | "==" restOfLine                  (notes)
//! declaration: (annotator | "<<" text ">>")* name ("as" (ID | STRING))? (colour | width)*
//! assign: (ID? ID | STRING) "="                                          (the type, the variable)
//! call: name "->" name "." chain | name "." chain | name args | ID      (the last: a self call)
//! chain: method args? ("." method args?)*                         (drawn as one call's label)
//! name: ID | STRING                                                 (a participant: the content)
//! annotator: "@" ID           (Actor, Database, Boundary, Control, Entity, Collections, Queue;
//!                                                    any other draws a plain participant)
//! ```
//!
//! The translation: a declaration is a participant (an annotator its
//! type, `as` its label); a synchronous call is a solid message to the
//! callee, which a block or an assignment activates (the block's calls
//! come from the callee); `return x` is a dotted reply to the caller, and
//! an assignment `x = A.m()` replies `x` (`T x = A.m()`: `x : T`) at the
//! call's end, after the replies of its block, but a call to oneself is
//! labelled `x = m()` (`x:T = m()`) and replies nothing;
//! `A->B: text` is an asynchronous (`-)`) message (its text runs to the end
//! of the line, any `;` included, or in a block to its `}`), dotted after
//! `@return`;
//! `new A()` creates `A` with a dotted `«create»` message (`new A(x)`:
//! `«x»`; `a = new A()`
//! creates `a:A`; a participant already in use only gets the message). Calls outside
//! any block come from ZenUML's starter, an unnamed actor drawn first (its
//! key `_STARTER_` is reserved), or from `@Starter`'s participant, then
//! drawn first. A later declaration gives a participant its figure and
//! label (set on its first statement); colours and widths are not drawn
//! (a warning). The head is the text before the first message, fragment
//! or `@Starter(…)`: there a bare name declares a participant, after it
//! (and in blocks) it is a self call. `return` outside a call replies to
//! the participant itself.
//! `if`/`else` is `alt`, `opt` is `opt`, `while`/`for`/`forEach`/`loop`
//! are `loop`, `par` is `par`, `try`/`catch`/`finally` is `critical` with
//! an option per `catch` and `finally`; a fragment without messages is
//! drawn around the participant its statements run at (its end's anchor).
//! A call's or creation's block starts on its line: a `{` on the next one is
//! a section of its own. A fragment's may follow on a later line, but not
//! after a `//` comment (there Mermaid 13 draws the fragment empty and the
//! section apart).
//! `//` lines before a message, fragment, `ref` or divider are its comment,
//! a note above it (at the sender; a fragment's above its frame), read as
//! Markdown ([`comment_text`]). One at the end of a statement's line belongs
//! to the next statement; before anything else, at a block's end or inside a
//! statement they are skipped, as `/* … */` and `%%` comments always are.
//!
//! Texts are drawn as Mermaid 13 draws them: a message's with its quotes, a
//! `#35;` as written; character references (`&amp;`), tags and a written
//! `\n` read in most ([`decoded`]) and as written in the others
//! ([`Parser::written`]). A call's signature loses its spaces around
//! punctuation ([`signature`]).
//!
//! Text still being typed is drawn as far as it goes, by Mermaid 13's rules
//! and with a warning ([`Unfinished`]): a fragment without its `{ … }` body,
//! a block, `group` or `(` that is not closed (a `(` ends at its line), and
//! at the end of the text a call without its method (`A.`), a participant
//! with half an arrow (`A -`) or without its label (`A as`). What Mermaid 13
//! rejects (`A->`, `x =`, `try` without a block, a stray `}`, an unclosed
//! `"`), like anything else, fails at its position.
use super::db::{LineType, Placement, SequenceDb};
use super::statement::{BoxData, Draw, NoteActors, Participant, Statement, Text};
use crate::diagnostics::ParseFailure;
use crate::parse::{failure_at, found};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The deepest nesting of blocks (Mermaid 13's default `maxDepth`).
const MAX_DEPTH: usize = 100;
const LIMIT_STAGE: &str = "ZenUML parsing";
/// The key of ZenUML's starter, the caller of calls outside any block.
const STARTER: &str = "_STARTER_";
/// The stand-in actor of a divider's note until the participants are known.
const DIVIDER: &str = "\u{0}divider";
/// The stand-in for the first participant, which a comment outside any call
/// stands at.
const FIRST: &str = "\u{0}first";

/// ZenUML's reserved words (`title`, `accTitle` and `accDescr` are names
/// elsewhere).
const KEYWORDS: [&str; 26] = [
    "as", "group", "new", "return", "if", "else", "while", "for", "forEach", "foreach", "loop", "opt", "par", "try", "catch", "finally", "critical",
    "section", "frame", "ref", "const", "readonly", "static", "await", "true", "false",
];
/// The words that start a fragment, which end another one's label.
const FRAGMENTS: [&str; 12] = [
    "if", "while", "for", "forEach", "foreach", "loop", "opt", "par", "try", "critical", "section", "frame",
];
/// The words before an assignment or a call that are not drawn.
const MODIFIERS: [&str; 4] = ["const", "readonly", "static", "await"];

/// Mermaid 12's placeholder for an entity, around its name: a character
/// written as one is drawn as itself, never read as markup.
const ENTITY: (&str, &str) = ("ﬂ°", "¶ß");

type Res<T> = Result<T, ParseFailure>;

/// What a text still being typed lacks; the diagram is drawn as far as it
/// goes (Mermaid 13's `ZENUML_INCOMPLETE` and `ZENUML_UNCLOSED_BLOCK`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unfinished {
    Body,
    Block,
    Group,
    Parenthesis,
    Method,
    Arrow,
    Label,
}

impl Unfinished {
    fn message(self) -> &'static str {
        match self {
            Self::Body => "a ZenUML fragment has no `{ … }` body yet; it is drawn empty",
            Self::Block => "a ZenUML `{` is not closed; its block ends with the text",
            Self::Group => "a ZenUML `group` is not closed; it ends with the text",
            Self::Parenthesis => "a ZenUML `(` is not closed; its content ends with the line",
            Self::Method => "a ZenUML call has no method after its `.` yet; it is drawn without a label",
            Self::Arrow => "a ZenUML participant is followed by an unfinished arrow, which is left out",
            Self::Label => "a ZenUML participant has no label after `as` yet; its name is drawn",
        }
    }
}

/// Where statements run: the participant their calls come from (`None`:
/// the starter) and the one a `return` answers.
struct Scope {
    current: Option<String>,
    caller: Option<String>,
}

/// A `{ … }` whose statements are being read.
struct Level {
    scope: Rc<Scope>,
    /// The position of its `{`.
    open: usize,
    /// The position of the statement it belongs to.
    at: usize,
    block: Block,
}

/// What a `{ … }` belongs to, to go on with after its `}`. `first` is the
/// index in `out` of a fragment's start, `last` whether no section may follow.
enum Block {
    /// A call or creation, with the reply of its assignment.
    Call { from: String, to: String, reply: Option<String> },
    /// A fragment of one section.
    Fragment { end: LineType, first: usize },
    /// A section of an `if`.
    Alt { first: usize, last: bool },
    /// A section of a `try`.
    Critical { first: usize, last: bool },
}

/// The variable a call or creation is assigned to, with its type.
struct Assign {
    name: String,
    kind: Option<String>,
}

impl Assign {
    /// The variable and, after `separator`, its type.
    fn label(&self, separator: &str) -> String {
        match &self.kind {
            Some(kind) => format!("{}{separator}{kind}", self.name),
            None => self.name.clone(),
        }
    }
}

struct Parser<'a> {
    input: &'a str,
    /// `markdownAlwaysOn` and `imageLabels`, for [`Parser::written`].
    markdown: bool,
    images: bool,
    pos: usize,
    /// The statements, each with the position of the ZenUML statement it
    /// comes from (where a failure to apply it is reported).
    out: Vec<(usize, Statement)>,
    /// The position of the ZenUML statement being translated.
    at: usize,
    /// The blocks open here, the innermost last (a list, not recursion: the
    /// call stack stays flat however deep they nest).
    levels: Vec<Level>,
    /// The `//` lines before the statement being read, until it takes them.
    comments: Vec<String>,
    /// The participants named so far (a creation must introduce its own).
    known: HashSet<String>,
    /// The statement in `out` that introduces each participant.
    introduced: HashMap<String, usize>,
    /// The participants a message, note or creation in `out` uses.
    used: HashSet<String>,
    /// Participants declared before the `new` that creates them, with the
    /// creation's place in `out`: their earlier declarations are dropped.
    created: HashMap<String, usize>,
    /// The group being read: the position of its `{` and whether a member was
    /// left out.
    group: Option<(usize, bool)>,
    /// The group each participant is drawn in: the first that names it.
    grouped: HashMap<String, usize>,
    /// The recoveries of unfinished text, each kind once, at its first place.
    unfinished: Vec<(usize, Unfinished)>,
    /// The closed parentheses after the first `(` that closes nowhere (each
    /// `(` with its `)`): a later one that does not close on its line is
    /// looked up here, so the rest of the text is scanned once.
    parens: Option<HashMap<usize, usize>>,
    /// Whether a call came from the implicit starter.
    starter: bool,
    /// The participant `@Starter(…)` or `@Starter A` names: the caller of
    /// calls outside any block in the implicit starter's stead.
    explicit_starter: Option<String>,
    /// The participant of an `@Starter(…)` before the diagram's messages,
    /// drawn first.
    leading_starter: Option<String>,
    title: Option<(usize, String)>,
    acc_title: Option<(usize, String)>,
    acc_descr: Option<(usize, String)>,
    /// Whether the diagram's head is still open: before its first message,
    /// fragment or `@Starter(…)`, a bare name declares a participant;
    /// after it, a bare name is a self call (ZenUML's reading).
    head: bool,
    /// The participants' emoji shortcodes (`[rocket]Prod`), the first
    /// one each.
    emoji: Vec<(String, String)>,
    /// A shortcode before a statement's first name: as written and its name.
    lead: Option<(String, String)>,
}

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The length of the name `rest` starts with: letters, digits, `_`, `$` and
/// a `-` inside (`order-service`).
fn word_len(rest: &str) -> usize {
    let mut chars = rest.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if !(ident(c) || (i > 0 && c == '-' && chars.peek().is_some_and(|&(_, next)| ident(next)))) {
            return i;
        }
    }
    rest.len()
}

/// The length of the number (`120`, `1.5`) `rest` starts with; none for a
/// name that starts with digits (`3rdParty`).
fn number_len(rest: &str) -> Option<usize> {
    let digits = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let len = digits(rest);
    if len == 0 || rest[len..].starts_with(ident) {
        return None;
    }
    let fraction = rest[len..].strip_prefix('.').map_or(0, digits);
    Some(if fraction > 0 { len + 1 + fraction } else { len })
}

/// The colour (`#fff`, `#red`) `rest` starts with and its length.
fn colour(rest: &str) -> Option<(String, usize)> {
    let name = rest.strip_prefix('#')?;
    let len = 1 + name.find(|c: char| !ident(c)).unwrap_or(name.len());
    Some((rest[..len].to_owned(), len))
}

/// The length of the block comment `rest` starts with (one that is not
/// closed runs to the end), else 0.
fn comment_len(rest: &str) -> usize {
    rest.strip_prefix("/*")
        .map_or(0, |inner| inner.find("*/").map_or(rest.len(), |close| close + 4))
}

/// The length of the PlantUML wrapper (`@startuml`) `rest` starts with, else 0.
fn wrapper_len(rest: &str) -> usize {
    let word = |r: &str| {
        r.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))
            .unwrap_or(r.len())
    };
    let len = rest.strip_prefix('@').map_or(0, |r| 1 + word(r));
    let wraps = ["@startuml", "@enduml", "@startzenuml", "@endzenuml"]
        .iter()
        .any(|w| rest[..len].eq_ignore_ascii_case(w));
    if wraps { len } else { 0 }
}

/// Whether `rest`, after the word `word`, makes it `accTitle: …`,
/// `accDescr: …` or `accDescr { … }`.
fn accessible(word: &str, rest: &str) -> bool {
    let rest = after_blanks(rest);
    matches!(word, "accTitle" | "accDescr") && rest.starts_with(':') || word == "accDescr" && rest.starts_with('{')
}

/// `rest` after its spaces, tabs and block comments.
fn after_blanks(mut rest: &str) -> &str {
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        match comment_len(rest) {
            0 => return rest,
            len => rest = &rest[len..],
        }
    }
}

/// Whether a name (or its emoji shortcode) starts at `rest`.
fn name_starts(rest: &str) -> bool {
    word_len(rest) > 0 || rest.starts_with(['"', '['])
}

/// The end of the `"…"` at `open`, closed on its line: past the quote that
/// ends it, reading `\` escapes unless `plain`.
fn string_end(line: &str, open: usize, plain: bool) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = open + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if !plain => i += 1,
            b'"' => return Some(i + 1),
            _ => {}
        }
        i += 1;
    }
    None
}

/// Whether a statement ends at `rest`: a line break, a comment, a `;`, the
/// input's end or, in a block, its `}`.
fn statement_ends(rest: &str, depth: usize) -> bool {
    rest.is_empty() || rest.starts_with(['\n', '\r', ';']) || rest.starts_with("//") || rest.starts_with("%%") || (depth > 0 && rest.starts_with('}'))
}

/// A participant annotator's figure, case-insensitively; any other
/// annotator (`@EC2`, `@Cloud`) is drawn as a plain participant, as ZenUML
/// draws one without an icon pack.
fn annotator(name: &str) -> Draw {
    match name.to_ascii_lowercase().as_str() {
        "actor" => Draw::Actor,
        "database" => Draw::Database,
        "boundary" => Draw::Boundary,
        "control" => Draw::Control,
        "entity" => Draw::Entity,
        "collections" => Draw::Collections,
        "queue" => Draw::Queue,
        _ => Draw::Participant,
    }
}

/// The text of the comment `lines` (each after its `//`), or `None` for a
/// blank one. Mermaid 13 always reads it as Markdown, so one that holds any
/// becomes a quoted Markdown string: its code spans are drawn as they are
/// written, without the backticks, and what Mermaid leaves as text (links,
/// headings, quotes, numbers) is written as entities.
fn comment_text(lines: &[String]) -> Option<String> {
    let lines: Vec<&str> = lines
        .iter()
        .flat_map(|l| l.split("\\n"))
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let formula = || lines.iter().map(|l| l.matches("$$").count()).sum::<usize>() > 1;
    let marked = |l: &&str| l.contains(['*', '_', '`', '\\']) || ["- ", "+ "].iter().any(|b| l.starts_with(b));
    if lines.is_empty() {
        return None;
    }
    if !lines.iter().any(marked) || formula() {
        return Some(lines.iter().map(|l| decoded(l)).collect::<Vec<_>>().join("<br/>"));
    }
    // A quoted Markdown string holds no backtick, so those are entities too.
    let line = |l: &&str| {
        let number = l.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        match l.chars().next() {
            Some(c) if matches!(c, '#' | '>') || (number > 0 && l[number..].starts_with(['.', ')'])) => literal(c) + &l[1..],
            _ => (*l).to_owned(),
        }
    };
    let source = lines.iter().map(line).collect::<Vec<_>>().join("\n");
    let mut out = String::from("\"`");
    let mut rest = source.as_str();
    while let Some((before, after)) = rest.split_once('`') {
        out.push_str(&before.replace('[', &literal('[')));
        rest = match after.split_once('`') {
            Some((code, next)) if !code.is_empty() => {
                for c in code.chars() {
                    if c.is_ascii_punctuation() {
                        out.push_str(&literal(c))
                    } else {
                        out.push(c)
                    }
                }
                next
            }
            _ => {
                out.push_str(&literal('`'));
                after
            }
        };
    }
    out.push_str(&rest.replace('[', &literal('[')));
    out.push_str("`\"");
    Some(out)
}

/// The character `c` as an encoded entity.
fn literal(c: char) -> String {
    format!("{}°{}{}", ENTITY.0, u32::from(c), ENTITY.1)
}

/// `text` with each character reference Mermaid 13 decodes (`&amp;`, `&#35;`;
/// never `#35;`) as `replace` writes it from its characters and source, but
/// in the ranges `kept`.
fn with_references(text: &str, kept: &[std::ops::Range<usize>], replace: impl Fn(&str, &str) -> String) -> String {
    let mut kept = kept.iter().peekable();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(amp) = text[at..].find('&').map(|i| at + i) {
        out.push_str(&text[at..amp]);
        while kept.next_if(|k| k.end <= amp).is_some() {}
        if let Some(range) = kept.peek().filter(|k| k.contains(&amp)) {
            out.push_str(&text[amp..range.end]);
            at = range.end;
            continue;
        }
        let reference = zonks_html::literal::decoded_reference(&text[amp + 1..]);
        at = amp + 1 + reference.as_ref().map_or(0, |(len, _)| *len);
        match reference {
            Some((_, chars)) => out.push_str(&replace(&chars, &text[amp..at])),
            None => out.push('&'),
        }
    }
    out.push_str(&text[at..]);
    out
}

/// `text` with its character references decoded, as Mermaid 13 draws every
/// text but those of [`written`]. The text beside a formula (`$$…$$`, kept)
/// reads no placeholders, so there the characters stand as they are.
pub(super) fn decoded(text: &str) -> String {
    let math = zonks_html::literal::math_ranges(text);
    with_references(text, &math, |chars, source| match chars {
        _ if math.is_empty() => chars.chars().map(literal).collect(),
        "$" => source.to_owned(),
        _ => chars.to_owned(),
    })
}

/// `text` with its line breaks (a `\n` in a `"…"`, arguments over several
/// lines) as label breaks.
fn with_breaks(text: &str) -> String {
    text.replace('\n', "<br/>")
}

/// A call's label as Mermaid 13 writes one with arguments: each run of blanks
/// is one space, none stands beside a `,`, `;`, `.` or `(` nor before a `)`,
/// also in a `"…"`.
fn signature(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    // Whether a blank here is left out.
    let mut closed = false;
    for c in label.chars() {
        if crate::parse::js_space(c) {
            if !closed && !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        closed = matches!(c, ',' | ';' | '.' | '(');
        if (closed || c == ')') && out.ends_with(' ') {
            out.pop();
        }
        out.push(c);
    }
    out.truncate(out.trim_end().len());
    out
}

/// The `"…"` at the start of `rest`, closed on its line: its content, with
/// ZenUML's escapes (`\n`, `\t`, `\r`, `\` before any other character, `""`
/// for `"`), and its length.
fn string_literal(rest: &str) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut chars = rest.strip_prefix('"')?.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\n' | '\r' => return None,
            '\\' => match chars.next() {
                Some((_, 'n')) => text.push('\n'),
                Some((_, 't')) => text.push('\t'),
                Some((_, 'r')) => text.push('\r'),
                Some((_, '\n' | '\r')) | None => return None,
                Some((_, c)) => text.push(c),
            },
            '"' if chars.peek().is_some_and(|&(_, c)| c == '"') => {
                chars.next();
                text.push('"');
                if matches!(chars.peek(), None | Some((_, '\n' | '\r'))) {
                    // Mermaid ends the string at its line's end here.
                    return Some((text, i + 3));
                }
            }
            '"' => return Some((text, i + 2)),
            c => text.push(c),
        }
    }
    None
}

fn text(text: impl Into<String>) -> Text {
    Text {
        text: text.into(),
        wrap: None,
    }
}

impl Parser<'_> {
    /// `text` for a place Mermaid 13 draws it as written (fragment labels and
    /// conditions, dividers, group names, a creation's arguments, the messages
    /// of a participant to itself): a character reference, a tag, a written
    /// `\n` and Markdown are none there, a line break is a space.
    fn written(&self, text: &str) -> String {
        if !zonks_html::literal::math_ranges(text).is_empty() {
            // Beside a formula it is text already.
            return text.to_owned();
        }
        // The tags Mermaid 13 draws nowhere warn here as in other labels.
        if text.contains('<')
            && zonks_html::literal::literal_markup(text, zonks_html::sanitize::Markup::Label, self.images)
                .1
                .tags
        {
            crate::engine::warn(crate::engine::WarningKind::UnsupportedMarkup, crate::text::sanitize::LITERAL_TAGS);
        }
        let marks = self.markdown || crate::diagrams::label::quoted_markdown(text).is_some();
        let line = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        let source = with_references(if text.contains('\n') { &line } else { text }, &[], |_, source| {
            literal('&') + &source[1..]
        });
        let mut out = String::with_capacity(source.len());
        let mut chars = source.chars().peekable();
        while let Some(c) = chars.next() {
            let read = match c {
                '<' => true,
                '\\' => marks || chars.peek() == Some(&'n'),
                '`' | '*' | '_' | '~' | '[' | '#' | '>' | '-' | '+' | '=' | '.' | ')' | '|' => marks,
                _ => false,
            };
            if read {
                out.push_str(&literal(c));
            } else {
                out.push(c);
            }
        }
        out
    }

    fn rest(&self) -> &str {
        &self.input[self.pos..]
    }

    fn fail(&self, what: &str) -> ParseFailure {
        failure_at(self.pos, format!("Expecting {what}, got {}", found(self.rest())))
    }

    /// Records that the text at `at` lacks `what` and is drawn without it.
    fn unfinished(&mut self, at: usize, what: Unfinished) {
        if !self.unfinished.iter().any(|&(_, w)| w == what) {
            self.unfinished.push((at, what));
        }
    }

    /// Whether only white space and `/* … */` or `%%` comments are left
    /// `ahead` bytes on: the text may still be being typed there.
    fn text_ends(&self, ahead: usize) -> bool {
        let mut rest = &self.rest()[ahead..];
        loop {
            rest = rest.trim_start();
            let len = if rest.starts_with("%%") {
                rest.find('\n').unwrap_or(rest.len())
            } else {
                comment_len(rest)
            };
            if len == 0 {
                return rest.is_empty();
            }
            rest = &rest[len..];
        }
    }

    /// Spaces and tabs.
    fn skip_blanks(&mut self) {
        self.pos += self.rest().len() - self.rest().trim_start_matches([' ', '\t']).len();
    }

    /// Spaces, tabs and block comments.
    fn skip_inline(&mut self) {
        self.pos += self.rest().len() - after_blanks(self.rest()).len();
    }

    /// White space, line breaks and comments, `//` ones included.
    fn skip_space(&mut self) {
        self.skip_lines();
        while self.rest().starts_with("//") {
            self.rest_of_line();
            self.skip_lines();
        }
    }

    /// [`Self::skip_space`] before a statement: the `//` lines are its
    /// comment.
    fn skip_to_statement(&mut self) {
        loop {
            self.skip_lines();
            let Some(comment) = self.rest().strip_prefix("//") else { return };
            let line = comment.split('\n').next().unwrap_or_default();
            self.comments.push(line.to_owned());
            self.rest_of_line();
        }
    }

    /// White space, line breaks, PlantUML's wrapper lines and the comments
    /// Mermaid reads as such (`/* … */` and `%%` to the end of the line).
    fn skip_lines(&mut self) {
        loop {
            self.pos += self.rest().len() - self.rest().trim_start().len();
            if self.rest().starts_with("%%") {
                self.rest_of_line();
            } else {
                match comment_len(self.rest()).max(wrapper_len(self.rest())) {
                    0 => return,
                    len => self.pos += len,
                }
            }
        }
    }

    fn rest_of_line(&mut self) -> &str {
        let start = self.pos;
        self.pos += self.rest().find('\n').unwrap_or(self.rest().len());
        &self.input[start..self.pos]
    }

    fn word(&mut self, what: &str) -> Res<String> {
        let len = word_len(self.rest());
        if len == 0 {
            return Err(self.fail(what));
        }
        let word = self.rest()[..len].to_owned();
        if word == STARTER {
            return Err(failure_at(self.pos, format!("the name {STARTER} is reserved for ZenUML's starter")));
        }
        self.pos += len;
        Ok(word)
    }

    /// A `[name]` shortcode before a name: its name.
    fn shortcode(&mut self) -> Option<String> {
        self.raw_shortcode().map(|(_, code)| code)
    }

    /// A `[name]` shortcode before a name: as written and its name.
    fn raw_shortcode(&mut self) -> Option<(String, String)> {
        let (len, code) = emoji::shortcode(self.rest())?;
        let found = (self.rest()[..len].trim_end().to_owned(), code.to_owned());
        self.pos += len;
        Some(found)
    }

    /// Gives `name` the emoji `code`, unless it has one.
    fn note_emoji(&mut self, name: &str, code: Option<String>) {
        if let Some(code) = code
            && !self.emoji.iter().any(|(n, _)| n == name)
        {
            self.emoji.push((name.to_owned(), code));
        }
    }

    /// A participant's name: a word or a `"…"` (its content, not empty),
    /// after an optional emoji shortcode (the participant's).
    fn name(&mut self, what: &str) -> Res<String> {
        let code = self.shortcode();
        let name = self.plain_name(what)?;
        self.note_emoji(&name, code);
        Ok(name)
    }

    fn plain_name(&mut self, what: &str) -> Res<String> {
        if !self.rest().starts_with('"') {
            return self.word(what);
        }
        let at = self.pos;
        let name = self.quoted()?;
        if name.trim().is_empty() {
            return Err(failure_at(at, format!("Expecting {what}, got an empty name")));
        }
        if name == STARTER {
            return Err(failure_at(at, format!("the name {STARTER} is reserved for ZenUML's starter")));
        }
        Ok(name)
    }

    /// The caller of calls outside any block: `@Starter`'s participant,
    /// else the implicit starter.
    fn starter(&mut self) -> String {
        self.explicit_starter.clone().unwrap_or_else(|| {
            self.starter = true;
            STARTER.into()
        })
    }

    /// `kw` as a whole word after white space.
    fn keyword(&mut self, kw: &str) -> bool {
        let save = self.pos;
        self.skip_space();
        if self.rest()[..word_len(self.rest())] == *kw {
            self.pos += kw.len();
            return true;
        }
        self.pos = save;
        false
    }

    /// `(…)` with balanced parentheses, quoted strings and comments: its
    /// trimmed content. One that is not closed ends at its line's end.
    fn parenthesized(&mut self) -> Res<String> {
        let open = self.pos;
        let (close, broken) = self.closing_parenthesis(open);
        let (end, next) = match close {
            Ok(close) => (close, close + 1),
            Err(line_end) => (line_end, line_end),
        };
        if let Some(quote) = broken.filter(|&q| q < end) {
            // A string over several lines, which Mermaid rejects: closed
            // where its quote is.
            let close = self
                .spanning_parenthesis(open)
                .ok_or_else(|| failure_at(quote, "Expecting a closing `\"` on the line"))?;
            self.pos = close + 1;
            return Ok(self.input[open + 1..close].trim().to_owned());
        }
        if close.is_err() {
            self.unfinished(open, Unfinished::Parenthesis);
        }
        self.pos = next;
        Ok(self.input[open + 1..end].trim().to_owned())
    }

    /// The `)` that closes the `(` at `open`, else its line's end; and the
    /// first `"` left open on its line. Parentheses in a `"…"`, a `'…'`
    /// (not in `it's`) and a `/* … */` on one line do not count.
    fn closing_parenthesis(&mut self, open: usize) -> (Result<usize, usize>, Option<usize>) {
        let bytes = self.input.as_bytes();
        let mut stack = vec![open];
        let mut pairs = vec![];
        let (mut first_line_end, mut broken) = (None, None);
        let mut i = open + 1;
        // The current line's end, and up to where its strings have no
        // escapes, its `'` close nothing and its `/*` start no comment.
        let mut line_end = open;
        let (mut plain_until, mut no_single_until, mut no_comment_until) = (0, 0, 0);
        while i < bytes.len() {
            if i > line_end || line_end == open {
                line_end = i + self.input[i..].find('\n').unwrap_or(bytes.len() - i);
            }
            match bytes[i] {
                b'\n' => {
                    first_line_end.get_or_insert(i);
                    if let Some(pairs) = &self.parens {
                        return (pairs.get(&open).copied().ok_or(first_line_end.unwrap_or(i)), broken);
                    }
                }
                b'(' => stack.push(i),
                b')' => {
                    let opened = stack.pop();
                    if stack.is_empty() {
                        return (Ok(i), broken);
                    }
                    pairs.extend(opened.map(|o| (o, i)));
                }
                b'"' => {
                    let line = &self.input[..line_end];
                    let mut end = if i < plain_until { None } else { string_end(line, i, false) };
                    if end.is_none() {
                        plain_until = line_end;
                        end = string_end(line, i, true);
                    }
                    if end.is_none() {
                        broken.get_or_insert(i);
                    }
                    i = end.unwrap_or(line_end);
                    continue;
                }
                b'\'' if i >= no_single_until && !self.input[..i].ends_with(ident) => {
                    let closes = |&(at, _): &(usize, &str)| !self.input[i + 1 + at + 1..].starts_with(ident);
                    match self.input[i + 1..line_end].match_indices('\'').find(closes) {
                        Some((at, _)) => i += 1 + at,
                        None => no_single_until = line_end,
                    }
                }
                b'/' if i >= no_comment_until && bytes[i + 1..].starts_with(b"*") => {
                    match self.input[i..line_end].get(2..).and_then(|c| c.find("*/")) {
                        Some(close) => {
                            i += close + 4;
                            continue;
                        }
                        // A path such as `/api/*`.
                        None => no_comment_until = line_end,
                    }
                }
                _ => {}
            }
            i += 1;
        }
        self.parens.get_or_insert_with(|| pairs.into_iter().collect());
        (Err(first_line_end.unwrap_or(bytes.len())), broken)
    }

    /// The `)` that closes the `(` at `open` where a `"…"` or `'…'` may span
    /// lines and has no escapes.
    fn spanning_parenthesis(&self, open: usize) -> Option<usize> {
        let mut depth = 0usize;
        let mut quote = None;
        for (i, c) in self.input[open..].char_indices() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(open + i);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// A `"…"` closed on its line: its content ([`string_literal`]).
    fn quoted(&mut self) -> Res<String> {
        let (text, len) = string_literal(self.rest()).ok_or_else(|| failure_at(self.pos, "Expecting a closing `\"` on the line"))?;
        self.pos += len;
        Ok(text)
    }

    /// An optional `(condition)`.
    fn condition(&mut self) -> Res<Option<String>> {
        self.skip_space();
        if self.rest().starts_with('(') {
            self.parenthesized().map(Some)
        } else {
            Ok(None)
        }
    }

    /// A single-section fragment's optional label: `(text)`, a `"…"` or
    /// words on the line (a shortcode before them kept, drawn as its emoji).
    fn fragment_label(&mut self) -> Res<Option<String>> {
        self.skip_inline();
        if self.rest().starts_with('(') {
            return self.parenthesized().map(Some);
        }
        let start = self.pos;
        let raw = self.raw_shortcode().map(|(raw, _)| raw);
        if self.rest().starts_with('"') {
            let label = self.quoted()?;
            return Ok(Some(raw.map_or(label.clone(), |raw| format!("{raw} {label}"))));
        }
        let words = self.pos;
        let mut end = self.label_words(false);
        self.skip_lines();
        if !self.rest().starts_with('{') {
            // Without a body, a reserved word starts the next statement.
            self.pos = words;
            end = self.label_words(true);
        }
        match end {
            Some(end) => {
                self.pos = end;
                Ok(Some(self.input[start..end].trim().to_owned()))
            }
            None => {
                self.pos = start;
                Ok(None)
            }
        }
    }

    /// The end of the words and numbers from here on the line, up to a word
    /// that starts a fragment, or any reserved word if `reserved`.
    fn label_words(&mut self, reserved: bool) -> Option<usize> {
        let mut end = None;
        loop {
            let rest = self.rest();
            let number = number_len(rest).filter(|_| !reserved || end.is_some());
            let len = number.unwrap_or_else(|| word_len(rest));
            if len == 0
                || accessible(&rest[..len], &rest[len..])
                || FRAGMENTS.contains(&&rest[..len])
                || (reserved && (KEYWORDS.contains(&&rest[..len]) || (number.is_none() && number_len(rest).is_some())))
            {
                return end;
            }
            self.pos += len;
            end = Some(self.pos);
            self.skip_inline();
        }
    }

    /// Whether a fragment keyword that may also name a participant
    /// (`critical`, `section`, `frame`) starts a fragment: not before a
    /// call, a message, an assignment or an alias.
    fn fragment_follows(&self) -> bool {
        let rest = after_blanks(self.rest());
        !(rest.starts_with(['.', ':', '=', '-']) || rest.strip_prefix("as").is_some_and(|r| r.starts_with([' ', '\t'])))
    }

    fn participant(&mut self, name: &str) {
        self.known.insert(name.to_owned());
        self.push(Statement::AddParticipant(Participant::named(name.to_owned())));
    }

    fn push(&mut self, mut statement: Statement) {
        // Shortcodes in drawn texts are their emoji, but not in a creation's
        // arguments.
        if let Statement::AddMessage { msg: t, line, .. } | Statement::BlockStart { text: t, line } = &mut statement
            && *line != LineType::DottedPoint
            && let std::borrow::Cow::Owned(resolved) = emoji::resolve(&t.text)
        {
            t.text = resolved;
        }
        match &mut statement {
            Statement::AddMessage { from, to, line, msg, .. } => {
                let raw = from == to || *line == LineType::DottedPoint;
                msg.text = if raw {
                    self.written(&msg.text)
                } else {
                    decoded(&with_breaks(&msg.text))
                };
            }
            Statement::BlockStart { text, .. } => text.text = self.written(&text.text),
            _ => {}
        }
        if !matches!(statement, Statement::AddParticipant(_) | Statement::BoxStart(_) | Statement::BoxEnd) {
            self.head = false;
        }
        match &statement {
            Statement::AddMessage { from: a, to: b, .. }
            | Statement::AddNote {
                actors: NoteActors::Over(a, b),
                ..
            } => self.used.extend([a.clone(), b.clone()]),
            Statement::CreateParticipant(p) => {
                self.introduced.insert(p.actor.clone(), self.out.len());
                self.used.insert(p.actor.clone());
            }
            Statement::AddParticipant(p) if !self.introduced.contains_key(&p.actor) => {
                self.introduced.insert(p.actor.clone(), self.out.len());
            }
            _ => {}
        }
        self.out.push((self.at, statement));
    }

    /// The statement's comment as a note over `first` to `last`.
    fn comment(&mut self, first: &str, last: &str) {
        let Some(comment) = comment_text(&std::mem::take(&mut self.comments)) else {
            return;
        };
        self.push(Statement::AddNote {
            actors: NoteActors::Over(first.to_owned(), last.to_owned()),
            placement: Placement::Over,
            text: text(comment),
        });
    }

    /// A fragment's comment, above its frame.
    fn fragment_comment(&mut self, scope: &Scope) {
        let at = scope.current.as_deref().unwrap_or(FIRST);
        self.comment(at, at);
    }

    fn message(&mut self, from: String, to: String, line: LineType, label: String, activate: bool) {
        self.push(Statement::AddMessage {
            from,
            to,
            line,
            msg: text(label),
            activate,
            central: None,
        });
    }

    /// Opens the `{ … }` of a fragment's section, if it has one: it is empty
    /// while it is not typed yet. One after a `//` comment is a section of
    /// its own, unless an `else` follows it (which Mermaid 13 rejects there).
    fn body(&mut self, scope: &Rc<Scope>, block: Block) -> Res<bool> {
        let at = self.pos;
        self.skip_lines();
        let commented = self.rest().starts_with("//");
        self.skip_space();
        if self.rest().starts_with('{') && (!commented || self.else_follows()) {
            self.enter(scope.clone(), block)?;
            return Ok(true);
        }
        self.pos = at;
        self.unfinished(at, Unfinished::Body);
        Ok(false)
    }

    /// Whether an `else` follows the `{ … }` that starts here.
    fn else_follows(&mut self) -> bool {
        let (open, bytes) = (self.pos, self.input.as_bytes());
        let (mut i, mut depth) = (open, 0usize);
        while i < bytes.len() {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' if depth == 1 => break,
                b'}' => depth -= 1,
                b'/' if bytes[i + 1..].starts_with(b"/") => i += self.input[i..].find('\n').unwrap_or(bytes.len() - i),
                b'/' => i += comment_len(&self.input[i..]).saturating_sub(1),
                b'"' => {
                    let line_end = i + self.input[i..].find('\n').unwrap_or(bytes.len() - i);
                    i = string_end(&self.input[..line_end], i, false).map_or(i, |end| end - 1);
                }
                _ => {}
            }
            i += 1;
        }
        self.pos = (i + 1).min(bytes.len());
        let follows = self.keyword("else");
        self.pos = open;
        follows
    }

    /// Opens a `{ statement* }` run in `scope`, one level deeper.
    fn enter(&mut self, scope: Rc<Scope>, block: Block) -> Res<()> {
        self.skip_space();
        if !self.rest().starts_with('{') {
            return Err(self.fail("`{`"));
        }
        if self.levels.len() >= MAX_DEPTH {
            return Err(failure_at(self.pos, format!("ZenUML blocks nest deeper than {MAX_DEPTH} levels")).input_limit(LIMIT_STAGE));
        }
        self.levels.push(Level {
            scope,
            open: self.pos,
            at: self.at,
            block,
        });
        self.pos += 1;
        Ok(())
    }

    /// Ends `level`, just taken off [`Self::levels`]: what its statement
    /// draws after it, or the next section.
    fn close(&mut self, level: Level) -> Res<()> {
        let Level { scope, at, block, .. } = level;
        self.at = at;
        match block {
            Block::Call { from, to, reply } => self.end_call(from, to, reply, true),
            Block::Fragment { end, first } => self.end_fragment(end, first, &scope),
            Block::Alt { first, last: true } => self.end_fragment(LineType::AltEnd, first, &scope),
            Block::Alt { first, last: false } => return self.else_sections(first, &scope),
            Block::Critical { first, last: true } => self.end_fragment(LineType::CriticalEnd, first, &scope),
            Block::Critical { first, last: false } => return self.catch_sections(first, &scope),
        }
        Ok(())
    }

    /// The statements up to the end of the input, a block's up to its `}`.
    fn statements(&mut self) -> Res<()> {
        let top = Rc::new(Scope { current: None, caller: None });
        loop {
            self.skip_to_statement();
            let ends = self.rest().is_empty();
            if (ends || self.rest().starts_with('}'))
                && let Some(level) = self.levels.pop()
            {
                if ends {
                    self.unfinished(level.open, Unfinished::Block);
                } else {
                    self.pos += 1;
                }
                self.comments.clear();
                self.close(level)?;
                continue;
            }
            if ends {
                return Ok(());
            }
            if self.rest().starts_with(';') {
                self.pos += 1;
                continue;
            }
            self.at = self.pos;
            let scope = self.levels.last().map_or(&top, |l| &l.scope).clone();
            self.statement(&scope)?;
            self.comments.clear();
        }
    }

    /// One statement, up to its block's `{`.
    fn statement(&mut self, scope: &Rc<Scope>) -> Res<()> {
        // Modifiers before an assignment or a call are not drawn.
        while MODIFIERS.contains(&&self.rest()[..word_len(self.rest())]) && self.rest()[word_len(self.rest())..].starts_with([' ', '\t']) {
            // An awaited name is a call, also in the head.
            self.head &= !self.rest().starts_with("await");
            self.pos += word_len(self.rest());
            self.skip_inline();
        }
        let at = self.pos;
        self.lead = self.raw_shortcode();
        if self.rest().starts_with('@') {
            self.pos += 1;
            let name = self.word("an annotator")?;
            match name.to_ascii_lowercase().as_str() {
                "starter" if after_blanks(self.rest()).starts_with('(') => {
                    return self.starter_exp();
                }
                // A bare `@Starter` names nobody.
                "starter" if statement_ends(after_blanks(self.rest()), self.levels.len()) => return Ok(()),
                "return" | "reply" => {
                    // `@return` and its message may stand on two lines.
                    self.skip_to_statement();
                    while self.rest().starts_with(';') {
                        self.pos += 1;
                        self.skip_to_statement();
                    }
                    let participant = self.name("a participant")?;
                    self.skip_inline();
                    let arrow = ["-->", "->"]
                        .into_iter()
                        .find(|a| self.rest().starts_with(a))
                        .ok_or_else(|| self.fail("`->`"))?;
                    self.pos += arrow.len();
                    return self.asynchronous(participant, LineType::Dotted);
                }
                _ => {
                    self.pos = at;
                    return self.participant_line();
                }
            }
        }
        if self.rest().starts_with("<<") {
            return self.participant_line();
        }
        if self.rest().starts_with('{') {
            // An anonymous section, drawn as an `opt` frame.
            self.fragment_comment(scope);
            let first = self.out.len();
            self.push(Statement::BlockStart {
                line: LineType::OptStart,
                text: text(""),
            });
            let end = LineType::OptEnd;
            return self.enter(scope.clone(), Block::Fragment { end, first });
        }
        if self.rest().starts_with("==") && self.starts_line(self.pos) {
            // `== text ==`: a divider, a note across every participant.
            let line = self.rest_of_line().trim();
            let label = line.strip_prefix("==").unwrap_or(line);
            let label = label.strip_suffix("==").unwrap_or(label).trim();
            // Mermaid 13 draws none of the `=` left at the ends.
            let label = emoji::resolve(label.trim_matches('=').trim()).into_owned();
            self.comment(FIRST, FIRST);
            self.push(Statement::AddNote {
                actors: NoteActors::Over(DIVIDER.into(), DIVIDER.into()),
                placement: Placement::Over,
                text: text(self.written(&label)),
            });
            return Ok(());
        }
        if self.rest().starts_with('"') {
            let name = self.plain_name("a statement")?;
            return self.after_name(name, true, scope, at);
        }
        if number_len(self.rest()).is_some() {
            return Err(self.fail("a statement"));
        }
        let word = self.word("a statement")?;
        let (start, end) = match word.as_str() {
            "title" if self.title_follows(at) => {
                // A bare `title` is an empty title.
                let title = self.rest_of_line().trim().to_owned();
                self.title = Some((at, decoded(&emoji::resolve(&title))));
                return Ok(());
            }
            "accTitle" | "accDescr" if self.accessibility(&word, at)? => return Ok(()),
            "return" => return self.reply(scope),
            "ref" if after_blanks(self.rest()).starts_with('(') => return self.reference(scope),
            "else" | "catch" | "finally" => return Err(failure_at(at, format!("`{word}` without the block it continues"))),
            "new" => return self.creation(scope, None, None),
            "group" if self.group_follows() => {
                return self.group();
            }
            "if" => {
                return self.alt(scope);
            }
            "try" => {
                self.fragment_comment(scope);
                let first = self.out.len();
                self.push(Statement::BlockStart {
                    line: LineType::CriticalStart,
                    text: text("try"),
                });
                return self.enter(scope.clone(), Block::Critical { first, last: false });
            }
            "opt" => (LineType::OptStart, LineType::OptEnd),
            "par" => (LineType::ParStart, LineType::ParEnd),
            "while" | "for" | "forEach" | "foreach" | "loop" => (LineType::LoopStart, LineType::LoopEnd),
            "critical" if self.fragment_follows() => (LineType::CriticalStart, LineType::CriticalEnd),
            // A section (also `frame`) is drawn as an `opt` frame.
            "section" | "frame" if self.fragment_follows() => (LineType::OptStart, LineType::OptEnd),
            _ => return self.after_name(word, false, scope, at),
        };
        let mut label = self.fragment_label()?.unwrap_or_default();
        // A section's `("…")` is drawn without its quotes, another fragment's
        // is a condition.
        if matches!(word.as_str(), "section" | "frame")
            && let Some((content, len)) = string_literal(&label)
            && len == label.len()
        {
            label = content;
        }
        self.fragment_comment(scope);
        let first = self.out.len();
        self.push(Statement::BlockStart {
            line: start,
            text: text(label),
        });
        if !self.body(scope, Block::Fragment { end, first })? {
            self.end_fragment(end, first, scope);
        }
        Ok(())
    }

    /// Whether `title` (just read, at `at`) starts the diagram's title: at
    /// the start of its line, and not as a name in a call, a message or an
    /// assignment.
    fn title_follows(&self, at: usize) -> bool {
        if !self.starts_line(at) {
            return false;
        }
        let rest = self.rest();
        let after = rest.trim_start_matches([' ', '\t']);
        rest.is_empty()
            || (rest.starts_with(char::is_whitespace)
                && !after.starts_with(['=', '.', '(', ':'])
                && !after.starts_with("->")
                && !after.starts_with("--"))
    }

    /// `accTitle: text`, `accDescr: text` or `accDescr { text }` after its
    /// keyword: whether it is one (else the word names a participant).
    fn accessibility(&mut self, word: &str, at: usize) -> Res<bool> {
        let save = self.pos;
        self.skip_inline();
        if self.rest().starts_with(':') {
            self.pos += 1;
            let value = self.rest_of_line().trim().to_owned();
            let slot = if word == "accTitle" { &mut self.acc_title } else { &mut self.acc_descr };
            *slot = Some((at, value));
            return Ok(true);
        }
        if word == "accDescr" && self.rest().starts_with('{') {
            let close = self.rest().find('}').ok_or_else(|| self.fail("`}`"))?;
            let value = self.rest()[1..close].trim().to_owned();
            self.pos += close + 1;
            self.acc_descr = Some((at, value));
            return Ok(true);
        }
        self.pos = save;
        Ok(false)
    }

    /// Whether `group` (just read) starts a group, `group Name {`,
    /// `group "Name" {`, `group #fff {`, `group [rocket] Name {` or
    /// `group {` (also on a later line), and does not name a participant
    /// (`group`, `group->B: x`, `group as G`).
    fn group_follows(&mut self) -> bool {
        let at = self.pos;
        self.skip_lines();
        let body = self.rest().starts_with('{');
        self.pos = at;
        let rest = after_blanks(self.rest());
        let spaced = rest.len() < self.rest().len();
        let declaration = rest.strip_prefix("as").is_some_and(|r| r.starts_with([' ', '\t']));
        body || rest.starts_with(['"', '#']) || (spaced && (rest.starts_with(ident) || rest.starts_with('[')) && !declaration)
    }

    /// Whether only blanks (or the header) precede `at` on its line.
    fn starts_line(&self, at: usize) -> bool {
        let before = self.input[..at].trim_end_matches([' ', '\t']);
        before.is_empty() || before.ends_with('\n') || before.trim_start() == "zenuml"
    }

    /// `ref(Title, A, B)` after `ref`: a note titled `ref Title` over the
    /// participants it names (the first to the last; none: the one the
    /// statement runs at). A title after the parentheses fails, as in
    /// ZenUML.
    fn reference(&mut self, scope: &Rc<Scope>) -> Res<()> {
        self.skip_inline();
        self.pos += 1;
        let argument = |p: &mut Self, what: &str| -> Res<String> {
            p.skip_space();
            if emoji::shortcode(p.rest()).is_some() {
                return Err(p.fail(what));
            }
            if p.rest().starts_with('"') { p.quoted() } else { p.word(what) }
        };
        let title = argument(self, "a title in `ref(...)`")?;
        let mut covered = vec![];
        loop {
            self.skip_space();
            if self.rest().starts_with(')') {
                self.pos += 1;
                break;
            }
            if !self.rest().starts_with(',') {
                return Err(self.fail("`)`"));
            }
            self.pos += 1;
            self.skip_space();
            if self.rest().starts_with(')') {
                continue;
            }
            covered.push(argument(self, "a participant name in `ref(...)`")?);
        }
        // A caption after the parentheses (a quoted text or a shortcoded
        // name without statement syntax).
        self.skip_inline();
        let tail = self.rest();
        let save = self.pos;
        if tail.starts_with('"') || emoji::shortcode(tail).is_some() {
            let _ = self.raw_shortcode();
            let caption = self.plain_name("a statement").is_ok();
            self.skip_inline();
            let r = self.rest();
            let statement = r.starts_with(['.', '(', '{', ':', '=', '#'])
                || r.starts_with("->")
                || r.starts_with(|c: char| c.is_ascii_digit())
                || r.strip_prefix("as").is_some_and(|r| r.starts_with([' ', '\t']));
            if caption && !statement {
                return Err(failure_at(save, "Write the reference title as the first argument of `ref(...)`"));
            }
            self.pos = save;
        }
        for name in &covered {
            self.participant(name);
        }
        let (first, last) = match (covered.first(), covered.last()) {
            (Some(first), Some(last)) => (first.clone(), last.clone()),
            _ => {
                let at = self.from(scope.current.clone());
                (at.clone(), at)
            }
        };
        self.comment(&first, &last);
        let label = if title.is_empty() {
            "ref".to_owned()
        } else {
            format!("ref {}", decoded(&with_breaks(&title)))
        };
        self.push(Statement::AddNote {
            actors: NoteActors::Over(first, last),
            placement: Placement::Over,
            text: text(label),
        });
        Ok(())
    }

    /// A participant group after `group`: its label (words, quoted texts
    /// and shortcodes) and `#hex` colour, then its declarations in `{ … }`;
    /// a sequence `box`. A group inside a group ends the outer one, whose
    /// later declarations are in no group (as ZenUML recovers them). One
    /// that is not closed ends with the text.
    fn group(&mut self) -> Res<()> {
        let mut opened = vec![self.open_group()?];
        // Whether the innermost group still takes declarations.
        let mut open = true;
        while let Some(&at) = opened.last() {
            self.skip_space();
            let rest = self.rest();
            if rest.is_empty() {
                self.unfinished(at, Unfinished::Group);
                self.close_group(open, true);
                return Ok(());
            }
            if rest.starts_with('}') {
                self.pos += 1;
                self.close_group(open, false);
                opened.pop();
                open = false;
                continue;
            }
            if rest.starts_with(';') {
                self.pos += 1;
                continue;
            }
            let save = self.pos;
            if self.word("a participant").is_ok_and(|w| w == "group") && self.group_follows() {
                self.close_group(open, true);
                opened.push(self.open_group()?);
                open = true;
                continue;
            }
            self.pos = save;
            self.declaration()?;
        }
        Ok(())
    }

    /// Ends the group whose declarations are read, if one is `open`: an
    /// empty one that has no `}` of its own (`cut`) is not drawn, nor one whose
    /// participants are all in other groups.
    fn close_group(&mut self, open: bool, cut: bool) {
        if !open {
            return;
        }
        let left_out = self.group.take().is_some_and(|(_, left_out)| left_out);
        if (cut || left_out) && matches!(self.out.last(), Some((_, Statement::BoxStart(_)))) {
            self.out.pop();
        } else {
            self.push(Statement::BoxEnd);
        }
    }

    /// A group's label, colour and `{`: the brace's position.
    fn open_group(&mut self) -> Res<usize> {
        let mut label: Option<String> = None;
        let mut color = None;
        loop {
            self.skip_inline();
            let r = self.rest();
            if let Some(hex) = r.strip_prefix('#') {
                let len = hex.find(|c: char| !ident(c)).unwrap_or(hex.len());
                let value = &r[..=len];
                if matches!(len, 3 | 4 | 6 | 8) && hex[..len].chars().all(|c| c.is_ascii_hexdigit()) {
                    color = Some(value.to_owned());
                } else {
                    crate::engine::warn(
                        crate::engine::WarningKind::UnsupportedStyle,
                        format!("the ZenUML group colour `{value}` is no CSS hex colour; the group is drawn without it"),
                    );
                }
                self.pos += len + 1;
            } else if r.starts_with('"') || (r.starts_with(ident) && number_len(r).is_none()) || emoji::shortcode(r).is_some() {
                let raw = self.raw_shortcode();
                let name = self.plain_name("a group name")?;
                let part = raw.map_or(name.clone(), |(raw, _)| format!("{raw} {name}"));
                label = Some(label.map_or(part.clone(), |l| format!("{l} {part}")));
            } else {
                break;
            }
        }
        self.skip_space();
        if !self.rest().starts_with('{') {
            return Err(self.fail("`{`"));
        }
        let open = self.pos;
        self.pos += 1;
        self.group = Some((open, false));
        self.push(Statement::BoxStart(BoxData {
            text: label.map(|l| self.written(&emoji::resolve(&l))),
            color: color.unwrap_or_else(|| "transparent".into()),
            wrap: None,
        }));
        Ok(open)
    }

    /// `@Starter(name)` (the name optional): the caller of the later calls
    /// outside any block, drawn first when it comes before the diagram's
    /// messages.
    fn starter_exp(&mut self) -> Res<()> {
        self.skip_inline();
        // `@Starter(…)` ends the head: later bare names are self calls.
        self.head = false;
        self.pos += 1;
        self.skip_space();
        if self.rest().starts_with(')') {
            self.pos += 1;
            return Ok(());
        }
        let name = self.name("a participant")?;
        self.skip_space();
        if !self.rest().starts_with(')') {
            return Err(self.fail("`)`"));
        }
        self.pos += 1;
        let leads = !self.starter && self.explicit_starter.is_none() && !self.out.iter().any(|(_, s)| matches!(s, Statement::AddMessage { .. }));
        if leads {
            self.known.insert(name.clone());
            self.leading_starter = Some(name.clone());
        } else {
            self.participant(&name);
        }
        self.set_starter(name);
        Ok(())
    }

    /// Makes `name` the caller of the later calls outside any block.
    fn set_starter(&mut self, name: String) {
        if let Some(old) = self.explicit_starter.replace(name.clone())
            && old != name
        {
            crate::engine::warn(
                crate::engine::WarningKind::IgnoredStatement,
                format!("the ZenUML starter `{old}` was already declared; `{name}` replaces it"),
            );
        }
    }

    /// A fragment's end (`first`: the index of its start). An empty one is
    /// drawn around the participant its statements run at.
    fn end_fragment(&mut self, line: LineType, first: usize, scope: &Scope) {
        let empty = !self.out[first..]
            .iter()
            .any(|(_, s)| matches!(s, Statement::AddMessage { .. } | Statement::AddNote { .. }));
        let anchor = empty.then(|| self.from(scope.current.clone()));
        self.push(Statement::BlockEnd { line, anchor });
    }

    /// An `if`, up to the block of its first section that has one.
    fn alt(&mut self, scope: &Rc<Scope>) -> Res<()> {
        let condition = self.condition()?;
        if condition.is_none() && !self.rest().starts_with('{') {
            return Err(self.fail("`(`"));
        }
        self.fragment_comment(scope);
        let first = self.out.len();
        self.push(Statement::BlockStart {
            line: LineType::AltStart,
            text: text(condition.unwrap_or_default()),
        });
        if !self.body(scope, Block::Alt { first, last: false })? {
            self.else_sections(first, scope)?;
        }
        Ok(())
    }

    /// The `else` sections of the `if` started at `first`, up to the block of
    /// the next one that has one; after the last its end.
    fn else_sections(&mut self, first: usize, scope: &Rc<Scope>) -> Res<()> {
        let mut last = false;
        while !last && self.keyword("else") {
            let label = if self.keyword("if") {
                self.condition()?.unwrap_or_default()
            } else {
                last = true;
                "else".into()
            };
            self.push(Statement::BlockStart {
                line: LineType::AltElse,
                text: text(label),
            });
            if self.body(scope, Block::Alt { first, last })? {
                return Ok(());
            }
        }
        self.end_fragment(LineType::AltEnd, first, scope);
        Ok(())
    }

    /// The next `catch` or `finally` section of the `try` started at `first`,
    /// up to its block; without one its end.
    fn catch_sections(&mut self, first: usize, scope: &Rc<Scope>) -> Res<()> {
        let last = !self.keyword("catch");
        let label = if !last {
            self.condition()?.map_or_else(|| "catch".into(), |c| format!("catch({c})"))
        } else if self.keyword("finally") {
            "finally".into()
        } else {
            self.end_fragment(LineType::CriticalEnd, first, scope);
            return Ok(());
        };
        self.push(Statement::BlockStart {
            line: LineType::CriticalOption,
            text: text(label),
        });
        self.enter(scope.clone(), Block::Critical { first, last })
    }

    /// `return expression`: a reply to the scope's caller, up to the end
    /// of the line, a `;` or a `}`.
    fn reply(&mut self, scope: &Rc<Scope>) -> Res<()> {
        // Outside a call, the participant the statement runs at replies to
        // itself.
        let from = self.from(scope.current.clone());
        let to = scope.caller.clone().unwrap_or_else(|| from.clone());
        self.skip_inline();
        let start = self.pos;
        let quoted = if self.rest().starts_with('"') { Some(self.quoted()?) } else { None };
        let after = self.pos;
        let end = self.expression_end(self.levels.len());
        self.pos = end;
        let value = match quoted {
            Some(q) if self.input[after..end].trim().is_empty() => q,
            _ => self.input[start..end].trim().to_owned(),
        };
        self.comment(&from, &from);
        self.message(from, to, LineType::Dotted, value, false);
        Ok(())
    }

    /// The end of the value from here: at a line break, a `;`, a `}` or a
    /// comment, outside a `"…"`. After a `:` the line is text as a message's.
    fn expression_end(&self, depth: usize) -> usize {
        let line_end = self.pos + self.rest().find('\n').unwrap_or(self.rest().len());
        let bytes = self.input.as_bytes();
        let (mut i, mut plain, mut label, mut comments, mut parens) = (self.pos, false, false, true, 0usize);
        while i < line_end {
            match bytes[i] {
                b';' | b'}' => return i,
                b'(' => parens += 1,
                b')' => parens = parens.saturating_sub(1),
                b':' if parens == 0 => return self.text_end(i + 1, depth),
                b':' => label = true,
                b'/' if !label && bytes[i + 1..].starts_with(b"/") => return i,
                b'/' if !label && comments && bytes[i + 1..].starts_with(b"*") => {
                    match self.input[i..line_end].get(2..).and_then(|c| c.find("*/")) {
                        // One that ends the value is not part of it.
                        Some(close) if statement_ends(after_blanks(&self.input[i + close + 4..]), 1) => return i,
                        Some(close) => {
                            i += close + 4;
                            continue;
                        }
                        // One that goes on after the line ends the value; a
                        // path such as `/api/*` does not.
                        None if i == self.pos || self.input[..i].ends_with([' ', '\t']) => return i,
                        None => comments = false,
                    }
                }
                b'"' if !label && !plain => match string_end(&self.input[..line_end], i, false) {
                    Some(end) => {
                        i = end;
                        continue;
                    }
                    None => plain = true,
                },
                _ => {}
            }
            i += 1;
        }
        line_end
    }

    /// What follows a statement's first name (`quoted`: a `"…"`, which is
    /// no assignment's type): a message, a call, an assignment, a
    /// declaration or a bare self call (ZenUML's order).
    fn after_name(&mut self, mut name: String, quoted: bool, scope: &Rc<Scope>, at: usize) -> Res<()> {
        let lead = self.lead.take();
        self.skip_inline();
        let r = self.rest();
        if r.starts_with(['.', '(', ':']) || r.starts_with("->") {
            // The name is a participant's (or a self call's method, which
            // keeps the shortcode as written).
            if r.starts_with('(') {
                if let Some((raw, _)) = &lead {
                    name = format!("{raw}{name}");
                }
            } else {
                self.note_emoji(&name, lead.clone().map(|(_, code)| code));
            }
        }
        if self.rest().starts_with("-->") {
            // A reply written as a message.
            self.pos += 3;
            return self.asynchronous(name, LineType::Dotted);
        }
        if self.rest().starts_with(':') {
            // `C: text`: a message from the participant the statement runs at.
            let from = scope.current.clone().unwrap_or_else(|| self.starter());
            return self.asynchronous_to(from, name, LineType::SolidPoint);
        }
        if self.rest().starts_with('.') || self.rest().starts_with("->") || self.rest().starts_with('(') {
            return self.call(name, scope, None);
        }
        let mut kind = None;
        if !quoted && word_len(self.rest()) > 0 && self.rest()[..word_len(self.rest())] != *"as" {
            // A typed assignment, `Type x = …`.
            let save = self.pos;
            let assignee = self.word("an assignee")?;
            self.skip_inline();
            if self.rest().starts_with('=') {
                kind = Some(std::mem::replace(&mut name, assignee));
            } else {
                self.pos = save;
            }
        }
        if self.rest().starts_with('=') {
            self.pos += 1;
            self.skip_space();
            if self.rest().strip_prefix("await").is_some_and(|r| r.starts_with([' ', '\t'])) {
                self.pos += 5;
                self.skip_inline();
            }
            let assign = Some(Assign { name, kind });
            let quoted = self.rest().starts_with('"');
            let first = self.name("a call")?;
            if first == "new" && !quoted {
                return self.creation(scope, None, assign);
            }
            self.skip_inline();
            if self.rest().starts_with('.') || self.rest().starts_with("->") || self.rest().starts_with('(') {
                return self.call(first, scope, assign);
            }
            if statement_ends(self.rest(), self.levels.len()) || self.rest().starts_with('{') {
                return self.self_call(first, scope, assign);
            }
            return Err(self.fail("a call"));
        }
        let r = self.rest();
        let styled = colour(r).is_some() || number_len(r).is_some();
        let aliased = self.alias_follows();
        if styled || aliased || (self.levels.is_empty() && self.head) {
            self.pos = at;
            return self.participant_line();
        }
        let method = lead.map_or(name.clone(), |(raw, _)| format!("{raw}{name}"));
        self.self_call(method, scope, None)
    }

    /// A self call written without parentheses (`doWork`, `doWork { … }`):
    /// the participant the statement runs at calls itself.
    fn self_call(&mut self, method: String, scope: &Rc<Scope>, assign: Option<Assign>) -> Res<()> {
        let from = self.from(scope.current.clone());
        self.invoke(from.clone(), from, method, assign, false)
    }

    /// A method's name: a word or a `"…"`, after a shortcode kept as
    /// written (drawn as its emoji).
    fn method_name(&mut self) -> Res<String> {
        let raw = self.raw_shortcode().map(|(raw, _)| raw);
        let name = if self.rest().starts_with('"') {
            self.quoted()?
        } else {
            self.word("a method")?
        };
        Ok(raw.unwrap_or_default() + &name)
    }

    /// A call's label after its first `.`: `m`, `m(args)` or a chain
    /// such as `m1().m2(x)`, drawn as one call labelled with the chain (a
    /// [`signature`] if its last call has arguments).
    fn call_chain(&mut self) -> Res<String> {
        let mut label = String::new();
        if self.text_ends(0) {
            self.unfinished(self.pos, Unfinished::Method);
            return Ok(label);
        }
        loop {
            self.skip_inline();
            label.push_str(&self.method_name()?);
            self.skip_inline();
            let called = self.rest().starts_with('(');
            if called {
                let args = self.parenthesized()?;
                label.push_str(&format!("({args})"));
            }
            self.skip_inline();
            if !self.rest().starts_with('.') {
                return Ok(if called { signature(&label) } else { label });
            }
            self.pos += 1;
            label.push('.');
        }
    }

    /// A call after its first name: `A->B.m()`, `A.m()` or `m()` (a self
    /// call), `A->new B()`, or the asynchronous `A->B: text`.
    fn call(&mut self, name: String, scope: &Rc<Scope>, assign: Option<Assign>) -> Res<()> {
        let current = scope.current.clone();
        let (from, to, label) = if self.rest().starts_with('(') {
            // A self call: the name is the method.
            let to = current.clone().unwrap_or_else(|| self.starter());
            let args = self.parenthesized()?;
            (current, to, signature(&format!("{name}({args})")))
        } else {
            let (from, to) = if self.rest().starts_with("->") {
                self.pos += 2;
                let arrow_end = self.pos;
                self.skip_space();
                if self.rest().strip_prefix("new").is_some_and(|r| r.starts_with([' ', '\t'])) {
                    self.pos += 3;
                    return self.creation(scope, Some(name), assign);
                }
                let to = self.receiver(arrow_end)?;
                if !self.rest().starts_with('.') {
                    if assign.is_some() {
                        return Err(self.fail("`.`"));
                    }
                    return self.asynchronous_to(name, to, LineType::SolidPoint);
                }
                (Some(name), to)
            } else {
                (current, name)
            };
            self.pos += 1;
            (from, to, self.call_chain()?)
        };
        let from = self.from(from);
        self.participant(&to);
        self.invoke(from, to, label, assign, false)
    }

    /// The sender: the named one, else the starter.
    fn from(&mut self, from: Option<String>) -> String {
        let from = from.unwrap_or_else(|| self.starter());
        self.participant(&from);
        from
    }

    /// `new A(args)` (`from`: an explicit sender, `A->new B()`).
    fn creation(&mut self, scope: &Rc<Scope>, from: Option<String>, assign: Option<Assign>) -> Res<()> {
        self.skip_space();
        let code = self.shortcode();
        let kind = self.plain_name("a participant")?;
        // An assigned creation names its participant `name:Type`, so two
        // objects of one type get two lifelines.
        let name = assign.as_ref().map_or_else(|| kind.clone(), |a| format!("{}:{kind}", a.name));
        self.note_emoji(&name, code);
        self.skip_inline();
        let args = if self.rest().starts_with('(') {
            signature(&format!("({})", self.parenthesized()?))
        } else {
            String::new()
        };
        // `«create»`, or the arguments in its place.
        let label = match args.get(1..args.len().saturating_sub(1)) {
            Some(args) if !args.is_empty() => format!("«{args}»"),
            _ => "«create»".to_owned(),
        };
        let from = self.from(from.or_else(|| scope.current.clone()));
        let mut created = Participant::named(name.clone());
        if self.known.contains(&name) {
            if self.used.contains(&name) || self.explicit_starter.as_ref() == Some(&name) || self.leading_starter.as_ref() == Some(&name) {
                // A lifeline that already runs: the creation is a message.
                self.participant(&name);
                return self.invoke(from, name, label, assign, true);
            }
            // Only declared so far: created here, as declared.
            if let Some((_, Statement::AddParticipant(declared))) = self.introduced.get(&name).map(|&i| &self.out[i]) {
                created = declared.clone();
            }
            self.created.insert(name.clone(), self.out.len());
        } else {
            self.known.insert(name.clone());
        }
        self.push(Statement::CreateParticipant(created));
        self.invoke(from, name, label, assign, true)
    }

    /// The message of a call or creation and the callee's activation; its
    /// block is opened, a call without one ended.
    fn invoke(&mut self, from: String, to: String, label: String, assign: Option<Assign>, create: bool) -> Res<()> {
        // A `{` on the next line is a section of its own.
        self.skip_inline();
        let body = self.rest().starts_with('{');
        // A call to oneself shows its assignment before its label.
        let (label, reply) = match assign {
            Some(assign) if from != to => (label, Some(assign.label(" : "))),
            Some(assign) if !create => (format!("{} = {label}", assign.label(":")), None),
            _ => (label, None),
        };
        let activate = body || reply.is_some();
        let line = if create { LineType::DottedPoint } else { LineType::Solid };
        self.comment(&from, &from);
        self.message(from.clone(), to.clone(), line, label, activate);
        if activate {
            self.push(Statement::ActorSignal {
                line: LineType::ActiveStart,
                actor: to.clone(),
            });
        }
        if body {
            let scope = Rc::new(Scope {
                current: Some(to.clone()),
                caller: Some(from.clone()),
            });
            return self.enter(scope, Block::Call { from, to, reply });
        }
        self.end_call(from, to, reply, activate);
        Ok(())
    }

    /// The end of a call: the reply of its assignment, if it draws one, and
    /// of the callee's activation.
    fn end_call(&mut self, from: String, to: String, reply: Option<String>, activated: bool) {
        if let Some(reply) = reply {
            self.message(to.clone(), from, LineType::Dotted, reply, false);
        }
        if activated {
            self.push(Statement::ActorSignal {
                line: LineType::ActiveEnd,
                actor: to,
            });
        }
    }

    /// `A->B` after the arrow: the receiver and the optional `: text`.
    fn asynchronous(&mut self, from: String, line: LineType) -> Res<()> {
        let arrow_end = self.pos;
        self.skip_space();
        let to = self.receiver(arrow_end)?;
        self.asynchronous_to(from, to, line)
    }

    /// The receiver after an arrow that ends at `arrow_end`. A name on the
    /// next line that sends a message itself is none: the arrow is
    /// unfinished.
    fn receiver(&mut self, arrow_end: usize) -> Res<String> {
        let at = self.pos;
        let to = self.name("a participant")?;
        self.skip_inline();
        if (self.rest().starts_with("->") || self.rest().starts_with("-->")) && self.input[arrow_end..at].contains('\n') {
            self.pos = arrow_end;
            self.skip_blanks();
            return Err(self.fail("a participant"));
        }
        Ok(to)
    }

    /// The end of the text at `start`, after a `:`: its line's end or, in a
    /// block, its `}` (not that of a `{…}` in the text).
    fn text_end(&self, start: usize, depth: usize) -> usize {
        let rest = &self.input[start..];
        let mut braces = 0usize;
        let end = rest.find(|c| match c {
            '\n' => true,
            '{' => {
                braces += 1;
                false
            }
            '}' if depth > 0 && braces == 0 => true,
            '}' => {
                braces = braces.saturating_sub(1);
                false
            }
            _ => false,
        });
        end.map_or(self.input.len(), |i| start + i)
    }

    /// A message's text after its `:`, as written: the quotes of a `"…"` are
    /// drawn too (one around a backtick string makes it Markdown).
    fn message_text(&mut self, depth: usize) -> String {
        let start = self.pos;
        let mut end = self.text_end(start, depth);
        if self.rest().starts_with('"') && self.quoted().is_ok() {
            // A `}` in a string that is the whole text does not end the block.
            self.skip_blanks();
            if self.rest().is_empty() || self.rest().starts_with('\n') || (depth > 0 && self.rest().starts_with('}')) {
                end = self.pos;
            }
        }
        self.pos = end;
        self.input[start..end].trim().to_owned()
    }

    /// The optional `: text` of `from->to`: the rest of the line, inside a
    /// block up to its `}`.
    fn asynchronous_to(&mut self, from: String, to: String, line: LineType) -> Res<()> {
        self.skip_inline();
        let label = if self.rest().starts_with(':') {
            self.pos += 1;
            self.skip_blanks();
            self.message_text(self.levels.len())
        } else {
            String::new()
        };
        self.participant(&from);
        self.participant(&to);
        self.comment(&from, &from);
        self.message(from, to, line, label, false);
        Ok(())
    }

    /// A participant declaration as a statement: its annotators and
    /// `<<stereotype>>`s, its name, `as` and a label (a name or a quoted
    /// text), a colour (`#fff`) and a width (`120`). Another statement may
    /// follow on the line where a name or a block starts it: in the head
    /// `A B C` declares three.
    fn participant_line(&mut self) -> Res<()> {
        loop {
            self.declaration()?;
            self.skip_inline();
            // A reserved word among the names of the head is one of them.
            let word = &self.rest()[..word_len(self.rest())];
            if !(self.levels.is_empty() && self.head && word != "as" && KEYWORDS.contains(&word)) {
                break;
            }
        }
        let r = self.rest();
        if statement_ends(r, self.levels.len()) || r.starts_with(['@', '{']) || r.starts_with("<<") || (name_starts(r) && number_len(r).is_none()) {
            return Ok(());
        }
        Err(self.fail("a line break after the participant"))
    }

    /// Whether `as` and a label follow a participant's name (or, at the end
    /// of the text, `as` alone).
    fn alias_follows(&self) -> bool {
        self.rest()
            .strip_prefix("as")
            .is_some_and(|r| r.starts_with([' ', '\t', '"']) || r.starts_with("/*") || self.text_ends(2))
    }

    /// One participant declaration.
    fn declaration(&mut self) -> Res<()> {
        let mut draw = None;
        let mut stereotype = None;
        let mut starter = false;
        loop {
            if self.rest().starts_with('@') {
                self.pos += 1;
                let name = self.word("an annotator")?;
                starter |= name.eq_ignore_ascii_case("starter");
                draw = Some(annotator(&name)).filter(|&d| d != Draw::Participant).or(draw);
            } else if let Some(inner) = self.rest().strip_prefix("<<") {
                let line = inner.split('\n').next().unwrap_or_default();
                let close = line.find(">>").filter(|&i| i > 0).ok_or_else(|| self.fail("a stereotype and its `>>`"))?;
                stereotype = Some(inner[..close].trim().to_owned()).filter(|s| !s.is_empty());
                self.pos += close + 4;
            } else {
                break;
            }
            self.skip_inline();
        }
        let name = self.name("a participant")?;
        self.skip_inline();
        let mut description = None;
        if self.alias_follows() && self.text_ends(2) {
            self.unfinished(self.pos, Unfinished::Label);
            self.pos += 2;
        } else if self.alias_follows() {
            self.pos += 2;
            self.skip_inline();
            description = Some(if self.rest().starts_with('"') {
                self.quoted()?
            } else {
                self.word("a label")?
            });
        }
        loop {
            self.skip_inline();
            let r = self.rest();
            let Some((style, len)) = colour(r).or_else(|| number_len(r).map(|len| (r[..len].to_owned(), len))) else {
                break;
            };
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedStyle,
                format!("the ZenUML participant style `{style}` is not drawn"),
            );
            self.pos += len;
        }
        if self.rest().starts_with('-') && self.text_ends(1) {
            self.unfinished(self.pos, Unfinished::Arrow);
            self.pos += 1;
        }
        if let Some(stereotype) = stereotype {
            let label = description.unwrap_or_else(|| name.clone());
            description = Some(format!("«{stereotype}» {label}"));
        }
        self.declare(name.clone(), draw, description.map(text));
        if starter {
            self.set_starter(name);
        }
        Ok(())
    }

    /// The statement that introduces `name`, if one does.
    fn introduction(&mut self, name: &str) -> Option<&mut Participant> {
        let &at = self.introduced.get(name)?;
        match &mut self.out[at].1 {
            Statement::AddParticipant(p) | Statement::CreateParticipant(p) => Some(p),
            _ => None,
        }
    }

    /// Declares `name`, or gives a participant the diagram has (first
    /// named earlier) the figure and label a later declaration sets.
    fn declare(&mut self, name: String, draw: Option<Draw>, description: Option<Text>) {
        // A sequence box holds a participant alone, so the first group keeps it.
        let mut elsewhere = false;
        if let Some((group, left_out)) = &mut self.group
            && *self.grouped.entry(name.clone()).or_insert(*group) != *group
        {
            elsewhere = true;
            *left_out = true;
            crate::engine::warn(
                crate::engine::WarningKind::IgnoredStatement,
                format!("the ZenUML participant `{name}` is already in a group; it stays there"),
            );
        }
        if self.known.contains(&name) {
            if let Some(p) = self.introduction(&name) {
                if draw.is_some() {
                    p.draw = draw;
                }
                if description.is_some() {
                    // The sequence database draws a label only with a figure.
                    p.draw = p.draw.or(Some(Draw::Participant));
                    p.description = description;
                }
            } else if self.leading_starter.as_ref() == Some(&name) {
                // `@Starter(A)` before `A`'s declaration: drawn first, as declared.
                self.push(Statement::AddParticipant(Participant {
                    actor: name,
                    draw: Some(draw.unwrap_or(Draw::Participant)),
                    config: None,
                    description,
                }));
                return;
            }
            if !elsewhere {
                self.push(Statement::AddParticipant(Participant::named(name)));
            }
            return;
        }
        self.known.insert(name.clone());
        self.push(Statement::AddParticipant(Participant {
            actor: name,
            draw: Some(draw.unwrap_or(Draw::Participant)),
            config: None,
            description,
        }));
    }
}

/// `input` (a ZenUML diagram) into `db`.
pub(super) fn parse(input: &str, db: &mut SequenceDb) -> Result<(), ParseFailure> {
    let config = db.config.clone();
    let mut p = Parser {
        input,
        markdown: crate::config::markdown_always_on(&config, "sequence"),
        images: config.get("imageLabels").and_then(serde_json::Value::as_bool) == Some(true),
        pos: 0,
        out: vec![],
        at: 0,
        levels: vec![],
        comments: vec![],
        known: HashSet::new(),
        introduced: HashMap::new(),
        used: HashSet::new(),
        created: HashMap::new(),
        group: None,
        grouped: HashMap::new(),
        unfinished: vec![],
        parens: None,
        starter: false,
        explicit_starter: None,
        leading_starter: None,
        title: None,
        acc_title: None,
        acc_descr: None,
        head: true,
        emoji: vec![],
        lead: None,
    };
    p.skip_space();
    let at = p.pos;
    if p.word("`zenuml`")? != "zenuml" {
        return Err(failure_at(at, "Expecting `zenuml`"));
    }
    p.statements()?;
    db.unfinished = p.unfinished.iter().map(|&(at, what)| (at, what.message())).collect();
    for (name, code) in std::mem::take(&mut p.emoji) {
        // The emoji is drawn before the participant's label.
        if let Some(d) = p.introduction(&name) {
            let label = d.description.as_ref().map_or(name.as_str(), |t| t.text.as_str());
            d.description = Some(text(format!("{} {label}", emoji::glyph(&code))));
            d.draw = d.draw.or(Some(Draw::Participant));
        }
    }
    let mut leading = p.leading_starter.take().map(|name| {
        let declared = p.introduced.get(&name).map(|&i| &p.out[i]);
        match declared {
            Some((at, Statement::AddParticipant(d))) => (*at, Statement::AddParticipant(d.clone())),
            _ => (0, Statement::AddParticipant(Participant::named(name))),
        }
    });
    let introduced = p.introduced.values().copied().collect::<HashSet<_>>();
    let drawn = p.out.iter_mut().enumerate().filter(|(i, _)| introduced.contains(i)).map(|(_, (_, s))| s);
    for statement in drawn.chain(leading.iter_mut().map(|(_, s)| s)) {
        if let Statement::AddParticipant(d) | Statement::CreateParticipant(d) = statement {
            let label = d.description.as_ref().map_or(d.actor.as_str(), |t| t.text.as_str());
            let read = decoded(&with_breaks(label));
            if read != label {
                d.description = Some(text(read));
                d.draw = d.draw.or(Some(Draw::Participant));
            }
        }
    }
    if !p.created.is_empty() {
        let mut at = 0..;
        let (out, created) = (&mut p.out, &p.created);
        out.retain(|(_, s)| {
            let at = at.next().unwrap_or(usize::MAX);
            !matches!(s, Statement::AddParticipant(d) if created.get(&d.actor).is_some_and(|&c| at < c))
        });
    }
    // Mermaid draws the starter where nothing else is, so a divider alone
    // has something to span.
    p.starter |= p.known.is_empty() && p.out.iter().any(|(_, s)| matches!(s, Statement::AddNote { .. }));
    if let Some(starter) = leading {
        // `@Starter`'s participant is drawn first, as it is declared.
        p.out.insert(0, starter);
    } else if p.starter {
        // The starter is drawn first, as an actor without a name.
        p.out.insert(
            0,
            (
                0,
                Statement::AddParticipant(Participant {
                    actor: STARTER.into(),
                    draw: Some(Draw::Actor),
                    config: None,
                    description: Some(text("")),
                }),
            ),
        );
    }
    // A divider spans the first to the last participant, a comment outside
    // any call stands at the first.
    let mut named = HashSet::new();
    let mut span: Option<(&str, &str)> = None;
    for (_, s) in &p.out {
        if let Statement::AddParticipant(d) | Statement::CreateParticipant(d) = s
            && named.insert(d.actor.as_str())
        {
            span = Some((span.map_or(d.actor.as_str(), |(first, _)| first), &d.actor));
        }
    }
    let span = span.map(|(first, last)| (first.to_owned(), last.to_owned()));
    p.out.retain_mut(|(_, s)| match s {
        Statement::AddNote {
            actors: NoteActors::Over(a, _),
            ..
        } if a == DIVIDER || a == FIRST => match &span {
            Some((first, last)) => {
                let last = if a == FIRST { first } else { last };
                if let Statement::AddNote { actors, .. } = s {
                    *actors = NoteActors::Over(first.clone(), last.clone());
                }
                true
            }
            None => false,
        },
        _ => true,
    });
    if let Some((at, title)) = &p.title {
        db.set_diagram_title(title).map_err(|m| failure_at(*at, m))?;
    }
    if let Some((at, value)) = &p.acc_title {
        db.set_acc_title(value).map_err(|m| failure_at(*at, m))?;
    }
    if let Some((at, value)) = &p.acc_descr {
        db.set_acc_description(value).map_err(|m| failure_at(*at, m))?;
    }
    p.out
        .into_iter()
        .try_for_each(|(at, statement)| db.apply(vec![statement]).map_err(|m| failure_at(at, m)))
}

mod emoji;
#[cfg(test)]
mod tests;

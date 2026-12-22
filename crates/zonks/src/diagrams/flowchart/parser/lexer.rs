//! The lexers of `flow.jison` and `agentflow.jison`: their rules (named
//! after the flowchart grammar's) tried in each start condition's order,
//! as jison-lex does, the first matching rule winning. Both grammars are
//! case-sensitive; `\s` is JavaScript's white space and `\b` an ASCII word
//! boundary. The flowchart's tables are the jison tables; agentflow's are
//! derived from them by its overrides ([`agentflow_override`]).
use super::Dialect;
use crate::parse::jison_lex::{Lexer, Rule, Token, dot_len, line_len, run, spaces_len};
use crate::parse::js_space;
use std::sync::LazyLock;

/// The grammar terminals (both grammars).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum K {
    Semi,
    Newline,
    Space,
    /// The `$` rule's token at the end of the input (`EOF`).
    Eof,
    Graph,
    NoDir,
    Dir,
    Subgraph,
    End,
    Flow,
    Global,
    Connector,
    Comment,
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultilineValue,
    /// `@{`: a `SHAPE_DATA` token whose text is empty.
    ShapeDataOpen,
    /// A `SHAPE_DATA` token.
    ShapeData,
    /// A quoted shape data run: `SHAPE_DATA` with `\n\s*` as `<br/>`.
    ShapeDataStr,
    Amp,
    StyleSeparator,
    DoubleCircleStart,
    DoubleCircleEnd,
    Ps,
    Pe,
    EllipseStart,
    EllipseEnd,
    StadiumStart,
    StadiumEnd,
    SubroutineStart,
    SubroutineEnd,
    PropsStart,
    Colon,
    Pipe,
    CylinderStart,
    CylinderEnd,
    DiamondStart,
    DiamondStop,
    TagStart,
    TagEnd,
    TrapStart,
    TrapEnd,
    InvTrapStart,
    InvTrapEnd,
    StartLink,
    Link,
    LinkId,
    Str,
    MdStr,
    Style,
    LinkStyle,
    ClassDef,
    Class,
    Click,
    Down,
    Up,
    CallbackName,
    CallbackArgs,
    Href,
    LinkTarget,
    Default,
    Interpolate,
    Num,
    Comma,
    NodeString,
    Brkt,
    Minus,
    Mult,
    UnicodeText,
    Text,
    EdgeText,
    Sqs,
    Sqe,
    /// `direction_tb` … `direction_td`.
    Direction(&'static str),
    /// `mermaid` opening an embedded diagram block (Mermaid 13, ADR-15).
    Embed,
    /// Tokens no production uses (`SEP`, `QUOTE`).
    Unknown,
    /// `$end`.
    Finish,
}

/// The start conditions (`INITIAL` is the empty stack).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum S {
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    ShapeData,
    ShapeDataStr,
    Callbackname,
    Callbackargs,
    MdString,
    String,
    Click,
    Dir,
    EdgeText,
    ThickEdgeText,
    DottedEdgeText,
    EllipseText,
    Text,
    TrapText,
}

/// The lexer rules, named after `flow.jison`'s; `Af…` are agentflow's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum R {
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultiline,
    AccDescrMultilineEnd,
    AccDescrMultilineValue,
    /// Mermaid 13's embedded diagram block opener (`mermaid <id> … {`).
    Embed,
    ShapeDataStart,
    ShapeDataStrStart,
    ShapeDataStrEnd,
    ShapeDataStrText,
    ShapeDataText,
    ShapeDataEnd,
    Call,
    CallNoArgs,
    CallArgsStart,
    CallbackName,
    CallArgsEnd,
    CallbackArgs,
    MdStrText,
    MdStrEnd,
    MdStrStart,
    StrText,
    StrEnd,
    StrStart,
    Style,
    Default,
    LinkStyle,
    Interpolate,
    ClassDef,
    Class,
    Href,
    Click,
    ClickEnd,
    ClickId,
    FlowchartElk,
    SwimlaneBeta,
    /// Mermaid 13's bare `swimlane` header (D946).
    Swimlane,
    GraphKw,
    FlowchartKw,
    AgentflowBeta,
    Agentflow,
    Subgraph,
    Flow,
    Connector,
    Global,
    End,
    EndLine,
    TargetSelf,
    TargetBlank,
    TargetParent,
    TargetTop,
    NoDir,
    DirLr,
    DirRl,
    DirTb,
    DirBt,
    DirTd,
    DirBr,
    DirLt,
    DirGt,
    DirCaret,
    DirV,
    DirectionTb,
    DirectionBt,
    DirectionRl,
    DirectionLr,
    DirectionTd,
    LinkId,
    Num,
    Brkt,
    StyleSeparator,
    Colon,
    Amp,
    Semi,
    Comma,
    Mult,
    LinkEnd,
    LinkStart,
    EdgeTextChar,
    ThickLinkEnd,
    ThickLinkStart,
    ThickEdgeTextChar,
    DottedLinkEnd,
    DottedLinkStart,
    DottedEdgeTextChar,
    InvisibleLink,
    AfLinkEnd,
    AfLinkStart,
    AfDottedLink,
    /// agentflow's `LINK_ID`, which brackets do not end.
    AfLinkId,
    InlineComment,
    Comment,
    EllipseEnd,
    EllipseChar,
    EllipseStart,
    StadiumEnd,
    StadiumStart,
    SubroutineEnd,
    SubroutineStart,
    PropsStart,
    TagEnd,
    CylinderEnd,
    CylinderStart,
    DoubleCircleEnd,
    DoubleCircleStart,
    TrapEnd,
    InvTrapEnd,
    TrapText,
    AfTrapText,
    TrapStart,
    InvTrapStart,
    TagStart,
    TagEndPlain,
    Up,
    Sep,
    Down,
    NodeString,
    Minus,
    Unicode,
    PipeEnd,
    PipeStart,
    Pe,
    Ps,
    Sqe,
    Sqs,
    DiamondStop,
    DiamondStart,
    TextRun,
    AfTextRun,
    Quote,
    Newline,
    Space,
    AfSpace,
    Eof,
}

/// The tokens of `text` (`Err(offset)`: no rule matches there; the tokens
/// before it are returned with it).
pub(crate) fn tokens(text: &str, dialect: Dialect) -> (Vec<Token<'_, K>>, Option<usize>) {
    lex(text, dialect, true)
}

/// [`tokens`] as jison-lex finds them: every rule of the start condition
/// tried at every position (no [`DirectionAhead`], no [`candidates`]).
#[cfg(test)]
pub(crate) fn tokens_trying_directions(text: &str, dialect: Dialect) -> (Vec<Token<'_, K>>, Option<usize>) {
    lex(text, dialect, false)
}

/// [`tokens`]; `look_ahead`: the `Direction*` rules are tried only where
/// [`DirectionAhead`] finds that they may match, and only the rules that
/// may begin with the next byte ([`candidates`]).
fn lex(text: &str, dialect: Dialect, look_ahead: bool) -> (Vec<Token<'_, K>>, Option<usize>) {
    let mut lexer = Lexer::new(text);
    let mut first_graph = true;
    let mut out = vec![];
    let mut ahead = DirectionAhead::new(text);
    // Before agentflow's header a comment is skipped whatever it holds
    // (Mermaid 13, D691): 12.4.1 tried `direction` and `LINK_ID` first.
    let mut before_header = dialect == Dialect::Agentflow;
    loop {
        let next = lexer.next(|lx, rest| {
            if before_header
                && lx.state().is_none()
                && let Some(t) = apply(R::Comment, lx, rest, &mut first_graph)
            {
                return Some(t);
            }
            let rules = if look_ahead {
                candidates(dialect, lx.state(), rest)
            } else {
                state_rules(dialect, lx.state())
            };
            let directions = !look_ahead || ahead.possible(text, lx.pos);
            // After leading white space, a rule `\s*X…` needs one of its
            // first characters next (see `follows_spaces`).
            let lead = if look_ahead { spaces_len(rest) } else { 0 };
            let next = rest.as_bytes().get(lead).copied();
            (rules.iter())
                .filter(|r| directions || !matches!(r, R::DirectionTb | R::DirectionBt | R::DirectionRl | R::DirectionLr | R::DirectionTd))
                .filter(|&&r| lead == 0 || follows_spaces(r, next))
                .find_map(|&r| apply(r, lx, rest, &mut first_graph))
        });
        match next {
            Ok(Some(t)) => {
                before_header &= matches!(t.kind, K::Space | K::Newline | K::Comment);
                out.push(t);
            }
            Ok(None) => return (out, None),
            Err(at) => return (out, Some(at)),
        }
    }
}

/// The next `direction` and the next line end (`.*`'s) at or after the
/// lexer's position, as offsets into the text: [`direction`] matches only
/// where a whole `direction` lies before the line end. The lexer only moves
/// forward, so each is searched again only once the position passes it.
struct DirectionAhead {
    keyword: usize,
    line_end: usize,
}

impl DirectionAhead {
    fn new(text: &str) -> Self {
        Self {
            keyword: Self::keyword(text, 0),
            line_end: dot_len(text),
        }
    }

    fn keyword(text: &str, at: usize) -> usize {
        text[at..].find("direction").map_or(usize::MAX, |p| at + p)
    }

    /// Whether the `Direction*` rules may match at `at`.
    fn possible(&mut self, text: &str, at: usize) -> bool {
        if self.keyword < at {
            self.keyword = Self::keyword(text, at);
        }
        if self.line_end < at {
            self.line_end = at + dot_len(&text[at..]);
        }
        self.keyword.saturating_add("direction".len()) <= self.line_end
    }
}

/// The rules of `state` that may match at `rest`, in their order: those
/// whose match can begin with `rest`'s first byte ([`First`]), every rule
/// at the end of the input. A rule left out cannot match there, so the
/// first matching rule is the same as among all of them.
fn candidates(dialect: Dialect, state: Option<S>, rest: &str) -> &'static [R] {
    let Some(&b) = rest.as_bytes().first() else {
        return state_rules(dialect, state);
    };
    let dialect = match dialect {
        Dialect::Flowchart => 0,
        Dialect::Agentflow => 1,
    };
    &CANDIDATES[dialect][state_index(state)][usize::from(b.min(0x80))]
}

/// What a rule's match can begin with.
enum First {
    /// Any character (a run of a class, or a pattern that may match empty).
    Any,
    /// One of these ASCII characters, or (`spaced`: its pattern begins with
    /// `\s*`) white space, ASCII or not.
    Of { chars: &'static str, spaced: bool },
}

/// What rule `r`'s match can begin with (see [`apply`]).
fn first(r: R) -> First {
    let of = |chars| First::Of { chars, spaced: false };
    let spaced = |chars| First::Of { chars, spaced: true };
    match r {
        R::AccTitle | R::AccDescr | R::AccDescrMultiline | R::AgentflowBeta | R::Agentflow => of("a"),
        R::AccDescrMultilineEnd | R::ShapeDataEnd | R::DiamondStop => of("}"),
        R::Embed => of("m"),
        R::ShapeDataStart => of("@"),
        R::ShapeDataStrStart | R::ShapeDataStrEnd | R::MdStrStart | R::StrEnd | R::StrStart | R::Quote => of("\""),
        R::Call | R::ClassDef | R::Class | R::Click | R::Connector => of("c"),
        R::CallNoArgs | R::CallArgsStart | R::EllipseStart | R::StadiumStart | R::DoubleCircleStart | R::Ps => of("("),
        R::CallArgsEnd | R::CylinderEnd | R::DoubleCircleEnd | R::Pe => of(")"),
        R::MdStrEnd => of("`"),
        R::Style | R::SwimlaneBeta | R::Swimlane | R::Subgraph => of("s"),
        R::Default => of("d"),
        R::LinkStyle => of("l"),
        R::Interpolate => of("i"),
        R::Href => of("h"),
        R::FlowchartElk | R::FlowchartKw | R::Flow => of("f"),
        R::GraphKw | R::Global => of("g"),
        R::End | R::EndLine => of("e"),
        R::TargetSelf | R::TargetBlank | R::TargetParent | R::TargetTop => of("_"),
        R::NoDir => spaced(""),
        R::DirLr => spaced("L"),
        R::DirRl => spaced("R"),
        R::DirTb | R::DirTd => spaced("T"),
        R::DirBt | R::DirBr => spaced("B"),
        R::DirLt | R::TagStart => spaced("<"),
        R::DirGt => spaced(">"),
        R::DirCaret => spaced("^"),
        R::DirV => spaced("v"),
        R::Num => of("0123456789"),
        R::Brkt => of("#"),
        R::StyleSeparator | R::Colon => of(":"),
        R::Amp => of("&"),
        R::Semi => of(";"),
        R::Comma => of(","),
        R::Mult => of("*"),
        R::LinkEnd | R::LinkStart | R::DottedLinkStart => spaced("xo<-"),
        R::ThickLinkEnd | R::ThickLinkStart => spaced("xo<="),
        R::DottedLinkEnd => spaced("xo<-."),
        R::InvisibleLink => spaced("~"),
        R::AfLinkEnd | R::AfLinkStart | R::AfDottedLink => spaced("-"),
        R::InlineComment => of("%"),
        R::Comment => of(" \t%"),
        R::EllipseEnd => of("-/)"),
        R::StadiumEnd | R::SubroutineEnd | R::Sqe => of("]"),
        R::SubroutineStart | R::PropsStart | R::CylinderStart | R::TrapStart | R::InvTrapStart | R::Sqs => of("["),
        R::TagEnd | R::TagEndPlain => of(">"),
        R::TrapEnd => of("\\(?=]"),
        R::InvTrapEnd => of("/"),
        R::Up => of("^"),
        R::Sep => of("\\"),
        R::Down => of("v"),
        R::NodeString => of("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789!\"#$%&'*+.`?\\_/-"),
        R::Minus => of("-"),
        R::PipeEnd | R::PipeStart => of("|"),
        R::DiamondStart => of("{"),
        R::Newline => of("\n\r"),
        R::Space | R::AfSpace => spaced(""),
        R::Eof => of(""),
        R::AccTitleValue
        | R::AccDescrValue
        | R::AccDescrMultilineValue
        | R::ShapeDataStrText
        | R::ShapeDataText
        | R::CallbackName
        | R::CallbackArgs
        | R::MdStrText
        | R::StrText
        | R::ClickEnd
        | R::ClickId
        | R::DirectionTb
        | R::DirectionBt
        | R::DirectionRl
        | R::DirectionLr
        | R::DirectionTd
        | R::LinkId
        | R::AfLinkId
        | R::EdgeTextChar
        | R::ThickEdgeTextChar
        | R::DottedEdgeTextChar
        | R::EllipseChar
        | R::TrapText
        | R::AfTrapText
        | R::Unicode
        | R::TextRun
        | R::AfTextRun => First::Any,
    }
}

/// Whether rule `r` may match where the input starts with white space
/// (`\s+`, ASCII or not) followed by the byte `next` (`None` at the end of
/// the input): a rule whose pattern is `\s*` and then one of its ASCII
/// first characters ([`First::Of`] with `spaced`) only when `next` is one of
/// them (every such rule takes its `\s*` with `spaces_len`, so the
/// character after its white space is `next`); every other rule may.
fn follows_spaces(r: R, next: Option<u8>) -> bool {
    match first(r) {
        First::Of { chars, spaced: true } if !chars.is_empty() => next.is_some_and(|b| chars.as_bytes().contains(&b)),
        _ => true,
    }
}

/// Whether rule `r` may match where the input's first byte is `b` (a byte
/// of 0x80 or more: a character beyond ASCII).
fn may_begin(r: R, b: u8) -> bool {
    match first(r) {
        First::Any => true,
        First::Of { chars, spaced } => {
            if b >= 0x80 {
                spaced
            } else {
                chars.as_bytes().contains(&b) || spaced && js_space(char::from(b))
            }
        }
    }
}

/// [`candidates`] of each dialect, start condition ([`STATES`]) and first
/// byte (0x80 for any beyond ASCII).
static CANDIDATES: LazyLock<[[Vec<Vec<R>>; STATES.len()]; 2]> = LazyLock::new(|| {
    [Dialect::Flowchart, Dialect::Agentflow].map(|dialect| {
        STATES.map(|state| {
            let rules = state_rules(dialect, state);
            (0..=0x80u8)
                .map(|b| rules.iter().copied().filter(|&r| may_begin(r, b)).collect())
                .collect()
        })
    })
});

fn state_rules(dialect: Dialect, state: Option<S>) -> &'static [R] {
    match (dialect, state) {
        (Dialect::Flowchart, _) => flow_rules(state),
        // Agentflow has no thick or dotted link text states.
        (Dialect::Agentflow, Some(S::ThickEdgeText | S::DottedEdgeText)) => &[],
        (Dialect::Agentflow, _) => &AGENTFLOW[state_index(state)],
    }
}

/// `flow.jison`'s rules in start condition `state`.
fn flow_rules(state: Option<S>) -> &'static [R] {
    match state {
        None => FLOW_INITIAL,
        Some(S::AccTitle) => FLOW_ACC_TITLE,
        Some(S::AccDescr) => FLOW_ACC_DESCR,
        Some(S::AccDescrMultiline) => FLOW_ACC_DESCR_MULTILINE,
        Some(S::ShapeData) => FLOW_SHAPEDATA,
        Some(S::ShapeDataStr) => FLOW_SHAPEDATASTR,
        Some(S::Callbackname) => FLOW_CALLBACKNAME,
        Some(S::Callbackargs) => FLOW_CALLBACKARGS,
        Some(S::MdString) => FLOW_MD_STRING,
        Some(S::String) => FLOW_STRING,
        Some(S::Click) => FLOW_CLICK,
        Some(S::Dir) => FLOW_DIR,
        Some(S::EdgeText) => FLOW_EDGETEXT,
        Some(S::ThickEdgeText) => FLOW_THICKEDGETEXT,
        Some(S::DottedEdgeText) => FLOW_DOTTEDEDGETEXT,
        Some(S::EllipseText) => FLOW_ELLIPSETEXT,
        Some(S::Text) => FLOW_TEXT,
        Some(S::TrapText) => FLOW_TRAPTEXT,
    }
}

/// `agentflow.jison`'s changes to `flow.jison`'s rules: the rules that take
/// rule `r`'s place in every start condition (none: the rule is dropped),
/// or `None` where agentflow keeps it. Of the start conditions agentflow
/// has, each changed rule occurs in one only, except `--+[-xo>]` (`INITIAL`
/// and edge text) and `~~~` (every condition), which agentflow changes alike
/// in all of them.
fn agentflow_override(r: R) -> Option<&'static [R]> {
    Some(match r {
        // The diagram keyword, and `flow`, `connector` and `global` where
        // `subgraph` is.
        R::FlowchartElk => &[R::AgentflowBeta, R::Agentflow],
        R::SwimlaneBeta | R::Swimlane | R::GraphKw | R::FlowchartKw => &[],
        R::Subgraph => &[R::Flow, R::Connector, R::Global],
        // Agentflow hosts no embedded diagrams.
        R::Embed => &[],
        R::End => &[R::EndLine],
        // Links: `--+[x>]`, `--` and `-.+-`; no thick, open dotted or
        // invisible links.
        R::LinkEnd => &[R::AfLinkEnd],
        R::LinkStart => &[R::AfLinkStart],
        R::ThickLinkEnd | R::ThickLinkStart | R::DottedLinkStart | R::InvisibleLink => &[],
        R::DottedLinkEnd => &[R::AfDottedLink],
        R::LinkId => &[R::AfLinkId],
        // Comments: a `COMMENT` token before node strings, skipped `%%`
        // comments inside ellipse, text and trapezoid text.
        R::NodeString => &[R::Comment, R::NodeString],
        R::EllipseEnd => &[R::InlineComment, R::EllipseEnd],
        R::TrapEnd => &[R::InlineComment, R::TrapEnd],
        R::TrapText => &[R::AfTrapText],
        R::TextRun => &[R::InlineComment, R::AfTextRun],
        // One white space character per `SPACE`.
        R::Space => &[R::AfSpace],
        _ => return None,
    })
}

/// Every start condition, `INITIAL` first, then in the order of [`S`].
const STATES: [Option<S>; 18] = [
    None,
    Some(S::AccTitle),
    Some(S::AccDescr),
    Some(S::AccDescrMultiline),
    Some(S::ShapeData),
    Some(S::ShapeDataStr),
    Some(S::Callbackname),
    Some(S::Callbackargs),
    Some(S::MdString),
    Some(S::String),
    Some(S::Click),
    Some(S::Dir),
    Some(S::EdgeText),
    Some(S::ThickEdgeText),
    Some(S::DottedEdgeText),
    Some(S::EllipseText),
    Some(S::Text),
    Some(S::TrapText),
];

/// The index of `state` in [`STATES`].
fn state_index(state: Option<S>) -> usize {
    state.map_or(0, |s| s as usize + 1)
}

/// `agentflow.jison`'s rules of each start condition ([`STATES`]): the
/// flowchart's with [`agentflow_override`] applied.
static AGENTFLOW: LazyLock<[Vec<R>; STATES.len()]> = LazyLock::new(|| {
    STATES.map(|state| {
        let mut rules = vec![];
        for &r in flow_rules(state) {
            match agentflow_override(r) {
                Some(with) => rules.extend_from_slice(with),
                None => rules.push(r),
            }
        }
        rules
    })
});

/// Whether `c` is an ASCII word character (`\w` without `/u`).
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `\b` after a word character ending at `rest[at..]`.
fn boundary(rest: &str, at: usize) -> bool {
    !rest[at..].starts_with(is_word)
}

/// `kw\b`: the keyword's length.
fn keyword(rest: &str, kw: &str) -> Option<usize> {
    (rest.starts_with(kw) && boundary(rest, kw.len())).then_some(kw.len())
}

/// The length of one character at the start of `rest` satisfying `f`.
fn one(rest: &str, f: impl Fn(char) -> bool) -> Option<usize> {
    rest.chars().next().filter(|&c| f(c)).map(char::len_utf8)
}

/// `[^\S\n\r]+`: white space other than line breaks.
fn blanks(rest: &str) -> usize {
    run(rest, |c| js_space(c) && c != '\n' && c != '\r')
}

/// `(\r?\n)+`.
fn newlines(rest: &str) -> usize {
    let mut len = 0;
    loop {
        if rest[len..].starts_with('\n') {
            len += 1;
        } else if rest[len..].starts_with("\r\n") {
            len += 2;
        } else {
            return len;
        }
    }
}

/// The marker `[xo<]?` after the leading `\s*` of a link: the lengths of
/// both.
fn link_lead(rest: &str, markers: &[char]) -> (usize, usize) {
    let lead = spaces_len(rest);
    let marker = usize::from(rest[lead..].starts_with(markers));
    (lead, marker)
}

/// `\s*[xo<]?CC+[CXo>]\s*` for the line character `c` (`--+[-xo>]`,
/// `==+[=xo>]`), with the regular expression's backtracking: the last line
/// character may end the link.
fn link_end(rest: &str, c: char) -> Option<usize> {
    let (lead, marker) = link_lead(rest, &['x', 'o', '<']);
    let body = &rest[lead + marker..];
    let n = run(body, |x| x == c);
    let len = if n >= 2 && body[n..].starts_with(['x', 'o', '>']) {
        n + 1
    } else if n >= 3 {
        n
    } else {
        return None;
    };
    Some(lead + marker + len + spaces_len(&body[len..]))
}

/// `\s*[xo<]?S\s*` for the link start `start` (`--`, `==`, `-.`).
fn link_start(rest: &str, start: &str) -> Option<usize> {
    let (lead, marker) = link_lead(rest, &['x', 'o', '<']);
    let body = rest[lead + marker..].strip_prefix(start)?;
    Some(lead + marker + start.len() + spaces_len(body))
}

/// `\s*[xo<]?-?\.+-[xo>]?\s*`.
fn dotted_link_end(rest: &str) -> Option<usize> {
    let (lead, marker) = link_lead(rest, &['x', 'o', '<']);
    let mut at = lead + marker;
    at += usize::from(rest[at..].starts_with('-'));
    let dots = run(&rest[at..], |c| c == '.');
    if dots == 0 || !rest[at + dots..].starts_with('-') {
        return None;
    }
    at += dots + 1;
    at += usize::from(rest[at..].starts_with(['x', 'o', '>']));
    Some(at + spaces_len(&rest[at..]))
}

/// Agentflow's `\s*--+[x>]\s*`.
fn af_link_end(rest: &str) -> Option<usize> {
    let lead = spaces_len(rest);
    let n = run(&rest[lead..], |c| c == '-');
    if n < 2 || !rest[lead + n..].starts_with(['x', '>']) {
        return None;
    }
    let at = lead + n + 1;
    Some(at + spaces_len(&rest[at..]))
}

/// Agentflow's `\s*-\.+-\s*`.
fn af_dotted_link(rest: &str) -> Option<usize> {
    let lead = spaces_len(rest);
    let body = rest[lead..].strip_prefix('-')?;
    let dots = run(body, |c| c == '.');
    if dots == 0 || !body[dots..].starts_with('-') {
        return None;
    }
    let at = lead + 1 + dots + 1;
    Some(at + spaces_len(&rest[at..]))
}

/// `\s*~~[\~]+\s*`.
fn invisible_link(rest: &str) -> Option<usize> {
    let lead = spaces_len(rest);
    let n = run(&rest[lead..], |c| c == '~');
    (n >= 3).then(|| lead + n + spaces_len(&rest[lead + n..]))
}

/// `(\r?\n)*\s*\n`: the leading white space up to its last line feed.
fn no_dir(rest: &str) -> Option<usize> {
    let ws = spaces_len(rest);
    rest[..ws].rfind('\n').map(|i| i + 1)
}

/// `\s*X\b` (or `\s*X` when `bounded` is false).
fn dir_value(rest: &str, value: &str, bounded: bool) -> Option<usize> {
    let lead = spaces_len(rest);
    let len = lead + value.len();
    (rest[lead..].starts_with(value) && (!bounded || boundary(rest, len))).then_some(len)
}

/// `.*direction\s+XX[^\n]*`: the greedy `.*` takes the line's last
/// `direction` that the value follows.
fn direction(rest: &str, value: &str) -> Option<usize> {
    let line = dot_len(rest);
    let mut end = line;
    while let Some(p) = rest[..end].rfind("direction") {
        let after = p + "direction".len();
        let ws = spaces_len(&rest[after..]);
        if ws > 0 && rest[after + ws..].starts_with(value) {
            let at = after + ws + value.len();
            return Some(at + line_len(&rest[at..]));
        }
        // A later candidate may only start inside the line.
        end = p + "direction".len() - 1;
    }
    None
}

/// `[^\s"\[\](){}|]+@(?=[^\{"])` (12.3.0's `flow.jison`; agentflow's
/// `[^\s"]+@(?=[^\{"])` with `brackets` false): the run's last `@` (after
/// its first character) followed by a character other than `{` and `"`.
/// Brackets end the run, so `A[me@example.com]` is a node, not a link id.
fn link_id(rest: &str, brackets: bool) -> Option<usize> {
    let len = run(rest, |c| !js_space(c) && c != '"' && !(brackets && "[](){}|".contains(c)));
    let first = rest.chars().next()?.len_utf8();
    rest[..len]
        .match_indices('@')
        .rev()
        .find(|&(i, _)| i >= first && !rest[i + 1..].starts_with(['{', '"']) && i + 1 < rest.len())
        .map(|(i, _)| i + 1)
}

/// `([A-Za-z0-9!"\#$%&'*+\.`?\\_\/]|-(?=[^\>\-\.]))+`.
fn node_string(rest: &str) -> Option<usize> {
    let mut len = 0;
    let mut chars = rest[len..].chars().peekable();
    while let Some(c) = chars.next() {
        let ok =
            c.is_ascii_alphanumeric() || "!\"#$%&'*+.`?\\_/".contains(c) || (c == '-' && chars.peek().is_some_and(|n| !matches!(n, '>' | '-' | '.')));
        if !ok {
            break;
        }
        len += c.len_utf8();
    }
    (len > 0).then_some(len)
}

/// `%%(?!\{)[^\n]*` after `lead` characters.
fn comment(rest: &str, lead: usize) -> Option<usize> {
    let body = &rest[lead..];
    (body.starts_with("%%") && !body[2..].starts_with('{')).then(|| lead + line_len(body))
}

/// The flowchart grammar's trapezoid text: `\/(?!\])|\\(?!\])|[^…]+`
/// (agentflow, `percent`: `(?:[^…%]+|%(?!%))+`).
fn trap_text(rest: &str, percent: bool) -> Option<usize> {
    if let Some(after) = rest.strip_prefix(['/', '\\']) {
        return (!after.starts_with(']')).then_some(1);
    }
    let stop = |c| matches!(c, '\\' | '[' | ']' | '(' | ')' | '{' | '}' | '/');
    let len = if percent {
        lone_percent_run(rest, stop)
    } else {
        run(rest, |c| !stop(c))
    };
    (len > 0).then_some(len)
}

/// `(?:[^<stop>%]+|%(?!%))+`: the run of characters `stop` does not end,
/// where a `%` ends it only before another `%` (agentflow's text; Mermaid 13,
/// D463, where 12.4.1's `%(?!%)` compiled to a rule that never matched).
fn lone_percent_run(rest: &str, stop: impl Fn(char) -> bool) -> usize {
    let mut chars = rest.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if stop(c) || c == '%' && chars.peek().is_some_and(|&(_, n)| n == '%') {
            return at;
        }
    }
    rest.len()
}

type Lx<'a> = Lexer<'a, S>;

/// Rule `r` at `rest`: its match and action.
fn apply(r: R, lx: &mut Lx<'_>, rest: &str, first_graph: &mut bool) -> Rule<K> {
    let lit = |s: &str| rest.starts_with(s).then_some(s.len());
    let tok = |len: Option<usize>, k: K| len.map(|l| (l, Some(k)));
    let skip = |len: Option<usize>| len.map(|l| (l, None));
    let any = |len: usize| (len > 0).then_some(len);
    // `kw\s*SEP\s*`.
    let spaced = |kw: &str, sep: char| {
        let after = rest.strip_prefix(kw)?;
        let at = kw.len() + spaces_len(after);
        rest[at..].starts_with(sep).then(|| at + 1 + spaces_len(&rest[at + 1..]))
    };
    match r {
        R::AccTitle => pushed(lx, S::AccTitle, spaced("accTitle", ':'), Some(K::AccTitle)),
        R::AccDescr => pushed(lx, S::AccDescr, spaced("accDescr", ':'), Some(K::AccDescr)),
        R::AccDescrMultiline => pushed(lx, S::AccDescrMultiline, spaced("accDescr", '{'), None),
        R::AccTitleValue | R::AccDescrValue => {
            lx.pop();
            let k = if matches!(r, R::AccTitleValue) {
                K::AccTitleValue
            } else {
                K::AccDescrValue
            };
            Some((line_len(rest), Some(k)))
        }
        R::AccDescrMultilineEnd => popped(lx, lit("}"), None),
        R::AccDescrMultilineValue => Some((run(rest, |c| c != '}'), Some(K::AccDescrMultilineValue))),
        // First on its line, and the line opens a block (the body is
        // blanked: `graph::embed::extract`).
        R::Embed => {
            let line_start = lx.text[..lx.pos].rfind(['\n', '\r']).map_or(0, |i| i + 1);
            let first = lx.text[line_start..lx.pos].chars().all(|c| c == ' ' || c == '\t');
            let line = &rest[..rest.find(['\n', '\r']).unwrap_or(rest.len())];
            tok(
                (first && crate::diagrams::graph::embed::opener(line).is_some()).then_some("mermaid".len()),
                K::Embed,
            )
        }
        R::ShapeDataStart => pushed(lx, S::ShapeData, lit("@{"), Some(K::ShapeDataOpen)),
        R::ShapeDataStrStart => pushed(lx, S::ShapeDataStr, lit("\""), Some(K::ShapeData)),
        R::ShapeDataStrEnd => popped(lx, lit("\""), Some(K::ShapeData)),
        R::ShapeDataStrText => tok(any(run(rest, |c| c != '"')), K::ShapeDataStr),
        R::ShapeDataText => tok(any(run(rest, |c| !matches!(c, '}' | '^' | '"'))), K::ShapeData),
        R::ShapeDataEnd => popped(lx, lit("}"), None),
        R::Call => {
            let after = rest.strip_prefix("call")?;
            pushed(lx, S::Callbackname, any(spaces_len(after)).map(|n| 4 + n), None)
        }
        R::CallNoArgs => {
            let after = rest.strip_prefix('(')?;
            let ws = spaces_len(after);
            popped(lx, after[ws..].starts_with(')').then_some(ws + 2), None)
        }
        R::CallArgsStart => {
            let len = lit("(")?;
            lx.pop();
            lx.begin(S::Callbackargs);
            Some((len, None))
        }
        R::CallbackName => Some((run(rest, |c| c != '('), Some(K::CallbackName))),
        R::CallArgsEnd => popped(lx, lit(")"), None),
        R::CallbackArgs => Some((run(rest, |c| c != ')'), Some(K::CallbackArgs))),
        R::MdStrText => tok(any(run(rest, |c| c != '`' && c != '"')), K::MdStr),
        R::MdStrEnd => popped(lx, lit("`\""), None),
        R::MdStrStart => pushed(lx, S::MdString, lit("\"`"), None),
        R::StrText => tok(any(run(rest, |c| c != '"')), K::Str),
        R::StrEnd => popped(lx, lit("\""), None),
        R::StrStart => pushed(lx, S::String, lit("\""), None),
        R::Style => tok(keyword(rest, "style"), K::Style),
        R::Default => tok(keyword(rest, "default"), K::Default),
        R::LinkStyle => tok(keyword(rest, "linkStyle"), K::LinkStyle),
        R::Interpolate => tok(keyword(rest, "interpolate"), K::Interpolate),
        R::ClassDef => tok(keyword(rest, "classDef"), K::ClassDef),
        R::Class => tok(keyword(rest, "class"), K::Class),
        R::Href => {
            let after = rest.strip_prefix("href")?;
            tok(one(after, js_space).map(|n| 4 + n), K::Href)
        }
        R::Click => {
            let after = rest.strip_prefix("click")?;
            pushed(lx, S::Click, any(spaces_len(after)).map(|n| 5 + n), None)
        }
        R::ClickEnd => popped(lx, one(rest, js_space), None),
        R::ClickId => Some((run(rest, |c| !js_space(c)), Some(K::Click))),
        R::FlowchartElk | R::SwimlaneBeta | R::GraphKw | R::FlowchartKw | R::AgentflowBeta => {
            let kw = match r {
                R::FlowchartElk => "flowchart-elk",
                R::SwimlaneBeta => "swimlane-beta",
                R::GraphKw => "graph",
                R::FlowchartKw => "flowchart",
                _ => "agentflow-beta",
            };
            let len = keyword(rest, kw)?;
            // `yy.lex.firstGraph()`: only the first graph keyword reads a
            // direction.
            if std::mem::take(first_graph) {
                lx.begin(S::Dir);
            }
            Some((len, Some(K::Graph)))
        }
        // `"agentflow"(?=[\s;]|$)`: the header keyword the first time,
        // after that an ordinary word.
        R::Agentflow => {
            let after = rest.strip_prefix("agentflow")?;
            if !(after.is_empty() || after.starts_with(|c| js_space(c) || c == ';')) {
                return None;
            }
            if std::mem::take(first_graph) {
                lx.begin(S::Dir);
                return Some((9, Some(K::Graph)));
            }
            Some((9, Some(K::NodeString)))
        }
        // `swimlane(?=[\s;<>^]|$)`: the header keyword only as the first
        // graph keyword, after that node text (Mermaid 13, D946).
        R::Swimlane => {
            let after = rest.strip_prefix("swimlane")?;
            if !(after.is_empty() || after.starts_with(|c| js_space(c) || matches!(c, ';' | '<' | '>' | '^'))) || !*first_graph {
                return None;
            }
            *first_graph = false;
            lx.begin(S::Dir);
            Some((8, Some(K::Graph)))
        }
        R::Subgraph => tok(keyword(rest, "subgraph"), K::Subgraph),
        R::Flow => tok(keyword(rest, "flow"), K::Flow),
        R::Connector => tok(keyword(rest, "connector"), K::Connector),
        R::Global => tok(keyword(rest, "global").map(|n| n + run(&rest[n..], |c| c == ' ' || c == '\t')), K::Global),
        R::End => tok(keyword(rest, "end").map(|n| n + spaces_len(&rest[n..])), K::End),
        R::EndLine => tok(keyword(rest, "end").map(|n| n + run(&rest[n..], |c| c == ' ' || c == '\t')), K::End),
        R::TargetSelf => tok(keyword(rest, "_self"), K::LinkTarget),
        R::TargetBlank => tok(keyword(rest, "_blank"), K::LinkTarget),
        R::TargetParent => tok(keyword(rest, "_parent"), K::LinkTarget),
        R::TargetTop => tok(keyword(rest, "_top"), K::LinkTarget),
        R::NoDir => popped(lx, no_dir(rest), Some(K::NoDir)),
        R::DirLr => popped(lx, dir_value(rest, "LR", true), Some(K::Dir)),
        R::DirRl => popped(lx, dir_value(rest, "RL", true), Some(K::Dir)),
        R::DirTb => popped(lx, dir_value(rest, "TB", true), Some(K::Dir)),
        R::DirBt => popped(lx, dir_value(rest, "BT", true), Some(K::Dir)),
        R::DirTd => popped(lx, dir_value(rest, "TD", true), Some(K::Dir)),
        R::DirBr => popped(lx, dir_value(rest, "BR", true), Some(K::Dir)),
        R::DirLt => popped(lx, dir_value(rest, "<", false), Some(K::Dir)),
        R::DirGt => popped(lx, dir_value(rest, ">", false), Some(K::Dir)),
        R::DirCaret => popped(lx, dir_value(rest, "^", false), Some(K::Dir)),
        R::DirV => popped(lx, dir_value(rest, "v", true), Some(K::Dir)),
        R::DirectionTb => tok(direction(rest, "TB"), K::Direction("TB")),
        R::DirectionBt => tok(direction(rest, "BT"), K::Direction("BT")),
        R::DirectionRl => tok(direction(rest, "RL"), K::Direction("RL")),
        R::DirectionLr => tok(direction(rest, "LR"), K::Direction("LR")),
        R::DirectionTd => tok(direction(rest, "TD"), K::Direction("TD")),
        R::LinkId => tok(link_id(rest, true), K::LinkId),
        R::AfLinkId => tok(link_id(rest, false), K::LinkId),
        R::Num => tok(any(run(rest, |c| c.is_ascii_digit())), K::Num),
        R::Brkt => tok(lit("#"), K::Brkt),
        R::StyleSeparator => tok(lit(":::"), K::StyleSeparator),
        R::Colon => tok(lit(":"), K::Colon),
        R::Amp => tok(lit("&"), K::Amp),
        R::Semi => tok(lit(";"), K::Semi),
        R::Comma => tok(lit(","), K::Comma),
        R::Mult => tok(lit("*"), K::Mult),
        R::LinkEnd => popped(lx, link_end(rest, '-'), Some(K::Link)),
        R::LinkStart => pushed(lx, S::EdgeText, link_start(rest, "--"), Some(K::StartLink)),
        R::EdgeTextChar => {
            let c = rest.chars().next()?;
            let ok = c != '-' || !rest[1..].starts_with('-');
            tok(ok.then_some(c.len_utf8()), K::EdgeText)
        }
        R::ThickLinkEnd => popped(lx, link_end(rest, '='), Some(K::Link)),
        R::ThickLinkStart => pushed(lx, S::ThickEdgeText, link_start(rest, "=="), Some(K::StartLink)),
        R::ThickEdgeTextChar => tok(one(rest, |c| c != '='), K::EdgeText),
        R::DottedLinkEnd => popped(lx, dotted_link_end(rest), Some(K::Link)),
        R::DottedLinkStart => pushed(lx, S::DottedEdgeText, link_start(rest, "-."), Some(K::StartLink)),
        R::DottedEdgeTextChar => tok(one(rest, |c| c != '.'), K::EdgeText),
        R::InvisibleLink => tok(invisible_link(rest), K::Link),
        R::AfLinkEnd => popped(lx, af_link_end(rest), Some(K::Link)),
        R::AfLinkStart => {
            let lead = spaces_len(rest);
            let len = rest[lead..].strip_prefix("--").map(|after| lead + 2 + spaces_len(after));
            pushed(lx, S::EdgeText, len, Some(K::StartLink))
        }
        R::AfDottedLink => tok(af_dotted_link(rest), K::Link),
        R::InlineComment => skip(comment(rest, 0)),
        R::Comment => tok(comment(rest, run(rest, |c| c == ' ' || c == '\t')), K::Comment),
        R::EllipseEnd => {
            let ok = rest.starts_with(['-', '/', ')']) && rest[1..].starts_with(')');
            popped(lx, ok.then_some(2), Some(K::EllipseEnd))
        }
        R::EllipseChar => tok(one(rest, |c| !matches!(c, '(' | ')' | '[' | ']' | '{' | '}')), K::Text),
        R::EllipseStart => pushed(lx, S::EllipseText, lit("(-"), Some(K::EllipseStart)),
        R::StadiumEnd => popped(lx, lit("])"), Some(K::StadiumEnd)),
        R::StadiumStart => pushed(lx, S::Text, lit("(["), Some(K::StadiumStart)),
        R::SubroutineEnd => popped(lx, lit("]]"), Some(K::SubroutineEnd)),
        R::SubroutineStart => pushed(lx, S::Text, lit("[["), Some(K::SubroutineStart)),
        R::PropsStart => tok(lit("[|"), K::PropsStart),
        R::TagEnd => pushed(lx, S::Text, lit(">"), Some(K::TagEnd)),
        R::CylinderEnd => popped(lx, lit(")]"), Some(K::CylinderEnd)),
        R::CylinderStart => pushed(lx, S::Text, lit("[("), Some(K::CylinderStart)),
        R::DoubleCircleEnd => popped(lx, lit(")))"), Some(K::DoubleCircleEnd)),
        R::DoubleCircleStart => pushed(lx, S::Text, lit("((("), Some(K::DoubleCircleStart)),
        R::TrapEnd => {
            let ok = rest.starts_with(['\\', '(', '?', '=', ']']) && rest[1..].starts_with(']');
            popped(lx, ok.then_some(2), Some(K::TrapEnd))
        }
        R::InvTrapEnd => popped(lx, lit("/]"), Some(K::InvTrapEnd)),
        R::TrapText => tok(trap_text(rest, false), K::Text),
        R::AfTrapText => tok(trap_text(rest, true), K::Text),
        R::TrapStart => pushed(lx, S::TrapText, lit("[/"), Some(K::TrapStart)),
        R::InvTrapStart => pushed(lx, S::TrapText, lit("[\\"), Some(K::InvTrapStart)),
        R::TagStart => tok(lit("<"), K::TagStart),
        R::TagEndPlain => tok(lit(">"), K::TagEnd),
        R::Up => tok(lit("^"), K::Up),
        R::Sep => tok(lit("\\|"), K::Unknown),
        R::Down => tok(keyword(rest, "v"), K::Down),
        R::NodeString => tok(node_string(rest), K::NodeString),
        R::Minus => tok(lit("-"), K::Minus),
        R::Unicode => tok(one(rest, crate::parse::letters::letter), K::UnicodeText),
        R::PipeEnd => popped(lx, lit("|"), Some(K::Pipe)),
        R::PipeStart => pushed(lx, S::Text, lit("|"), Some(K::Pipe)),
        R::Pe => popped(lx, lit(")"), Some(K::Pe)),
        R::Ps => pushed(lx, S::Text, lit("("), Some(K::Ps)),
        R::Sqe => popped(lx, lit("]"), Some(K::Sqe)),
        R::Sqs => pushed(lx, S::Text, lit("["), Some(K::Sqs)),
        R::DiamondStop => popped(lx, lit("}"), Some(K::DiamondStop)),
        R::DiamondStart => pushed(lx, S::Text, lit("{"), Some(K::DiamondStart)),
        R::TextRun => tok(any(run(rest, |c| !matches!(c, '[' | ']' | '(' | ')' | '{' | '}' | '|' | '"'))), K::Text),
        R::AfTextRun => tok(
            any(lone_percent_run(rest, |c| matches!(c, '[' | ']' | '(' | ')' | '{' | '}' | '|' | '"'))),
            K::Text,
        ),
        R::Quote => tok(lit("\""), K::Unknown),
        R::Newline => tok(any(newlines(rest)), K::Newline),
        R::Space => tok(any(blanks(rest)), K::Space),
        R::AfSpace => tok(one(rest, js_space), K::Space),
        R::Eof => rest.is_empty().then_some((0, Some(K::Eof))),
    }
}

/// A rule whose action begins start condition `state`.
fn pushed(lx: &mut Lx<'_>, state: S, len: Option<usize>, k: Option<K>) -> Rule<K> {
    let len = len?;
    lx.begin(state);
    Some((len, k))
}

/// A rule whose action pops the start condition.
fn popped(lx: &mut Lx<'_>, len: Option<usize>, k: Option<K>) -> Rule<K> {
    let len = len?;
    lx.pop();
    Some((len, k))
}

// Each start condition's rules in the grammar's order (generated from the
// jison tables).
const FLOW_INITIAL: &[R] = &[
    R::AccTitle,
    R::AccDescr,
    R::AccDescrMultiline,
    R::Embed,
    R::ShapeDataStart,
    R::Call,
    R::MdStrStart,
    R::StrStart,
    R::Style,
    R::Default,
    R::LinkStyle,
    R::Interpolate,
    R::ClassDef,
    R::Class,
    R::Href,
    R::Click,
    R::FlowchartElk,
    R::SwimlaneBeta,
    R::Swimlane,
    R::GraphKw,
    R::FlowchartKw,
    R::Subgraph,
    R::End,
    R::TargetSelf,
    R::TargetBlank,
    R::TargetParent,
    R::TargetTop,
    R::DirectionTb,
    R::DirectionBt,
    R::DirectionRl,
    R::DirectionLr,
    R::DirectionTd,
    R::LinkId,
    R::Num,
    R::Brkt,
    R::StyleSeparator,
    R::Colon,
    R::Amp,
    R::Semi,
    R::Comma,
    R::Mult,
    R::LinkEnd,
    R::LinkStart,
    R::ThickLinkEnd,
    R::ThickLinkStart,
    R::DottedLinkEnd,
    R::DottedLinkStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::PropsStart,
    R::TagEnd,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::TagStart,
    R::TagEndPlain,
    R::Up,
    R::Sep,
    R::Down,
    R::Mult,
    R::Brkt,
    R::Amp,
    R::NodeString,
    R::Minus,
    R::Unicode,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
    R::Quote,
    R::Newline,
    R::Space,
    R::Eof,
];
const FLOW_ACC_TITLE: &[R] = &[
    R::AccTitleValue,
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_ACC_DESCR: &[R] = &[
    R::AccDescrValue,
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_ACC_DESCR_MULTILINE: &[R] = &[
    R::AccDescrMultilineEnd,
    R::AccDescrMultilineValue,
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_SHAPEDATA: &[R] = &[
    R::ShapeDataStrStart,
    R::ShapeDataText,
    R::ShapeDataEnd,
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_SHAPEDATASTR: &[R] = &[
    R::ShapeDataStrEnd,
    R::ShapeDataStrText,
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_CALLBACKNAME: &[R] = &[
    R::CallNoArgs,
    R::CallArgsStart,
    R::CallbackName,
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_CALLBACKARGS: &[R] = &[
    R::CallArgsEnd,
    R::CallbackArgs,
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_MD_STRING: &[R] = &[
    R::MdStrText,
    R::MdStrEnd,
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_STRING: &[R] = &[
    R::MdStrStart,
    R::StrText,
    R::StrEnd,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_CLICK: &[R] = &[
    R::MdStrStart,
    R::StrStart,
    R::ClickEnd,
    R::ClickId,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_DIR: &[R] = &[
    R::MdStrStart,
    R::StrStart,
    R::NoDir,
    R::DirLr,
    R::DirRl,
    R::DirTb,
    R::DirBt,
    R::DirTd,
    R::DirBr,
    R::DirLt,
    R::DirGt,
    R::DirCaret,
    R::DirV,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_EDGETEXT: &[R] = &[
    R::MdStrStart,
    R::StrStart,
    R::LinkEnd,
    R::EdgeTextChar,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_THICKEDGETEXT: &[R] = &[
    R::MdStrStart,
    R::StrStart,
    R::ThickLinkEnd,
    R::ThickEdgeTextChar,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_DOTTEDEDGETEXT: &[R] = &[
    R::MdStrStart,
    R::StrStart,
    R::DottedLinkEnd,
    R::DottedEdgeTextChar,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_ELLIPSETEXT: &[R] = &[
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseEnd,
    R::EllipseChar,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];
const FLOW_TEXT: &[R] = &[
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumEnd,
    R::StadiumStart,
    R::SubroutineEnd,
    R::SubroutineStart,
    R::CylinderEnd,
    R::CylinderStart,
    R::DoubleCircleEnd,
    R::DoubleCircleStart,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeEnd,
    R::PipeStart,
    R::Pe,
    R::Ps,
    R::Sqe,
    R::Sqs,
    R::DiamondStop,
    R::DiamondStart,
    R::TextRun,
];
const FLOW_TRAPTEXT: &[R] = &[
    R::MdStrStart,
    R::StrStart,
    R::InvisibleLink,
    R::EllipseStart,
    R::StadiumStart,
    R::SubroutineStart,
    R::CylinderStart,
    R::DoubleCircleStart,
    R::TrapEnd,
    R::InvTrapEnd,
    R::TrapText,
    R::TrapStart,
    R::InvTrapStart,
    R::PipeStart,
    R::Ps,
    R::Sqs,
    R::DiamondStart,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every rule of either dialect.
    fn all_rules() -> Vec<R> {
        let mut rules: Vec<R> = vec![];
        for dialect in [Dialect::Flowchart, Dialect::Agentflow] {
            for state in STATES {
                for &r in state_rules(dialect, state) {
                    if !rules.contains(&r) {
                        rules.push(r);
                    }
                }
            }
        }
        rules
    }

    /// A rule does not match where `first` says it cannot begin: at each
    /// ASCII byte and some characters beyond it it leaves out, before
    /// texts that would complete any of the rules.
    #[test]
    fn rules_begin_only_as_first_says() {
        let tails = [
            "",
            "a",
            "-->b",
            "--",
            "->",
            "==>",
            ".->",
            "~~~",
            "]",
            ")",
            "}",
            "|",
            "\"",
            "`\"",
            "%% c",
            "x",
            " LR",
            "direction TB",
            "@{",
            "ccTitle: t",
            "lass a",
            "nd",
            "raph TD",
            "/]",
            "\n",
        ];
        let beyond = ['é', '\u{a0}', '\u{3000}', '中', '\u{2028}'];
        let mut checked = 0;
        for r in all_rules() {
            let lead = (0..0x80u8).filter(|&b| !may_begin(r, b)).map(char::from);
            let lead = lead.chain(beyond.into_iter().filter(|_| !may_begin(r, 0x80)));
            for c in lead {
                for tail in tails {
                    let text = format!("{c}{tail}");
                    let mut lx = Lx::new(&text);
                    let matched = apply(r, &mut lx, &text, &mut true);
                    assert!(matched.is_none(), "{r:?} matched {text:?} ({matched:?})");
                    checked += 1;
                }
            }
        }
        assert!(checked > 100_000, "{checked}");
    }

    /// A rule does not match after white space where `follows_spaces`
    /// says it cannot: at each white space run, before each ASCII byte and
    /// some characters beyond it it leaves out (and the end of the input),
    /// then texts that would complete any of the rules.
    #[test]
    fn rules_follow_white_space_only_as_follows_spaces_says() {
        let tails = ["", "a", "-->b", "--", "->", "==>", ".->", "~~~", "LR", "TD", "]", "\n", " "];
        let spaces = [" ", "\t", "\n", "\r\n", "\u{a0}", "  \n\t", "\u{3000} "];
        let beyond = ["é", "\u{2028}", "中"];
        let mut checked = 0;
        for r in all_rules() {
            let next = (0..0x80u8).filter(|&b| !follows_spaces(r, Some(b))).map(|b| char::from(b).to_string());
            let next = next.chain(beyond.into_iter().filter(|_| !follows_spaces(r, Some(0x80))).map(str::to_owned));
            let next: Vec<String> = next.collect();
            for space in spaces {
                if !follows_spaces(r, None) {
                    let mut lx = Lx::new(space);
                    assert!(apply(r, &mut lx, space, &mut true).is_none(), "{r:?} matched {space:?}");
                }
                for c in &next {
                    // `c` must be what follows the white space.
                    if spaces_len(c) > 0 {
                        continue;
                    }
                    for tail in tails {
                        let text = format!("{space}{c}{tail}");
                        let mut lx = Lx::new(&text);
                        let matched = apply(r, &mut lx, &text, &mut true);
                        assert!(matched.is_none(), "{r:?} matched {text:?} ({matched:?})");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 10_000, "{checked}");
    }

    /// The candidates lex as every rule does: random texts of the
    /// grammars' characters and words, in both dialects.
    #[test]
    fn candidates_keep_the_tokens() {
        let pieces = [
            "flowchart LR\n",
            "graph TD\n",
            "agentflow\n",
            "A",
            "b1",
            " ",
            "\t",
            "\n",
            "\r\n",
            "-->",
            "---",
            "-.->",
            "==>",
            "--x",
            "o--o",
            "<-->",
            "~~~",
            "--",
            "==",
            "-.",
            "|",
            "[",
            "]",
            "(",
            ")",
            "{",
            "}",
            "((",
            "))",
            "[[",
            "]]",
            "[(",
            ")]",
            "([",
            "])",
            "[/",
            "/]",
            "[\\",
            "\\]",
            ">",
            "<",
            "^",
            "v",
            "\"",
            "`",
            "\"`",
            "`\"",
            ":::",
            ":",
            ";",
            ",",
            "&",
            "*",
            "#",
            "%%",
            "%% c\n",
            "@{",
            "@",
            "e1@",
            "subgraph ",
            "end",
            "style ",
            "classDef ",
            "class ",
            "click ",
            "call ",
            "href ",
            "linkStyle ",
            "default",
            "interpolate",
            "direction TB\n",
            "accTitle: t\n",
            "accDescr { d }",
            "_blank",
            "1",
            "é",
            "中",
            "\u{a0}",
            "\u{3000}",
            "flow ",
            "connector ",
            "global ",
        ];
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        type Key<'a> = (Vec<(K, &'a str, usize)>, Option<usize>);
        fn key<'a>((tokens, error): (Vec<Token<'a, K>>, Option<usize>)) -> Key<'a> {
            (tokens.into_iter().map(|t| (t.kind, t.text, t.at)).collect(), error)
        }
        for _ in 0..4000 {
            let len = 1 + next(24);
            let text: String = (0..len).map(|_| pieces[next(pieces.len())]).collect();
            for dialect in [Dialect::Flowchart, Dialect::Agentflow] {
                assert_eq!(key(tokens(&text, dialect)), key(tokens_trying_directions(&text, dialect)), "{text:?}");
            }
        }
    }
}

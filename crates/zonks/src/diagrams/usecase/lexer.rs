//! `usecaseLexer` (`usecase.tokens.ts`): a Chevrotain lexer. Patterns are
//! tried in their declared order and the first match wins, except that a
//! `longer_alt` takes over when it matches more.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    MarkdownString,
    UnclosedMarkdownString,
    Comment,
    NewLine,
    AccDescrBlock,
    AccTitleLine,
    AccDescrLine,
    JsonDeclarationStart,
    Usecase,
    Actor,
    SystemBoundary,
    End,
    Direction,
    Td,
    Tb,
    Bt,
    Lr,
    Rl,
    Note,
    For,
    Json,
    ClassDef,
    Class,
    Style,
    Include,
    Extend,
    True,
    False,
    Generalization,
    DependencyArrow,
    StereotypeStart,
    ClassSeparator,
    ForwardSolid,
    BackwardSolid,
    ForwardCircle,
    BackwardCircle,
    ForwardCross,
    BackwardCross,
    MarkerlessSolid,
    MetadataStart,
    At,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    LeftParen,
    RightParen,
    Comma,
    Colon,
    HashColor,
    PlainString,
    CssIdentifier,
    Identifier,
    Number,
    CssEscapedComma,
    Dash,
    Dot,
    Percent,
    CssPunctuation,
    LabelPunctuation,
    LabelSymbol,
    JsonObjectLiteral,
    UnclosedJsonObjectLiteral,
    StereotypeEnd,
    StereotypeText,
    UnclosedStereotypeText,
    Eof,
}

impl Kind {
    /// The token type's `name`.
    pub(crate) fn name(self) -> &'static str {
        use Kind::*;
        match self {
            MarkdownString => "MARKDOWN_STRING",
            UnclosedMarkdownString => "UNCLOSED_MARKDOWN_STRING",
            Comment => "COMMENT",
            NewLine => "NEWLINE",
            AccDescrBlock => "ACC_DESCR_BLOCK",
            AccTitleLine => "ACC_TITLE_LINE",
            AccDescrLine => "ACC_DESCR_LINE",
            JsonDeclarationStart => "JSON_DECLARATION_START",
            Usecase => "USECASE",
            Actor => "ACTOR",
            SystemBoundary => "SYSTEM_BOUNDARY",
            End => "END",
            Direction => "DIRECTION",
            Td => "TD",
            Tb => "TB",
            Bt => "BT",
            Lr => "LR",
            Rl => "RL",
            Note => "NOTE",
            For => "FOR",
            Json => "JSON",
            ClassDef => "CLASS_DEF",
            Class => "CLASS",
            Style => "STYLE",
            Include => "INCLUDE",
            Extend => "EXTEND",
            True => "TRUE",
            False => "FALSE",
            Generalization => "GENERALIZATION",
            DependencyArrow => "DEPENDENCY_ARROW",
            StereotypeStart => "STEREOTYPE_START",
            ClassSeparator => "CLASS_SEPARATOR",
            ForwardSolid => "FORWARD_SOLID",
            BackwardSolid => "BACKWARD_SOLID",
            ForwardCircle => "FORWARD_CIRCLE",
            BackwardCircle => "BACKWARD_CIRCLE",
            ForwardCross => "FORWARD_CROSS",
            BackwardCross => "BACKWARD_CROSS",
            MarkerlessSolid => "MARKERLESS_SOLID",
            MetadataStart => "METADATA_START",
            At => "AT",
            LeftBrace => "LBRACE",
            RightBrace => "RBRACE",
            LeftBracket => "LBRACKET",
            RightBracket => "RBRACKET",
            LeftParen => "LPAREN",
            RightParen => "RPAREN",
            Comma => "COMMA",
            Colon => "COLON",
            HashColor => "HASH_COLOR",
            PlainString => "PLAIN_STRING",
            CssIdentifier => "CSS_IDENTIFIER",
            Identifier => "IDENTIFIER",
            Number => "NUMBER",
            CssEscapedComma => "CSS_ESCAPED_COMMA",
            Dash => "DASH",
            Dot => "DOT",
            Percent => "PERCENT",
            CssPunctuation => "CSS_PUNCTUATION",
            LabelPunctuation => "LABEL_PUNCTUATION",
            LabelSymbol => "LABEL_SYMBOL",
            JsonObjectLiteral => "JSON_OBJECT_LITERAL",
            UnclosedJsonObjectLiteral => "UNCLOSED_JSON_OBJECT_LITERAL",
            StereotypeEnd => "STEREOTYPE_END",
            StereotypeText => "STEREOTYPE_TEXT",
            UnclosedStereotypeText => "UNCLOSED_STEREOTYPE_TEXT",
            Eof => "EOF",
        }
    }

    /// The `WORD` category: identifiers and keywords.
    pub(crate) fn is_word(self) -> bool {
        use Kind::*;
        matches!(
            self,
            Identifier
                | Usecase
                | Actor
                | SystemBoundary
                | End
                | Direction
                | Td
                | Tb
                | Bt
                | Lr
                | Rl
                | Note
                | For
                | Json
                | ClassDef
                | Class
                | Style
                | Include
                | Extend
                | True
                | False
        )
    }

    /// The `LABEL_TEXT` category.
    pub(crate) fn is_label_text(self) -> bool {
        use Kind::*;
        self.is_word()
            || matches!(
                self,
                Number
                    | At
                    | Comma
                    | Colon
                    | HashColor
                    | CssIdentifier
                    | CssEscapedComma
                    | Dash
                    | Dot
                    | Percent
                    | CssPunctuation
                    | LabelPunctuation
                    | LabelSymbol
            )
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    /// Byte offsets in the input; `None` for `EOF`.
    pub(crate) span: Option<(usize, usize)>,
}

impl Token {
    pub(crate) fn image<'a>(&self, text: &'a str) -> &'a str {
        self.span.map_or("", |(a, b)| &text[a..b])
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Default,
    JsonBody,
    Stereotype,
}

const DEFAULT: &[Kind] = {
    use Kind::*;
    &[
        // `HWS` (skipped) comes before these; see `skip_space`.
        MarkdownString,
        UnclosedMarkdownString,
        Comment,
        NewLine,
        AccDescrBlock,
        AccTitleLine,
        AccDescrLine,
        JsonDeclarationStart,
        Usecase,
        Actor,
        SystemBoundary,
        End,
        Direction,
        Td,
        Tb,
        Bt,
        Lr,
        Rl,
        Note,
        For,
        Json,
        ClassDef,
        Class,
        Style,
        Include,
        Extend,
        True,
        False,
        Generalization,
        DependencyArrow,
        StereotypeStart,
        ClassSeparator,
        ForwardSolid,
        BackwardSolid,
        ForwardCircle,
        BackwardCircle,
        ForwardCross,
        BackwardCross,
        MarkerlessSolid,
        MetadataStart,
        At,
        LeftBrace,
        RightBrace,
        LeftBracket,
        RightBracket,
        LeftParen,
        RightParen,
        Comma,
        Colon,
        HashColor,
        PlainString,
        CssIdentifier,
        Identifier,
        Number,
        CssEscapedComma,
        Dash,
        Dot,
        Percent,
        CssPunctuation,
        LabelPunctuation,
        LabelSymbol,
    ]
};
const JSON_BODY: &[Kind] = &[Kind::JsonObjectLiteral, Kind::UnclosedJsonObjectLiteral];
const STEREOTYPE: &[Kind] = &[Kind::StereotypeEnd, Kind::StereotypeText, Kind::UnclosedStereotypeText];

fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn words(s: &[u8], at: usize) -> usize {
    s[at..].iter().take_while(|b| word(**b)).count()
}

fn line_break(b: u8) -> bool {
    b == b'\n' || b == b'\r'
}

/// Only spaces and tabs between the line start and `at`.
fn indented_line_start(s: &[u8], at: usize) -> bool {
    s[..at].iter().rev().find(|b| !matches!(b, b' ' | b'\t')).is_none_or(|b| line_break(*b))
}

fn spaces(s: &[u8], at: usize) -> usize {
    s[at..].iter().take_while(|b| matches!(b, b' ' | b'\t')).count()
}

/// `/(?:\d+\.\d+|\d+|\.\d+)(?:[A-Za-z]+)?/`.
fn number(s: &[u8], at: usize) -> usize {
    let digits = |i: usize| s[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    let int = digits(at);
    let len = if int > 0 {
        if s.get(at + int) == Some(&b'.') && digits(at + int + 1) > 0 {
            int + 1 + digits(at + int + 1)
        } else {
            int
        }
    } else if s.get(at) == Some(&b'.') && digits(at + 1) > 0 {
        1 + digits(at + 1)
    } else {
        return 0;
    };
    len + s[at + len..].iter().take_while(|b| b.is_ascii_alphabetic()).count()
}

/// The length the pattern of `kind` matches at byte `at` (0: no match;
/// no pattern matches the empty string).
fn matches(kind: Kind, text: &str, at: usize) -> usize {
    use Kind::*;
    let s = text.as_bytes();
    let rest = &s[at..];
    let lit = |p: &[u8]| if rest.starts_with(p) { p.len() } else { 0 };
    let run = |c: u8, min: usize| {
        let n = rest.iter().take_while(|b| **b == c).count();
        if n >= min { n } else { 0 }
    };
    match kind {
        MarkdownString => {
            if !rest.starts_with(b"\"`") {
                return 0;
            }
            // Up to `text.length - 1`: the closing pair must fit.
            (at + 2..s.len().saturating_sub(1))
                .find(|&i| s[i] == b'`' && s[i + 1] == b'"')
                .map_or(0, |i| i + 2 - at)
        }
        UnclosedMarkdownString => {
            if rest.starts_with(b"\"`") {
                rest.len()
            } else {
                0
            }
        }
        Comment => {
            if !rest.starts_with(b"%%") || !indented_line_start(s, at) {
                return 0;
            }
            rest.iter().take_while(|b| !line_break(**b)).count()
        }
        NewLine => {
            if rest.starts_with(b"\r\n") {
                2
            } else {
                usize::from(rest.first().is_some_and(|b| line_break(*b)))
            }
        }
        AccDescrBlock => {
            if !indented_line_start(s, at) || !rest.starts_with(b"accDescr") {
                return 0;
            }
            let open = 8 + spaces(s, at + 8);
            if rest.get(open) != Some(&b'{') {
                return 0;
            }
            rest[open + 1..].iter().position(|b| *b == b'}').map_or(0, |i| open + 1 + i + 1)
        }
        AccTitleLine | AccDescrLine => {
            let key: &[u8] = if kind == AccTitleLine { b"accTitle" } else { b"accDescr" };
            if !indented_line_start(s, at) || !rest.starts_with(key) {
                return 0;
            }
            let colon = key.len() + spaces(s, at + key.len());
            if rest.get(colon) != Some(&b':') {
                return 0;
            }
            colon + 1 + rest[colon + 1..].iter().take_while(|b| !line_break(**b)).count()
        }
        JsonDeclarationStart => {
            // `/json[\t ]+\w+[\t ]*@[\t ]*(?={)/`
            if !rest.starts_with(b"json") {
                return 0;
            }
            let gap = spaces(s, at + 4);
            if gap == 0 {
                return 0;
            }
            let mut i = 4 + gap;
            let w = words(s, at + i);
            if w == 0 {
                return 0;
            }
            i += w;
            i += spaces(s, at + i);
            if rest.get(i) != Some(&b'@') {
                return 0;
            }
            i += 1;
            i += spaces(s, at + i);
            if rest.get(i) == Some(&b'{') { i } else { 0 }
        }
        Usecase => lit(b"usecase-beta"),
        Actor => lit(b"actor"),
        SystemBoundary => lit(b"systemBoundary"),
        End => lit(b"end"),
        Direction => lit(b"direction"),
        Td => lit(b"TD"),
        Tb => lit(b"TB"),
        Bt => lit(b"BT"),
        Lr => lit(b"LR"),
        Rl => lit(b"RL"),
        Note => lit(b"note"),
        For => lit(b"for"),
        Json => lit(b"json"),
        ClassDef => lit(b"classDef"),
        Class => lit(b"class"),
        Style => lit(b"style"),
        Include | Extend => {
            let key: &[u8] = if kind == Include { b"include" } else { b"extend" };
            if rest.len() >= key.len() && rest[..key.len()].eq_ignore_ascii_case(key) {
                key.len()
            } else {
                0
            }
        }
        True => lit(b"true"),
        False => lit(b"false"),
        Generalization => lit(b"--|>"),
        DependencyArrow => lit(b"..>"),
        StereotypeStart => lit(b"<<"),
        ClassSeparator => lit(b":::"),
        ForwardSolid => {
            let n = run(b'-', 2);
            if n > 0 && rest.get(n) == Some(&b'>') { n + 1 } else { 0 }
        }
        BackwardSolid => {
            if rest.first() == Some(&b'<') {
                let n = rest[1..].iter().take_while(|b| **b == b'-').count();
                if n >= 2 { n + 1 } else { 0 }
            } else {
                0
            }
        }
        ForwardCircle => lit(b"--o"),
        BackwardCircle => lit(b"o--"),
        ForwardCross => lit(b"--x"),
        BackwardCross => lit(b"x--"),
        MarkerlessSolid => run(b'-', 2),
        MetadataStart => lit(b"@{"),
        At => lit(b"@"),
        LeftBrace => lit(b"{"),
        RightBrace => lit(b"}"),
        LeftBracket => lit(b"["),
        RightBracket => lit(b"]"),
        LeftParen => lit(b"("),
        RightParen => lit(b")"),
        Comma => lit(b","),
        Colon => lit(b":"),
        HashColor => {
            if rest.first() == Some(&b'#') {
                let n = rest[1..].iter().take_while(|b| b.is_ascii_hexdigit()).count();
                if n > 0 { n + 1 } else { 0 }
            } else {
                0
            }
        }
        PlainString => {
            let Some(&q) = rest.first().filter(|q| matches!(q, b'"' | b'\'')) else {
                return 0;
            };
            rest[1..]
                .iter()
                .position(|b| *b == q || line_break(*b))
                .filter(|&i| rest[1 + i] == q)
                .map_or(0, |i| i + 2)
        }
        CssIdentifier => {
            // `/--[A-Z_a-z][\w-]*|[A-Z_a-z]\w*(?:-\w+)+/`
            let ident_start = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_');
            if rest.starts_with(b"--") && ident_start(rest.get(2)) {
                return 3 + rest[3..].iter().take_while(|b| word(**b) || **b == b'-').count();
            }
            if !ident_start(rest.first()) {
                return 0;
            }
            let mut i = words(s, at);
            let mut parts = 0;
            while rest.get(i) == Some(&b'-') {
                let w = words(s, at + i + 1);
                if w == 0 {
                    break;
                }
                i += 1 + w;
                parts += 1;
            }
            if parts > 0 { i } else { 0 }
        }
        Identifier => words(s, at),
        Number => number(s, at),
        CssEscapedComma => lit(b"\\,"),
        Dash => lit(b"-"),
        Dot => lit(b"."),
        Percent => lit(b"%"),
        CssPunctuation => usize::from(rest.first().is_some_and(|b| b"!#$&*+/=?^_|~".contains(b))),
        LabelPunctuation => usize::from(rest.first().is_some_and(|b| b";<>\\`".contains(b))),
        LabelSymbol => {
            // `/[^\t\n\r !-~]+/`: anything but tab, line breaks and
            // printable ASCII.
            rest.iter().take_while(|b| !matches!(b, b'\t' | b'\n' | b'\r' | b' '..=b'~')).count()
        }
        JsonObjectLiteral => {
            if rest.first() != Some(&b'{') {
                return 0;
            }
            let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
            for (i, &c) in rest.iter().enumerate() {
                if quoted {
                    if escaped {
                        escaped = false;
                    } else if c == b'\\' {
                        escaped = true;
                    } else if c == b'"' {
                        quoted = false;
                    }
                    continue;
                }
                if c == b'"' {
                    quoted = true;
                } else if c == b'{' {
                    depth += 1;
                } else if c == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        return i + 1;
                    }
                }
            }
            0
        }
        UnclosedJsonObjectLiteral => {
            if rest.first() == Some(&b'{') {
                rest.len()
            } else {
                0
            }
        }
        StereotypeEnd => lit(b">>"),
        StereotypeText => {
            let Some(end) = text[at..].find(">>") else {
                return 0;
            };
            let image = &text[at..at + end];
            if image.contains(['\n', '\r']) || image.trim_matches(crate::parse::js_space).is_empty() {
                0
            } else {
                end
            }
        }
        UnclosedStereotypeText => rest.iter().take_while(|b| !line_break(**b)).count(),
        Eof => 0,
    }
}

/// A keyword's `longer_alt` (`IDENTIFIER`), and `IDENTIFIER`'s (`NUMBER`).
fn longer_alt(kind: Kind) -> Option<Kind> {
    if kind == Kind::Identifier {
        Some(Kind::Number)
    } else if kind.is_word() {
        Some(Kind::Identifier)
    } else {
        None
    }
}

/// A lexing error: Chevrotain's message and location.
#[derive(Debug)]
pub(crate) struct LexError {
    pub(crate) message: String,
    /// The byte offset of a lexing error (`None`: unsupported input).
    pub(crate) offset: Option<usize>,
}

/// `usecaseLexer.tokenize(text)`; the first error, if any, as the
/// diagram's message.
pub(crate) fn tokenize(text: &str) -> Result<Vec<Token>, LexError> {
    let s = text.as_bytes();
    let mut modes = vec![Mode::Default];
    let mut tokens = vec![];
    let mut at = 0;
    while at < s.len() {
        let mode = *modes.last().unwrap();
        let patterns = match mode {
            Mode::Default => DEFAULT,
            Mode::JsonBody => JSON_BODY,
            Mode::Stereotype => STEREOTYPE,
        };
        if mode == Mode::Default {
            let n = spaces(s, at);
            if n > 0 {
                at += n;
                continue;
            }
        }
        let found = patterns.iter().find_map(|&k| {
            let n = matches(k, text, at);
            (n > 0).then_some((k, n))
        });
        let Some((mut kind, mut len)) = found else {
            // Drop characters until a pattern of the mode matches.
            let start = at;
            let mut end = at + text[at..].chars().next().map_or(1, char::len_utf8);
            while end < s.len() && !(mode == Mode::Default && spaces(s, end) > 0) && !patterns.iter().any(|&k| matches(k, text, end) > 0) {
                end += text[end..].chars().next().map_or(1, char::len_utf8);
            }
            let first = text[start..].chars().next().unwrap_or_default();
            return Err(LexError {
                message: format!(
                    "Error lexing usecase diagram: unexpected character ->{first}<-, skipped {} characters",
                    text[start..end].chars().count()
                ),
                offset: Some(start),
            });
        };
        if let Some(alt) = longer_alt(kind) {
            let n = matches(alt, text, at);
            if n > len {
                (kind, len) = (alt, n);
            }
        }
        tokens.push(Token {
            kind,
            span: Some((at, at + len)),
        });
        at += len;
        match kind {
            Kind::JsonDeclarationStart => modes.push(Mode::JsonBody),
            Kind::StereotypeStart => modes.push(Mode::Stereotype),
            Kind::JsonObjectLiteral | Kind::UnclosedJsonObjectLiteral | Kind::StereotypeEnd | Kind::UnclosedStereotypeText => {
                modes.pop();
            }
            _ => {}
        }
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests;

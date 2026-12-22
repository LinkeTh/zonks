//! The Wardley map grammar (`wardley.langium`):
//!
//! ```text
//! Wardley: NEWLINE* ("wardley-beta" | "wardley") (NEWLINE | TitleAndAccessibilities | Statement)*
//! Size: "size" "[" INT "," INT "]" EOL
//! Evolution: "evolution" Stage ("->" Stage)+ EOL
//! Stage: Name ("@" WARDLEY_NUMBER)? ("/" Name)?
//! Anchor | Accelerator | Deaccelerator: kw Name "[" WARDLEY_NUMBER "," WARDLEY_NUMBER "]" EOL
//! Component: "component" Name "[" WARDLEY_NUMBER "," WARDLEY_NUMBER "]" Label?
//!            ("(" STRATEGY ")")? ("inertia" | "(" "inertia" ")")? EOL
//! Label: "label" "[" "-"? INT "," "-"? INT "]"
//! Link: Name LINK_PORT? (LINK_ARROW | "->")? Name LINK_PORT? LINK_LABEL? EOL
//! Evolve: "evolve" Name WARDLEY_NUMBER EOL
//! Pipeline: "pipeline" Name "{" NEWLINE+ ("component" Name "[" WARDLEY_NUMBER "]" Label? EOL)+ "}" EOL
//! Note: "note" STRING "[" WARDLEY_NUMBER "," WARDLEY_NUMBER "]" EOL
//! Annotations: "annotations" "[" Coordinate "," Coordinate "]" EOL
//! Annotation: "annotation" INT "," "[" Coordinate "," Coordinate "]" STRING EOL
//! Name: STRING | ID | NAME_WITH_SPACES
//! ```
//!
//! The keywords are terminals matched before names, so they split words
//! that start with them (`notebook` is `note` and `book`), as in Mermaid.
//! Mermaid 13 also takes a bare `wardley` (no word character or `-` after
//! it) as the header before any other token (D946); later it is a name.
use crate::diagnostics::ParseFailure;
use crate::parse::common::{self, Statements};
use crate::parse::tokens::{Token, Tokens, unexpected};
use crate::parse::{convert_string, js_space, string_len};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Punct(char),
    Number,
    Arrow,
    LinkPort,
    LinkArrow,
    LinkLabel,
    Strategy,
    Keyword(&'static str),
    Name,
    Common(common::Kind),
    Int,
    String,
    Id,
    Newline,
}

/// The keyword terminals in the lexer's order.
const KEYWORDS: [&str; 14] = [
    "wardley-beta",
    "size",
    "evolution",
    "anchor",
    "component",
    "label",
    "inertia",
    "evolve",
    "pipeline",
    "note",
    "annotations",
    "annotation",
    "accelerator",
    "deaccelerator",
];

/// `[0-9]+`.
fn digits(rest: &str) -> usize {
    rest.bytes().take_while(u8::is_ascii_digit).count()
}

/// `WARDLEY_NUMBER`: `[0-9]+\.[0-9]+`.
fn wardley_number_len(rest: &str) -> Option<usize> {
    let int = digits(rest);
    if int == 0 || !rest[int..].starts_with('.') {
        return None;
    }
    let frac = digits(&rest[int + 1..]);
    (frac > 0).then_some(int + 1 + frac)
}

/// `INT`: `0|[1-9][0-9]*(?!\.)`.
fn int_len(rest: &str) -> Option<usize> {
    let n = digits(rest);
    if n == 0 {
        return None;
    }
    if rest.starts_with('0') {
        return Some(1);
    }
    // The longest run not followed by a `.` (a shorter one is followed by
    // a digit).
    if !rest[n..].starts_with('.') {
        Some(n)
    } else {
        (n >= 2).then_some(n - 1)
    }
}

/// `LINK_ARROW`: `-->|-\.->|>|\+'[^']*'<>|\+'[^']*'<|\+'[^']*'>`.
fn link_arrow_len(rest: &str) -> Option<usize> {
    if rest.starts_with("-->") {
        return Some(3);
    }
    if rest.starts_with("-.->") {
        return Some(4);
    }
    if rest.starts_with('>') {
        return Some(1);
    }
    let label = rest.strip_prefix("+'")?;
    let close = label.find('\'')?;
    let after = &label[close + 1..];
    let tail = if after.starts_with("<>") {
        2
    } else if after.starts_with(['<', '>']) {
        1
    } else {
        return None;
    };
    Some(2 + close + 1 + tail)
}

/// A `NAME_WITH_SPACES` word character: `[A-Za-z0-9_()&]|-(?!>)`.
fn name_char(rest: &str) -> bool {
    match rest.as_bytes().first() {
        Some(b'-') => !rest[1..].starts_with('>'),
        Some(&c) => c.is_ascii_alphanumeric() || matches!(c, b'_' | b'(' | b')' | b'&'),
        None => false,
    }
}

/// `NAME_WITH_SPACES`: `(?!title\s|accTitle|accDescr)[A-Za-z](?:word)*(?:[ \t]+[A-Za-z(](?:word)*)*`.
fn name_len(rest: &str) -> Option<usize> {
    if rest.strip_prefix("title").is_some_and(|r| r.chars().next().is_some_and(js_space))
        || rest.starts_with("accTitle")
        || rest.starts_with("accDescr")
        || !rest.as_bytes().first()?.is_ascii_alphabetic()
    {
        return None;
    }
    let word = |mut at: usize| {
        while name_char(&rest[at..]) {
            at += 1;
        }
        at
    };
    let mut end = word(1);
    loop {
        let blanks = rest[end..].len() - rest[end..].trim_start_matches([' ', '\t']).len();
        let next = rest.as_bytes()[end + blanks..].first();
        if blanks == 0 || !next.is_some_and(|c| c.is_ascii_alphabetic() || *c == b'(') {
            return Some(end);
        }
        end = word(end + blanks + 1);
    }
}

/// `ID`: `[\w]([-\w]*\w)?`.
fn id_len(rest: &str) -> usize {
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let b = rest.as_bytes();
    if !b.first().is_some_and(|&c| word(c)) {
        return 0;
    }
    let run = b.iter().take_while(|&&c| word(c) || c == b'-').count();
    (1..=run).rev().find(|&n| word(b[n - 1])).unwrap_or(1)
}

/// The tokens of the input, in the lexer's order (hidden ones dropped).
fn lex(input: &str) -> Result<Vec<Token<'_, Kind>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        let first = rest.chars().next().unwrap_or(' ');
        let (kind, len) = if "[,]@/()".contains(first) {
            (Kind::Punct(first), 1)
        } else if first == '-' {
            // `-` gives way to a longer `ARROW`, `LINK_ARROW` or (hidden)
            // `YAML`.
            if rest.starts_with("->") {
                (Kind::Arrow, 2)
            } else if let Some(len) = link_arrow_len(rest).filter(|&l| l > 1) {
                (Kind::LinkArrow, len)
            } else if rest.starts_with("---") && crate::parse::tokens::hidden_len(rest) > 1 {
                at += crate::parse::tokens::hidden_len(rest);
                continue;
            } else {
                (Kind::Punct('-'), 1)
            }
        } else if first == '{' || first == '}' {
            (Kind::Punct(first), 1)
        } else if let Some(len) = wardley_number_len(rest) {
            (Kind::Number, len)
        } else if let Some(len) = ["+<>", "+>", "+<"].iter().find(|p| rest.starts_with(**p)).map(|p| p.len()) {
            (Kind::LinkPort, len)
        } else if let Some(len) = link_arrow_len(rest) {
            (Kind::LinkArrow, len)
        } else if first == ';' && rest[1..].starts_with(|c| c != '\n' && c != '\r') {
            (Kind::LinkLabel, 1 + rest[1..].find(['\n', '\r']).unwrap_or(rest.len() - 1))
        } else if let Some(s) = ["build", "buy", "outsource", "market"].iter().find(|s| rest.starts_with(**s)) {
            (Kind::Strategy, s.len())
        } else if let Some(kw) = KEYWORDS.iter().find(|kw| rest.starts_with(**kw)) {
            (Kind::Keyword(kw), kw.len())
        } else if out.iter().all(|t: &Token<'_, Kind>| t.kind == Kind::Newline)
            && rest
                .strip_prefix("wardley")
                .is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        {
            (Kind::Keyword("wardley-beta"), 7)
        } else if let Some(len) = name_len(rest) {
            (Kind::Name, len)
        } else if first == ' ' || first == '\t' {
            at += rest.len() - rest.trim_start_matches([' ', '\t']).len();
            continue;
        } else if let Some((k, len)) = common::token(rest) {
            (Kind::Common(k), len)
        } else if let Some(len) = int_len(rest) {
            (Kind::Int, len)
        } else if let Some(len) = string_len(rest) {
            (Kind::String, len)
        } else if id_len(rest) > 0 {
            (Kind::Id, id_len(rest))
        } else if rest.starts_with('\n') {
            (Kind::Newline, 1)
        } else if rest.starts_with("\r\n") {
            (Kind::Newline, 2)
        } else {
            match crate::parse::tokens::hidden_len(rest) {
                0 => return Err(unexpected(input, at, "a Wardley map")),
                len => {
                    at += len;
                    continue;
                }
            }
        };
        out.push(Token {
            kind,
            text: &rest[..len],
            at,
        });
        at += len;
    }
    Ok(out)
}

/// `label [x, y]`'s offsets, signed.
#[derive(Clone, Copy, Debug)]
pub(super) struct Label {
    pub(super) x: f64,
    pub(super) y: f64,
}

/// A placed element (`Anchor`, `Note`): its name or text, visibility and
/// evolution.
#[derive(Debug)]
pub(super) struct Placed {
    pub(super) name: String,
    pub(super) visibility: f64,
    pub(super) evolution: f64,
}

/// `Component`.
#[derive(Debug)]
pub(super) struct Component {
    pub(super) name: String,
    pub(super) visibility: f64,
    pub(super) evolution: f64,
    pub(super) label: Option<Label>,
    pub(super) strategy: Option<String>,
    pub(super) inertia: bool,
}

/// `EvolutionStage`.
#[derive(Debug)]
pub(super) struct Stage {
    pub(super) name: String,
    pub(super) boundary: Option<f64>,
    pub(super) second_name: Option<String>,
}

/// `Link`.
#[derive(Debug)]
pub(super) struct Link {
    pub(super) from: String,
    pub(super) from_port: Option<String>,
    pub(super) arrow: Option<String>,
    pub(super) to: String,
    pub(super) to_port: Option<String>,
    pub(super) label: Option<String>,
}

/// A `PipelineComponent`.
#[derive(Debug)]
pub(super) struct PipelineComponent {
    pub(super) name: String,
    pub(super) evolution: f64,
    pub(super) label: Option<Label>,
}

/// `Pipeline`.
#[derive(Debug)]
pub(super) struct Pipeline {
    pub(super) parent: String,
    pub(super) components: Vec<PipelineComponent>,
}

/// `Annotation`.
#[derive(Debug)]
pub(super) struct Annotation {
    pub(super) number: f64,
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) text: String,
}

/// An `Accelerator` or `Deaccelerator`.
#[derive(Debug)]
pub(super) struct Marker {
    pub(super) name: String,
    pub(super) x: f64,
    pub(super) y: f64,
}

/// The parsed map.
#[derive(Debug, Default)]
pub(super) struct Ast {
    pub(super) common: Statements,
    /// `(width, height)`.
    pub(super) size: Option<(f64, f64)>,
    pub(super) evolution: Option<Vec<Stage>>,
    pub(super) anchors: Vec<Placed>,
    pub(super) components: Vec<Component>,
    pub(super) links: Vec<Link>,
    /// `(component, target)`.
    pub(super) evolves: Vec<(String, f64)>,
    pub(super) pipelines: Vec<Pipeline>,
    pub(super) notes: Vec<Placed>,
    /// `annotations [x, y]` boxes.
    pub(super) annotations: Vec<(f64, f64)>,
    pub(super) annotation: Vec<Annotation>,
    pub(super) accelerators: Vec<Marker>,
    pub(super) deaccelerators: Vec<Marker>,
}

type P<'a> = Tokens<'a, Kind>;

fn number(p: &mut P<'_>, kind: Kind, what: &str) -> Result<f64, ParseFailure> {
    let t = p.expect(kind, what)?;
    t.text
        .parse()
        .map_err(|_| crate::parse::failure_at(t.at, format!("invalid number {}", t.text)))
}

fn punct(p: &mut P<'_>, c: char) -> Result<(), ParseFailure> {
    p.expect(Kind::Punct(c), &format!("`{c}`")).map(|_| ())
}

fn keyword(p: &mut P<'_>, kw: &'static str) -> bool {
    p.eat(Kind::Keyword(kw)).is_some()
}

/// `(STRING | ID | NAME_WITH_SPACES)`.
fn name(p: &mut P<'_>) -> Result<String, ParseFailure> {
    match p.peek() {
        Some(Kind::String) => Ok(convert_string(p.bump().text)),
        Some(Kind::Id | Kind::Name) => Ok(p.bump().text.to_owned()),
        _ => Err(p.expected("a name")),
    }
}

/// `EOL`: `NEWLINE+ | EOF`.
fn eol(p: &mut P<'_>) -> Result<(), ParseFailure> {
    if p.at_end() || p.skip(Kind::Newline) > 0 {
        Ok(())
    } else {
        Err(p.expected("a line break"))
    }
}

/// `"[" a "," b "]"` of two `WARDLEY_NUMBER`s.
fn pair(p: &mut P<'_>) -> Result<(f64, f64), ParseFailure> {
    punct(p, '[')?;
    let a = number(p, Kind::Number, "a decimal number")?;
    punct(p, ',')?;
    let b = number(p, Kind::Number, "a decimal number")?;
    punct(p, ']')?;
    Ok((a, b))
}

/// `CoordinateValue`: `WARDLEY_NUMBER | INT`.
fn coordinate(p: &mut P<'_>) -> Result<f64, ParseFailure> {
    match p.peek() {
        Some(Kind::Number) => number(p, Kind::Number, "a number"),
        _ => number(p, Kind::Int, "a number"),
    }
}

/// `Label?`.
fn label(p: &mut P<'_>) -> Result<Option<Label>, ParseFailure> {
    if !keyword(p, "label") {
        return Ok(None);
    }
    punct(p, '[')?;
    let sign = |p: &mut P<'_>| {
        if p.eat(Kind::Punct('-')).is_some() { -1.0 } else { 1.0 }
    };
    let sx = sign(p);
    let x = sx * number(p, Kind::Int, "an integer")?;
    punct(p, ',')?;
    let sy = sign(p);
    let y = sy * number(p, Kind::Int, "an integer")?;
    punct(p, ']')?;
    Ok(Some(Label { x, y }))
}

fn stage(p: &mut P<'_>) -> Result<Stage, ParseFailure> {
    let name = name(p)?;
    let boundary = match p.eat(Kind::Punct('@')) {
        Some(_) => Some(number(p, Kind::Number, "a decimal number")?),
        None => None,
    };
    let second_name = match p.eat(Kind::Punct('/')) {
        Some(_) => Some(self::name(p)?),
        None => None,
    };
    Ok(Stage { name, boundary, second_name })
}

fn component(p: &mut P<'_>) -> Result<Component, ParseFailure> {
    let name = name(p)?;
    let (visibility, evolution) = pair(p)?;
    let label = label(p)?;
    let mut strategy = None;
    if p.is(Kind::Punct('(')) && p.nth(1) == Some(Kind::Strategy) {
        p.bump();
        strategy = Some(p.bump().text.to_owned());
        punct(p, ')')?;
    }
    let inertia = if keyword(p, "inertia") {
        true
    } else if p.is(Kind::Punct('(')) {
        p.bump();
        if !keyword(p, "inertia") {
            return Err(p.expected("`inertia`"));
        }
        punct(p, ')')?;
        true
    } else {
        false
    };
    eol(p)?;
    Ok(Component {
        name,
        visibility,
        evolution,
        label,
        strategy,
        inertia,
    })
}

fn pipeline(p: &mut P<'_>) -> Result<Pipeline, ParseFailure> {
    let parent = name(p)?;
    punct(p, '{')?;
    if p.skip(Kind::Newline) == 0 {
        return Err(p.expected("a line break"));
    }
    let mut components = vec![];
    while keyword(p, "component") {
        let name = name(p)?;
        punct(p, '[')?;
        let evolution = number(p, Kind::Number, "a decimal number")?;
        punct(p, ']')?;
        let label = label(p)?;
        eol(p)?;
        components.push(PipelineComponent { name, evolution, label });
    }
    if components.is_empty() {
        return Err(p.expected("`component`"));
    }
    punct(p, '}')?;
    eol(p)?;
    Ok(Pipeline { parent, components })
}

fn link(p: &mut P<'_>) -> Result<Link, ParseFailure> {
    let from = name(p)?;
    let from_port = p.eat(Kind::LinkPort).map(|t| t.text.to_owned());
    let arrow = match p.peek() {
        Some(Kind::LinkArrow | Kind::Arrow) => Some(p.bump().text.to_owned()),
        _ => None,
    };
    let to = name(p)?;
    let to_port = p.eat(Kind::LinkPort).map(|t| t.text.to_owned());
    // `LINK_LABEL`: the leading `;` dropped, trimmed.
    let label = p.eat(Kind::LinkLabel).map(|t| t.text[1..].trim_matches(js_space).to_owned());
    eol(p)?;
    Ok(Link {
        from,
        from_port,
        arrow,
        to,
        to_port,
        label,
    })
}

fn marker(p: &mut P<'_>) -> Result<Marker, ParseFailure> {
    let name = name(p)?;
    let (x, y) = pair(p)?;
    eol(p)?;
    Ok(Marker { name, x, y })
}

/// Parses the parser input.
pub(super) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut p = Tokens::new(lex(input)?, input);
    let mut ast = Ast::default();
    p.skip(Kind::Newline);
    if !keyword(&mut p, "wardley-beta") {
        return Err(p.expected("`wardley` or `wardley-beta`"));
    }
    while let Some(kind) = p.peek() {
        match kind {
            Kind::Newline => {
                p.bump();
            }
            Kind::Common(k) => {
                let text = p.bump().text;
                ast.common.set(k, common::value(k, text));
                eol(&mut p)?;
            }
            Kind::Keyword("size") => {
                p.bump();
                punct(&mut p, '[')?;
                let w = number(&mut p, Kind::Int, "an integer")?;
                punct(&mut p, ',')?;
                let h = number(&mut p, Kind::Int, "an integer")?;
                punct(&mut p, ']')?;
                eol(&mut p)?;
                ast.size = Some((w, h));
            }
            Kind::Keyword("evolution") => {
                p.bump();
                let mut stages = vec![stage(&mut p)?];
                while p.eat(Kind::Arrow).is_some() {
                    stages.push(stage(&mut p)?);
                }
                if stages.len() < 2 {
                    return Err(p.expected("`->` and another stage"));
                }
                eol(&mut p)?;
                ast.evolution = Some(stages);
            }
            Kind::Keyword("anchor") => {
                p.bump();
                let name = name(&mut p)?;
                let (visibility, evolution) = pair(&mut p)?;
                eol(&mut p)?;
                ast.anchors.push(Placed { name, visibility, evolution });
            }
            Kind::Keyword("component") => {
                p.bump();
                ast.components.push(component(&mut p)?);
            }
            Kind::Keyword("evolve") => {
                p.bump();
                let name = name(&mut p)?;
                let target = number(&mut p, Kind::Number, "a decimal number")?;
                eol(&mut p)?;
                ast.evolves.push((name, target));
            }
            Kind::Keyword("pipeline") => {
                p.bump();
                ast.pipelines.push(pipeline(&mut p)?);
            }
            Kind::Keyword("note") => {
                p.bump();
                let text = convert_string(p.expect(Kind::String, "a quoted note")?.text);
                let (visibility, evolution) = pair(&mut p)?;
                eol(&mut p)?;
                ast.notes.push(Placed {
                    name: text,
                    visibility,
                    evolution,
                });
            }
            Kind::Keyword("annotations") => {
                p.bump();
                punct(&mut p, '[')?;
                let x = coordinate(&mut p)?;
                punct(&mut p, ',')?;
                let y = coordinate(&mut p)?;
                punct(&mut p, ']')?;
                eol(&mut p)?;
                ast.annotations.push((x, y));
            }
            Kind::Keyword("annotation") => {
                p.bump();
                let number = number(&mut p, Kind::Int, "an integer")?;
                punct(&mut p, ',')?;
                punct(&mut p, '[')?;
                let x = coordinate(&mut p)?;
                punct(&mut p, ',')?;
                let y = coordinate(&mut p)?;
                punct(&mut p, ']')?;
                let text = convert_string(p.expect(Kind::String, "a quoted text")?.text);
                eol(&mut p)?;
                ast.annotation.push(Annotation { number, x, y, text });
            }
            Kind::Keyword("accelerator") => {
                p.bump();
                ast.accelerators.push(marker(&mut p)?);
            }
            Kind::Keyword("deaccelerator") => {
                p.bump();
                ast.deaccelerators.push(marker(&mut p)?);
            }
            Kind::String | Kind::Id | Kind::Name => ast.links.push(link(&mut p)?),
            _ => return Err(p.expected("a statement")),
        }
    }
    Ok(ast)
}

#[cfg(test)]
mod tests;

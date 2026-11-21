//! The event modeling grammar (`eventmodeling.langium`) and `db.setAst`:
//!
//! ```text
//! EventModel: "eventmodeling" (title | accTitle | accDescr | EmModelEntity | EmFrame
//!             | EmDataEntity | EmNoteEntity | EmGwt)*
//! EmFrame: ("tf" | "timeframe" | "rf" | "resetframe") name=EM_FID modelEntityType=EmModelEntityType
//!          entityIdentifier=QualifiedName ("->>" sourceFrames+=EM_FID)*
//!          ("[[" dataReference=EM_ID "]]")? (("`" dataType=EmDataType "`")? dataInlineValue=EM_DATA_INLINE)?
//! EmModelEntity: "entity" name=QualifiedName
//! EmDataEntity: "data" name=EM_ID ("`" dataType=EmDataType "`")? dataBlockValue=EM_DATA_BLOCK
//! EmNoteEntity: "note" sourceFrame=EM_FID ("`" dataType=EmDataType "`")? dataBlockValue=EM_DATA_BLOCK
//! EmGwt: "gwt" sourceFrame=EM_FID "given" EmGwtStatement+ ("when" EmGwtStatement+)? "then" EmGwtStatement+
//! EmGwtStatement: EmModelEntityType entityIdentifier=EM_ID
//! QualifiedName: EM_ID ("." EM_ID)*
//! ```
//!
//! White space (`\s+`) is hidden and tried after `EM_ID`. In Mermaid that
//! leaves the common statements (`title`, `accTitle`, `accDescr`) lexing
//! only where blanks before them follow another token on their line
//! (`eventmodeling title X`, `tf 01 ui A title X`; `entity title` fails),
//! so a title on its own line fails; here they also lex at the start of
//! their line, before anything else. Keywords give way to a longer `EM_ID`.
use crate::diagnostics::ParseFailure;
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::tokens::{Token, Tokens, unexpected};
use crate::parse::{js_space, keyword_end};
use anyhow::{Result, bail};
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Header,
    /// A keyword (`tf`, `ui`, `->>`, …).
    Keyword(&'static str),
    Id,
    Fid,
    DataInline,
    DataBlock,
    Common(common::Kind),
}

/// The keywords in the lexer's order (longest first).
const KEYWORDS: [&str; 33] = [
    "resetframe",
    "readmodel",
    "processor",
    "timeframe",
    "command",
    "entity",
    "event",
    "jsobj",
    "figma",
    "given",
    "json",
    "salt",
    "html",
    "text",
    "data",
    "note",
    "when",
    "then",
    "rmo",
    "cmd",
    "evt",
    "pcr",
    "uri",
    "->>",
    "gwt",
    "ui",
    "md",
    "tf",
    "[[",
    "]]",
    "rf",
    "`",
    ".",
];

const ENTITY_TYPES: [&str; 9] = ["rmo", "readmodel", "ui", "cmd", "command", "evt", "event", "pcr", "processor"];

const DATA_TYPES: [&str; 8] = ["json", "jsobj", "figma", "salt", "uri", "md", "html", "text"];

/// `EM_ID`: `[_a-zA-Z][\w_]*`.
fn id_len(rest: &str) -> usize {
    let b = rest.as_bytes();
    if !b.first().is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_') {
        return 0;
    }
    b.iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count()
}

/// JavaScript's `.`: any character but a line terminator.
fn line_char(c: char) -> bool {
    !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `EM_DATA_INLINE`: `\{(.*)\}|"(.*)"|'(.*)'` (greedy: to the last
/// closing character of the line).
fn inline_len(rest: &str) -> Option<usize> {
    let open = rest.chars().next()?;
    let close = match open {
        '{' => '}',
        '"' | '\'' => open,
        _ => return None,
    };
    let line = rest[1..].find(|c| !line_char(c)).map_or(rest.len(), |i| i + 1);
    rest[1..line].rfind(close).map(|i| i + 2)
}

/// `EM_DATA_BLOCK`: `\{[\t ]*\r?\n(?:[\S\s]*?\r?\n)?\}(?:\r?\n|(?!\S))`.
fn block_len(rest: &str) -> Option<usize> {
    let after = rest.strip_prefix('{')?.trim_start_matches([' ', '\t']);
    let body = after.strip_prefix('\n').or_else(|| after.strip_prefix("\r\n"))?;
    let start = rest.len() - body.len();
    // The first `}` at a line start (the body's start included) that ends
    // the token.
    let mut at = 0;
    loop {
        let candidate = &body[at..];
        if let Some(tail) = candidate.strip_prefix('}') {
            let end = if tail.starts_with('\n') {
                Some(1)
            } else if tail.starts_with("\r\n") {
                Some(2)
            } else if tail.chars().next().is_none_or(js_space) {
                Some(0)
            } else {
                None
            };
            if let Some(end) = end {
                return Some(start + at + 1 + end);
            }
        }
        at += candidate.find('\n')? + 1;
    }
}

/// The length of a hidden token at the start of `rest`: `\s+`, YAML,
/// directives, `%%` comments, `/* */` and `//` comments.
fn hidden_len(rest: &str) -> usize {
    let spaces = rest.len() - rest.trim_start_matches(js_space).len();
    if spaces > 0 {
        return spaces;
    }
    let shared = crate::parse::tokens::hidden_len(rest);
    if shared > 0 {
        return shared;
    }
    if let Some(body) = rest.strip_prefix("/*") {
        return body.find("*/").map_or(0, |i| i + 4);
    }
    if rest.starts_with("//") {
        return rest.find(['\n', '\r']).unwrap_or(rest.len());
    }
    0
}

/// The tokens of the input, in the lexer's order (hidden ones dropped).
fn lex(input: &str) -> Result<Vec<Token<'_, Kind>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        let id = id_len(rest);
        // Only blanks since the last line break (scanned back over the
        // blanks alone, so long lines stay linear).
        let before = input[..at].trim_end_matches([' ', '\t']);
        let starts_line = before.is_empty() || before.ends_with(['\n', '\r']);
        // A common statement whose keyword is a whole word (`titles` is a name).
        let common_at_start = common::token(rest).filter(|_| {
            let body = rest.trim_start_matches([' ', '\t']);
            let word = ["accDescr", "accTitle", "title"].into_iter().find(|w| body.starts_with(w));
            starts_line && word.is_some_and(|w| id_len(body) == w.len())
        });
        let (kind, len) = if let Some((k, len)) = common_at_start {
            (Kind::Common(k), len)
        } else if rest.starts_with("eventmodeling") && keyword_end(&rest[13..]) && id <= 13 {
            (Kind::Header, 13)
        } else if let Some(kw) = KEYWORDS
            .iter()
            .find(|kw| rest.starts_with(**kw) && (!kw.as_bytes()[0].is_ascii_alphabetic() || id <= kw.len()))
        {
            (Kind::Keyword(kw), kw.len())
        } else if id > 0 {
            (Kind::Id, id)
        } else if let Some(len) = Some(rest.bytes().take_while(u8::is_ascii_digit).count().min(3)).filter(|&n| n > 0) {
            (Kind::Fid, len)
        } else if let Some(len) = inline_len(rest) {
            (Kind::DataInline, len)
        } else if let Some(len) = block_len(rest) {
            (Kind::DataBlock, len)
        } else if let Some((k, len)) = common::token(rest) {
            // After another token on its line, as in Mermaid.
            (Kind::Common(k), len)
        } else {
            match hidden_len(rest) {
                0 => return Err(unexpected(input, at, "an event model")),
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

/// An `EmTimeFrame` or `EmResetFrame`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Frame {
    #[serde(rename = "$type")]
    pub(crate) kind: &'static str,
    pub(crate) name: String,
    pub(crate) model_entity_type: String,
    pub(crate) entity_identifier: String,
    /// The referenced frames' names (`$refText`).
    pub(crate) source_frames: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) data_reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) data_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) data_inline_value: Option<String>,
    /// The parser input offset of the frame's first token.
    #[serde(skip)]
    at: usize,
}

impl Frame {
    pub(crate) fn is_reset(&self) -> bool {
        self.kind == "EmResetFrame"
    }
}

/// `EmModelEntity`.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ModelEntity {
    #[serde(rename = "$type")]
    kind: &'static str,
    pub(crate) name: String,
}

/// `EmDataEntity`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DataEntity {
    #[serde(rename = "$type")]
    kind: &'static str,
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) data_type: Option<String>,
    pub(crate) data_block_value: String,
}

/// `EmNoteEntity`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NoteEntity {
    #[serde(rename = "$type")]
    kind: &'static str,
    pub(crate) source_frame: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) data_type: Option<String>,
    pub(crate) data_block_value: String,
}

/// `EmGwtStatement`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GwtStatement {
    #[serde(rename = "$type")]
    kind: &'static str,
    pub(crate) entity_identifier: String,
}

/// `EmGwt`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Gwt {
    #[serde(rename = "$type")]
    kind: &'static str,
    pub(crate) source_frame: String,
    pub(crate) given_statements: Vec<GwtStatement>,
    pub(crate) when_statements: Vec<GwtStatement>,
    pub(crate) then_statements: Vec<GwtStatement>,
}

/// The event model `setAst` keeps (`EventModel` without its common
/// statements).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Db {
    #[serde(flatten)]
    pub(crate) common: CommonDb,
    #[serde(rename = "$type")]
    kind: &'static str,
    pub(crate) frames: Vec<Frame>,
    pub(crate) data_entities: Vec<DataEntity>,
    pub(crate) gwt_entities: Vec<Gwt>,
    pub(crate) model_entities: Vec<ModelEntity>,
    pub(crate) note_entities: Vec<NoteEntity>,
}

/// The parsed event model.
#[derive(Debug, Default)]
pub(crate) struct Ast {
    common: Statements,
    frames: Vec<Frame>,
    data: Vec<DataEntity>,
    gwt: Vec<Gwt>,
    models: Vec<ModelEntity>,
    notes: Vec<NoteEntity>,
}

type P<'a> = Tokens<'a, Kind>;

fn keyword(p: &mut P<'_>, kw: &str) -> Result<(), ParseFailure> {
    match p.peek() {
        Some(Kind::Keyword(k)) if k == kw => {
            p.bump();
            Ok(())
        }
        _ => Err(p.expected(&format!("`{kw}`"))),
    }
}

/// The next token, if it is one of the keywords `set`.
fn one_of(p: &mut P<'_>, set: &[&str]) -> Option<String> {
    match p.peek() {
        Some(Kind::Keyword(k)) if set.contains(&k) => Some(p.bump().text.to_owned()),
        _ => None,
    }
}

/// `QualifiedName`: the tokens' text joined (hidden tokens dropped).
fn qualified_name(p: &mut P<'_>) -> Result<String, ParseFailure> {
    let mut name = p.expect(Kind::Id, "a name")?.text.to_owned();
    while p.peek() == Some(Kind::Keyword(".")) {
        p.bump();
        name.push('.');
        name += p.expect(Kind::Id, "a name after `.`")?.text;
    }
    Ok(name)
}

/// `` ("`" dataType=EmDataType "`")? ``.
fn data_type(p: &mut P<'_>) -> Result<Option<String>, ParseFailure> {
    if p.peek() != Some(Kind::Keyword("`")) {
        return Ok(None);
    }
    p.bump();
    let t = one_of(p, &DATA_TYPES).ok_or_else(|| p.expected("a data type"))?;
    keyword(p, "`")?;
    Ok(Some(t))
}

fn statements(p: &mut P<'_>) -> Result<Vec<GwtStatement>, ParseFailure> {
    let mut out = vec![];
    while one_of(p, &ENTITY_TYPES).is_some() {
        out.push(GwtStatement {
            kind: "EmGwtStatement",
            entity_identifier: p.expect(Kind::Id, "an entity name")?.text.to_owned(),
        });
    }
    if out.is_empty() {
        return Err(p.expected("an entity type"));
    }
    Ok(out)
}

fn frame(p: &mut P<'_>, kind: &'static str, at: usize) -> Result<Frame, ParseFailure> {
    let name = p.expect(Kind::Fid, "a frame number")?.text.to_owned();
    let model_entity_type = one_of(p, &ENTITY_TYPES).ok_or_else(|| p.expected("an entity type"))?;
    let entity_identifier = qualified_name(p)?;
    let mut source_frames = vec![];
    while p.peek() == Some(Kind::Keyword("->>")) {
        p.bump();
        source_frames.push(p.expect(Kind::Fid, "a frame number")?.text.to_owned());
    }
    let mut data_reference = None;
    if p.peek() == Some(Kind::Keyword("[[")) {
        p.bump();
        data_reference = Some(p.expect(Kind::Id, "a data entity name")?.text.to_owned());
        keyword(p, "]]")?;
    }
    let mut data_type_value = None;
    let mut data_inline_value = None;
    if matches!(p.peek(), Some(Kind::Keyword("`") | Kind::DataInline)) {
        data_type_value = data_type(p)?;
        data_inline_value = Some(p.expect(Kind::DataInline, "inline data")?.text.to_owned());
    }
    Ok(Frame {
        kind,
        name,
        model_entity_type,
        entity_identifier,
        source_frames,
        data_reference,
        data_type: data_type_value,
        data_inline_value,
        at,
    })
}

/// Parses the parser input.
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut p = Tokens::new(lex(input)?, input);
    let mut ast = Ast::default();
    p.expect(Kind::Header, "`eventmodeling`")?;
    while let Some(kind) = p.peek() {
        let at = p.offset();
        match kind {
            Kind::Common(k) => {
                let text = p.bump().text;
                ast.common.set(k, common::value(k, text));
            }
            Kind::Keyword("tf" | "timeframe") => {
                p.bump();
                ast.frames.push(frame(&mut p, "EmTimeFrame", at)?);
            }
            Kind::Keyword("rf" | "resetframe") => {
                p.bump();
                ast.frames.push(frame(&mut p, "EmResetFrame", at)?);
            }
            Kind::Keyword("entity") => {
                p.bump();
                ast.models.push(ModelEntity {
                    kind: "EmModelEntity",
                    name: qualified_name(&mut p)?,
                });
            }
            Kind::Keyword("data") => {
                p.bump();
                let name = p.expect(Kind::Id, "a data entity name")?.text.to_owned();
                let data_type = data_type(&mut p)?;
                let block = p.expect(Kind::DataBlock, "a data block")?.text.to_owned();
                ast.data.push(DataEntity {
                    kind: "EmDataEntity",
                    name,
                    data_type,
                    data_block_value: block,
                });
            }
            Kind::Keyword("note") => {
                p.bump();
                let source_frame = p.expect(Kind::Fid, "a frame number")?.text.to_owned();
                let data_type = data_type(&mut p)?;
                let block = p.expect(Kind::DataBlock, "a data block")?.text.to_owned();
                ast.notes.push(NoteEntity {
                    kind: "EmNoteEntity",
                    source_frame,
                    data_type,
                    data_block_value: block,
                });
            }
            Kind::Keyword("gwt") => {
                p.bump();
                let source_frame = p.expect(Kind::Fid, "a frame number")?.text.to_owned();
                keyword(&mut p, "given")?;
                let given_statements = statements(&mut p)?;
                let when_statements = if p.peek() == Some(Kind::Keyword("when")) {
                    p.bump();
                    statements(&mut p)?
                } else {
                    vec![]
                };
                keyword(&mut p, "then")?;
                let then_statements = statements(&mut p)?;
                ast.gwt.push(Gwt {
                    kind: "EmGwt",
                    source_frame,
                    given_statements,
                    when_statements,
                    then_statements,
                });
            }
            _ => return Err(p.expected("a frame, an entity, data, a note or `gwt`")),
        }
    }
    Ok(ast)
}

/// `setAst` (frame names must be unique; the line is the parser input's)
/// and `populateCommonDb`.
pub(crate) fn db(ast: Ast, input: &str, frontmatter_title: Option<&str>, config: &Value) -> Result<Db> {
    for (i, f) in ast.frames.iter().enumerate() {
        if ast.frames[..i].iter().any(|g| g.name == f.name) {
            let line = input[..f.at].matches('\n').count() + 1;
            bail!("Duplicate event modeling frame ID \"{}\" on line {line}", f.name);
        }
    }
    Ok(Db {
        common: common::populate(&ast.common, frontmatter_title, config)?,
        kind: "EventModel",
        frames: ast.frames,
        data_entities: ast.data,
        gwt_entities: ast.gwt,
        model_entities: ast.models,
        note_entities: ast.notes,
    })
}

/// The database of an event modeling source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    let ((ast, input), title) = crate::parse::langium_input_with(code, config, |input| Ok((parse(input)?, input.to_owned())))?;
    db(ast, &input, title.as_deref(), config)
}

#[cfg(test)]
mod tests;

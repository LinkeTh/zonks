//! Use-case diagrams on the shared renderer: the Chevrotain lexer and
//! parser (`usecase.tokens.ts`, `usecase.parser.ts`) fused with the
//! visitor, `UsecaseModelBuilder` and `usecaseDb.getData`.
pub(crate) mod db;
pub(crate) mod general;
pub(crate) mod json;
pub(crate) mod lexer;
pub(crate) mod model;
pub(crate) mod parser;
pub(crate) mod shapes;

use crate::diagnostics::{ParseFailure, SourceMap};

/// `usecaseNodeDomId(modelId)`: runs of non-word characters (besides
/// `-`) as `_`, outer underscores dropped.
pub(crate) fn generate_dom_id(id: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for c in id.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('_');
            in_run = true;
        }
    }
    let trimmed = out.trim_matches('_');
    format!("usecase-{}", if trimmed.is_empty() { "element" } else { trimmed })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelType {
    Text,
    Markdown,
}

impl LabelType {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Markdown => "markdown",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Label {
    pub(crate) text: String,
    pub(crate) kind: LabelType,
}

/// A source location: a byte span in the parser input.
#[derive(Clone, Debug)]
pub(crate) struct Location {
    pub(crate) span: (usize, usize),
}

/// `line L, column C` of `l` in the diagram source.
pub(crate) fn location_text(map: &SourceMap<'_>, l: &Location) -> String {
    match map.position(l.span.0) {
        Some((line, column)) => format!("line {line}, column {column}"),
        None => "an unknown position".into(),
    }
}

/// What a parse produced, or why it failed.
#[derive(Debug)]
pub(crate) enum Failure {
    /// A diagram error at its offset in the parser input.
    Error(ParseFailure),
    /// Input this port does not handle.
    Unsupported(String),
    /// A limit of the input (`LimitExceeded`).
    Limit(String),
}

/// `parser.parse(input)` up to the committed model; `map` places the
/// positions error messages name.
pub(crate) fn parse(input: &str, map: &SourceMap<'_>) -> Result<model::Model, Failure> {
    let tokens = lexer::tokenize(input).map_err(|e| match e.offset {
        Some(offset) => Failure::Error(ParseFailure {
            offset: Some(offset),
            ..ParseFailure::from(e.message)
        }),
        None => Failure::Unsupported(e.message),
    })?;
    let mut p = parser::Parser::new(input, &tokens);
    if let Err(e) = p.start() {
        return Err(match e {
            parser::Error::Unsupported(m) => Failure::Unsupported(m.into()),
            parser::Error::Recognition(message, token) => Failure::Error(ParseFailure {
                offset: Some(token.span.map_or(input.len(), |s| s.0)),
                ..ParseFailure::from(format!("Error parsing usecase diagram: {message}"))
            }),
        });
    }
    model::finalize(input, map, p.drafts)
}

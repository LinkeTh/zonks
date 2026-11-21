//! The info diagram: the info grammar (`info.langium`) and its fixed
//! version drawing.
//!
//! ```text
//! Info: NEWLINE* "info" NEWLINE* ("showInfo" NEWLINE*)? TitleAndAccessibilities?
//! ```
//!
//! The info database has no fields: titles and accessibility statements are
//! parsed and ignored, as Mermaid does.
use crate::diagnostics::ParseFailure;
use crate::parse::{Scanner, common};
use crate::svg::escape;
use anyhow::Result;
#[cfg(test)]
use serde::Serialize;
use serde_json::Value;

/// `infoDb` (nothing the parse fills).
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Db {}

fn newlines(s: &mut Scanner<'_>) {
    loop {
        s.skip_hidden();
        if !s.newline() {
            return;
        }
    }
}

/// Parses the parser input.
pub(crate) fn parse(input: &str) -> Result<(), ParseFailure> {
    let mut s = Scanner::new(input);
    newlines(&mut s);
    if !s.keyword("info") {
        return Err(s.expected("`info`"));
    }
    newlines(&mut s);
    if s.keyword("showInfo") {
        newlines(&mut s);
    }
    while let Some((_, len)) = common::token(s.rest()) {
        s.pos += len;
        if !s.eol() {
            return Err(s.expected("a line break after the statement"));
        }
    }
    s.skip_hidden();
    if !s.at_end() {
        return Err(s.expected("a title or accessibility statement"));
    }
    Ok(())
}

/// The database of an info source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    crate::parse::langium_input_with(code, config, parse)?;
    Ok(Db {})
}

pub(crate) fn svg(source: &str, id: &str, config: &crate::config::RenderConfig) -> Result<String> {
    parse_db_with(&*config.code_for(source)?, &config.resolved.config)?;
    let id_attr = crate::svg::common::id_attributes(id)?;
    let css = config.stylesheet(id)?;
    // Mermaid sizes the diagram 400 x 100 (`configureSvgSize`) without a
    // viewBox; zonks adds that box so the SVG scales.
    Ok(format!(
        "<svg{id_attr} width=\"100%\" xmlns=\"http://www.w3.org/2000/svg\" style=\"max-width: 400px;\" viewBox=\"0 0 400 100\" role=\"graphics-document document\" aria-roledescription=\"info\"><style>{}</style><g></g><g><text x=\"100\" y=\"40\" class=\"version\" font-size=\"32\" style=\"text-anchor: middle;\">v12.2.0</text></g></svg>",
        escape(&css)
    ))
}

#[cfg(test)]
mod tests;

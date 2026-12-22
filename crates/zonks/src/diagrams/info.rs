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
use crate::output::Rendered;
use crate::output::dom::{Dom, NodeId};
use crate::parse::{Scanner, common};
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

pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig) -> Result<Rendered> {
    parse_db_with(&*config.code_for(source)?, &config.resolved.config)?;
    let mut dom = crate::diagrams::document::svg_root_without_default_id(id)?;
    let root = Dom::ROOT;
    dom.attrs(
        root,
        &[
            ("width", "100%"),
            ("xmlns", "http://www.w3.org/2000/svg"),
            ("style", "max-width: 540px;"),
            ("viewBox", "0 0 540 200"),
        ],
    );
    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        &config.resolved.config,
        (id, "mermaid mermaid-info", "info"),
        "",
        "",
        crate::diagrams::document::scoped_without_default_id(id, &config.resolved.config).then_some(&crate::output::paint::Paint::default()),
    )?;
    // zonks's own drawing (no Mermaid parity): the dragon, the zonks
    // version and the pinned Mermaid syntax version. No rule of the
    // stylesheet reached it: it takes the root's paint.
    let g = dom.append(root, "g");
    append_dragon(&mut dom, g);
    let version = dom.append_with(
        g,
        "text",
        &[
            ("x", "212"),
            ("y", "96"),
            ("class", "version"),
            ("font-size", "44"),
            ("font-weight", "bold"),
        ],
    );
    dom.text(version, &format!("zonks {}", env!("CARGO_PKG_VERSION")));
    let syntax = dom.append_with(g, "text", &[("x", "212"), ("y", "138"), ("font-size", "22")]);
    dom.text(syntax, &format!("Mermaid syntax {}", crate::MERMAID_SYNTAX_VERSION));
    Ok(dom.document(root, false))
}

/// The zonks dragon (`assets/zonks/dragon.png`, 192 px) at 8,8, 184 px
/// wide, appended to `parent` (verbatim: the image is self-closing).
pub(crate) fn append_dragon(dom: &mut Dom, parent: NodeId) {
    use base64::Engine;
    let png = base64::engine::general_purpose::STANDARD.encode(include_bytes!("../../assets/zonks/dragon.png"));
    dom.append_raw(
        parent,
        format!("<image x=\"8\" y=\"8\" width=\"184\" height=\"184\" href=\"data:image/png;base64,{png}\"/>"),
    );
}

#[cfg(test)]
mod tests;

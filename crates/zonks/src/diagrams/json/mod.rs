//! Mermaid 13's JSON diagram (`@mermaid-js/diagram-json`): `json` (a strict
//! RFC 8259 document) and `yaml` (a YAML document) drawn as boxes of
//! key/value rows, nested objects and arrays as boxes of their own joined
//! by edges, YAML aliases as dashed edges. Statements (`direction`,
//! `classDef`/`class`/`style` by JSON path, `path@{ view: collapsed }`,
//! `accTitle`, `accDescr`) stand on lines of their own. The parsers
//! (`strict.rs`, `yaml.rs`) build the model (`model.rs`), `boxes.rs` what is
//! drawn, `draw.rs` measures, lays out on zonks-flow and paints.
mod boxes;
mod draw;
mod model;
mod statements;
mod strict;
mod yaml;

use crate::diagnostics::ParseFailure;
use crate::engine::Location;
use anyhow::Result;

/// The source line and column of an offset of the parser's input (the
/// code after the front matter, directives removed).
fn location(code: &crate::config::Preprocessed, at: usize) -> Location {
    let (line, column) = crate::diagnostics::line_column(&code.with_comments, at);
    let first = crate::diagnostics::line_column(&code.normalized, code.front_matter).0;
    Location {
        line: line + first - 1,
        column,
    }
}

/// The SVG for a `json` or `yaml` diagram `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<crate::output::Rendered> {
    let code = config.code_for(source)?;
    let text = &code.with_comments;
    let title = code.title.clone();
    let parsed = if config.resolved.diagram_type == "yaml" {
        yaml::parse(text, title)
    } else {
        strict::parse(text, title)
    };
    let (model, warnings) = parsed.map_err(|f| {
        let Location { line, column } = location(&code, f.at);
        let failure = ParseFailure {
            message: format!("Parse error on line {line}, column {column}: {}", f.message),
            offset: Some(f.at),
            position: Some((line, column)),
            limit: None,
        };
        anyhow::Error::new(if f.limit { failure.input_limit("json parse") } else { failure })
    })?;
    for (kind, message, at) in warnings {
        crate::engine::warn_at(kind, message, Some(location(&code, at)));
    }
    draw::render(&model, id, config, fonts)
}

#[cfg(test)]
mod tests;

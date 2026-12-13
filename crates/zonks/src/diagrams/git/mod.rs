//! Mermaid's git graph (`gitGraph`): the parse (`parser.rs`), `gitGraphAst`
//! and `gitGraphRenderer`.
pub(crate) mod db;
mod parser;
mod render;
use anyhow::Result;

/// The database of a git graph source: `populate(ast, db)` after `clear()`.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &serde_json::Value) -> Result<db::GitDb> {
    let (ast, title) = crate::parse::langium_input_with(code, config, parser::parse)?;
    db::GitDb::from_ast(&ast, title.as_deref(), config)
}

/// Mermaid's git graph: the parse, `gitGraphAst` and `gitGraphRenderer`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let book = fonts.book()?;
    render::Renderer::render(&db, id, cfg, &config.stylesheet(id)?, book)
}

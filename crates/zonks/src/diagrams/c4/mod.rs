//! Mermaid's C4 diagrams (`C4Context`, `C4Container`, `C4Component`,
//! `C4Dynamic`, `C4Deployment`).
pub(crate) mod db;
mod parser;
mod render;
use anyhow::Result;

/// Mermaid's C4 diagrams: `c4Diagram.jison`, `c4Db.ts` and `c4Renderer.ts`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    screen_width: f64,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let book = fonts.book()?;
    render::draw(&db, id, config, &config.stylesheet(id)?, book, screen_width)
}

/// `source` preprocessed and parsed into a C4 database (`cfg`: the
/// effective configuration).
fn parse_db_with(code: &crate::config::Preprocessed, cfg: &std::sync::Arc<serde_json::Value>) -> Result<db::C4Db> {
    let mut db = db::C4Db::new(cfg.clone());
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

#[cfg(test)]
mod tests;

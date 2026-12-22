//! Mermaid's C4 diagrams (`C4Context`, `C4Container`, `C4Component`,
//! `C4Dynamic`, `C4Deployment`).
mod beta;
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
    icons: &crate::engine::IconPacks,
    screen_width: f64,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let book = fonts.book()?;
    let theme = config.resolved.shared("c4", id, &[], crate::config::SHARED_THEME_BYTES, || {
        crate::theme::stylesheet::families::c4::theme(&crate::theme::stylesheet::Options::of(cfg, id)).map_err(anyhow::Error::msg)
    })?;
    render::draw(&db, id, config, &theme, book, icons, screen_width)
}

/// Mermaid 13's `c4-beta` diagrams, drawn by the C4 renderer.
pub(crate) fn render_beta(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
    screen_width: f64,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = beta::parse_db_with(&*config.code_for(source)?, cfg)?;
    let book = fonts.book()?;
    let theme = config.resolved.shared("c4", id, &[], crate::config::SHARED_THEME_BYTES, || {
        crate::theme::stylesheet::families::c4::theme(&crate::theme::stylesheet::Options::of(cfg, id)).map_err(anyhow::Error::msg)
    })?;
    render::draw(&db, id, config, &theme, book, icons, screen_width)
}

/// `source` preprocessed and parsed into a C4 database (`cfg`: the
/// effective configuration).
fn parse_db_with(code: &crate::config::Preprocessed, cfg: &std::sync::Arc<serde_json::Value>) -> Result<db::C4Db> {
    let mut db = db::C4Db::new(cfg.clone());
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    // The front-matter title, when the text has none (Mermaid 13, D453/D218;
    // Mermaid 12's C4 database ignored it).
    if let Some(title) = code.title.as_deref().filter(|_| db.title.is_empty()) {
        db.set_title(title)?;
    }
    Ok(db)
}

#[cfg(test)]
mod tests;

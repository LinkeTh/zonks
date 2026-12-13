//! ER diagrams on the shared renderer (`erRenderer-unified`).
use crate::config::RenderConfig;
use crate::diagrams::graph::general::{self, Front, render_front};
use anyhow::Result;

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let (src, settings) = general::source(config, source, id, &["er"], "general ER")?;
    let db = super::db::parse_db_with(&src.code, cfg)?;
    let site = |_: crate::diagnostics::Element, _: &str| None;
    let data = db.data().map_err(anyhow::Error::msg)?;

    render_front(
        Front {
            data,
            settings,
            direction: Some(db.direction().to_owned()),
            title: db.diagram_title.clone(),
            acc_title: db.acc_title.clone(),
            acc_description: db.acc_description.clone(),
            site: &site,
            // Mermaid reads `diag.renderer.getClasses`, which this renderer
            // lacks: class definitions never reach the stylesheet.
            class_defs: None,
        },
        id,
        config,
        fonts,
        icons,
    )
}

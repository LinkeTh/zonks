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
    let (code, text) = (&src.code, src.text());
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let db =
        super::db::ErDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))?;
    let site = |kind: crate::diagnostics::Element, id: &str| map.site(db.declared_at(kind, id)?);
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

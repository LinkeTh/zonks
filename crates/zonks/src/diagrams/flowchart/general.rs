//! The flowchart front end of the general renderer: Mermaid's pipeline
//! from the source to `data4Layout` (preprocessing, the jison grammar and
//! FlowDB), rendered by the shared graph renderer
//! ([`crate::diagrams::graph::general`]); inputs outside the supported
//! subset fail with an error.
use super::db::FlowDb;
use crate::config::RenderConfig;
use crate::diagnostics::Site;
use crate::diagrams::graph::general::{self, Front, render_front};
use anyhow::Result;

/// The SVG for `source` rendered as `id`, or the first unsupported feature.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let (src, settings) = general::source(config, source, id, &["flowchart-v2", "flowchart-elk", "swimlane"], "general flowchart")?;
    let (code, text) = (&src.code, src.text());
    // Parser input offsets back to the source (exact mappings only).
    let input = super::parser::Dialect::Flowchart.parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let db = FlowDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))?;
    use crate::diagnostics::Element;
    let site = |kind: Element, id: &str| -> Option<Site> {
        let (line, column) = map.position(*db.declared.get(&(kind, id.to_owned()))?)?;
        Some(Site::Source { line, column })
    };
    let data = db.data().map_err(anyhow::Error::msg)?;
    render_front(
        Front {
            data,
            settings,
            direction: db.direction().map(str::to_owned),
            title: db.diagram_title.clone(),
            acc_title: db.acc_title.clone(),
            acc_description: db.acc_description.clone(),
            site: &site,
            class_defs: Some(db.class_defs()),
        },
        id,
        config,
        fonts,
        icons,
    )
}

#[cfg(test)]
mod tests;

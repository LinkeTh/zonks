//! The flowchart front end of the general renderer: Mermaid's pipeline
//! from the source to `data4Layout` (preprocessing, the jison grammar and
//! FlowDB), rendered by the shared graph renderer
//! ([`crate::diagrams::graph::general`]); inputs outside the supported
//! subset fail with an error.
use super::db::FlowDb;
use crate::config::RenderConfig;
use crate::diagnostics::Site;
use crate::diagrams::graph::embed;
use crate::diagrams::graph::general::{self, Front, render_front};
use anyhow::Result;

/// The SVG for `source` rendered as `id`, or the first unsupported feature.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
    host: &dyn embed::Host,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let (src, settings) = general::source(config, source, id, &["flowchart-v2", "flowchart-elk", "swimlane"], "general flowchart")?;
    let (code, text) = (&src.code, src.text());
    // Embedded diagram blocks: the parser reads their bodies blanked.
    let host_text = embed::HostText::new(code, text)?;
    // Parser input offsets back to the source (exact mappings only).
    let input = super::parser::Dialect::Flowchart.parser_input(&host_text.text);
    let map = crate::diagnostics::SourceMap::with_blanked(code, text, &host_text.text, &input);
    let db = FlowDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))?;
    use crate::diagnostics::Element;
    let site = |kind: Element, id: &str| -> Option<Site> {
        let (line, column) = map.position(*db.declared.get(&(kind, id.to_owned()))?)?;
        Some(Site::Source { line, column })
    };
    let mut data = db.data().map_err(anyhow::Error::msg)?;
    let line_of = |offset| embed::HostText::line_of(code, text, offset);
    embed::attach(&mut data.nodes, &host_text.blocks, &db.embeds(), host, id, &line_of)?;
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

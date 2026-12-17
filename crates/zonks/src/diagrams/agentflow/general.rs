//! Agentflow diagrams on the shared renderer (`agentflow/renderer.ts`).
use crate::config::RenderConfig;
use crate::config::zonks_defaults::GRAPH_NODE_WRAP;
use crate::diagrams::flowchart::db::agentflow::AgentflowDb;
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
    let (src, settings) = general::source(config, source, id, &["agentflow"], "agentflow")?;
    let (code, text) = (&src.code, src.text());
    // `preserveCommentsWhenParsing`: the grammar reads `%%` comments, so
    // the parser gets `code.withComments` unless it exceeds `maxTextSize`.
    let text = if !code.with_comments.is_empty()
        && std::ptr::eq(
            crate::config::render_text(&code.with_comments, cfg).map_err(anyhow::Error::msg)?,
            code.with_comments.as_str(),
        ) {
        code.with_comments.as_str()
    } else {
        text
    };
    // Parser input offsets back to the source (exact mappings only).
    let input = crate::diagrams::flowchart::parser::Dialect::Agentflow.parser_input(text);
    let map = crate::diagnostics::SourceMap::with_cleaned(code, text, &input);
    let db = AgentflowDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))?;
    let mut data = db.data().map_err(anyhow::Error::msg)?;
    crate::diagrams::graph::wrap::grow_node_labels(&mut data.nodes, config, "agentflow.wrappingWidth", GRAPH_NODE_WRAP);
    let site = |kind: crate::diagnostics::Element, id: &str| map.site(*db.flow.declared.get(&(kind, id.to_owned()))?);
    render_front(
        Front {
            data,
            settings,
            direction: db.flow.direction().map(str::to_owned),
            title: db.flow.diagram_title.clone(),
            acc_title: db.flow.acc_title.clone(),
            acc_description: db.flow.acc_description.clone(),
            site: &site,
            class_defs: Some(db.flow.class_defs()),
        },
        id,
        config,
        fonts,
        icons,
    )
}

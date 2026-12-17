//! State diagrams on the shared renderer (`stateRenderer-v3-unified`): the
//! state grammar and `StateDB` build `data4Layout`, which the shared
//! graph renderer ([`crate::diagrams::graph`]) lays out and paints.
use crate::config::RenderConfig;
use crate::config::zonks_defaults::GRAPH_NODE_WRAP;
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
    let (src, settings) = general::source(config, source, id, &["stateDiagram"], "general state")?;
    let (code, text) = (&src.code, src.text());
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let mut db =
        super::db::StateDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))?;
    let mut data = db.data().map_err(anyhow::Error::msg)?;
    crate::diagrams::graph::wrap::grow_node_labels(&mut data.nodes, config, "state.wrappingWidth", GRAPH_NODE_WRAP);
    // `click` links, painted like flowchart links (a later link on a state
    // replaces an earlier one); links to unknown states are ignored, as are
    // links on composite states (Mermaid's clusters draw no link).
    let strip = |v: &str| v.trim_start_matches('"').trim_end_matches('"').to_owned();
    for link in &db.links {
        let Some(node) = data.nodes.iter_mut().find(|n| n.id == link.state && !n.is_group) else {
            continue;
        };
        node.link = Some(strip(&link.url));
        node.link_target = Some("_blank".into());
        let tooltip = strip(&link.tooltip);
        if !tooltip.is_empty() {
            node.tooltip = Some(tooltip);
        }
    }
    let site = |kind: crate::diagnostics::Element, id: &str| map.site(db.declared_at(kind, id)?);
    render_front(
        Front {
            data,
            settings,
            direction: Some(db.direction()),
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

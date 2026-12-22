//! State diagrams on the shared renderer (`stateRenderer-v3-unified`): the
//! state grammar and `StateDB` build `data4Layout`, which the shared
//! graph renderer ([`crate::diagrams::graph`]) lays out and paints.
use crate::config::RenderConfig;
use crate::config::zonks_defaults::GRAPH_NODE_WRAP;
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::embed;
use crate::diagrams::graph::general::{self, Front, render_front};
use anyhow::Result;

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
    host: &dyn crate::diagrams::graph::embed::Host,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let (src, settings) = general::source(config, source, id, &["stateDiagram"], "general state")?;
    let (code, text) = (&src.code, src.text());
    // Embedded diagram blocks: the parser reads their bodies blanked.
    let host_text = embed::HostText::new(code, text)?;
    let input = crate::config::parser_input(&host_text.text);
    let map = crate::diagnostics::SourceMap::with_blanked(code, text, &host_text.text, &input);
    let mut db =
        super::db::StateDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))?;
    let mut data = db.data().map_err(anyhow::Error::msg)?;
    let ids = blocks(&db, &mut data.nodes).map_err(|(at, m)| crate::parse::located(crate::parse::failure_at(at, m), &map))?;
    let line_of = |offset| embed::HostText::line_of(code, text, offset);
    embed::attach(&mut data.nodes, &host_text.blocks, &ids, host, id, &line_of)?;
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

/// The state nodes of `db`'s embedded blocks made blocks (shape `embed`,
/// titled), and their ids in text order with whether a fold folds each. A
/// fold of a state that is no block, or a block id that also names a
/// composite state or a state with a description, fails (at the parser
/// input offset given).
fn blocks(db: &super::db::StateDb, nodes: &mut [LayoutNode]) -> std::result::Result<Vec<(String, bool)>, (usize, String)> {
    if let Some((id, at)) = db.folds.iter().find(|(id, _)| !db.embeds.iter().any(|(e, _)| e == id)) {
        return Err((
            *at,
            format!("`@{{ view: collapsed }}` folds a `mermaid` block, and `{id}` is not one. Folding other states is not supported."),
        ));
    }
    let mut ids = vec![];
    for (id, title) in &db.embeds {
        let at = db.declared_at(crate::diagnostics::Element::Node, id).unwrap_or(0);
        if let Some(node) = nodes.iter_mut().find(|n| n.id == *id) {
            if node.is_group || node.shape != "rect" || node.label != *id {
                return Err((
                    at,
                    format!(
                        "Duplicate id `{id}`: it names the `mermaid {id}` block, so it cannot also be a composite state or a state with a description. \
                         Rename the state, or drop its description and body to refer to the block."
                    ),
                ));
            }
            node.shape = "embed".into();
            node.label = title.clone().unwrap_or_default();
        }
        ids.push((id.clone(), db.folds.iter().any(|(f, _)| f == id)));
    }
    Ok(ids)
}

#[cfg(test)]
mod tests;

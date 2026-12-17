//! Mindmaps on the shared renderer (`mindmapRenderer.ts`).
use super::db::MindmapDb;
use crate::config::RenderConfig;
use crate::config::zonks_defaults::MINDMAP_NODE_WRAP;
use crate::diagrams::graph::general::{self, Front, render_front};
use anyhow::{Result, ensure};
use serde_json::Value;

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    // The tidy tree, also for Mermaid's layout names (`graph::data::layout_algorithm`).
    let (src, settings) = general::source(config, source, id, &["mindmap"], "mindmap")?;
    let (code, text) = (&src.code, src.text());
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let mut db = MindmapDb::from_input(&input, cfg).map_err(|e| crate::parse::located(e, &map))?;
    ensure!(!db.nodes.is_empty(), "empty mindmaps are not implemented");
    let mut data = db.data();
    // `draw`'s per-shape adjustments.
    for node in &mut data.nodes {
        match node.shape.as_str() {
            "rounded" => {
                node.wrapping_width = None;
                node.padding = Value::from(15);
            }
            "rect" => {
                node.wrapping_width = None;
                node.padding = Value::from(10);
            }
            "hexagon" => node.wrapping_width = None,
            _ => {}
        }
    }
    crate::diagrams::graph::wrap::grow_node_labels(&mut data.nodes, config, "mindmap.maxNodeWidth", MINDMAP_NODE_WRAP);
    let site = |kind: crate::diagnostics::Element, id: &str| map.site(db.declared_at(kind, id)?);
    render_front(
        Front {
            data,
            settings,
            direction: Some("TB".into()),
            title: String::new(),
            acc_title: String::new(),
            acc_description: String::new(),
            site: &site,
            class_defs: None,
        },
        id,
        config,
        fonts,
        icons,
    )
}

#[cfg(test)]
mod tests;

//! Class diagrams on the shared renderer (`classRenderer-v3-unified`):
//! the class grammar and `ClassDB` build `data4Layout`, which the shared
//! graph renderer ([`crate::diagrams::graph`]) lays out and paints.
use super::db::ClassDb;
use crate::config::RenderConfig;
use crate::diagnostics::{Element, Site};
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
    let (src, settings) = general::source(config, source, id, &["classDiagram"], "general class")?;
    let (code, text) = (&src.code, src.text());
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let db = ClassDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))?;
    let site = |kind: Element, id: &str| -> Option<Site> {
        if kind != Element::Node {
            return None;
        }
        let (line, column) = map.position(*db.declared.get(id)?)?;
        Some(Site::Source { line, column })
    };
    let data = db.data().map_err(anyhow::Error::msg)?;
    let svg = render_front(
        Front {
            data,
            settings,
            direction: Some(db.direction().to_owned()),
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
    )?;
    Ok(svg)
}

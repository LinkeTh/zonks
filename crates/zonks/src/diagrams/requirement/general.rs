//! Requirement diagrams on the shared renderer (`requirementRenderer`).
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
    let (src, settings) = general::source(config, source, id, &["requirement"], "general requirement")?;
    let (code, text) = (&src.code, src.text());
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let db = super::db::RequirementDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(cfg))
        .map_err(|e| crate::parse::located(e, &map))?;
    let site = |kind: crate::diagnostics::Element, id: &str| map.site(db.declared_at(kind, id)?);
    for (kind, src, dst, at) in db.unknown_end_relations() {
        let location = map.position(at).map(|(line, column)| crate::engine::Location { line, column });
        crate::engine::warn_at(
            crate::engine::WarningKind::IgnoredStatement,
            format!("the relationship `{src} - {kind} -> {dst}` names no requirement or element at one end and is not drawn"),
            location,
        );
    }
    let data = db.data();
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

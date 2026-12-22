//! Sequence diagrams rendered as Mermaid's `sequenceRenderer` draws them:
//! the grammar and `SequenceDB`, then the renderer into a DOM that
//! serializes to the SVG.
use super::conf::Conf;
use super::db::SequenceDb;
use super::renderer::Renderer;
use super::svg_draw::Draw;
use crate::config::RenderConfig;
use crate::output::dom::Dom;
use anyhow::{Context, Result, ensure};

/// The SVG for `source` rendered as `id`.
/// `icons`: the registered packs label icons (`fa:fa-…`) are drawn from.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let code = config.code_for(source)?;
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let diagram_type = crate::config::detect_type(text).context("no diagram type")?;
    ensure!(
        matches!(diagram_type, "sequence" | "zenuml"),
        "diagram type {diagram_type} is not rendered by the sequence renderer"
    );
    let db = parse_db_with(&code, cfg)?;
    draw(db, id, config, fonts, icons, &code.normalized)
}

/// `source` preprocessed and parsed into a sequence database (`config`:
/// the effective configuration).
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, cfg: &std::sync::Arc<serde_json::Value>) -> Result<SequenceDb> {
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    // Mermaid 13 has no `#name;` entities in ZenUML: a `;` ends a statement.
    let input = if crate::config::detect_type(text) == Some("zenuml") {
        format!("{text}\n")
    } else {
        crate::config::parser_input(text)
    };
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let db = SequenceDb::from_input(&input, code.title.as_deref(), cfg.clone()).map_err(|e| crate::parse::located(e, &map))?;
    for &(at, message) in &db.unfinished {
        let location = map.position(at).map(|(line, column)| crate::engine::Location { line, column });
        crate::engine::warn_at(crate::engine::WarningKind::IgnoredStatement, message, location);
    }
    Ok(db)
}

/// `source`: the normalized source, to place warnings.
fn draw(
    mut db: SequenceDb,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
    source: &str,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let conf = Conf::new(cfg, config.explicit())?;
    let book = fonts.book()?;
    let mut dom = Dom::new("svg");
    let root = Dom::ROOT;
    // `appendDivSvgG`: the svg with its id, width, namespaces and a `<g>`
    // (Mermaid 13: no stylesheet, the painter writes the theme's paint).
    crate::svg::common::id_attributes(id)?;
    if id != "id" {
        dom.attr(root, "id", id);
    }
    dom.attr(root, "width", "100%");
    dom.attr(root, "xmlns", "http://www.w3.org/2000/svg");
    let theme = super::svg_draw::paint::Theme::new(cfg, id).map_err(anyhow::Error::msg)?;
    theme.write_root(&mut dom, root);
    dom.append(root, "g");
    let draw = Draw {
        dom,
        conf: &conf,
        book,
        font_memo: Default::default(),
        math_memo: Default::default(),
        id: id.to_owned(),
        actor_cnt: -1,
        labels: super::svg_draw::Labels {
            config: cfg,
            icons,
            markdown: crate::config::markdown_always_on(cfg, "sequence"),
            memo: Default::default(),
        },
        theme,
        shadow: None,
        lifelines: Default::default(),
    };
    let texts = db.actors.iter().map(|(_, a)| a.description.as_str());
    let texts = texts
        .chain(db.notes.iter().map(|n| n.message.as_str()))
        .chain(db.messages.iter().filter_map(|m| match &m.message {
            super::db::MessageText::Text(text) => Some(text.as_str()),
            super::db::MessageText::Autonumber { .. } => None,
        }));
    let texts_with_tags = texts.clone();
    // Formulas outside `math::row`'s subset draw as their raw text (the
    // title is raw text in Mermaid as well).
    if let Some(text) = texts.into_iter().find(|t| has_katex(t) && !super::svg_draw::math_supported(t)) {
        // The first source line holding the text's first formula line; none
        // when the parser rewrote it (entities).
        let formula = text.lines().find(|l| l.contains("$$")).unwrap_or_default().trim();
        let at = source.find(formula).map(|at| crate::engine::position(source, at));
        crate::engine::warn_at(
            crate::engine::WarningKind::UnsupportedMarkup,
            "sequence diagrams draw KaTeX (`$$…$$`) with markup beside it as their raw text",
            at,
        );
    }
    // Tags Mermaid 13 does not draw are drawn as written, with a warning
    // (the label path warns for the labels it lays out).
    let images = cfg.get("imageLabels").and_then(serde_json::Value::as_bool) == Some(true);
    if texts_with_tags
        .clone()
        .any(|t| t.contains('<') && zonks_html::literal::literal_markup(t, zonks_html::sanitize::Markup::Label, images).1.tags)
    {
        crate::engine::warn(crate::engine::WarningKind::UnsupportedMarkup, crate::text::sanitize::LITERAL_TAGS);
    }
    if !draw.labels.markdown {
        let boxes = db.boxes.iter().filter_map(|b| b.name.as_deref());
        for text in texts_with_tags.chain(boxes).chain([db.diagram_title.as_str()]) {
            if crate::diagrams::label::quoted_markdown(text).is_none() {
                crate::text::not_read::check(text, cfg);
            }
        }
    }
    let acc_title = std::mem::take(&mut db.acc_title);
    let acc_description = std::mem::take(&mut db.acc_description);
    let mut renderer = Renderer::new(draw, db);
    renderer.render()?;
    let mut draw = renderer.draw;
    // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`.
    let role = config.resolved.diagram_type;
    if !draw.theme.shadowed()
        && let Some(shadow) = draw.shadow
    {
        // Nothing refers to the drop shadow: its id is a `data-id`.
        let markup = draw
            .dom
            .raw(shadow)
            .unwrap_or_default()
            .replacen(&format!("id=\"{id}-drop-shadow\""), "data-id=\"drop-shadow\"", 1);
        draw.dom.set_raw(shadow, markup);
    }
    // The root's paint is written first (`Theme::write_root`): the arrow
    // heads drawn in place read what they inherit there.
    let class = format!("mermaid mermaid-{}", crate::diagrams::document::v13_names(role).0);
    crate::diagrams::document::mermaid13_root(&mut draw.dom, root, cfg, (id, &class, role), &acc_title, &acc_description, None)?;
    Ok(draw.dom.document(root, true))
}

/// `hasKatex`: `/\$\$(.*)\$\$/` matches (two `$$` on one line).
fn has_katex(text: &str) -> bool {
    text.lines()
        .any(|line| line.split_once("$$").is_some_and(|(_, rest)| rest.contains("$$")))
}

#[cfg(test)]
#[test]
fn katex_is_two_dollar_pairs_on_one_line() {
    assert!(has_katex("a $$x$$ b"));
    assert!(!has_katex("$$x\ny$$"));
    assert!(!has_katex("costs $$5"));
}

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
pub(crate) fn render(source: &str, id: &str, config: &RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<String> {
    let cfg = &config.resolved.config;
    let code = config.code_for(source)?;
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let diagram_type = crate::config::detect_type(text).context("no diagram type")?;
    ensure!(
        matches!(diagram_type, "sequence" | "zenuml"),
        "diagram type {diagram_type} is not rendered by the sequence renderer"
    );
    let db = parse_db_with(&code, cfg)?;
    draw(db, id, config, fonts)
}

/// `source` preprocessed and parsed into a sequence database (`config`:
/// the effective configuration).
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, cfg: &std::sync::Arc<serde_json::Value>) -> Result<SequenceDb> {
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    SequenceDb::from_input(&input, code.title.as_deref(), cfg.clone()).map_err(|e| crate::parse::located(e, &map))
}

fn draw(mut db: SequenceDb, id: &str, config: &RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<String> {
    let cfg = &config.resolved.config;
    let conf = Conf::new(cfg)?;
    let book = fonts.book()?;
    let mut dom = Dom::new("svg");
    let root = Dom::ROOT;
    // `appendDivSvgG`: the svg with its id, width, namespaces and a `<g>`;
    // the stylesheet inserted first.
    crate::svg::common::id_attributes(id)?;
    if id != "id" {
        dom.attr(root, "id", id);
    }
    dom.attr(root, "width", "100%");
    dom.attr(root, "xmlns", "http://www.w3.org/2000/svg");
    let style = dom.append(root, "style");
    dom.text(style, &config.stylesheet(id)?);
    dom.append(root, "g");
    let draw = Draw {
        dom,
        conf: &conf,
        book,
        dims_memo: Default::default(),
        math_memo: Default::default(),
        id: id.to_owned(),
        actor_cnt: -1,
    };
    let texts = db.actors.iter().map(|(_, a)| a.description.as_str());
    let texts = texts
        .chain(db.notes.iter().map(|n| n.message.as_str()))
        .chain(db.messages.iter().filter_map(|m| match &m.message {
            super::db::MessageText::Text(text) => Some(text.as_str()),
            super::db::MessageText::Autonumber { .. } => None,
        }));
    // Formulas outside `math::row`'s subset draw as their raw text (the
    // title is raw text in Mermaid as well).
    if texts.into_iter().any(|t| has_katex(t) && !crate::math::row::supported(t)) {
        crate::engine::warn(
            crate::engine::WarningKind::UnsupportedMarkup,
            "sequence diagrams draw KaTeX (`$$…$$`) with line breaks or markup beside it as its raw text",
        );
    }
    let acc_title = std::mem::take(&mut db.acc_title);
    let acc_description = std::mem::take(&mut db.acc_description);
    let mut renderer = Renderer::new(draw, db);
    renderer.render()?;
    let mut draw = renderer.draw;
    // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`.
    let role = config.resolved.diagram_type;
    crate::diagrams::document::a11y(&mut draw.dom, root, id, role, &acc_title, &acc_description);
    Ok(crate::diagrams::document::finish(&draw.dom, root))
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

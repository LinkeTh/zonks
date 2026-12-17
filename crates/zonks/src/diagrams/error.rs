//! The error diagram: a source that is only `error` draws the zonks dragon
//! with a warning badge, "Syntax error in text" and the versions (zonks's own
//! drawing, not Mermaid's bomb). zonks never draws it for a failed parse;
//! those stay errors.
use crate::output::Rendered;
use crate::output::dom::Dom;

pub(crate) fn render(id: &str, config: &crate::config::RenderConfig) -> anyhow::Result<Rendered> {
    let mut dom = crate::diagrams::document::svg_root_without_default_id(id)?;
    let css = config.stylesheet(id)?;
    let root = Dom::ROOT;
    dom.attrs(
        root,
        &[
            ("width", "100%"),
            ("xmlns", "http://www.w3.org/2000/svg"),
            ("viewBox", "0 0 640 200"),
            ("style", "max-width: 640px;"),
            ("role", "graphics-document document"),
            ("aria-roledescription", "error"),
        ],
    );
    let style = dom.append(root, "style");
    dom.text(style, &css);
    let g = dom.append(root, "g");
    super::info::append_dragon(&mut dom, g);
    // The badge: an error-coloured disc with a white exclamation mark at the
    // dragon's upper right (verbatim: its shapes are self-closing).
    dom.append_raw(
        g,
        "<circle class=\"error-icon\" cx=\"180\" cy=\"36\" r=\"22\"/><rect x=\"176.75\" y=\"21\" width=\"6.5\" height=\"20\" rx=\"3.25\" fill=\"#fff\"/><circle cx=\"180\" cy=\"49\" r=\"3.75\" fill=\"#fff\"/>"
            .to_owned(),
    );
    let message = dom.append_with(g, "text", &[("class", "error-text"), ("x", "212"), ("y", "96"), ("font-size", "36")]);
    dom.text(message, "Syntax error in text");
    let versions = dom.append_with(g, "text", &[("x", "212"), ("y", "136"), ("font-size", "20")]);
    dom.text(
        versions,
        &format!("zonks {} · Mermaid syntax {}", env!("CARGO_PKG_VERSION"), crate::MERMAID_SYNTAX_VERSION),
    );
    Ok(dom.document(root, false))
}

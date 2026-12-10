//! The error diagram: a source that is only `error` draws the zonks dragon
//! with a warning badge, "Syntax error in text" and the versions (zonks's own
//! drawing, not Mermaid's bomb). zonks never draws it for a failed parse;
//! those stay errors.

pub(crate) fn svg(id: &str, config: &crate::config::RenderConfig) -> anyhow::Result<String> {
    let id_attr = crate::svg::common::id_attributes(id)?;
    let css = crate::svg::escape(&config.stylesheet(id)?);
    let dragon = super::info::dragon();
    // The badge: an error-coloured disc with a white exclamation mark at the
    // dragon's upper right.
    let badge = "<circle class=\"error-icon\" cx=\"180\" cy=\"36\" r=\"22\"/><rect x=\"176.75\" y=\"21\" width=\"6.5\" height=\"20\" rx=\"3.25\" fill=\"#fff\"/><circle cx=\"180\" cy=\"49\" r=\"3.75\" fill=\"#fff\"/>";
    Ok(format!(
        "<svg{id_attr} width=\"100%\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 640 200\" style=\"max-width: 640px;\" role=\"graphics-document document\" aria-roledescription=\"error\"><style>{css}</style><g>{dragon}{badge}<text class=\"error-text\" x=\"212\" y=\"96\" font-size=\"36\">Syntax error in text</text><text x=\"212\" y=\"136\" font-size=\"20\">zonks {} · Mermaid syntax {}</text></g></svg>",
        env!("CARGO_PKG_VERSION"),
        crate::MERMAID_SYNTAX_VERSION
    ))
}

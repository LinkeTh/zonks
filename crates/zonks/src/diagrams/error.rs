//! The error diagram: a source that is only `error` draws the zonks dragon
//! with a warning badge, "Syntax error in text" and the versions (zonks's own
//! drawing, not Mermaid's bomb). zonks never draws it for a failed parse;
//! those stay errors.
use crate::output::Rendered;
use crate::output::dom::Dom;
use crate::output::paint::Paint;
use crate::theme::stylesheet::variable;
use anyhow::Result;

/// The theme values the drawing reads (`styles.ts`'s shared rules).
struct Theme {
    error_bkg: String,
    error_text: String,
}

impl Theme {
    fn of(config: &serde_json::Value) -> Result<Self> {
        Ok(Self {
            error_bkg: variable(config, "errorBkgColor").map_err(anyhow::Error::msg)?,
            error_text: variable(config, "errorTextColor").map_err(anyhow::Error::msg)?,
        })
    }

    /// `.error-icon{fill:${errorBkgColor};}`
    fn icon(&self) -> Paint {
        Paint::checked(&[("fill", &self.error_bkg)])
    }

    /// `.error-text{fill:${errorTextColor};stroke:${errorTextColor};}`
    fn text(&self) -> Paint {
        Paint::checked(&[("fill", &self.error_text), ("stroke", &self.error_text)])
    }
}

pub(crate) fn render(id: &str, config: &crate::config::RenderConfig) -> Result<Rendered> {
    let cfg = &config.resolved.config;
    let theme = Theme::of(cfg)?;
    let scoped = crate::diagrams::document::scoped_without_default_id(id, cfg);
    let mut dom = crate::diagrams::document::svg_root_without_default_id(id)?;
    let root = Dom::ROOT;
    dom.attrs(
        root,
        &[
            ("width", "100%"),
            ("xmlns", "http://www.w3.org/2000/svg"),
            ("viewBox", "0 0 640 200"),
            ("style", "max-width: 640px;"),
        ],
    );
    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        cfg,
        (id, "mermaid mermaid-error", "error"),
        "",
        "",
        scoped.then_some(&Paint::default()),
    )?;
    let g = dom.append(root, "g");
    super::info::append_dragon(&mut dom, g);
    // The badge: an error-coloured disc with a white exclamation mark at the
    // dragon's upper right.
    let icon = dom.append_with(g, "circle", &[("class", "error-icon"), ("cx", "180"), ("cy", "36"), ("r", "22")]);
    if scoped {
        theme.icon().write(&mut dom, icon, None);
    }
    dom.append_with(
        g,
        "rect",
        &[
            ("x", "176.75"),
            ("y", "21"),
            ("width", "6.5"),
            ("height", "20"),
            ("rx", "3.25"),
            ("fill", "#fff"),
        ],
    );
    dom.append_with(g, "circle", &[("cx", "180"), ("cy", "49"), ("r", "3.75"), ("fill", "#fff")]);
    let message = dom.append_with(g, "text", &[("class", "error-text"), ("x", "212"), ("y", "96"), ("font-size", "36")]);
    if scoped {
        theme.text().write(&mut dom, message, None);
    }
    dom.text(message, "Syntax error in text");
    let versions = dom.append_with(g, "text", &[("x", "212"), ("y", "136"), ("font-size", "20")]);
    dom.text(
        versions,
        &format!("zonks {} · Mermaid syntax {}", env!("CARGO_PKG_VERSION"), crate::MERMAID_SYNTAX_VERSION),
    );
    Ok(dom.document(root, false))
}

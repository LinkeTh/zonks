//! The event model's paint (Mermaid 13): its `styles.js` has no rules of
//! its own (its painters write their colours as attributes); the shared
//! rules' paint (the root's: `document::mermaid13_root`) and our rule for
//! the native themes are written by the painters.
use crate::output::paint::Paint;
use crate::theme::stylesheet::{nested_svg_paint, variable};
use anyhow::Result;
use serde_json::Value;

/// The paint of a render, computed once.
pub(super) struct Paints {
    /// Ours for the native themes (`families::styles`), whose text colour
    /// HTML text would inherit: `.em-box{color:${textColor};}`; empty
    /// for the other themes.
    pub(super) em_box: Paint,
    /// The shared rule on nested `<svg>`s (label icons).
    pub(super) svg: Paint,
}

impl Paints {
    pub(super) fn of(cfg: &Value) -> Result<Self> {
        let mut em_box = Paint::default();
        if crate::theme::native_variables(cfg).is_some() {
            let color = variable(cfg, "textColor").map_err(anyhow::Error::msg)?;
            em_box = Paint::checked(&[("color", color)]);
        }
        Ok(Self {
            em_box,
            svg: nested_svg_paint(cfg).map_err(anyhow::Error::msg)?,
        })
    }
}

#[cfg(test)]
mod tests;

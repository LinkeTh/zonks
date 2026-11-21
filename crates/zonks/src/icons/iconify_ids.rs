//! The ids inside bundled icon templates (gradients, masks and the like):
//! each placeholder becomes the diagram's id, `-icon-` and a per-render
//! counter, so icons never share ids within or across SVGs (Iconify derives
//! them from the clock and `Math.random`).
use anyhow::{Context, Result};
use std::cell::Cell;

pub(crate) struct State {
    prefix: String,
    counter: Cell<usize>,
}
impl State {
    /// The ids of one render whose SVG has the id `svg_id`.
    pub(crate) fn new(svg_id: &str) -> Self {
        Self {
            prefix: format!("{svg_id}-icon-"),
            counter: Cell::new(0),
        }
    }
    pub(crate) fn render(&self, template: &str, ids: usize) -> Result<String> {
        let first = self.counter.get();
        let next = first.checked_add(ids).context("icon id counter overflow")?;
        self.counter.set(next);
        let mut out = template.to_string();
        for i in 0..ids {
            let placeholder = format!("MERMAID_NATIVE_ICON_ID_{i}_END");
            anyhow::ensure!(out.contains(&placeholder), "missing source icon ID template");
            out = out.replace(&placeholder, &format!("{}{}", self.prefix, first + i));
        }
        Ok(out)
    }
}
pub(crate) fn icon(assets: &serde_json::Value, name: &str, size: u32, state: &State) -> Result<String> {
    let asset = assets.get(format!("{name}-{size}")).context("unsupported architecture icon")?;
    state.render(
        asset["svg"].as_str().context("icon SVG template")?,
        asset["ids"].as_u64().context("icon ID count")? as usize,
    )
}

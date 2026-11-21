//! Diagram families: parsers, layouts and SVG serializers, one module per family.
pub(crate) mod agentflow;
pub(crate) mod architecture;
pub(crate) mod block;
pub(crate) mod c4;
pub(crate) mod class;
pub(crate) mod cynefin;
pub(crate) mod document;
pub(crate) mod er;
pub(crate) mod eventmodeling;
pub(crate) mod flowchart;
pub(crate) mod gantt;
pub(crate) mod git;
pub(crate) mod graph;
pub(crate) mod info;
pub(crate) mod ishikawa;
pub(crate) mod journey;
pub(crate) mod kanban;
pub(crate) mod mindmap;
pub(crate) mod packet;
pub(crate) mod pie;
pub(crate) mod quadrant;
pub(crate) mod radar;
pub(crate) mod railroad;
pub(crate) mod requirement;
pub(crate) mod sankey;
pub(crate) mod sequence;
pub(crate) mod state;
pub(crate) mod timeline;
pub(crate) mod treemap;
pub(crate) mod treeview;
pub(crate) mod usecase;
pub(crate) mod venn;
pub(crate) mod wardley;
pub(crate) mod xychart;

/// The pixel size of a theme font size (`17px`, or a bare `17`).
pub(crate) fn theme_px(vars: &serde_json::Value, key: &str) -> anyhow::Result<f64> {
    use anyhow::Context;
    let s = vars[key].as_str().with_context(|| format!("themeVariables.{key}"))?;
    s.strip_suffix("px")
        .unwrap_or(s)
        .trim()
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite() && *n > 0.0)
        .with_context(|| format!("themeVariables.{key} {s:?} is not implemented"))
}

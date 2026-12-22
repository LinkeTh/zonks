//! Diagram families: parsers, layouts and SVG serializers, one module per family.
pub(crate) mod agentflow;
pub(crate) mod architecture;
pub(crate) mod block;
pub(crate) mod c4;
pub(crate) mod class;
pub(crate) mod cynefin;
pub(crate) mod document;
pub(crate) mod er;
pub(crate) mod error;
pub(crate) mod eventmodeling;
pub(crate) mod flowchart;
pub(crate) mod gantt;
pub(crate) mod git;
pub(crate) mod graph;
pub(crate) mod info;
pub(crate) mod ishikawa;
pub(crate) mod journey;
pub(crate) mod json;
pub(crate) mod kanban;
pub(crate) mod label;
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

/// The pixel size of a theme font size (`17px`, or a bare `17`); `default`
/// for anything else. The stylesheet writes the same size
/// ([`px_size_css`]), so measuring and drawing agree.
pub(crate) fn theme_px(vars: &serde_json::Value, key: &str, default: f64) -> f64 {
    px_size(vars.get(key)).unwrap_or(default)
}

/// A font size in pixels (`17px`, or a bare `17` as text or number), if it
/// is one.
pub(crate) fn px_size(value: Option<&serde_json::Value>) -> Option<f64> {
    value
        .and_then(|v| match v {
            serde_json::Value::String(s) => s.strip_suffix("px").unwrap_or(s).trim().parse().ok(),
            v => v.as_f64(),
        })
        .filter(|n: &f64| n.is_finite() && *n > 0.0)
}

/// [`theme_px`] as the stylesheet writes it.
pub(crate) fn px_size_css(value: Option<&serde_json::Value>, default: f64) -> String {
    format!("{}px", crate::svg::common::number(px_size(value).unwrap_or(default)))
}

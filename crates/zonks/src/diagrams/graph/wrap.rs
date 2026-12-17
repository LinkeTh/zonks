//! Label wrap widths of the graph families where the user set no wrapping
//! key: labels grow with their text up to zonks' cap
//! ([`crate::config::zonks_defaults::graph_wrap_cap`]) instead of wrapping
//! at Mermaid's width. A key the user set keeps Mermaid's reading.
use super::data::LayoutNode;
use crate::config::RenderConfig;
use crate::config::zonks_defaults::{GRAPH_EDGE_WRAP, graph_wrap_cap};
use serde_json::Value;

/// The diagram's font size (`themeVariables.fontSize`, "16px" or 16), or
/// Mermaid's 16 when unreadable.
fn font_size(config: &RenderConfig) -> f64 {
    let size = &config.resolved.config["themeVariables"]["fontSize"];
    size.as_f64()
        .or_else(|| size.as_str().and_then(|s| s.trim().trim_end_matches("px").parse().ok()))
        .filter(|s: &f64| s.is_finite() && *s > 0.0)
        .unwrap_or(16.0)
}

/// The wrap width of labels that read the configuration key `key`, whose
/// Mermaid default is `mermaid` px: `None` when the user set the key
/// (Mermaid's reading of it applies), else zonks' cap.
pub(crate) fn node_wrapping(config: &RenderConfig, key: &str, mermaid: f64) -> Option<f64> {
    (!config.explicit().contains(key)).then(|| graph_wrap_cap(mermaid, font_size(config)))
}

/// The wrap width of edge labels (Mermaid: `createText`'s 200, no key).
pub(crate) fn edge_wrapping(config: &RenderConfig) -> f64 {
    graph_wrap_cap(GRAPH_EDGE_WRAP, font_size(config))
}

/// Labels of `nodes` that wrap at the family key `key` (a `wrappingWidth`
/// the family's database set from it) wrap at [`node_wrapping`]'s cap
/// unless the user set the key.
pub(crate) fn grow_node_labels(nodes: &mut [LayoutNode], config: &RenderConfig, key: &str, mermaid: f64) {
    if let Some(cap) = node_wrapping(config, key, mermaid) {
        for wrapping in nodes.iter_mut().filter_map(|n| n.wrapping_width.as_mut()) {
            *wrapping = Value::from(cap);
        }
    }
}

#[cfg(test)]
mod tests;

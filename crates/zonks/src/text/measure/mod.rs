//! Native text measurement: a text's width is the sum of its shaped glyph
//! advances (HarfRust, kerning on) in `f64`; vertical metrics come from
//! the face's ascender, descender and line gap. Lines wrap greedily at
//! line-break opportunities.
mod html;
mod lines;
mod mermaid_utils;
mod metrics;
mod shaping;
mod svg_box;

#[cfg(test)]
pub(crate) use html::wrap;
pub(crate) use html::{HtmlBlock, HtmlLayout, HtmlLine, LineHeight, OBJECT, ObjectSize, Script, TextStyle, WhiteSpace};
pub(crate) use lines::{boxed_label, clamped_boxed_label, html_blocks_text, html_text_label, inline_html_lines};
pub(crate) use mermaid_utils::{calculate_text_dimensions, split_line_breaks, wrap_label};
pub(crate) use metrics::{ascent_descent, dominant_baseline_shift, normal_line_spacing, script_rise, x_height};
pub(crate) use shaping::{FontRun, advance, cluster_start, font_runs};
pub(crate) use svg_box::{LineEdges, svg_collapse, svg_line_edges, svg_line_edges_pre, svg_text_box_at};

#[cfg(test)]
mod tests;

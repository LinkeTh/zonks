//! An embedded diagram block's frame ([`crate::diagrams::graph::embed`]):
//! the node's own fill and stroke as a frame, the title band (its label is
//! painted with the node's label), an opaque panel in `embedBkg` and the
//! inner diagram's nested `<svg>` at its natural size, or a folded block's
//! divider and type. The host's rules paint the frame, the title and a
//! folded block's content, never the panel and the diagram
//! (`Style::paint_embedded`).
use super::labels::append_html_label;
use crate::diagrams::graph::embed;
use crate::diagrams::graph::measure::EmbedPaint;
use crate::output::dom::{Dom, NodeId};
use crate::svg::common::number as n;
use anyhow::Result;

/// Appends block `e`'s frame and content to the node group `g`; `styles`
/// are the node's (`class`, `classDef`, `style`), which colour the frame.
pub(super) fn paint(dom: &mut Dom, g: NodeId, styles: &str, e: &EmbedPaint) -> Result<()> {
    let (_, inset) = embed::spacing();
    let (w, h) = (e.w, e.h);
    let frame = dom.append_with(
        g,
        "rect",
        &[
            ("class", "basic label-container embed-frame"),
            ("style", styles),
            ("x", &n(-w / 2.0)),
            ("y", &n(-h / 2.0)),
            ("width", &n(w)),
            ("height", &n(h)),
        ],
    );
    if e.rx > 0.0 {
        dom.attrs(frame, &[("rx", &n(e.rx)), ("ry", &n(e.rx))]);
    }
    // The content's top, about the measured height (a grown frame keeps
    // the title and the content where they were measured).
    let top = -e.base_h / 2.0 + if e.strip > 0.0 { e.strip } else { inset };
    let bottom = h / 2.0 - inset;
    if let Some(inner) = &e.inner {
        let panel_rx = (e.rx - inset).max(0.0);
        let panel = dom.append_with(
            g,
            "rect",
            &[
                ("class", "embed-panel"),
                ("x", &n(-w / 2.0 + inset)),
                ("y", &n(top)),
                ("width", &n(w - 2.0 * inset)),
                ("height", &n((bottom - top).max(0.0))),
                // Its whole paint (`Style::paint_embedded`).
                ("style", &format!("fill: {}; stroke: none;", e.panel)),
            ],
        );
        if panel_rx > 0.0 {
            dom.attrs(panel, &[("rx", &n(panel_rx)), ("ry", &n(panel_rx))]);
        }
        let at = dom.append_with(
            g,
            "g",
            &[
                ("class", "embedded-diagram"),
                ("transform", &format!("translate({}, {})", n(-inner.width / 2.0), n(top))),
            ],
        );
        dom.append_raw(at, inner.markup.clone());
    }
    if let Some(kind) = &e.kind {
        if e.strip > 0.0 {
            dom.append_with(
                g,
                "line",
                &[
                    ("class", "embed-divider"),
                    ("x1", &n(-w / 2.0 + inset)),
                    ("y1", &n(top)),
                    ("x2", &n(w / 2.0 - inset)),
                    ("y2", &n(top)),
                    ("stroke", "currentColor"),
                    ("stroke-dasharray", "3, 3"),
                ],
            );
        }
        let y = (top + e.base_h / 2.0 - inset) / 2.0 - kind.height / 2.0;
        let group = dom.append_with(
            g,
            "g",
            &[
                ("class", "label embed-type"),
                ("transform", &format!("translate({}, {})", n(-kind.width / 2.0), n(y))),
            ],
        );
        append_html_label(dom, group, kind, "nodeLabel", crate::output::svg_text::Background::None, "")?;
    }
    Ok(())
}

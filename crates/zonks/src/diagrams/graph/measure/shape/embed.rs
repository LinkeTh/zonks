//! Embedded diagram blocks ([`crate::diagrams::graph::embed`]): a frame
//! the size of its diagram (or, folded, of its type) with the title in a
//! band at the top.
use super::super::style::styles_to_strings;
use super::super::{EmbedPaint, Measure, MeasuredNode, Outline, Painted};
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::embed::{self, EmbedNode};
use anyhow::Result;

impl Measure<'_> {
    /// A block node: the title (the node's label) and the inner diagram's
    /// natural size, or a folded block's type, inside the frame.
    pub(in super::super) fn embed_node(&self, node: &LayoutNode, content: &EmbedNode) -> Result<MeasuredNode> {
        let titled = !node.label.trim().is_empty();
        let label = self.label(node, true)?;
        let title = titled.then_some((label.width, label.height));
        let (pad, inset) = embed::spacing();
        let (inner, kind) = match content {
            EmbedNode::Open(inner) => (Some(inner.clone()), None),
            EmbedNode::Folded(kind) => {
                let type_node = LayoutNode {
                    label: kind.to_uppercase(),
                    label_type: "text".into(),
                    css_styles: None,
                    css_compiled_styles: vec![],
                    ..node.clone()
                };
                (None, Some(self.label(&type_node, true)?))
            }
        };
        let content_size = match (&inner, &kind) {
            (Some(inner), _) => (inner.width, inner.height),
            (None, Some(kind)) => (kind.width + 2.0 * inset, kind.height + 2.0 * inset),
            (None, None) => (0.0, 0.0),
        };
        let (w, h, strip) = embed::frame_size(content_size, title);
        let theme = &self.config["themeVariables"];
        let panel = [&theme["embedBkg"], &theme["background"]]
            .into_iter()
            .find(|v| crate::config::js::truthy(v))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("white")
            .to_owned();
        let label_translate = (-label.width / 2.0, -h / 2.0 + pad);
        let (label_styles, node_styles) = styles_to_strings(node);
        Ok(MeasuredNode {
            width: w,
            height: h,
            outline: Outline::Rect,
            bbox: crate::svg::Bounds {
                x: -w / 2.0,
                y: -h / 2.0,
                w,
                h,
            },
            painted: Painted::Embed(Box::new(EmbedPaint {
                w,
                h,
                base_h: h,
                strip,
                rx: node.rx.unwrap_or(0.0),
                panel,
                inner,
                kind,
            })),
            label,
            label_translate,
            label_tight: false,
            label_class: "label",
            ornament: None,
            color_slot: true,
            color_slot_after_look: false,
            label_background: crate::output::svg_text::Background::None,
            group_class: None,
            labelled: titled,
            label_styles,
            node_styles,
        })
    }
}

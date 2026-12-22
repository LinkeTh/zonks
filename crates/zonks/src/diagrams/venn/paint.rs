//! The venn diagram's paint, written by the painter (Mermaid 13's SVG, jdi
//! #697): the theme values `diagrams/venn/styles.ts` fills in, read once
//! per render into [`Paints`], and its rules as one paint per element kind.
//! The renderer sets inline styles as `vennRenderer.ts` does (the
//! restyling of the areas comes after they are drawn); each element's
//! paint is written once it is final ([`Paints::area`] and the others).
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{Paint, inline_styles};
use anyhow::Result;
use serde_json::Value;

/// The paint of each element kind a venn render draws.
pub(super) struct Paints {
    /// `svg` rule of `styles.ts`: an inline icon's `<svg>`.
    nested_svg: Paint,
    title: Paint,
    circle_text: Paint,
    intersection_text: Paint,
    text_node: Paint,
}

impl Paints {
    pub(super) fn new(cfg: &Value) -> Result<Self> {
        let tv = cfg.get("themeVariables");
        let var = |key: &str| crate::config::js::string_opt(tv.and_then(|v| v.get(key)));
        let family = var("fontFamily");
        Ok(Self {
            nested_svg: crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?,
            title: title(&var("vennTitleTextColor"), &family)?,
            circle_text: circle_text(&family)?,
            intersection_text: intersection_text(&var("vennSetTextColor"), &family)?,
            text_node: text_node(&family, &var("vennSetTextColor"))?,
        })
    }

    /// The title (`.venn-title`): a `<text>`, or the group of a label with
    /// inline boxes.
    pub(super) fn title(&self, dom: &mut Dom, node: NodeId) {
        inline_styles(dom, node, &|_, n| (n == node).then(|| self.title.clone()));
        self.inner(dom, node, None);
    }

    /// An area's path and label (`.venn-circle text`,
    /// `.venn-intersection text`) once restyled: each `<text>` of the label
    /// under its own inline style.
    pub(super) fn area(&self, dom: &mut Dom, (path, label): (NodeId, NodeId), circle: bool) {
        inline_styles(dom, path, &|_, _| None);
        let text = if circle { &self.circle_text } else { &self.intersection_text };
        inline_styles(dom, label, &|dom, n| match dom.tag(n) {
            Some("text") => Some(text.clone()),
            Some("svg") => Some(self.nested_svg.clone()),
            _ => None,
        });
    }

    /// A text node's label (`.venn-text-node` on the elements
    /// `output::svg_text` gives that class), or the group of a label with
    /// inline boxes, which no rule reaches.
    pub(super) fn text_node(&self, dom: &mut Dom, node: NodeId) {
        inline_styles(dom, node, &|dom, n| {
            if dom.tag(n) == Some("svg") {
                return Some(self.nested_svg.clone());
            }
            dom.get_attr(n, "class")
                .is_some_and(|c| c.split_ascii_whitespace().any(|c| c == "venn-text-node"))
                .then(|| self.text_node.clone())
        });
    }

    /// The descendants of a label (`text`: the paint of its texts).
    fn inner(&self, dom: &mut Dom, node: NodeId, text: Option<&Paint>) {
        let children: Vec<NodeId> = dom.children(node).to_vec();
        for child in children {
            inline_styles(dom, child, &|dom, n| match dom.tag(n) {
                Some("svg") => Some(self.nested_svg.clone()),
                Some("text") => text.cloned(),
                _ => None,
            });
        }
    }
}

/// `.venn-title{font-size:32px;fill:${vennTitleTextColor};font-family:${fontFamily};}`
fn title(color: &str, family: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("font-size", "32px"), ("fill", color), ("font-family", family)]))
}

/// `.venn-circle text{font-size:48px;font-family:${fontFamily};}`
fn circle_text(family: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("font-size", "48px"), ("font-family", family)]))
}

/// `.venn-intersection text{font-size:48px;fill:${vennSetTextColor};font-family:${fontFamily};}`
fn intersection_text(color: &str, family: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("font-size", "48px"), ("fill", color), ("font-family", family)]))
}

/// `.venn-text-node{font-family:${fontFamily};color:${vennSetTextColor};}`
fn text_node(family: &str, color: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("font-family", family), ("color", color)]))
}

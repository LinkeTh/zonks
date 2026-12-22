//! The Sankey diagram's paint, written by the painter (Mermaid 13's SVG,
//! jdi #697): the theme values `diagrams/sankey/styles.js` fills in, read
//! once per render into [`Theme`], and its rules as one paint per element
//! kind.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{Paint, inline_styles, label};
use crate::theme::vars::{or, s as text, to_string};
use anyhow::Result;
use serde_json::Value;

/// The paint of each element kind a Sankey render draws.
pub(super) struct Theme {
    /// `svg` rule of `styles.ts`: an inline icon's `<svg>`.
    nested_svg: Paint,
    node_labels: Paint,
    label_bg: Paint,
    label_fg: Paint,
    node_rect: Paint,
    link: Paint,
}

impl Theme {
    pub(super) fn new(cfg: &Value) -> Result<Self> {
        let tv = cfg.get("themeVariables");
        let var = |key: &str| tv.and_then(|v| v.get(key)).cloned();
        let halo = to_string(&or(or(var("mainBkg"), var("background")), text("#fff")));
        let family = to_string(&var("fontFamily"));
        Ok(Self {
            nested_svg: crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?,
            node_labels: node_labels(&family)?,
            label_bg: label_bg(&halo)?,
            label_fg: label_fg(&to_string(&var("textColor")))?,
            node_rect: node_rect()?,
            link: link()?,
        })
    }

    /// `.node rect`.
    pub(super) fn node_rect(&self, dom: &mut Dom, node: NodeId) {
        self.node_rect.write(dom, node, None);
    }

    /// `.node-labels`.
    pub(super) fn node_labels(&self, dom: &mut Dom, node: NodeId) {
        self.node_labels.write(dom, node, None);
    }

    /// A label (`<text>`, or the group of a label with inline boxes) with
    /// its class (`.sankey-label-bg`, `.sankey-label-fg`, or none); a label
    /// with inline boxes keeps its own text paint (inline styles of
    /// `output::svg_text`, written as attributes), its icons' `<svg>`s the
    /// `svg` rule's.
    pub(super) fn label(&self, dom: &mut Dom, node: NodeId, class: Option<&str>) {
        match class {
            Some("sankey-label-bg") => self.label_bg.write(dom, node, None),
            Some("sankey-label-fg") => self.label_fg.write(dom, node, None),
            _ => {}
        }
        label(dom, node, &self.nested_svg);
    }

    /// `.link`, under the group's own `mix-blend-mode`.
    pub(super) fn link(&self, dom: &mut Dom, node: NodeId) {
        inline_styles(dom, node, &|_, n| (n == node).then(|| self.link.clone()));
    }
}

/// `.node-labels{font-family:${fontFamily};}` (and `.label{font-family}`,
/// which no element of ours takes).
fn node_labels(family: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("font-family", family)]))
}

/// `.sankey-label-bg{stroke:${halo};stroke-width:4px;stroke-linejoin:round;paint-order:stroke;}`,
/// `halo` the theme's `mainBkg || background || '#fff'`.
fn label_bg(halo: &str) -> Result<Paint> {
    Ok(Paint::theme(&[
        ("stroke", halo),
        ("stroke-width", "4px"),
        ("stroke-linejoin", "round"),
        ("paint-order", "stroke"),
    ]))
}

/// `.sankey-label-fg{fill:${textColor};}`
fn label_fg(color: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("fill", color)]))
}

/// `.node rect{shape-rendering:crispEdges;}`
fn node_rect() -> Result<Paint> {
    Ok(Paint::theme(&[("shape-rendering", "crispEdges")]))
}

/// `.link{fill:none;stroke-opacity:0.5;mix-blend-mode:multiply;}`
fn link() -> Result<Paint> {
    Ok(Paint::theme(&[
        ("fill", "none"),
        ("stroke-opacity", "0.5"),
        ("mix-blend-mode", "multiply"),
    ]))
}

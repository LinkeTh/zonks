//! The treemap's paint, written by the painter (Mermaid 13's SVG, jdi
//! #697): the theme values `diagrams/treemap/styles.ts` fills in (the
//! theme's colours under the diagram's `treemap` options), and the user's
//! class definitions, read once per render into [`Theme`], and its rules
//! as one paint per element kind. The renderer writes its inline styles as
//! `renderer.ts` does; each element's paint layers them over the theme's
//! and the classes' ([`Theme::leaf_child`]).
use crate::diagrams::graph::measure::is_label_style;
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{Paint, inline_styles};
use crate::theme::stylesheet::{clean_and_merge, default_theme_under_config, field};
use crate::theme::vars::{nullish, to_string};
use anyhow::Result;
use serde_json::{Value, json};

/// A class definition's paint: on the box of a leaf of the class
/// (`.class > *`), of it what a label and a value take (its label styles: a
/// class's `fill`, `stroke` and `opacity` paint the box only, as in Mermaid
/// 13), and on its label text's runs (`.class tspan`).
struct Class {
    id: String,
    shapes: Paint,
    labels: Paint,
    texts: Paint,
}

/// The theme values and class paints a treemap render reads.
pub(super) struct Theme {
    /// `svg` rule of `styles.ts`: an inline icon's `<svg>`.
    nested_svg: Paint,
    /// The native themes' opaque section and leaf boxes.
    opaque: Option<Paint>,
    section_node: Paint,
    leaf_node: Paint,
    label: Paint,
    value: Paint,
    title: Paint,
    classes: Vec<Class>,
}

impl Theme {
    /// The record of `cfg`; `scoped`: whether the svg has the id the
    /// stylesheet's rules were scoped by (without it, none paints).
    pub(super) fn new(cfg: &Value, classes: &[crate::theme::classes::ClassDef], scoped: bool) -> Result<Self> {
        let theme = default_theme_under_config(cfg).map_err(anyhow::Error::msg)?;
        let defaults = json!({
            "sectionStrokeColor": "black",
            "sectionStrokeWidth": "1",
            "sectionFillColor": "#efefef",
            "leafStrokeColor": "black",
            "leafStrokeWidth": "1",
            "leafFillColor": "#efefef",
            "labelFontSize": "12px",
            "valueFontSize": "10px",
            "titleFontSize": "14px",
        });
        let options = clean_and_merge(Some(&defaults), cfg.get("themeVariables").and_then(|v| v.get("treemap")));
        let pick = |key: &str, theme_key: &str| to_string(&nullish(options.get(key).cloned(), theme.get(theme_key).cloned()));
        let o = |key: &str| field(&options, key);
        // `cssImportantStyles`' rules of the class definitions.
        crate::theme::classes::warn_split_values(classes);
        crate::theme::classes::warn_unsupported_declarations(classes);
        // Each declaration as the stylesheet carried it, `!important` kept.
        let important = |declarations: &[(String, String, bool)]| -> Result<Paint> {
            let of = |flag: bool| {
                let values: Vec<(&str, &str)> = declarations
                    .iter()
                    .filter(|(_, _, i)| *i == flag)
                    .map(|(p, v, _)| (p.as_str(), v.as_str()))
                    .collect();
                Paint::theme(&values)
            };
            Ok(of(false).over(&of(true).important()))
        };
        let classes = crate::theme::classes::class_declarations(classes)
            .map_err(anyhow::Error::msg)?
            .into_iter()
            .map(|c| {
                let labels: Vec<_> = c.shapes.iter().filter(|(p, _, _)| is_label_style(p)).cloned().collect();
                Ok(Class {
                    labels: important(&labels)?,
                    shapes: important(&c.shapes)?,
                    texts: important(&c.texts)?,
                    id: c.id,
                })
            })
            .collect::<Result<_>>()?;
        if !scoped {
            return Ok(Self {
                nested_svg: Paint::default(),
                opaque: None,
                section_node: Paint::default(),
                leaf_node: Paint::default(),
                label: Paint::default(),
                value: Paint::default(),
                title: Paint::default(),
                classes: vec![],
            });
        }
        Ok(Self {
            nested_svg: crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?,
            opaque: crate::theme::native_variables(cfg).map(|_| opaque()).transpose()?,
            section_node: node(&o("sectionStrokeColor"), &o("sectionStrokeWidth"), &o("sectionFillColor"))?,
            leaf_node: node(&o("leafStrokeColor"), &o("leafStrokeWidth"), &o("leafFillColor"))?,
            label: text(&pick("labelColor", "textColor"), &o("labelFontSize"))?,
            value: text(&pick("valueColor", "textColor"), &o("valueFontSize"))?,
            title: text(
                &pick("titleColor", "titleColor"),
                &super::title_size_css(&cfg["themeVariables"], &o("titleFontSize")),
            )?,
            classes,
        })
    }

    /// The classes of a class list that define paint, in their
    /// definitions' order (the rules' order in the stylesheet).
    fn classes_of<'a>(&'a self, class_list: &'a str) -> impl Iterator<Item = &'a Class> + 'a {
        self.classes
            .iter()
            .filter(move |c| class_list.split_ascii_whitespace().any(|n| n == c.id))
    }

    /// The title (`.treemapTitle`): a `<text>`, or the group of a label
    /// with inline boxes.
    pub(super) fn title(&self, dom: &mut Dom, node: NodeId) {
        inline_styles(dom, node, &|dom, n| {
            if n == node { Some(self.title.clone()) } else { self.inner(dom, n, None) }
        });
    }

    /// A section's header, title, value or clip rectangle: its own style
    /// only (no rule reaches it).
    pub(super) fn plain(&self, dom: &mut Dom, node: NodeId) {
        inline_styles(dom, node, &|_, _| None);
    }

    /// A section's box (`rect.treemapSection`): the native themes'
    /// `.treemapSection rect.treemapSection{fill-opacity:1;}` under its own
    /// style.
    pub(super) fn section_box(&self, dom: &mut Dom, node: NodeId) {
        inline_styles(dom, node, &|_, n| if n == node { self.opaque.clone() } else { None });
    }

    /// A section label with inline boxes (in its clip group): no rule
    /// reaches it.
    pub(super) fn section_label(&self, dom: &mut Dom, clip: NodeId) {
        inline_styles(dom, clip, &|dom, n| self.inner(dom, n, None));
    }

    /// A leaf's group (`g.treemapNode.treemapLeafGroup` with its class
    /// list): `.treemapNode.section` and `.treemapNode.leaf`, which only a
    /// user class `section` or `leaf` lets it match.
    pub(super) fn leaf_group(&self, dom: &mut Dom, node: NodeId, class_list: &str) {
        let has = |name: &str| class_list.split_ascii_whitespace().any(|c| c == name);
        let mut paint = Paint::default();
        // `.treemapNode.section` comes first in the stylesheet.
        if has("section") {
            paint = paint.over(&self.section_node);
        }
        if has("leaf") {
            paint = paint.over(&self.leaf_node);
        }
        paint.write(dom, node, None);
    }

    /// A child of a leaf's group of kind `kind`: the theme's paint for it,
    /// the leaf's classes' over it (their shape styles on the box, their
    /// text styles on the label and the value), and its own style; a label with inline boxes (`kind` [`LeafChild::Clip`], its
    /// clip group) has the label paint on its group and the classes' text
    /// paint (`.class tspan`) on its runs.
    pub(super) fn leaf_child(&self, dom: &mut Dom, node: NodeId, kind: LeafChild, class_list: &str) {
        let mut paint = match kind {
            LeafChild::Rect => self.opaque.clone().unwrap_or_default(),
            LeafChild::Label => self.label.clone(),
            LeafChild::Value => self.value.clone(),
            LeafChild::Clip | LeafChild::ClipPath => Paint::default(),
        };
        for class in self.classes_of(class_list) {
            paint = paint.over(match kind {
                LeafChild::Rect | LeafChild::ClipPath => &class.shapes,
                LeafChild::Label | LeafChild::Value | LeafChild::Clip => &class.labels,
            });
        }
        let texts = self.classes_of(class_list).fold(Paint::default(), |p, c| p.over(&c.texts));
        inline_styles(dom, node, &|dom, n| {
            if n == node {
                Some(paint.clone())
            } else if kind == LeafChild::Clip && dom.parent(n) == Some(node) {
                Some(self.label.clone())
            } else {
                self.inner(dom, n, Some(&texts))
            }
        });
    }

    /// The paint of an element inside a label (`tspans`: the classes'
    /// text paint), its icons' `<svg>`s the `svg` rule's.
    fn inner(&self, dom: &Dom, n: NodeId, tspans: Option<&Paint>) -> Option<Paint> {
        match dom.tag(n) {
            Some("svg") => Some(self.nested_svg.clone()),
            Some("tspan") => tspans.cloned(),
            _ => None,
        }
    }
}

/// What a leaf group holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LeafChild {
    /// `rect.treemapLeaf`.
    Rect,
    /// The `clipPath`.
    ClipPath,
    /// `text.treemapLabel`.
    Label,
    /// `text.treemapValue`.
    Value,
    /// The clip group of a label with inline boxes.
    Clip,
}

/// `.treemapSection rect.treemapSection,.treemapLeafGroup rect.treemapLeaf{fill-opacity:1;}`
/// (native themes only).
fn opaque() -> Result<Paint> {
    Ok(Paint::theme(&[("fill-opacity", "1")]))
}

/// `.treemapNode.section{stroke:${sectionStrokeColor};stroke-width:${sectionStrokeWidth};fill:${sectionFillColor};}`
/// and `.treemapNode.leaf{…}` with the leaf values.
fn node(stroke: &str, width: &str, fill: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("stroke", stroke), ("stroke-width", width), ("fill", fill)]))
}

/// `.treemapLabel{fill:${label};font-size:${labelFontSize};}`, and the
/// value's and the title's alike.
fn text(fill: &str, size: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("fill", fill), ("font-size", size)]))
}

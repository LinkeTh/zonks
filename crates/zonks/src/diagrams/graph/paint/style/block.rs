//! Block diagrams' rules (`diagrams/block/styles.ts`,
//! `theme/stylesheet/families/block.rs`) per element kind.
use super::state::StatePlace;
use super::{Layers, Paint, Style, has};
use crate::theme::stylesheet::{Options, fade, filled};
use crate::theme::vars::{Key, Res, nullish, or, to_string};

/// The block rules with their values filled in; each field names its rule.
#[derive(Default)]
pub(super) struct BlockRules {
    /// `genColor`: `[data-look][data-color-id="color-N"].node rect.composite{stroke;fill}`.
    slots: Vec<Paint>,
    /// `.label{font-family:${fontFamily};color:${text}}`.
    label: Paint,
    /// `.cluster-label text{fill:${titleColor}}`, `.cluster text{fill:${titleColor}}`.
    title_text: Paint,
    /// `.label text,span{fill:${text};color:${text}}`.
    label_text: Paint,
    /// `.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${strokeWidth ?? 1}px}`.
    node_shape: Paint,
    /// `.flowchart-label text{text-anchor:middle}`.
    flowchart_label_text: Paint,
    /// `.node.clickable{cursor:pointer}`.
    clickable: Paint,
    /// `.arrowheadPath{fill:${arrowheadColor}}`.
    arrowhead_path: Paint,
    /// `.flowchart-link{stroke:${lineColor};fill:none}`.
    pub(super) link: Paint,
    /// `.edgePaths .path{stroke:${lineColor};stroke-width:2.0px}`.
    pub(super) edge_paths_path: Paint,
    /// `.edgeLabel rect{opacity:0.5;background-color:…;fill:${edgeLabelBackground}}`.
    edge_label_rect: Paint,
    /// `.node .cluster{fill:${clusterFill};stroke:${clusterStroke};box-shadow:…;stroke-width:1px}`.
    node_cluster: Paint,
}

impl BlockRules {
    pub(super) fn new(o: &Options) -> Res<Self> {
        let var = |name: &str| filled(&o.text(Key::name(name)));
        let text = filled(&to_string(&or(o.get(Key::name("nodeTextColor")), o.get(Key::name("textColor")))))?;
        let stroke = filled(&to_string(&nullish(o.get(Key::name("strokeWidth")), Some(1.into()))))?;
        let line = var("lineColor")?;
        let slots = crate::theme::stylesheet::block_slots(o)?
            .into_iter()
            .map(|(color, fill)| {
                let color = filled(&color)?;
                Ok(match fill {
                    Some(f) => Paint::rule(&[("stroke", &color), ("fill", &filled(&f)?)]),
                    None => Paint::rule(&[("stroke", &color)]),
                })
            })
            .collect::<Res<_>>()?;
        Ok(Self {
            slots,
            label: Paint::rule(&[("font-family", &var("fontFamily")?), ("color", &text)]),
            title_text: Paint::rule(&[("fill", &var("titleColor")?)]),
            label_text: Paint::rule(&[("fill", &text), ("color", &text)]),
            node_shape: Paint::rule(&[
                ("fill", &var("mainBkg")?),
                ("stroke", &var("nodeBorder")?),
                ("stroke-width", &format!("{stroke}px")),
            ]),
            flowchart_label_text: Paint::rule(&[("text-anchor", "middle")]),
            clickable: Paint::rule(&[("cursor", "pointer")]),
            arrowhead_path: Paint::rule(&[("fill", &var("arrowheadColor")?)]),
            link: Paint::rule(&[("stroke", &line), ("fill", "none")]),
            edge_paths_path: Paint::rule(&[("stroke", &line), ("stroke-width", "2.0px")]),
            edge_label_rect: Paint::rule(&[("opacity", "0.5"), ("fill", &var("edgeLabelBackground")?)]),
            node_cluster: Paint::rule(&[
                ("fill", &filled(&fade(&o.text(Key::name("clusterBkg")), 0.5)?)?),
                ("stroke", &filled(&fade(&o.text(Key::name("clusterBorder")), 0.2)?)?),
                (
                    "box-shadow",
                    "rgba(50, 50, 93, 0.25) 0px 13px 27px -5px,rgba(0, 0, 0, 0.3) 0px 8px 16px -8px",
                ),
                ("stroke-width", "1px"),
            ]),
        })
    }
}

impl Style {
    /// The block rules of one element at `place`, in stylesheet order (the
    /// icon styles after them).
    pub(super) fn block_element<'a>(&'a self, tag: &str, classes: &str, shape: Option<&str>, place: StatePlace) -> Layers<'a> {
        let b = self.rules.block.as_deref().expect("block rules");
        let r = &self.rules;
        let mut layers = Layers::default();
        let twin = shape.filter(|t| r.reshapes && super::RESHAPED_TAGS.contains(t));
        let on = |layers: &mut Layers<'a>, tags: &[&str], (x, y): (u8, u8), paint: &'a Paint| {
            if tags.contains(&tag) {
                layers.push((x, y), paint);
            }
            if twin.is_some_and(|t| tags.contains(&t)) {
                layers.push((x + 1, y), paint);
            }
        };
        if let Some(slot) = place.node_slot.and_then(|n| b.slots.get(n))
            && has(classes, "composite")
        {
            on(&mut layers, &["rect"], (3, 1), slot);
        }
        if has(classes, "label") {
            layers.push((1, 0), &b.label);
        }
        if place.in_title && tag == "text" {
            layers.push((1, 1), &b.title_text);
        }
        if place.in_label && tag == "text" {
            layers.push((1, 1), &b.label_text);
        }
        if place.in_node {
            on(&mut layers, &["rect", "circle", "ellipse", "polygon", "path"], (1, 1), &b.node_shape);
        }
        if place.under("flowchart-label") && tag == "text" {
            layers.push((1, 1), &b.flowchart_label_text);
        }
        if has(classes, "node") && has(classes, "clickable") {
            layers.push((2, 0), &b.clickable);
        }
        if has(classes, "arrowheadPath") {
            layers.push((1, 0), &b.arrowhead_path);
        }
        if place.under("edgePaths") && has(classes, "path") {
            layers.push((2, 0), &b.edge_paths_path);
        }
        if has(classes, "flowchart-link") {
            layers.push((1, 0), &b.link);
        }
        if place.in_edge_label {
            on(&mut layers, &["rect"], (1, 1), &b.edge_label_rect);
        }
        if place.in_node && has(classes, "cluster") {
            layers.push((2, 0), &b.node_cluster);
        }
        if place.in_plain_cluster && tag == "text" {
            layers.push((1, 1), &b.title_text);
        }
        // `getIconStyles()`.
        if has(classes, "label-icon") {
            layers.push((1, 0), &r.label_icon);
        }
        if place.in_node && tag == "path" && place.in_label_icon {
            layers.push((2, 1), &r.label_icon_path);
        }
        layers
    }
}

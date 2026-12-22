//! ER diagrams' rules (`diagrams/er/styles.ts`) and requirement diagrams'
//! (`diagrams/requirement/styles.js`) per element kind.
use super::state::StatePlace;
use super::{Layers, Paint, Style, has};
use crate::theme::stylesheet::{Options, filled};
use crate::theme::vars::{Key, Res, nullish, or, to_string};

/// The ER rules with their values filled in; each field names its rule.
#[derive(Default)]
pub(super) struct ErRules {
    /// `genColor`: `[data-look][data-color-id="color-N"].node path`, `… rect`.
    slots: Vec<Paint>,
    /// `.entityBox{fill:${mainBkg};stroke:${nodeBorder}}`.
    entity_box: Paint,
    /// `.relationshipLabelBox{fill:${tertiaryColor};opacity:0.7;background-color:…}`.
    label_box: Paint,
    /// `.relationshipLabelBox rect{opacity:0.5}`.
    label_box_rect: Paint,
    /// `.edgeLabel .label rect{fill:${edgeLabel}}`.
    edge_label_rect: Paint,
    /// `.edgeLabel .label text{fill:${textColor}}`.
    edge_label_text: Paint,
    /// `.edgeLabel .label{fill:${nodeBorder};font-size:14px}`.
    edge_label_label: Paint,
    /// `.label{font-family:${fontFamily};color:${text}}`.
    label: Paint,
    /// `.edge-pattern-dashed{stroke-dasharray:8,8}`.
    dashed: Paint,
    /// `.node rect,.node circle,.node ellipse,.node polygon{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${strokeWidth}}`.
    node_shape: Paint,
    /// `.relationshipLine{stroke:${lineColor};stroke-width:${strokeWidth};fill:none}`.
    line: Paint,
    /// `.marker{fill:none!important;stroke:${lineColor}!important;stroke-width:1}`.
    pub(super) marker: Paint,
    /// `.cluster rect{fill:${clusterFill};stroke:${clusterStroke};stroke-width:1px}`.
    cluster_rect: Paint,
    /// `.cluster text{fill:${title}}`, `.cluster-label text{fill:${title}}`.
    cluster_text: Paint,
}

impl ErRules {
    pub(super) fn new(o: &Options) -> Res<Self> {
        let var = |name: &str| filled(&o.text(Key::name(name)));
        let either = |a: &str, b: &str| filled(&to_string(&nullish(o.get(Key::name(a)), o.get(Key::name(b)))));
        let (_, er_label) = crate::theme::stylesheet::er_labels(o)?;
        let edge_label = match er_label {
            Some(label) => filled(&label)?,
            None => var("edgeLabelBackground")?,
        };
        let width = var("strokeWidth")?;
        let (main, border, line) = (var("mainBkg")?, var("nodeBorder")?, var("lineColor")?);
        let title = either("titleColor", "textColor")?;
        let slots = crate::theme::stylesheet::er_slots(o)?
            .into_iter()
            .map(|(color, fill)| {
                let color = filled(&color)?;
                Ok(match fill {
                    Some(f) => Paint::rule(&[("stroke", &color), ("fill", &filled(&f)?)]),
                    None => Paint::rule(&[("stroke", &color)]),
                })
            })
            .collect::<Res<_>>()?;
        let tertiary = var("tertiaryColor")?;
        Ok(Self {
            slots,
            entity_box: Paint::rule(&[("fill", &main), ("stroke", &border)]),
            label_box: Paint::rule(&[("fill", &tertiary), ("opacity", "0.7")]),
            label_box_rect: Paint::rule(&[("opacity", "0.5")]),
            edge_label_rect: Paint::rule(&[("fill", &edge_label)]),
            edge_label_text: Paint::rule(&[("fill", &var("textColor")?)]),
            edge_label_label: Paint::rule(&[("fill", &border), ("font-size", "14px")]),
            label: Paint::rule(&[
                ("font-family", &var("fontFamily")?),
                (
                    "color",
                    &filled(&to_string(&or(o.get(Key::name("nodeTextColor")), o.get(Key::name("textColor")))))?,
                ),
            ]),
            dashed: Paint::rule(&[("stroke-dasharray", "8,8")]),
            node_shape: Paint::rule(&[("fill", &main), ("stroke", &border), ("stroke-width", &width)]),
            line: Paint::rule(&[("stroke", &line), ("stroke-width", &width), ("fill", "none")]),
            marker: Paint::rule(&[
                ("fill", "none!important"),
                ("stroke", &format!("{line}!important")),
                ("stroke-width", "1"),
            ]),
            cluster_rect: Paint::rule(&[
                ("fill", &either("clusterBkg", "mainBkg")?),
                ("stroke", &either("clusterBorder", "nodeBorder")?),
                ("stroke-width", "1px"),
            ]),
            cluster_text: Paint::rule(&[("fill", &title)]),
        })
    }
}

/// The requirement rules with their values filled in.
#[derive(Default)]
pub(super) struct RequirementRules {
    /// `genColor`: `[data-look][data-color-id="color-N"].node path`, `… rect`.
    slots: Vec<Paint>,
    /// `marker{fill:${relationColor};stroke:${relationColor}}`.
    pub(super) marker: Paint,
    /// `marker.cross{stroke:${lineColor}}`.
    pub(super) marker_cross: Paint,
    /// `.reqBox{fill:${requirementBackground};fill-opacity:1.0;stroke:${requirementBorderColor};stroke-width:${requirementBorderSize}}`.
    req_box: Paint,
    /// `.reqTitle,.reqLabel{fill:${requirementTextColor}}`.
    req_text: Paint,
    /// `.reqLabelBox{fill:${relationLabelBackground};fill-opacity:1.0}`.
    req_label_box: Paint,
    /// `.req-title-line{stroke:${requirementBorderColor};stroke-width:${requirementBorderSize}}`.
    title_line: Paint,
    /// `.relationshipLine{stroke:${relationColor};stroke-width:${strokeWidth}}`.
    line: Paint,
    /// `.relationshipLabel{fill:${relationLabelColor}}`.
    relation_label: Paint,
    /// `.edgeLabel .label rect{fill:${edgeLabelBackground}}`.
    edge_label_rect: Paint,
    /// `.edgeLabel .label text{fill:${relationLabelColor}}`.
    edge_label_text: Paint,
    /// `.divider{stroke:${nodeBorder};stroke-width:1}`.
    divider: Paint,
    /// `.label{font-family:${fontFamily};color:${text}}`.
    label: Paint,
    /// `.label text,span{fill:${text};color:${text}}`.
    label_text: Paint,
}

impl RequirementRules {
    pub(super) fn new(o: &Options) -> Res<Self> {
        let var = |name: &str| filled(&o.text(Key::name(name)));
        let text = filled(&to_string(&or(o.get(Key::name("nodeTextColor")), o.get(Key::name("textColor")))))?;
        let relation = var("relationColor")?;
        let (border, size) = (var("requirementBorderColor")?, var("requirementBorderSize")?);
        let relation_label = var("relationLabelColor")?;
        let slots = crate::theme::stylesheet::requirement_slots(o)?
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
            marker: Paint::rule(&[("fill", &relation), ("stroke", &relation)]),
            marker_cross: Paint::rule(&[("stroke", &var("lineColor")?)]),
            req_box: Paint::rule(&[
                ("fill", &var("requirementBackground")?),
                ("fill-opacity", "1.0"),
                ("stroke", &border),
                ("stroke-width", &size),
            ]),
            req_text: Paint::rule(&[("fill", &var("requirementTextColor")?)]),
            req_label_box: Paint::rule(&[("fill", &var("relationLabelBackground")?), ("fill-opacity", "1.0")]),
            title_line: Paint::rule(&[("stroke", &border), ("stroke-width", &size)]),
            line: Paint::rule(&[("stroke", &relation), ("stroke-width", &var("strokeWidth")?)]),
            relation_label: Paint::rule(&[("fill", &relation_label)]),
            edge_label_rect: Paint::rule(&[("fill", &var("edgeLabelBackground")?)]),
            edge_label_text: Paint::rule(&[("fill", &relation_label)]),
            divider: Paint::rule(&[("stroke", &var("nodeBorder")?), ("stroke-width", "1")]),
            label: Paint::rule(&[("font-family", &var("fontFamily")?), ("color", &text)]),
            label_text: Paint::rule(&[("fill", &text), ("color", &text)]),
        })
    }
}

impl Style {
    /// The ER rules of one element at `place`, in stylesheet order.
    pub(super) fn er_element<'a>(&'a self, tag: &str, classes: &str, shape: Option<&str>, place: StatePlace) -> Layers<'a> {
        let e = self.rules.er.as_deref().expect("ER rules");
        let mut layers = Layers::default();
        let twin = shape.filter(|t| self.rules.reshapes && super::RESHAPED_TAGS.contains(t));
        let on = |layers: &mut Layers<'a>, tags: &[&str], (b, s): (u8, u8), paint: &'a Paint| {
            if tags.contains(&tag) {
                layers.push((b, s), paint);
            }
            if twin.is_some_and(|t| tags.contains(&t)) {
                layers.push((b + 1, s), paint);
            }
        };
        if let Some(slot) = place.node_slot.and_then(|n| e.slots.get(n)) {
            on(&mut layers, &["path"], (3, 1), slot);
            on(&mut layers, &["rect"], (3, 1), slot);
        }
        if has(classes, "entityBox") {
            layers.push((1, 0), &e.entity_box);
        }
        if has(classes, "relationshipLabelBox") {
            layers.push((1, 0), &e.label_box);
        }
        if place.in_relationship_label_box {
            on(&mut layers, &["rect"], (1, 1), &e.label_box_rect);
        }
        if place.in_edge_label && place.in_label {
            on(&mut layers, &["rect"], (2, 1), &e.edge_label_rect);
            if tag == "text" {
                layers.push((2, 1), &e.edge_label_text);
            }
        }
        if place.in_edge_label && has(classes, "label") {
            layers.push((2, 0), &e.edge_label_label);
        }
        if has(classes, "label") {
            layers.push((1, 0), &e.label);
        }
        if has(classes, "edge-pattern-dashed") {
            layers.push((1, 0), &e.dashed);
        }
        if place.in_node {
            on(&mut layers, &["rect", "circle", "ellipse", "polygon"], (1, 1), &e.node_shape);
        }
        if has(classes, "relationshipLine") {
            layers.push((1, 0), &e.line);
        }
        if has(classes, "marker") {
            layers.push((1, 0), &e.marker);
        }
        if place.in_plain_cluster {
            on(&mut layers, &["rect"], (1, 1), &e.cluster_rect);
            if tag == "text" {
                layers.push((1, 1), &e.cluster_text);
            }
        }
        if place.in_title && tag == "text" {
            layers.push((1, 1), &e.cluster_text);
        }
        layers
    }

    /// The requirement rules of one element at `place`, in stylesheet order.
    pub(super) fn requirement_element<'a>(&'a self, tag: &str, classes: &str, shape: Option<&str>, place: StatePlace) -> Layers<'a> {
        let q = self.rules.requirement.as_deref().expect("requirement rules");
        let mut layers = Layers::default();
        let twin = shape.filter(|t| self.rules.reshapes && super::RESHAPED_TAGS.contains(t));
        let on = |layers: &mut Layers<'a>, tags: &[&str], (b, s): (u8, u8), paint: &'a Paint| {
            if tags.contains(&tag) {
                layers.push((b, s), paint);
            }
            if twin.is_some_and(|t| tags.contains(&t)) {
                layers.push((b + 1, s), paint);
            }
        };
        if let Some(slot) = place.node_slot.and_then(|n| q.slots.get(n)) {
            on(&mut layers, &["path"], (3, 1), slot);
            on(&mut layers, &["rect"], (3, 1), slot);
        }
        if tag == "svg" {
            layers.push((0, 1), &self.rules.svg);
        }
        if has(classes, "reqBox") {
            layers.push((1, 0), &q.req_box);
        }
        if has(classes, "reqTitle") || has(classes, "reqLabel") {
            layers.push((1, 0), &q.req_text);
        }
        if has(classes, "reqLabelBox") {
            layers.push((1, 0), &q.req_label_box);
        }
        if has(classes, "req-title-line") {
            layers.push((1, 0), &q.title_line);
        }
        if has(classes, "relationshipLine") {
            layers.push((1, 0), &q.line);
        }
        if has(classes, "relationshipLabel") {
            layers.push((1, 0), &q.relation_label);
        }
        if place.in_edge_label && place.in_label {
            on(&mut layers, &["rect"], (2, 1), &q.edge_label_rect);
            if tag == "text" {
                layers.push((2, 1), &q.edge_label_text);
            }
        }
        if has(classes, "divider") {
            layers.push((1, 0), &q.divider);
        }
        if has(classes, "label") {
            layers.push((1, 0), &q.label);
        }
        if place.in_label && tag == "text" {
            layers.push((1, 1), &q.label_text);
        }
        layers
    }

    /// An ER or requirement edge path's family rules.
    pub(super) fn entity_edge<'a>(&'a self, classes: &str, layers: &mut Layers<'a>) {
        if let Some(e) = self.rules.er.as_deref() {
            if has(classes, "edge-pattern-dashed") {
                layers.push((1, 0), &e.dashed);
            }
            if has(classes, "relationshipLine") {
                layers.push((1, 0), &e.line);
            }
        }
        if let Some(q) = self.rules.requirement.as_deref()
            && has(classes, "relationshipLine")
        {
            layers.push((1, 0), &q.line);
        }
    }

    /// An ER or requirement marker's own rules.
    pub(super) fn entity_marker<'a>(&'a self, classes: &str, layers: &mut Layers<'a>) {
        if let Some(e) = self.rules.er.as_deref()
            && has(classes, "marker")
        {
            layers.push((1, 0), &e.marker);
        }
        if let Some(q) = self.rules.requirement.as_deref() {
            layers.push((0, 1), &q.marker);
            if has(classes, "cross") {
                layers.push((1, 1), &q.marker_cross);
            }
        }
    }
}

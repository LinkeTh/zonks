//! Class diagrams' rules (`diagrams/class/styles.js`,
//! `theme/stylesheet/families/class.rs`) per element kind.
use super::state::StatePlace;
use super::{Layers, Paint, Style, has};
use crate::theme::stylesheet::{Options, filled};
use crate::theme::vars::{Key, Res, or, to_string};

/// The class rules with their values filled in; each field names its rule.
#[derive(Default)]
pub(super) struct ClassRules {
    /// `genColor`: `[data-look][data-color-id="color-N"].node .outer-path path{stroke;fill}`.
    slot_outer: Vec<Paint>,
    /// `… .divider path{stroke}`.
    slot_divider: Vec<Paint>,
    /// `g.classGroup text{fill:${groupText};stroke:none;font-family:${fontFamily};font-size:10px}`.
    group_text: Paint,
    /// `g.classGroup text .title{font-weight:bolder}`.
    group_title: Paint,
    /// `.cluster-label text{fill:${titleColor}}`, `.cluster text{fill:${titleColor}}`.
    cluster_text: Paint,
    /// `.cluster rect{fill:${clusterBkg};stroke:${clusterBorder};stroke-width:1px}`.
    cluster_rect: Paint,
    /// `.nodeLabel,.edgeLabel{color:${classText}}`.
    label_color: Paint,
    /// `.noteLabel .nodeLabel,.noteLabel .edgeLabel{color:${noteTextColor}}`.
    note_label_color: Paint,
    /// `.edgeLabel .label rect{fill:${mainBkg}}`.
    edge_label_rect: Paint,
    /// `.label text{fill:${classText}}`.
    label_text: Paint,
    /// zonks' `.noteLabel text{fill:${noteTextColor}}`.
    note_text: Paint,
    /// `.classTitle{font-weight:bolder}`.
    class_title: Paint,
    /// `.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${strokeWidth}}`.
    node_shape: Paint,
    /// `.divider{stroke:${nodeBorder};stroke-width:1}`.
    divider: Paint,
    /// `g.clickable{cursor:pointer}`.
    clickable: Paint,
    /// `g.classGroup rect{fill:${mainBkg};stroke:${nodeBorder}}`.
    group_rect: Paint,
    /// `g.classGroup line{stroke:${nodeBorder};stroke-width:1}`.
    group_line: Paint,
    /// `.classLabel .box{stroke:none;stroke-width:0;fill:${mainBkg};opacity:0.5}`.
    class_label_box: Paint,
    /// `.classLabel .label{fill:${nodeBorder};font-size:10px}`.
    class_label_label: Paint,
    /// `.relation{stroke:${lineColor};stroke-width:${strokeWidth};fill:none}`.
    relation: Paint,
    /// `.dashed-line{stroke-dasharray:3}`.
    dashed: Paint,
    /// `.dotted-line{stroke-dasharray:1 2}`.
    dotted: Paint,
    /// The relation ends by marker id suffix and class
    /// (`[id$="-compositionStart"],.composition{…}` …), in rule order.
    ends: Vec<(&'static str, &'static str, Paint)>,
    /// `.edgeTerminals{font-size:11px;line-height:initial}`.
    terminals: Paint,
    /// `.edgeLabel[data-look] rect{opacity:0.5;background-color:…;fill:${edgeLabelBackground}}`.
    look_edge_label_rect: Paint,
}

impl ClassRules {
    pub(super) fn new(o: &Options) -> Res<Self> {
        let var = |name: &str| filled(&o.text(Key::name(name)));
        let group_text = filled(&to_string(&or(o.get(Key::name("nodeBorder")), o.get(Key::name("classText")))))?;
        let (main, border, line, width) = (var("mainBkg")?, var("nodeBorder")?, var("lineColor")?, var("strokeWidth")?);
        let class_text = var("classText")?;
        let note_text = var("noteTextColor")?;
        let title = var("titleColor")?;
        let important = |v: &str| format!("{v}!important");
        let end = |fill: &str| Paint::rule(&[("fill", &important(fill)), ("stroke", &important(&line)), ("stroke-width", "1")]);
        let mut ends = vec![];
        for (kind, fill) in [
            ("composition", line.as_str()),
            ("dependency", line.as_str()),
            ("extension", "transparent"),
            ("aggregation", "transparent"),
            ("lollipop", main.as_str()),
        ] {
            ends.push((kind, "Start", end(fill)));
            ends.push((kind, "End", end(fill)));
        }
        let mut slot_outer = vec![];
        let mut slot_divider = vec![];
        for (color, fill) in crate::theme::stylesheet::class_slots(o)? {
            let color = filled(&color)?;
            slot_outer.push(match fill {
                Some(f) => Paint::rule(&[("stroke", &color), ("fill", &filled(&f)?)]),
                None => Paint::rule(&[("stroke", &color)]),
            });
            slot_divider.push(Paint::rule(&[("stroke", &color)]));
        }
        Ok(Self {
            slot_outer,
            slot_divider,
            group_text: Paint::rule(&[
                ("fill", &group_text),
                ("stroke", "none"),
                ("font-family", &var("fontFamily")?),
                ("font-size", "10px"),
            ]),
            group_title: Paint::rule(&[("font-weight", "bolder")]),
            cluster_text: Paint::rule(&[("fill", &title)]),
            cluster_rect: Paint::rule(&[("fill", &var("clusterBkg")?), ("stroke", &var("clusterBorder")?), ("stroke-width", "1px")]),
            label_color: Paint::rule(&[("color", &class_text)]),
            note_label_color: Paint::rule(&[("color", &note_text)]),
            edge_label_rect: Paint::rule(&[("fill", &main)]),
            label_text: Paint::rule(&[("fill", &class_text)]),
            note_text: Paint::rule(&[("fill", &note_text)]),
            class_title: Paint::rule(&[("font-weight", "bolder")]),
            node_shape: Paint::rule(&[("fill", &main), ("stroke", &border), ("stroke-width", &width)]),
            divider: Paint::rule(&[("stroke", &border), ("stroke-width", "1")]),
            clickable: Paint::rule(&[("cursor", "pointer")]),
            group_rect: Paint::rule(&[("fill", &main), ("stroke", &border)]),
            group_line: Paint::rule(&[("stroke", &border), ("stroke-width", "1")]),
            class_label_box: Paint::rule(&[("stroke", "none"), ("stroke-width", "0"), ("fill", &main), ("opacity", "0.5")]),
            class_label_label: Paint::rule(&[("fill", &border), ("font-size", "10px")]),
            relation: Paint::rule(&[("stroke", &line), ("stroke-width", &width), ("fill", "none")]),
            dashed: Paint::rule(&[("stroke-dasharray", "3")]),
            dotted: Paint::rule(&[("stroke-dasharray", "1 2")]),
            ends,
            terminals: Paint::rule(&[("font-size", "11px"), ("line-height", "initial")]),
            look_edge_label_rect: Paint::rule(&[("opacity", "0.5"), ("fill", &var("edgeLabelBackground")?)]),
        })
    }
}

impl Style {
    /// The class rules of one element at `place`, in stylesheet order
    /// (the icon styles after them).
    pub(super) fn class_element<'a>(&'a self, tag: &str, classes: &str, shape: Option<&str>, place: StatePlace) -> Layers<'a> {
        let c = self.rules.class.as_deref().expect("class rules");
        let r = &self.rules;
        let mut layers = Layers::default();
        let twin = shape.filter(|t| r.reshapes && super::RESHAPED_TAGS.contains(t));
        let on = |layers: &mut Layers<'a>, tags: &[&str], (b, s): (u8, u8), paint: &'a Paint| {
            if tags.contains(&tag) {
                layers.push((b, s), paint);
            }
            if twin.is_some_and(|t| tags.contains(&t)) {
                layers.push((b + 1, s), paint);
            }
        };
        if let Some(slot) = place.node_slot {
            if tag == "path"
                && place.in_outer_path
                && let Some(paint) = c.slot_outer.get(slot)
            {
                layers.push((4, 1), paint);
            }
            if tag == "path"
                && place.in_divider
                && let Some(paint) = c.slot_divider.get(slot)
            {
                layers.push((4, 1), paint);
            }
        }
        if place.in_class_group && tag == "text" {
            layers.push((1, 2), &c.group_text);
        }
        if place.in_class_group && has(classes, "title") {
            // `g.classGroup text .title`: a `.title` inside the text.
            layers.push((2, 2), &c.group_title);
        }
        if place.in_title && tag == "text" {
            layers.push((1, 1), &c.cluster_text);
        }
        if place.in_plain_cluster {
            on(&mut layers, &["rect"], (1, 1), &c.cluster_rect);
        }
        if place.in_plain_cluster && tag == "text" {
            layers.push((1, 1), &c.cluster_text);
        }
        if has(classes, "nodeLabel") || has(classes, "edgeLabel") {
            layers.push((1, 0), &c.label_color);
        }
        if place.in_note_label && (has(classes, "nodeLabel") || has(classes, "edgeLabel")) {
            layers.push((2, 0), &c.note_label_color);
        }
        if place.in_edge_label && place.in_label {
            on(&mut layers, &["rect"], (2, 1), &c.edge_label_rect);
        }
        if place.in_label && tag == "text" {
            layers.push((1, 1), &c.label_text);
        }
        if place.in_note_label && tag == "text" {
            layers.push((1, 1), &c.note_text);
        }
        if has(classes, "classTitle") {
            layers.push((1, 0), &c.class_title);
        }
        if place.in_node {
            on(&mut layers, &["rect", "circle", "ellipse", "polygon", "path"], (1, 1), &c.node_shape);
        }
        if has(classes, "divider") {
            layers.push((1, 0), &c.divider);
        }
        if tag == "g" && has(classes, "clickable") {
            layers.push((1, 1), &c.clickable);
        }
        if place.in_class_group {
            on(&mut layers, &["rect"], (1, 2), &c.group_rect);
            on(&mut layers, &["line"], (1, 2), &c.group_line);
        }
        if place.in_class_label && has(classes, "box") {
            layers.push((2, 0), &c.class_label_box);
        }
        if place.in_class_label && has(classes, "label") {
            layers.push((2, 0), &c.class_label_label);
        }
        if has(classes, "relation") {
            layers.push((1, 0), &c.relation);
        }
        if has(classes, "dashed-line") {
            layers.push((1, 0), &c.dashed);
        }
        if has(classes, "dotted-line") {
            layers.push((1, 0), &c.dotted);
        }
        for (kind, _, paint) in &c.ends {
            if has(classes, kind) {
                layers.push((1, 0), paint);
            }
        }
        if has(classes, "edgeTerminals") {
            layers.push((1, 0), &c.terminals);
        }
        if place.in_look_edge_label {
            on(&mut layers, &["rect"], (2, 1), &c.look_edge_label_rect);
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

    /// A class edge path's family rules.
    pub(super) fn class_edge<'a>(&'a self, classes: &str, layers: &mut Layers<'a>) {
        let c = self.rules.class.as_deref().expect("class rules");
        if has(classes, "relation") {
            layers.push((1, 0), &c.relation);
        }
        if has(classes, "dashed-line") {
            layers.push((1, 0), &c.dashed);
        }
        if has(classes, "dotted-line") {
            layers.push((1, 0), &c.dotted);
        }
        for (kind, _, paint) in &c.ends {
            if has(classes, kind) {
                layers.push((1, 0), paint);
            }
        }
    }

    /// A class marker's own rules (`[id$="-<kind><Start|End>"],.<kind>`).
    pub(super) fn class_marker<'a>(&'a self, id: &str, classes: &str, layers: &mut Layers<'a>) {
        let c = self.rules.class.as_deref().expect("class rules");
        for (kind, end, paint) in &c.ends {
            if id.ends_with(&format!("-{kind}{end}")) || has(classes, kind) {
                layers.push((1, 0), paint);
            }
        }
    }
}

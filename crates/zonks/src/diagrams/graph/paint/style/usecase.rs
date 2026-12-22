//! Use case diagrams' rules (`diagrams/usecase/styles.ts`,
//! `theme/stylesheet/families/usecase.rs`) per element kind. Their font
//! values are `var(--mermaid-usecase-…, fallback)`: the renderer sets those
//! custom properties on the root (`usecase.actorFontSize` …), so they are
//! the configuration's values.
use super::state::{LOOK_NODE_ELEMENT, NODE_ACTOR, StatePlace};
use super::{Layers, Paint, Style, has};
use crate::theme::stylesheet::{Options, filled};
use crate::theme::vars::{Key, Res, nullish, to_string};

/// A palette slot's use case rules (`genColor`).
#[derive(Default)]
struct UsecaseSlot {
    /// `….system-boundary rect.boundary-body, … rect.boundary-tab, … .boundary-body path, … .boundary-tab path`.
    boundary: Paint,
    /// Rotating: `….usecase-element ellipse, … rect` and the actor shapes.
    element: Paint,
    /// Rotating: `….usecase-element .usecase-business-marker`, the actor glyph's paths and circles.
    stroke: Paint,
}

/// The use case rules with their values filled in; each field names its rule.
#[derive(Default)]
pub(super) struct UsecaseRules {
    slots: Vec<UsecaseSlot>,
    rotate: bool,
    /// `.usecase-actor{color:${actorText}}`.
    actor: Paint,
    /// `.usecase-actor-shape,.usecase-actor-hollow,.usecase-actor-awesome,.usecase-actor-icon{fill;stroke;stroke-width:2px}`.
    actor_shape: Paint,
    /// `.node.usecase-actor .usecase-actor-glyph path, … circle{stroke:${roleActorBorder}}`.
    glyph: Paint,
    /// `.usecase-actor .nodeLabel,.actor-label{color;fill:${actorText};font-family;font-size:14px;font-weight:normal}`.
    actor_label: Paint,
    /// `.usecase-element ellipse,.usecase-element rect,.usecase-business ellipse,.usecase-business rect{fill;stroke;stroke-width:2px}`.
    element: Paint,
    /// `[data-look].node.usecase-element ellipse, … rect{fill;stroke}`.
    look_element: Paint,
    /// `[data-look].node.usecase-element .usecase-business-marker{stroke}`.
    look_marker: Paint,
    /// `.usecase-element .nodeLabel,.usecase-label{color;fill:${primaryTextColor};font-family;font-size:12px;font-weight:normal}`.
    element_label: Paint,
    /// `.usecase-stereotype,.usecase-business-marker{color;fill;stroke:${roleBorder}}`.
    stereotype: Paint,
    /// `.system-boundary rect.boundary-body,.system-boundary rect.boundary-tab,.system-boundary-package-tab{fill;stroke;stroke-width:1px}`.
    boundary: Paint,
    /// `.system-boundary-title text{fill:${title}}`.
    boundary_title: Paint,
    /// `.usecase-note{fill;stroke;color}`.
    note: Paint,
    /// `.usecase-note .nodeLabel{color;fill:${noteTextColor}}`.
    note_label: Paint,
    /// `.usecase-json-table,.usecase-json-table rect,.usecase-json-cell{fill:${mainBkg};stroke:${tableBorder}}`.
    table: Paint,
    /// `.usecase-json-title,.usecase-json-key,.usecase-json-value{color;fill:${primaryTextColor}}`.
    table_text: Paint,
    /// `.relationship{fill:none;stroke:${lineColor}}`.
    relationship: Paint,
    /// `.relationship-include,.relationship-extend,.relationship-note{stroke-dasharray:3}`.
    dashed: Paint,
    /// `.relationship-include{stroke:${includeLine}}`.
    include: Paint,
    /// `.relationship-extend{stroke:${extendLine}}`.
    extend: Paint,
    /// `.relationship.edge-animation-fast,.relationship.edge-animation-slow{stroke-linecap:round}`.
    animated: Paint,
    /// `.edgeLabel .label rect{fill:${edgeLabelBackground}}`.
    edge_label_rect: Paint,
    /// `.relationship-label,.edgeLabel{color;fill:${primaryTextColor};font-family;font-size:10px;font-weight:normal}`.
    edge_label: Paint,
    /// `.marker,.marker.point,.marker.circle,.marker.cross{fill:${lineColor};stroke:${lineColor}}`.
    pub(super) marker: Paint,
    /// `.marker.extension{fill:${mainBkg};stroke:${lineColor}}`.
    pub(super) marker_extension: Paint,
}

impl UsecaseRules {
    pub(super) fn new(o: &Options) -> Res<Self> {
        let var = |name: &str| filled(&o.text(Key::name(name)));
        // `a ?? b ?? c`.
        let chain = |keys: &[&str]| {
            let mut value = None;
            for key in keys {
                value = nullish(value, o.get(Key::name(key)));
            }
            filled(&to_string(&value))
        };
        let actor_text = chain(&["actorTextColor", "primaryTextColor"])?;
        let actor_bkg = chain(&["usecaseActorBkg", "actorBkg", "mainBkg"])?;
        let actor_border = chain(&["usecaseActorBorder", "actorBorder", "primaryColor"])?;
        let bkg = chain(&["usecaseBkg", "mainBkg"])?;
        let border = chain(&["usecaseBorder", "nodeBorder", "primaryColor"])?;
        let text = var("primaryTextColor")?;
        let family = var("fontFamily")?;
        let line = var("lineColor")?;
        let main = var("mainBkg")?;
        let note_text = var("noteTextColor")?;
        // The root's custom properties (`apply_fonts`).
        let conf = &o.config["usecase"];
        let px = |key: &str| {
            let size = crate::diagrams::usecase::general::font_px(conf, key);
            format!("{}px", crate::svg::common::number(size))
        };
        let text_of = |key: &str| conf[key].as_str().map(|s| s.trim().to_owned());
        let font = |(size, family_value, weight): (String, Option<String>, Option<String>), color: &str| {
            Paint::rule(&[
                ("color", color),
                ("fill", color),
                ("font-family", family_value.as_deref().unwrap_or(&family)),
                ("font-size", &size),
                ("font-weight", weight.as_deref().unwrap_or("normal")),
            ])
        };
        let actor_font = (px("actorFontSize"), text_of("actorFontFamily"), text_of("actorFontWeight"));
        let element_font = (px("usecaseFontSize"), text_of("usecaseFontFamily"), text_of("usecaseFontWeight"));
        let (slots, rotate) = crate::theme::stylesheet::usecase_slots(o)?;
        let slots = slots
            .into_iter()
            .map(|(color, fill)| {
                let color = filled(&color)?;
                let with_fill = match fill {
                    Some(f) => Paint::rule(&[("stroke", &color), ("fill", &filled(&f)?)]),
                    None => Paint::rule(&[("stroke", &color)]),
                };
                Ok(UsecaseSlot {
                    boundary: with_fill.clone(),
                    element: with_fill,
                    stroke: Paint::rule(&[("stroke", &color)]),
                })
            })
            .collect::<Res<_>>()?;
        Ok(Self {
            slots,
            rotate,
            actor: Paint::rule(&[("color", &actor_text)]),
            actor_shape: Paint::rule(&[("fill", &actor_bkg), ("stroke", &actor_border), ("stroke-width", "2px")]),
            glyph: Paint::rule(&[("stroke", &actor_border)]),
            actor_label: font(actor_font, &actor_text),
            element: Paint::rule(&[("fill", &bkg), ("stroke", &border), ("stroke-width", "2px")]),
            look_element: Paint::rule(&[("fill", &bkg), ("stroke", &border)]),
            look_marker: Paint::rule(&[("stroke", &border)]),
            element_label: font(element_font, &text),
            stereotype: Paint::rule(&[("color", &text), ("fill", &text), ("stroke", &border)]),
            boundary: Paint::rule(&[
                ("fill", &chain(&["usecaseBoundaryBkg", "clusterBkg"])?),
                ("stroke", &chain(&["usecaseBoundaryBorder", "clusterBorder"])?),
                ("stroke-width", "1px"),
            ]),
            boundary_title: Paint::rule(&[("fill", &chain(&["titleColor", "primaryTextColor"])?)]),
            note: Paint::rule(&[
                ("fill", &var("noteBkgColor")?),
                ("stroke", &var("noteBorderColor")?),
                ("color", &note_text),
            ]),
            note_label: Paint::rule(&[("color", &note_text), ("fill", &note_text)]),
            table: Paint::rule(&[("fill", &main), ("stroke", &chain(&["nodeBorder", "primaryColor"])?)]),
            table_text: Paint::rule(&[("color", &text), ("fill", &text)]),
            relationship: Paint::rule(&[("fill", "none"), ("stroke", &line)]),
            dashed: Paint::rule(&[("stroke-dasharray", "3")]),
            include: Paint::rule(&[("stroke", &chain(&["usecaseIncludeLine", "lineColor"])?)]),
            extend: Paint::rule(&[("stroke", &chain(&["usecaseExtendLine", "lineColor"])?)]),
            animated: Paint::rule(&[("stroke-linecap", "round")]),
            edge_label_rect: Paint::rule(&[("fill", &var("edgeLabelBackground")?)]),
            edge_label: Paint::rule(&[
                ("color", &text),
                ("fill", &text),
                ("font-family", &family),
                ("font-size", "10px"),
                ("font-weight", "normal"),
            ]),
            marker: Paint::rule(&[("fill", &line), ("stroke", &line)]),
            marker_extension: Paint::rule(&[("fill", &main), ("stroke", &line)]),
        })
    }
}

impl Style {
    /// The use case rules of one element at `place`, in stylesheet order.
    pub(super) fn usecase_element<'a>(&'a self, tag: &str, classes: &str, shape: Option<&str>, place: StatePlace) -> Layers<'a> {
        let u = self.rules.usecase.as_deref().expect("use case rules");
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
        let any = |list: &[&str]| list.iter().any(|c| has(classes, c));
        if let Some(slot) = place.look_slot.and_then(|n| u.slots.get(n)) {
            if place.under("system-boundary") {
                if any(&["boundary-body", "boundary-tab"]) {
                    on(&mut layers, &["rect"], (4, 1), &slot.boundary);
                }
                if tag == "path" && (place.under("boundary-body") || place.under("boundary-tab")) {
                    layers.push((4, 1), &slot.boundary);
                }
            }
            if u.rotate {
                if place.under("usecase-element") {
                    on(&mut layers, &["ellipse", "rect"], (3, 1), &slot.element);
                    if has(classes, "usecase-business-marker") {
                        layers.push((4, 0), &slot.stroke);
                    }
                }
                if place.under("usecase-actor") {
                    if any(&[
                        "usecase-actor-shape",
                        "usecase-actor-hollow",
                        "usecase-actor-awesome",
                        "usecase-actor-icon",
                    ]) {
                        layers.push((4, 0), &slot.element);
                    }
                    if place.under("usecase-actor-glyph") {
                        on(&mut layers, &["path", "circle"], (4, 1), &slot.stroke);
                    }
                }
            }
        }
        if has(classes, "usecase-actor") {
            layers.push((1, 0), &u.actor);
        }
        if any(&[
            "usecase-actor-shape",
            "usecase-actor-hollow",
            "usecase-actor-awesome",
            "usecase-actor-icon",
        ]) {
            layers.push((1, 0), &u.actor_shape);
        }
        if place.tracked & NODE_ACTOR != 0 && place.under("usecase-actor-glyph") {
            on(&mut layers, &["path", "circle"], (3, 1), &u.glyph);
        }
        if place.under("usecase-actor") && has(classes, "nodeLabel") {
            layers.push((2, 0), &u.actor_label);
        } else if has(classes, "actor-label") {
            layers.push((1, 0), &u.actor_label);
        }
        if place.under("usecase-element") || place.under("usecase-business") {
            on(&mut layers, &["ellipse", "rect"], (1, 1), &u.element);
        }
        if place.tracked & LOOK_NODE_ELEMENT != 0 {
            on(&mut layers, &["ellipse", "rect"], (3, 1), &u.look_element);
            if has(classes, "usecase-business-marker") {
                layers.push((4, 0), &u.look_marker);
            }
        }
        if place.under("usecase-element") && has(classes, "nodeLabel") {
            layers.push((2, 0), &u.element_label);
        } else if has(classes, "usecase-label") {
            layers.push((1, 0), &u.element_label);
        }
        if any(&["usecase-stereotype", "usecase-business-marker"]) {
            layers.push((1, 0), &u.stereotype);
        }
        if place.under("system-boundary") && any(&["boundary-body", "boundary-tab"]) {
            on(&mut layers, &["rect"], (2, 1), &u.boundary);
        } else if has(classes, "system-boundary-package-tab") {
            layers.push((1, 0), &u.boundary);
        }
        if place.under("system-boundary-title") && tag == "text" {
            layers.push((1, 1), &u.boundary_title);
        }
        if has(classes, "usecase-note") {
            layers.push((1, 0), &u.note);
        }
        if place.under("usecase-note") && has(classes, "nodeLabel") {
            layers.push((2, 0), &u.note_label);
        }
        if any(&["usecase-json-table", "usecase-json-cell"]) {
            layers.push((1, 0), &u.table);
        } else if place.under("usecase-json-table") {
            on(&mut layers, &["rect"], (1, 1), &u.table);
        }
        if any(&["usecase-json-title", "usecase-json-key", "usecase-json-value"]) {
            layers.push((1, 0), &u.table_text);
        }
        if place.in_edge_label && place.in_label {
            on(&mut layers, &["rect"], (2, 1), &u.edge_label_rect);
        }
        if any(&["relationship-label", "edgeLabel"]) {
            layers.push((1, 0), &u.edge_label);
        }
        layers
    }

    /// A use case edge path's family rules.
    pub(super) fn usecase_edge<'a>(&'a self, classes: &str, layers: &mut Layers<'a>) {
        let u = self.rules.usecase.as_deref().expect("use case rules");
        if has(classes, "relationship") {
            layers.push((1, 0), &u.relationship);
        }
        if ["relationship-include", "relationship-extend", "relationship-note"]
            .iter()
            .any(|c| has(classes, c))
        {
            layers.push((1, 0), &u.dashed);
        }
        if has(classes, "relationship-include") {
            layers.push((1, 0), &u.include);
        }
        if has(classes, "relationship-extend") {
            layers.push((1, 0), &u.extend);
        }
        if has(classes, "relationship") && (has(classes, "edge-animation-fast") || has(classes, "edge-animation-slow")) {
            layers.push((2, 0), &u.animated);
        }
    }

    /// A use case marker's own rules.
    pub(super) fn usecase_marker<'a>(&'a self, classes: &str, layers: &mut Layers<'a>) {
        let u = self.rules.usecase.as_deref().expect("use case rules");
        if has(classes, "marker") {
            let compound = ["point", "circle", "cross"].iter().any(|c| has(classes, c));
            layers.push(if compound { (2, 0) } else { (1, 0) }, &u.marker);
            if has(classes, "extension") {
                layers.push((2, 0), &u.marker_extension);
            }
        }
    }
}

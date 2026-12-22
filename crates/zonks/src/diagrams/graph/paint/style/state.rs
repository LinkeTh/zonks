//! State diagrams' rules (`diagrams/state/styles.js`,
//! `theme/stylesheet/families/state.rs`) per element kind.
use super::{Arc, Inherited, Layers, Paint, Painted, Style, draws, has, own, own_attributes};
use crate::output::dom::{Dom, NodeId};
use crate::theme::stylesheet::{Options, filled};
use crate::theme::vars::{Key, Res, nullish, or, to_string};

/// The state rules with their values filled in; each field names its rule.
#[derive(Default)]
pub(super) struct StateRules {
    /// `defs [id$="-barbEnd"]{fill:${transitionColor};stroke:${transitionColor}}`.
    barb_in_defs: Paint,
    /// `[id$="-barbEnd"]{fill:${lineColor}}`.
    barb: Paint,
    /// `[id$="-dependencyStart"],[id$="-dependencyEnd"]{fill:${lineColor};stroke:${lineColor};stroke-width:${stroke}}`.
    dependency: Paint,
    /// `.transition{stroke:${transitionColor};stroke-width:${stroke};fill:none}`.
    transition: Paint,
    /// `.note-edge{stroke-dasharray:5}`.
    note_edge: Paint,
    /// `.edgeLabel .label rect{fill:${labelBackgroundColor};opacity:0.5}`.
    edge_label_label_rect: Paint,
    /// `.edgeLabel rect{opacity:0.5;background-color:…;fill:${edgeLabelBackground}}`.
    edge_label_rect: Paint,
    /// `.edgeLabel .label text{fill:${transitionLabel}}`.
    edge_label_text: Paint,
    /// `.node circle.state-start{fill:${specialStateColor};stroke:${specialStateColor}}`.
    start: Paint,
    /// `.node .fork-join{fill:${specialStateColor};stroke:${specialStateColor}}`.
    fork_join: Paint,
    /// `.node circle.state-end{fill:${innerEndBackground};stroke:${background};stroke-width:1.5}`.
    end: Paint,
    /// `.end-state-inner{fill:${composite};stroke-width:1.5}`.
    end_inner: Paint,
    /// `.node rect{fill:${stateBkg};stroke:${border};stroke-width:${stroke}px}`.
    node_rect: Paint,
    /// `.node polygon{fill:${mainBkg};stroke:${border};stroke-width:${stroke}px}`.
    node_polygon: Paint,
    /// `.statediagram-cluster rect{fill:${compositeTitleBackground};stroke:${border};stroke-width:${stroke}px}`.
    cluster_rect: Paint,
    /// `.cluster-label,.nodeLabel{color:${stateLabelColor}}`.
    label_color: Paint,
    /// `.statediagram-cluster rect.outer{rx:5px;ry:5px}`, `.statediagram-state .title-state{…}`,
    /// `.statediagram-state rect.basic{…}`.
    round: Paint,
    /// `.statediagram-state .divider{stroke:${border}}`.
    divider: Paint,
    /// `.statediagram-cluster.statediagram-cluster .inner{fill:${composite}}`.
    inner: Paint,
    /// `.statediagram-cluster.statediagram-cluster-alt .inner{fill:${alt}}`.
    inner_alt: Paint,
    /// `.statediagram-cluster .inner{rx:0;ry:0}`.
    inner_square: Paint,
    /// `.statediagram-state rect.divider{stroke-dasharray:10,10;fill:${alt}}`.
    rect_divider: Paint,
    /// `.statediagram-note rect{fill:${noteBkgColor};stroke:${noteBorderColor};stroke-width:1px;rx:0;ry:0}`.
    note_rect: Paint,
    /// `.statediagram-note text{fill:${noteTextColor}}`.
    note_text: Paint,
    /// `.statediagram-note .nodeLabel{color:${noteTextColor}}`.
    note_label: Paint,
    /// `.statediagramTitleText{text-anchor:middle;font-size:18px;fill:${textColor}}`.
    pub(super) title: Paint,
    /// `[data-look].statediagram-cluster rect{fill:${mainBkg};stroke:${borderPaint};stroke-width:${borderWidth}}`.
    look_cluster_rect: Paint,
    /// `[data-look].statediagram-cluster rect.outer{rx:${radius}px;ry:${radius}px;filter:${shadow}}`.
    look_cluster_outer: Paint,
    /// `genColor`'s slots.
    slots: Vec<StateSlot>,
}

/// A palette slot's state rules
/// (`[data-look][data-color-id="color-N"].statediagram-cluster …`).
#[derive(Default)]
struct StateSlot {
    /// `rect.outer`, `rect.divider`: stroke and tint.
    outer: Paint,
    /// `rect.inner`: stroke.
    inner: Paint,
    /// `.outer path[stroke='none']`, `.divider path[stroke='none']`: tint.
    tint: Paint,
}

impl StateRules {
    pub(super) fn new(o: &Options, svg_id: &str) -> Res<Self> {
        let var = |name: &str| filled(&o.text(Key::name(name)));
        let value = |v: crate::theme::vars::V| filled(&to_string(&v));
        let either = |a: &str, b: &str| value(or(o.get(Key::name(a)), o.get(Key::name(b))));
        let stroke = value(or(o.get(Key::name("strokeWidth")), Some(1.into())))?;
        let border = either("stateBorder", "nodeBorder")?;
        let alt = if o.truthy(Key::name("altBackground")) {
            var("altBackground")?
        } else {
            "#efefef".to_owned()
        };
        let border_paint = if o.truthy(Key::name("useGradient")) {
            format!("url({svg_id}-gradient)")
        } else {
            border.clone()
        };
        let composite = either("compositeBackground", "background")?;
        let line = var("lineColor")?;
        let transition = var("transitionColor")?;
        let special = var("specialStateColor")?;
        let px = format!("{stroke}px");
        let note = (var("noteBkgColor")?, var("noteBorderColor")?, var("noteTextColor")?);
        let radius = var("radius")?;
        let shadow = filled(&crate::theme::stylesheet::drop_shadow(o, svg_id)?)?;
        let slots = crate::theme::stylesheet::state_slots(o)?
            .into_iter()
            .map(|(color, fill)| {
                let color = filled(&color)?;
                let fill = fill.map(|f| filled(&f)).transpose()?;
                let mut outer = vec![("stroke", color.as_str())];
                let mut tint = vec![];
                if let Some(f) = &fill {
                    outer.push(("fill", f));
                    tint.push(("fill", f.as_str()));
                }
                Ok(StateSlot {
                    outer: Paint::rule(&outer),
                    inner: Paint::rule(&[("stroke", &color)]),
                    tint: Paint::rule(&tint),
                })
            })
            .collect::<Res<_>>()?;
        Ok(Self {
            barb_in_defs: Paint::rule(&[("fill", &transition), ("stroke", &transition)]),
            barb: Paint::rule(&[("fill", &line)]),
            dependency: Paint::rule(&[("fill", &line), ("stroke", &line), ("stroke-width", &stroke)]),
            transition: Paint::rule(&[("stroke", &transition), ("stroke-width", &stroke), ("fill", "none")]),
            note_edge: Paint::rule(&[("stroke-dasharray", "5")]),
            edge_label_label_rect: Paint::rule(&[("fill", &var("labelBackgroundColor")?), ("opacity", "0.5")]),
            edge_label_rect: Paint::rule(&[("opacity", "0.5"), ("fill", &var("edgeLabelBackground")?)]),
            edge_label_text: Paint::rule(&[("fill", &either("transitionLabelColor", "tertiaryTextColor")?)]),
            start: Paint::rule(&[("fill", &special), ("stroke", &special)]),
            fork_join: Paint::rule(&[("fill", &special), ("stroke", &special)]),
            end: Paint::rule(&[
                ("fill", &var("innerEndBackground")?),
                ("stroke", &var("background")?),
                ("stroke-width", "1.5"),
            ]),
            end_inner: Paint::rule(&[("fill", &composite), ("stroke-width", "1.5")]),
            node_rect: Paint::rule(&[("fill", &either("stateBkg", "mainBkg")?), ("stroke", &border), ("stroke-width", &px)]),
            node_polygon: Paint::rule(&[("fill", &var("mainBkg")?), ("stroke", &border), ("stroke-width", &px)]),
            cluster_rect: Paint::rule(&[("fill", &var("compositeTitleBackground")?), ("stroke", &border), ("stroke-width", &px)]),
            label_color: Paint::rule(&[("color", &var("stateLabelColor")?)]),
            round: Paint::rule(&[("rx", "5px"), ("ry", "5px")]),
            divider: Paint::rule(&[("stroke", &border)]),
            inner: Paint::rule(&[("fill", &composite)]),
            inner_alt: Paint::rule(&[("fill", &alt)]),
            inner_square: Paint::rule(&[("rx", "0"), ("ry", "0")]),
            rect_divider: Paint::rule(&[("stroke-dasharray", "10,10"), ("fill", &alt)]),
            note_rect: Paint::rule(&[("fill", &note.0), ("stroke", &note.1), ("stroke-width", "1px"), ("rx", "0"), ("ry", "0")]),
            note_text: Paint::rule(&[("fill", &note.2)]),
            note_label: Paint::rule(&[("color", &note.2)]),
            title: Paint::rule(&[("text-anchor", "middle"), ("font-size", "18px"), ("fill", &var("textColor")?)]),
            look_cluster_rect: Paint::rule(&[
                ("fill", &var("mainBkg")?),
                ("stroke", &border_paint),
                ("stroke-width", &value(nullish(o.get(Key::name("strokeWidth")), Some(1.into())))?),
            ]),
            look_cluster_outer: Paint::rule(&[("rx", &format!("{radius}px")), ("ry", &format!("{radius}px")), ("filter", &shadow)]),
            slots,
        })
    }
}

/// The ancestry a state rule tests, within the painted unit.
#[derive(Clone, Copy, Default)]
pub(super) struct StatePlace {
    /// Inside an element of class `statediagram-state`.
    pub(super) in_state: bool,
    pub(super) in_note: bool,
    pub(super) in_node: bool,
    pub(super) in_cluster: bool,
    pub(super) in_alt_cluster: bool,
    /// Inside a `[data-look]` cluster (its own `data-look`).
    pub(super) in_look_cluster: bool,
    pub(super) in_edge_label: bool,
    pub(super) in_label: bool,
    pub(super) in_outer: bool,
    pub(super) in_divider: bool,
    /// The palette slot of the cluster the element is in.
    pub(super) slot: Option<usize>,
    /// Inside a `.node` with `data-look` (the shared tail's `[data-look].node`).
    pub(super) in_look_node: bool,
    /// That node's `data-look` is the render's look.
    pub(super) this_look: bool,
    pub(super) in_outer_path: bool,
    pub(super) in_solid_line: bool,
    /// The user classes (by index) an ancestor has (`.c tspan`).
    pub(super) user: u64,
    /// Inside a `.cluster`.
    pub(super) in_plain_cluster: bool,
    /// Inside a `.cluster-label`.
    pub(super) in_title: bool,
    /// Inside a `.noteLabel`.
    pub(super) in_note_label: bool,
    /// Inside a `g.classGroup`.
    pub(super) in_class_group: bool,
    /// Inside a `.classLabel`.
    pub(super) in_class_label: bool,
    /// Inside a `.label-icon`.
    pub(super) in_label_icon: bool,
    /// The [`TRACKED`] classes an ancestor has (bit per entry), and
    /// [`NODE_ACTOR`]/[`LOOK_NODE_ELEMENT`] for classes on one element.
    pub(super) tracked: u64,
    /// The palette slot of the nearest ancestor with `data-look` and a
    /// `data-color-id`.
    pub(super) look_slot: Option<usize>,
    /// The mindmap section of the nearest ancestor naming one (`None`
    /// inside: `section-root`).
    pub(super) section: Option<i64>,
    /// Inside a `section-root`.
    pub(super) section_root: bool,
    /// That of the nearest `[data-look].mindmap-node` ancestor naming one.
    pub(super) look_section: Option<i64>,
    /// Inside a `[data-look].mindmap-node.section-root`.
    pub(super) look_section_root: bool,
    /// The element itself has `data-look` (set per element, not inherited).
    pub(super) look_on_element: bool,
    /// Inside a `.relationshipLabelBox`.
    pub(super) in_relationship_label_box: bool,
    /// Inside a `[data-look].cluster`.
    pub(super) in_look_plain_cluster: bool,
    /// Inside an `.edgeLabel[data-look]`.
    pub(super) in_look_edge_label: bool,
    /// The palette slot of the `[data-look].node` the element is in.
    pub(super) node_slot: Option<usize>,
}

/// The classes whose presence on an ancestor a family's rules test
/// ([`StatePlace::tracked`]).
pub(super) const TRACKED: &[&str] = &[
    "usecase-actor",
    "usecase-element",
    "usecase-business",
    "usecase-actor-glyph",
    "system-boundary",
    "system-boundary-title",
    "usecase-note",
    "usecase-json-table",
    "boundary-body",
    "boundary-tab",
    "disabled",
    "flowchart-label",
    "edgePaths",
];

/// The class names [`StatePlace::inner`] tests, a bit each ([`class_bit`]).
const C_STATE_CLUSTER: u32 = 1 << 0;
const C_NODE: u32 = 1 << 1;
const C_USECASE_ACTOR: u32 = 1 << 2;
const C_USECASE_ELEMENT: u32 = 1 << 3;
const C_CLUSTER: u32 = 1 << 4;
const C_CLUSTER_LABEL: u32 = 1 << 5;
const C_RELATIONSHIP_LABEL_BOX: u32 = 1 << 6;
const C_EDGE_LABEL: u32 = 1 << 7;
const C_NOTE_LABEL: u32 = 1 << 8;
const C_CLASS_GROUP: u32 = 1 << 9;
const C_CLASS_LABEL: u32 = 1 << 10;
const C_LABEL_ICON: u32 = 1 << 11;
const C_OUTER_PATH: u32 = 1 << 12;
const C_SOLID_LINE: u32 = 1 << 13;
const C_STATE: u32 = 1 << 14;
const C_NOTE: u32 = 1 << 15;
const C_STATE_CLUSTER_ALT: u32 = 1 << 16;
const C_LABEL: u32 = 1 << 17;
const C_OUTER: u32 = 1 << 18;
const C_DIVIDER: u32 = 1 << 19;

/// The bit of the class `name` among those [`StatePlace::inner`] tests
/// (none for another name).
fn class_bit(name: &str) -> u32 {
    match name {
        "statediagram-cluster" => C_STATE_CLUSTER,
        "node" => C_NODE,
        "usecase-actor" => C_USECASE_ACTOR,
        "usecase-element" => C_USECASE_ELEMENT,
        "cluster" => C_CLUSTER,
        "cluster-label" => C_CLUSTER_LABEL,
        "relationshipLabelBox" => C_RELATIONSHIP_LABEL_BOX,
        "edgeLabel" => C_EDGE_LABEL,
        "noteLabel" => C_NOTE_LABEL,
        "classGroup" => C_CLASS_GROUP,
        "classLabel" => C_CLASS_LABEL,
        "label-icon" => C_LABEL_ICON,
        "outer-path" => C_OUTER_PATH,
        "solid-line" => C_SOLID_LINE,
        "statediagram-state" => C_STATE,
        "statediagram-note" => C_NOTE,
        "statediagram-cluster-alt" => C_STATE_CLUSTER_ALT,
        "label" => C_LABEL,
        "outer" => C_OUTER,
        "divider" => C_DIVIDER,
        _ => 0,
    }
}

/// [`StatePlace::tracked`]: inside a `.node.usecase-actor`.
pub(super) const NODE_ACTOR: u64 = 1 << 62;
/// [`StatePlace::tracked`]: inside a `[data-look].node.usecase-element`.
pub(super) const LOOK_NODE_ELEMENT: u64 = 1 << 63;

impl StatePlace {
    /// Whether an ancestor has the [`TRACKED`] class `class`.
    pub(super) fn under(self, class: &str) -> bool {
        TRACKED.iter().position(|c| *c == class).is_some_and(|i| self.tracked & (1 << i) != 0)
    }

    /// The place of the children of an element with classes `classes`
    /// (`look`: it has `data-look`; `slot`: its palette slot).
    pub(super) fn inner(self, classes: &str, look: Option<&str>, slot: Option<usize>, style: &Style) -> Self {
        let mut inner = self.inner_flags(classes, look, slot, style);
        // Only the mindmap and kanban rules read the sections.
        if matches!(style.family, super::Family::Mindmap | super::Family::Kanban) {
            super::mindmap::sections(&mut inner, classes, look.is_some());
        }
        inner
    }

    fn inner_flags(self, classes: &str, look: Option<&str>, slot: Option<usize>, style: &Style) -> Self {
        // Without classes and `data-look` nothing below changes but the
        // element's own `look_on_element`.
        if look.is_none() && classes.split_ascii_whitespace().next().is_none() {
            return Self {
                look_on_element: false,
                ..self
            };
        }
        // The class list read once: the names the tests below read as
        // bits ([`class_bit`]), the [`TRACKED`] ones and the user classes.
        let mut names = 0u32;
        let mut tracked = self.tracked;
        let mut user = self.user;
        let user_classes = &style.rules.classes;
        for name in classes.split_ascii_whitespace() {
            names |= class_bit(name);
            if let Some(i) = TRACKED.iter().position(|c| *c == name) {
                tracked |= 1 << i;
            }
            for (i, class) in user_classes.iter().enumerate().take(64) {
                if class.name == name {
                    user |= 1 << i;
                }
            }
        }
        let has = |bit: u32| names & bit != 0;
        let cluster = has(C_STATE_CLUSTER);
        let look_node = look.is_some() && has(C_NODE);
        let look_on = look.is_some();
        Self {
            in_look_node: self.in_look_node || look_node,
            in_plain_cluster: self.in_plain_cluster || has(C_CLUSTER),
            in_title: self.in_title || has(C_CLUSTER_LABEL),
            tracked: {
                if has(C_NODE) && has(C_USECASE_ACTOR) {
                    tracked |= NODE_ACTOR;
                }
                if look_on && has(C_NODE) && has(C_USECASE_ELEMENT) {
                    tracked |= LOOK_NODE_ELEMENT;
                }
                tracked
            },
            look_slot: if look_on && slot.is_some() { slot } else { self.look_slot },
            section: self.section,
            section_root: self.section_root,
            look_section: self.look_section,
            look_section_root: self.look_section_root,
            look_on_element: false,
            in_relationship_label_box: self.in_relationship_label_box || has(C_RELATIONSHIP_LABEL_BOX),
            in_look_plain_cluster: self.in_look_plain_cluster || (look_on && has(C_CLUSTER)),
            in_look_edge_label: self.in_look_edge_label || (look_on && has(C_EDGE_LABEL)),
            in_note_label: self.in_note_label || has(C_NOTE_LABEL),
            in_class_group: self.in_class_group || has(C_CLASS_GROUP),
            in_class_label: self.in_class_label || has(C_CLASS_LABEL),
            in_label_icon: self.in_label_icon || has(C_LABEL_ICON),
            node_slot: if look_node { slot } else { self.node_slot },
            this_look: self.this_look || (look_node && look.is_some_and(|l| style.rules.look_name == Some(l))),
            in_outer_path: self.in_outer_path || has(C_OUTER_PATH),
            in_solid_line: self.in_solid_line || has(C_SOLID_LINE),
            user,
            in_state: self.in_state || has(C_STATE),
            in_note: self.in_note || has(C_NOTE),
            in_node: self.in_node || has(C_NODE),
            in_cluster: self.in_cluster || cluster,
            in_alt_cluster: self.in_alt_cluster || (cluster && has(C_STATE_CLUSTER_ALT)),
            in_look_cluster: self.in_look_cluster || (cluster && look_on),
            in_edge_label: self.in_edge_label || has(C_EDGE_LABEL),
            in_label: self.in_label || has(C_LABEL),
            in_outer: self.in_outer || has(C_OUTER),
            in_divider: self.in_divider || has(C_DIVIDER),
            slot: if cluster && look_on { slot } else { self.slot },
        }
    }

    /// A key of what the rules test.
    pub(super) fn bits(self) -> u32 {
        [
            self.in_state,
            self.in_note,
            self.in_node,
            self.in_cluster,
            self.in_alt_cluster,
            self.in_look_cluster,
            self.in_edge_label,
            self.in_label,
            self.in_outer,
            self.in_divider,
            self.in_look_node,
            self.this_look,
            self.in_outer_path,
            self.in_solid_line,
            self.in_plain_cluster,
            self.in_title,
            self.in_note_label,
            self.in_class_group,
            self.in_class_label,
            self.in_label_icon,
            self.in_look_edge_label,
            self.in_look_plain_cluster,
            self.in_relationship_label_box,
        ]
        .iter()
        .fold(0, |acc, &b| acc << 1 | u32::from(b))
    }
}

impl Style {
    /// The state rules of one element (tag `tag`, classes `classes`,
    /// attributes `stroke`/`fill` for the palette's attribute tests) at
    /// `place`, in stylesheet order.
    pub(super) fn state_element<'a>(
        &'a self,
        tag: &str,
        classes: &str,
        shape: Option<&str>,
        attrs: (Option<&str>, Option<&str>),
        place: StatePlace,
    ) -> Layers<'a> {
        let s = self.rules.state.as_deref().expect("state rules");
        let mut layers = Layers::default();
        // A rule naming a shape tag, with its twin for a shape the look
        // redrew as a path.
        let twin = shape.filter(|t| self.rules.reshapes && super::RESHAPED_TAGS.contains(t));
        let on = |layers: &mut Layers<'a>, t: &str, (b, c): (u8, u8), paint: &'a Paint| {
            if tag == t {
                layers.push((b, c), paint);
            }
            if twin == Some(t) {
                layers.push((b + 1, c), paint);
            }
        };
        // `genColor` opens the family's rules.
        if let Some(slot) = place.slot.and_then(|n| s.slots.get(n))
            && place.in_cluster
        {
            if has(classes, "outer") || has(classes, "divider") {
                on(&mut layers, "rect", (4, 1), &slot.outer);
            }
            if has(classes, "inner") {
                on(&mut layers, "rect", (4, 1), &slot.inner);
            }
            if tag == "path" && (place.in_outer || place.in_divider) {
                if attrs.0 == Some("none") {
                    layers.push((5, 1), &slot.tint);
                }
                if attrs.1 == Some("none") {
                    layers.push((5, 1), &slot.inner);
                }
            }
        }
        if place.in_edge_label {
            if place.in_label {
                on(&mut layers, "rect", (2, 1), &s.edge_label_label_rect);
            }
            on(&mut layers, "rect", (1, 1), &s.edge_label_rect);
        }
        if place.in_edge_label && place.in_label && tag == "text" {
            layers.push((2, 1), &s.edge_label_text);
        }
        if place.in_node && has(classes, "state-start") {
            on(&mut layers, "circle", (2, 1), &s.start);
        }
        if place.in_node && has(classes, "fork-join") {
            layers.push((2, 0), &s.fork_join);
        }
        if place.in_node && has(classes, "state-end") {
            on(&mut layers, "circle", (2, 1), &s.end);
        }
        if has(classes, "end-state-inner") {
            layers.push((1, 0), &s.end_inner);
        }
        if place.in_node {
            on(&mut layers, "rect", (1, 1), &s.node_rect);
            on(&mut layers, "polygon", (1, 1), &s.node_polygon);
        }
        if place.in_cluster {
            on(&mut layers, "rect", (1, 1), &s.cluster_rect);
        }
        if has(classes, "cluster-label") || has(classes, "nodeLabel") {
            layers.push((1, 0), &s.label_color);
        }
        if place.in_cluster && has(classes, "outer") {
            on(&mut layers, "rect", (2, 1), &s.round);
        }
        if place.in_state && has(classes, "divider") {
            layers.push((2, 0), &s.divider);
        }
        if place.in_state && has(classes, "title-state") {
            layers.push((2, 0), &s.round);
        }
        if place.in_cluster && has(classes, "inner") {
            layers.push((3, 0), &s.inner);
        }
        if place.in_alt_cluster && has(classes, "inner") {
            layers.push((3, 0), &s.inner_alt);
        }
        if place.in_cluster && has(classes, "inner") {
            layers.push((2, 0), &s.inner_square);
        }
        if place.in_state && has(classes, "basic") {
            on(&mut layers, "rect", (2, 1), &s.round);
        }
        if place.in_state && has(classes, "divider") {
            on(&mut layers, "rect", (2, 1), &s.rect_divider);
        }
        if place.in_note {
            on(&mut layers, "rect", (1, 1), &s.note_rect);
            on(&mut layers, "rect", (1, 1), &s.note_rect);
        }
        if place.in_note && tag == "text" {
            layers.push((1, 1), &s.note_text);
        }
        if place.in_note && has(classes, "nodeLabel") {
            layers.push((2, 0), &s.note_label);
        }
        if place.in_look_cluster {
            on(&mut layers, "rect", (2, 1), &s.look_cluster_rect);
            if has(classes, "outer") {
                on(&mut layers, "rect", (3, 1), &s.look_cluster_outer);
            }
        }
        layers
    }

    /// A state marker's own rules (its id ends in `-barbEnd`, `-dependencyStart`, …).
    pub(super) fn state_marker<'a>(&'a self, id: &str, in_defs: bool, layers: &mut Layers<'a>) {
        let s = self.rules.state.as_deref().expect("state rules");
        if id.ends_with("-barbEnd") {
            if in_defs {
                layers.push((1, 1), &s.barb_in_defs);
            }
            layers.push((1, 0), &s.barb);
        }
        if id.ends_with("-dependencyStart") || id.ends_with("-dependencyEnd") {
            layers.push((1, 0), &s.dependency);
        }
    }

    /// A state edge path's family rules.
    pub(super) fn state_edge<'a>(&'a self, classes: &str, layers: &mut Layers<'a>) {
        let s = self.rules.state.as_deref().expect("state rules");
        if has(classes, "transition") {
            layers.push((1, 0), &s.transition);
        }
        if has(classes, "note-edge") {
            layers.push((1, 0), &s.note_edge);
        }
    }
}

impl Style {
    /// `element` (of a state node, cluster or label) and its descendants;
    /// `parent` is its parent's classes (`.c > *`).
    pub(super) fn paint_state_tree(&self, dom: &mut Dom, element: NodeId, place: StatePlace, parent: Option<&str>, above: &Arc<Inherited>) {
        if !dom.is_element(element) || self.paint_embedded(dom, element, above) {
            return;
        }
        // What the paint depends on, read from the element before it is
        // painted (borrowed until then; the classes stay for the children).
        let (paint, inner, classes) = {
            let tag = dom.tag(element).unwrap_or_default();
            // The attributes the rules test, read in one pass (the first of
            // a name, as `get_attr` reads it).
            let (mut classes, mut shape, mut stroke, mut fill, mut look, mut color_id) = (None, None, None, None, None, None);
            for (name, value) in dom.attributes(element) {
                let slot = match name {
                    "class" => &mut classes,
                    "data-shape" => &mut shape,
                    "stroke" => &mut stroke,
                    "fill" => &mut fill,
                    "data-look" => &mut look,
                    "data-color-id" => &mut color_id,
                    _ => continue,
                };
                slot.get_or_insert(value);
            }
            let classes = classes.unwrap_or_default();
            let shape = shape.filter(|_| tag == "path");
            let attrs = (stroke, fill);
            let slot = color_id.and_then(|c| c.strip_prefix("color-")).and_then(|n| n.parse::<usize>().ok());
            let slot_of = |s: Option<usize>| s.map(|s| s as u64);
            let draws = draws(dom, element, has(classes, "label"));
            let key = self
                .key('s')
                .number(draws as u64)
                .number(above.id())
                .attributes(own_attributes(dom, element))
                .number(u64::from(place.bits()))
                .some_number(slot_of(place.slot))
                .some_number(slot_of(place.node_slot))
                .some_number(slot_of(place.look_slot))
                .signed(place.section)
                .flag(place.section_root)
                .signed(place.look_section)
                .flag(place.look_section_root)
                .flag(look.is_some())
                .number(place.user)
                .number(place.tracked)
                .text(tag)
                .text(classes)
                .some_text(shape)
                .some_text(attrs.0)
                .some_text(attrs.1)
                .some_text(parent)
                .own(dom, element);
            let paint = self.memo(key, || {
                let paint = self.tree_element(tag, classes, shape, attrs, look.is_some(), place, parent, own(dom, element).as_ref());
                let attributes: Vec<(usize, &str)> = own_attributes(dom, element).collect();
                Painted::below(paint, &attributes, draws, above)
            });
            let inner = place.inner(classes, look, slot, self);
            (paint, inner, (!classes.is_empty()).then(|| classes.to_owned()))
        };
        self.put(dom, element, &paint.settled);
        super::expand_raw(dom, element);
        // Painting a child changes only its own subtree.
        for i in 0..dom.children(element).len() {
            let child = dom.children(element)[i];
            self.paint_state_tree(dom, child, inner, Some(classes.as_deref().unwrap_or("")), &paint.settled.inner);
        }
    }

    /// The paint of a tree element (tag `tag`, classes `classes`, its
    /// `data-shape`, `stroke` and `fill` attributes, whether it has
    /// `data-look`, its parent's classes and its own style) at `place`.
    #[expect(clippy::too_many_arguments, reason = "what an element kind is")]
    fn tree_element(
        &self,
        tag: &str,
        classes: &str,
        shape: Option<&str>,
        attrs: (Option<&str>, Option<&str>),
        look_on: bool,
        place: StatePlace,
        parent: Option<&str>,
        inline: Option<&Paint>,
    ) -> Paint {
        let r = &self.rules;
        let mut layers = Layers::default();
        if tag == "svg" {
            layers.push((0, 1), &r.svg);
        }
        let family = match self.family {
            super::Family::State => self.state_element(tag, classes, shape, attrs, place),
            super::Family::Class => self.class_element(tag, classes, shape, place),
            super::Family::Er => self.er_element(tag, classes, shape, place),
            super::Family::Requirement => self.requirement_element(tag, classes, shape, place),
            super::Family::Usecase => self.usecase_element(tag, classes, shape, place),
            super::Family::Block => self.block_element(tag, classes, shape, place),
            super::Family::Kanban => self.kanban_element(tag, classes, shape, place),
            super::Family::Mindmap => self.mindmap_element(
                tag,
                classes,
                shape,
                StatePlace {
                    look_on_element: look_on,
                    ..place
                },
            ),
            _ => Layers::default(),
        };
        for (score, paint) in family.0 {
            layers.push(score, paint);
        }
        // The shared tail.
        let twin = shape.filter(|t| r.reshapes && super::RESHAPED_TAGS.contains(t));
        if place.in_look_node {
            push_tagged(&mut layers, tag, twin, &["rect", "polygon"], (2, 1), &r.look_rect);
        } else if place.in_look_plain_cluster {
            push_tagged(&mut layers, tag, twin, &["rect"], (2, 1), &r.look_rect);
        }
        if place.in_look_node {
            if tag == "path" {
                layers.push((2, 1), &r.look_path);
            }
            if has(classes, "outer-path") {
                layers.push((3, 0), &r.look_outer_path);
            }
            if tag == "path" && place.in_solid_line {
                layers.push((3, 1), &r.look_solid_line_path);
            }
            push_tagged(&mut layers, tag, twin, &["circle"], (2, 1), &r.look_circle);
        }
        if place.this_look {
            for (target, paint) in &r.look_paints {
                match target {
                    crate::looks::LookTarget::NodeTags(tags) => push_tagged(&mut layers, tag, twin, tags, (2, 1), paint),
                    crate::looks::LookTarget::NodeClass(class) if has(classes, class) => layers.push((3, 0), paint),
                    crate::looks::LookTarget::NodeClasses(list) if list.iter().any(|c| has(classes, c)) => layers.push((3, 0), paint),
                    _ => {}
                }
            }
        }
        // Our rules for the HTML label boxes.
        if place.in_edge_label && place.in_label && tag == "rect" {
            if has(classes, "labelBkg") {
                layers.push((3, 1), &r.tree_bkg);
            }
            if has(classes, "labelP") {
                layers.push((3, 1), &r.tree_p);
            }
        }
        for (i, class) in r.classes.iter().enumerate() {
            if parent.is_some_and(|p| has(p, &class.name)) {
                layers.push((1, 0), &class.children);
            }
            if tag == "tspan" && (i >= 64 || place.user & (1 << i) != 0) {
                layers.push((1, 1), &class.tspan);
            }
        }
        layers.resolve(inline)
    }
}

/// `paint` pushed at `(b, c)` for an element of tag `tag` the rule's
/// `tags` name, and at `(b + 1, c)` for a shape a look redrew as a path
/// (`twin`: its `data-shape`).
fn push_tagged<'a>(layers: &mut Layers<'a>, tag: &str, twin: Option<&str>, tags: &[&str], (b, c): (u8, u8), paint: &'a Paint) {
    if tags.contains(&tag) {
        layers.push((b, c), paint);
    }
    if twin.is_some_and(|t| tags.contains(&t)) {
        layers.push((b + 1, c), paint);
    }
}

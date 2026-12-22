//! The sequence diagram's theme as painter-written attributes (Mermaid
//! 13's SVG, jdi #697): `diagrams/sequence/styles.js` (and the shared
//! head of `styles.ts` that reaches sequence elements), each rule a table
//! entry with the element kind it selects; and the arrowheads drawn in
//! place ([`MarkerKind`]).
//!
//! The drawing code writes each element's paint where it creates the
//! element, once the element's attributes are set ([`Theme::write`]): it
//! names the element's kind ([`El`]: its tag, the classes it gives it and
//! the few ancestors the rules name), whose rules are layered once per
//! kind in the v12 cascade's order (by specificity, then source order),
//! under the element's own `style`. Labels the shared label path
//! (`output::svg_text`) draws take theirs as it returns
//! ([`Theme::write_label`]). No stylesheet text is generated or read.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{EdgeEnd, MarkerSpec, Orient, Paint, arrowhead_at, own};
use crate::theme::stylesheet::{Options, declared, nested_svg_paint, root_declarations};
use crate::theme::vars::Res;
use crate::theme::vars::key as K;
use crate::theme::vars::{nullish, s as text, to_string};
use rustc_hash::FxHashMap;
use serde_json::Value;
use std::cell::{Cell, RefCell};

/// The classes the rules select, as bits.
pub(crate) mod class {
    pub(crate) const ACTOR: u32 = 1;
    pub(crate) const ACTOR_MAN: u32 = 1 << 1;
    pub(crate) const ACTOR_LINE: u32 = 1 << 2;
    pub(crate) const INNER_ARC: u32 = 1 << 3;
    pub(crate) const MESSAGE_LINE0: u32 = 1 << 4;
    pub(crate) const MESSAGE_LINE1: u32 = 1 << 5;
    pub(crate) const SEQUENCE_NUMBER: u32 = 1 << 6;
    pub(crate) const MESSAGE_TEXT: u32 = 1 << 7;
    pub(crate) const LABEL_BOX: u32 = 1 << 8;
    pub(crate) const LABEL_TEXT: u32 = 1 << 9;
    pub(crate) const LOOP_TEXT: u32 = 1 << 10;
    pub(crate) const SECTION_TITLE: u32 = 1 << 11;
    pub(crate) const LOOP_LINE: u32 = 1 << 12;
    pub(crate) const NOTE: u32 = 1 << 13;
    pub(crate) const NOTE_TEXT: u32 = 1 << 14;
    pub(crate) const ACTIVATION0: u32 = 1 << 15;
    pub(crate) const ACTIVATION1: u32 = 1 << 16;
    pub(crate) const ACTIVATION2: u32 = 1 << 17;
    pub(crate) const POPUP_PANEL: u32 = 1 << 18;
    pub(crate) const RECT: u32 = 1 << 19;
    pub(crate) const TEXT: u32 = 1 << 20;
    pub(crate) const OUTER_PATH: u32 = 1 << 21;
    pub(crate) const MARKER: u32 = 1 << 22;

    /// The bits of a `class` attribute.
    pub(crate) fn bits(classes: &str) -> u32 {
        classes.split(crate::parse::js_space).fold(0, |bits, c| {
            bits | match c {
                "actor" => ACTOR,
                "actor-man" => ACTOR_MAN,
                "actor-line" => ACTOR_LINE,
                "innerArc" => INNER_ARC,
                "messageLine0" => MESSAGE_LINE0,
                "messageLine1" => MESSAGE_LINE1,
                "sequenceNumber" => SEQUENCE_NUMBER,
                "messageText" => MESSAGE_TEXT,
                "labelBox" => LABEL_BOX,
                "labelText" => LABEL_TEXT,
                "loopText" => LOOP_TEXT,
                "sectionTitle" => SECTION_TITLE,
                "loopLine" => LOOP_LINE,
                "note" => NOTE,
                "noteText" => NOTE_TEXT,
                "activation0" => ACTIVATION0,
                "activation1" => ACTIVATION1,
                "activation2" => ACTIVATION2,
                "actorPopupMenuPanel" => POPUP_PANEL,
                "rect" => RECT,
                "text" => TEXT,
                "outer-path" => OUTER_PATH,
                "marker" => MARKER,
                _ => 0,
            }
        })
    }
}

/// The tags the rules name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Tag {
    Svg,
    Text,
    Tspan,
    Rect,
    Circle,
    Line,
    G,
    Other,
}

impl Tag {
    pub(crate) fn of(tag: &str) -> Self {
        match tag {
            "svg" => Self::Svg,
            "text" => Self::Text,
            "tspan" => Self::Tspan,
            "rect" => Self::Rect,
            "circle" => Self::Circle,
            "line" => Self::Line,
            "g" => Self::G,
            _ => Self::Other,
        }
    }
}

/// What a rule selects.
#[derive(Clone, Copy)]
enum Select {
    /// An `svg` inside the diagram.
    NestedSvg,
    /// An element with every class of the mask.
    Class(u32),
    /// A `tag` element with every class of the mask.
    Tagged(Tag, u32),
    /// A `tag` element with the classes and a `data-look`.
    Looked(Tag, u32),
    /// A `tspan` whose parent has the classes (`tag`: and is that element).
    ChildTspan(Option<Tag>, u32),
    /// A `tspan` inside a `text.text`.
    TspanInTextText,
    /// A `circle` inside an `.actor-man`.
    CircleInActorMan,
    /// Any `line`.
    Line,
    /// A `rect.rect` inside a `g`.
    RectInG,
}

/// One rule: what it selects, its specificity (classes and attributes,
/// tags; the scope's id is every rule's) and its declarations.
struct Rule {
    select: Select,
    specificity: (u8, u8),
    paint: Paint,
}

/// Where an element stands, as far as the rules look.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Context {
    parent_is_text: bool,
    parent_classes: u32,
    in_actor_man: bool,
    in_g: bool,
    in_text_text: bool,
}

/// An element's kind, as far as the rules look: its tag, its classes,
/// whether it has a `data-look`, and where it stands (only what the rules
/// of its tag look at).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct El {
    tag: Tag,
    classes: u32,
    looked: bool,
    at: Context,
}

impl El {
    /// A `tag` element with the classes `classes` ([`class`] bits).
    pub(crate) fn new(tag: Tag, classes: u32) -> Self {
        Self {
            tag,
            classes,
            looked: false,
            at: Context::default(),
        }
    }

    /// With a `data-look`.
    pub(crate) fn looked(mut self) -> Self {
        self.looked = true;
        self
    }

    /// A `rect` inside a `g` (`g rect.rect`).
    pub(crate) fn in_g(mut self, in_g: bool) -> Self {
        self.at.in_g = in_g;
        self
    }

    /// A `circle` inside an `.actor-man` (`.actor-man circle`).
    pub(crate) fn in_actor_man(mut self) -> Self {
        self.at.in_actor_man = true;
        self
    }

    /// A `tspan` whose parent is the `text` with the classes `classes`
    /// (`.c>tspan`, `text.text tspan`).
    pub(crate) fn tspan_in_text(classes: u32) -> Self {
        let mut el = Self::new(Tag::Tspan, 0);
        el.at.parent_is_text = true;
        el.at.parent_classes = classes;
        el.at.in_text_text = classes & class::TEXT != 0;
        el
    }

    /// A `tspan` deeper inside the `text` with the classes `classes`.
    fn tspan_below_text(classes: u32) -> Self {
        let mut el = Self::new(Tag::Tspan, 0);
        el.at.in_text_text = classes & class::TEXT != 0;
        el
    }
}

/// The rules' paint of an element kind under an inline style.
type Memo = FxHashMap<(El, Option<String>), Option<Paint>>;

/// The theme values the sequence rules fill in, and the rules.
pub(crate) struct Theme {
    /// Whether the rules reach the diagram: they are scoped to the root's
    /// id, which the renderer leaves out for the literal render id `id`
    /// (restored for a native theme).
    styled: bool,
    /// `styles.ts`' root rule (`&{…}`).
    root: Paint,
    /// In source order.
    rules: Vec<Rule>,
    /// `[id$="-arrowhead"] path` and `[id$="-crosshead"] path`:
    /// `{fill:${signalColor};stroke:${signalColor}}`.
    signal_path: Paint,
    /// `[id$="-sequencenumber"]{fill:${signalColor}}` (the marker).
    sequence_number_marker: Paint,
    /// The paint of each element kind and inline style written so far.
    memo: RefCell<Memo>,
    /// `url(#<render id>-drop-shadow)`, and whether a `filter` refers to it.
    shadow: String,
    shadowed: Cell<bool>,
}

impl Theme {
    /// The values of the render configuration `config`, for the render
    /// id `id`.
    pub(crate) fn new(config: &Value, id: &str) -> Res<Self> {
        let styled = crate::diagrams::document::scoped_without_default_id(id, config);
        let o = Options::of(config, id);
        if !styled {
            return Ok(Self {
                styled,
                root: Paint::default(),
                rules: vec![],
                signal_path: Paint::default(),
                sequence_number_marker: Paint::default(),
                memo: RefCell::default(),
                shadow: format!("url(#{id}-drop-shadow)"),
                shadowed: Cell::new(false),
            });
        }
        let v = |name: &str| declared(&o.text(crate::theme::vars::Key::name(name)));
        let own_shadow = format!("url(#{id}-drop-shadow)");
        // The redux themes' `url(#drop-shadow)` is this SVG's filter.
        let shadow = to_string(&nullish(o.get(K::DROP_SHADOW), text("none"))).replacen("url(#drop-shadow)", &own_shadow, 1);
        let shadow = declared(&shadow)?;
        let stroke = declared(&to_string(&nullish(o.get(K::STROKE_WIDTH), Some(1.into()))))?;
        let (actor_border, actor_bkg) = (v("actorBorder")?, v("actorBkg")?);
        let (note_border, note_bkg) = (v("noteBorderColor")?, v("noteBkgColor")?);
        let signal = v("signalColor")?;
        let (label_border, label_bkg) = (v("labelBoxBorderColor")?, v("labelBoxBkgColor")?);
        let loop_text = v("loopTextColor")?;
        let (activation_bkg, activation_border) = (v("activationBkgColor")?, v("activationBorderColor")?);
        let paint = |declarations: &[(&str, Option<&str>)]| {
            let set: Vec<(&str, &str)> = declarations.iter().filter_map(|(n, v)| Some((*n, (*v)?))).collect();
            Paint::checked(&set)
        };
        fn s(v: &Option<String>) -> Option<&str> {
            v.as_deref()
        }
        let none = Some("none");
        let mut rules = vec![];
        let mut rule = |select: Select, specificity: (u8, u8), p: Paint| {
            rules.push(Rule {
                select,
                specificity,
                paint: p,
            });
        };
        use Select as S;
        use class as c;
        // `styles.ts`: `svg{font-family:${fontFamily};font-size:${fontSize};}`.
        rule(S::NestedSvg, (0, 1), nested_svg_paint(config)?);
        // `.actor{stroke:${actorBorder};fill:${actorBkg};stroke-width:${stroke};}`
        rule(
            S::Class(c::ACTOR),
            (1, 0),
            paint(&[("stroke", s(&actor_border)), ("fill", s(&actor_bkg)), ("stroke-width", s(&stroke))]),
        );
        // `rect.actor.outer-path[data-look]{filter:${shadow};}`
        rule(S::Looked(Tag::Rect, c::ACTOR | c::OUTER_PATH), (3, 1), paint(&[("filter", s(&shadow))]));
        // `rect.note[data-look]{stroke:${noteBorderColor};fill:${noteBkgColor};filter:${shadow};}`
        rule(
            S::Looked(Tag::Rect, c::NOTE),
            (2, 1),
            paint(&[("stroke", s(&note_border)), ("fill", s(&note_bkg)), ("filter", s(&shadow))]),
        );
        // `text.actor>tspan{fill:${actorTextColor};stroke:none;}`
        rule(
            S::ChildTspan(Some(Tag::Text), c::ACTOR),
            (1, 2),
            paint(&[("fill", s(&v("actorTextColor")?)), ("stroke", none)]),
        );
        // `.actor-line{stroke:${actorLineColor};}`
        rule(S::Class(c::ACTOR_LINE), (1, 0), paint(&[("stroke", s(&v("actorLineColor")?))]));
        // `.innerArc{stroke-width:1.5;stroke-dasharray:none;}`
        rule(
            S::Class(c::INNER_ARC),
            (1, 0),
            Paint::checked(&[("stroke-width", "1.5"), ("stroke-dasharray", "none")]),
        );
        // `.messageLine0{stroke-width:1.5;stroke-dasharray:none;stroke:${signalColor};}`
        rule(
            S::Class(c::MESSAGE_LINE0),
            (1, 0),
            paint(&[("stroke-width", Some("1.5")), ("stroke-dasharray", none), ("stroke", s(&signal))]),
        );
        // `.messageLine1{stroke-width:1.5;stroke-dasharray:2,2;stroke:${signalColor};}`
        rule(
            S::Class(c::MESSAGE_LINE1),
            (1, 0),
            paint(&[("stroke-width", Some("1.5")), ("stroke-dasharray", Some("2,2")), ("stroke", s(&signal))]),
        );
        // `.sequenceNumber{fill:${sequenceNumberColor};}`
        rule(S::Class(c::SEQUENCE_NUMBER), (1, 0), paint(&[("fill", s(&v("sequenceNumberColor")?))]));
        // `.messageText{fill:${signalTextColor};stroke:none;}`
        rule(
            S::Class(c::MESSAGE_TEXT),
            (1, 0),
            paint(&[("fill", s(&v("signalTextColor")?)), ("stroke", none)]),
        );
        // `.labelBox{stroke:${labelBoxBorderColor};fill:${labelBoxBkgColor};filter:${labelBoxShadow};}`
        rule(
            S::Class(c::LABEL_BOX),
            (1, 0),
            paint(&[("stroke", s(&label_border)), ("fill", s(&label_bkg)), ("filter", s(&shadow))]),
        );
        // `.labelText,.labelText>tspan{fill:${labelTextColor};stroke:none;}`
        let label_text = paint(&[("fill", s(&v("labelTextColor")?)), ("stroke", none)]);
        rule(S::Class(c::LABEL_TEXT), (1, 0), label_text.clone());
        rule(S::ChildTspan(None, c::LABEL_TEXT), (1, 1), label_text);
        // `.loopText,.loopText>tspan{fill:${loopTextColor};stroke:none;}`
        let loop_paint = paint(&[("fill", s(&loop_text)), ("stroke", none)]);
        rule(S::Class(c::LOOP_TEXT), (1, 0), loop_paint.clone());
        rule(S::ChildTspan(None, c::LOOP_TEXT), (1, 1), loop_paint.clone());
        // `.sectionTitle,.sectionTitle>tspan{fill:${loopTextColor};stroke:none;}`
        rule(S::Class(c::SECTION_TITLE), (1, 0), loop_paint.clone());
        rule(S::ChildTspan(None, c::SECTION_TITLE), (1, 1), loop_paint);
        // `.loopLine{stroke-width:2px;stroke-dasharray:2,2;stroke:${labelBoxBorderColor};fill:${labelBoxBorderColor};}`
        rule(
            S::Class(c::LOOP_LINE),
            (1, 0),
            paint(&[
                ("stroke-width", Some("2px")),
                ("stroke-dasharray", Some("2,2")),
                ("stroke", s(&label_border)),
                ("fill", s(&label_border)),
            ]),
        );
        // `.note{stroke:${noteBorderColor};fill:${noteBkgColor};}`
        rule(S::Class(c::NOTE), (1, 0), paint(&[("stroke", s(&note_border)), ("fill", s(&note_bkg))]));
        // `.noteText,.noteText>tspan{fill:${noteTextColor};stroke:none;}`
        let note_text = paint(&[("fill", s(&v("noteTextColor")?)), ("stroke", none)]);
        rule(S::Class(c::NOTE_TEXT), (1, 0), note_text.clone());
        rule(S::ChildTspan(None, c::NOTE_TEXT), (1, 1), note_text);
        // `.activation0{…}`, `.activation1{…}`, `.activation2{…}`:
        // `{fill:${activationBkgColor};stroke:${activationBorderColor};}`
        let activation = paint(&[("fill", s(&activation_bkg)), ("stroke", s(&activation_border))]);
        for bit in [c::ACTIVATION0, c::ACTIVATION1, c::ACTIVATION2] {
            rule(S::Class(bit), (1, 0), activation.clone());
        }
        // `.actorPopupMenu{position:absolute;}`: no effect on SVG.
        // `.actorPopupMenuPanel{position:absolute;fill:${actorBkg};box-shadow:0px 8px 16px 0px rgba(0,0,0,0.2);filter:drop-shadow(3px 5px 2px rgb(0 0 0 / 0.4));}`
        rule(
            S::Class(c::POPUP_PANEL),
            (1, 0),
            paint(&[
                ("fill", s(&actor_bkg)),
                ("box-shadow", Some("0px 8px 16px 0px rgba(0,0,0,0.2)")),
                ("filter", Some("drop-shadow(3px 5px 2px rgb(0 0 0 / 0.4))")),
            ]),
        );
        // `.actor-man circle,line{fill:${actorBkg};stroke-width:2px;}`
        let actor_man = paint(&[("fill", s(&actor_bkg)), ("stroke-width", Some("2px"))]);
        rule(S::CircleInActorMan, (1, 1), actor_man.clone());
        rule(S::Line, (0, 1), actor_man);
        // `g rect.rect{filter:${shadow};stroke:${nodeBorder};}`
        rule(S::RectInG, (1, 2), paint(&[("filter", s(&shadow)), ("stroke", s(&v("nodeBorder")?))]));
        if crate::theme::native_variables(config).is_some() {
            // `text.text,text.text tspan,.messageText,.loopText>tspan,.sectionTitle,text.actor.actor-man>tspan{stroke:${background};stroke-width:3px;stroke-linejoin:round;paint-order:stroke;}`
            let halo = paint(&[
                ("stroke", s(&v("background")?)),
                ("stroke-width", Some("3px")),
                ("stroke-linejoin", Some("round")),
                ("paint-order", Some("stroke")),
            ]);
            rule(S::Tagged(Tag::Text, c::TEXT), (1, 1), halo.clone());
            rule(S::TspanInTextText, (1, 2), halo.clone());
            rule(S::Class(c::MESSAGE_TEXT), (1, 0), halo.clone());
            rule(S::ChildTspan(None, c::LOOP_TEXT), (1, 1), halo.clone());
            rule(S::Class(c::SECTION_TITLE), (1, 0), halo.clone());
            rule(S::ChildTspan(Some(Tag::Text), c::ACTOR | c::ACTOR_MAN), (2, 2), halo);
        }
        let signal_path = paint(&[("fill", s(&signal)), ("stroke", s(&signal))]);
        let sequence_number_marker = paint(&[("fill", s(&signal))]);
        Ok(Self {
            styled,
            root: Paint::checked(&root_declarations(config)?),
            rules,
            signal_path,
            sequence_number_marker,
            memo: RefCell::default(),
            shadow: format!("url(#{id}-drop-shadow)"),
            shadowed: Cell::new(false),
        })
    }

    /// The root's paint (`&{…}`), when the rules reach the diagram.
    pub(crate) fn write_root(&self, dom: &mut Dom, root: NodeId) {
        if self.styled {
            self.root.write(dom, root, None);
        }
    }

    /// The rules' paint of an element, layered in the cascade's order,
    /// under `inline` (its own `style`).
    fn paint(&self, tag: Tag, classes: u32, looked: bool, at: Context, inline: Option<Paint>) -> Option<Paint> {
        let mut matched: Vec<&Rule> = vec![];
        for rule in &self.rules {
            let hit = match rule.select {
                Select::NestedSvg => tag == Tag::Svg,
                Select::Class(mask) => classes & mask == mask,
                Select::Tagged(t, mask) => tag == t && classes & mask == mask,
                Select::Looked(t, mask) => tag == t && looked && classes & mask == mask,
                Select::ChildTspan(parent, mask) => tag == Tag::Tspan && at.parent_classes & mask == mask && (parent.is_none() || at.parent_is_text),
                Select::TspanInTextText => tag == Tag::Tspan && at.in_text_text,
                Select::CircleInActorMan => tag == Tag::Circle && at.in_actor_man,
                Select::Line => tag == Tag::Line,
                Select::RectInG => tag == Tag::Rect && classes & class::RECT != 0 && at.in_g,
            };
            if hit {
                matched.push(rule);
            }
        }
        if matched.is_empty() {
            return inline;
        }
        // Stable: source order within one specificity.
        matched.sort_by_key(|r| r.specificity);
        let mut paint = matched[0].paint.clone();
        for rule in &matched[1..] {
            paint = paint.over(&rule.paint);
        }
        Some(match inline {
            Some(inline) => paint.over(&inline),
            None => paint,
        })
    }

    /// Writes the paint of the element `node` of the kind `el`, once its
    /// attributes are set: the rules' paint under its own `style` (the
    /// attribute and the declarations set through [`Dom::style`]), which
    /// it replaces.
    pub(crate) fn write(&self, dom: &mut Dom, node: NodeId, el: El) {
        let inline = match (dom.get_attr(node, "style"), dom.inline_style(node)) {
            (None, None) => None,
            (attribute, declarations) => {
                let text = match (attribute, declarations) {
                    (Some(a), Some(d)) => format!("{a};{d}"),
                    (a, d) => d.or(a.map(str::to_owned)).unwrap_or_default(),
                };
                Some(text)
            }
        };
        let styled = inline.is_some();
        let mut memo = self.memo.borrow_mut();
        let paint = memo
            .entry((el, inline))
            .or_insert_with_key(|(el, _)| self.paint(el.tag, el.classes, el.looked, el.at, own(dom, node)));
        if styled {
            dom.remove_attr(node, "style");
            dom.clear_style(node);
        }
        if let Some(paint) = paint {
            paint.write(dom, node, None);
        }
        if dom.get_attr(node, "filter").is_some_and(|f| f.contains(&self.shadow)) {
            self.shadowed.set(true);
        }
    }

    /// Writes the paint of a label the shared label path drew into
    /// `label` (its `<text>` of the classes `classes`, the formulas' and
    /// icons' elements beside it), under each element's inline style.
    pub(crate) fn write_label(&self, dom: &mut Dom, label: NodeId, classes: u32) {
        for node in dom.descendants(label) {
            let Some(tag) = dom.tag(node).map(Tag::of) else { continue };
            let el = match tag {
                Tag::Tspan => {
                    let parent = dom.parent(node).expect("a tspan inside its text");
                    match dom.tag(parent) {
                        Some("text") if dom.get_attr(parent, "class").is_some() => El::tspan_in_text(classes),
                        Some("text") => El::tspan_in_text(0),
                        // A run's `tspan` inside its line's (or a link).
                        _ => El::tspan_below_text(classes),
                    }
                }
                // The label's own text carries the classes; a formula's
                // glyphs have none.
                Tag::Text if dom.get_attr(node, "class").is_some() => El::new(tag, classes),
                Tag::Rect => El::new(tag, 0).in_g(true),
                _ => El::new(tag, 0),
            };
            self.write(dom, node, el);
        }
    }

    /// Whether a `filter` written so far refers to the drop shadow
    /// `url(#<render id>-drop-shadow)`.
    pub(crate) fn shadowed(&self) -> bool {
        self.shadowed.get()
    }

    /// The stroke width the element `node` takes, for a marker in
    /// stroke-width units.
    fn stroke_width(&self, dom: &Dom, node: NodeId, parent: &Placement) -> f64 {
        let tag = Tag::of(dom.tag(node).unwrap_or_default());
        let classes = dom.get_attr(node, "class").map_or(0, class::bits);
        let inline = own(dom, node);
        let painted = self.paint(tag, classes, dom.get_attr(node, "data-look").is_some(), parent.0, inline);
        let width = painted
            .as_ref()
            .and_then(|p| p.get("stroke-width").map(str::to_owned))
            .or_else(|| computed(dom, node, "stroke-width"))
            .unwrap_or_else(|| "1".into());
        number(&width)
    }

    /// Draws the arrowhead `kind` at `end` of the element `node`, as the
    /// `nth` copy after it (`parent`: where `node` stands).
    pub(crate) fn arrowhead(&self, dom: &mut Dom, node: NodeId, nth: usize, kind: MarkerKind, end: EdgeEnd, parent: &Placement) {
        let spec = kind.spec();
        let stroke_width = if spec.stroke_units { self.stroke_width(dom, node, parent) } else { 1.0 };
        let site = dom.parent(node).expect("a placed element");
        let content = kind.content(self);
        let stroked = match &content.stroke {
            Some(stroke) => stroke != "none",
            None => kind.marker_stroke(dom, site).is_some_and(|s| s != "none"),
        };
        let spec = MarkerSpec {
            bounds: kind.bounds(stroked, content.stroke_width),
            ..spec
        };
        let index = dom.children(site).iter().rposition(|&c| c == node).expect("a child") + 1 + nth;
        let (_, into) = arrowhead_at(dom, site, index, "marker", &spec, None, end, stroke_width);
        let g = dom.children(site)[index];
        // What the content inherits at the marker and not at the copy's place.
        for (name, value) in kind.marker_paint(self) {
            if computed(dom, site, name).as_deref() != Some(value.as_str()) {
                dom.attr(g, name, value);
            }
        }
        if let Some(transform) = &parent.1 {
            let placed = dom.get_attr(g, "transform").unwrap_or_default().to_owned();
            dom.attr(g, "transform", format!("{transform} {placed}"));
        }
        let shape = dom.append(into, content.tag);
        for (name, value) in content.attributes {
            dom.attr(shape, name, value);
        }
        if let Some(paint) = &content.paint {
            paint.write(dom, shape, None);
        }
    }
}

/// The context of an element placed at the root, for [`Theme::arrowhead`]:
/// what the rules see of its ancestors, and the element's own `transform`
/// (which the copy takes first).
#[derive(Clone, Default)]
pub(crate) struct Placement(Context, pub(crate) Option<String>);

impl Placement {
    /// An element inside an `.actor-man` group (the control's arrow).
    pub(crate) fn in_actor_man(transform: String) -> Self {
        Self(
            Context {
                parent_classes: class::ACTOR_MAN,
                in_actor_man: true,
                in_g: true,
                ..Context::default()
            },
            Some(transform),
        )
    }
}

/// The value of an inherited property at `node`: its nearest statement on
/// it or an ancestor (`style` before the attribute; `inherit` defers).
fn computed(dom: &Dom, node: NodeId, name: &str) -> Option<String> {
    let mut at = Some(node);
    while let Some(n) = at {
        let from_style = dom.inline_style(n).and_then(|style| {
            style.split(';').rev().find_map(|d| {
                let (k, v) = d.split_once(':')?;
                (k.trim() == name).then(|| v.trim().to_owned())
            })
        });
        if let Some(v) = from_style.or_else(|| dom.get_attr(n, name).map(|v| v.trim().to_owned()))
            && v != "inherit"
        {
            return Some(v);
        }
        at = dom.parent(n);
    }
    None
}

/// A length in user units (`px` or none); NaN otherwise.
fn number(value: &str) -> f64 {
    let v = value.trim();
    v.strip_suffix("px").unwrap_or(v).trim().parse().unwrap_or(f64::NAN)
}

/// The arrowheads and markers a sequence diagram draws (`insert*Head`,
/// the control participant's arrow), as Mermaid's `<marker>` elements
/// described them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkerKind {
    Arrowhead,
    Crosshead,
    FilledHead,
    SequenceNumber,
    SolidTop,
    SolidBottom,
    StickTop,
    StickBottom,
    /// The control participant's arrow (`filled-head-control`).
    Control,
}

/// A marker's content: one shape.
struct Content {
    tag: &'static str,
    attributes: &'static [(&'static str, &'static str)],
    /// Its stroke and stroke width as written or styled (`None`: inherited).
    stroke: Option<String>,
    stroke_width: Option<f64>,
    /// The rule's paint over the attributes.
    paint: Option<Paint>,
}

impl MarkerKind {
    /// The marker of a `url(#<id>-<name>)` reference's name.
    pub(crate) fn of(name: &str) -> Option<Self> {
        Some(match name {
            "arrowhead" => Self::Arrowhead,
            "crosshead" => Self::Crosshead,
            "filled-head" => Self::FilledHead,
            "sequencenumber" => Self::SequenceNumber,
            "solidTopArrowHead" => Self::SolidTop,
            "solidBottomArrowHead" => Self::SolidBottom,
            "stickTopArrowHead" => Self::StickTop,
            "stickBottomArrowHead" => Self::StickBottom,
            _ => return None,
        })
    }

    /// The `<marker>`'s attributes.
    fn spec(self) -> MarkerSpec {
        let (reference, size, stroke_units, orient) = match self {
            Self::Arrowhead => ((7.9, 5.0), (12.0, 12.0), false, Orient::AutoStartReverse),
            Self::Crosshead => ((4.0, 4.5), (15.0, 8.0), true, Orient::Auto),
            Self::FilledHead => ((15.5, 7.0), (20.0, 28.0), true, Orient::Auto),
            Self::SequenceNumber => ((15.0, 15.0), (60.0, 40.0), true, Orient::Auto),
            Self::SolidTop => ((7.9, 7.25), (12.0, 12.0), false, Orient::AutoStartReverse),
            Self::SolidBottom => ((7.9, 0.75), (12.0, 12.0), false, Orient::AutoStartReverse),
            Self::StickTop => ((7.5, 7.0), (12.0, 12.0), false, Orient::AutoStartReverse),
            Self::StickBottom => ((7.5, 0.0), (12.0, 12.0), false, Orient::AutoStartReverse),
            Self::Control => ((11.0, 5.8), (20.0, 28.0), true, Orient::Fixed(172.5)),
        };
        MarkerSpec {
            view_box: None,
            reference,
            size,
            stroke_units,
            orient,
            aspect: None,
            bounds: None,
        }
    }

    /// The content's shape.
    fn content(self, theme: &Theme) -> Content {
        let path = |d: &'static [(&'static str, &'static str)]| Content {
            tag: "path",
            attributes: d,
            stroke: None,
            stroke_width: None,
            paint: None,
        };
        let signal = || Some(theme.signal_path.clone()).filter(|p| !p.is_empty());
        match self {
            Self::Arrowhead => {
                let paint = signal();
                Content {
                    stroke: paint.as_ref().and_then(|p| p.get("stroke").map(str::to_owned)),
                    paint,
                    ..path(&[("d", "M 0 0.5 L 10 5 L 0 9.5 L 1.5 5 z")])
                }
            }
            Self::Crosshead => {
                // The attributes, under the rule, under the inline
                // `stroke-dasharray: 0, 0`.
                let mut paint = Paint::checked(&[("fill", "none"), ("stroke", "#000000"), ("stroke-width", "1pt")]);
                if let Some(rule) = signal() {
                    paint = paint.over(&rule);
                }
                paint = paint.over(&Paint::from_style("stroke-dasharray: 0, 0"));
                Content {
                    tag: "path",
                    attributes: &[("d", "M 1.5,2 L 6.5,7 M 6.5,2 L 1.5,7")],
                    stroke: paint.get("stroke").map(str::to_owned),
                    stroke_width: Some(f64::NAN),
                    paint: Some(paint),
                }
            }
            Self::FilledHead => path(&[("d", "M 18,7 L 9,12.5 L 12,7 L 9,1.5 Z")]),
            Self::SequenceNumber => Content {
                tag: "circle",
                attributes: &[("cx", "15"), ("cy", "15"), ("r", "6")],
                stroke: None,
                stroke_width: None,
                paint: None,
            },
            Self::SolidTop => path(&[("d", "M 0 0.5 L 10 8 L 1 8 z")]),
            Self::SolidBottom => path(&[("d", "M 1 0 L 10 0 L 0 7.5 z")]),
            Self::StickTop | Self::StickBottom => Content {
                tag: "path",
                attributes: if self == Self::StickTop {
                    &[
                        ("d", "M 0.5 1 L 7 7"),
                        ("stroke", "black"),
                        ("stroke-width", "1.5"),
                        ("fill", "none"),
                        ("stroke-linecap", "round"),
                    ]
                } else {
                    &[
                        ("d", "M 0.5 6 L 7 0"),
                        ("stroke", "black"),
                        ("stroke-width", "1.5"),
                        ("fill", "none"),
                        ("stroke-linecap", "round"),
                    ]
                },
                stroke: Some("black".into()),
                stroke_width: Some(1.5),
                paint: None,
            },
            Self::Control => path(&[("d", "M 14.4 5.6 L 7.2 10.4 L 8.8 5.6 L 7.2 0.8 Z")]),
        }
    }

    /// The paint of the `<marker>` element itself, which its content
    /// inherits: the copy states it where its place inherits otherwise.
    fn marker_paint(self, theme: &Theme) -> Vec<(&'static str, String)> {
        match self {
            Self::SequenceNumber => theme
                .sequence_number_marker
                .get("fill")
                .map(|f| vec![("fill", f.to_owned())])
                .unwrap_or_default(),
            Self::Control => vec![("stroke-width", "1.2".into())],
            _ => vec![],
        }
    }

    /// The stroke the content inherits at the marker (in `site`'s
    /// definitions for the control's arrow, else at the root).
    fn marker_stroke(self, dom: &Dom, site: NodeId) -> Option<String> {
        let at = if self == Self::Control { site } else { Dom::ROOT };
        computed(dom, at, "stroke")
    }

    /// The content's bounds, its stroke included (`stroked`, with the
    /// content's stroke width or the inherited 1 or the marker's): `None`
    /// where a marker's content is not bounded, so the copy clips.
    fn bounds(self, stroked: bool, width: Option<f64>) -> Option<(f64, f64, f64, f64)> {
        let points: &[(f64, f64)] = match self {
            Self::Arrowhead => &[(0.0, 0.5), (10.0, 5.0), (0.0, 9.5), (1.5, 5.0)],
            Self::Crosshead => &[(1.5, 2.0), (6.5, 7.0), (6.5, 2.0), (1.5, 7.0)],
            Self::FilledHead => &[(18.0, 7.0), (9.0, 12.5), (12.0, 7.0), (9.0, 1.5)],
            Self::SequenceNumber => &[(9.0, 9.0), (21.0, 21.0)],
            Self::SolidTop => &[(0.0, 0.5), (10.0, 8.0), (1.0, 8.0)],
            Self::SolidBottom => &[(1.0, 0.0), (10.0, 0.0), (0.0, 7.5)],
            Self::StickTop => &[(0.5, 1.0), (7.0, 7.0)],
            Self::StickBottom => &[(0.5, 6.0), (7.0, 0.0)],
            Self::Control => &[(14.4, 5.6), (7.2, 10.4), (8.8, 5.6), (7.2, 0.8)],
        };
        let width = width.unwrap_or(if self == Self::Control { 1.2 } else { 1.0 });
        // A miter join (the default limit 4) bounds the stroke.
        let half = if stroked { width / 2.0 * 4.0 } else { 0.0 };
        if !half.is_finite() {
            return None;
        }
        let b = points
            .iter()
            .fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY), |b, &(x, y)| {
                (b.0.min(x - half), b.1.min(y - half), b.2.max(x + half), b.3.max(y + half))
            });
        Some(b)
    }
}

/// The ends of a `<line>` from its attributes as written.
pub(crate) fn line_ends(dom: &Dom, line: NodeId) -> Option<[EdgeEnd; 2]> {
    let attr = |name: &str| dom.get_attr(line, name).map_or(Some(0.0), |v| Some(number(v)).filter(|v| v.is_finite()));
    crate::output::paint::line_ends((attr("x1")?, attr("y1")?), (attr("x2")?, attr("y2")?))
}

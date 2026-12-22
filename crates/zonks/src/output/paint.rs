//! Paint written by the painters (Mermaid 13's SVG, jdi #697): an
//! element's presentation properties as a record ([`Paint`]) that a family
//! builds in code from its theme values (one function per element kind,
//! each porting the v12 stylesheet rule it names) and from the user's
//! declarations (`classDef`, `style`, `class`, `linkStyle`, `:::`), layered
//! in the precedence the v12 cascade gave them ([`Paint::over`]) and written as
//! attributes. Arrowheads are drawn in place from a static description
//! ([`MarkerSpec`], [`arrowhead`]); no stylesheet, `<marker>` or cascade is
//! involved at render time.
pub(crate) mod inherit;
mod marker_geometry;
use crate::output::dom::{Dom, NodeId};
pub(crate) use crate::output::embed::css::readable;
use crate::output::embed::css::{declarations_in, substitute};
use crate::theme::stylesheet::split_important;
use marker_geometry::{Matrix, num, view_box_matrix};
use std::sync::Arc;

/// A property value and whether it was declared `!important`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Value {
    pub(crate) text: Arc<str>,
    pub(crate) important: bool,
}

impl Value {
    pub(crate) fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            important: false,
        }
    }
}

/// The presentation properties a family writes, in the order they are
/// written ([`Paint::write`]), and whether each is inherited.
pub(crate) const PROPERTIES: &[(&str, bool)] = &[
    ("fill", true),
    ("fill-opacity", true),
    ("stroke", true),
    ("stroke-width", true),
    ("stroke-dasharray", true),
    ("stroke-dashoffset", true),
    ("stroke-linecap", true),
    ("stroke-linejoin", true),
    ("stroke-opacity", true),
    ("paint-order", true),
    ("opacity", false),
    ("filter", false),
    ("color", true),
    ("font-family", true),
    ("font-size", true),
    ("font-weight", true),
    ("font-style", true),
    ("text-anchor", true),
    ("dominant-baseline", true),
    ("text-decoration", false),
    ("cursor", true),
];

/// One element's paint: a value per presentation property
/// ([`PROPERTIES`], `None`: not set here), and the declarations with no
/// attribute form, which the element keeps in `style`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Paint {
    values: [Option<Value>; PROPERTIES.len()],
    /// The other declarations, in declaration order: presentation
    /// properties outside [`PROPERTIES`] (`display`, `overflow`, …), written
    /// as attributes, and those without an attribute (`animation`,
    /// `transform`, …), written in `style`.
    pub(crate) style: Vec<(Arc<str>, Value)>,
}

/// The index of `name` in [`PROPERTIES`].
fn slot(name: &str) -> Option<usize> {
    PROPERTIES.iter().position(|(p, _)| *p == name)
}

/// A CSS-wide keyword, which no presentation attribute holds.
fn css_wide(value: &str) -> bool {
    // Each keyword starts with `i`, `u` or `r`: a value that starts with
    // another printable ASCII character (no white space to trim) is none.
    if let Some(&first) = value.as_bytes().first()
        && (b'!'..=b'~').contains(&first)
        && !matches!(first.to_ascii_lowercase(), b'i' | b'u' | b'r')
    {
        return false;
    }
    let value = value.trim();
    ["initial", "unset", "revert", "revert-layer"]
        .iter()
        .any(|k| value.eq_ignore_ascii_case(k))
}

/// Properties that only matter in HTML: an SVG element ignores them.
fn html_only(name: &str) -> bool {
    matches!(
        name,
        "text-align" | "z-index" | "position" | "vertical-align" | "line-height" | "box-sizing" | "max-width"
    ) || name.starts_with("margin")
        || name.starts_with("padding")
        || name.starts_with("border")
        || name.starts_with("background")
}

impl Paint {
    /// A record with the given properties (theme values: not important).
    pub(crate) fn of(properties: &[(&str, &str)]) -> Self {
        let mut paint = Self::default();
        for (name, value) in properties {
            paint.set(name, Value::new(value));
        }
        paint
    }

    /// Theme values as a v12 stylesheet rule declared them (`prop:${name};`):
    /// [`Self::checked`] of each value as [`crate::theme::stylesheet::filled`]
    /// fills it in; a value the stylesheet could not take is left out (the
    /// render no longer fails on it).
    pub(crate) fn theme(properties: &[(&str, &str)]) -> Self {
        let filled: Vec<(&str, String)> = properties
            .iter()
            .filter_map(|(name, value)| Some((*name, crate::theme::stylesheet::filled(value).ok()?)))
            .collect();
        Self::checked(&filled)
    }

    /// Values a renderer set as inline styles (`selection.style`), each
    /// left out where `selection.style` or CSS drops it
    /// ([`crate::output::dom::style_value`], [`readable`]).
    pub(crate) fn inline(properties: &[(&str, &str)]) -> Self {
        let mut paint = Self::default();
        for (name, value) in properties {
            if let Some(value) = crate::output::dom::style_value(name, value).filter(|v| readable(name, v)) {
                paint.set(name, Value::new(value.trim()));
            }
        }
        paint
    }

    /// A record of theme declarations as a stylesheet rule held them, an
    /// `!important` read ([`split_important`]): what the cascade would drop
    /// (an unreadable colour, an empty value, [`readable`]) is left out.
    pub(crate) fn checked<S: AsRef<str>>(declarations: &[(&str, S)]) -> Self {
        let mut paint = Self::default();
        for (name, value) in declarations {
            let (value, important) = split_important(value.as_ref());
            if readable(name, &value) {
                paint.set(
                    name,
                    Value {
                        text: (&*value).into(),
                        important,
                    },
                );
            }
        }
        paint
    }

    /// A family's theme rule with its values filled in (the graph
    /// painter's): [`Self::checked`].
    pub(crate) fn rule(declarations: &[(&str, &str)]) -> Self {
        Self::checked(declarations)
    }

    /// An element's own `style` text as the cascade read it
    /// ([`own_style`]).
    pub(crate) fn from_style(text: &str) -> Self {
        own_style(text)
    }

    /// Declarations as an element states them ([`Dom::declarations`]), each
    /// property once: what CSS drops left out as [`own_style`] leaves it
    /// out.
    pub(crate) fn of_declarations<'d>(declarations: impl Iterator<Item = (&'d str, &'d str)> + Clone) -> Self {
        if !declarations.clone().all(|(_, value)| one_value(value)) {
            // A value that is more than one: read as the text it stands in.
            let text: Vec<String> = declarations.map(|(name, value)| format!("{name}: {value};")).collect();
            return own_style(&text.join(" "));
        }
        let mut paint = Self::default();
        for (name, value) in declarations.filter(|(name, value)| readable(name, value)) {
            if let Some(text) = substituted(value) {
                paint.set(name, Value { text, important: false });
            }
        }
        paint
    }

    /// The value of `name`.
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.value(name).map(|v| &*v.text)
    }

    /// The value of `name` with its `!important`.
    pub(crate) fn value(&self, name: &str) -> Option<&Value> {
        match slot(name) {
            Some(i) => self.values[i].as_ref(),
            None => self.style.iter().rev().find(|(n, _)| &**n == name).map(|(_, v)| v),
        }
    }

    /// Whether nothing is set.
    pub(crate) fn is_empty(&self) -> bool {
        self.values.iter().all(Option::is_none) && self.style.is_empty()
    }

    /// Its values of the properties `names`.
    pub(crate) fn only(&self, names: &[&str]) -> Self {
        let mut out = Self::default();
        for i in names.iter().filter_map(|name| slot(name)) {
            out.values[i].clone_from(&self.values[i]);
        }
        out
    }

    /// `name` unset here.
    pub(crate) fn remove(&mut self, name: &str) {
        match slot(name) {
            Some(i) => self.values[i] = None,
            None => self.style.retain(|(n, _)| &**n != name),
        }
    }

    /// Every property set, with its value.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &Value)> {
        let slots = PROPERTIES
            .iter()
            .zip(&self.values)
            .filter_map(|((name, _), v)| v.as_ref().map(|v| (*name, v)));
        slots.chain(self.style.iter().map(|(n, v)| (&**n, v)))
    }

    /// [`Self::over`] in place.
    pub(crate) fn layer(&mut self, other: &Paint) {
        *self = std::mem::take(self).over(other);
    }

    /// `name` set to `value` here (a later set replaces an earlier one).
    pub(crate) fn set(&mut self, name: &str, value: Value) {
        match slot(name) {
            Some(i) => self.values[i] = Some(value),
            // A CSS-wide keyword stays in `style` even for a property only
            // HTML reads (`line-height: initial`).
            None if html_only(name) && !css_wide(&value.text) => {}
            None => {
                self.style.retain(|(n, _)| &**n != name);
                self.style.push((name.into(), value));
            }
        }
    }

    /// `other` layered on top of `self`: each property `other` sets wins,
    /// unless only `self`'s value is `!important` (the cascade's order of
    /// a later rule over an earlier one of the same weight, and of an
    /// important declaration over a plain one).
    pub(crate) fn over(mut self, other: &Paint) -> Self {
        let wins = |mine: &Option<Value>, theirs: &Value| !mine.as_ref().is_some_and(|m| m.important && !theirs.important);
        for (i, theirs) in other.values.iter().enumerate() {
            if let Some(theirs) = theirs
                && wins(&self.values[i], theirs)
            {
                self.values[i] = Some(theirs.clone());
            }
        }
        for (name, theirs) in &other.style {
            let mine = self.style.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
            if wins(&mine, theirs) {
                self.style.retain(|(n, _)| n != name);
                self.style.push((name.clone(), theirs.clone()));
            }
        }
        self
    }

    /// Every declaration made `!important`: zonks writes a `classDef`'s
    /// declarations so (`theme::classes::class_rules`, Mermaid's
    /// `cssImportantStyles`), which lifts them over the theme and a plain
    /// inline style.
    pub(crate) fn important(mut self) -> Self {
        for value in self.values.iter_mut().flatten() {
            value.important = true;
        }
        for (_, value) in &mut self.style {
            value.important = true;
        }
        self
    }

    /// The record as markup attributes (` name="value"`, in [`PROPERTIES`]
    /// order, then `style`), for markup a painter inserts as text.
    pub(crate) fn markup(&self) -> String {
        let mut out = String::new();
        for (i, (name, _)) in PROPERTIES.iter().enumerate() {
            if let Some(value) = &self.values[i] {
                out.push_str(&format!(" {name}=\"{}\"", crate::output::dom::escape_attribute(&value.text)));
            }
        }
        if !self.style.is_empty() {
            let style = self.style.iter().map(|(n, v)| format!("{n}: {}", v.text)).collect::<Vec<_>>().join("; ");
            out.push_str(&format!(" style=\"{}\"", crate::output::dom::escape_attribute(&style)));
        }
        out
    }

    /// Writes the record on `node`: each property as its attribute (in
    /// [`PROPERTIES`] order, then the other [`PRESENTATION`] properties in
    /// declaration order, replacing an attribute of that name), except an
    /// inherited property equal to `inherited`'s (the parent's paint); a
    /// CSS-wide keyword (`initial`, `unset`, `revert`, `revert-layer`) and
    /// the declarations without an attribute as `style`.
    pub(crate) fn write(&self, dom: &mut Dom, node: NodeId, inherited: Option<&Paint>) {
        let keyword = css_wide;
        let mut style = String::new();
        let mut push = |name: &str, value: &str| {
            if !style.is_empty() {
                style.push_str("; ");
            }
            style.push_str(name);
            style.push_str(": ");
            style.push_str(value);
        };
        for (i, (name, inherits)) in PROPERTIES.iter().enumerate() {
            let Some(value) = &self.values[i] else { continue };
            if *inherits && inherited.is_some_and(|p| p.values[i].as_ref().is_some_and(|v| v.text == value.text)) {
                continue;
            }
            if keyword(&value.text) {
                push(name, &value.text);
            } else {
                dom.attr_static(node, name, &value.text);
            }
        }
        for (name, value) in &self.style {
            if PRESENTATION.contains(&&**name) && !keyword(&value.text) {
                dom.attr(node, name, &*value.text);
            } else {
                push(name, &value.text);
            }
        }
        if !style.is_empty() {
            dom.attr(node, "style", style);
        }
    }
}

/// What `node` and every element below it state themselves, written as
/// Mermaid 13 writes it ([`Paint::write`]: a presentation property as its
/// attribute, replacing one; CSS-wide keywords and properties without an
/// attribute kept in `style`; what has no effect on an SVG element
/// dropped), each over the paint `rules` gives the element (the family's
/// rules that reach it), as the cascade put an inline style over the
/// rules: the declarations the shared label writers
/// (`output::svg_text`, `text::inline`) and `selection.style` set, and a
/// `style` attribute (the user's text). A family's own elements take
/// their paint directly. `node` is not the root.
pub(crate) fn inline_styles(dom: &mut Dom, node: NodeId, rules: &dyn Fn(&Dom, NodeId) -> Option<Paint>) {
    for n in std::iter::once(node).chain(dom.descendants(node)) {
        if !dom.is_element(n) {
            continue;
        }
        let ruled = rules(dom, n);
        if ruled.is_none() && dom.get_attr(n, "style").is_none() && (dom.declarations(n).is_none() || attributes_of_declarations(dom, n)) {
            continue;
        }
        let own = own(dom, n).unwrap_or_default();
        dom.remove_attr(n, "style");
        dom.clear_style(n);
        ruled.unwrap_or_default().over(&own).write(dom, n, None);
    }
}

/// What the element states itself, over any rule: its `style` attribute
/// under its declarations ([`Dom::style`], [`Dom::declare`]); `None`
/// without either.
pub(crate) fn own(dom: &Dom, node: NodeId) -> Option<Paint> {
    let style = dom.get_attr(node, "style").map(own_style);
    let Some(declarations) = dom.declarations(node) else {
        return style;
    };
    let declared = Paint::of_declarations(declarations);
    Some(match style {
        Some(style) => style.over(&declared),
        None => declared,
    })
}

/// The declarations of `node`, an element no rule reaches and without a
/// `style` attribute, turned into its attributes as [`Paint::write`]
/// would write them; `false` (nothing changed) where one of them is not
/// just a value of [`PROPERTIES`].
fn attributes_of_declarations(dom: &mut Dom, node: NodeId) -> bool {
    // The declaration of each property, by slot.
    let mut order = [None; PROPERTIES.len()];
    for (index, (name, value)) in dom.declarations(node).into_iter().flatten().enumerate() {
        match slot(name) {
            Some(slot) if one_value(value) && !value.contains("var(") && readable(name, value) && !css_wide(value) => order[slot] = Some(index),
            _ => return false,
        }
    }
    let named = order.iter().zip(PROPERTIES).filter_map(|(index, (name, _))| Some(((*index)?, *name)));
    dom.declarations_to_attrs(node, named);
    true
}

/// Whether `value` is the whole value of a declaration when written in a
/// `style` text: trimmed, no `;` or `!`, its brackets and quotes closed.
fn one_value(value: &str) -> bool {
    let (mut depth, mut quote) = (0i32, None);
    for b in value.bytes() {
        match (quote, b) {
            (_, b';' | b'!' | b'\\') => return false,
            (Some(q), b) if q == b => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'(' | b'[') => depth += 1,
            (None, b')' | b']') => depth -= 1,
            _ => {}
        }
    }
    depth == 0 && quote.is_none() && value.trim().len() == value.len()
}

/// An element's own `style` text as a record, as the cascade read it:
/// what CSS drops left out ([`readable`]), a `var()` (the SVG defines no
/// custom properties) taking its fallback or dropped without one.
fn own_style(text: &str) -> Paint {
    /// A read style's declarations (most set few properties).
    type Read = Box<[(Arc<str>, Value)]>;
    std::thread_local! {
        static READ: std::cell::RefCell<rustc_hash::FxHashMap<Box<str>, Read>> = Default::default();
    }
    if text.len() > STYLE_KEY_BYTES {
        return read_style(text);
    }
    let known = READ.with(|read| {
        read.borrow().get(text).map(|entries| {
            let mut paint = Paint::default();
            for (name, value) in entries {
                paint.set(name, value.clone());
            }
            paint
        })
    });
    if let Some(paint) = known {
        return paint;
    }
    let paint = read_style(text);
    let entries: Read = paint.entries().map(|(name, value)| (Arc::from(name), value.clone())).collect();
    READ.with(|read| {
        let mut read = read.borrow_mut();
        if read.len() >= STYLES_KEPT {
            read.clear();
        }
        read.insert(text.into(), entries);
    });
    paint
}

/// How many style texts [`own_style`] remembers on a thread (a memo of a
/// function of the text alone: the painters read the same styles on many
/// elements, and again when a session renders a diagram again).
const STYLES_KEPT: usize = 4096;

/// The longest style text [`own_style`] remembers.
const STYLE_KEY_BYTES: usize = 256;

/// [`own_style`] read.
fn read_style(text: &str) -> Paint {
    let mut own = Paint::default();
    for (name, value, important) in declarations_in(text) {
        // Within one block an important declaration beats a later plain
        // one of the property.
        if !readable(&name, value) || own.value(&name).is_some_and(|v| v.important && !important) {
            continue;
        }
        let Some(text) = substituted(value) else { continue };
        own.set(&name, Value { text, important });
    }
    own
}

/// `value` with each `var()` replaced by its fallback (the SVG defines no
/// custom properties); `None` where one has none.
fn substituted(value: &str) -> Option<Arc<str>> {
    if value.contains("var(") {
        return substitute(value, &Default::default()).ok().map(Into::into);
    }
    Some(value.into())
}

/// The SVG presentation attributes: a declaration of one of these is
/// written as the attribute.
pub(crate) const PRESENTATION: &[&str] = &[
    "alignment-baseline",
    "baseline-shift",
    "clip-path",
    "clip-rule",
    "color",
    "color-interpolation",
    "color-interpolation-filters",
    "cursor",
    "direction",
    "display",
    "dominant-baseline",
    "fill",
    "fill-opacity",
    "fill-rule",
    "filter",
    "flood-color",
    "flood-opacity",
    "font-family",
    "font-size",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "image-rendering",
    "letter-spacing",
    "lighting-color",
    "marker-end",
    "marker-mid",
    "marker-start",
    "mask",
    "opacity",
    "overflow",
    "paint-order",
    "pointer-events",
    "shape-rendering",
    "stop-color",
    "stop-opacity",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
    "text-anchor",
    "text-decoration",
    "text-rendering",
    "unicode-bidi",
    "visibility",
    "word-spacing",
    "writing-mode",
];

/// The markup a shared label writer (`output::svg_text`,
/// `text::inline`) appended at `node`, in Mermaid 13's form: each nested
/// `<svg>` (a label icon) painted with `svg` (the shared rule
/// `svg{font-family;font-size}`) under what the elements state themselves
/// ([`inline_styles`]).
pub(crate) fn label(dom: &mut Dom, node: NodeId, svg: &Paint) {
    inline_styles(dom, node, &|d, n| (n != node && d.tag(n) == Some("svg")).then(|| svg.clone()));
}

/// How a marker orients its content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Orient {
    Auto,
    AutoStartReverse,
    Fixed(f64),
}

/// A marker kind as a static description: what a `<marker>` element's
/// attributes said, and its content's bounds (`None`: unknown, so the copy
/// clips as the marker would).
#[derive(Clone, Debug)]
pub(crate) struct MarkerSpec {
    pub(crate) view_box: Option<(f64, f64, f64, f64)>,
    pub(crate) reference: (f64, f64),
    pub(crate) size: (f64, f64),
    /// `markerUnits="strokeWidth"`: scaled by the edge's stroke width.
    pub(crate) stroke_units: bool,
    pub(crate) orient: Orient,
    pub(crate) aspect: Option<&'static str>,
    pub(crate) bounds: Option<(f64, f64, f64, f64)>,
}

/// An edge end a marker stands at: its point, and the direction (degrees)
/// the path has there (into the end, out of the start).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EdgeEnd {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) angle: f64,
    pub(crate) start: bool,
}

/// Draws a marker in place: a `g.marker` (`class`) right after `after`
/// (the edge), placed, turned and scaled as the marker drew it, holding
/// `content`'s nodes (appended by the caller into the returned group, or
/// into the nested viewport the copy needs where the content may leave
/// it). Returns the node the content goes into.
pub(crate) fn arrowhead(dom: &mut Dom, after: NodeId, class: &str, spec: &MarkerSpec, end: EdgeEnd, stroke_width: f64) -> NodeId {
    arrowhead_clipped(dom, after, class, spec, None, end, stroke_width).1
}

/// [`arrowhead`] with the clip decided by the caller (`clips`, from
/// [`marker_spec`]) instead of by `spec.bounds`; returns the `g.marker`
/// and the node the content goes into.
pub(crate) fn arrowhead_clipped(
    dom: &mut Dom,
    after: NodeId,
    class: &str,
    spec: &MarkerSpec,
    clips: Option<bool>,
    end: EdgeEnd,
    stroke_width: f64,
) -> (NodeId, NodeId) {
    let parent = dom.parent(after).expect("a placed edge");
    // From the end: the painters draw an edge's arrowheads as they place it.
    let at = dom.children(parent).iter().rposition(|&c| c == after).expect("a child") + 1;
    arrowhead_at(dom, parent, at, class, spec, clips, end, stroke_width)
}

/// [`arrowhead_clipped`] inserted at `at` among `parent`'s children (for
/// a painter that draws the marker before or away from its edge).
#[expect(clippy::too_many_arguments, reason = "the placement of `arrowhead_clipped` plus where it goes")]
pub(crate) fn arrowhead_at(
    dom: &mut Dom,
    parent: NodeId,
    at: usize,
    class: &str,
    spec: &MarkerSpec,
    clips: Option<bool>,
    end: EdgeEnd,
    stroke_width: f64,
) -> (NodeId, NodeId) {
    let angle = match spec.orient {
        Orient::Auto => end.angle,
        Orient::AutoStartReverse if end.start => end.angle + 180.0,
        Orient::AutoStartReverse => end.angle,
        Orient::Fixed(a) => a,
    };
    let unit = if spec.stroke_units { stroke_width } else { 1.0 };
    let view_box = spec
        .view_box
        .and_then(|vb| view_box_matrix(vb, spec.size.0, spec.size.1, spec.aspect))
        .unwrap_or(Matrix::IDENTITY);
    let reference = view_box.apply(spec.reference.0, spec.reference.1);
    let place = Matrix::translate(end.x, end.y)
        .then(&Matrix::rotate(angle))
        .then(&Matrix::scale(unit, unit));
    let clip = {
        let inverse = view_box.inverse();
        let (x0, y0) = inverse.apply(0.0, 0.0);
        let (x1, y1) = inverse.apply(spec.size.0, spec.size.1);
        (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
    };
    let clips = clips.unwrap_or(match spec.bounds {
        Some((a0, b0, a1, b1)) => a0 < clip.0 - 1e-9 || b0 < clip.1 - 1e-9 || a1 > clip.2 + 1e-9 || b1 > clip.3 + 1e-9,
        None => true,
    });
    let g = dom.insert_at(parent, at, "g");
    dom.attr(g, "class", class);
    if clips {
        let mut transform = String::with_capacity(64);
        place.push(&mut transform);
        dom.attr(g, "transform", transform);
        let svg = dom.append(g, "svg");
        dom.attr(svg, "x", num(-reference.0));
        dom.attr(svg, "y", num(-reference.1));
        dom.attr(svg, "width", num(spec.size.0));
        dom.attr(svg, "height", num(spec.size.1));
        if let Some((x, y, w, h)) = spec.view_box {
            dom.attr(svg, "viewBox", format!("{} {} {} {}", num(x), num(y), num(w), num(h)));
        }
        if let Some(aspect) = spec.aspect {
            dom.attr(svg, "preserveAspectRatio", aspect);
        }
        dom.attr(svg, "overflow", "hidden");
        (g, svg)
    } else {
        let full = place.then(&Matrix::translate(-reference.0, -reference.1)).then(&view_box);
        let mut transform = String::with_capacity(64);
        full.push(&mut transform);
        dom.attr(g, "transform", transform);
        (g, g)
    }
}

/// The ends of a line from `a` to `b` as markers stand there (start,
/// end).
pub(crate) fn line_ends(a: (f64, f64), b: (f64, f64)) -> Option<[EdgeEnd; 2]> {
    let [(x0, y0, a0), (x1, y1, a1)] = marker_geometry::line_ends(a, b)?;
    Some([
        EdgeEnd {
            x: x0,
            y: y0,
            angle: a0,
            start: true,
        },
        EdgeEnd {
            x: x1,
            y: y1,
            angle: a1,
            start: false,
        },
    ])
}

/// The inherited properties a marker copy states where they differ.
pub(crate) static INHERITED_NAMES: std::sync::LazyLock<Vec<&'static str>> =
    std::sync::LazyLock::new(|| marker_geometry::INHERITED.iter().map(|(n, _)| *n).collect());

/// What a marker copy states of the marker's own paint (`own`): each
/// inherited property it sets to a value other than the one the copy's
/// place inherits (`site`, the root's paint where both inherit from the
/// root).
pub(crate) fn inherited_differences(own: &Paint, site: &Paint) -> Vec<(&'static str, Arc<str>)> {
    marker_geometry::INHERITED
        .iter()
        .filter_map(|(name, _)| {
            let value = own.get(name)?;
            (site.get(name) != Some(value)).then(|| (*name, value.into()))
        })
        .collect()
}

/// The ends of the path data `d` as markers stand there (start, end);
/// `None` for data this does not read. (The graph painter's; the one
/// shared version.)
pub(crate) fn path_ends(d: &str) -> Option<[EdgeEnd; 2]> {
    let [(x0, y0, a0), (x1, y1, a1)] = marker_geometry::path_ends(d)?;
    Some([
        EdgeEnd {
            x: x0,
            y: y0,
            angle: a0,
            start: true,
        },
        EdgeEnd {
            x: x1,
            y: y1,
            angle: a1,
            start: false,
        },
    ])
}

/// A marker's [`MarkerSpec`] read from its markup (a `<g>` holding what the
/// marker inherits where it is defined, around the `<marker>` with its
/// content, each with the paint it has there), and whether its content may
/// leave its viewport; `None` for a marker this cannot place. A painter
/// reads each marker kind once.
pub(crate) fn marker_spec(markup: &str) -> Option<(MarkerSpec, bool)> {
    marker_geometry::marker_spec(markup)
}

/// A length in user units (`px` or none) as a number, NaN otherwise: how
/// a marker reads the stroke width it scales by.
pub(crate) fn length(value: &str) -> f64 {
    let v = value.trim();
    v.strip_suffix("px").unwrap_or(v).trim().parse().unwrap_or(f64::NAN)
}

/// The declarations of the rule `selector` (as the stylesheet wrote it,
/// after the namespace) in the pinned Mermaid's stylesheet of `module`
/// (`fixtures/mermaid-stylesheets.json`), and the configuration it was
/// captured with: the specification a family's paint is checked against.
#[cfg(test)]
pub(crate) fn captured_rule(module: &str, selector: &str) -> (serde_json::Value, Vec<(String, String)>) {
    let capture: serde_json::Value = serde_json::from_str(include_str!("../../fixtures/mermaid-stylesheets.json")).unwrap();
    let namespace = capture["namespace"].as_str().unwrap();
    let case = capture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["module"] == module)
        .unwrap_or_else(|| panic!("no capture of {module}"));
    let css = case["output"].as_str().unwrap();
    let head = format!("{namespace} {selector}{{");
    // The rule whose selector list is `selector` (not one that ends with it).
    let at = css
        .match_indices(&head)
        .map(|(at, _)| at)
        .find(|&at| at == 0 || css[..at].ends_with('}'))
        .unwrap_or_else(|| panic!("no {head} in {css}"))
        + head.len();
    let body = &css[at..at + css[at..].find('}').unwrap()];
    let declarations = crate::output::embed::css::declarations(body)
        .into_iter()
        .map(|d| (d.name, d.value))
        .collect();
    let mut state = crate::config::ConfigState::new();
    state
        .initialize(&serde_json::json!({ "theme": case["theme"], "look": case["look"] }))
        .unwrap();
    (state.effective(), declarations)
}

/// Asserts that `paint` holds exactly `declarations`.
#[cfg(test)]
pub(crate) fn assert_paint(paint: &Paint, declarations: &[(String, String)], what: &str) {
    let mut expected: Vec<(String, String)> = declarations.to_vec();
    expected.sort();
    let mut actual: Vec<(String, String)> = PROPERTIES
        .iter()
        .filter_map(|(name, _)| paint.get(name).map(|v| ((*name).to_owned(), v.to_owned())))
        .chain(paint.style.iter().map(|(n, v)| (n.to_string(), v.text.to_string())))
        .collect();
    actual.sort();
    assert_eq!(actual, expected, "{what}");
}

/// The element's `data-id` (Mermaid 13 writes no inner `id`; a painter
/// writes an `id` only where something refers to it, with the render id's
/// prefix).
pub(crate) fn data_id(dom: &mut Dom, node: NodeId, id: &str) {
    dom.attr(node, "data-id", id);
}

#[cfg(test)]
mod tests;

/// The ids under the root that nothing refers to (no `url(#…)` and no
/// ARIA id reference) as `data-id`s without the render id's prefix, as
/// Mermaid 13 writes them; referenced ids stay.
pub(crate) fn unreferenced_ids(dom: &mut Dom, render_id: &str) {
    let all = dom.descendants(Dom::ROOT);
    let prefix = format!("{render_id}-");
    let underscore = format!("{render_id}_");
    // Each element below the root whose id nothing refers to, and the
    // `data-id` that takes the `id`'s place (`None`: it has one).
    let changes: Vec<(NodeId, Option<String>)> = {
        // The ids something refers to: a set, so the check per id stays
        // constant however many references the document holds.
        let mut referenced: rustc_hash::FxHashSet<&str> = rustc_hash::FxHashSet::default();
        let mut ids: Vec<(NodeId, &str)> = vec![];
        for node in std::iter::once(Dom::ROOT).chain(all.iter().copied()) {
            for (name, value) in dom.attributes(node) {
                if name == "id" {
                    if node != Dom::ROOT {
                        ids.push((node, value));
                    }
                } else if name.starts_with("aria-") {
                    referenced.extend(value.split_ascii_whitespace());
                } else if name == "href" || name == "xlink:href" {
                    if let Some(id) = value.strip_prefix('#') {
                        referenced.insert(id);
                    }
                } else if !matches!(name, "d" | "transform" | "class" | "data-points") && value.contains('(') && value.contains("url(") {
                    let mut rest = value;
                    while let Some(at) = rest.find("url(") {
                        rest = &rest[at + 4..];
                        let end = rest.find(')').unwrap_or(rest.len());
                        let inner = rest[..end].trim().trim_matches(|c| c == '"' || c == '\'');
                        if let Some(id) = inner.strip_prefix('#') {
                            referenced.insert(id);
                        }
                        rest = &rest[end..];
                    }
                }
            }
        }
        ids.into_iter()
            .filter(|(_, id)| !referenced.contains(id))
            .map(|(node, id)| {
                let data_id = dom
                    .get_attr(node, "data-id")
                    .is_none()
                    .then(|| id.strip_prefix(&prefix).or_else(|| id.strip_prefix(&underscore)).unwrap_or(id).to_owned());
                (node, data_id)
            })
            .collect()
    };
    for (node, data_id) in changes {
        match data_id {
            Some(short) => dom.rename_attr(node, "id", "data-id", &short),
            None => dom.remove_attr(node, "id"),
        }
    }
}

/// Verbatim markup (an icon body) with each element's own `style` written
/// as attributes over `rules(tag)` (the paint the family's rules give an
/// element of that tag), as the cascade resolves it; markup that does not
/// parse is returned as it is.
pub(crate) fn raw_with_attributes(markup: &str, rules: impl Fn(&str) -> Paint) -> String {
    const OPEN: &str = "<r xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">";
    if !markup.contains("style=") && rules("svg") == Paint::default() {
        return markup.to_owned();
    }
    let wrapped = format!("{OPEN}{markup}</r>");
    let Ok(doc) = roxmltree::Document::parse(&wrapped) else {
        return markup.to_owned();
    };
    let mut edits: Vec<(std::ops::Range<usize>, String)> = vec![];
    for node in doc.descendants().filter(|n| n.is_element() && n.parent_element().is_some()) {
        let mut paint = rules(node.tag_name().name());
        let own = node.attribute("style").map(own_style);
        if own.is_none() && paint == Paint::default() {
            continue;
        }
        if let Some(own) = &own {
            paint = paint.over(own);
        }
        let mut scratch = Dom::new("g");
        paint.write(&mut scratch, Dom::ROOT, None);
        let written: Vec<(String, String)> = scratch.attributes(Dom::ROOT).map(|(n, v)| (n.to_owned(), v.to_owned())).collect();
        let mut added = String::new();
        for a in node.attributes() {
            let replaced = a.namespace().is_none() && (a.name() == "style" || written.iter().any(|(n, _)| n == a.name()));
            if replaced {
                let start = wrapped[..a.range().start].trim_end().len();
                edits.push((start..a.range().end, String::new()));
            }
        }
        for (name, value) in &written {
            added.push_str(&format!(" {name}=\"{}\"", crate::output::dom::escape_attribute(value)));
        }
        let end = node.attributes().map(|a| a.range().end).max().unwrap_or_else(|| {
            let start = node.range().start + 1;
            start + wrapped[start..].find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(0)
        });
        edits.push((end..end, added));
    }
    edits.sort_by_key(|(r, _)| (r.start, r.end));
    let mut out = String::with_capacity(wrapped.len());
    let mut at = OPEN.len();
    let body_end = wrapped.len() - "</r>".len();
    for (range, text) in edits {
        out.push_str(&wrapped[at..range.start]);
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(&wrapped[at..body_end]);
    out
}

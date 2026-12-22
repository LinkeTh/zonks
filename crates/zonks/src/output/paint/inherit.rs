//! Inherited values written once: a painter that walks a group knows what
//! each element inherits ([`Inherited`]), so a value an ancestor already
//! states is left off, and values most elements of a group share can be
//! stated on the group ([`hoist`]). An element that would now
//! inherit a value it did not have states the one it had where it matters
//! ([`settle`]): the picture stays the one the per-element values draw.
//!
//! Only what the painters state inside the document counts as inherited,
//! never an initial value left unsaid: a page or an enclosing diagram may
//! set another.
use super::{PRESENTATION, PROPERTIES, Paint, css_wide, slot};
use crate::output::dom::{Dom, NodeId};
use std::sync::Arc;

/// A value per property ([`PROPERTIES`]).
type Values = [Option<Arc<str>>; PROPERTIES.len()];

/// What the elements below a painted element inherit.
#[derive(Debug, Default)]
pub(crate) struct Inherited {
    /// The value the painted ancestors state (`None`: none does).
    stated: Values,
    /// The value the elements had with every value on its own element
    /// (`None`: nothing said, the property's initial value): another one
    /// than `stated` where a group states a value for some of its elements.
    meant: Values,
    /// Tells it from every other one in a memo key (0: nothing stated).
    id: u64,
}

/// The initial value of an inherited property; `None` for one that has
/// none a document can state (`color`, `font-family`).
fn initial(slot: usize) -> Option<&'static str> {
    Some(match PROPERTIES[slot].0 {
        "fill" => "black",
        "fill-opacity" | "stroke-opacity" | "stroke-width" => "1",
        "stroke" | "stroke-dasharray" => "none",
        "stroke-dashoffset" => "0",
        "stroke-linecap" => "butt",
        "stroke-linejoin" => "miter",
        "paint-order" | "font-style" => "normal",
        "font-weight" => "400",
        "font-size" => "medium",
        "text-anchor" => "start",
        "dominant-baseline" | "cursor" => "auto",
        _ => return None,
    })
}

/// Which inherited properties an element draws with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Draws {
    /// None itself: a group.
    Nothing,
    /// None itself, and the painter paints everything below it: what it
    /// sets is stated by the elements that draw with it.
    Deferred,
    /// A shape: the fill and the stroke.
    Shape,
    /// All: text, and an element the painter does not know.
    All,
}

impl Draws {
    /// What an element of tag `tag` draws with.
    pub(crate) fn of(tag: &str) -> Self {
        match tag {
            "g" | "a" | "title" | "desc" => Draws::Nothing,
            "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => Draws::Shape,
            _ => Draws::All,
        }
    }
}

/// Whether a shape draws with the property.
fn paints_shape(slot: usize) -> bool {
    matches!(
        PROPERTIES[slot].0.as_bytes(),
        [b'f', b'i', b'l', ..] | [b's', b't', b'r', ..] | b"paint-order" | b"cursor"
    )
}

/// A length relative to the font (`1.5em`).
fn font_relative(value: &str) -> bool {
    value
        .as_bytes()
        .windows(2)
        .any(|w| matches!(w.to_ascii_lowercase().as_slice(), b"em" | b"ex" | b"ch" | b"ic" | b"lh" | b"ap"))
}

fn is_current_color(value: &str) -> bool {
    value.eq_ignore_ascii_case("currentcolor")
}

impl Inherited {
    /// Its number in a memo key: equal for the same record only.
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// Whether an ancestor states the property `name`.
    pub(crate) fn states(&self, name: &str) -> bool {
        slot(name).is_some_and(|i| self.stated[i].is_some())
    }

    /// The value the elements below inherit though they did not have it,
    /// with the value they had (`Err`: none a document can state).
    fn leak(&self, i: usize) -> Option<Result<Arc<str>, ()>> {
        let stated = self.stated[i].as_ref()?;
        match &self.meant[i] {
            Some(meant) => (meant != stated).then(|| Ok(meant.clone())),
            None => match initial(i) {
                Some(value) => (*value != **stated).then(|| Ok(value.into())),
                None => Some(Err(())),
            },
        }
    }
}

/// A number no other [`Inherited`] of the process has.
fn next_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A group below `above` that states `values` for the elements that share
/// them, where `root` is the paint the document's root states. Only
/// inherited values: a value whose former one a document cannot state
/// ([`initial`]) is left to the elements, and so is a reference
/// (`url(#…)`), which stays with the elements that draw it.
pub(crate) fn hoist(values: &Paint, root: &Paint, above: &Arc<Inherited>) -> Settled {
    let mut inner = Inherited {
        stated: above.stated.clone(),
        meant: above.meant.clone(),
        id: next_id(),
    };
    let mut out = Settled::default();
    for (i, value) in values.values.iter().enumerate() {
        let Some(value) = value.as_ref().map(|v| &v.text) else { continue };
        let known = inner.stated[i].is_some();
        let former = if known {
            inner.meant[i].clone()
        } else {
            root.values[i].as_ref().map(|v| v.text.clone())
        };
        if !PROPERTIES[i].1 || css_wide(value) || (former.is_none() && initial(i).is_none()) || is_current_color(value) || value.contains("url(") {
            continue;
        }
        if inner.stated[i].as_ref() != Some(value) {
            out.attributes.push((PROPERTIES[i].0, value.clone()));
        }
        inner.meant[i] = former;
        inner.stated[i] = Some(value.clone());
    }
    if !out.attributes.is_empty() {
        out.inner = Arc::new(inner);
    } else {
        out.inner = above.clone();
    }
    out
}

/// An element's paint as it is written below what it inherits.
#[derive(Debug, Default)]
pub(crate) struct Settled {
    /// The attributes, in [`PROPERTIES`] order, then the other
    /// presentation properties.
    attributes: Vec<(&'static str, Arc<str>)>,
    /// Attributes the element has whose value it inherits.
    removed: Vec<&'static str>,
    /// The `style` attribute (empty: none).
    style: String,
    /// The element has attributes among those written.
    replaces: bool,
    /// The `animation` it runs.
    pub(crate) animation: Option<Arc<str>>,
    /// What its children inherit.
    pub(crate) inner: Arc<Inherited>,
}

/// The presentation attributes `node` has, by slot ([`PROPERTIES`]).
pub(crate) fn own_attributes(dom: &Dom, node: NodeId) -> impl Iterator<Item = (usize, &str)> {
    dom.attributes(node).filter_map(|(name, value)| {
        // The names most elements have share no first letter and length
        // with a property.
        let candidate = matches!(name.as_bytes().first(), Some(b'f' | b's' | b'p' | b'o' | b'c' | b't' | b'd'))
            && !matches!(name, "d" | "class" | "style" | "transform" | "points" | "data-id" | "data-look");
        candidate.then(|| slot(name)).flatten().map(|i| (i, value))
    })
}

/// How `paint` is written on an element that has the attributes `own`,
/// draws with `draws` and stands below `above`: as [`Paint::write`] writes
/// it, without the values it inherits, and with the values it had where it
/// would now inherit others.
pub(crate) fn settle(paint: &Paint, own: &[(usize, &str)], draws: Draws, above: &Arc<Inherited>) -> Settled {
    let mut out = Settled {
        animation: paint.value("animation").map(|v| v.text.clone()),
        ..Settled::default()
    };
    let mut keywords: Vec<(&str, &str)> = vec![];
    // A shorthand no attribute writes sets inherited properties too: below
    // it nothing is known.
    let shorthand = paint.style.iter().any(|(n, _)| matches!(&**n, "font" | "all"));
    let draws = if shorthand { Draws::All } else { draws };
    let mut inner = Inherited {
        stated: above.stated.clone(),
        meant: above.meant.clone(),
        id: 0,
    };
    let mut written: Values = Default::default();
    let mut changed = false;
    for (i, (name, inherits)) in PROPERTIES.iter().enumerate() {
        let has = own.iter().find(|(slot, _)| *slot == i).map(|(_, v)| *v);
        let set = paint.values[i].as_ref().map(|v| &v.text);
        if !inherits {
            match set {
                Some(v) if css_wide(v) => keywords.push((name, v)),
                Some(v) => {
                    out.replaces |= has.is_some();
                    written[i] = Some(v.clone());
                }
                None => {}
            }
            continue;
        }
        let keyword = |v: &str| v.eq_ignore_ascii_case("inherit") || css_wide(v);
        if let Some(v) = set.map(|v| &**v).or(has).filter(|v| keyword(v)) {
            if v.trim().eq_ignore_ascii_case("initial") {
                (inner.stated[i], inner.meant[i]) = (None, None);
                changed = true;
            } else if let Some(Ok(meant)) = above.leak(i) {
                // It takes the parent's value: the one the parent had.
                out.replaces |= has.is_some();
                (inner.stated[i], inner.meant[i]) = (Some(meant.clone()), Some(meant.clone()));
                changed = true;
                written[i] = Some(meant);
                continue;
            }
            if set.is_some() {
                if css_wide(v) {
                    keywords.push((name, v));
                } else {
                    out.replaces |= has.is_some();
                    written[i] = Some(v.into());
                }
            }
            continue;
        }
        let value: Option<Arc<str>> = set.cloned().or_else(|| has.map(Into::into));
        match value {
            Some(value) => {
                changed |= above.stated[i].as_ref() != Some(&value) || above.meant[i].as_ref() != Some(&value);
                inner.meant[i] = Some(value.clone());
                if above.stated[i].as_ref() == Some(&value) {
                    if has.is_some() && (set.is_some() || draws == Draws::All) {
                        out.removed.push(name);
                    }
                    continue;
                }
                if has.is_none() && draws == Draws::Deferred && above.stated[i].is_some() {
                    continue;
                }
                inner.stated[i] = Some(value.clone());
                if set.is_some() {
                    out.replaces |= has.is_some();
                    written[i] = Some(value);
                }
            }
            None => {
                let restores = match draws {
                    Draws::All => true,
                    Draws::Shape => paints_shape(i),
                    Draws::Nothing | Draws::Deferred => false,
                };
                if restores && let Some(Ok(meant)) = above.leak(i) {
                    (inner.stated[i], inner.meant[i]) = (Some(meant.clone()), Some(meant.clone()));
                    changed = true;
                    written[i] = Some(meant);
                }
            }
        }
    }
    if draws == Draws::Shape {
        // What its fill and stroke refer to.
        let refers = |test: fn(&str) -> bool| (0..PROPERTIES.len()).any(|i| paints_shape(i) && inner.meant[i].as_deref().is_some_and(test));
        let mut needs = vec![];
        if refers(is_current_color) {
            needs.push("color");
        }
        if refers(font_relative) {
            needs.extend(["font-family", "font-size", "font-weight", "font-style"]);
        }
        for i in needs.into_iter().filter_map(slot) {
            if written[i].is_none()
                && !own.iter().any(|(s, _)| *s == i)
                && let Some(Ok(meant)) = inner.leak(i)
            {
                written[i] = Some(meant);
            }
        }
    }
    for (i, value) in written.into_iter().enumerate() {
        if let Some(value) = value {
            out.attributes.push((PROPERTIES[i].0, value));
        }
    }
    for (name, value) in &paint.style {
        match PRESENTATION.iter().find(|p| **p == &**name) {
            Some(name) if !css_wide(&value.text) => {
                out.replaces = true;
                out.attributes.push((name, value.text.clone()));
            }
            _ => keywords.push((name, &value.text)),
        }
    }
    out.style = keywords.iter().map(|(n, v)| format!("{n}: {v}")).collect::<Vec<_>>().join("; ");
    if shorthand {
        (inner.stated, inner.meant) = Default::default();
        changed = true;
    }
    out.inner = if changed {
        inner.id = next_id();
        Arc::new(inner)
    } else {
        above.clone()
    };
    out
}

impl Settled {
    /// Writes it on `node` in place of its inline style.
    pub(crate) fn write(&self, dom: &mut Dom, node: NodeId) {
        dom.clear_style(node);
        dom.remove_attr(node, "style");
        for name in &self.removed {
            dom.remove_attr(node, name);
        }
        if self.replaces {
            for (name, value) in &self.attributes {
                dom.attr_static(node, name, value);
            }
        } else {
            dom.append_attrs(node, &self.attributes);
        }
        if !self.style.is_empty() {
            dom.attr(node, "style", &self.style);
        }
    }
}

#[cfg(test)]
mod tests;

//! The SVG tree the renderers build as Mermaid builds its DOM through d3:
//! elements
//! appended, inserted first or lowered, attributes set or removed in order,
//! inline styles (values as written), text content. The tree
//! serializes as `XMLSerializer` writes the SVG.
use crate::output::{Attribute, Rendered, Scope, TagScratch};
use anyhow::Result;
pub(crate) mod bbox;

pub(crate) type NodeId = usize;

/// The XLink namespace, bound to the `xlink` prefix.
pub(crate) const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";

/// A tag, attribute or style property name: the common ones borrowed
/// ([`intern`]), so building and dropping a tree allocates only its values.
type Name = std::borrow::Cow<'static, str>;

/// The names [`intern`] borrows, in byte order.
const KNOWN_NAMES: &[&str] = &[
    "a",
    "alignment-baseline",
    "aria-describedby",
    "aria-label",
    "aria-labelledby",
    "aria-roledescription",
    "circle",
    "class",
    "clipPath",
    "color",
    "cx",
    "cy",
    "d",
    "data-color-id",
    "data-edge",
    "data-et",
    "data-id",
    "data-look",
    "data-points",
    "data-type",
    "defs",
    "desc",
    "display",
    "div",
    "dominant-baseline",
    "dx",
    "dy",
    "ellipse",
    "feDropShadow",
    "fill",
    "fill-opacity",
    "filter",
    "flood-color",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "foreignObject",
    "g",
    "gradientUnits",
    "height",
    "href",
    "id",
    "image",
    "line",
    "linearGradient",
    "marker",
    "marker-end",
    "marker-start",
    "markerHeight",
    "markerUnits",
    "markerWidth",
    "mask",
    "max-width",
    "name",
    "offset",
    "opacity",
    "orient",
    "p",
    "path",
    "pattern",
    "points",
    "polygon",
    "polyline",
    "preserveAspectRatio",
    "r",
    "rect",
    "refX",
    "refY",
    "role",
    "rx",
    "ry",
    "span",
    "stop",
    "stop-color",
    "stop-opacity",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-opacity",
    "stroke-width",
    "style",
    "svg",
    "symbol",
    "text",
    "text-anchor",
    "title",
    "transform",
    "tspan",
    "use",
    "version",
    "viewBox",
    "width",
    "x",
    "x1",
    "x2",
    "xlink:href",
    "xml:space",
    "xmlns",
    "y",
    "y1",
    "y2",
];

/// The slots of [`NAME_TABLE`] (a power of two above twice the names).
const NAME_SLOTS: usize = 256;

/// The slot a name starts probing at: its length and three of its bytes.
const fn name_hash(name: &[u8]) -> usize {
    let n = name.len();
    if n == 0 {
        return 0;
    }
    (n * 131 + name[0] as usize * 31 + name[n - 1] as usize * 7 + name[n / 2] as usize) % NAME_SLOTS
}

/// [`KNOWN_NAMES`] by [`name_hash`], open addressing with linear probing:
/// a slot holds its name's index plus one, `0` when empty.
const NAME_TABLE: [u8; NAME_SLOTS] = {
    assert!(KNOWN_NAMES.len() < NAME_SLOTS / 2 && KNOWN_NAMES.len() < u8::MAX as usize);
    let mut table = [0u8; NAME_SLOTS];
    let mut i = 0;
    while i < KNOWN_NAMES.len() {
        let mut slot = name_hash(KNOWN_NAMES[i].as_bytes());
        while table[slot] != 0 {
            slot = (slot + 1) % NAME_SLOTS;
        }
        table[slot] = i as u8 + 1;
        i += 1;
    }
    table
};

/// `name` as a [`Name`]: borrowed from a static spelling when it is one of
/// the names the renderers write most, else owned.
fn intern(name: &str) -> Name {
    let mut slot = name_hash(name.as_bytes());
    loop {
        match NAME_TABLE[slot] {
            0 => return Name::Owned(name.to_owned()),
            at => {
                let known = KNOWN_NAMES[usize::from(at - 1)];
                if known == name {
                    return Name::Borrowed(known);
                }
            }
        }
        slot = (slot + 1) % NAME_SLOTS;
    }
}

/// A value in the tree's [`Dom::values`]: its byte range there. Values
/// are only ever appended, so a range stays valid and nodes may share one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Val {
    start: usize,
    end: usize,
}

/// A node's attributes or declarations in one of the tree's [`Runs`]: the
/// `len` entries from `start`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Run {
    start: usize,
    len: usize,
}

/// The names and values of every node's attributes (or declarations), each
/// node's in one [`Run`], so a tree holds them in one allocation, not one
/// per node. A run that grows while it is not the last one moves to the end
/// first (the renderers set an element's attributes mostly right after
/// creating it, so that is rare); the entries it leaves stay unused.
#[derive(Clone, Debug, Default, PartialEq)]
struct Runs(Vec<(Name, Val)>);

impl Runs {
    fn get(&self, run: Run) -> &[(Name, Val)] {
        &self.0[run.start..run.start + run.len]
    }

    fn get_mut(&mut self, run: Run) -> &mut [(Name, Val)] {
        &mut self.0[run.start..run.start + run.len]
    }

    /// `run` moved to the end, where it can grow in place.
    fn move_to_end(&mut self, run: &mut Run) {
        if run.start + run.len != self.0.len() {
            let start = self.0.len();
            self.0.extend_from_within(run.start..run.start + run.len);
            run.start = start;
        }
    }

    /// `entry` inserted at `index` (at most the run's length).
    fn insert(&mut self, run: &mut Run, index: usize, entry: (Name, Val)) {
        self.move_to_end(run);
        if index == run.len {
            self.0.push(entry);
        } else {
            self.0.insert(run.start + index, entry);
        }
        run.len += 1;
    }

    /// The entries named `name` removed, the others kept in order.
    fn remove(&mut self, run: &mut Run, name: &str) {
        let mut kept = 0;
        for i in 0..run.len {
            if self.0[run.start + i].0 != name {
                self.0.swap(run.start + kept, run.start + i);
                kept += 1;
            }
        }
        run.len = kept;
    }

    /// A copy of `run` at the end.
    fn copy(&mut self, run: Run) -> Run {
        let start = self.0.len();
        self.0.extend_from_within(run.start..run.start + run.len);
        Run { start, len: run.len }
    }
}

/// A style value [`Dom::style`] checked: the property, the value as given
/// and what it keeps of it (`None`: the value is dropped). Both are in the
/// tree's values.
#[derive(Clone, Debug, PartialEq)]
struct Checked {
    name: Name,
    given: Val,
    kept: Option<Val>,
}

/// How many checked style values a tree remembers.
const CHECKED: usize = 8;

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Element(Name),
    /// A text node.
    Text(Val),
    /// Markup inserted verbatim (static definitions).
    Raw(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Node {
    kind: Kind,
    /// The attributes, in [`Dom::attrs`].
    attrs: Run,
    /// The inline style's declarations in [`Dom::decls`]; `Some` once a
    /// style was set.
    style: Option<Run>,
    children: Vec<NodeId>,
    text: Option<Val>,
    parent: Option<NodeId>,
    /// The attribute values are written as they are, also in a trimmed
    /// document ([`Dom::keep_values`]).
    as_written: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dom {
    nodes: Vec<Node>,
    /// Every attribute, style and text value, one after the other: a tree
    /// holds its values in one allocation, not one each. A value set again
    /// is appended anew; the old bytes stay unused.
    values: String,
    /// Every node's attributes.
    attrs: Runs,
    /// Every node's inline style declarations.
    decls: Runs,
    /// The last style values [`Self::style`] checked: the renderers set
    /// the same few font and colour values on many elements.
    /// At most [`CHECKED`].
    checked: Vec<Checked>,
    /// The slot of [`Self::checked`] the next new value takes once full.
    next_checked: usize,
    /// Whether an `xlink:` attribute or verbatim markup naming `xlink:` was
    /// ever put into the tree: without one, [`Self::uses_xlink`] need not
    /// look.
    xlink: bool,
}

/// The shortest round-trip spelling of an attribute number.
pub(crate) use zonks_num::number::to_string as num;

impl Dom {
    /// A document whose root is a `tag` element.
    pub(crate) fn new(tag: &str) -> Self {
        Self {
            nodes: vec![Node {
                kind: Kind::Element(intern(tag)),
                attrs: Run::default(),
                style: None,
                children: vec![],
                text: None,
                parent: None,
                as_written: false,
            }],
            values: String::new(),
            attrs: Runs::default(),
            decls: Runs::default(),
            checked: Vec::new(),
            next_checked: 0,
            xlink: false,
        }
    }

    /// `value` appended to [`Self::values`].
    fn store(&mut self, value: &str) -> Val {
        let start = self.values.len();
        self.values.push_str(value);
        Val {
            start,
            end: self.values.len(),
        }
    }

    /// A stored value.
    fn val(&self, value: Val) -> &str {
        &self.values[value.start..value.end]
    }

    pub(crate) const ROOT: NodeId = 0;

    fn create(&mut self, kind: Kind, parent: NodeId) -> NodeId {
        if let Kind::Raw(markup) = &kind
            && markup.contains("xlink:")
        {
            self.xlink = true;
        }
        self.nodes.push(Node {
            kind,
            attrs: Run::default(),
            style: None,
            children: vec![],
            text: None,
            parent: Some(parent),
            as_written: false,
        });
        self.nodes.len() - 1
    }

    /// A `tag` element outside the tree, until it is [`Self::adopt`]ed
    /// (`document.createElementNS`).
    pub(crate) fn detached(&mut self, tag: &str) -> NodeId {
        let id = self.create(Kind::Element(intern(tag)), Self::ROOT);
        self.nodes[id].parent = None;
        id
    }

    /// `selection.append(tag)`.
    pub(crate) fn append(&mut self, parent: NodeId, tag: &str) -> NodeId {
        let id = self.create(Kind::Element(intern(tag)), parent);
        self.nodes[parent].children.push(id);
        id
    }

    /// [`Self::append`] with `attrs` set in order.
    pub(crate) fn append_with(&mut self, parent: NodeId, tag: &str, attrs: &[(&str, &str)]) -> NodeId {
        let id = self.append(parent, tag);
        self.attrs(id, attrs);
        id
    }

    /// [`Self::detached`] with `attrs` set in order.
    pub(crate) fn detached_with(&mut self, tag: &str, attrs: &[(&str, &str)]) -> NodeId {
        let id = self.detached(tag);
        self.attrs(id, attrs);
        id
    }

    /// Room for about `nodes` more nodes with `attrs` attributes and
    /// `values` bytes of values: a large tree does not grow step by step.
    pub(crate) fn reserve(&mut self, nodes: usize, attrs: usize, values: usize) {
        self.nodes.reserve(nodes);
        self.attrs.0.reserve(attrs);
        self.values.reserve(values);
    }

    /// [`Self::attr`] for each of `attrs`, in order.
    pub(crate) fn attrs(&mut self, node: NodeId, attrs: &[(&str, &str)]) {
        for (name, value) in attrs {
            self.attr(node, name, *value);
        }
    }

    /// Verbatim markup appended to `parent`.
    pub(crate) fn append_raw(&mut self, parent: NodeId, markup: String) -> NodeId {
        let id = self.create(Kind::Raw(markup), parent);
        self.nodes[parent].children.push(id);
        id
    }

    /// A text node appended to `parent`.
    pub(crate) fn append_text(&mut self, parent: NodeId, value: &str) {
        let value = self.store(value);
        let id = self.create(Kind::Text(value), parent);
        self.nodes[parent].children.push(id);
    }

    /// Copies of `fragment`'s nodes appended to `parent`, in order.
    pub(crate) fn append_fragment(&mut self, parent: NodeId, fragment: &Fragment) {
        for &c in &fragment.0.nodes[Self::ROOT].children {
            self.append_copy(parent, &fragment.0, c);
        }
    }

    /// A copy of `source`'s `node` and its descendants appended to `parent`.
    pub(crate) fn append_copy(&mut self, parent: NodeId, source: &Dom, node: NodeId) -> NodeId {
        // Pre-order on an explicit stack (each source node with the copy's
        // parent), so nodes are created in document order at any depth.
        self.xlink |= source.xlink;
        let mut stack = vec![(node, parent)];
        let mut first = None;
        while let Some((node, parent)) = stack.pop() {
            let n = &source.nodes[node];
            let kind = match &n.kind {
                Kind::Text(v) => Kind::Text(self.store(source.val(*v))),
                kind => kind.clone(),
            };
            let id = self.create(kind, parent);
            self.nodes[parent].children.push(id);
            let attrs = Run {
                start: self.attrs.0.len(),
                len: n.attrs.len,
            };
            for (k, v) in source.attrs.get(n.attrs) {
                let v = self.store(source.val(*v));
                self.attrs.0.push((k.clone(), v));
            }
            let style = n.style.map(|decls| {
                let run = Run {
                    start: self.decls.0.len(),
                    len: decls.len,
                };
                for (k, v) in source.decls.get(decls) {
                    let v = self.store(source.val(*v));
                    self.decls.0.push((k.clone(), v));
                }
                run
            });
            let text = n.text.map(|v| self.store(source.val(v)));
            let copy = &mut self.nodes[id];
            copy.as_written = n.as_written;
            copy.attrs = attrs;
            copy.style = style;
            copy.text = text;
            stack.extend(n.children.iter().rev().map(|&c| (c, id)));
            first.get_or_insert(id);
        }
        first.expect("the copied node")
    }

    /// `selection.insert(tag, ':first-child')`.
    pub(crate) fn insert_first(&mut self, parent: NodeId, tag: &str) -> NodeId {
        let id = self.create(Kind::Element(intern(tag)), parent);
        self.nodes[parent].children.insert(0, id);
        id
    }

    /// A verbatim node's markup.
    pub(crate) fn raw(&self, node: NodeId) -> Option<&str> {
        match &self.nodes[node].kind {
            Kind::Raw(markup) => Some(markup),
            _ => None,
        }
    }

    /// A verbatim node's markup replaced.
    pub(crate) fn set_raw(&mut self, node: NodeId, markup: String) {
        if let Kind::Raw(m) = &mut self.nodes[node].kind {
            *m = markup;
        }
    }

    /// The element's parent.
    pub(crate) fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.nodes[node].parent
    }

    /// Whether `node` is an element (not text or verbatim markup).
    pub(crate) fn is_element(&self, node: NodeId) -> bool {
        matches!(self.nodes[node].kind, Kind::Element(_))
    }

    /// The element's attributes, in order (inline style declarations not
    /// included).
    pub(crate) fn attributes(&self, node: NodeId) -> impl Iterator<Item = (&str, &str)> {
        self.attrs.get(self.nodes[node].attrs).iter().map(|(k, v)| (k.as_ref(), self.val(*v)))
    }

    /// The element's inline style declarations as the document writes them
    /// (`name: value;` each, unescaped); `None` without a style.
    pub(crate) fn inline_style(&self, node: NodeId) -> Option<String> {
        let run = self.nodes[node].style?;
        let decls = self.decls.get(run);
        let mut out = String::with_capacity(decls.iter().map(|(k, v)| k.len() + (v.end - v.start) + 4).sum());
        for (i, (k, v)) in decls.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(k);
            out.push_str(": ");
            out.push_str(self.val(*v));
            out.push(';');
        }
        Some(out)
    }

    /// The element's inline style declarations, in order; `None` without a
    /// style.
    pub(crate) fn declarations(&self, node: NodeId) -> Option<impl Iterator<Item = (&str, &str)> + Clone> {
        let run = self.nodes[node].style?;
        Some(self.decls.get(run).iter().map(|(k, v)| (k.as_ref(), self.val(*v))))
    }

    /// A declaration appended to the inline style as it is: a property the
    /// element does not declare yet, with a value CSS keeps ([`Self::style`]
    /// checks both).
    pub(crate) fn declare(&mut self, node: NodeId, name: &'static str, value: &str) {
        debug_assert!(
            self.declarations(node).is_none_or(|mut d| d.all(|(k, _)| k != name)),
            "{name} is declared"
        );
        let value = self.store(value);
        let run = self.nodes[node].style.get_or_insert_default();
        self.decls.insert(run, run.len, (Name::Borrowed(name), value));
    }

    /// The inline style replaced by attributes, set in the order of
    /// `named`: each names a declaration (by its index) as its attribute,
    /// as [`Self::attr_static`] takes it.
    pub(crate) fn declarations_to_attrs(&mut self, node: NodeId, named: impl Iterator<Item = (usize, &'static str)>) {
        let Some(run) = self.nodes[node].style.take() else { return };
        for (index, name) in named {
            let value = self.decls.get(run)[index].1;
            self.set_attr_named(node, name, value, Name::Borrowed);
        }
    }

    /// The inline style declarations removed (the `style` attribute stays).
    pub(crate) fn clear_style(&mut self, node: NodeId) {
        self.nodes[node].style = None;
    }

    /// A `tag` element inserted among `parent`'s children at `index`.
    pub(crate) fn insert_at(&mut self, parent: NodeId, index: usize, tag: &str) -> NodeId {
        let id = self.create(Kind::Element(intern(tag)), parent);
        let children = &mut self.nodes[parent].children;
        children.insert(index.min(children.len()), id);
        id
    }

    /// `selection.remove()`: the node leaves its parent.
    pub(crate) fn remove(&mut self, node: NodeId) {
        if let Some(parent) = self.nodes[node].parent.take() {
            self.nodes[parent].children.retain(|&c| c != node);
        }
    }

    /// `parent.appendChild(node)`: the node moves to the end of `parent`.
    pub(crate) fn adopt(&mut self, parent: NodeId, node: NodeId) {
        let mut ancestor = Some(parent);
        while let Some(a) = ancestor {
            assert!(a != node, "a node cannot hold itself");
            ancestor = self.nodes[a].parent;
        }
        self.remove(node);
        self.nodes[node].parent = Some(parent);
        self.nodes[parent].children.push(node);
    }

    /// `node` and its descendants keep their attribute values as written
    /// when the document is trimmed ([`Self::document`]): as
    /// [`Self::markup`] writes them, for content Mermaid inserts as markup.
    pub(crate) fn keep_values(&mut self, node: NodeId) {
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            let n = &mut self.nodes[node];
            n.as_written = true;
            stack.extend_from_slice(&n.children);
        }
    }

    /// The elements below `node` in document order (verbatim markup is not
    /// looked into).
    pub(crate) fn descendants(&self, node: NodeId) -> Vec<NodeId> {
        let mut out = vec![];
        let mut stack: Vec<NodeId> = self.nodes[node].children.iter().rev().copied().collect();
        while let Some(c) = stack.pop() {
            if self.tag(c).is_none() {
                continue;
            }
            out.push(c);
            stack.extend(self.nodes[c].children.iter().rev());
        }
        out
    }

    /// `selection.lower()`: the node becomes its parent's first child.
    pub(crate) fn lower(&mut self, node: NodeId) {
        if let Some(parent) = self.nodes[node].parent {
            let children = &mut self.nodes[parent].children;
            children.retain(|&c| c != node);
            children.insert(0, node);
        }
    }

    /// `selection.attr(name, value)`: set in place, or appended.
    pub(crate) fn attr(&mut self, node: NodeId, name: &str, value: impl AsRef<str>) {
        let value = self.store(value.as_ref());
        self.set_attr(node, name, value);
    }

    /// [`Self::attr`] of a stored value.
    fn set_attr(&mut self, node: NodeId, name: &str, value: Val) {
        self.set_attr_named(node, name, value, intern);
    }

    /// [`Self::attr`] of a static name that is an XML name without a prefix
    /// (a presentation property's): kept without looking it up
    /// ([`intern`]).
    pub(crate) fn attr_static(&mut self, node: NodeId, name: &'static str, value: &str) {
        debug_assert!(crate::output::xml_name(name) && !name.contains(':') && name != "xmlns", "{name}");
        let value = self.store(value);
        self.set_attr_named(node, name, value, Name::Borrowed);
    }

    /// Attributes the element does not have yet appended in order, each
    /// name as [`Self::attr_static`] takes it.
    pub(crate) fn append_attrs(&mut self, node: NodeId, attrs: &[(&'static str, std::sync::Arc<str>)]) {
        if attrs.is_empty() {
            return;
        }
        let mut run = self.nodes[node].attrs;
        self.attrs.move_to_end(&mut run);
        for (name, value) in attrs {
            debug_assert!(crate::output::xml_name(name) && !name.contains(':') && *name != "xmlns", "{name}");
            debug_assert!(self.attr_index(node, name).is_none(), "{name} is set");
            let value = self.store(value);
            self.attrs.0.push((Name::Borrowed(name), value));
        }
        run.len += attrs.len();
        self.nodes[node].attrs = run;
    }

    fn set_attr_named<'n>(&mut self, node: NodeId, name: &'n str, value: Val, named: impl FnOnce(&'n str) -> Name) {
        self.xlink |= name.starts_with("xlink:");
        let run = &mut self.nodes[node].attrs;
        match self.attrs.get_mut(*run).iter_mut().find(|(k, _)| *k == name) {
            Some(entry) => entry.1 = value,
            None => self.attrs.insert(run, run.len, (named(name), value)),
        }
    }

    /// [`Self::attr`] inserted at `index` among the attributes (set in
    /// place when present): the place Mermaid's later `setAttribute` takes
    /// when it moves earlier ones.
    pub(crate) fn attr_at(&mut self, node: NodeId, index: usize, name: &str, value: impl AsRef<str>) {
        if self.attr_index(node, name).is_some() {
            return self.attr(node, name, value);
        }
        self.xlink |= name.starts_with("xlink:");
        let value = self.store(value.as_ref());
        let run = &mut self.nodes[node].attrs;
        self.attrs.insert(run, index.min(run.len), (intern(name), value));
    }

    /// Attribute `from` replaced in its place by `to` with `value` (an
    /// element without `from` is left as it is; `to` must not be set).
    pub(crate) fn rename_attr(&mut self, node: NodeId, from: &str, to: &str, value: &str) {
        let Some(at) = self.attr_index(node, from) else { return };
        debug_assert!(self.attr_index(node, to).is_none(), "{to} is set");
        self.xlink |= to.starts_with("xlink:");
        let value = self.store(value);
        let run = self.nodes[node].attrs;
        self.attrs.get_mut(run)[at] = (intern(to), value);
    }

    /// The position of attribute `name` among the element's attributes.
    pub(crate) fn attr_index(&self, node: NodeId, name: &str) -> Option<usize> {
        self.attrs.get(self.nodes[node].attrs).iter().position(|(k, _)| *k == name)
    }

    /// `from` replaced by `to` wherever `node` and its descendants hold
    /// text: attribute values, inline style values, text and verbatim
    /// markup (`to` needs no escaping).
    pub(crate) fn replace_text(&mut self, node: NodeId, from: &str, to: &str) {
        let Self {
            nodes,
            values,
            attrs,
            decls,
            xlink,
            ..
        } = self;
        let mut replace = |value: &mut Val| {
            let old = &values[value.start..value.end];
            if old.contains(from) {
                let new = old.replace(from, to);
                let start = values.len();
                values.push_str(&new);
                *value = Val { start, end: values.len() };
            }
        };
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            let n = &mut nodes[node];
            match &mut n.kind {
                Kind::Text(value) => replace(value),
                Kind::Raw(value) => {
                    if value.contains(from) {
                        *value = value.replace(from, to);
                    }
                    // The replacement may spell `xlink:` in markup.
                    *xlink |= value.contains("xlink:");
                }
                Kind::Element(_) => {}
            }
            attrs.get_mut(n.attrs).iter_mut().for_each(|(_, value)| replace(value));
            if let Some(style) = n.style {
                decls.get_mut(style).iter_mut().for_each(|(_, value)| replace(value));
            }
            if let Some(text) = &mut n.text {
                replace(text);
            }
            stack.extend_from_slice(&n.children);
        }
    }

    /// `selection.attr(name, number)`.
    pub(crate) fn attr_num(&mut self, node: NodeId, name: &str, value: f64) {
        // [`num`] written straight into the values.
        let start = self.values.len();
        if value.is_finite() {
            zonks_num::number::push_finite(&mut self.values, value);
        } else {
            self.values.push_str(if value.is_nan() {
                "NaN"
            } else if value > 0.0 {
                "Infinity"
            } else {
                "-Infinity"
            });
        }
        let value = Val {
            start,
            end: self.values.len(),
        };
        self.set_attr(node, name, value);
    }

    /// `selection.attr(name, null)`: the attribute is removed.
    pub(crate) fn remove_attr(&mut self, node: NodeId, name: &str) {
        self.attrs.remove(&mut self.nodes[node].attrs, name);
    }

    /// The element's children, in order.
    pub(crate) fn children(&self, node: NodeId) -> &[NodeId] {
        &self.nodes[node].children
    }

    /// Renames an element (`None` markup stays as it is).
    pub(crate) fn set_tag(&mut self, node: NodeId, tag: &str) {
        if let Kind::Element(t) = &mut self.nodes[node].kind {
            *t = intern(tag);
        }
    }

    /// A copy of the element `node` (its attributes, no children) placed
    /// right after it.
    pub(crate) fn duplicate_after(&mut self, node: NodeId) -> NodeId {
        let parent = self.nodes[node].parent.expect("a placed element");
        let copy = Node {
            kind: self.nodes[node].kind.clone(),
            attrs: self.attrs.copy(self.nodes[node].attrs),
            style: self.nodes[node].style.map(|run| self.decls.copy(run)),
            children: vec![],
            text: None,
            parent: Some(parent),
            as_written: self.nodes[node].as_written,
        };
        self.nodes.push(copy);
        let id = self.nodes.len() - 1;
        let siblings = &mut self.nodes[parent].children;
        let at = siblings.iter().position(|&c| c == node).expect("a child of its parent") + 1;
        siblings.insert(at, id);
        id
    }

    /// A new `tag` element in place of the first of `nodes` (siblings, in
    /// order), holding them.
    pub(crate) fn wrap(&mut self, nodes: &[NodeId], tag: &str) -> Option<NodeId> {
        let parent = self.nodes[*nodes.first()?].parent?;
        let at = self.nodes[parent].children.iter().position(|&c| c == nodes[0])?;
        let group = self.create(Kind::Element(intern(tag)), parent);
        self.nodes[parent].children.insert(at, group);
        for &node in nodes {
            self.adopt(group, node);
        }
        Some(group)
    }

    /// Replaces every `<a>` with an `xlink:href` below `node` by its
    /// children; whether there was one. Nested `<svg>`s and verbatim markup
    /// keep theirs.
    pub(crate) fn unwrap_links(&mut self, node: NodeId) -> bool {
        let mut found = false;
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            let mut i = 0;
            while let Some(&child) = self.nodes[node].children.get(i) {
                if self.tag(child) == Some("a") && self.get_attr(child, "xlink:href").is_some() {
                    found = true;
                    let inner = std::mem::take(&mut self.nodes[child].children);
                    for &c in &inner {
                        self.nodes[c].parent = Some(node);
                    }
                    self.nodes[child].parent = None;
                    // The children take its place and are looked at next.
                    self.nodes[node].children.splice(i..=i, inner);
                    continue;
                }
                if self.tag(child).is_some_and(|t| t != "svg") {
                    stack.push(child);
                }
                i += 1;
            }
        }
        found
    }

    /// The element's tag (`None` for verbatim markup).
    pub(crate) fn tag(&self, node: NodeId) -> Option<&str> {
        match &self.nodes[node].kind {
            Kind::Element(t) => Some(t.as_ref()),
            Kind::Text(_) | Kind::Raw(_) => None,
        }
    }

    /// An attribute's value (for a markup value, its markup).
    pub(crate) fn get_attr(&self, node: NodeId, name: &str) -> Option<&str> {
        self.attrs
            .get(self.nodes[node].attrs)
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| self.val(*v))
    }

    /// `selection.style(name, value)`: the value as written, once checked
    /// ([`css_value`]; `None` removes the property).
    pub(crate) fn style(&mut self, node: NodeId, name: &str, value: Option<&str>) -> Result<()> {
        // An invalid value leaves the declaration as it was.
        let value = match value {
            Some(v) => match self.check_style(name, v) {
                Some(v) => Some(v),
                None => return Ok(()),
            },
            None => None,
        };
        let n = &mut self.nodes[node];
        if n.style.is_none() {
            if value.is_none() {
                return Ok(());
            }
            n.style = Some(Run::default());
        }
        let run = n.style.as_mut().expect("style");
        match value {
            Some(v) => match self.decls.get_mut(*run).iter_mut().find(|(k, _)| *k == name) {
                Some(entry) => entry.1 = v,
                None => self.decls.insert(run, run.len, (intern(name), v)),
            },
            None => self.decls.remove(run, name),
        }
        Ok(())
    }

    /// What a style declaration keeps of `value` ([`style_value`]), stored;
    /// a value checked lately is not checked again.
    fn check_style(&mut self, name: &str, value: &str) -> Option<Val> {
        for checked in &self.checked {
            if checked.name == name && self.val(checked.given) == value {
                return checked.kept;
            }
        }
        let given = self.store(value);
        let kept = style_value(name, value).map(|kept| {
            // The kept value is a slice of the given one.
            let offset = kept.as_ptr() as usize - value.as_ptr() as usize;
            debug_assert!(offset + kept.len() <= value.len(), "a slice of the value");
            let start = given.start + offset;
            Val {
                start,
                end: start + kept.len(),
            }
        });
        let checked = Checked {
            name: intern(name),
            given,
            kept,
        };
        if self.checked.len() < CHECKED {
            self.checked.push(checked);
        } else {
            self.checked[self.next_checked] = checked;
            self.next_checked = (self.next_checked + 1) % CHECKED;
        }
        kept
    }

    /// `selection.text(value)`.
    pub(crate) fn text(&mut self, node: NodeId, value: &str) {
        let value = self.store(value);
        let n = &mut self.nodes[node];
        n.children.clear();
        n.text = Some(value);
    }

    /// `diagram.select('#' + id)`: the first descendant (document order)
    /// with that id.
    pub(crate) fn select_id(&self, from: NodeId, id: &str) -> Option<NodeId> {
        // Descendants in document order (pre-order, on an explicit stack).
        let mut stack: Vec<NodeId> = self.nodes[from].children.iter().rev().copied().collect();
        while let Some(c) = stack.pop() {
            if self.get_attr(c, "id") == Some(id) {
                return Some(c);
            }
            stack.extend(self.nodes[c].children.iter().rev());
        }
        None
    }

    /// Whether an attribute of `node` or below uses the `xlink` prefix (in
    /// verbatim markup, an attribute name of its tags).
    pub(crate) fn uses_xlink(&self, node: NodeId) -> bool {
        if !self.xlink {
            return false;
        }
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            let n = &self.nodes[node];
            let uses = match &n.kind {
                Kind::Raw(markup) => markup_uses_xlink(markup),
                Kind::Text(_) => false,
                Kind::Element(_) => {
                    stack.extend_from_slice(&n.children);
                    self.attrs.get(n.attrs).iter().any(|(k, _)| k.starts_with("xlink:"))
                }
            };
            if uses {
                return true;
            }
        }
        false
    }

    /// The node and its descendants as XML, as Mermaid's final DOMPurify
    /// pass leaves them: with `trim`, every attribute value (but `value`)
    /// trimmed (without, as written: [`Self::markup`]). Attribute values are
    /// escaped, with tab, line feed and carriage return as character
    /// references as `XMLSerializer` writes them (a literal one would
    /// normalize to a space in XML parsers), also in verbatim markup; markup
    /// values keep their references. The root binds the `xlink` prefix when
    /// the tree uses it. Elements are never self-closing.
    ///
    /// [`crate::output::xml_output`]'s attribute checks are made while
    /// writing: the document says whether they passed ([`Rendered`]).
    pub(crate) fn document(&self, node: NodeId, trim: bool) -> Rendered {
        // About what the tree takes: tags and quotes around its values.
        let mut svg = String::with_capacity(self.values.len() + self.attrs.0.len() * 8 + self.nodes.len() * 8);
        let checked = self.write(node, &mut svg, trim, true, true);
        Rendered { svg, checked }
    }

    /// `document`: the root's `xlink` binding and attribute white space as
    /// references ([`Self::document`]), else no binding and attribute white
    /// space as written. `check` (with `document`): whether
    /// [`crate::output::scan_tags`] with the URI check keeps every attribute
    /// of what was written as it is, decided while writing (`false` when
    /// that cannot be told here); `false` without `check`.
    /// The tree is walked on an explicit stack (an element's opening, then
    /// its children, then its closing tag), so depth is not bounded by the
    /// call stack.
    fn write(&self, node: NodeId, out: &mut String, trim: bool, document: bool, check: bool) -> bool {
        let mut check = (check && document).then(Check::default);
        let mut stack = vec![Step::Open(node)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Open(node) => {
                    if let Some(tag) = self.write_open(node, out, trim, document, &mut check) {
                        stack.push(Step::Close(tag));
                        let children = &self.nodes[node].children;
                        stack.extend(children.iter().rev().map(|&c| Step::Open(c)));
                    }
                }
                Step::Close(tag) => {
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                    if let Some(check) = &mut check {
                        check.close(tag);
                    }
                }
            }
        }
        check.is_some()
    }

    /// [`Self::write`] of `node` itself: a text or verbatim node whole, an
    /// element up to its children, whose tag (to close) it returns. `check`
    /// becomes `None` once the checks cannot be made here.
    fn write_open<'d>(&'d self, node: NodeId, out: &mut String, trim: bool, document: bool, check: &mut Option<Check<'d>>) -> Option<&'d str> {
        let n = &self.nodes[node];
        let tag = match &n.kind {
            Kind::Raw(markup) if document => {
                let written = crate::output::attribute_whitespace(markup);
                // Markup the white space changed is not the markup scanned.
                if let Some(c) = check
                    && (matches!(written, std::borrow::Cow::Owned(_)) || !c.raw(markup))
                {
                    *check = None;
                }
                out.push_str(&written);
                return None;
            }
            Kind::Raw(markup) => {
                out.push_str(markup);
                return None;
            }
            Kind::Text(value) => {
                push_escaped(out, self.val(*value), false);
                return None;
            }
            Kind::Element(t) => t,
        };
        let trim = trim && !n.as_written;
        let start = out.len();
        if check.is_some() && !crate::output::simple_tag_name(tag) {
            *check = None;
        }
        if let Some(c) = check {
            c.scratch.attributes.clear();
        }
        // Each attribute ` name="value"` as the scan reads it.
        let mut attribute = |out: &mut String, name: &str, plain: bool, value: &dyn Fn(&mut String)| {
            let at = out.len() - start;
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            let value_start = out.len() - start;
            value(out);
            let value_end = out.len() - start;
            out.push('"');
            if let Some(c) = check {
                if plain || crate::output::simple_attribute_name(name) {
                    c.scratch.attributes.push(Attribute {
                        start: at,
                        end: value_end + 1,
                        name: (at + 1, at + 1 + name.len()),
                        value: (value_start, value_end),
                        plain,
                    });
                } else {
                    *check = None;
                }
            }
        };
        out.push('<');
        out.push_str(tag);
        // The document binds the `xlink` prefix when an attribute uses it
        // (links and images), first among its attributes.
        if document && node == Self::ROOT && self.get_attr(node, "xmlns:xlink").is_none() && self.uses_xlink(node) {
            attribute(out, "xmlns:xlink", false, &|out| out.push_str(XLINK_NAMESPACE));
        }
        for (k, v) in self.attrs.get(n.attrs) {
            let v = self.val(*v);
            let v = if trim && k != "value" { crate::parse::trim(v) } else { v };
            // A borrowed name is one of [`KNOWN_NAMES`] or a name
            // [`Self::attr_static`] keeps: XML names. `xml` is always bound.
            let plain = matches!(k, Name::Borrowed(_)) && k != "xmlns" && (k == "xml:space" || !k.contains(':'));
            attribute(out, k, plain, &|out| push_escaped(out, v, document));
        }
        // Chrome synchronizes the inline style into the `style` attribute
        // lazily: it is created (last) when the tree is serialized.
        if let Some(decls) = n.style {
            attribute(out, "style", true, &|out| {
                for (i, (k, v)) in self.decls.get(decls).iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    push_escaped(out, k, document);
                    out.push_str(": ");
                    push_escaped(out, self.val(*v), document);
                    out.push(';');
                }
            });
        }
        out.push('>');
        if let Some(c) = check
            && !c.start_tag(&out[start..], tag, n.style.is_none() || self.attr_index(node, "style").is_none())
        {
            *check = None;
        }
        if let Some(t) = n.text {
            push_escaped(out, self.val(t), false);
        }
        Some(tag)
    }

    /// [`Self::document`]'s markup, untrimmed, unchecked.
    #[cfg(test)]
    pub(crate) fn markup(&self, node: NodeId) -> String {
        let mut out = String::new();
        self.write(node, &mut out, false, true, false);
        out
    }
}

/// The checks [`crate::output::xml_output`] makes, made by [`Dom::write`]
/// on what it writes as [`crate::output::scan_tags`] would make them on the
/// finished document: the same scope of open elements and their bindings,
/// the same attributes read from each start tag (the writer's form is the
/// one [`crate::output::simple_start_tag`] reads), the same decisions
/// ([`crate::output::tag_attribute_names`]).
#[derive(Default)]
struct Check<'d> {
    scopes: Vec<Scope<'d>>,
    /// The start tag's attributes, as written.
    scratch: TagScratch,
}

impl<'d> Check<'d> {
    /// Whether the scan keeps start tag `tag` (of element `name`, its
    /// attributes in the scratch, `distinct`: each name once) as it is;
    /// opens its scope.
    fn start_tag(&mut self, tag: &str, name: &'d str, distinct: bool) -> bool {
        // Plain names bind and use no prefix: only their values are checked.
        if distinct && self.scratch.attributes.iter().all(|a| a.plain) {
            let kept = |a: &Attribute| crate::output::purify_keeps(name, &tag[a.name.0..a.name.1], &tag[a.value.0..a.value.1]);
            if !self.scratch.attributes.iter().all(kept) {
                return false;
            }
            if !crate::output::VOID.contains(&name) {
                self.scopes.push((name, vec![]));
            }
            return true;
        }
        match crate::output::tag_attribute_names(tag, name, &self.scopes, &mut self.scratch, true, true) {
            Some((None, bindings, false)) => {
                if !crate::output::VOID.contains(&name) {
                    self.scopes.push((name, bindings));
                }
                true
            }
            _ => false,
        }
    }

    /// The closing tag of element `name`, as the scan closes it.
    fn close(&mut self, name: &str) {
        if let Some(k) = self.scopes.iter().rposition(|(n, _)| *n == name) {
            self.scopes.truncate(k);
        }
    }

    /// Whether the scan keeps verbatim `markup` as it is and ends it where
    /// it ends (every tag, comment and section in it closed), so what
    /// follows is read as written. The scan opens and closes elements in
    /// the same scope (also ancestors' and ones left open).
    fn raw(&mut self, markup: &'d str) -> bool {
        let mut fixed = false;
        let report = crate::output::scan_tags(markup, &mut self.scopes, &mut self.scratch, true, |_, _| fixed = true);
        !fixed && !report.xml_dropped && !report.unclosed
    }
}

/// A step of [`Dom::write`]'s walk: a node to write, or an element's
/// closing tag after its children.
enum Step<'d> {
    Open(NodeId),
    Close(&'d str),
}

/// Nodes built apart from a document (measure-time shape markup, label
/// icons), appended to one as copies ([`Dom::append_fragment`]). Its
/// container, [`Fragment::ROOT`], holds the content and is never written.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fragment(Dom);

impl Fragment {
    /// The container the content is appended to.
    pub(crate) const ROOT: NodeId = Dom::ROOT;

    pub(crate) fn new() -> Self {
        Self(Dom::new(""))
    }

    /// The content's markup as [`Dom::markup_unbound`] writes it.
    pub(crate) fn markup(&self) -> String {
        let mut out = String::new();
        for &c in self.0.children(Self::ROOT) {
            self.0.write(c, &mut out, false, false, false);
        }
        out
    }
}

impl Default for Fragment {
    fn default() -> Self {
        Self::new()
    }
}

impl std::ops::Deref for Fragment {
    type Target = Dom;
    fn deref(&self) -> &Dom {
        &self.0
    }
}

impl std::ops::DerefMut for Fragment {
    fn deref_mut(&mut self) -> &mut Dom {
        &mut self.0
    }
}

/// `value` as an attribute value in either quote, white space as character
/// references (written as is, a parser would normalize it to spaces).
pub(crate) fn escape_attribute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    push_escaped(&mut out, value, true);
    out
}

/// `value` escaped as [`crate::svg::escape`] does; `attribute`: also
/// tab, line feed and carriage return, as character references.
fn push_escaped(out: &mut String, value: &str, attribute: bool) {
    use super::scan;
    // Every escaped character is ASCII, so the text is cut only around
    // whole characters.
    let bytes = value.as_bytes();
    let word = |w: u64| {
        // `&` and `'`, `<` and `>` differ in one bit.
        scan::has_masked(w, 1, b'&') || scan::has_masked(w, 2, b'<') || scan::has(w, b'"') || (attribute && scan::has_below(w, b'\r' + 1))
    };
    let reference = |b: u8| match b {
        b'&' => Some("&amp;"),
        b'<' => Some("&lt;"),
        b'>' => Some("&gt;"),
        b'"' => Some("&quot;"),
        b'\'' => Some("&apos;"),
        b'\t' if attribute => Some("&#9;"),
        b'\n' if attribute => Some("&#10;"),
        b'\r' if attribute => Some("&#13;"),
        _ => None,
    };
    let mut start = 0;
    while let Some(at) = scan::find(bytes, start, word, |b| reference(b).is_some()) {
        out.push_str(&value[start..at]);
        out.push_str(reference(bytes[at]).expect("a reference"));
        start = at + 1;
    }
    out.push_str(&value[start..]);
}

/// Whether a start tag in `markup` (outside comments, CDATA sections and
/// processing instructions) has an attribute with the `xlink` prefix.
fn markup_uses_xlink(markup: &str) -> bool {
    if !markup.contains("xlink:") {
        return false;
    }
    let bytes = markup.as_bytes();
    let mut i = 0;
    while let Some(lt) = markup[i..].find('<').map(|j| i + j) {
        if let Some(end) = super::skip_verbatim(markup, lt) {
            i = end;
            continue;
        }
        // The tag up to its `>`, quoted values skipped.
        let mut names = String::new();
        i = super::tag_end_spans(bytes, lt, |span| names.push_str(&markup[span]));
        if names.starts_with(['/', '!']) {
            continue;
        }
        if names
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .skip(1)
            .any(|t| t.starts_with("xlink:"))
        {
            return true;
        }
    }
    false
}

/// What `selection.style(name, value)` keeps of `value`: [`css_value`],
/// and nothing of a font family a style attribute would drop.
pub(crate) fn style_value<'v>(name: &str, value: &'v str) -> Option<&'v str> {
    if name == "font-family" && crate::text::fonts::dropped_family(value) {
        return None;
    }
    css_value(name, value)
}

/// A declaration value the renderer sets, as written once it is one a
/// browser keeps.
fn css_value<'v>(name: &str, value: &'v str) -> Option<&'v str> {
    let v = value.trim();
    if matches!(name, "stroke" | "fill" | "color") {
        // A colour (khroma's `rgb()` with fractional channels too) or `none`.
        if v == "none" {
            return Some(v);
        }
        // `css_color`'s ASCII trim leaves a trimmed value as it is.
        return crate::theme::classes::color(v).then_some(v);
    }
    if name == "font-family" {
        // Unquoted names or names quoted without quotes or escapes inside.
        for family in v.split(',') {
            let f = family.trim();
            let unquoted = f
                .strip_prefix('"')
                .and_then(|r| r.strip_suffix('"'))
                .or_else(|| f.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')));
            match unquoted {
                Some(name) if !name.contains(['"', '\'', '\\']) => {}
                None if !f.is_empty() && f.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' ')) && !f.contains("  ") => {}
                _ => return None,
            }
        }
        return Some(v);
    }
    if name == "font-size"
        && !v
            .strip_suffix("px")
            .is_some_and(|n| n.parse::<f64>().is_ok_and(|x| x.is_finite() && crate::svg::common::number(x) == n))
    {
        return None;
    }
    Some(v)
}

#[cfg(test)]
mod tests;

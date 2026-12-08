//! The SVG tree the renderers build as Mermaid builds its DOM through d3:
//! elements
//! appended, inserted first or lowered, attributes set or removed in order,
//! inline styles (values as written), text content. The tree
//! serializes as `XMLSerializer` writes the SVG.
use anyhow::Result;
pub(crate) mod bbox;

pub(crate) type NodeId = usize;

/// The XLink namespace, bound to the `xlink` prefix.
pub(crate) const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Element(String),
    /// A text node.
    Text(String),
    /// Markup inserted verbatim (static definitions).
    Raw(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Node {
    kind: Kind,
    attrs: Vec<(String, String)>,
    /// The inline style's declarations; `Some` once a style was set.
    style: Option<Vec<(String, String)>>,
    children: Vec<NodeId>,
    text: Option<String>,
    parent: Option<NodeId>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dom {
    nodes: Vec<Node>,
}

/// The shortest round-trip spelling of an attribute number.
pub(crate) use zonks_num::number::to_string as num;

impl Dom {
    /// A document whose root is a `tag` element.
    pub(crate) fn new(tag: &str) -> Self {
        Self {
            nodes: vec![Node {
                kind: Kind::Element(tag.to_owned()),
                attrs: vec![],
                style: None,
                children: vec![],
                text: None,
                parent: None,
            }],
        }
    }

    pub(crate) const ROOT: NodeId = 0;

    fn create(&mut self, kind: Kind, parent: NodeId) -> NodeId {
        self.nodes.push(Node {
            kind,
            attrs: vec![],
            style: None,
            children: vec![],
            text: None,
            parent: Some(parent),
        });
        self.nodes.len() - 1
    }

    /// A `tag` element outside the tree, until it is [`Self::adopt`]ed
    /// (`document.createElementNS`).
    pub(crate) fn detached(&mut self, tag: &str) -> NodeId {
        let id = self.create(Kind::Element(tag.to_owned()), Self::ROOT);
        self.nodes[id].parent = None;
        id
    }

    /// `selection.append(tag)`.
    pub(crate) fn append(&mut self, parent: NodeId, tag: &str) -> NodeId {
        let id = self.create(Kind::Element(tag.to_owned()), parent);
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
        let id = self.create(Kind::Text(value.to_owned()), parent);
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
        let mut stack = vec![(node, parent)];
        let mut first = None;
        while let Some((node, parent)) = stack.pop() {
            let n = &source.nodes[node];
            let id = self.create(n.kind.clone(), parent);
            self.nodes[parent].children.push(id);
            let copy = &mut self.nodes[id];
            copy.attrs.clone_from(&n.attrs);
            copy.style.clone_from(&n.style);
            copy.text.clone_from(&n.text);
            stack.extend(n.children.iter().rev().map(|&c| (c, id)));
            first.get_or_insert(id);
        }
        first.expect("the copied node")
    }

    /// `selection.insert(tag, ':first-child')`.
    pub(crate) fn insert_first(&mut self, parent: NodeId, tag: &str) -> NodeId {
        let id = self.create(Kind::Element(tag.to_owned()), parent);
        self.nodes[parent].children.insert(0, id);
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
    pub(crate) fn attr(&mut self, node: NodeId, name: &str, value: impl Into<String>) {
        let value = value.into();
        let attrs = &mut self.nodes[node].attrs;
        match attrs.iter_mut().find(|(k, _)| k == name) {
            Some(entry) => entry.1 = value,
            None => attrs.push((name.to_owned(), value)),
        }
    }

    /// [`Self::attr`] inserted at `index` among the attributes (set in
    /// place when present): the place Mermaid's later `setAttribute` takes
    /// when it moves earlier ones.
    pub(crate) fn attr_at(&mut self, node: NodeId, index: usize, name: &str, value: impl Into<String>) {
        if self.attr_index(node, name).is_some() {
            return self.attr(node, name, value);
        }
        let attrs = &mut self.nodes[node].attrs;
        attrs.insert(index.min(attrs.len()), (name.to_owned(), value.into()));
    }

    /// The position of attribute `name` among the element's attributes.
    pub(crate) fn attr_index(&self, node: NodeId, name: &str) -> Option<usize> {
        self.nodes[node].attrs.iter().position(|(k, _)| k == name)
    }

    /// `from` replaced by `to` wherever `node` and its descendants hold
    /// text: attribute values, inline style values, text and verbatim
    /// markup (`to` needs no escaping).
    pub(crate) fn replace_text(&mut self, node: NodeId, from: &str, to: &str) {
        let replace = |value: &mut String| {
            if value.contains(from) {
                *value = value.replace(from, to);
            }
        };
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            let n = &mut self.nodes[node];
            match &mut n.kind {
                Kind::Text(value) | Kind::Raw(value) => replace(value),
                Kind::Element(_) => {}
            }
            n.attrs.iter_mut().for_each(|(_, value)| replace(value));
            n.style.iter_mut().flatten().for_each(|(_, value)| replace(value));
            if let Some(text) = &mut n.text {
                replace(text);
            }
            stack.extend_from_slice(&n.children);
        }
    }

    /// `selection.attr(name, number)`.
    pub(crate) fn attr_num(&mut self, node: NodeId, name: &str, value: f64) {
        self.attr(node, name, num(value));
    }

    /// `selection.attr(name, null)`: the attribute is removed.
    pub(crate) fn remove_attr(&mut self, node: NodeId, name: &str) {
        self.nodes[node].attrs.retain(|(k, _)| k != name);
    }

    /// The element's children, in order.
    pub(crate) fn children(&self, node: NodeId) -> &[NodeId] {
        &self.nodes[node].children
    }

    /// Renames an element (`None` markup stays as it is).
    pub(crate) fn set_tag(&mut self, node: NodeId, tag: &str) {
        if let Kind::Element(t) = &mut self.nodes[node].kind {
            tag.clone_into(t);
        }
    }

    /// A copy of the element `node` (its attributes, no children) placed
    /// right after it.
    pub(crate) fn duplicate_after(&mut self, node: NodeId) -> NodeId {
        let parent = self.nodes[node].parent.expect("a placed element");
        let copy = Node {
            kind: self.nodes[node].kind.clone(),
            attrs: self.nodes[node].attrs.clone(),
            style: self.nodes[node].style.clone(),
            children: vec![],
            text: None,
            parent: Some(parent),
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
        let group = self.create(Kind::Element(tag.to_owned()), parent);
        self.nodes[parent].children.insert(at, group);
        for &node in nodes {
            self.adopt(group, node);
        }
        Some(group)
    }

    /// The element's tag (`None` for verbatim markup).
    pub(crate) fn tag(&self, node: NodeId) -> Option<&str> {
        match &self.nodes[node].kind {
            Kind::Element(t) => Some(t),
            Kind::Text(_) | Kind::Raw(_) => None,
        }
    }

    /// An attribute's value (for a markup value, its markup).
    pub(crate) fn get_attr(&self, node: NodeId, name: &str) -> Option<&str> {
        self.nodes[node].attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// `selection.style(name, value)`: the value as written, once checked
    /// ([`css_value`]; `None` removes the property).
    pub(crate) fn style(&mut self, node: NodeId, name: &str, value: Option<&str>) -> Result<()> {
        // An invalid value leaves the declaration as it was.
        if name == "font-family" && value.is_some_and(crate::text::fonts::dropped_family) {
            return Ok(());
        }
        let value = match value {
            Some(v) => match css_value(name, v) {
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
            n.style = Some(vec![]);
        }
        let decls = n.style.as_mut().expect("style");
        match value {
            Some(v) => match decls.iter_mut().find(|(k, _)| k == name) {
                Some(entry) => entry.1 = v,
                None => decls.push((name.to_owned(), v)),
            },
            None => decls.retain(|(k, _)| k != name),
        }
        Ok(())
    }

    /// `selection.text(value)`.
    pub(crate) fn text(&mut self, node: NodeId, value: &str) {
        let n = &mut self.nodes[node];
        n.children.clear();
        n.text = Some(value.to_owned());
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
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            let n = &self.nodes[node];
            let uses = match &n.kind {
                Kind::Raw(markup) => markup_uses_xlink(markup),
                Kind::Text(_) => false,
                Kind::Element(_) => {
                    stack.extend_from_slice(&n.children);
                    n.attrs.iter().any(|(k, _)| k.starts_with("xlink:"))
                }
            };
            if uses {
                return true;
            }
        }
        false
    }

    /// The node and its descendants as XML, as Mermaid's final DOMPurify
    /// pass leaves them: every attribute value (but `value`) trimmed
    /// ([`Self::markup`] keeps them as written). Attribute values are escaped,
    /// with tab, line feed and carriage return as character references as
    /// `XMLSerializer` writes them (a literal one would normalize to a space
    /// in XML parsers), also in verbatim markup; markup values keep their
    /// references. The root binds the `xlink` prefix when the tree uses it.
    /// Elements are never self-closing.
    pub(crate) fn serialize(&self, node: NodeId, out: &mut String) {
        self.write(node, out, true, true);
    }

    /// `document`: the root's `xlink` binding and attribute white space as
    /// references ([`Self::serialize`]), else no binding and attribute white
    /// space as written.
    /// The tree is walked on an explicit stack (an element's opening, then
    /// its children, then its closing tag), so depth is not bounded by the
    /// call stack.
    fn write(&self, node: NodeId, out: &mut String, trim: bool, document: bool) {
        let mut stack = vec![Step::Open(node)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Open(node) => {
                    if let Some(tag) = self.write_open(node, out, trim, document) {
                        stack.push(Step::Close(tag));
                        let children = &self.nodes[node].children;
                        stack.extend(children.iter().rev().map(|&c| Step::Open(c)));
                    }
                }
                Step::Close(tag) => {
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                }
            }
        }
    }

    /// [`Self::write`] of `node` itself: a text or verbatim node whole, an
    /// element up to its children, whose tag (to close) it returns.
    fn write_open<'d>(&'d self, node: NodeId, out: &mut String, trim: bool, document: bool) -> Option<&'d str> {
        let n = &self.nodes[node];
        let tag = match &n.kind {
            Kind::Raw(markup) if document => {
                out.push_str(&crate::output::attribute_whitespace(markup));
                return None;
            }
            Kind::Raw(markup) => {
                out.push_str(markup);
                return None;
            }
            Kind::Text(value) => {
                push_escaped(out, value, false);
                return None;
            }
            Kind::Element(t) => t,
        };
        out.push('<');
        out.push_str(tag);
        // The document binds the `xlink` prefix when an attribute uses it
        // (links and images), first among its attributes.
        if document && node == Self::ROOT && self.get_attr(node, "xmlns:xlink").is_none() && self.uses_xlink(node) {
            out.push_str(" xmlns:xlink=\"");
            out.push_str(XLINK_NAMESPACE);
            out.push('"');
        }
        for (k, v) in &n.attrs {
            let v = if trim && k != "value" {
                v.trim_matches(crate::parse::js_space)
            } else {
                v.as_str()
            };
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            push_escaped(out, v, document);
            out.push('"');
        }
        // Chrome synchronizes the inline style into the `style` attribute
        // lazily: it is created (last) when the tree is serialized.
        if let Some(decls) = &n.style {
            out.push_str(" style=\"");
            for (i, (k, v)) in decls.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                push_escaped(out, k, document);
                out.push_str(": ");
                push_escaped(out, v, document);
                out.push(';');
            }
            out.push('"');
        }
        out.push('>');
        if let Some(t) = &n.text {
            push_escaped(out, t, false);
        }
        Some(tag)
    }

    /// [`Self::serialize`] into a new string, untrimmed.
    pub(crate) fn markup(&self, node: NodeId) -> String {
        let mut out = String::new();
        self.write(node, &mut out, false, true);
        out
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
            self.0.write(c, &mut out, false, false);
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
        scan::has(w, b'&')
            || scan::has(w, b'<')
            || scan::has(w, b'>')
            || scan::has(w, b'"')
            || scan::has(w, b'\'')
            || (attribute && (scan::has(w, b'\t') || scan::has(w, b'\n') || scan::has(w, b'\r')))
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

/// A declaration value the renderer sets, as written once it is one a
/// browser keeps.
fn css_value(name: &str, value: &str) -> Option<String> {
    let v = value.trim();
    if matches!(name, "stroke" | "fill" | "color") {
        if let Some(c) = crate::theme::classes::css_color(v) {
            return Some(c);
        }
        if v == "none" || v == "transparent" {
            return Some(v.to_owned());
        }
        // `rgb()` with fractional channels (khroma's output).
        if let Some(inner) = v.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
            let channels: Option<Vec<f64>> = inner.split(',').map(|c| c.trim().parse::<f64>().ok().filter(|x| x.is_finite())).collect();
            if channels.is_some_and(|c| c.len() == 3) {
                return Some(v.to_owned());
            }
        }
        return None;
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
        return Some(v.to_owned());
    }
    if name == "font-size"
        && !v
            .strip_suffix("px")
            .is_some_and(|n| n.parse::<f64>().is_ok_and(|x| x.is_finite() && crate::svg::common::number(x) == n))
    {
        return None;
    }
    Some(v.to_owned())
}

#[cfg(test)]
mod tests;

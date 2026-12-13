//! HTML trees from html5ever's WHATWG tree construction: the adapter the
//! label sanitizer and measurers go through (no other label code parses
//! with html5ever). Parsing follows `innerHTML` fragment parsing: scripting
//! disabled, as DOMPurify's parser (the labels measured for layout use the
//! scripting-enabled [`Tree::parse_fragment_scripting`], as `innerHTML` in
//! a page), no declarative shadow roots; attributes keep their source
//! order (the tokenizer drops duplicates, the first wins). The tree is a
//! small arena whose attributes the sanitizer rewrites.
use html5ever::interface::{ElemName, ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{Attribute, LocalName, Namespace, ParseOpts, QualName, ns};
use std::borrow::Cow;
use std::cell::RefCell;

pub type NodeId = usize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    /// A template's contents (`DocumentFragment`).
    Fragment,
    Doctype,
    Element(Element),
    Text(String),
    Comment(String),
    ProcessingInstruction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    /// The local name (lower case for HTML elements).
    pub name: String,
    /// Whether the element is in the HTML namespace.
    pub html: bool,
    /// The namespace URI.
    pub namespace: String,
    /// Serialized attribute names (`xlink:href` for namespaced ones) with
    /// their values, in source order.
    pub attrs: Vec<(String, String)>,
    /// A `<template>`'s contents.
    pub template: Option<NodeId>,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub struct Tree {
    pub nodes: Vec<Node>,
}

const DOCUMENT: NodeId = 0;

impl Tree {
    /// `DOMParser.parseFromString(html, 'text/html')`, stopped with an
    /// error once tree construction has created more than `max_nodes`
    /// nodes. The input is fed in chunks that each end before a `<`, and
    /// the budget is checked after every chunk.
    #[cfg(test)]
    pub(crate) fn parse_document_bounded(html: &str, max_nodes: usize) -> Result<Tree, String> {
        Self::parse_document_tallied(html, max_nodes, |_| true).0
    }

    /// [`Tree::parse_document_bounded`], also tallying the tokens the
    /// tokenizer passes the tree builder: `None` when the parse stopped
    /// early, else the number of tags (start and end) and whether every
    /// token was a tag whose name `allowed` accepts or text (no comment,
    /// doctype or NUL). Until the first token `allowed` refuses (or a
    /// comment, doctype or NUL), the tree builder has not changed the
    /// tokenizer's state if `allowed` refuses every name it treats so
    /// (raw text, foreign content): the tokens are then those [`tokens`]
    /// finds.
    pub(crate) fn parse_document_tallied(html: &str, max_nodes: usize, allowed: impl Fn(&str) -> bool) -> (Result<Tree, String>, Option<Tally>) {
        use html5ever::TokenizerResult;
        use html5ever::tokenizer::{BufferQueue, Token as T, TokenSink, TokenSinkResult, Tokenizer};
        use html5ever::tree_builder::TreeBuilder;
        struct Tallying<F> {
            builder: TreeBuilder<NodeId, Sink>,
            tally: std::cell::Cell<Tally>,
            allowed: F,
        }
        impl<F: Fn(&str) -> bool> TokenSink for Tallying<F> {
            type Handle = NodeId;
            fn process_token(&self, token: T, line: u64) -> TokenSinkResult<NodeId> {
                let mut tally = self.tally.get();
                match &token {
                    T::TagToken(tag) => {
                        tally.tags += 1;
                        tally.clean &= (self.allowed)(&tag.name);
                    }
                    T::CommentToken(_) | T::DoctypeToken(_) | T::NullCharacterToken => tally.clean = false,
                    _ => {}
                }
                self.tally.set(tally);
                self.builder.process_token(token, line)
            }
            fn end(&self) {
                self.builder.end();
            }
            fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
                self.builder.adjusted_current_node_present_but_not_in_html_namespace()
            }
        }
        let opts = options();
        let tokenizer = Tokenizer::new(
            Tallying {
                builder: TreeBuilder::new(Sink::new(), opts.tree_builder),
                tally: std::cell::Cell::new(Tally { tags: 0, clean: true }),
                allowed,
            },
            opts.tokenizer,
        );
        let queue = BufferQueue::default();
        // As html5ever's `Parser` feeds its tokenizer.
        let run = || while !matches!(tokenizer.feed(&queue), TokenizerResult::Done) {};
        let mut rest = html;
        while !rest.is_empty() {
            let first = rest.chars().next().map_or(0, char::len_utf8);
            let end = rest[first..].find('<').map_or(rest.len(), |i| i + first);
            queue.push_back(StrTendril::from(&rest[..end]));
            run();
            rest = &rest[end..];
            let created = tokenizer.sink.builder.sink.nodes.borrow().len();
            if created > max_nodes {
                return (Err(format!("a tree of more than {max_nodes} nodes")), None);
            }
        }
        run();
        tokenizer.end();
        let tally = tokenizer.sink.tally.get();
        (Ok(tokenizer.sink.builder.sink.finish()), Some(tally))
    }

    /// The document's `<body>`.
    pub(crate) fn body(&self) -> Option<NodeId> {
        let html = *self.nodes[DOCUMENT].children.iter().find(|&&c| self.is_html(c, "html"))?;
        self.nodes[html].children.iter().copied().find(|&c| self.is_html(c, "body"))
    }

    fn is_html(&self, id: NodeId, name: &str) -> bool {
        self.element(id).is_some_and(|e| e.html && e.name == name)
    }

    /// `element.innerHTML = html` for an HTML `context` element of a
    /// no-quirks document: the fragment's nodes are the children of
    /// [`Tree::fragment_root`].
    pub fn parse_fragment(html: &str, context: &str) -> Tree {
        Self::fragment(html, context, options())
    }

    /// [`Tree::parse_fragment`] with scripting enabled, as `innerHTML` parses
    /// in a document that runs scripts (`<noscript>` holds raw text): how
    /// labels are parsed for measurement.
    pub fn parse_fragment_scripting(html: &str, context: &str) -> Tree {
        let mut opts = options();
        opts.tree_builder.scripting_enabled = true;
        Self::fragment(html, context, opts)
    }

    fn fragment(html: &str, context: &str, opts: ParseOpts) -> Tree {
        let context = QualName::new(None, ns!(html), LocalName::from(context));
        html5ever::parse_fragment(Sink::new(), opts, context, vec![], false).one(html)
    }

    /// The parent of a fragment's nodes (html5ever puts them in an `<html>`
    /// element under the document).
    pub fn fragment_root(&self) -> NodeId {
        self.nodes[DOCUMENT].children[0]
    }

    /// A view of node `id`.
    pub fn node(&self, id: NodeId) -> NodeRef<'_> {
        NodeRef { tree: self, id }
    }

    pub(crate) fn element(&self, id: NodeId) -> Option<&Element> {
        match &self.nodes[id].kind {
            Kind::Element(e) => Some(e),
            _ => None,
        }
    }

    pub(crate) fn element_mut(&mut self, id: NodeId) -> Option<&mut Element> {
        match &mut self.nodes[id].kind {
            Kind::Element(e) => Some(e),
            _ => None,
        }
    }

    /// `innerHTML` (read): the serialization of `id`'s children.
    pub fn inner_html(&self, id: NodeId) -> String {
        inner_html(self, id)
    }

    /// `textContent`: the text of the descendant text nodes (template
    /// contents excluded).
    pub fn text_content(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.collect_text(id, &mut out);
        out
    }

    fn collect_text(&self, id: NodeId, out: &mut String) {
        for &c in &self.nodes[id].children {
            match &self.nodes[c].kind {
                Kind::Text(t) => out.push_str(t),
                Kind::Element(_) => self.collect_text(c, out),
                _ => {}
            }
        }
    }
}

impl Element {
    /// The value of the attribute without a namespace named `name`.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name && self.qualified(n).1.is_none())
            .map(|(_, v)| v.as_str())
    }

    /// The attributes as `(local name, value)` ordered by qualified name
    /// (prefix, namespace, then local name, as `QualName` orders them).
    pub fn attrs_by_name(&self) -> Vec<(&str, &str)> {
        let mut attrs: Vec<_> = self.attrs.iter().map(|(n, v)| (self.qualified(n), v.as_str())).collect();
        attrs.sort_by(|a, b| a.0.cmp(&b.0));
        attrs.into_iter().map(|((_, _, local), v)| (local, v)).collect()
    }

    /// An attribute's qualified name (prefix, namespace, local name) from
    /// its serialized name ([`attribute_name`]): only foreign elements'
    /// attributes the tree builder adjusts carry a namespace.
    fn qualified<'a>(&self, name: &'a str) -> (Option<&'a str>, Option<&'static str>, &'a str) {
        const XLINK_LOCAL: [&str; 7] = ["actuate", "arcrole", "href", "role", "show", "title", "type"];
        if self.html {
            return (None, None, name);
        }
        match name.split_once(':') {
            None if name == "xmlns" => (None, Some(XMLNS), name),
            Some(("xmlns", "xlink")) => (Some("xmlns"), Some(XMLNS), "xlink"),
            Some(("xml", local @ ("lang" | "space"))) => (Some("xml"), Some(XML), local),
            Some(("xlink", local)) if XLINK_LOCAL.contains(&local) => (Some("xlink"), Some(XLINK), local),
            _ => (None, None, name),
        }
    }
}

const XMLNS: &str = "http://www.w3.org/2000/xmlns/";
const XML: &str = "http://www.w3.org/XML/1998/namespace";
const XLINK: &str = "http://www.w3.org/1999/xlink";

/// A read-only view of a node of a tree.
#[derive(Clone, Copy)]
pub struct NodeRef<'a> {
    tree: &'a Tree,
    id: NodeId,
}

/// A read-only view of an element of a tree.
#[derive(Clone, Copy)]
pub struct ElementRef<'a> {
    tree: &'a Tree,
    id: NodeId,
    element: &'a Element,
}

impl<'a> NodeRef<'a> {
    pub fn kind(self) -> &'a Kind {
        &self.tree.nodes[self.id].kind
    }

    /// The node as an element, if it is one.
    pub fn element(self) -> Option<ElementRef<'a>> {
        match self.kind() {
            Kind::Element(element) => Some(ElementRef {
                tree: self.tree,
                id: self.id,
                element,
            }),
            _ => None,
        }
    }

    pub fn children(self) -> impl Iterator<Item = NodeRef<'a>> + 'a {
        let tree = self.tree;
        tree.nodes[self.id].children.iter().map(move |&id| NodeRef { tree, id })
    }

    /// The node and its descendants in tree order (template contents
    /// excluded).
    pub fn descendants(self) -> impl Iterator<Item = NodeRef<'a>> + 'a {
        let mut stack = vec![self];
        std::iter::from_fn(move || {
            let node = stack.pop()?;
            let tree = node.tree;
            stack.extend(tree.nodes[node.id].children.iter().rev().map(|&id| NodeRef { tree, id }));
            Some(node)
        })
    }
}

impl<'a> ElementRef<'a> {
    pub fn node(self) -> NodeRef<'a> {
        NodeRef {
            tree: self.tree,
            id: self.id,
        }
    }

    pub fn value(self) -> &'a Element {
        self.element
    }

    /// The local name.
    pub fn name(self) -> &'a str {
        &self.element.name
    }

    /// See [`Element::attr`].
    pub fn attr(self, name: &str) -> Option<&'a str> {
        self.element.attr(name)
    }

    pub fn children(self) -> impl Iterator<Item = NodeRef<'a>> + 'a {
        self.node().children()
    }

    /// The child elements.
    pub fn child_elements(self) -> impl Iterator<Item = ElementRef<'a>> + 'a {
        self.children().filter_map(NodeRef::element)
    }

    /// `textContent`.
    pub fn text(self) -> String {
        self.tree.text_content(self.id)
    }
}

fn options() -> ParseOpts {
    let mut opts = ParseOpts::default();
    opts.tree_builder.scripting_enabled = false;
    opts
}

/// An element name for the tree builder, owned (the arena sits in a
/// `RefCell`).
#[derive(Debug)]
pub(crate) struct Name(QualName);

impl ElemName for Name {
    fn ns(&self) -> &Namespace {
        &self.0.ns
    }
    fn local_name(&self) -> &LocalName {
        &self.0.local
    }
}

struct Sink {
    nodes: RefCell<Vec<Node>>,
    names: RefCell<Vec<Option<QualName>>>,
    integration_points: RefCell<Vec<bool>>,
}

impl Sink {
    fn new() -> Self {
        let sink = Sink {
            nodes: RefCell::new(vec![]),
            names: RefCell::new(vec![]),
            integration_points: RefCell::new(vec![]),
        };
        sink.push(Kind::Document, None);
        sink
    }

    fn push(&self, kind: Kind, name: Option<QualName>) -> NodeId {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(Node {
            kind,
            parent: None,
            children: vec![],
        });
        self.names.borrow_mut().push(name);
        self.integration_points.borrow_mut().push(false);
        nodes.len() - 1
    }

    /// Inserts a node or text at `index` of `parent`; text merges into a
    /// preceding text sibling.
    fn insert_at(&self, parent: NodeId, index: usize, child: NodeOrText<NodeId>) {
        match child {
            NodeOrText::AppendText(text) => {
                {
                    let mut nodes = self.nodes.borrow_mut();
                    if index > 0 {
                        let previous = nodes[parent].children[index - 1];
                        if let Kind::Text(t) = &mut nodes[previous].kind {
                            t.push_str(&text);
                            return;
                        }
                    }
                }
                let id = self.push(Kind::Text(text.to_string()), None);
                let mut nodes = self.nodes.borrow_mut();
                nodes[parent].children.insert(index, id);
                nodes[id].parent = Some(parent);
            }
            NodeOrText::AppendNode(id) => {
                let mut nodes = self.nodes.borrow_mut();
                if let Some(old) = nodes[id].parent.take() {
                    nodes[old].children.retain(|&c| c != id);
                }
                let index = index.min(nodes[parent].children.len());
                nodes[parent].children.insert(index, id);
                nodes[id].parent = Some(parent);
            }
        }
    }
}

fn attribute_name(name: &QualName) -> String {
    if name.ns == ns!(xml) {
        format!("xml:{}", name.local)
    } else if name.ns == ns!(xmlns) && &*name.local != "xmlns" {
        format!("xmlns:{}", name.local)
    } else if name.ns == ns!(xlink) {
        format!("xlink:{}", name.local)
    } else {
        name.local.to_string()
    }
}

impl TreeSink for Sink {
    type Handle = NodeId;
    type Output = Tree;
    type ElemName<'a> = Name;

    fn finish(self) -> Tree {
        Tree {
            nodes: self.nodes.into_inner(),
        }
    }

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> NodeId {
        DOCUMENT
    }

    fn elem_name<'a>(&'a self, target: &'a NodeId) -> Name {
        Name(self.names.borrow()[*target].clone().expect("an element"))
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> NodeId {
        let template = flags.template.then(|| self.push(Kind::Fragment, None));
        let element = Element {
            name: name.local.to_string(),
            html: name.ns == ns!(html),
            namespace: name.ns.to_string(),
            attrs: attrs.iter().map(|a| (attribute_name(&a.name), a.value.to_string())).collect(),
            template,
        };
        let id = self.push(Kind::Element(element), Some(name));
        self.integration_points.borrow_mut()[id] = flags.mathml_annotation_xml_integration_point;
        id
    }

    fn create_comment(&self, text: StrTendril) -> NodeId {
        self.push(Kind::Comment(text.to_string()), None)
    }

    fn create_pi(&self, _target: StrTendril, _data: StrTendril) -> NodeId {
        self.push(Kind::ProcessingInstruction, None)
    }

    fn append(&self, parent: &NodeId, child: NodeOrText<NodeId>) {
        let index = self.nodes.borrow()[*parent].children.len();
        self.insert_at(*parent, index, child);
    }

    fn append_based_on_parent_node(&self, element: &NodeId, prev_element: &NodeId, child: NodeOrText<NodeId>) {
        if self.nodes.borrow()[*element].parent.is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {
        let id = self.push(Kind::Doctype, None);
        self.append(&DOCUMENT, NodeOrText::AppendNode(id));
    }

    fn get_template_contents(&self, target: &NodeId) -> NodeId {
        match &self.nodes.borrow()[*target].kind {
            Kind::Element(Element { template: Some(t), .. }) => *t,
            _ => panic!("not a template"),
        }
    }

    fn same_node(&self, x: &NodeId, y: &NodeId) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &NodeId, new_node: NodeOrText<NodeId>) {
        let (parent, index) = {
            let nodes = self.nodes.borrow();
            let parent = nodes[*sibling].parent.expect("a parent");
            let index = nodes[parent].children.iter().position(|c| c == sibling).expect("a child");
            (parent, index)
        };
        self.insert_at(parent, index, new_node);
    }

    fn add_attrs_if_missing(&self, target: &NodeId, attrs: Vec<Attribute>) {
        if let Kind::Element(e) = &mut self.nodes.borrow_mut()[*target].kind {
            for a in attrs {
                let name = attribute_name(&a.name);
                if !e.attrs.iter().any(|(n, _)| *n == name) {
                    e.attrs.push((name, a.value.to_string()));
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(parent) = nodes[*target].parent.take() {
            nodes[parent].children.retain(|c| c != target);
        }
    }

    fn reparent_children(&self, node: &NodeId, new_parent: &NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        let children = std::mem::take(&mut nodes[*node].children);
        for &c in &children {
            nodes[c].parent = Some(*new_parent);
        }
        nodes[*new_parent].children.extend(children);
    }

    fn is_mathml_annotation_xml_integration_point(&self, handle: &NodeId) -> bool {
        self.integration_points.borrow()[*handle]
    }

    fn allow_declarative_shadow_roots(&self, _intended_parent: &NodeId) -> bool {
        false
    }
}

/// What [`Tree::parse_document_tallied`] counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tally {
    /// Start and end tags.
    pub(crate) tags: usize,
    /// Whether every tag's name was allowed and no comment, doctype or NUL
    /// came.
    pub(crate) clean: bool,
}

/// A token of the HTML tokenizer in its data state (no tree builder, so
/// raw-text elements are not special: callers reject them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    Start(String),
    End(String),
    Comment,
    Doctype,
    Null,
}

/// The tag, comment, doctype and NUL tokens of `html`.
pub(crate) fn tokens(html: &str) -> Vec<Token> {
    use html5ever::tokenizer::{BufferQueue, TagKind, Token as T, TokenSink, TokenSinkResult, Tokenizer};
    struct Collect(RefCell<Vec<Token>>);
    impl TokenSink for Collect {
        type Handle = ();
        fn process_token(&self, token: T, _line: u64) -> TokenSinkResult<()> {
            let token = match token {
                T::TagToken(tag) => match tag.kind {
                    TagKind::StartTag => Token::Start(tag.name.to_string()),
                    TagKind::EndTag => Token::End(tag.name.to_string()),
                },
                T::CommentToken(_) => Token::Comment,
                T::DoctypeToken(_) => Token::Doctype,
                T::NullCharacterToken => Token::Null,
                _ => return TokenSinkResult::Continue,
            };
            self.0.borrow_mut().push(token);
            TokenSinkResult::Continue
        }
    }
    let tokenizer = Tokenizer::new(Collect(RefCell::new(vec![])), Default::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(html));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer.sink.0.take()
}

/// Where an `&` of the source stands for the HTML tokenizer (data state).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ampersand {
    /// In text: a character reference is decoded as in text.
    Text,
    /// In an attribute value of a start tag (decoded as in an attribute
    /// value); `kept` is the caller's verdict on the tag's name.
    Attribute { kept: bool },
    /// Anywhere else (tag or attribute names, end tags, comments, or an
    /// attribute the tokenizer drops as a duplicate): never decoded into
    /// anything the tree keeps.
    Other,
}

/// The context of every `&` of `html`, in source order; `kept` judges a
/// start tag's (lower-case) name once per tag. Each `&` is replaced by a
/// numbered marker (`M<index>M`, `M` a private-use character `html` does
/// not contain) and the marked source tokenized: `&` changes no tokenizer
/// state outside character references, and the markers start none, so the
/// tags, attributes and text runs are those of `html`, and each marker
/// shows where its `&` landed. Names are compared with their markers read
/// back as `&`, so the duplicate attributes dropped are those of `html`.
pub(crate) fn ampersand_contexts(html: &str, kept: impl Fn(&str) -> bool) -> Result<Vec<Ampersand>, String> {
    use html5ever::tokenizer::{BufferQueue, TagKind, Token as T, TokenSink, TokenSinkResult, Tokenizer};
    let count = html.matches('&').count();
    if count == 0 {
        return Ok(vec![]);
    }
    let marker = ('\u{e000}'..='\u{f8ff}')
        .find(|&m| !html.contains(m))
        .ok_or("markup using every private-use character")?;
    let mut marked = String::with_capacity(html.len() + count * 8);
    for (i, piece) in html.split('&').enumerate() {
        if i > 0 {
            marked.push(marker);
            marked.push_str(&(i - 1).to_string());
            marked.push(marker);
        }
        marked.push_str(piece);
    }
    // A marked name as in `html`: each marker pair read back as `&`.
    let unmarked = move |name: &str| -> String {
        name.split(marker)
            .enumerate()
            .filter(|(i, _)| i % 2 == 0)
            .map(|(_, part)| part)
            .collect::<Vec<_>>()
            .join("&")
    };

    enum Piece {
        Text(String),
        Attribute(bool, String),
        Break,
    }
    struct Collect<K, U> {
        pieces: RefCell<Vec<Piece>>,
        kept: K,
        unmarked: U,
    }
    impl<K: Fn(&str) -> bool, U: Fn(&str) -> String> TokenSink for Collect<K, U> {
        type Handle = ();
        fn process_token(&self, token: T, _line: u64) -> TokenSinkResult<()> {
            let mut pieces = self.pieces.borrow_mut();
            match token {
                T::CharacterTokens(text) => match pieces.last_mut() {
                    Some(Piece::Text(t)) => t.push_str(&text),
                    _ => pieces.push(Piece::Text(text.to_string())),
                },
                T::TagToken(tag) if tag.kind == TagKind::StartTag => {
                    let kept = (self.kept)(&(self.unmarked)(&tag.name));
                    // The tokenizer drops a later attribute of the same
                    // name; in `html` names differ only where it does.
                    let mut names = std::collections::HashSet::new();
                    for a in &tag.attrs {
                        if names.insert((self.unmarked)(&a.name.local)) {
                            pieces.push(Piece::Attribute(kept, a.value.to_string()));
                        }
                    }
                    pieces.push(Piece::Break);
                }
                // Errors and the end of input split no text run.
                T::ParseError(_) | T::EOFToken => {}
                _ => pieces.push(Piece::Break),
            }
            TokenSinkResult::Continue
        }
    }
    let sink = Collect {
        pieces: RefCell::new(vec![]),
        kept,
        unmarked,
    };
    let tokenizer = Tokenizer::new(sink, Default::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(marked.as_str()));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();

    let mut contexts = vec![Ampersand::Other; count];
    let mut mark = |s: &str, context: Ampersand| {
        // Markers come in pairs around their index.
        for index in s.split(marker).skip(1).step_by(2) {
            if let Some(slot) = index.parse::<usize>().ok().and_then(|i| contexts.get_mut(i)) {
                *slot = context;
            }
        }
    };
    for piece in tokenizer.sink.pieces.take() {
        match piece {
            Piece::Text(text) => mark(&text, Ampersand::Text),
            Piece::Attribute(kept, value) => mark(&value, Ampersand::Attribute { kept }),
            Piece::Break => {}
        }
    }
    Ok(contexts)
}

/// An element's start tag as serialized (for messages).
pub fn start_tag(e: &Element) -> String {
    let mut out = e.name.clone();
    for (name, value) in &e.attrs {
        out.push_str(&format!(" {name}=\"{value}\""));
    }
    out
}

/// HTML fragment serialization (`innerHTML`) of `id`'s children as
/// Chromium serializes them (`<`/`>` escaped in attribute values too).
pub(crate) fn inner_html(tree: &Tree, id: NodeId) -> String {
    let mut out = String::new();
    push_inner_html(tree, id, &mut out);
    out
}

/// [`inner_html`], written to `out`.
fn push_inner_html(tree: &Tree, id: NodeId, out: &mut String) {
    let children = match &tree.nodes[id].kind {
        Kind::Element(Element { template: Some(t), .. }) => &tree.nodes[*t].children,
        _ => &tree.nodes[id].children,
    };
    for &c in children {
        serialize(tree, c, id, out);
    }
}

const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen", "link", "meta", "param", "source", "track",
    "wbr",
];
/// Elements whose text serializes unescaped (`noscript` is escaped: the
/// documents here have scripting disabled).
const RAW_TEXT: &[&str] = &["style", "script", "xmp", "iframe", "noembed", "noframes", "plaintext"];

fn serialize(tree: &Tree, id: NodeId, parent: NodeId, out: &mut String) {
    match &tree.nodes[id].kind {
        Kind::Element(e) => {
            out.push('<');
            out.push_str(&e.name);
            for (name, value) in &e.attrs {
                out.push(' ');
                out.push_str(name);
                out.push_str("=\"");
                for ch in value.chars() {
                    match ch {
                        '&' => out.push_str("&amp;"),
                        '"' => out.push_str("&quot;"),
                        '\u{a0}' => out.push_str("&nbsp;"),
                        '<' => out.push_str("&lt;"),
                        '>' => out.push_str("&gt;"),
                        ch => out.push(ch),
                    }
                }
                out.push('"');
            }
            out.push('>');
            if e.html && VOID.contains(&e.name.as_str()) {
                return;
            }
            push_inner_html(tree, id, out);
            out.push_str("</");
            out.push_str(&e.name);
            out.push('>');
        }
        Kind::Text(t) => {
            let raw = tree.element(parent).is_some_and(|p| p.html && RAW_TEXT.contains(&p.name.as_str()));
            if raw {
                out.push_str(t);
            } else {
                for ch in t.chars() {
                    match ch {
                        '&' => out.push_str("&amp;"),
                        '<' => out.push_str("&lt;"),
                        '>' => out.push_str("&gt;"),
                        '\u{a0}' => out.push_str("&nbsp;"),
                        ch => out.push(ch),
                    }
                }
            }
        }
        Kind::Comment(c) => {
            out.push_str("<!--");
            out.push_str(c);
            out.push_str("-->");
        }
        Kind::ProcessingInstruction | Kind::Doctype | Kind::Document | Kind::Fragment => {}
    }
}

#[cfg(test)]
mod tests;

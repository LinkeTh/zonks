//! Mermaid's `StateDB` (`stateDb.ts`) and `dataFetcher` (`dataFetcher.ts`):
//! the statement tree the grammar builds, its translation into documents
//! (`docTranslator`, concurrency regions) and the layout data the shared
//! renderer draws (`stateRenderer-v3-unified`).
use crate::diagrams::graph::data::{LayoutEdge, LayoutNode};
use crate::parse::trim;
use crate::text::sanitize::sanitize_text;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;

mod fetch;

type Res<T> = Result<T, String>;

/// A state description: one string or (after `STATE_DESCR AS ID:x`, or
/// several description statements) a list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Description {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Note {
    pub(crate) position: Option<String>,
    pub(crate) text: String,
}

/// A composite state's document. The statement tree nests documents in
/// states; dropping or copying one works on a stack of documents, so a deep
/// tree is handled without recursion (also on a parse error).
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Doc(Vec<Stmt>);

impl Doc {
    pub(crate) fn new(stmts: Vec<Stmt>) -> Self {
        Self(stmts)
    }

    /// The statements, moved out.
    pub(crate) fn into_inner(mut self) -> Vec<Stmt> {
        std::mem::take(&mut self.0)
    }
}

/// `stmt`'s states (one, or a transition's two), mutable.
fn states_mut(stmt: &mut Stmt) -> [Option<&mut StateStmt>; 2] {
    match stmt {
        Stmt::State(s) => [Some(s), None],
        Stmt::Relation { state1, state2, .. } => [Some(state1), Some(state2)],
        _ => [None, None],
    }
}

impl Clone for Doc {
    /// A copy made on a stack of the documents being copied: each statement
    /// is copied without its states' documents, which are copied in turn
    /// and put in place when done.
    fn clone(&self) -> Self {
        struct Copy<'d> {
            source: &'d [Stmt],
            /// The next statement and state (a transition's second is 1).
            next: (usize, usize),
            out: Vec<Stmt>,
            /// The statement and state (0 or 1) it is the document of.
            owner: (usize, usize),
        }
        let shallow = |stmt: &Stmt| match stmt {
            Stmt::State(s) => Stmt::State(s.without_doc()),
            Stmt::Relation { state1, state2, description } => Stmt::Relation {
                state1: state1.without_doc(),
                state2: state2.without_doc(),
                description: description.clone(),
            },
            other => other.clone(),
        };
        let mut stack = vec![Copy {
            source: &self.0,
            next: (0, 0),
            out: vec![],
            owner: (0, 0),
        }];
        loop {
            let top = stack.last_mut().expect("a document");
            let (i, k) = top.next;
            let Some(stmt) = top.source.get(i) else {
                let done = stack.pop().expect("a document");
                let Some(parent) = stack.last_mut() else {
                    return Self(done.out);
                };
                let (i, k) = done.owner;
                let state = states_mut(&mut parent.out[i])[k].take().expect("the document's state");
                state.doc = Some(Self(done.out));
                continue;
            };
            if k == 0 {
                top.out.push(shallow(stmt));
            }
            // A transition's states one after the other: the second's
            // document is copied once the first's is in place.
            let doc = match (stmt, k) {
                (Stmt::State(s), 0) | (Stmt::Relation { state1: s, .. }, 0) => s.doc.as_ref(),
                (Stmt::Relation { state2: s, .. }, 1) => s.doc.as_ref(),
                _ => None,
            };
            top.next = match stmt {
                Stmt::Relation { .. } if k == 0 => (i, 1),
                _ => (i + 1, 0),
            };
            if let Some(doc) = doc {
                stack.push(Copy {
                    source: &doc.0,
                    next: (0, 0),
                    out: vec![],
                    owner: (i, k),
                });
            }
        }
    }
}

impl std::ops::Deref for Doc {
    type Target = [Stmt];

    fn deref(&self) -> &[Stmt] {
        &self.0
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        let mut docs = vec![std::mem::take(&mut self.0)];
        while let Some(stmts) = docs.pop() {
            for stmt in stmts {
                let states = match stmt {
                    Stmt::State(s) => [Some(s), None],
                    Stmt::Relation { state1, state2, .. } => [Some(state1), Some(state2)],
                    _ => continue,
                };
                // Each state's document is emptied before the state drops.
                docs.extend(states.into_iter().flatten().filter_map(|mut s| s.doc.take().map(Doc::into_inner)));
            }
        }
    }
}

/// A `state` statement (`StateStmt`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StateStmt {
    pub(crate) id: String,
    /// `type` (`undefined` for note statements).
    pub(crate) kind: Option<String>,
    pub(crate) description: Option<Description>,
    pub(crate) doc: Option<Doc>,
    pub(crate) note: Option<Note>,
    pub(crate) start: Option<bool>,
    pub(crate) classes: Option<Vec<String>>,
    /// The parser input offset of the statement (diagnostics); none for
    /// the states the translation adds.
    pub(crate) at: Option<usize>,
}

impl StateStmt {
    /// A copy without the document.
    fn without_doc(&self) -> Self {
        Self {
            id: self.id.clone(),
            kind: self.kind.clone(),
            description: self.description.clone(),
            doc: None,
            note: self.note.clone(),
            start: self.start,
            classes: self.classes.clone(),
            at: self.at,
        }
    }
}

/// A document statement.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(target_pointer_width = "64", expect(clippy::large_enum_variant))]
pub(crate) enum Stmt {
    State(StateStmt),
    /// `click` (`addLink`).
    Click(Link),
    Relation {
        state1: StateStmt,
        state2: StateStmt,
        description: Option<String>,
    },
    ClassDef {
        id: String,
        classes: String,
    },
    Style {
        id: String,
        style_class: String,
    },
    ApplyClass {
        id: String,
        style_class: String,
    },
    Dir(String),
    /// A token pushed as a line (`hide empty description`, a bare
    /// `state X`, accessibility texts): no statement.
    Other(String),
}

/// A `click` statement: the state id and the raw `STRING` tokens (quotes
/// included).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Link {
    pub(crate) state: String,
    pub(crate) url: String,
    pub(crate) tooltip: String,
}

/// A state of the root document (`currentDocument.states`).
#[derive(Clone, Debug, Default)]
struct DbState {
    kind: String,
    descriptions: Vec<String>,
    note: Option<Note>,
    classes: Vec<String>,
    styles: Vec<String>,
}

/// A `classDef` (`StyleClass`).
#[derive(Clone, Debug, Default)]
pub(crate) struct StyleClass {
    pub(crate) id: String,
    pub(crate) styles: Vec<String>,
    pub(crate) text_styles: Vec<String>,
}

/// `nodeDb` entries of `dataFetcher`.
#[derive(Debug)]
struct FetchedNode {
    shape: String,
    description: Description,
    /// Lines that changed on their last sanitization and need another pass on append.
    changing_lines: Vec<usize>,
    css_classes: String,
    css_styles: Vec<String>,
    is_group: bool,
    dir: Option<String>,
    color_index: Option<usize>,
}

/// A node as `dataFetcher` builds it, before `extract` splits array labels.
#[derive(Clone, Debug)]
struct NodeData {
    node: LayoutNode,
    use_fetched_label: bool,
    /// The parser input offset of its first statement (diagnostics).
    at: Option<usize>,
    /// `type` (`group`, `node`, or none).
    #[cfg_attr(not(test), expect(dead_code))]
    kind: Option<String>,
}

pub(crate) struct StateDb<'c> {
    config: Cow<'c, Value>,
    root_doc: Vec<Stmt>,
    states: Vec<DbState>,
    state_index: HashMap<String, usize>,
    classes: Vec<StyleClass>,
    start_end_count: usize,
    divider_count: usize,
    /// Whether the empty-last-region warning was given (once per diagram).
    empty_region_warned: bool,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    pub(crate) diagram_title: String,
    nodes: Vec<NodeData>,
    /// Each node's index in `nodes` by its id.
    node_index: HashMap<String, usize>,
    edges: Vec<LayoutEdge>,
    /// The parser input offset of each edge's statement (diagnostics).
    edge_at: Vec<Option<usize>>,
    // `dataFetcher`'s module state (reset by each `extract`).
    graph_item_count: usize,
    next_color_index: usize,
    container_color: HashMap<String, Option<usize>>,
    /// `links` (`addLink`): keyed by each statement's `idStatement` object,
    /// so one entry per root-level `click` statement, in order.
    pub(crate) links: Vec<Link>,
    /// Embedded diagram blocks (`mermaid id["Title"] {…}`): each id and
    /// title, in text order.
    pub(crate) embeds: Vec<(String, Option<String>)>,
    /// `id@{ view: collapsed }` folds: each id and its statement's parser
    /// input offset.
    pub(crate) folds: Vec<(String, usize)>,
    /// The statement tree the parser passed to `setRootDoc` (the oracle's
    /// view).
    #[cfg(test)]
    parsed: Vec<Stmt>,
}

impl<'c> StateDb<'c> {
    pub(crate) fn new(config: Cow<'c, Value>) -> Self {
        Self {
            config,
            root_doc: vec![],
            states: vec![],
            state_index: HashMap::new(),
            classes: vec![],
            start_end_count: 0,
            divider_count: 0,
            empty_region_warned: false,
            acc_title: String::new(),
            acc_description: String::new(),
            diagram_title: String::new(),
            embeds: vec![],
            folds: vec![],
            nodes: vec![],
            node_index: HashMap::new(),
            edges: vec![],
            edge_at: vec![],
            graph_item_count: 0,
            next_color_index: 0,
            container_color: HashMap::new(),
            links: vec![],
            #[cfg(test)]
            parsed: vec![],
        }
    }

    /// `Diagram.fromText` for a state diagram, then `draw`'s
    /// `extract(getRootDocV2())`.
    pub(crate) fn from_input(input: &str, title: Option<&str>, config: Cow<'c, Value>) -> Result<Self, crate::diagnostics::ParseFailure> {
        let mut db = Self::new(config);
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            db.diagram_title = db.sanitize(title)?;
        }
        super::parser::parse(input, &mut db)?;
        let root = std::mem::take(&mut db.root_doc);
        let root = db.translate_doc(root);
        db.extract(root)?;
        Ok(db)
    }

    fn sanitize(&self, text: &str) -> Res<String> {
        sanitize_text(text, &self.config).map_err(String::from)
    }

    pub(super) fn trim_colon(&self, text: &str) -> String {
        match text.strip_prefix(':') {
            Some(rest) => trim(rest).to_owned(),
            None => trim(text).to_owned(),
        }
    }

    pub(super) fn get_divider_id(&mut self) -> String {
        self.divider_count += 1;
        format!("divider-id-{}", self.divider_count)
    }

    pub(super) fn set_acc_title(&mut self, text: &str) -> Res<()> {
        self.acc_title = crate::parse::common::acc_title(text);
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, text: &str) -> Res<()> {
        self.acc_description = crate::parse::common::acc_description(text);
        Ok(())
    }

    /// `setRootDoc(o)` (version 2): translated, then extracted.
    pub(super) fn set_root_doc(&mut self, doc: Vec<Stmt>) -> Res<()> {
        #[cfg(test)]
        {
            self.parsed = doc.clone();
        }
        let root = self.translate_doc(doc);
        self.extract(root)
    }

    /// `getRootDocV2()`'s `docTranslator` over the root document `doc`:
    /// each document's concurrency regions, then its states' ids (`[*]` as
    /// the parent's start or end) and documents, depth first in document
    /// order. Nested documents are translated on an explicit stack (each
    /// moved out of its state and back), so nesting depth is not bounded
    /// by the call stack.
    fn translate_doc(&mut self, doc: Vec<Stmt>) -> Vec<Stmt> {
        /// A document being translated: its parent's id, its statements, the
        /// next statement and part (a transition's second state), and where
        /// it goes back (its owner's statement and part in the enclosing
        /// document).
        struct Open {
            parent_id: String,
            stmts: Vec<Stmt>,
            next: (usize, usize),
            owner: (usize, usize),
        }
        fn part(stmt: &mut Stmt, part: usize) -> Option<&mut StateStmt> {
            match (stmt, part) {
                (Stmt::State(s), 0) | (Stmt::Relation { state1: s, .. }, 0) => Some(s),
                (Stmt::Relation { state2: s, .. }, 1) => Some(s),
                _ => None,
            }
        }
        let mut stack = vec![Open {
            parent_id: "root".into(),
            stmts: self.regions(doc),
            next: (0, 0),
            owner: (0, 0),
        }];
        loop {
            let top = stack.last_mut().expect("a document");
            let (i, k) = top.next;
            let Some(stmt) = top.stmts.get_mut(i) else {
                let done = stack.pop().expect("a document");
                let Some(parent) = stack.last_mut() else {
                    return done.stmts;
                };
                let (i, k) = done.owner;
                let owner = part(&mut parent.stmts[i], k).expect("the document's state");
                owner.doc = Some(Doc::new(done.stmts));
                continue;
            };
            top.next = match stmt {
                Stmt::Relation { .. } if k == 0 => (i, 1),
                _ => (i + 1, 0),
            };
            let Some(s) = part(stmt, k) else {
                continue;
            };
            // A state's `first` is its place in a transition (a lone state
            // is first).
            let first = k == 0;
            if s.id == "[*]" {
                s.id = format!("{}{}", top.parent_id, if first { "_start" } else { "_end" });
                s.start = Some(first);
            } else {
                s.id = trim(&s.id).to_owned();
            }
            if let Some(doc) = s.doc.take() {
                let parent_id = s.id.clone();
                let stmts = self.regions(doc.into_inner());
                stack.push(Open {
                    parent_id,
                    stmts,
                    next: (0, 0),
                    owner: (i, k),
                });
            }
        }
    }

    /// `docTranslator`'s concurrency regions of `doc`: `divider` statements
    /// close the region before them, and a last region after the last
    /// divider gets the next divider id (Mermaid's `generateId()` draws one
    /// from `Math.random`). A document without dividers stays as it is; one
    /// ending with a divider is drawn without regions, its dividers dropped
    /// with one warning per diagram (Mermaid 13, D115; 12.4.1 failed with
    /// `No such shape: divider`).
    fn regions(&mut self, doc: Vec<Stmt>) -> Vec<Stmt> {
        // A region has a document, a separator none: the root document is
        // translated twice (`set_root_doc`, `from_input`).
        let is_divider = |stmt: &Stmt| matches!(stmt, Stmt::State(s) if s.kind.as_deref() == Some("divider") && s.doc.is_none());
        match doc.iter().rposition(is_divider) {
            Some(last) if last + 1 < doc.len() => {}
            Some(_) => {
                if !self.empty_region_warned {
                    self.empty_region_warned = true;
                    crate::engine::warn(
                        crate::engine::WarningKind::IgnoredStatement,
                        "a `--` separator needs states after it: a composite state whose last region is empty is drawn without regions",
                    );
                }
                return doc.into_iter().filter(|s| !is_divider(s)).collect();
            }
            None => return doc,
        }
        let mut regions = vec![];
        let mut current = vec![];
        for stmt in doc {
            match stmt {
                Stmt::State(mut region) if region.kind.as_deref() == Some("divider") => {
                    region.doc = Some(Doc::new(std::mem::take(&mut current)));
                    regions.push(Stmt::State(region));
                }
                other => current.push(other),
            }
        }
        let id = self.get_divider_id();
        regions.push(Stmt::State(StateStmt {
            id,
            kind: Some("divider".into()),
            doc: Some(Doc::new(current)),
            ..StateStmt::default()
        }));
        regions
    }

    fn state(&self, id: &str) -> Option<&DbState> {
        self.state_index.get(id).map(|&i| &self.states[i])
    }

    fn state_mut(&mut self, id: &str) -> Option<&mut DbState> {
        self.state_index.get(id).copied().map(|i| &mut self.states[i])
    }

    /// `extract(statements)`. `addState` sanitizes a note's text on the
    /// statement's own note object, so the statements (and the root
    /// document they are) carry the sanitized text on.
    fn extract(&mut self, mut statements: Vec<Stmt>) -> Res<()> {
        for stmt in &mut statements {
            if let Stmt::State(StateStmt { note: Some(note), .. }) = stmt {
                note.text = self.sanitize(&note.text)?;
            }
        }
        // `clear(true)`.
        self.nodes.clear();
        self.node_index.clear();
        self.edges.clear();
        self.edge_at.clear();
        self.states.clear();
        self.state_index.clear();
        self.start_end_count = 0;
        self.classes.clear();
        // `links` survives `clear(true)`, but every `extract` reads the same
        // statement objects, whose `idStatement` keys overwrite their entries:
        // rebuilt, it holds one entry per root-level `click` statement.
        self.links.clear();
        for item in &statements {
            match item {
                Stmt::State(s) => self.add_state(
                    trim(&s.id),
                    s.kind.as_deref().unwrap_or("default"),
                    s.description.clone(),
                    s.note.clone(),
                    None,
                )?,
                Stmt::Relation { state1, state2, description } => self.add_relation(state1, state2, description.as_deref())?,
                Stmt::ClassDef { id, classes } => self.add_style_class(trim(id), classes),
                Stmt::Style { id, style_class } => self.handle_style_def(id, style_class)?,
                Stmt::ApplyClass { id, style_class } => self.set_css_class(trim(id), style_class)?,
                Stmt::Click(link) => self.links.push(link.clone()),
                Stmt::Dir(_) | Stmt::Other(_) => {}
            }
        }
        // `dataFetcher` (module state reset first).
        self.graph_item_count = 0;
        self.next_color_index = 0;
        self.container_color.clear();
        let mut root = StateStmt {
            id: "root".into(),
            doc: Some(Doc::new(statements)),
            ..StateStmt::default()
        };
        let look = self.config.get("look").filter(|v| !v.is_null()).cloned();
        let mut node_db = self.data_fetcher(None, &root, true, &look)?;
        for node in &mut self.nodes {
            if !node.use_fetched_label {
                continue;
            }
            let fetched = node_db.remove(node.node.id.as_str()).expect("fetched state");
            match fetched.description {
                Description::One(label) => node.node.label = label,
                Description::Many(lines) => {
                    if node.node.is_group && lines.len() > 1 {
                        return Err(format!(
                            "Group nodes can only have label. Remove the additional description for node [{}]",
                            node.node.id
                        ));
                    }
                    let mut lines = lines.into_iter();
                    node.node.label = lines.next().unwrap_or_default();
                    node.node.description = Some(lines.collect());
                }
            }
        }
        // The root document (`getRootDocV2()`), kept for its direction.
        self.root_doc = root.doc.take().map(Doc::into_inner).unwrap_or_default();
        Ok(())
    }

    fn add_state(&mut self, id: &str, kind: &str, description: Option<Description>, note: Option<Note>, classes: Option<&[String]>) -> Res<()> {
        let id = trim(id).to_owned();
        match self.state_index.get(&id) {
            None => {
                self.state_index.insert(id.clone(), self.states.len());
                self.states.push(DbState {
                    kind: kind.to_owned(),
                    note: None,
                    ..DbState::default()
                });
            }
            Some(&i) => {
                let state = &mut self.states[i];
                if state.kind.is_empty() {
                    state.kind = kind.to_owned();
                }
            }
        }
        if let Some(description) = description {
            let list = match description {
                Description::One(d) if d.is_empty() => vec![],
                Description::One(d) => vec![d],
                Description::Many(l) => l,
            };
            for d in list {
                self.add_description(&id, trim(&d))?;
            }
        }
        if let Some(mut note) = note {
            note.text = self.sanitize(&note.text)?;
            self.state_mut(&id).ok_or("State not found")?.note = Some(note);
        }
        if let Some(classes) = classes {
            for c in classes {
                self.set_css_class(&id, trim(c))?;
            }
        }
        Ok(())
    }

    fn add_description(&mut self, id: &str, description: &str) -> Res<()> {
        // `descr.replace(':', '').trim()` for a leading colon.
        let d = if description.starts_with(':') {
            trim(&description.replacen(':', "", 1)).to_owned()
        } else {
            description.to_owned()
        };
        let d = self.sanitize(&d)?;
        if let Some(state) = self.state_mut(id) {
            state.descriptions.push(d);
        }
        Ok(())
    }

    fn add_relation(&mut self, item1: &StateStmt, item2: &StateStmt, title: Option<&str>) -> Res<()> {
        let start_id = |db: &mut Self, id: &str| {
            if id == "[*]" {
                db.start_end_count += 1;
                format!("start{}", db.start_end_count)
            } else {
                id.to_owned()
            }
        };
        let kind = |id: &str, kind: &Option<String>| {
            if id == "[*]" {
                "start".to_owned()
            } else {
                kind.clone().unwrap_or_else(|| "default".into())
            }
        };
        let id1 = start_id(self, trim(&item1.id));
        let type1 = kind(trim(&item1.id), &item1.kind);
        let id2 = start_id(self, trim(&item2.id));
        let type2 = kind(trim(&item2.id), &item2.kind);
        for (id, kind, item) in [(&id1, &type1, item1), (&id2, &type2, item2)] {
            self.add_state(id, kind, item.description.clone(), item.note.clone(), item.classes.as_deref())?;
        }
        // The relation itself only feeds `getRelations()`.
        let _ = title.map(|t| self.sanitize(t)).transpose()?;
        Ok(())
    }

    /// `addStyleClass(id, styleAttributes)`.
    fn add_style_class(&mut self, id: &str, attributes: &str) {
        let i = match self.classes.iter().position(|c| c.id == id) {
            Some(i) => i,
            None => {
                self.classes.push(StyleClass {
                    id: id.to_owned(),
                    ..StyleClass::default()
                });
                self.classes.len() - 1
            }
        };
        if attributes.is_empty() {
            return;
        }
        let class = &mut self.classes[i];
        // Mermaid 13 joins the pieces of a value the split cut (D706).
        for attribute in crate::theme::classes::join_valid_style(attributes.split(','), &format!("class {id}")) {
            // `attrib.replace(/([^;]*);/, '$1').trim()`.
            let fixed = match attribute.find(';') {
                Some(at) => format!("{}{}", &attribute[..at], &attribute[at + 1..]),
                None => attribute.to_owned(),
            };
            let fixed = trim(&fixed).to_owned();
            if attribute.contains("color") {
                let style = fixed.replacen("fill", "bgFill", 1).replacen("color", "fill", 1);
                class.text_styles.push(style);
            }
            class.styles.push(fixed);
        }
    }

    /// `handleStyleDef(item)`.
    fn handle_style_def(&mut self, ids: &str, style_class: &str) -> Res<()> {
        let styles: Vec<String> = crate::theme::classes::join_valid_style(style_class.split(','), &format!("style {}", trim(ids)))
            .iter()
            .map(|s| trim(&s.replace(';', "")).to_owned())
            .collect();
        for id in trim(ids).split(',') {
            if self.state(id).is_none() {
                self.add_state(trim(id), "default", None, None, None)?;
            }
            let key = if self.state(id).is_some() { id.to_owned() } else { trim(id).to_owned() };
            if let Some(state) = self.state_mut(&key) {
                state.styles = styles.clone();
            }
        }
        Ok(())
    }

    /// `setCssClass(itemIds, cssClassName)`.
    fn set_css_class(&mut self, ids: &str, class: &str) -> Res<()> {
        for id in ids.split(',') {
            if self.state(id).is_none() {
                self.add_state(trim(id), "default", None, None, None)?;
            }
            let key = if self.state(id).is_some() { id.to_owned() } else { trim(id).to_owned() };
            if let Some(state) = self.state_mut(&key) {
                state.classes.push(class.to_owned());
            }
        }
        Ok(())
    }

    /// `getData().direction`: `getDir(getRootDocV2())`, the root document's
    /// last direction statement.
    pub(crate) fn direction(&self) -> String {
        doc_dir(Some(&self.root_doc))
    }
}

/// `getDir(parsedItem)`: the last direction statement of a document.
fn doc_dir(doc: Option<&[Stmt]>) -> String {
    let mut dir = "TB".to_owned();
    for s in doc.into_iter().flatten() {
        if let Stmt::Dir(d) = s {
            dir = d.clone();
        }
    }
    dir
}

/// Preprocesses `source` and parses it into a state database; failures
/// carry their source line and column.
#[cfg(test)]
pub(crate) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> anyhow::Result<StateDb<'c>> {
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    StateDb::from_input(&input, code.title.as_deref(), Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))
}

/// [`parse_db_with`] with `source` preprocessed here (tests; a render
/// passes its own preprocessing).
#[cfg(test)]
pub(crate) fn parse_db<'c>(source: &str, cfg: &'c Value) -> anyhow::Result<StateDb<'c>> {
    let code = crate::config::preprocess_diagram(source).map_err(anyhow::Error::msg)?;
    parse_db_with(&code, cfg)
}

#[cfg(test)]
impl<'c> StateDb<'c> {
    /// The unit tests inspect the statement tree the
    /// parser built, as Mermaid's objects.
    pub(super) fn oracle_view(&self) -> Value {
        use serde_json::json;
        fn state(s: &StateStmt) -> Value {
            let mut v = json!({"stmt": "state", "id": s.id});
            if let Some(k) = &s.kind {
                v["type"] = json!(k);
            }
            match &s.description {
                Some(Description::One(d)) => v["description"] = json!(d),
                Some(Description::Many(d)) => v["description"] = json!(d),
                None => {}
            }
            if let Some(doc) = &s.doc {
                v["doc"] = json!(doc.iter().map(stmt).collect::<Vec<_>>());
            }
            if let Some(n) = &s.note {
                v["note"] = json!({"position": n.position, "text": n.text});
            }
            if let Some(start) = s.start {
                v["start"] = json!(start);
            }
            if let Some(c) = &s.classes {
                v["classes"] = json!(c);
            }
            v
        }
        fn stmt(s: &Stmt) -> Value {
            match s {
                Stmt::State(s) => state(s),
                Stmt::Click(l) => {
                    json!({"stmt": "click", "id": l.state, "url": l.url, "tooltip": l.tooltip})
                }
                Stmt::Relation { state1, state2, description } => {
                    let mut v = json!({"stmt": "relation", "state1": state(state1),
                        "state2": state(state2)});
                    if let Some(d) = description {
                        v["description"] = json!(d);
                    }
                    v
                }
                Stmt::ClassDef { id, classes } => {
                    json!({"stmt": "classDef", "id": id, "classes": classes})
                }
                Stmt::Style { id, style_class } => {
                    json!({"stmt": "style", "id": id, "styleClass": style_class})
                }
                Stmt::ApplyClass { id, style_class } => {
                    json!({"stmt": "applyClass", "id": id, "styleClass": style_class})
                }
                Stmt::Dir(d) => json!({"stmt": "dir", "value": d}),
                Stmt::Other(s) => json!(s),
            }
        }
        json!({
            "title": self.diagram_title,
            "accTitle": self.acc_title,
            "accDescription": self.acc_description,
            "rootDoc": self.parsed.iter().map(stmt).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;

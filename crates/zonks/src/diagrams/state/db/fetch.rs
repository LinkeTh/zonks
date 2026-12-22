//! `dataFetcher` (`dataFetcher.ts`): the layout nodes and edges of the
//! translated documents, and `getData()`.
use super::{Description, FetchedNode, NodeData, Note, Res, StateDb, StateStmt, Stmt, doc_dir};
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode, would_create_containment_cycle};
use serde_json::Value;
use std::collections::{HashMap, hash_map::Entry};

impl StateDb<'_> {
    /// The class definitions `getClasses()` returns.
    pub(crate) fn class_defs(&self) -> Vec<crate::theme::classes::ClassDef> {
        self.classes
            .iter()
            .map(|c| crate::theme::classes::ClassDef {
                id: c.id.clone(),
                styles: c.styles.clone(),
                text_styles: c.text_styles.clone(),
                comma_split: true,
            })
            .collect()
    }

    /// `colorSlotFor(shape, itemId, parent, userStyled)`.
    fn color_slot(&mut self, shape: &str, item: &str, parent: Option<&str>, styled: bool) -> Option<usize> {
        if shape == "divider"
            && let Some(p) = parent
            && let Some(&inherited) = self.container_color.get(p)
        {
            self.container_color.insert(item.to_owned(), inherited);
            return inherited;
        }
        let slot = self.next_color_index;
        self.next_color_index += 1;
        let effective = if styled { None } else { Some(slot) };
        self.container_color.insert(item.to_owned(), effective);
        effective
    }

    fn insert_or_update(&mut self, mut data: NodeData) {
        if data.node.id.is_empty() || data.node.id == "</join></fork>" || data.node.id == "</choice>" {
            return;
        }
        if !data.node.css_classes.is_empty() {
            for class in data.node.css_classes.split(' ') {
                if let Some(def) = self.classes.iter().find(|c| c.id == class) {
                    data.node.css_compiled_styles.extend(def.styles.iter().cloned());
                }
            }
        }
        match self.node_index.get(&data.node.id) {
            // `Object.assign(existing, nodeData)`: a `parentId` the new
            // data lacks stays.
            Some(&i) => {
                let existing = &mut self.nodes[i];
                if data.node.parent_id.is_none() {
                    data.node.parent_id = existing.node.parent_id.take();
                }
                // Diagnostics name the first statement.
                data.at = match (existing.at, data.at) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                *existing = data;
            }
            None => {
                self.node_index.insert(data.node.id.clone(), self.nodes.len());
                self.nodes.push(data);
            }
        }
    }

    fn state_dom_id(id: &str, counter: usize, kind: &str) -> String {
        let kind = if kind.is_empty() { String::new() } else { format!("----{kind}") };
        format!("state-{id}{kind}-{counter}")
    }

    /// `dataFetcher(parent, parsedItem, …)` with its recursion through
    /// `setupDoc` on an explicit stack of visits, in Mermaid's order, so
    /// nesting depth is not bounded by the call stack.
    pub(super) fn data_fetcher<'s>(
        &mut self,
        parent: Option<&'s StateStmt>,
        item: &'s StateStmt,
        alt: bool,
        look: &Option<Value>,
    ) -> Res<HashMap<&'s str, FetchedNode>> {
        let mut node_db = HashMap::new();
        let mut visits = vec![Visit::State { parent, item, alt }];
        while let Some(visit) = visits.pop() {
            match visit {
                Visit::State { parent, item, alt } => {
                    self.fetch_one(parent, item, alt, look, &mut node_db)?;
                    if let Some(doc) = &item.doc {
                        // `setupDoc(item, doc, !alt)`: its statements in order,
                        // each state's own document before the next.
                        Self::setup_doc(&mut visits, item, doc, !alt);
                    }
                }
                Visit::Transition { state1, state2, description } => self.transition(state1, state2, description, look)?,
            }
        }
        Ok(node_db)
    }

    /// `dataFetcher`'s own work for `item`: its node (and note).
    fn fetch_one<'s>(
        &mut self,
        parent: Option<&'s StateStmt>,
        item: &'s StateStmt,
        alt: bool,
        look: &Option<Value>,
        node_db: &mut HashMap<&'s str, FetchedNode>,
    ) -> Res<()> {
        let id = item.id.as_str();
        if id != "root" {
            let fetched = self.fetch_node(parent, item, alt, node_db)?;
            let count = self.graph_item_count;
            let mut data = Self::node_data(id, fetched, parent, look, count);
            data.node.label_type = crate::config::label_type(crate::config::markdown_always_on(&self.config, "state"));
            data.at = item.at;
            // Mermaid 12.4.1: a parent that is the state itself or one of its
            // descendants is dropped (an existing `parentId` then stays).
            if let Some(p) = data.node.parent_id.as_deref()
                && would_create_containment_cycle(id, p, |n| self.node_index.get(n).and_then(|&i| self.nodes[i].node.parent_id.as_deref()))
            {
                data.node.parent_id = None;
            }
            match &item.note {
                Some(note) => self.insert_with_note(id, note, fetched, data, look, count),
                None => self.insert_or_update(data),
            }
        }
        Ok(())
    }

    /// The `nodeDb` entry of `item` after this visit: created on the first
    /// visit, then its description, shape, group and colour updated.
    fn fetch_node<'a, 's>(
        &mut self,
        parent: Option<&'s StateStmt>,
        item: &'s StateStmt,
        alt: bool,
        node_db: &'a mut HashMap<&'s str, FetchedNode>,
    ) -> Res<&'a FetchedNode> {
        let id = item.id.as_str();
        let state = self.state(id);
        let styled =
            state.is_some_and(|s| s.classes.iter().any(|class| !class.trim_matches(crate::parse::js_space).is_empty()) || !s.styles.is_empty());
        let fetched = match node_db.entry(id) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => {
                let shape = item.kind.as_deref().filter(|k| *k != "default").unwrap_or(match item.start {
                    Some(true) => "stateStart",
                    Some(false) => "stateEnd",
                    None => "rect",
                });
                let class_str = state.map_or_else(String::new, |s| s.classes.join(" "));
                e.insert(FetchedNode {
                    shape: shape.to_owned(),
                    description: Description::One(self.sanitize(id)?),
                    changing_lines: vec![],
                    css_classes: format!("{class_str} statediagram-state"),
                    css_styles: state.map_or_else(Vec::new, |s| s.styles.clone()),
                    is_group: false,
                    dir: None,
                    color_index: None,
                })
            }
        };
        if let Some(d) = item.description.as_ref().filter(|d| match d {
            Description::One(s) => !s.is_empty(),
            Description::Many(_) => true,
        }) {
            self.add_fetched_description(fetched, d, id)?;
        }
        let length = match &fetched.description {
            Description::One(s) => s.encode_utf16().take(2).count(),
            Description::Many(l) => l.len(),
        };
        if length == 1 && fetched.shape == "rectWithTitle" {
            fetched.shape = if fetched.is_group { "roundedWithTitle".into() } else { "rect".into() };
        }
        if !fetched.is_group && item.doc.is_some() {
            fetched.is_group = true;
            fetched.dir = Some(doc_dir(item.doc.as_deref()));
            fetched.shape = if item.kind.as_deref() == Some("divider") {
                "divider".into()
            } else {
                "roundedWithTitle".into()
            };
            fetched.color_index = self.color_slot(&fetched.shape, id, parent.map(|p| p.id.as_str()), styled);
            fetched.css_classes = format!(
                "{} statediagram-cluster {}",
                fetched.css_classes,
                if alt { "statediagram-cluster-alt" } else { "" }
            );
        }
        Ok(fetched)
    }

    /// Appends the non-empty description `d` to the node's description
    /// (a title and its lines), sanitized.
    fn add_fetched_description(&self, fetched: &mut FetchedNode, d: &Description, id: &str) -> Res<()> {
        let new = match d {
            Description::One(text) => std::slice::from_ref(text),
            Description::Many(lines) => lines.as_slice(),
        };
        if let Description::One(old) = &mut fetched.description {
            if old.is_empty() {
                fetched.shape = "rect".into();
                if let Description::One(text) = d {
                    *old = self.sanitize(text)?;
                    return Ok(());
                }
            } else {
                fetched.shape = "rectWithTitle".into();
            }
            let mut lines = Vec::new();
            if !old.is_empty() && old != id {
                fetched.changing_lines.push(0);
                lines.push(std::mem::take(old));
            }
            fetched.description = Description::Many(lines);
        } else {
            fetched.shape = "rectWithTitle".into();
        }
        let Description::Many(lines) = &mut fetched.description else {
            unreachable!()
        };
        // Mermaid sanitizes the accumulated array on each append. Once a
        // line survives a pass byte for byte, later passes leave it alone.
        let mut pending = 0;
        for j in 0..fetched.changing_lines.len() {
            let i = fetched.changing_lines[j];
            let clean = self.sanitize(&lines[i])?;
            if clean != lines[i] {
                lines[i] = clean;
                fetched.changing_lines[pending] = i;
                pending += 1;
            }
        }
        fetched.changing_lines.truncate(pending);
        for text in new {
            let clean = self.sanitize(text)?;
            if &clean != text {
                fetched.changing_lines.push(lines.len());
            }
            lines.push(clean);
        }
        Ok(())
    }

    /// The layout node of a fetched state (`count` is `graphItemCount`).
    fn node_data(id: &str, fetched: &FetchedNode, parent: Option<&StateStmt>, look: &Option<Value>, count: usize) -> NodeData {
        let mut node = LayoutNode {
            id: id.to_owned(),
            label_type: "markdown".into(),
            css_classes: fetched.css_classes.clone(),
            css_styles: Some(fetched.css_styles.clone()),
            dir: fetched.dir.clone(),
            dom_id: Some(Self::state_dom_id(id, count, "")),
            is_group: fetched.is_group,
            color_index: fetched.color_index,
            padding: Value::from(8),
            rx: Some(10.0),
            ry: Some(10.0),
            look: look.clone(),
            shape: fetched.shape.clone(),
            center_label: true,
            ..LayoutNode::default()
        };
        if let Some(p) = parent.filter(|p| p.id != "root") {
            node.parent_id = Some(p.id.clone());
        }
        NodeData {
            node,
            use_fetched_label: fetched.shape != "divider",
            at: None,
            kind: fetched.is_group.then(|| "group".to_owned()),
        }
    }

    /// Inserts a state with a note: the note group, the note, the state
    /// and the dashed edge between note and state.
    fn insert_with_note(&mut self, id: &str, note: &Note, fetched: &FetchedNode, data: NodeData, look: &Option<Value>, count: usize) {
        let note_id = format!("{id}----note-{count}");
        let parent_id = format!("{id}----parent");
        let padding = self.config.pointer("/flowchart/padding").cloned().unwrap_or(Value::Null);
        let group = NodeData {
            node: LayoutNode {
                id: parent_id.clone(),
                label: note.text.clone(),
                css_classes: fetched.css_classes.clone(),
                css_styles: Some(vec![]),
                dom_id: Some(Self::state_dom_id(id, count, "parent")),
                is_group: true,
                padding: Value::from(16),
                look: look.clone(),
                shape: "noteGroup".into(),
                position: note.position.clone(),
                ..LayoutNode::default()
            },
            use_fetched_label: false,
            at: data.at,
            kind: Some("group".into()),
        };
        let note_node = NodeData {
            node: LayoutNode {
                id: note_id.clone(),
                label: note.text.clone(),
                label_type: crate::config::label_type(crate::config::markdown_always_on(&self.config, "state")),
                css_classes: "statediagram-note".into(),
                css_styles: Some(vec![]),
                dom_id: Some(Self::state_dom_id(id, count, "note")),
                is_group: false,
                padding,
                look: look.clone(),
                shape: "note".into(),
                position: note.position.clone(),
                parent_id: Some(parent_id.clone()),
                ..LayoutNode::default()
            },
            use_fetched_label: false,
            at: data.at,
            kind: Some("node".into()),
        };
        self.graph_item_count += 1;
        let at = data.at;
        self.insert_or_update(group);
        self.insert_or_update(note_node);
        self.insert_or_update(data);
        let (from, to) = if note.position.as_deref() == Some("left of") {
            (note_id, id.to_owned())
        } else {
            (id.to_owned(), note_id)
        };
        self.edges.push(LayoutEdge {
            id: format!("{from}-{to}"),
            start: from,
            end: to,
            arrow_type_end: String::new(),
            arrowhead: Some("none".into()),
            style: vec!["fill:none".into()],
            label_style: Some(vec![String::new()]),
            classes: "transition note-edge".into(),
            pattern: Some("dashed".into()),
            label_type: crate::config::label_type(crate::config::markdown_always_on(&self.config, "state")),
            thickness: Some("normal".into()),
            look: look.clone(),
            label_undefined: true,
            ..LayoutEdge::default()
        });
        self.edge_at.push(at);
    }

    /// `setupDoc(parent, doc, …)`: queues the visits of `doc`'s statements
    /// on `visits` (a stack, so in reverse) to run in order: a state, or a
    /// transition's two states and then its edge.
    fn setup_doc<'s>(visits: &mut Vec<Visit<'s>>, parent: &'s StateStmt, doc: &'s [Stmt], alt: bool) {
        for item in doc.iter().rev() {
            match item {
                Stmt::State(s) => visits.push(Visit::State {
                    parent: Some(parent),
                    item: s,
                    alt,
                }),
                Stmt::Relation { state1, state2, description } => {
                    visits.push(Visit::Transition {
                        state1,
                        state2,
                        description: description.as_deref(),
                    });
                    for state in [state2, state1] {
                        visits.push(Visit::State {
                            parent: Some(parent),
                            item: state,
                            alt,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// A transition's edge, after both its states were visited.
    fn transition(&mut self, state1: &StateStmt, state2: &StateStmt, description: Option<&str>, look: &Option<Value>) -> Res<()> {
        let label = self.sanitize(description.unwrap_or(""))?;
        self.edges.push(LayoutEdge {
            id: format!("edge{}", self.graph_item_count),
            start: state1.id.clone(),
            end: state2.id.clone(),
            arrowhead: Some("normal".into()),
            arrow_type_end: "arrow_barb_neo".into(),
            style: vec!["fill:none".into()],
            label_style: Some(vec![String::new()]),
            label,
            label_type: crate::config::label_type(crate::config::markdown_always_on(&self.config, "state")),
            thickness: Some("normal".into()),
            classes: "transition".into(),
            look: look.clone(),
            ..LayoutEdge::default()
        });
        self.edge_at.push(state1.at);
        self.graph_item_count += 1;
        Ok(())
    }

    /// The parser input offset where the layout element `id` of `kind` is
    /// declared: a state, note or composite state by its first statement, a
    /// transition or note edge by its statement.
    pub(crate) fn declared_at(&self, kind: crate::diagnostics::Element, id: &str) -> Option<usize> {
        match kind {
            crate::diagnostics::Element::Edge => {
                let i = self.edges.iter().position(|e| e.id == id)?;
                *self.edge_at.get(i)?
            }
            _ => self.nodes[*self.node_index.get(id)?].at,
        }
    }

    /// `getData()` (nodes and edges) and its direction.
    pub(crate) fn data(&mut self) -> Res<LayoutData> {
        let state = self.config.get("state");
        let wrapping = state.and_then(|s| s.get("wrappingWidth")).cloned();
        let min = state.and_then(|s| s.get("minNodeWidth")).cloned();
        let mut nodes = vec![];
        for n in &self.nodes {
            let mut node = n.node.clone();
            node.wrapping_width = wrapping.clone().filter(|v| !v.is_null());
            if !node.is_group {
                node.min_width = min.clone().filter(|v| !v.is_null());
            }
            nodes.push(node);
        }
        Ok(LayoutData {
            nodes,
            edges: self.edges.clone(),
        })
    }

    /// The `type` each node was given (`group`, `node` or none), for tests.
    #[cfg(test)]
    pub(crate) fn kinds(&self) -> Vec<Option<String>> {
        self.nodes.iter().map(|n| n.kind.clone()).collect()
    }
}

/// One step of `dataFetcher`'s walk: a state's visit (its node, then its
/// document's statements), or a transition's edge after its states.
enum Visit<'s> {
    State {
        parent: Option<&'s StateStmt>,
        item: &'s StateStmt,
        alt: bool,
    },
    Transition {
        state1: &'s StateStmt,
        state2: &'s StateStmt,
        description: Option<&'s str>,
    },
}

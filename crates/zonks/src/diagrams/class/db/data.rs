//! `getData()`: the layout nodes and edges of the class diagram.
use super::{ClassDb, Note, Relation, Res};
use crate::diagnostics::Element;
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// The `default` theme's `noteBkgColor` (`theme-default.js`).
const DEFAULT_NOTE_BKG: &str = "#fff5ad";
/// The `default` theme's `noteBorderColor` (its `border2`).
const DEFAULT_NOTE_BORDER: &str = "#aaaa33";

impl ClassDb<'_> {
    /// `getClasses()` as the stylesheet reads it (the class nodes): the
    /// classes with styles, which are the ones `createCssStyles` turns into
    /// rules.
    pub(crate) fn class_defs(&self) -> Vec<crate::theme::classes::ClassDef> {
        self.classes
            .iter()
            .filter(|c| !c.body.styles.is_empty())
            .map(|c| crate::theme::classes::ClassDef {
                id: c.id.clone(),
                styles: c.body.styles.clone(),
                text_styles: vec![],
                comma_split: true,
            })
            .collect()
    }

    /// The nearest explicit namespace at or above `id`
    /// (`resolveExplicitAncestor`).
    fn explicit_ancestor(&self, id: Option<&str>) -> Option<String> {
        let mut current = id.map(str::to_owned);
        while let Some(c) = current {
            let ns = &self.namespaces[*self.namespace_index.get(&c)?];
            if ns.explicit {
                return Some(c);
            }
            current = ns.parent.clone();
        }
        None
    }

    /// `getNamespaceLayoutIds` (Mermaid 12.4.1): the layout id of each
    /// namespace whose id a class, note or interface also has,
    /// `<id>-namespace` or the first free `<id>-namespace-<n>`.
    fn namespace_layout_ids(&self) -> HashMap<String, String> {
        let interfaces: HashSet<String> = (0..self.interfaces.len()).map(|i| format!("interface{i}")).collect();
        let notes: HashSet<&str> = self.notes.iter().map(|n| n.id.as_str()).collect();
        let clashes = |id: &str| self.class_index.contains_key(id) || notes.contains(id) || interfaces.contains(id);
        let mut assigned: HashSet<String> = HashSet::new();
        let mut ids = HashMap::new();
        for ns in self.namespaces.iter().filter(|ns| clashes(&ns.id)) {
            let taken = |id: &str| clashes(id) || self.namespace_index.contains_key(id) || assigned.contains(id);
            let mut layout_id = format!("{}-namespace", ns.id);
            for n in 1.. {
                if !taken(&layout_id) {
                    break;
                }
                layout_id = format!("{}-namespace-{n}", ns.id);
            }
            assigned.insert(layout_id.clone());
            ids.insert(ns.id.clone(), layout_id);
        }
        ids
    }

    /// `class.padding`, or `default` when unset.
    fn class_padding(&self, default: i64) -> Value {
        self.config
            .get("class")
            .and_then(|c| c.get("padding"))
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or(Value::from(default))
    }

    /// The parser input offset where the layout element `id` of `kind` is
    /// declared: a class, note or interface node, a namespace, or a
    /// relation or note edge. Only failures look it up, so the ids are
    /// matched here rather than recorded per element.
    pub(crate) fn declared_at(&self, kind: Element, id: &str) -> Option<usize> {
        let note = |id: &str| self.notes.iter().find(|n| n.id == id).map(|n| n.at);
        // An interface node is declared by its relation.
        let relation = |id: &str| self.relations.iter().find(|r| r.id1 == id || r.id2 == id).map(|r| r.at);
        match kind {
            Element::Node => self.declared.get(id).copied().or_else(|| note(id)).or_else(|| relation(id)),
            Element::Subgraph => {
                let group_ids = self.namespace_layout_ids();
                self.namespaces
                    .iter()
                    .find(|ns| group_ids.get(&ns.id).unwrap_or(&ns.id) == id)
                    .map(|ns| ns.at)
            }
            Element::Edge => self
                .relations
                .iter()
                .enumerate()
                .find(|(n, r)| relation_edge_id(r, n + 1) == id)
                .map(|(_, r)| r.at)
                .or_else(|| {
                    let index: usize = id.strip_prefix("edgeNote")?.parse().ok()?;
                    self.notes.iter().find(|n| n.index == index).map(|n| n.at)
                }),
        }
    }

    /// `getData()` (nodes and edges).
    pub(crate) fn data(&self) -> Res<LayoutData> {
        let class_conf = self.config.get("class");
        // `config.class?.hierarchicalNamespaces ?? true`.
        let hierarchical = class_conf
            .and_then(|c| c.get("hierarchicalNamespaces"))
            .filter(|v| !v.is_null())
            .is_none_or(crate::config::js::truthy);
        let look = self.config.get("look").filter(|v| !v.is_null()).cloned();
        let group_ids = self.namespace_layout_ids();
        let group_id_of = |id: Option<String>| id.map(|id| group_ids.get(&id).cloned().unwrap_or(id));
        let mut nodes = vec![];
        for ns in &self.namespaces {
            if !hierarchical && !ns.explicit {
                continue;
            }
            nodes.push(LayoutNode {
                id: group_ids.get(&ns.id).unwrap_or(&ns.id).clone(),
                label: if hierarchical { ns.label.clone() } else { ns.id.clone() },
                is_group: true,
                // Mermaid's `cssClasses` is undefined (`cluster undefined`);
                // zonks writes no class for it.
                css_classes: String::new(),
                padding: self.class_padding(16),
                shape: "rect".into(),
                css_styles: Some(vec![]),
                look: look.clone(),
                parent_id: if hierarchical { group_id_of(ns.parent.clone()) } else { None },
                ..LayoutNode::default()
            });
        }
        for (color, class) in self.classes.iter().enumerate() {
            let parent_id = group_id_of(if hierarchical {
                class.body.parent.clone()
            } else {
                self.explicit_ancestor(class.body.parent.as_deref())
            });
            nodes.push(LayoutNode {
                id: class.id.clone(),
                label: class.label.clone(),
                css_classes: class.css_classes.clone(),
                dom_id: Some(class.dom_id.clone()),
                link: class.link.clone(),
                link_target: class.link_target.clone(),
                tooltip: class.tooltip.clone(),
                is_group: false,
                shape: "classBox".into(),
                padding: Value::Null,
                parent_id,
                look: look.clone(),
                color_index: Some(color),
                class_box: Some(class.body.clone()),
                ..LayoutNode::default()
            });
        }
        let mut edges = vec![];
        for note in &self.notes {
            let parent_id = group_id_of(if hierarchical {
                note.parent.clone()
            } else {
                self.explicit_ancestor(note.parent.as_deref())
            });
            nodes.push(self.note_node(note, parent_id, &look));
            if let Some(edge) = self.note_edge(note, &look) {
                edges.push(edge);
            }
        }
        for (i, (label, _)) in self.interfaces.iter().enumerate() {
            nodes.push(LayoutNode {
                id: format!("interface{i}"),
                label: label.clone(),
                is_group: false,
                shape: "rect".into(),
                // Mermaid: `node undefined`.
                css_classes: String::new(),
                css_styles: Some(vec!["opacity: 0;".into()]),
                look: look.clone(),
                padding: Value::Null,
                ..LayoutNode::default()
            });
        }
        for (n, relation) in self.relations.iter().enumerate() {
            let mut edge = relation_edge(relation, n + 1, &look);
            edge.label_type = crate::config::label_type(crate::config::markdown_always_on(&self.config, "class"));
            edges.push(edge);
        }
        Ok(LayoutData { nodes, edges })
    }

    /// A note's node, coloured from the theme's note variables. A colour the
    /// theme leaves unset falls back to the `default` theme's value
    /// (Mermaid writes `undefined` into the style).
    fn note_node(&self, note: &Note, parent_id: Option<String>, look: &Option<Value>) -> LayoutNode {
        let theme = self.config.get("themeVariables");
        let theme_value = |key: &str, fallback: &str| match theme.and_then(|t| t.get(key)) {
            Some(Value::String(s)) => s.clone(),
            Some(v) if !v.is_null() => v.to_string(),
            _ => fallback.into(),
        };
        LayoutNode {
            id: note.id.clone(),
            label: note.text.clone(),
            is_group: false,
            shape: "note".into(),
            // Mermaid: `node undefined`.
            css_classes: String::new(),
            padding: self.class_padding(6),
            css_styles: Some(vec![
                "text-align: left".into(),
                "white-space: nowrap".into(),
                format!("fill: {}", theme_value("noteBkgColor", DEFAULT_NOTE_BKG)),
                format!("stroke: {}", theme_value("noteBorderColor", DEFAULT_NOTE_BORDER)),
            ]),
            look: look.clone(),
            parent_id,
            label_type: crate::config::label_type(crate::config::markdown_always_on(&self.config, "class")),
            ..LayoutNode::default()
        }
    }

    /// The dotted edge from a note to its class, when it has one.
    fn note_edge(&self, note: &Note, look: &Option<Value>) -> Option<LayoutEdge> {
        let class_id = note
            .class
            .as_ref()
            .and_then(|c| self.class_index.get(c))
            .map(|&i| self.classes[i].id.clone())
            .filter(|id| !id.is_empty())?;
        Some(LayoutEdge {
            id: format!("edgeNote{}", note.index),
            start: note.id.clone(),
            end: class_id,
            kind: "normal".into(),
            thickness: Some("normal".into()),
            classes: "relation".into(),
            arrow_type_start: "none".into(),
            arrow_type_end: "none".into(),
            label_style: Some(vec![String::new()]),
            style: vec!["fill: none".into()],
            pattern: Some("dotted".into()),
            look: look.clone(),
            label_undefined: true,
            ..LayoutEdge::default()
        })
    }
}

/// The edge id of the `count`th relation (1-based).
fn relation_edge_id(relation: &Relation, count: usize) -> String {
    format!("id_{}_{}_{count}", relation.id1, relation.id2)
}

/// The edge of the `count`th relation (1-based).
fn relation_edge(relation: &Relation, count: usize, look: &Option<Value>) -> LayoutEdge {
    let terminal = |t: &str| {
        if t == "none" { String::new() } else { t.to_owned() }
    };
    LayoutEdge {
        id: relation_edge_id(relation, count),
        start: relation.id1.clone(),
        end: relation.id2.clone(),
        kind: "normal".into(),
        label: relation.title.clone().unwrap_or_default(),
        label_undefined: relation.title.is_none(),
        label_type: "markdown".into(),
        thickness: Some("normal".into()),
        classes: "relation".into(),
        arrow_type_start: relation.type1.marker().into(),
        arrow_type_end: relation.type2.marker().into(),
        start_label_right: terminal(&relation.relation_title1),
        end_label_left: terminal(&relation.relation_title2),
        label_style: Some(vec!["display: inline-block".into()]),
        // `style: classRelation.style || ''`, which `insertEdge`
        // wraps as `['']`.
        style: vec![String::new()],
        pattern: Some(if relation.line_type == 1 { "dashed" } else { "solid" }.into()),
        look: look.clone(),
        ..LayoutEdge::default()
    }
}

//! Mermaid's `ErDB` (`erDb.ts`): entities, attributes, relationships,
//! subgraphs, classes and styles, and `getData()`, the layout data the
//! shared renderer draws (`erRenderer-unified`).
use crate::diagrams::graph::data::{ErAttribute, ErBox, LayoutData, LayoutEdge, LayoutNode, would_create_containment_cycle};
use crate::parse::js_space;
use crate::text::sanitize::sanitize_text;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;

type Res<T> = Result<T, String>;

/// A value a document concatenates: an entity name or a direction
/// statement (`addSubGraph`'s `uniq` keeps names, reads the last
/// direction).
#[derive(Clone, Debug)]
pub(super) enum Item {
    Name(String),
    Dir(String),
}

/// An entity attribute (`Attribute`); `keys` and `comment` are filled by
/// `addAttributes`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Attribute {
    pub(crate) kind: String,
    pub(crate) name: String,
    pub(crate) keys: Option<Vec<String>>,
    pub(crate) comment: Option<String>,
}

/// `RelSpec`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RelSpec {
    pub(crate) card_a: String,
    pub(crate) card_b: String,
    pub(crate) rel_type: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Entity {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) attributes: Vec<Attribute>,
    pub(crate) alias: String,
    pub(crate) css_classes: String,
    pub(crate) css_styles: Vec<String>,
    /// The parser input offset of the statement that first named it
    /// (diagnostics).
    pub(crate) at: usize,
}

#[derive(Clone, Debug)]
struct Relationship {
    entity_a: String,
    role_a: String,
    entity_b: String,
    spec: RelSpec,
    /// The parser input offset of the relationship statement (diagnostics).
    at: usize,
}

#[derive(Clone, Debug, Default)]
struct EntityClass {
    styles: Vec<String>,
    text_styles: Vec<String>,
}

#[derive(Clone, Debug)]
struct SubGraph {
    id: String,
    nodes: Vec<String>,
    title: String,
    classes: Vec<String>,
    css_styles: Vec<String>,
    dir: Option<String>,
    label_type: String,
    /// The parser input offset of the subgraph statement (diagnostics).
    at: usize,
}

pub(crate) struct ErDb<'c> {
    config: Cow<'c, Value>,
    /// The parser input offset of the statement being reduced.
    pub(super) offset: usize,
    entities: Vec<(String, Entity)>,
    entity_index: HashMap<String, usize>,
    relationships: Vec<Relationship>,
    classes: Vec<(String, EntityClass)>,
    pub(super) subgraph_depth: usize,
    sub_graphs: Vec<SubGraph>,
    sub_count: usize,
    pub(super) direction: String,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    pub(crate) diagram_title: String,
}

impl<'c> ErDb<'c> {
    pub(crate) fn new(config: Cow<'c, Value>) -> Self {
        Self {
            config,
            offset: 0,
            entities: vec![],
            entity_index: HashMap::new(),
            relationships: vec![],
            classes: vec![],
            subgraph_depth: 0,
            sub_graphs: vec![],
            sub_count: 0,
            direction: "TB".into(),
            acc_title: String::new(),
            acc_description: String::new(),
            diagram_title: String::new(),
        }
    }

    /// `Diagram.fromText` for an ER diagram.
    pub(crate) fn from_input(input: &str, title: Option<&str>, config: Cow<'c, Value>) -> Result<Self, crate::diagnostics::ParseFailure> {
        let mut db = Self::new(config);
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            db.diagram_title = db.sanitize(title)?;
        }
        super::parser::parse(input, &mut db)?;
        Ok(db)
    }

    fn sanitize(&self, text: &str) -> Res<String> {
        sanitize_text(text, &self.config).map_err(String::from)
    }

    pub(super) fn set_acc_title(&mut self, text: &str) -> Res<()> {
        self.acc_title = crate::parse::common::acc_title(text);
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, text: &str) -> Res<()> {
        self.acc_description = crate::parse::common::acc_description(text);
        Ok(())
    }

    fn sub_graph(&self, id: &str) -> Option<&SubGraph> {
        self.sub_graphs.iter().rev().find(|s| s.id == id)
    }

    fn sub_graph_mut(&mut self, id: &str) -> Option<&mut SubGraph> {
        self.sub_graphs.iter_mut().rev().find(|s| s.id == id)
    }

    /// `addEntity(name, alias)`: the entity's id.
    pub(super) fn add_entity(&mut self, name: &str, alias: &str) -> Res<String> {
        match self.entity_index.get(name) {
            None => {
                let id = format!("entity-{name}-{}", self.entities.len());
                self.entity_index.insert(name.to_owned(), self.entities.len());
                self.entities.push((
                    name.to_owned(),
                    Entity {
                        id: id.clone(),
                        label: name.to_owned(),
                        attributes: vec![],
                        alias: alias.to_owned(),
                        css_classes: "default".into(),
                        css_styles: vec![],
                        at: self.offset,
                    },
                ));
                Ok(id)
            }
            Some(&i) => {
                let entity = &mut self.entities[i].1;
                if entity.alias.is_empty() && !alias.is_empty() {
                    entity.alias = alias.to_owned();
                }
                Ok(entity.id.clone())
            }
        }
    }

    /// `addAttributes(entityName, attribs)`: in reverse (the grammar
    /// collects them last first).
    pub(super) fn add_attributes(&mut self, name: &str, attributes: Vec<Attribute>) -> Res<()> {
        self.add_entity(name, "")?;
        let i = self.entity_index[name];
        for mut a in attributes.into_iter().rev() {
            a.keys.get_or_insert_with(Vec::new);
            if a.comment.as_deref().is_none_or(str::is_empty) {
                a.comment = Some(String::new());
            }
            self.entities[i].1.attributes.push(a);
        }
        Ok(())
    }

    pub(super) fn add_relationship(&mut self, a: &str, role: &str, b: &str, spec: RelSpec) -> Res<()> {
        let entity_a = if self.sub_graph(a).is_some() {
            a.to_owned()
        } else {
            self.add_entity(a, "")?
        };
        let entity_b = if self.sub_graph(b).is_some() {
            b.to_owned()
        } else {
            self.add_entity(b, "")?
        };
        self.relationships.push(Relationship {
            entity_a,
            role_a: role.to_owned(),
            entity_b,
            spec,
            at: self.offset,
        });
        Ok(())
    }

    pub(super) fn add_css_styles(&mut self, ids: &[String], styles: &[String]) {
        for id in ids {
            if let Some(&i) = self.entity_index.get(id) {
                self.entities[i].1.css_styles.extend(styles.iter().cloned());
            }
            if let Some(sg) = self.sub_graph_mut(id) {
                sg.css_styles.extend(styles.iter().cloned());
            }
        }
    }

    pub(super) fn add_class(&mut self, ids: &[String], style: &[String]) {
        for id in ids {
            let i = match self.classes.iter().position(|(n, _)| n == id) {
                Some(i) => i,
                None => {
                    self.classes.push((id.clone(), EntityClass::default()));
                    self.classes.len() - 1
                }
            };
            let class = &mut self.classes[i].1;
            for s in style {
                if s.contains("color") {
                    class.text_styles.push(s.replacen("fill", "bgFill", 1));
                }
                class.styles.push(s.clone());
            }
        }
    }

    pub(super) fn set_class(&mut self, ids: &[String], names: &[String]) {
        for id in ids {
            if let Some(&i) = self.entity_index.get(id) {
                for n in names {
                    self.entities[i].1.css_classes.push(' ');
                    self.entities[i].1.css_classes.push_str(n);
                }
            }
            if let Some(sg) = self.sub_graph_mut(id) {
                sg.classes.extend(names.iter().cloned());
            }
        }
    }

    /// `addSubGraph({text: id}, list, {text: title})`.
    pub(super) fn add_sub_graph(&mut self, id: &str, list: &[Item], title: &str) -> Res<String> {
        let id = id.trim_matches(js_space).to_owned();
        // Unique by the trimmed name; the members keep their original names.
        let mut seen: Vec<String> = vec![];
        let mut members: Vec<String> = vec![];
        let mut dir = None;
        for item in list {
            match item {
                Item::Dir(d) => dir = Some(d.clone()),
                Item::Name(n) => {
                    let trimmed = n.trim_matches(js_space).to_owned();
                    if !trimmed.is_empty() && !seen.contains(&trimmed) {
                        seen.push(trimmed);
                        members.push(n.clone());
                    }
                }
            }
        }
        let title = self.sanitize(title)?;
        self.sub_count += 1;
        // Members of an earlier subgraph stay there.
        let taken: Vec<String> = self.sub_graphs.iter().flat_map(|s| s.nodes.iter().cloned()).collect();
        let nodes = members.into_iter().filter(|n| !taken.contains(n)).collect();
        self.sub_graphs.push(SubGraph {
            id: id.clone(),
            nodes,
            title: title.trim_matches(js_space).to_owned(),
            classes: vec![],
            css_styles: vec![],
            dir,
            label_type: crate::config::label_type(crate::config::markdown_always_on(&self.config, "er")),
            at: self.offset,
        });
        Ok(id)
    }

    /// `getCompiledStyles(classDefs)`.
    fn compiled_styles(&self, names: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for name in names {
            if let Some((_, class)) = self.classes.iter().find(|(n, _)| n == name) {
                out.extend(class.styles.iter().cloned());
                out = out.iter().map(|s| s.trim().to_owned()).collect();
                out.extend(class.text_styles.iter().cloned());
                out = out.iter().map(|s| s.trim().to_owned()).collect();
            }
        }
        out
    }

    /// The parser input offset where the layout element `id` of `kind` is
    /// declared: an entity, a subgraph or a relationship. Only failures look
    /// it up, so the ids are matched here rather than recorded per element.
    pub(crate) fn declared_at(&self, kind: crate::diagnostics::Element, id: &str) -> Option<usize> {
        use crate::diagnostics::Element;
        match kind {
            Element::Node => self.entities.iter().find(|(_, e)| e.id == id).map(|(_, e)| e.at),
            Element::Subgraph => self.sub_graph(id).map(|sg| sg.at),
            Element::Edge => self
                .relationships
                .iter()
                .enumerate()
                .find(|(count, r)| relationship_edge_id(r, *count) == id)
                .map(|(_, r)| r.at),
        }
    }

    /// `getData()` (nodes and edges).
    pub(crate) fn data(&self) -> Res<LayoutData> {
        let look = self.config.get("look").filter(|v| !v.is_null()).cloned();
        let mut parent: HashMap<String, String> = HashMap::new();
        for sg in self.sub_graphs.iter().rev() {
            for id in &sg.nodes {
                if !would_create_containment_cycle(id, &sg.id, |n| parent.get(n).map(String::as_str)) {
                    parent.insert(id.clone(), sg.id.clone());
                }
            }
        }
        let mut nodes = vec![];
        for sg in self.sub_graphs.iter().rev() {
            let classes: Vec<&str> = sg.classes.iter().map(String::as_str).collect();
            nodes.push(LayoutNode {
                id: sg.id.clone(),
                label: sg.title.clone(),
                label_type: sg.label_type.clone(),
                parent_id: parent.get(&sg.id).cloned(),
                padding: Value::from(8),
                css_compiled_styles: self.compiled_styles(&classes),
                css_styles: Some(sg.css_styles.clone()),
                css_classes: sg.classes.join(" "),
                shape: "rect".into(),
                dir: sg.dir.clone(),
                is_group: true,
                look: look.clone(),
                ..LayoutNode::default()
            });
        }
        let mut color = 0;
        for (key, entity) in &self.entities {
            if self.sub_graphs.iter().any(|s| &s.id == key) {
                continue;
            }
            let classes: Vec<&str> = entity.css_classes.split(' ').collect();
            nodes.push(LayoutNode {
                id: entity.id.clone(),
                label: entity.label.clone(),
                label_type: crate::config::label_type(crate::config::markdown_always_on(&self.config, "er")),
                css_classes: entity.css_classes.clone(),
                css_styles: Some(entity.css_styles.clone()),
                css_compiled_styles: self.compiled_styles(&classes),
                shape: "erBox".into(),
                look: look.clone(),
                parent_id: parent.get(key).cloned(),
                placement_id: Some(key.clone()),
                color_index: Some(color),
                padding: Value::Null,
                er_box: Some(ErBox {
                    attributes: entity
                        .attributes
                        .iter()
                        .map(|a| ErAttribute {
                            kind: a.kind.clone(),
                            name: a.name.clone(),
                            keys: a.keys.clone().unwrap_or_default(),
                            comment: a.comment.clone().unwrap_or_default(),
                        })
                        .collect(),
                    alias: entity.alias.clone(),
                }),
                ..LayoutNode::default()
            });
            color += 1;
        }
        let mut edges = vec![];
        for (count, r) in self.relationships.iter().enumerate() {
            edges.push(LayoutEdge {
                id: relationship_edge_id(r, count),
                kind: "normal".into(),
                curve: Some(Value::from("basis")),
                start: r.entity_a.clone(),
                end: r.entity_b.clone(),
                label: r.role_a.clone(),
                thickness: Some("normal".into()),
                classes: "relationshipLine".into(),
                arrow_type_start: r.spec.card_b.to_lowercase(),
                arrow_type_end: r.spec.card_a.to_lowercase(),
                pattern: Some(if r.spec.rel_type == "IDENTIFYING" { "solid" } else { "dashed" }.into()),
                look: look.clone(),
                label_type: crate::config::label_type(crate::config::markdown_always_on(&self.config, "er")),
                style_undefined: true,
                ..LayoutEdge::default()
            });
        }
        Ok(LayoutData { nodes, edges })
    }

    /// `getDirection()`.
    pub(crate) fn direction(&self) -> &str {
        &self.direction
    }
}

/// The edge id of the `count`th relationship (0-based).
fn relationship_edge_id(r: &Relationship, count: usize) -> String {
    format!("id_{}_{}_{count}", r.entity_a, r.entity_b)
}

#[cfg(test)]
mod tests;

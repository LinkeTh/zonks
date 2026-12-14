//! `usecaseDb.getData()` followed by the renderer's
//! `prepareUsecaseLayoutData`.
use super::json::{self, Row};
use super::model::{Actor, JsonNode, Model, Relationship, UseCase};
use super::parser::{RelationType, arrow};
use serde_json::Value;
#[cfg(test)]
use serde_json::json;

mod annotate;

/// A usecase node of the layout data.
#[derive(Clone, Debug, Default)]
pub(crate) struct Node {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) label_type: &'static str,
    pub(crate) shape: String,
    pub(crate) is_group: bool,
    pub(crate) padding: f64,
    pub(crate) look: Value,
    pub(crate) color_index: Option<usize>,
    pub(crate) css_classes: String,
    pub(crate) css_styles: Vec<String>,
    pub(crate) css_compiled_styles: Vec<String>,
    pub(crate) actor_type: Option<String>,
    pub(crate) business: Option<bool>,
    /// `icon` (what the icon actor draws).
    pub(crate) icon: Option<String>,
    pub(crate) stereotype: Option<String>,
    pub(crate) parent_id: Option<String>,
    pub(crate) note_target: Option<String>,
    pub(crate) json_rows: Option<Vec<Row>>,
    pub(crate) boundary_type: Option<String>,
    pub(crate) wrapping_width: Value,
    pub(crate) min_width: Option<Value>,
    pub(crate) dom_id: String,
    pub(crate) has_folded_stereotype: bool,
    /// `annotateUsecaseElements`' `aria-label`.
    pub(crate) accessible_name: String,
}

/// A usecase edge of the layout data.
#[derive(Clone, Debug, Default)]
pub(crate) struct Edge {
    pub(crate) id: String,
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) source_label: String,
    pub(crate) target_label: String,
    pub(crate) relationship_type: &'static str,
    pub(crate) internal: bool,
    pub(crate) arrow_type_start: &'static str,
    pub(crate) arrow_type_end: &'static str,
    pub(crate) pattern: &'static str,
    pub(crate) label: Option<String>,
    pub(crate) label_type: Option<&'static str>,
    pub(crate) classes: String,
    pub(crate) style: Vec<String>,
    pub(crate) css_compiled_styles: Vec<String>,
    pub(crate) animate: bool,
    pub(crate) animation: Option<String>,
    pub(crate) look: Value,
    pub(crate) minlen: f64,
    pub(crate) is_user_defined_id: bool,
    /// `annotateUsecaseElements`' `aria-label`.
    pub(crate) accessible_name: String,
}

/// The diagram-level fields of the layout data.
#[derive(Clone, Debug)]
pub(crate) struct Data {
    pub(crate) nodes: Vec<Node>,
    pub(crate) edges: Vec<Edge>,
    pub(crate) direction: String,
    /// The merged `usecase` configuration (`{...defaults, ...config.usecase}`).
    pub(crate) config: Value,
}

/// `getCompiledStyles(classNames)`.
fn compiled_styles(model: &Model, classes: &[String]) -> Vec<String> {
    let mut compiled: Vec<(String, String)> = vec![];
    for name in std::iter::once("default").chain(classes.iter().map(String::as_str)) {
        let Some(styles) = model.class_defs.get(name) else {
            continue;
        };
        for raw in styles {
            let style = raw.trim_matches(crate::parse::js_space);
            let property = style.find(':').map_or(style, |i| &style[..i]);
            let property = property.trim_matches(crate::parse::js_space);
            if !property.is_empty() {
                match compiled.iter_mut().find(|(k, _)| k == property) {
                    Some(entry) => entry.1 = style.to_owned(),
                    None => compiled.push((property.to_owned(), style.to_owned())),
                }
            }
        }
    }
    compiled.into_iter().map(|(_, v)| v).collect()
}

fn class_names(names: &[&str]) -> String {
    names.iter().filter(|n| !n.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

/// `escapePlainLabel`.
fn escape_plain(label: &str) -> String {
    label.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// `escapeMarkdownMarkers`: `label.replace(/([*[\\\]_`])/g, '\\$1')`.
fn escape_markdown(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for c in label.chars() {
        if matches!(c, '*' | '[' | '\\' | ']' | '_' | '`') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `getData()` and `prepareUsecaseLayoutData(data, diagramId)`.
pub(crate) fn data(model: &Model, config: &Value) -> Result<Data, String> {
    // `{...defaults, ...config.usecase}`: the resolved section holds the
    // defaults.
    let conf = config["usecase"].clone();
    let b = DataBuilder {
        model,
        config,
        look: config.get("look").cloned().unwrap_or(Value::Null),
    };
    let mut nodes = b.nodes()?;
    let mut edges = b.relationship_edges()?;
    b.note_edges(&mut edges)?;
    for node in &mut nodes {
        node.wrapping_width = conf["wrappingWidth"].clone();
        if !node.is_group && !node.shape.starts_with("usecaseActor") {
            node.min_width = Some(conf["minNodeWidth"].clone());
        }
    }
    annotate::accessible_names(&mut nodes, &mut edges)?;
    annotate::prepare_layout(&mut nodes, &mut edges);
    Ok(Data {
        nodes,
        edges,
        direction: model.direction.clone(),
        config: conf,
    })
}

/// The model and configuration `getData()` reads.
struct DataBuilder<'m> {
    model: &'m Model,
    config: &'m Value,
    look: Value,
}

impl DataBuilder<'_> {
    fn sanitize(&self, s: &str) -> Result<String, String> {
        crate::text::sanitize::sanitize_text(s, self.config).map_err(String::from)
    }

    /// An edge endpoint's label: actor, use case, JSON id or note.
    fn endpoint_label(&self, id: &str) -> Result<String, String> {
        let model = self.model;
        let label = model
            .actors
            .get(id)
            .map(|a| a.label.text.clone())
            .or_else(|| model.use_cases.get(id).map(|u| u.label.text.clone()))
            .or_else(|| model.json_nodes.get(id).map(|j| j.id.clone()))
            .or_else(|| model.notes.get(id).map(|n| n.label.text.clone()))
            .unwrap_or_else(|| id.to_owned());
        self.sanitize(&label)
    }

    /// The nodes: actors, use cases, notes, JSON tables, then boundaries.
    fn nodes(&self) -> Result<Vec<Node>, String> {
        let mut nodes = vec![];
        let mut color_index = 0;
        for a in self.model.actors.values() {
            nodes.push(self.actor_node(a, color_index)?);
            color_index += 1;
        }
        for u in self.model.use_cases.values() {
            nodes.push(self.use_case_node(u, color_index)?);
            color_index += 1;
        }
        for n in self.model.notes.values() {
            nodes.push(Node {
                id: n.id.clone(),
                label: self.sanitize(&n.label.text)?,
                label_type: n.label.kind.name(),
                shape: "note".into(),
                padding: 10.0,
                look: self.look.clone(),
                css_classes: "default usecase-note".into(),
                css_compiled_styles: compiled_styles(self.model, &[]),
                note_target: Some(n.target.clone()),
                ..Node::default()
            });
        }
        for j in self.model.json_nodes.values() {
            nodes.push(self.json_node(j)?);
        }
        for (i, b) in self.model.boundaries.values().enumerate() {
            let kind = format!("system-boundary-{}", b.kind);
            let mut classes = vec!["default", "system-boundary", kind.as_str()];
            classes.extend(b.classes.iter().map(String::as_str));
            nodes.push(Node {
                id: b.id.clone(),
                label: self.sanitize(&b.label.text)?,
                label_type: b.label.kind.name(),
                shape: "usecaseSystemBoundary".into(),
                is_group: true,
                padding: 20.0,
                look: self.look.clone(),
                color_index: Some(i),
                css_classes: class_names(&classes),
                css_styles: b.styles.clone(),
                css_compiled_styles: compiled_styles(self.model, &b.classes),
                boundary_type: Some(b.kind.clone()),
                ..Node::default()
            });
        }
        Ok(nodes)
    }

    fn actor_node(&self, a: &Actor, color_index: usize) -> Result<Node, String> {
        Ok(Node {
            id: a.id.clone(),
            label: self.sanitize(&a.label.text)?,
            label_type: a.label.kind.name(),
            shape: match a.kind.as_str() {
                "hollow" => "usecaseActorHollow",
                "awesome" => "usecaseActorAwesome",
                "icon" => "usecaseActorIcon",
                _ => "usecaseActor",
            }
            .into(),
            padding: 10.0,
            look: self.look.clone(),
            color_index: Some(color_index),
            css_classes: class_names(
                &[
                    "default",
                    "usecase-actor",
                    &format!("usecase-actor-{}", a.kind),
                    if a.business { "usecase-business" } else { "" },
                ]
                .into_iter()
                .chain(a.classes.iter().map(String::as_str))
                .collect::<Vec<_>>(),
            ),
            css_styles: a.styles.clone(),
            css_compiled_styles: compiled_styles(self.model, &a.classes),
            actor_type: Some(a.kind.clone()),
            business: Some(a.business),
            icon: a.icon.clone(),
            stereotype: a.stereotype.as_deref().map(|s| self.sanitize(s)).transpose()?,
            parent_id: a.parent_id.clone(),
            ..Node::default()
        })
    }

    fn use_case_node(&self, u: &UseCase, color_index: usize) -> Result<Node, String> {
        let shape = if u.shape == "ellipse" {
            if u.business { "usecaseBusiness" } else { "usecaseEllipse" }
        } else {
            u.shape.as_str()
        };
        Ok(Node {
            id: u.id.clone(),
            label: self.sanitize(&u.label.text)?,
            label_type: u.label.kind.name(),
            shape: shape.into(),
            padding: if u.shape == "ellipse" { 20.0 } else { 10.0 },
            look: self.look.clone(),
            color_index: Some(color_index),
            css_classes: class_names(
                &[
                    "default",
                    "usecase-element",
                    &format!("usecase-{}", u.shape),
                    if u.business { "usecase-business" } else { "" },
                ]
                .into_iter()
                .chain(u.classes.iter().map(String::as_str))
                .collect::<Vec<_>>(),
            ),
            css_styles: u.styles.clone(),
            css_compiled_styles: compiled_styles(self.model, &u.classes),
            business: Some(u.business),
            stereotype: u.stereotype.as_deref().map(|s| self.sanitize(s)).transpose()?,
            parent_id: u.parent_id.clone(),
            ..Node::default()
        })
    }

    fn json_node(&self, j: &JsonNode) -> Result<Node, String> {
        let rows = json::rows(&j.value)
            .into_iter()
            .map(|r| {
                Ok(Row {
                    key: self.sanitize(&r.key)?,
                    accessible_key: self.sanitize(&r.accessible_key)?,
                    value: self.sanitize(&r.value)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut classes = vec!["default", "usecase-json-table"];
        classes.extend(j.classes.iter().map(String::as_str));
        Ok(Node {
            id: j.id.clone(),
            label: self.sanitize(&j.id)?,
            label_type: "text",
            shape: "usecaseJsonTable".into(),
            padding: 10.0,
            look: self.look.clone(),
            css_classes: class_names(&classes),
            css_styles: j.styles.clone(),
            css_compiled_styles: compiled_styles(self.model, &j.classes),
            json_rows: Some(rows),
            ..Node::default()
        })
    }

    /// The relationship edges with their markers, pattern and label.
    fn relationship_edges(&self) -> Result<Vec<Edge>, String> {
        let mut edges = vec![];
        for r in &self.model.relationships {
            let (start, end, pattern, label, label_type) = edge_style(r);
            let animation = if r.animate || r.animation.is_some() {
                format!("edge-animation-{}", r.animation.as_deref().unwrap_or("fast"))
            } else {
                String::new()
            };
            let kind = format!("relationship-{}", r.kind.name());
            let mut classes = vec!["default", "relationship", kind.as_str()];
            classes.extend(r.classes.iter().map(String::as_str));
            classes.push(&animation);
            edges.push(Edge {
                id: r.id.clone(),
                source: r.source.clone(),
                target: r.target.clone(),
                source_label: self.endpoint_label(&r.source)?,
                target_label: self.endpoint_label(&r.target)?,
                relationship_type: r.kind.name(),
                internal: false,
                arrow_type_start: start,
                arrow_type_end: end,
                pattern,
                label: label.as_deref().map(|l| self.sanitize(l)).transpose()?,
                label_type,
                classes: class_names(&classes),
                style: r.styles.clone(),
                css_compiled_styles: compiled_styles(self.model, &r.classes),
                animate: r.animate,
                animation: r.animation.clone(),
                look: self.look.clone(),
                minlen: r.minlen,
                is_user_defined_id: r.explicit_id,
                accessible_name: String::new(),
            });
        }
        Ok(edges)
    }

    /// The internal dotted edges from notes to their targets.
    fn note_edges(&self, edges: &mut Vec<Edge>) -> Result<(), String> {
        for n in self.model.notes.values() {
            edges.push(Edge {
                id: format!("{}-edge", n.id),
                source: n.id.clone(),
                target: n.target.clone(),
                source_label: self.endpoint_label(&n.id)?,
                target_label: self.endpoint_label(&n.target)?,
                relationship_type: "note",
                internal: true,
                arrow_type_start: "none",
                arrow_type_end: "none",
                pattern: "dotted",
                classes: "default relationship relationship-note".into(),
                css_compiled_styles: compiled_styles(self.model, &[]),
                look: self.look.clone(),
                minlen: 1.0,
                ..Edge::default()
            });
        }
        Ok(())
    }
}

/// A relationship's start and end markers, pattern, label and label type.
fn edge_style(r: &Relationship) -> (&'static str, &'static str, &'static str, Option<String>, Option<&'static str>) {
    match r.kind {
        RelationType::Include | RelationType::Extend => ("none", "arrow_point", "dotted", Some(format!("«{}»", r.kind.name())), Some("text")),
        RelationType::Generalization => ("none", "extension", "solid", None, None),
        RelationType::Association => {
            let (s, e) = match r.arrow_type {
                arrow::SOLID_ARROW => ("none", "arrow_point"),
                arrow::BACK_ARROW => ("arrow_point", "none"),
                arrow::CIRCLE_ARROW => ("none", "arrow_circle"),
                arrow::CROSS_ARROW => ("none", "arrow_cross"),
                arrow::CIRCLE_ARROW_REVERSED => ("arrow_circle", "none"),
                arrow::CROSS_ARROW_REVERSED => ("arrow_cross", "none"),
                _ => ("none", "none"),
            };
            // `...relationship.label ? { label } : {}`: an empty
            // label is dropped, its type kept.
            let label = r.label.as_ref().filter(|l| !l.text.is_empty());
            (s, e, "solid", label.map(|l| l.text.clone()), r.label.as_ref().map(|l| l.kind.name()))
        }
    }
}

impl Data {
    /// The probe's JSON of the nodes and edges.
    #[cfg(test)]
    pub(crate) fn to_json(&self) -> Value {
        let some = |m: &mut serde_json::Map<String, Value>, k: &str, v: Option<Value>| {
            if let Some(v) = v {
                m.insert(k.into(), v);
            }
        };
        let nodes: Vec<Value> = self
            .nodes
            .iter()
            .map(|n| {
                let mut m = json!({
                    "id": n.id, "label": n.label, "labelType": n.label_type, "shape": n.shape,
                    "isGroup": n.is_group, "padding": n.padding, "look": n.look,
                    "cssClasses": n.css_classes, "cssStyles": n.css_styles,
                    "cssCompiledStyles": n.css_compiled_styles, "wrappingWidth": n.wrapping_width,
                    "domId": n.dom_id,
                });
                let m = m.as_object_mut().unwrap();
                some(m, "colorIndex", n.color_index.map(|c| json!(c)));
                some(m, "actorType", n.actor_type.clone().map(Value::from));
                some(m, "business", n.business.map(Value::from));
                some(m, "icon", n.icon.clone().map(Value::from));
                some(m, "stereotype", n.stereotype.clone().map(Value::from));
                some(m, "parentId", n.parent_id.clone().map(Value::from));
                some(m, "noteTarget", n.note_target.clone().map(Value::from));
                // `noteTargetLabel`: the actor's, use case's or JSON table's
                // label, else the target.
                let target_label = n.note_target.as_ref().map(|t| {
                    self.nodes
                        .iter()
                        .find(|o| o.id == *t && o.shape != "note")
                        .map_or_else(|| t.clone(), |o| o.label.clone())
                });
                some(m, "noteTargetLabel", target_label.map(Value::from));
                some(m, "boundaryType", n.boundary_type.clone().map(Value::from));
                some(m, "minWidth", n.min_width.clone());
                // Mermaid's `spreadPorts`, an ELK port hint zonks-flow has no use for.
                let spread = matches!(n.shape.as_str(), "usecaseEllipse" | "usecaseBusiness");
                some(m, "spreadPorts", spread.then_some(json!(true)));
                some(m, "hasFoldedStereotype", n.has_folded_stereotype.then_some(json!(true)));
                some(
                    m,
                    "jsonRows",
                    n.json_rows.as_ref().map(|rows| {
                        rows.iter()
                            .map(|r| json!({"key": r.key, "accessibleKey": r.accessible_key, "value": r.value}))
                            .collect()
                    }),
                );
                Value::Object(m.clone())
            })
            .collect();
        let edges: Vec<Value> = self
            .edges
            .iter()
            .map(|e| {
                let mut m = json!({
                    "id": e.id, "start": e.source, "end": e.target, "source": e.source,
                    "target": e.target, "sourceLabel": e.source_label, "targetLabel": e.target_label,
                    "type": "edge", "relationshipType": e.relationship_type, "internal": e.internal,
                    "arrowTypeStart": e.arrow_type_start, "arrowTypeEnd": e.arrow_type_end,
                    "pattern": e.pattern, "labelpos": "c", "classes": e.classes, "style": e.style,
                    "cssCompiledStyles": e.css_compiled_styles, "animate": e.animate,
                    "look": e.look, "thickness": "normal", "minlen": e.minlen,
                    "isUserDefinedId": e.is_user_defined_id,
                });
                let m = m.as_object_mut().unwrap();
                some(m, "label", e.label.clone().map(Value::from));
                some(m, "labelType", e.label_type.map(Value::from));
                some(m, "animation", e.animation.clone().map(Value::from));
                Value::Object(m.clone())
            })
            .collect();
        json!({"nodes": nodes, "edges": edges})
    }
}

#[cfg(test)]
mod tests;

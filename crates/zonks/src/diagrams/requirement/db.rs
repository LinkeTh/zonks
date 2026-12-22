//! Mermaid's `RequirementDB` (`requirementDb.ts`): requirements, elements,
//! relationships, classes and styles, and `getData()`, the layout data the
//! shared renderer draws.
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode, RequirementBox};
use crate::text::sanitize::sanitize_text;
use serde_json::Value;
use std::borrow::Cow;

type Res<T> = Result<T, String>;

/// `latestRequirement`: the body being parsed.
#[derive(Clone, Debug, Default)]
pub(crate) struct LatestRequirement {
    pub(crate) requirement_id: String,
    pub(crate) text: String,
    pub(crate) risk: String,
    pub(crate) verify_method: String,
}

/// `latestElement`.
#[derive(Clone, Debug, Default)]
pub(crate) struct LatestElement {
    pub(crate) kind: String,
    pub(crate) doc_ref: String,
}

#[derive(Clone, Debug)]
struct Item {
    name: String,
    fields: RequirementBox,
    css_styles: Vec<String>,
    classes: Vec<String>,
    /// The parser input offset of its declaration (diagnostics).
    at: usize,
}

#[derive(Clone, Debug, Default)]
struct StyleClass {
    styles: Vec<String>,
    text_styles: Vec<String>,
}

pub(crate) struct RequirementDb<'c> {
    config: Cow<'c, Value>,
    /// The parser input offset of the statement being reduced.
    pub(super) offset: usize,
    pub(super) latest_requirement: LatestRequirement,
    pub(super) latest_element: LatestElement,
    requirements: Vec<Item>,
    elements: Vec<Item>,
    /// Kind, source, destination and the parser input offset of the
    /// statement.
    relations: Vec<(String, String, String, usize)>,
    classes: Vec<(String, StyleClass)>,
    direction: String,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    pub(crate) diagram_title: String,
}

impl<'c> RequirementDb<'c> {
    pub(crate) fn new(config: Cow<'c, Value>) -> Self {
        Self {
            config,
            offset: 0,
            latest_requirement: LatestRequirement::default(),
            latest_element: LatestElement::default(),
            requirements: vec![],
            elements: vec![],
            relations: vec![],
            classes: vec![],
            direction: "TB".into(),
            acc_title: String::new(),
            acc_description: String::new(),
            diagram_title: String::new(),
        }
    }

    /// `Diagram.fromText` for a requirement diagram.
    pub(crate) fn from_input(input: &str, title: Option<&str>, config: Cow<'c, Value>) -> Result<Self, crate::diagnostics::ParseFailure> {
        let mut db = Self::new(config);
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            db.diagram_title = sanitize_text(title, &db.config).map_err(String::from)?;
        }
        super::parser::parse(input, &mut db)?;
        Ok(db)
    }

    pub(super) fn set_acc_title(&mut self, text: &str) -> Res<()> {
        self.acc_title = crate::parse::common::acc_title(text);
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, text: &str) -> Res<()> {
        self.acc_description = crate::parse::common::acc_description(text);
        Ok(())
    }

    pub(super) fn set_direction(&mut self, dir: &str) {
        self.direction = dir.to_owned();
    }

    pub(super) fn add_requirement(&mut self, name: &str, kind: &str) {
        if !self.requirements.iter().any(|r| r.name == name) {
            let l = &self.latest_requirement;
            self.requirements.push(Item {
                name: name.to_owned(),
                fields: RequirementBox::Requirement {
                    kind: kind.to_owned(),
                    id: l.requirement_id.clone(),
                    text: l.text.clone(),
                    risk: l.risk.clone(),
                    verify_method: l.verify_method.clone(),
                },
                css_styles: vec![],
                classes: vec!["default".into()],
                at: self.offset,
            });
        }
        self.latest_requirement = LatestRequirement::default();
    }

    pub(super) fn add_element(&mut self, name: &str) {
        if !self.elements.iter().any(|e| e.name == name) {
            let l = &self.latest_element;
            self.elements.push(Item {
                name: name.to_owned(),
                fields: RequirementBox::Element {
                    kind: l.kind.clone(),
                    doc_ref: l.doc_ref.clone(),
                },
                css_styles: vec![],
                classes: vec!["default".into()],
                at: self.offset,
            });
        }
        self.latest_element = LatestElement::default();
    }

    pub(super) fn add_relationship(&mut self, kind: &str, src: &str, dst: &str) {
        self.relations.push((kind.to_owned(), src.to_owned(), dst.to_owned(), self.offset));
    }

    /// The requirement, else the element, named `id`.
    fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        if let Some(i) = self.requirements.iter().position(|r| r.name == id) {
            return Some(&mut self.requirements[i]);
        }
        self.elements.iter_mut().find(|e| e.name == id)
    }

    pub(super) fn set_css_style(&mut self, ids: &[String], styles: &[String]) {
        for id in ids {
            // A missing node ends the loop (`return`).
            let Some(item) = self.item_mut(id) else {
                return;
            };
            for s in styles {
                item.css_styles.extend(s.split(',').map(str::to_owned));
            }
        }
    }

    pub(super) fn set_class(&mut self, ids: &[String], names: &[String]) {
        for id in ids {
            let styles: Vec<Vec<String>> = names
                .iter()
                .map(|n| {
                    self.classes
                        .iter()
                        .find(|(c, _)| c == n)
                        .map(|(_, c)| c.styles.clone())
                        .unwrap_or_default()
                })
                .collect();
            if let Some(item) = self.item_mut(id) {
                for (name, styles) in names.iter().zip(styles) {
                    item.classes.push(name.clone());
                    item.css_styles.extend(styles);
                }
            }
        }
    }

    pub(super) fn define_class(&mut self, ids: &[String], style: &[String]) {
        for id in ids {
            let i = match self.classes.iter().position(|(n, _)| n == id) {
                Some(i) => i,
                None => {
                    self.classes.push((id.clone(), StyleClass::default()));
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
            let split: Vec<String> = style.iter().flat_map(|s| s.split(',').map(str::to_owned)).collect();
            for item in self.requirements.iter_mut().chain(self.elements.iter_mut()) {
                if item.classes.contains(id) {
                    item.css_styles.extend(split.iter().cloned());
                }
            }
        }
    }

    pub(crate) fn direction(&self) -> &str {
        &self.direction
    }

    /// `getData()` (nodes and edges).
    /// The parser input offset where the layout element `id` of `kind` is
    /// declared: a requirement, an element or a relationship. Only failures
    /// look it up, so the ids are matched here rather than recorded per
    /// element.
    pub(crate) fn declared_at(&self, kind: crate::diagnostics::Element, id: &str) -> Option<usize> {
        use crate::diagnostics::Element;
        match kind {
            Element::Node => self.requirements.iter().chain(&self.elements).find(|i| i.name == id).map(|i| i.at),
            Element::Subgraph => None,
            Element::Edge => self
                .relations
                .iter()
                .enumerate()
                .find(|(counter, (_, src, dst, _))| relation_edge_id(src, dst, *counter) == id)
                .map(|(_, r)| r.3),
        }
    }

    /// Whether a requirement or an element is named `name`.
    fn exists(&self, name: &str) -> bool {
        self.requirements.iter().chain(&self.elements).any(|i| i.name == name)
    }

    /// The relationships whose source or target names no requirement or
    /// element: each one's kind, ends and parser input offset. Mermaid 13
    /// keeps them in the model and leaves them out of the drawing (D434),
    /// where Mermaid 12 failed the render.
    pub(crate) fn unknown_end_relations(&self) -> impl Iterator<Item = (&str, &str, &str, usize)> {
        self.relations
            .iter()
            .filter(|(_, src, dst, _)| !self.exists(src) || !self.exists(dst))
            .map(|(kind, src, dst, at)| (kind.as_str(), src.as_str(), dst.as_str(), *at))
    }

    pub(crate) fn data(&self) -> LayoutData {
        let look = self.config.get("look").filter(|v| !v.is_null()).cloned();
        let mut nodes = vec![];
        let taken: std::collections::HashSet<&str> = self.requirements.iter().chain(&self.elements).map(|i| i.name.as_str()).collect();
        for (k, item) in self.requirements.iter().chain(&self.elements).enumerate() {
            // An element that shares a requirement's name is drawn as a box of
            // its own (Mermaid 13, D434); relations, styles and classes
            // naming it reach the requirement, as in Mermaid 12.
            let shared = k >= self.requirements.len() && self.requirements.iter().any(|r| r.name == item.name);
            let id = if shared {
                (1..)
                    .map(|n| format!("{}-element{}", item.name, if n == 1 { String::new() } else { n.to_string() }))
                    .find(|id| !taken.contains(id.as_str()))
                    .expect("a free id")
            } else {
                item.name.clone()
            };
            nodes.push(LayoutNode {
                id,
                label: item.name.clone(),
                css_styles: Some(item.css_styles.clone()),
                css_classes: item.classes.join(" "),
                shape: "requirementBox".into(),
                look: look.clone(),
                color_index: Some(nodes.len()),
                padding: Value::Null,
                requirement_box: Some(item.fields.clone()),
                ..LayoutNode::default()
            });
        }
        let edges = self
            .relations
            .iter()
            .enumerate()
            // A relationship to a name no box has is not drawn (D434).
            .filter(|(_, (_, src, dst, _))| self.exists(src) && self.exists(dst))
            .map(|(counter, (kind, src, dst, _))| {
                let contains = kind == "contains";
                LayoutEdge {
                    id: relation_edge_id(src, dst, counter),
                    start: src.clone(),
                    end: dst.clone(),
                    label: format!("&lt;&lt;{kind}&gt;&gt;"),
                    classes: "relationshipLine".into(),
                    style: vec!["fill:none".into(), if contains { String::new() } else { "stroke-dasharray: 10,7".into() }],
                    thickness: Some("normal".into()),
                    kind: "normal".into(),
                    pattern: Some(if contains { "normal" } else { "dashed" }.into()),
                    arrow_type_start: if contains { "requirement_contains" } else { "" }.into(),
                    arrow_type_end: if contains { "" } else { "requirement_arrow" }.into(),
                    look: look.clone(),
                    label_type: crate::config::label_type(crate::config::markdown_always_on(&self.config, "requirement")),
                    ..LayoutEdge::default()
                }
            })
            .collect();
        LayoutData { nodes, edges }
    }
}

/// The edge id of the `counter`th relationship (0-based).
fn relation_edge_id(src: &str, dst: &str, counter: usize) -> String {
    format!("{src}-{dst}-{counter}")
}

/// Preprocesses `source` and parses it into a requirement database;
/// failures carry their source line and column.
#[cfg(test)]
pub(crate) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> anyhow::Result<RequirementDb<'c>> {
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    RequirementDb::from_input(&input, code.title.as_deref(), Cow::Borrowed(cfg)).map_err(|e| crate::parse::located(e, &map))
}

/// [`parse_db_with`] with `source` preprocessed here (tests; a render
/// passes its own preprocessing).
#[cfg(test)]
pub(crate) fn parse_db<'c>(source: &str, cfg: &'c Value) -> anyhow::Result<RequirementDb<'c>> {
    let code = crate::config::preprocess_diagram(source).map_err(anyhow::Error::msg)?;
    parse_db_with(&code, cfg)
}

#[cfg(test)]
impl<'c> RequirementDb<'c> {
    /// The unit tests inspect the database's maps as
    /// arrays.
    pub(super) fn oracle_view(&self) -> Value {
        use serde_json::json;
        let item = |i: &Item| {
            let mut v = match &i.fields {
                RequirementBox::Requirement {
                    kind,
                    id,
                    text,
                    risk,
                    verify_method,
                } => json!({"type": kind, "requirementId": id, "text": text, "risk": risk,
                            "verifyMethod": verify_method}),
                RequirementBox::Element { kind, doc_ref } => {
                    json!({"type": kind, "docRef": doc_ref})
                }
            };
            v["name"] = json!(i.name);
            v["cssStyles"] = json!(i.css_styles);
            v["classes"] = json!(i.classes);
            v
        };
        json!({
            "title": self.diagram_title,
            "accTitle": self.acc_title,
            "accDescription": self.acc_description,
            "direction": self.direction,
            "requirements": self.requirements.iter().map(item).collect::<Vec<_>>(),
            "elements": self.elements.iter().map(item).collect::<Vec<_>>(),
            "relationships": self.relations.iter()
                .map(|(t, s, d, _)| json!({"type": t, "src": s, "dst": d})).collect::<Vec<_>>(),
            "classes": self.classes.iter()
                .map(|(id, c)| json!({"id": id, "styles": c.styles, "textStyles": c.text_styles}))
                .collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests;

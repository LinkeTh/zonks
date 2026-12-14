//! Mermaid's `kanbanDb.ts`: the sections and their items, and `getData()`.
use crate::text::sanitize::sanitize_text;
use serde_json::Value;

type Res<T> = Result<T, String>;

/// A `KanbanNode` as `addNode` builds it.
#[derive(Clone, Debug, Default)]
pub(crate) struct KanbanNode {
    pub(crate) id: String,
    pub(crate) level: usize,
    pub(crate) label: String,
    pub(crate) parent_id: Option<String>,
    pub(crate) icon: Option<String>,
    pub(crate) assigned: Option<String>,
    pub(crate) ticket: Option<String>,
    /// `doc.priority` as given (only its truthiness and string value count).
    pub(crate) priority: Option<Value>,
}

/// One node of `getData().nodes`.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct DataNode {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) is_group: bool,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) parent_id: Option<String>,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) icon: Option<String>,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) assigned: Option<String>,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) ticket: Option<String>,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) priority: Option<Value>,
}

#[derive(Debug)]
pub(crate) struct KanbanDb<'a> {
    config: &'a Value,
    pub(crate) nodes: Vec<KanbanNode>,
    sections: Vec<usize>,
    cnt: usize,
}

impl<'a> KanbanDb<'a> {
    pub(crate) fn new(config: &'a Value) -> Self {
        Self {
            config,
            nodes: vec![],
            sections: vec![],
            cnt: 0,
        }
    }

    fn sanitize(&self, text: &str) -> Res<String> {
        sanitize_text(text, self.config).map_err(String::from)
    }

    /// `getSection(level)`: the last section, or `None` at section level.
    fn get_section(&self, level: usize) -> Res<Option<usize>> {
        let Some(first) = self.nodes.first() else {
            return Ok(None);
        };
        let section_level = first.level;
        let mut last = None;
        for i in (0..self.nodes.len()).rev() {
            if self.nodes[i].level == section_level && last.is_none() {
                last = Some(i);
            }
            if self.nodes[i].level < section_level {
                return Err(format!("Items without section detected, found section (\"{}\")", self.nodes[i].label));
            }
        }
        if last.map(|i| self.nodes[i].level) == Some(level) {
            return Ok(None);
        }
        Ok(last)
    }

    /// `addNode(level, id, descr, type, shapeData)`.
    pub(super) fn add_node(&mut self, level: usize, id: &str, descr: &str, shape_data: Option<&str>) -> Res<()> {
        let id = match self.sanitize(id)? {
            s if s.is_empty() => {
                let generated = format!("kbn{}", self.cnt);
                self.cnt += 1;
                generated
            }
            // The id's entities decoded (it is written as an attribute).
            s => crate::text::sanitize::text_value(&s),
        };
        let mut node = KanbanNode {
            id,
            level,
            label: self.sanitize(descr)?,
            ..KanbanNode::default()
        };
        if let Some(data) = shape_data {
            let yaml = if data.contains('\n') {
                format!("{data}\n")
            } else {
                format!("{{\n{data}\n}}")
            };
            let doc = crate::parse::load_yaml(&yaml)?;
            let doc = match doc {
                Value::Object(map) => map,
                Value::Null => {
                    return Err("Cannot read properties of null (reading 'shape')".into());
                }
                other => return Err(format!("kanban shape data {other} is not implemented")),
            };
            if crate::config::js::truthy_opt(doc.get("shape")) {
                let shape = doc["shape"].as_str().ok_or("doc.shape.toLowerCase is not a function")?;
                if shape != shape.to_lowercase() || shape.contains('_') {
                    return Err(format!("No such shape: {shape}. Shape names should be lowercase."));
                }
                // Only `kanbanItem` would be kept, and it is not lowercase.
            }
            // `node.label = doc.label`: `getData`'s `sanitizeText` (DOMPurify)
            // reads any other value as its string.
            if crate::config::js::truthy_opt(doc.get("label")) {
                node.label = crate::config::js::string(&doc["label"]);
            }
            // `doc.icon.toString()` and so on.
            for (key, slot) in [("icon", &mut node.icon), ("assigned", &mut node.assigned), ("ticket", &mut node.ticket)] {
                if crate::config::js::truthy_opt(doc.get(key)) {
                    *slot = Some(crate::config::js::string(&doc[key]));
                }
            }
            if crate::config::js::truthy_opt(doc.get("priority")) {
                node.priority = doc.get("priority").cloned();
            }
        }
        match self.get_section(level)? {
            Some(section) => {
                // `section.id || 'kbn' + cnt++`: ids are never empty.
                node.parent_id = Some(self.nodes[section].id.clone());
            }
            None => self.sections.push(self.nodes.len()),
        }
        self.nodes.push(node);
        Ok(())
    }

    /// `decorateNode({icon, class})` on the last node.
    pub(super) fn decorate_node(&mut self, icon: Option<&str>, class: Option<&str>) -> Res<()> {
        let icon = icon.map(|i| self.sanitize(i)).transpose()?;
        // `cssClasses`: `getData` does not copy it.
        if let Some(class) = class {
            self.sanitize(class)?;
        }
        let node = self.nodes.last_mut().ok_or("Cannot set properties of undefined")?;
        if let Some(icon) = icon {
            node.icon = Some(icon);
        }
        Ok(())
    }

    /// `getData().nodes`: each section, then its items.
    pub(crate) fn data(&self) -> Res<Vec<DataNode>> {
        let mut out = vec![];
        for &s in &self.sections {
            let section = &self.nodes[s];
            out.push(DataNode {
                id: section.id.clone(),
                label: self.sanitize(&section.label)?,
                is_group: true,
                parent_id: None,
                icon: None,
                assigned: None,
                ticket: section.ticket.clone(),
                priority: None,
            });
            for item in self.nodes.iter().filter(|n| n.parent_id.as_deref() == Some(section.id.as_str())) {
                out.push(DataNode {
                    id: item.id.clone(),
                    label: self.sanitize(&item.label)?,
                    is_group: false,
                    parent_id: Some(section.id.clone()),
                    icon: item.icon.clone(),
                    assigned: item.assigned.clone(),
                    ticket: item.ticket.clone(),
                    priority: item.priority.clone(),
                });
            }
        }
        Ok(out)
    }
}

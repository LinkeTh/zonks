//! Mermaid's `ClassDB` (`classDb.ts`, `classTypes.ts`): what the class
//! grammar's actions record, and `getData()`, the layout data the shared
//! renderer draws (`classRenderer-v3-unified`).
use crate::diagrams::graph::data::{ClassBox, ClassMember};
use crate::parse::trim;
use crate::text::sanitize::{format_url, sanitize_text};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;

mod data;
mod member;

pub(crate) use member::parse_generic_types;
use member::parse_member;

type Res<T> = Result<T, String>;

const DOM_ID_PREFIX: &str = "classId-";

/// A relation end (`relationType` value, or `'none'`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum End {
    None,
    Type(u8),
}

impl End {
    /// `getArrowMarker(type)`.
    fn marker(self) -> &'static str {
        match self {
            End::Type(0) => "aggregation",
            End::Type(1) => "extension",
            End::Type(2) => "composition",
            End::Type(3) => "dependency",
            End::Type(4) => "lollipop",
            _ => "none",
        }
    }
}

/// `ClassRelation`.
#[derive(Clone, Debug)]
pub(crate) struct Relation {
    pub(crate) id1: String,
    pub(crate) id2: String,
    pub(crate) relation_title1: String,
    pub(crate) relation_title2: String,
    pub(crate) type1: End,
    pub(crate) type2: End,
    pub(crate) line_type: u8,
    pub(crate) title: Option<String>,
    /// The parser input offset of the relation statement (diagnostics).
    pub(crate) at: usize,
}

#[derive(Clone, Debug)]
struct ClassNode {
    id: String,
    kind: String,
    label: String,
    css_classes: String,
    dom_id: String,
    link: Option<String>,
    link_target: Option<String>,
    tooltip: Option<String>,
    body: ClassBox,
}

#[derive(Clone, Debug)]
struct Note {
    id: String,
    class: Option<String>,
    text: String,
    index: usize,
    parent: Option<String>,
    /// The parser input offset of the note statement (diagnostics).
    at: usize,
}

#[derive(Clone, Debug)]
struct Namespace {
    id: String,
    label: String,
    parent: Option<String>,
    explicit: bool,
    /// The parser input offset of the namespace statement that first
    /// named it (diagnostics).
    at: usize,
}

/// `new ClassDB()` after a parse.
pub(crate) struct ClassDb<'c> {
    config: Cow<'c, Value>,
    /// Where the statement being reduced starts in the parser input.
    pub(super) offset: usize,
    /// Parser input offsets of class declarations (diagnostics).
    pub(crate) declared: HashMap<String, usize>,
    relations: Vec<Relation>,
    classes: Vec<ClassNode>,
    class_index: HashMap<String, usize>,
    notes: Vec<Note>,
    interfaces: Vec<(String, String)>,
    namespaces: Vec<Namespace>,
    namespace_index: HashMap<String, usize>,
    namespace_counter: usize,
    namespace_stack: Vec<String>,
    /// The module-level `classCounter` (never reset by Mermaid).
    pub(crate) class_counter: usize,
    pub(super) direction: String,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    pub(crate) diagram_title: String,
    /// `styleClasses`: each `classDef` id with its joined declarations, in
    /// statement order.
    style_classes: Vec<(String, Vec<String>)>,
}

/// `TypeError` text for a property read on `undefined`.
fn undefined_read(property: &str) -> String {
    format!("Cannot read properties of undefined (reading '{property}')")
}

fn undefined_write(property: &str) -> String {
    format!("Cannot set properties of undefined (setting '{property}')")
}

/// `/\d/.exec(s[0])`.
fn starts_with_digit(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_digit())
}

impl<'c> ClassDb<'c> {
    /// A cleared database.
    pub(crate) fn new(config: Cow<'c, Value>) -> Self {
        Self {
            config,
            offset: 0,
            declared: HashMap::new(),
            relations: vec![],
            classes: vec![],
            class_index: HashMap::new(),
            notes: vec![],
            interfaces: vec![],
            namespaces: vec![],
            namespace_index: HashMap::new(),
            namespace_counter: 0,
            namespace_stack: vec![],
            class_counter: 0,
            direction: "TB".into(),
            acc_title: String::new(),
            acc_description: String::new(),
            diagram_title: String::new(),
            style_classes: vec![],
        }
    }

    /// Parses the encoded class diagram input with its frontmatter title.
    pub(crate) fn from_input(input: &str, title: Option<&str>, config: Cow<'c, Value>) -> Result<Self, crate::diagnostics::ParseFailure> {
        let mut db = Self::new(config);
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            db.diagram_title = db.sanitize(title)?;
        }
        super::parser::parse(input, &mut db)?;
        db.apply_style_classes();
        Ok(db)
    }

    fn sanitize(&self, text: &str) -> Res<String> {
        sanitize_text(text, &self.config).map_err(String::from)
    }

    /// `getDirection()`.
    pub(crate) fn direction(&self) -> &str {
        &self.direction
    }

    /// `splitClassNameAndType(id)`: `(className, type)`.
    fn split_class_name_and_type(&self, id: &str) -> Res<(String, String)> {
        let id = self.sanitize(id)?;
        // `id.indexOf('~') > 0`.
        match id.find('~') {
            Some(i) if i > 0 => {
                let mut parts = id.split('~');
                let name = self.sanitize(parts.next().unwrap_or(""))?;
                let kind = self.sanitize(parts.next().unwrap_or(""))?;
                Ok((name, kind))
            }
            _ => Ok((id, String::new())),
        }
    }

    fn class_mut(&mut self, name: &str) -> Option<&mut ClassNode> {
        self.class_index.get(name).copied().map(|i| &mut self.classes[i])
    }

    pub(super) fn set_class_label(&mut self, id: &str, label: &str) -> Res<()> {
        let id = self.sanitize(id)?;
        let label = if label.is_empty() { label.to_owned() } else { self.sanitize(label)? };
        let (name, _) = self.split_class_name_and_type(&id)?;
        let class = self.class_mut(&name).ok_or_else(|| undefined_write("label"))?;
        class.label = label.clone();
        class.body.text = if class.kind.is_empty() {
            label
        } else {
            format!("{label}<{}>", class.kind)
        };
        Ok(())
    }

    pub(super) fn add_class(&mut self, id: &str) -> Res<()> {
        let id = self.sanitize(id)?;
        let (class_name, kind) = self.split_class_name_and_type(&id)?;
        if self.class_index.contains_key(&class_name) {
            return Ok(());
        }
        let name = self.sanitize(&class_name)?;
        let text = if kind.is_empty() {
            name.clone()
        } else {
            format!("{name}&lt;{kind}&gt;")
        };
        let node = ClassNode {
            id: name.clone(),
            kind,
            label: name.clone(),
            css_classes: "default".into(),
            dom_id: format!("{DOM_ID_PREFIX}{name}-{}", self.class_counter),
            link: None,
            link_target: None,
            tooltip: None,
            body: ClassBox { text, ..ClassBox::default() },
        };
        self.declared.entry(name.clone()).or_insert(self.offset);
        // `Map.set` keeps the first insertion's position.
        match self.class_index.get(&name) {
            Some(&i) => self.classes[i] = node,
            None => {
                self.class_index.insert(name, self.classes.len());
                self.classes.push(node);
            }
        }
        self.class_counter += 1;
        Ok(())
    }

    pub(super) fn add_relation(&mut self, mut relation: Relation) -> Res<()> {
        let invalid = |end: End| matches!(end, End::Type(_));
        if relation.type1 == End::Type(4) && !invalid(relation.type2) {
            self.add_class(&relation.id2.clone())?;
            self.interfaces.push((relation.id1.clone(), relation.id2.clone()));
            relation.id1 = format!("interface{}", self.interfaces.len() - 1);
        } else if relation.type2 == End::Type(4) && !invalid(relation.type1) {
            self.add_class(&relation.id1.clone())?;
            self.interfaces.push((relation.id2.clone(), relation.id1.clone()));
            relation.id2 = format!("interface{}", self.interfaces.len() - 1);
        } else {
            self.add_class(&relation.id1.clone())?;
            self.add_class(&relation.id2.clone())?;
        }
        relation.id1 = self.split_class_name_and_type(&relation.id1)?.0;
        relation.id2 = self.split_class_name_and_type(&relation.id2)?.0;
        relation.relation_title1 = self.sanitize(trim(&relation.relation_title1))?;
        relation.relation_title2 = self.sanitize(trim(&relation.relation_title2))?;
        self.relations.push(relation);
        Ok(())
    }

    pub(super) fn add_annotation(&mut self, class_name: &str, annotation: &str) -> Res<()> {
        let (name, _) = self.split_class_name_and_type(class_name)?;
        self.class_mut(&name)
            .ok_or_else(|| undefined_read("annotations"))?
            .body
            .annotations
            .push(annotation.to_owned());
        Ok(())
    }

    pub(super) fn add_member(&mut self, class_name: &str, member: &str) -> Res<()> {
        self.add_class(class_name)?;
        let (name, _) = self.split_class_name_and_type(class_name)?;
        let member = trim(member);
        let parsed = if member.starts_with("<<") && member.ends_with(">>") && member.len() >= 4 {
            let annotation = self.sanitize(&member[2..member.len() - 2])?;
            Err(annotation)
        } else if member.find(')').is_some_and(|i| i > 0) {
            Ok(Some(self.class_member(member, "method")?))
        } else if !member.is_empty() {
            Ok(Some(self.class_member(member, "attribute")?))
        } else {
            Ok(None)
        };
        let class = self.class_mut(&name).ok_or_else(|| undefined_read("annotations"))?;
        match parsed {
            Err(annotation) => class.body.annotations.push(annotation),
            Ok(Some(m)) if m.member_type == "method" => class.body.methods.push(m),
            Ok(Some(m)) => class.body.members.push(m),
            Ok(None) => {}
        }
        Ok(())
    }

    /// `members` arrive last first (`members -> MEMBER members` pushes).
    pub(super) fn add_members(&mut self, class_name: &str, mut members: Vec<String>) -> Res<()> {
        members.reverse();
        for member in members {
            self.add_member(class_name, &member)?;
        }
        Ok(())
    }

    pub(super) fn add_note(&mut self, text: &str, class_name: Option<&str>) -> String {
        let index = self.notes.len();
        let id = format!("note{index}");
        self.notes.push(Note {
            id: id.clone(),
            class: class_name.map(str::to_owned),
            text: text.to_owned(),
            index,
            parent: None,
            at: self.offset,
        });
        id
    }

    pub(super) fn cleanup_label(&self, label: &str) -> Res<String> {
        let label = label.strip_prefix(':').unwrap_or(label);
        self.sanitize(trim(label))
    }

    pub(super) fn set_css_class(&mut self, ids: &str, class_name: &str) -> Res<()> {
        for id in ids.split(',') {
            let id = if starts_with_digit(id) {
                format!("{DOM_ID_PREFIX}{id}")
            } else {
                id.to_owned()
            };
            let (name, _) = self.split_class_name_and_type(&id)?;
            if let Some(class) = self.class_mut(&name) {
                class.css_classes.push(' ');
                class.css_classes.push_str(class_name);
            }
        }
        Ok(())
    }

    /// `defineClass(ids, style)`: the class nodes whose `cssClasses`
    /// contain an id take its styles (`styleClasses` itself reaches no
    /// output: `getClasses` returns the class nodes).
    pub(super) fn define_class(&mut self, ids: &[String], style: &[String]) {
        let style = crate::theme::classes::join_valid_style(style.iter().flat_map(|s| s.split(',')), &format!("classDef {}", ids.join(",")));
        for id in ids {
            for node in &mut self.classes {
                if node.css_classes.contains(id.as_str()) {
                    node.body.styles.extend(style.iter().cloned());
                }
            }
            match self.style_classes.iter_mut().find(|(i, _)| i == id) {
                Some((_, styles)) => styles.extend(style.iter().cloned()),
                None => self.style_classes.push((id.clone(), style.clone())),
            }
        }
    }

    /// Mermaid 13's class styles (`styleCache`): the declarations of every
    /// `classDef` of a class's CSS classes, wherever the `classDef` stands
    /// (12.4.1 copied them only into classes that had the CSS class when
    /// the `classDef` was read), then the class's own styles; a declaration
    /// already among the own ones is not repeated.
    fn apply_style_classes(&mut self) {
        if self.style_classes.is_empty() {
            return;
        }
        for node in &mut self.classes {
            let own = std::mem::take(&mut node.body.styles);
            let mut taken: std::collections::HashSet<String> = own.iter().map(|d| d.trim().to_owned()).collect();
            let mut styles = vec![];
            for class in node.css_classes.split_whitespace() {
                let Some((_, defs)) = self.style_classes.iter().find(|(id, _)| id == class) else {
                    continue;
                };
                for d in defs {
                    if taken.insert(d.trim().to_owned()) {
                        styles.push(d.clone());
                    }
                }
            }
            styles.extend(own);
            node.body.styles = styles;
        }
    }

    pub(super) fn set_tooltip(&mut self, ids: &str, tooltip: &str) -> Res<()> {
        for id in ids.split(',') {
            let (name, _) = self.split_class_name_and_type(id)?;
            let tooltip = self.sanitize(tooltip)?;
            if let Some(class) = self.class_mut(&name) {
                class.tooltip = Some(tooltip);
            }
        }
        Ok(())
    }

    pub(super) fn set_link(&mut self, ids: &str, link: &str, target: Option<&str>) -> Res<()> {
        for id in ids.split(',') {
            let id = if starts_with_digit(id) {
                format!("{DOM_ID_PREFIX}{id}")
            } else {
                id.to_owned()
            };
            let (name, _) = self.split_class_name_and_type(&id)?;
            if !self.class_index.contains_key(&name) {
                continue;
            }
            // Sanitized when written (`text::sanitize::checked_link`).
            let url = format_url(link);
            let link_target = if let Some(t) = target { self.sanitize(t)? } else { "_blank".to_owned() };
            let class = self.class_mut(&name).expect("checked");
            class.link = url;
            class.link_target = Some(link_target);
        }
        self.set_css_class(ids, "clickable")
    }

    /// `setClickEvent(ids, …)`: callbacks are bound only with `securityLevel:
    /// loose` and change no markup.
    pub(super) fn set_click_event(&mut self, ids: &str) -> Res<()> {
        for id in ids.split(',') {
            let (name, _) = self.split_class_name_and_type(id)?;
            if let Some(class) = self.class_mut(&name) {
                class.body.have_callback = Some(true);
            }
        }
        self.set_css_class(ids, "clickable")
    }

    pub(super) fn set_css_style(&mut self, id: &str, styles: &[String]) {
        let Some(class) = self.class_mut(id) else {
            return;
        };
        // Mermaid 13 joins the pieces of a value the split cut (D706).
        class.body.styles.extend(crate::theme::classes::join_valid_style(
            styles.iter().flat_map(|s| s.split(',')),
            &format!("style {id}"),
        ));
    }

    pub(super) fn add_namespace(&mut self, id: &str, label: Option<&str>) -> String {
        let qualified = match self.namespace_stack.last() {
            Some(prefix) if !prefix.is_empty() => format!("{prefix}.{id}"),
            _ => id.to_owned(),
        };
        self.namespace_stack.push(qualified.clone());
        let label = label.filter(|l| !l.is_empty());
        if let Some(&i) = self.namespace_index.get(&qualified) {
            let existing = &mut self.namespaces[i];
            existing.explicit = true;
            if let Some(label) = label {
                existing.label = label.to_owned();
            }
            return qualified;
        }
        let parts: Vec<&str> = qualified.split('.').collect();
        let mut ancestors: Vec<String> = Vec::with_capacity(parts.len());
        for (i, part) in parts.iter().enumerate() {
            ancestors.push(match i {
                0 => (*part).to_owned(),
                _ => format!("{}.{part}", ancestors[i - 1]),
            });
        }
        for (i, current) in ancestors.iter().enumerate() {
            let parent = i.checked_sub(1).map(|p| ancestors[p].clone());
            let leaf = i == ancestors.len() - 1;
            let node_label = match label {
                Some(l) if leaf => l.to_owned(),
                _ => parts[i].to_owned(),
            };
            match self.namespace_index.get(current) {
                None => {
                    self.namespace_counter += 1;
                    self.namespace_index.insert(current.clone(), self.namespaces.len());
                    self.namespaces.push(Namespace {
                        id: current.clone(),
                        label: node_label,
                        parent: parent.clone(),
                        explicit: leaf,
                        at: self.offset,
                    });
                }
                Some(&n) if leaf => self.namespaces[n].explicit = true,
                Some(_) => {}
            }
            // `linkParentChild`: `child.parent ??= parentId`.
            if let Some(parent) = &parent
                && let Some(&c) = self.namespace_index.get(current)
                && self.namespaces[c].parent.is_none()
                && self.namespace_index.contains_key(parent)
            {
                self.namespaces[c].parent = Some(parent.clone());
            }
        }
        qualified
    }

    pub(super) fn pop_namespace(&mut self) {
        self.namespace_stack.pop();
    }

    pub(super) fn add_classes_to_namespace(&mut self, id: &str, class_names: &[String], note_names: &[String]) -> Res<()> {
        if !self.namespace_index.contains_key(id) {
            return Ok(());
        }
        for name in class_names {
            let (class_name, _) = self.split_class_name_and_type(name)?;
            self.class_mut(&class_name).ok_or_else(|| undefined_write("parent"))?.body.parent = Some(id.to_owned());
        }
        for note_name in note_names {
            self.notes
                .iter_mut()
                .find(|n| &n.id == note_name)
                .ok_or_else(|| undefined_write("parent"))?
                .parent = Some(id.to_owned());
        }
        Ok(())
    }

    pub(super) fn set_acc_title(&mut self, text: &str) -> Res<()> {
        self.acc_title = crate::parse::common::acc_title(text);
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, text: &str) -> Res<()> {
        self.acc_description = crate::parse::common::acc_description(text);
        Ok(())
    }

    /// `new ClassMember(input, memberType)`.
    fn class_member(&self, input: &str, member_type: &'static str) -> Res<ClassMember> {
        let input = self.sanitize(input)?;
        parse_member(&input, member_type)
    }
}

#[cfg(test)]
mod tests;

//! Mermaid's `FlowDB` (`diagrams/flowchart/flowDb.ts`): the database the
//! flowchart parser fills ([`Sink`]) and `getData()`, the layout data the
//! unified renderer receives (`data4Layout`).
//!
//! Values the original would turn into something this port does not model
//! (non-string metadata fields, Object.prototype keys) are explicit errors.

pub(crate) mod agentflow;
#[cfg(test)]
pub(crate) mod tests;

use super::parser::{FlowText, Link, LinkInfo, Member, Position, Sink};
use crate::config::js;
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode, would_create_containment_cycle};
use crate::text::sanitize::{format_url, sanitize_text};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use serde_json::{Map, Value};
use std::borrow::Cow;
use zonks_num::string::trim;

const DOM_ID_PREFIX: &str = "flowchart-";

#[derive(Clone, Debug, Default)]
struct Vertex {
    id: String,
    label_type: String,
    dom_id: String,
    styles: Vec<String>,
    classes: Vec<String>,
    text: Option<String>,
    kind: Option<String>,
    dir: Option<String>,
    link: Option<String>,
    link_target: Option<String>,
    icon: Option<String>,
    form: Option<String>,
    pos: Option<String>,
    img: Option<String>,
    constraint: Option<String>,
    asset_width: Option<f64>,
    asset_height: Option<f64>,
    /// AgentFlowDB's `vertex.metadata`.
    metadata: Option<Map<String, Value>>,
    /// An embedded diagram block ([`crate::diagrams::graph::embed`]).
    embed: bool,
    /// A statement gave the vertex its own label or shape (which a block's
    /// id cannot also have).
    shaped: bool,
}

#[derive(Clone, Debug)]
struct Edge {
    start: String,
    end: String,
    kind: Option<String>,
    text: String,
    label_type: String,
    classes: Vec<String>,
    is_user_defined_id: bool,
    interpolate: Option<Value>,
    stroke: Option<String>,
    length: Option<f64>,
    id: String,
    style: Option<Vec<String>>,
    animate: Option<Value>,
    animation: Option<Value>,
}

#[derive(Clone, Debug)]
struct SubGraph {
    id: String,
    nodes: Vec<String>,
    title: String,
    classes: Vec<String>,
    dir: Option<String>,
    inherited_root_dir: bool,
    label_type: String,
    metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug)]
struct Class {
    styles: Vec<String>,
    text_styles: Vec<String>,
}

/// The flowchart database of one parse.
pub(crate) struct FlowDb<'c> {
    /// `getConfig()` during the render.
    config: Cow<'c, Value>,
    /// The parser input offset of the statement being reduced.
    offset: usize,
    /// Where each vertex, edge and subgraph id is first declared (parser
    /// input offsets).
    pub(crate) declared: HashMap<(crate::diagnostics::Element, String), usize>,
    vertex_counter: usize,
    vertices: Vec<Vertex>,
    vertex_index: HashMap<String, usize>,
    edges: Vec<Edge>,
    /// The ids of `edges`, and how many edges join each start and end.
    edge_ids: HashSet<String>,
    edge_pairs: HashMap<(String, String), usize>,
    default_interpolate: Option<Value>,
    default_style: Option<Vec<String>>,
    classes: Vec<(String, Class)>,
    sub_graphs: Vec<SubGraph>,
    sub_graph_lookup: HashMap<String, usize>,
    tooltips: HashMap<String, String>,
    sub_count: usize,
    direction: Option<String>,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    pub(crate) diagram_title: String,
    /// The embedded diagram blocks' ids, in text order.
    embeds: Vec<String>,
}

type Res<T> = Result<T, String>;

/// A block id that another statement gives its own label or shape.
fn duplicate_block_node(id: &str) -> String {
    format!(
        "Duplicate id `{id}`: it names the `mermaid {id}` block, so it cannot also be a node with its own shape or label. \
         Rename the node, or drop its shape and label to connect to the block."
    )
}

/// `txt.startsWith('"') && txt.endsWith('"')` then `substring(1, length - 1)`
/// (a lone `"` stays, as `substring` swaps reversed bounds).
fn strip_quotes(text: String) -> String {
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        text[1..text.len() - 1].to_owned()
    } else {
        text
    }
}

/// `sanitizeNodeLabelType(labelType)`.
fn sanitize_label_type(label_type: Option<&str>) -> String {
    match label_type {
        Some(t @ ("markdown" | "string" | "text")) => t.to_owned(),
        _ => "markdown".to_owned(),
    }
}

/// A shape data label (`@{ label: … }`) and its type (`shapeDataLabel`):
/// without a written `labelType`, a value in backticks (a Markdown string
/// after YAML took its quotes) is Markdown without them, and any other
/// value is plain text.
fn shape_data_label(text: String, label_type: Option<&Value>) -> (String, String) {
    match label_type {
        Some(kind) => (text, sanitize_label_type(kind.as_str())),
        None => match crate::diagrams::label::in_backticks(trim(&text)) {
            Some(inner) => (inner.to_owned(), "markdown".to_owned()),
            None => (text, "text".to_owned()),
        },
    }
}

fn is_valid_shape(shape: &str) -> bool {
    crate::diagrams::graph::measure::shape_handler(shape).is_some()
}

/// A vertex's grid placement metadata (`GRID_LAYOUT_METADATA_KEYS`).
fn grid_metadata(metadata: &Map<String, Value>) -> Map<String, Value> {
    ["row", "column", "horizontalAlign", "verticalAlign"]
        .into_iter()
        .filter_map(|k| metadata.get(k).map(|v| (k.to_owned(), v.clone())))
        .collect()
}

/// `Number(value)` for a metadata size.
fn metadata_number(value: &Value, what: &str) -> Res<f64> {
    match value {
        Value::Number(n) => Ok(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => {
            let t = trim(s);
            let plain = !t.is_empty()
                && t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == '+')
                && t.chars().filter(|&c| c == '.').count() <= 1;
            if plain {
                Ok(t.parse().unwrap_or(f64::NAN))
            } else {
                Err(format!("unsupported {what}: {value}"))
            }
        }
        Value::Bool(b) => Ok(f64::from(u8::from(*b))),
        other => Err(format!("unsupported {what}: {other}")),
    }
}

fn metadata_string(doc: &Map<String, Value>, key: &str) -> Res<Option<String>> {
    match doc.get(key) {
        v if !js::truthy_opt(v) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        // A number where Mermaid keeps the value as given (`icon: 12` draws
        // the unknown icon, probed) reads as its string; a shape number
        // throws upstream.
        Some(v @ Value::Number(_)) if key != "shape" => Ok(Some(js::string(v))),
        Some(other) => Err(format!("unsupported shape data {key}: {other}")),
        None => Ok(None),
    }
}

/// `utils.getEdgeId(from, to, {counter, prefix: 'L'})`.
fn edge_id(from: &str, to: &str, counter: usize) -> String {
    format!("L_{from}_{to}_{counter}")
}

/// An array index key as JavaScript accepts it (`String(ToUint32(s)) === s`).
fn array_index(key: &str) -> Option<usize> {
    let n: u32 = key.parse().ok()?;
    (n.to_string() == key && n != u32::MAX).then_some(n as usize)
}

/// `destructStartLink(str)`: `(type, stroke)`.
fn destruct_start_link(text: &str) -> (String, String) {
    let mut s = trim(text);
    let mut kind = "arrow_open";
    match s.chars().next() {
        Some('<') => {
            kind = "arrow_point";
            s = &s[1..];
        }
        Some('x') => {
            kind = "arrow_cross";
            s = &s[1..];
        }
        Some('o') => {
            kind = "arrow_circle";
            s = &s[1..];
        }
        _ => {}
    }
    let mut stroke = "normal";
    if s.contains('=') {
        stroke = "thick";
    }
    if s.contains('.') {
        stroke = "dotted";
    }
    (kind.to_owned(), stroke.to_owned())
}

/// `destructEndLink(str)`: `(type, stroke, length)`.
fn destruct_end_link(text: &str) -> (String, String, f64) {
    let s = trim(text);
    let units = |t: &str| t.encode_utf16().count();
    let last = s.chars().last();
    let mut line = match last {
        Some(c) => &s[..s.len() - c.len_utf8()],
        None => s,
    };
    let mut kind = "arrow_open".to_owned();
    let double = |start: char, line: &mut &str, kind: &mut String| {
        if s.starts_with(start) {
            *kind = format!("double_{kind}");
            let first = line.chars().next().map_or(0, char::len_utf8);
            *line = &line[first..];
        }
    };
    match last {
        Some('x') => {
            kind = "arrow_cross".into();
            double('x', &mut line, &mut kind);
        }
        Some('>') => {
            kind = "arrow_point".into();
            double('<', &mut line, &mut kind);
        }
        Some('o') => {
            kind = "arrow_circle".into();
            double('o', &mut line, &mut kind);
        }
        _ => {}
    }
    let mut stroke = "normal";
    let mut length = units(line) as f64 - 1.0;
    if line.starts_with('=') {
        stroke = "thick";
    }
    if line.starts_with('~') {
        stroke = "invisible";
    }
    let dots = line.chars().filter(|&c| c == '.').count();
    if dots > 0 {
        stroke = "dotted";
        length = dots as f64;
    }
    (kind, stroke.to_owned(), length)
}

impl<'c> FlowDb<'c> {
    /// A cleared database (`new FlowDB()`) for a render with `config`.
    pub(crate) fn new(config: Cow<'c, Value>) -> Self {
        Self {
            config,
            offset: 0,
            declared: HashMap::default(),
            vertex_counter: 0,
            vertices: vec![],
            vertex_index: HashMap::default(),
            edges: vec![],
            edge_ids: HashSet::default(),
            edge_pairs: HashMap::default(),
            default_interpolate: None,
            default_style: None,
            classes: vec![],
            sub_graphs: vec![],
            sub_graph_lookup: HashMap::default(),
            tooltips: HashMap::default(),
            sub_count: 0,
            direction: None,
            acc_title: String::new(),
            acc_description: String::new(),
            diagram_title: String::new(),
            embeds: vec![],
        }
    }

    /// Parses the rewritten flowchart input with its frontmatter title.
    pub(crate) fn from_input(input: &str, title: Option<&str>, config: Cow<'c, Value>) -> Result<Self, crate::diagnostics::ParseFailure> {
        let mut db = Self::new(config);
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            db.diagram_title = db.sanitize(title)?;
        }
        super::parser::parse(input, super::parser::Dialect::Flowchart, &mut db)?;
        Ok(db)
    }

    fn sanitize(&self, text: &str) -> Res<String> {
        sanitize_text(text, &self.config).map_err(String::from)
    }

    /// `getDirection()`.
    pub(crate) fn direction(&self) -> Option<&str> {
        self.direction.as_deref().map(trim)
    }

    /// `getClasses()`, for the stylesheet.
    pub(crate) fn class_defs(&self) -> Vec<crate::theme::classes::ClassDef> {
        self.classes
            .iter()
            .map(|(id, c)| crate::theme::classes::ClassDef {
                id: id.clone(),
                styles: c.styles.clone(),
                text_styles: c.text_styles.clone(),
                comma_split: false,
            })
            .collect()
    }

    fn class(&self, name: &str) -> Option<&Class> {
        self.classes.iter().find(|(n, _)| n == name).map(|(_, c)| c)
    }

    fn add_vertex(&mut self, id: &str, text_obj: Option<&FlowText>, kind: Option<&str>, style: Option<&[String]>, metadata: Option<&str>) -> Res<()> {
        if trim(id).is_empty() {
            return Ok(());
        }
        let id = id.to_owned();
        let doc = match metadata {
            None => None,
            Some(m) => {
                let yaml = if m.contains('\n') { format!("{m}\n") } else { format!("{{\n{m}\n}}") };
                Some(crate::parse::load_shape_data_yaml(&yaml)?)
            }
        };
        let doc = match doc {
            None => None,
            Some(Value::Object(map)) => Some(map),
            Some(other) => return Err(format!("unsupported shape data: {other}")),
        };
        // Metadata for a declared subgraph (`sub1@{ view: collapsed }`).
        if let (Some(&index), Some(doc)) = (self.sub_graph_lookup.get(&id), &doc) {
            let target = self.sub_graphs[index].metadata.get_or_insert_with(Map::new);
            for (k, v) in doc {
                target.insert(k.clone(), v.clone());
            }
            return Ok(());
        }
        if let Some(edge) = self.edges.iter_mut().find(|e| e.id == id) {
            if let Some(doc) = &doc {
                if let Some(v) = doc.get("animate") {
                    edge.animate = Some(v.clone());
                }
                if let Some(v) = doc.get("animation") {
                    edge.animation = Some(v.clone());
                }
                if let Some(v) = doc.get("curve") {
                    edge.interpolate = Some(v.clone());
                }
            }
            return Ok(());
        }
        let index = match self.vertex_index.get(&id) {
            Some(&i) => i,
            None => {
                self.declared
                    .entry((crate::diagnostics::Element::Node, id.clone()))
                    .or_insert(self.offset);
                self.vertices.push(Vertex {
                    id: id.clone(),
                    label_type: "text".into(),
                    dom_id: format!("{DOM_ID_PREFIX}{id}-{}", self.vertex_counter),
                    ..Vertex::default()
                });
                self.vertex_index.insert(id.clone(), self.vertices.len() - 1);
                self.vertices.len() - 1
            }
        };
        self.vertex_counter += 1;
        let shaping = text_obj.is_some()
            || kind.is_some()
            || doc
                .as_ref()
                .is_some_and(|d| ["shape", "label", "icon", "img"].iter().any(|k| d.contains_key(*k)));
        if shaping && self.vertices[index].embed {
            return Err(duplicate_block_node(&id));
        }
        self.vertices[index].shaped |= shaping;
        if let Some(text_obj) = text_obj {
            let txt = strip_quotes(self.sanitize(trim(&text_obj.text))?);
            let vertex = &mut self.vertices[index];
            vertex.label_type = text_obj.kind.to_owned();
            vertex.text = Some(txt);
        } else if self.vertices[index].text.is_none() {
            self.vertices[index].text = Some(id.clone());
        }
        let vertex = &mut self.vertices[index];
        if let Some(kind) = kind {
            vertex.kind = Some(kind.to_owned());
        }
        if let Some(style) = style {
            // Mermaid 13 joins a font list the split cut (D706).
            vertex.styles.extend(crate::theme::classes::join_style(style));
        }
        let Some(doc) = doc else {
            return Ok(());
        };
        let target = vertex.metadata.get_or_insert_with(Map::new);
        for (k, v) in &doc {
            target.insert(k.clone(), v.clone());
        }
        if let Some(shape) = metadata_string(&doc, "shape")? {
            if shape != shape.to_lowercase() || shape.contains('_') {
                return Err(format!("No such shape: {shape}. Shape names should be lowercase."));
            } else if !is_valid_shape(&shape) {
                return Err(format!("No such shape: {shape}."));
            }
            vertex.kind = Some(shape);
        }
        // A label number throws upstream (a TypeError); it is drawn as its
        // string, `0` included.
        let label = match doc.get("label") {
            Some(v @ Value::Number(_)) => {
                crate::parse::warn_non_text(&format!("shape data label {}", js::string(v)));
                Some(js::string(v))
            }
            _ => metadata_string(&doc, "label")?,
        };
        if let Some(label) = label {
            let (text, kind) = shape_data_label(label, doc.get("labelType"));
            vertex.text = Some(text);
            vertex.label_type = kind;
        }
        // `!doc.label?.trim() && vertex.text === id`: a non-nullish
        // non-string label (`0`, `false`) throws there; a number is drawn
        // as its string (see `label` above).
        let no_label = || match doc.get("label") {
            None | Some(Value::Null) => Ok(true),
            Some(Value::String(l)) => Ok(trim(l).is_empty()),
            Some(Value::Number(_)) => Ok(false),
            Some(other) => Err(format!("unsupported shape data label: {other}")),
        };
        if let Some(icon) = metadata_string(&doc, "icon")? {
            vertex.icon = Some(icon);
            if no_label()? && vertex.text.as_deref() == Some(&id) {
                vertex.text = Some(String::new());
            }
        }
        if let Some(form) = metadata_string(&doc, "form")? {
            vertex.form = Some(form);
        }
        if let Some(pos) = metadata_string(&doc, "pos")? {
            vertex.pos = Some(pos);
        }
        if let Some(img) = metadata_string(&doc, "img")? {
            vertex.img = Some(img);
            if no_label()? && vertex.text.as_deref() == Some(&id) {
                vertex.text = Some(String::new());
            }
        }
        if let Some(constraint) = metadata_string(&doc, "constraint")? {
            vertex.constraint = Some(constraint);
        }
        if js::truthy_opt(doc.get("w")) {
            vertex.asset_width = Some(metadata_number(&doc["w"], "shape data w")?);
        }
        if js::truthy_opt(doc.get("h")) {
            vertex.asset_height = Some(metadata_number(&doc["h"], "shape data h")?);
        }
        Ok(())
    }

    /// An embedded diagram block `mermaid id["title"] {…}`: a vertex of
    /// shape `embed`, titled by `title` (untitled: an empty label). A second
    /// block with its id, or a node that gives the id its own label or
    /// shape, is an error (Mermaid 13's `EMBED_DUPLICATE_ID`).
    fn add_embed(&mut self, id: &str, title: Option<&FlowText>) -> Res<()> {
        if self.embeds.iter().any(|e| e == id) {
            return Err(format!(
                "Duplicate block id `{id}`: another `mermaid {id}` block has it. Give each block its own id."
            ));
        }
        if self.vertex_index.get(id).is_some_and(|&i| self.vertices[i].shaped) {
            return Err(duplicate_block_node(id));
        }
        self.add_vertex(id, None, None, None, None)?;
        let text = match title {
            Some(title) => Some((strip_quotes(self.sanitize(trim(&title.text))?), title.kind)),
            None => None,
        };
        let vertex = &mut self.vertices[self.vertex_index[id]];
        (vertex.text, vertex.label_type) = match text {
            Some((text, kind)) => (Some(text), kind.to_owned()),
            None => (Some(String::new()), "text".to_owned()),
        };
        vertex.embed = true;
        vertex.kind = Some("embed".into());
        self.embeds.push(id.to_owned());
        Ok(())
    }

    /// The embedded blocks' ids in text order, each with whether
    /// `id@{ view: collapsed }` folds it.
    pub(crate) fn embeds(&self) -> Vec<(String, bool)> {
        self.embeds
            .iter()
            .map(|id| {
                let vertex = &self.vertices[self.vertex_index[id]];
                let folded = vertex.metadata.as_ref().and_then(|m| m.get("view")).is_some_and(|v| v == "collapsed");
                (id.clone(), folded)
            })
            .collect()
    }

    fn add_single_link(&mut self, start: &str, end: &str, link: &Link, id: Option<&str>) -> Res<()> {
        let mut edge = Edge {
            start: start.to_owned(),
            end: end.to_owned(),
            kind: None,
            text: String::new(),
            label_type: "text".into(),
            classes: vec![],
            is_user_defined_id: false,
            interpolate: self.default_interpolate.clone(),
            stroke: None,
            length: None,
            id: String::new(),
            style: None,
            animate: None,
            animation: None,
        };
        if let Some(text_obj) = &link.text {
            edge.text = strip_quotes(self.sanitize(trim(&text_obj.text))?);
            edge.label_type = sanitize_label_type(Some(text_obj.kind));
        }
        edge.kind = Some(link.info.kind.clone());
        edge.stroke = Some(link.info.stroke.clone());
        edge.length = link.info.length.map(|n| if n > 10.0 { 10.0 } else { n });
        match id {
            Some(id) if !id.is_empty() && !self.edge_ids.contains(id) => {
                edge.id = id.to_owned();
                edge.is_user_defined_id = true;
            }
            _ => {
                let existing = self.edge_pairs.get(&(edge.start.clone(), edge.end.clone())).copied().unwrap_or(0);
                let mut counter = if existing == 0 { 0 } else { existing + 1 };
                edge.id = edge_id(&edge.start, &edge.end, counter);
                // Mermaid's ids collide for `A_B --> C` and `A --> B_C`; bump only then.
                while self.edge_ids.contains(&edge.id) {
                    counter += 1;
                    edge.id = edge_id(&edge.start, &edge.end, counter);
                }
            }
        }
        let max = self.config.get("maxEdges");
        let limit = match max {
            None | Some(Value::Null) => 5000.0,
            Some(v) => js::number(v),
        };
        if (self.edges.len() as f64) < limit {
            self.declared
                .entry((crate::diagnostics::Element::Edge, edge.id.clone()))
                .or_insert(self.offset);
            self.edge_ids.insert(edge.id.clone());
            *self.edge_pairs.entry((edge.start.clone(), edge.end.clone())).or_default() += 1;
            self.edges.push(edge);
            Ok(())
        } else {
            let shown = max.map_or("undefined".to_owned(), js::string);
            Err(format!(
                "Edge limit exceeded. {} edges found, but the limit is {shown}.\n\nInitialize mermaid with maxEdges set to a higher number to allow more edges.\nYou cannot set this config via configuration inside the diagram as it is a secure config.\nYou have to call mermaid.initialize.",
                self.edges.len()
            ))
        }
    }

    fn add_link(&mut self, starts: &[String], ends: &[String], link: &Link) -> Res<()> {
        // `isLinkData(linkData) ? linkData.id.replace('@', '') : undefined`.
        let id = link.id.as_ref().map(|id| id.replacen('@', "", 1));
        for start in starts {
            for end in ends {
                // The user id goes to the last start's first end.
                let first = starts.last() == Some(start) && ends.first() == Some(end);
                let id = if first { id.as_deref() } else { None };
                self.add_single_link(start, end, link, id)?;
            }
        }
        Ok(())
    }

    /// `edges[pos]`: positions are the grammar's index tokens (`"0"`), so
    /// the original's numeric bounds check never applies; a missing edge
    /// is a `TypeError` there.
    fn edge_at(&mut self, key: &str, property: &str) -> Res<&mut Edge> {
        let missing = || format!("Cannot set properties of undefined (setting '{property}')");
        let index = array_index(key).ok_or_else(missing)?;
        self.edges.get_mut(index).ok_or_else(missing)
    }

    fn update_link_interpolate(&mut self, positions: &[Position], interpolate: &str) -> Res<()> {
        let value = Value::from(interpolate);
        for pos in positions {
            match pos {
                Position::Default => self.default_interpolate = Some(value.clone()),
                Position::Index(key) => {
                    self.edge_at(key, "interpolate")?.interpolate = Some(value.clone());
                }
            }
        }
        Ok(())
    }

    fn update_link(&mut self, positions: &[Position], style: &[String]) -> Res<()> {
        let style = &crate::theme::classes::join_style(style)[..];
        for pos in positions {
            match pos {
                Position::Default => self.default_style = Some(style.to_vec()),
                Position::Index(key) => {
                    let edge = self.edge_at(key, "style")?;
                    let mut style = style.to_vec();
                    if !style.is_empty() && !style.iter().any(|s| s.starts_with("fill")) {
                        style.push("fill:none".into());
                    }
                    edge.style = Some(style);
                }
            }
        }
        Ok(())
    }

    fn add_class(&mut self, ids: &str, style: &[String]) {
        let style: Vec<String> = style
            .join(",")
            .replace("\\,", "§§§")
            .replace(',', ";")
            .replace("§§§", ",")
            .split(';')
            .map(str::to_owned)
            .collect();
        // Mermaid 13 joins a font list the split cut (D706).
        let style = crate::theme::classes::join_style(style);
        for id in ids.split(',') {
            let index = match self.classes.iter().position(|(n, _)| n == id) {
                Some(i) => i,
                None => {
                    self.classes.push((
                        id.to_owned(),
                        Class {
                            styles: vec![],
                            text_styles: vec![],
                        },
                    ));
                    self.classes.len() - 1
                }
            };
            let class = &mut self.classes[index].1;
            for s in &style {
                if s.contains("color") {
                    class.text_styles.push(s.replacen("fill", "bgFill", 1));
                }
                class.styles.push(s.clone());
            }
        }
    }

    fn set_direction(&mut self, dir: &str) {
        let dir = trim(dir);
        let direction = if dir.contains('<') {
            "RL"
        } else if dir.contains('^') {
            "BT"
        } else if dir.contains('>') {
            "LR"
        } else if dir.contains('v') {
            "TB"
        } else {
            dir
        };
        self.direction = Some(if direction == "TD" { "TB" } else { direction }.to_owned());
    }

    fn set_class(&mut self, ids: &str, class: &str) {
        for id in ids.split(',') {
            if let Some(&i) = self.vertex_index.get(id) {
                self.vertices[i].classes.push(class.to_owned());
            }
            if let Some(edge) = self.edges.iter_mut().find(|e| e.id == id) {
                edge.classes.push(class.to_owned());
            }
            if let Some(&i) = self.sub_graph_lookup.get(id) {
                self.sub_graphs[i].classes.push(class.to_owned());
            }
        }
    }

    fn set_tooltip(&mut self, ids: &str, tooltip: &str) -> Res<()> {
        let tooltip = self.sanitize(tooltip)?;
        for id in ids.split(',') {
            self.tooltips.insert(id.to_owned(), tooltip.clone());
        }
        Ok(())
    }

    fn set_link(&mut self, ids: &str, link: &str, target: Option<&str>) -> Res<()> {
        // Sanitized when written (`text::sanitize::checked_link`).
        let url = format_url(link);
        for id in ids.split(',') {
            if let Some(&i) = self.vertex_index.get(id) {
                self.vertices[i].link = url.clone();
                self.vertices[i].link_target = target.map(str::to_owned);
            }
        }
        self.set_class(ids, "clickable");
        Ok(())
    }

    fn add_sub_graph(&mut self, id_obj: Option<&FlowText>, list: &[Member], title_obj: Option<&FlowText>, same: bool) -> Res<String> {
        // A bare `subgraph` (no id) takes a generated id and no title
        // (Mermaid 13; 12.4.1 failed reading `undefined.text`).
        let mut id = id_obj.map(|o| trim(&o.text).to_owned());
        let title_text = title_obj.map(|t| t.text.as_str());
        if same && title_text.is_some_and(|t| t.chars().any(crate::parse::js_space)) {
            id = None;
        }
        // `uniq(list.flat())`.
        let mut node_list: Vec<String> = vec![];
        let mut seen = HashSet::default();
        let mut dir = None;
        for item in list {
            let item = match item {
                Member::Dir(value) => {
                    dir = Some((*value).to_owned());
                    continue;
                }
                Member::Str(item) => item,
            };
            if trim(item).is_empty() {
                continue;
            }

            if seen.insert(item.clone()) {
                node_list.push(item.clone());
            }
        }
        let flowchart = self.config.get("flowchart");
        let inherited_root_dir = dir.is_none() && js::truthy_opt(flowchart.and_then(|f| f.get("inheritDir")));
        if inherited_root_dir {
            dir = match self.direction() {
                Some(d) => Some(d.to_owned()),
                None => match self.config.get("direction") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Some(s.clone()),
                    Some(other) => return Err(format!("unsupported direction {other}")),
                },
            };
        }
        let id = id.unwrap_or_else(|| format!("subGraph{}", self.sub_count));
        let title = self.sanitize(title_text.unwrap_or(""))?;
        self.sub_count += 1;
        let label_type = sanitize_label_type(title_obj.map(|t| t.kind));
        // `makeUniq`: members already in another subgraph move nowhere; a
        // subgraph never contains itself.
        let nodes: Vec<String> = node_list
            .into_iter()
            .filter(|n| !self.sub_graphs.iter().any(|sg| sg.nodes.contains(n)))
            .filter(|n| *n != id)
            .collect();
        let index = match self.sub_graphs.iter().position(|sg| sg.id == id) {
            Some(i) => {
                self.sub_graphs[i].nodes.extend(nodes);
                i
            }
            None => {
                self.declared
                    .entry((crate::diagnostics::Element::Subgraph, id.clone()))
                    .or_insert(self.offset);
                self.sub_graphs.push(SubGraph {
                    id: id.clone(),
                    nodes,
                    title: trim(&title).to_owned(),
                    classes: vec![],
                    dir,
                    inherited_root_dir,
                    label_type,
                    metadata: None,
                });
                self.sub_graphs.len() - 1
            }
        };
        self.sub_graph_lookup.insert(id.clone(), index);
        Ok(id)
    }

    fn compiled_styles<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for name in names {
            if let Some(class) = self.class(name) {
                out.extend(class.styles.iter().cloned());
                out = out.iter().map(|s| trim(s).to_owned()).collect();
                out.extend(class.text_styles.iter().cloned());
                out = out.iter().map(|s| trim(s).to_owned()).collect();
            }
        }
        out
    }

    /// `getTypeFromVertex(vertex)`.
    fn shape_of(vertex: &Vertex) -> String {
        if vertex.img.is_some() {
            return "imageSquare".into();
        }
        if vertex.icon.is_some() {
            return match vertex.form.as_deref() {
                Some("circle") => "iconCircle",
                Some("square") => "iconSquare",
                Some("rounded") => "iconRounded",
                _ => "icon",
            }
            .into();
        }
        match vertex.kind.as_deref() {
            Some("square") | None => "squareRect".into(),
            Some("round") => "roundedRect".into(),
            Some(other) => other.into(),
        }
    }

    /// `getData()`.
    pub(crate) fn data(&self) -> Res<LayoutData> {
        if let Some(id) = self.embeds.iter().find(|id| self.sub_graph_lookup.contains_key(*id)) {
            return Err(format!(
                "Duplicate id `{id}`: a subgraph has the id of the `mermaid {id}` block. Give the block its own id."
            ));
        }
        // Mermaid 13's `markdownAlwaysOn`: every label is Markdown.
        let always = crate::config::markdown_always_on(&self.config, "flowchart");
        let label_type = |t: &String| if always { "markdown".to_owned() } else { t.clone() };
        let config = &self.config;
        let flowchart = config.get("flowchart");
        let look = config.get("look").filter(|v| !v.is_null()).cloned();
        let sgs = &self.sub_graphs;
        let mut parent_db: HashMap<String, String> = HashMap::default();
        let mut sub_graph_db: HashSet<String> = HashSet::default();
        let mut sub_graph_parent: HashMap<String, String> = HashMap::default();
        for sg in sgs.iter().rev() {
            for child in &sg.nodes {
                if self.sub_graph_lookup.contains_key(child)
                    && !would_create_containment_cycle(child, &sg.id, |id| sub_graph_parent.get(id).map(String::as_str))
                {
                    sub_graph_parent.insert(child.clone(), sg.id.clone());
                }
            }
        }
        // Colour slots in source order: a pre-order walk of containment.
        let mut children_of: Vec<(String, Vec<String>)> = vec![];
        for sg in sgs {
            if let Some(parent) = sub_graph_parent.get(&sg.id) {
                match children_of.iter_mut().find(|(p, _)| p == parent) {
                    Some((_, c)) => c.push(sg.id.clone()),
                    None => children_of.push((parent.clone(), vec![sg.id.clone()])),
                }
            }
        }
        let mut declaration: HashMap<String, usize> = HashMap::default();
        let mut stack: Vec<(String, usize)> = vec![];
        let mut next = 0;
        for sg in sgs.iter().filter(|sg| !sub_graph_parent.contains_key(&sg.id)) {
            stack.push((sg.id.clone(), 0));
            while let Some((id, depth)) = stack.pop() {
                if depth > sgs.len() {
                    return Err("Maximum call stack size exceeded".into());
                }
                declaration.insert(id.clone(), next);
                next += 1;
                if let Some((_, children)) = children_of.iter().find(|(p, _)| *p == id) {
                    for child in children.iter().rev() {
                        stack.push((child.clone(), depth + 1));
                    }
                }
            }
        }
        let collapsed = |id: &str| {
            self.sub_graph_lookup
                .get(id)
                .and_then(|&i| sgs[i].metadata.as_ref())
                .and_then(|m| m.get("view"))
                .is_some_and(|v| v == "collapsed")
        };
        let outermost_collapsed = |id: &str| {
            let mut result = None;
            let mut seen = HashSet::default();
            let mut current = Some(id.to_owned());
            while let Some(c) = current {
                if !seen.insert(c.clone()) {
                    break;
                }
                if collapsed(&c) {
                    result = Some(c.clone());
                }
                current = sub_graph_parent.get(&c).cloned();
            }
            result
        };
        let mut hidden: HashSet<String> = HashSet::default();
        let mut collapsed_ancestor: HashMap<String, String> = HashMap::default();
        for sg in sgs {
            let Some(ancestor) = outermost_collapsed(&sg.id) else {
                continue;
            };
            if sg.id != ancestor {
                hidden.insert(sg.id.clone());
                collapsed_ancestor.insert(sg.id.clone(), ancestor.clone());
            }
            for child in &sg.nodes {
                if *child == ancestor {
                    continue;
                }
                if self.sub_graph_lookup.contains_key(child) && sub_graph_parent.get(child) != Some(&sg.id) {
                    continue;
                }
                hidden.insert(child.clone());
                collapsed_ancestor.insert(child.clone(), ancestor.clone());
            }
        }
        for sg in sgs.iter().rev() {
            if hidden.contains(&sg.id) {
                continue;
            }
            if !sg.nodes.is_empty() {
                sub_graph_db.insert(sg.id.clone());
            }
            for id in &sg.nodes {
                if !would_create_containment_cycle(id, &sg.id, |n| parent_db.get(n).map(String::as_str)) {
                    parent_db.insert(id.clone(), sg.id.clone());
                }
            }
        }
        let mut nodes: Vec<LayoutNode> = vec![];
        for sg in sgs.iter().rev() {
            if hidden.contains(&sg.id) {
                continue;
            }
            let is_collapsed = sg.metadata.as_ref().and_then(|m| m.get("view")).is_some_and(|v| v == "collapsed");
            nodes.push(LayoutNode {
                id: sg.id.clone(),
                label: sg.title.clone(),
                label_type: label_type(&sg.label_type),
                parent_id: parent_db.get(&sg.id).cloned(),
                padding: Value::from(8),
                css_styles: None,
                css_compiled_styles: self.compiled_styles(sg.classes.iter().map(String::as_str)),
                css_classes: sg.classes.join(" "),
                dir: sg.dir.clone().filter(|_| !sg.inherited_root_dir || !parent_db.contains_key(&sg.id)),
                dom_id: None,
                look: look.clone(),
                link: None,
                link_target: None,
                tooltip: None,
                icon: None,
                pos: None,
                img: None,
                asset_width: None,
                asset_height: None,
                constraint: None,
                is_group: !is_collapsed,
                shape: if is_collapsed { "collapsedGroup" } else { "rect" }.into(),
                min_width: None,
                color_index: declaration.get(&sg.id).copied(),
                metadata: if is_collapsed { None } else { sg.metadata.clone() },
                class_box: None,
                ..LayoutNode::default()
            });
        }
        let padding = match flowchart.and_then(|f| f.get("padding")) {
            v if js::truthy_opt(v) => v.cloned().unwrap(),
            _ => Value::from(8),
        };
        for vertex in &self.vertices {
            if hidden.contains(&vertex.id) {
                continue;
            }
            if let Some(node) = nodes.iter_mut().find(|n| n.id == vertex.id) {
                node.css_styles = Some(vertex.styles.clone());
                node.css_compiled_styles = self.compiled_styles(vertex.classes.iter().map(String::as_str));
                node.css_classes = vertex.classes.join(" ");
                continue;
            }
            let is_group = sub_graph_db.contains(&vertex.id);
            nodes.push(LayoutNode {
                id: vertex.id.clone(),
                label: vertex.text.clone().unwrap_or_default(),
                label_type: label_type(&vertex.label_type),
                parent_id: parent_db.get(&vertex.id).cloned(),
                padding: padding.clone(),
                css_styles: Some(vertex.styles.clone()),
                css_compiled_styles: self.compiled_styles(["default", "node"].into_iter().chain(vertex.classes.iter().map(String::as_str))),
                css_classes: format!("default {}", vertex.classes.join(" ")),
                dir: vertex.dir.clone(),
                dom_id: Some(vertex.dom_id.clone()),
                look: look.clone(),
                link: vertex.link.clone(),
                link_target: vertex.link_target.clone(),
                tooltip: self.tooltips.get(&vertex.id).cloned(),
                icon: vertex.icon.clone(),
                pos: vertex.pos.clone(),
                img: vertex.img.clone(),
                asset_width: vertex.asset_width,
                asset_height: vertex.asset_height,
                constraint: vertex.constraint.clone(),
                is_group,
                shape: if is_group { "rect".into() } else { Self::shape_of(vertex) },
                min_width: if is_group {
                    None
                } else {
                    flowchart.and_then(|f| f.get("minNodeWidth")).filter(|v| !v.is_null()).cloned()
                },
                color_index: None,
                // `pickFlowchartLayoutMetadata`: the grid's keys only.
                metadata: vertex.metadata.as_ref().map(grid_metadata).filter(|m| !m.is_empty()),
                class_box: None,
                ..LayoutNode::default()
            });
        }
        let mut edges = vec![];
        for raw in &self.edges {
            let (mut arrow_start, mut arrow_end) = ("none", "arrow_point");
            match raw.kind.as_deref() {
                Some(t @ ("arrow_point" | "arrow_circle" | "arrow_cross")) => arrow_end = t,
                Some(t @ ("double_arrow_point" | "double_arrow_circle" | "double_arrow_cross")) => {
                    arrow_start = &t["double_".len()..];
                    arrow_end = arrow_start;
                }
                _ => {}
            }
            let start = collapsed_ancestor.get(&raw.start).unwrap_or(&raw.start);
            let end = collapsed_ancestor.get(&raw.end).unwrap_or(&raw.end);
            if start == end && (collapsed_ancestor.contains_key(&raw.start) || collapsed_ancestor.contains_key(&raw.end)) {
                continue;
            }
            let mut style = self.default_style.clone().unwrap_or_default();
            if let Some(s) = &raw.style {
                style.extend(s.iter().cloned());
            }
            let invisible = raw.stroke.as_deref() == Some("invisible");
            let no_arrows = invisible || raw.kind.as_deref() == Some("arrow_open");
            let curve = [raw.interpolate.as_ref(), self.default_interpolate.as_ref()]
                .into_iter()
                .find(|v| js::truthy_opt(*v))
                .flatten()
                .or_else(|| flowchart.and_then(|f| f.get("curve")))
                .filter(|v| !v.is_null())
                .cloned();
            edges.push(LayoutEdge {
                id: raw.id.clone(),
                is_user_defined_id: raw.is_user_defined_id,
                start: start.clone(),
                end: end.clone(),
                kind: raw.kind.clone().unwrap_or_else(|| "normal".into()),
                label: raw.text.clone(),
                label_type: label_type(&raw.label_type),
                thickness: raw.stroke.clone(),
                minlen: raw.length,
                classes: if invisible {
                    String::new()
                } else {
                    "edge-thickness-normal edge-pattern-solid flowchart-link".into()
                },
                arrow_type_start: if no_arrows { "none" } else { arrow_start }.into(),
                arrow_type_end: if no_arrows { "none" } else { arrow_end }.into(),
                css_compiled_styles: self.compiled_styles(raw.classes.iter().map(String::as_str)),
                style,
                pattern: raw.stroke.clone(),
                look: look.clone(),
                animate: raw.animate.clone(),
                animation: raw.animation.clone(),
                curve,
                ..LayoutEdge::default()
            });
        }
        Ok(LayoutData { nodes, edges })
    }
}

/// FlowDB's `destructLink(str, startStr)`.
fn destruct_link(end: &str, start: Option<&str>) -> LinkInfo {
    let (kind, stroke, length) = destruct_end_link(end);
    let Some(start) = start.filter(|s| !s.is_empty()) else {
        return LinkInfo {
            kind,
            stroke,
            length: Some(length),
        };
    };
    let invalid = || LinkInfo {
        kind: "INVALID".into(),
        stroke: "INVALID".into(),
        length: None,
    };
    let (mut start_kind, start_stroke) = destruct_start_link(start);
    if start_stroke != stroke {
        return invalid();
    }
    if start_kind == "arrow_open" {
        start_kind = kind;
    } else {
        if start_kind != kind {
            return invalid();
        }
        start_kind = format!("double_{start_kind}");
    }
    if start_kind == "double_arrow" {
        start_kind = "double_arrow_point".into();
    }
    LinkInfo {
        kind: start_kind,
        stroke: start_stroke,
        length: Some(length),
    }
}

impl<'c> FlowDb<'c> {
    fn set_acc_title(&mut self, text: &str) -> Res<()> {
        self.acc_title = crate::parse::common::acc_title(text);
        Ok(())
    }

    fn set_acc_description(&mut self, text: &str) -> Res<()> {
        self.acc_description = crate::parse::common::acc_description(text);
        Ok(())
    }
}

impl Sink for FlowDb<'_> {
    fn at(&mut self, offset: usize) {
        self.offset = offset;
    }
    fn set_direction(&mut self, dir: &str) {
        FlowDb::set_direction(self, dir);
    }
    fn add_vertex(&mut self, id: &str, text: Option<&FlowText>, kind: Option<&str>, style: Option<&[String]>, shape_data: Option<&str>) -> Res<()> {
        FlowDb::add_vertex(self, id, text, kind, style, shape_data)
    }
    fn add_embed(&mut self, id: &str, title: Option<&FlowText>) -> Res<()> {
        FlowDb::add_embed(self, id, title)
    }
    fn destruct_link(&self, end: &str, start: Option<&str>) -> LinkInfo {
        destruct_link(end, start)
    }
    fn add_link(&mut self, starts: &[String], ends: &[String], link: &Link) -> Res<()> {
        FlowDb::add_link(self, starts, ends, link)
    }
    fn add_sub_graph(&mut self, id: Option<&FlowText>, members: &[Member], title: Option<&FlowText>, same: bool) -> Res<String> {
        FlowDb::add_sub_graph(self, id, members, title, same)
    }
    fn set_acc_title(&mut self, text: &str) -> Res<()> {
        FlowDb::set_acc_title(self, text)
    }
    fn set_acc_description(&mut self, text: &str) -> Res<()> {
        FlowDb::set_acc_description(self, text)
    }
    fn add_class(&mut self, ids: &str, styles: &[String]) {
        FlowDb::add_class(self, ids, styles);
    }
    fn set_class(&mut self, ids: &str, class: &str) {
        FlowDb::set_class(self, ids, class);
    }
    fn set_tooltip(&mut self, ids: &str, tooltip: &str) -> Res<()> {
        FlowDb::set_tooltip(self, ids, tooltip)
    }
    fn set_link(&mut self, ids: &str, url: &str, target: Option<&str>) -> Res<()> {
        FlowDb::set_link(self, ids, url, target)
    }
    // `setClickFun` only registers callbacks with `securityLevel: loose`;
    // they have no layout data.
    fn set_click_event(&mut self, ids: &str) {
        FlowDb::set_class(self, ids, "clickable");
    }
    fn update_link(&mut self, positions: &[Position], style: &[String]) -> Res<()> {
        FlowDb::update_link(self, positions, style)
    }
    fn update_link_interpolate(&mut self, positions: &[Position], interpolate: &str) -> Res<()> {
        FlowDb::update_link_interpolate(self, positions, interpolate)
    }
    fn add_global(&mut self, _: &[Member]) -> Res<()> {
        Err("`global` is an agentflow statement".into())
    }
    fn add_connector(&mut self, _: &FlowText, _: &FlowText) -> Res<String> {
        Err("`connector` is an agentflow statement".into())
    }
}

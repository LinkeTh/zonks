//! Mermaid's `AgentFlowDB` (`agentflowDb.ts`), a fork of `FlowDB`: the
//! methods it shares are FlowDB's (delegated); the ones it changes
//! (`addVertex`, `addSubGraph`, `destructLink`, `getData`) and adds
//! (`addGlobal`, `addConnector`) are ported here. The editor mappings and
//! diagnostics have no layout data; `updateLinkInterpolate`'s bounds check
//! is for numeric positions, which the grammar never passes.
use super::{FlowDb, Map, Res, SubGraph, Value, Vertex, metadata_string, sanitize_label_type, shape_data_label, strip_quotes, trim};
use crate::config::js;
use crate::diagrams::flowchart::parser::{FlowText, Link, LinkInfo, Member, Position, Sink};
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

const DOM_ID_PREFIX: &str = "agentflow-";

/// `SHAPE_ALIASES`.
fn resolve_alias(shape: &str) -> &str {
    match shape {
        "task" => "roundedRect",
        "tool" => "subroutine",
        "input" => "lean-right",
        "decision" => "diamond",
        "refdoc" => "lin-doc",
        "action" => "hexagon",
        "round" => "rect",
        other => other,
    }
}

const REMOVED_SHAPES: &[&str] = &[
    "doc",
    "stadium",
    "terminal",
    "circle",
    "trapezoid",
    "inv_trapezoid",
    "inv-trapezoid",
    "doublecircle",
    "double-circle",
    "typeDeclaration",
    "procs",
    "lean_left",
    "lean-left",
    "in-out",
    "cylinder",
    "ellipse",
    "odd",
    "tag-rect",
    "tagged-rectangle",
    "delay",
    "half-rounded-rectangle",
    "lin-rect",
    "lined-rectangle",
    "win-pane",
    "window-pane",
    "curv-trap",
    "curved-trapezoid",
];

const ALLOWED_SHAPES: &[&str] = &[
    "roundedRect",
    "subroutine",
    "subprocess",
    "subproc",
    "framed-rectangle",
    "lean-right",
    "diamond",
    "lin-doc",
    "lined-document",
    "hexagon",
    "hex",
    "connector",
    "collapsedGroup",
];

const SUBROUTINE_ALIASES: &[&str] = &["subroutine", "subprocess", "subproc", "framed-rectangle", "tool"];

/// `KIND_SLOT` (seven kinds).
const KINDS: &[&str] = &["tool", "task", "decision", "input", "refdoc", "connector", "action"];

/// `stripPrototypeKeys(value)`.
fn strip_prototype_keys(value: Value) -> Value {
    match value {
        Value::Array(a) => Value::Array(a.into_iter().map(strip_prototype_keys).collect()),
        Value::Object(m) => Value::Object(
            m.into_iter()
                .filter(|(k, _)| !matches!(k.as_str(), "__proto__" | "constructor" | "prototype"))
                .map(|(k, v)| (k, strip_prototype_keys(v)))
                .collect(),
        ),
        other => other,
    }
}

/// `stripLineTrailingCommas`: a multi-line `@{ … }` body without the
/// commas that end its lines. Commas inside quoted scalars, flow
/// collections and block scalar content stay; a comma right before a
/// line-trailing `#` comment counts as trailing.
fn strip_line_trailing_commas(body: &str) -> String {
    let (mut single, mut double, mut flow_depth) = (false, false, 0usize);
    let mut block_scalar_indent: Option<usize> = None;
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut out: Vec<String> = vec![];
    for line in body.split('\n') {
        if let Some(block) = block_scalar_indent {
            if line.trim().is_empty() || indent(line) > block {
                out.push(line.to_owned());
                continue;
            }
            block_scalar_indent = None;
        }
        // Scan the line, noting where a `#` comment starts.
        let mut comment_start = None;
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let ch = bytes[i];
            if double {
                if ch == b'\\' {
                    i += 1;
                } else if ch == b'"' {
                    double = false;
                }
            } else if single {
                if ch == b'\'' {
                    single = false;
                }
            } else if ch == b'"' {
                double = true;
            } else if ch == b'\'' {
                single = true;
            } else if ch == b'#' && (i == 0 || matches!(bytes[i - 1], b' ' | b'\t')) {
                comment_start = Some(i);
                break;
            } else if matches!(ch, b'[' | b'{') {
                flow_depth += 1;
            } else if matches!(ch, b']' | b'}') {
                flow_depth = flow_depth.saturating_sub(1);
            }
            i += 1;
        }
        if single || double || flow_depth > 0 {
            out.push(line.to_owned());
            continue;
        }
        let (code, comment) = line.split_at(comment_start.unwrap_or(line.len()));
        if opens_block_scalar(code) {
            block_scalar_indent = Some(indent(line));
            out.push(line.to_owned());
            continue;
        }
        let kept = code.trim_end_matches([' ', '\t']);
        let code = match kept.strip_suffix(',') {
            Some(before) => format!("{before}{}", &code[kept.len()..]),
            None => code.to_owned(),
        };
        out.push(code + comment);
    }
    out.join("\n")
}

/// `/:\s*[>|][\d+-]*\s*$/`: `key: |` or `key: >` opens a block scalar.
fn opens_block_scalar(code: &str) -> bool {
    let code = code.trim_end();
    let code = code.trim_end_matches(|c: char| c.is_ascii_digit() || c == '+' || c == '-');
    code.strip_suffix(['>', '|']).is_some_and(|rest| rest.trim_end().ends_with(':'))
}

pub(crate) struct AgentflowDb<'c> {
    pub(crate) flow: FlowDb<'c>,
    globals: Vec<String>,
    /// Connector ids (`connectors`), in declaration order.
    connectors: Vec<String>,
    /// Whether the reserved id `connectors` was written as a node.
    reserved_mentioned: bool,
}

impl<'c> AgentflowDb<'c> {
    pub(crate) fn new(config: Cow<'c, Value>) -> Self {
        Self {
            flow: FlowDb::new(config),
            globals: vec![],
            connectors: vec![],
            reserved_mentioned: false,
        }
    }

    /// Parses the rewritten agentflow input with its frontmatter title.
    pub(crate) fn from_input(input: &str, title: Option<&str>, config: Cow<'c, Value>) -> Result<Self, crate::diagnostics::ParseFailure> {
        let mut db = Self::new(config);
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            db.flow.diagram_title = db.flow.sanitize(title)?;
        }
        crate::diagrams::flowchart::parser::parse(input, crate::diagrams::flowchart::parser::Dialect::Agentflow, &mut db)?;
        Ok(db)
    }

    /// `addVertex(id, textObj, type, style, classes, dir, props, metadata)`.
    fn add_vertex(&mut self, id: &str, text_obj: Option<&FlowText>, kind: Option<&str>, style: Option<&[String]>, metadata: Option<&str>) -> Res<()> {
        if trim(id).is_empty() {
            return Ok(());
        }
        let id = id.to_owned();
        let doc = match metadata {
            None => None,
            Some(m) => {
                let yaml = if m.contains('\n') { format!("{m}\n") } else { format!("{{\n{m}\n}}") };
                // `yaml.load(...) ?? {}`, retried once without the commas
                // that end a multi-line body's lines (D464); a retry that
                // fails reports the first error.
                let loaded = crate::parse::load_shape_data_yaml(&yaml).or_else(|e| {
                    let stripped = strip_line_trailing_commas(m);
                    if !m.contains('\n') || stripped == m {
                        return Err(e);
                    }
                    crate::parse::load_shape_data_yaml(&format!("{stripped}\n")).map_err(|_| e)
                })?;
                let loaded = if loaded.is_null() { Value::Object(Map::new()) } else { loaded };
                Some(strip_prototype_keys(loaded))
            }
        };
        let mut doc = match doc {
            None => None,
            Some(Value::Object(map)) => Some(map),
            Some(other) => return Err(format!("unsupported shape data: {other}")),
        };
        // The shape alias, the authored name kept for the lowercase rule.
        let mut authored = None;
        if let Some(d) = doc.as_mut()
            && let Some(Value::String(shape)) = d.get("shape").cloned()
        {
            authored = Some(shape.clone());
            let resolved = resolve_alias(&shape);
            if resolved != shape {
                d.insert("shape".into(), Value::from(resolved));
            }
        }
        let f = &mut self.flow;
        if let (Some(&index), Some(doc)) = (f.sub_graph_lookup.get(&id), &doc) {
            let target = f.sub_graphs[index].metadata.get_or_insert_with(Map::new);
            for (k, v) in doc {
                target.insert(k.clone(), v.clone());
            }
            return Ok(());
        }
        if self.connectors.contains(&id)
            && let Some(doc) = &doc
        {
            let index = f.vertex_index[&id];
            let target = f.vertices[index].metadata.get_or_insert_with(Map::new);
            for (k, v) in doc {
                target.insert(k.clone(), v.clone());
            }
            return Ok(());
        }
        if id == "connectors" {
            self.reserved_mentioned = true;
            return Ok(());
        }
        if let Some(edge) = f.edges.iter_mut().find(|e| e.id == id) {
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
        let index = match f.vertex_index.get(&id) {
            Some(&i) => i,
            None => {
                f.declared.entry((crate::diagnostics::Element::Node, id.clone())).or_insert(f.offset);
                f.vertices.push(Vertex {
                    id: id.clone(),
                    label_type: "text".into(),
                    dom_id: format!("{DOM_ID_PREFIX}{id}-{}", f.vertex_counter),
                    ..Vertex::default()
                });
                f.vertex_index.insert(id.clone(), f.vertices.len() - 1);
                f.vertices.len() - 1
            }
        };
        f.vertex_counter += 1;
        if let Some(text_obj) = text_obj {
            let txt = strip_quotes(f.sanitize(trim(&text_obj.text))?);
            let vertex = &mut f.vertices[index];
            vertex.label_type = text_obj.kind.to_owned();
            vertex.text = Some(txt);
        } else if f.vertices[index].text.is_none() {
            f.vertices[index].text = Some(id.clone());
        }
        let vertex = &mut f.vertices[index];
        if let Some(kind) = kind {
            vertex.kind = Some(kind.to_owned());
        }
        if let Some(style) = style {
            vertex.styles.extend(style.iter().cloned());
        }
        let Some(doc) = doc else {
            return Ok(());
        };
        let target = vertex.metadata.get_or_insert_with(Map::new);
        for (k, v) in &doc {
            target.insert(k.clone(), v.clone());
        }
        if js::truthy_opt(doc.get("shape")) {
            let shape = match authored {
                Some(a) => a,
                None => return Err(format!("No such shape: {}.", doc["shape"])),
            };
            if shape != shape.to_lowercase() || shape.contains('_') {
                return Err(format!("No such shape: {shape}. Shape names should be lowercase."));
            }
            let resolved = metadata_string(&doc, "shape")?.unwrap_or_default();
            if !super::is_valid_shape(&resolved) {
                return Err(format!("No such shape: {resolved}."));
            }
            vertex.kind = Some(resolved);
        }
        if js::truthy_opt(doc.get("label")) {
            let label = metadata_string(&doc, "label")?.unwrap_or_default();
            let (label, kind) = shape_data_label(label, doc.get("labelType"));
            let label = sanitize_text(&label, &f.config)?;
            let vertex = &mut f.vertices[index];
            vertex.text = Some(label);
            vertex.label_type = kind;
        }
        Ok(())
    }

    /// `addSubGraph(_id, list, _title, type)`.
    fn add_sub_graph(&mut self, id_obj: Option<&FlowText>, list: &[Member], title_obj: Option<&FlowText>, same: bool) -> Res<String> {
        let f = &mut self.flow;
        let mut id = id_obj.map(|t| trim(&t.text).to_owned());
        let title_text = title_obj.map(|t| t.text.as_str());
        if same && title_text.is_some_and(|t| !t.is_empty() && t.chars().any(crate::parse::js_space)) {
            id = None;
        }
        let mut node_list: Vec<String> = vec![];
        let mut seen = HashSet::new();
        let mut dir = None;
        for item in list {
            let item = match item {
                Member::Dir(value) => {
                    dir = Some((*value).to_owned());
                    continue;
                }
                Member::Str(item) => item.clone(),
            };
            if trim(&item).is_empty() {
                continue;
            }

            if seen.insert(item.clone()) {
                node_list.push(item);
            }
        }
        let inherited_root_dir = dir.is_none() && js::truthy_opt(f.config.get("flowchart").and_then(|c| c.get("inheritDir")));
        if inherited_root_dir {
            dir = match f.direction() {
                Some(d) => Some(d.to_owned()),
                None => f.config.get("direction").and_then(Value::as_str).map(str::to_owned),
            };
        }
        let id = id.unwrap_or_else(|| format!("subGraph{}", f.sub_count));
        let title = f.sanitize(title_text.unwrap_or(""))?;
        f.sub_count += 1;
        let label_type = sanitize_label_type(title_obj.map(|t| t.kind));
        let globals = self.globals.clone();
        let nodes: Vec<String> = node_list
            .into_iter()
            .filter(|n| *n != id && !globals.contains(n))
            // `makeUniq`: members of another flow stay there.
            .filter(|n| !f.sub_graphs.iter().any(|sg| sg.nodes.contains(n)))
            .collect();
        let index = match f.sub_graphs.iter().position(|sg| sg.id == id) {
            Some(i) => {
                let existing = &mut f.sub_graphs[i];
                for n in nodes {
                    if !existing.nodes.contains(&n) {
                        existing.nodes.push(n);
                    }
                }
                let title = trim(&title).to_owned();
                if !title.is_empty() {
                    existing.title = title;
                }
                if dir.is_some() && (!inherited_root_dir || existing.inherited_root_dir || existing.dir.is_none()) {
                    existing.dir = dir;
                    existing.inherited_root_dir = inherited_root_dir;
                }
                i
            }
            None => {
                f.declared.entry((crate::diagnostics::Element::Subgraph, id.clone())).or_insert(f.offset);
                f.sub_graphs.push(SubGraph {
                    id: id.clone(),
                    nodes,
                    title: trim(&title).to_owned(),
                    classes: vec![],
                    dir,
                    inherited_root_dir,
                    label_type,
                    metadata: None,
                });
                f.sub_graphs.len() - 1
            }
        };
        f.sub_graph_lookup.insert(id.clone(), index);
        Ok(id)
    }

    /// `addGlobal(list)`.
    fn add_global(&mut self, list: &[Member]) {
        for item in list {
            if let Member::Str(s) = item {
                let id = trim(s).to_owned();
                if !id.is_empty() && !self.globals.contains(&id) {
                    self.globals.push(id);
                }
            }
        }
        let globals = self.globals.clone();
        for sg in &mut self.flow.sub_graphs {
            sg.nodes.retain(|n| !globals.contains(n));
        }
    }

    /// `addConnector(textObj, titleObj)`.
    fn add_connector(&mut self, text_obj: &FlowText, title_obj: &FlowText) -> Res<String> {
        let id = trim(&text_obj.text).to_owned();
        if id.is_empty() {
            return Ok(String::new());
        }
        let title = trim(&title_obj.text).to_owned();
        let resolved = if title.is_empty() { id.clone() } else { self.flow.sanitize(&title)? };
        let f = &mut self.flow;
        f.declared.entry((crate::diagnostics::Element::Node, id.clone())).or_insert(f.offset);
        if !self.connectors.contains(&id) {
            // `connectors.set` and `vertices.set` (a vertex of the same id
            // is replaced in place).
            let vertex = Vertex {
                id: id.clone(),
                label_type: "text".into(),
                dom_id: format!("{DOM_ID_PREFIX}{id}-{}", f.vertex_counter),
                text: Some(resolved),
                ..Vertex::default()
            };
            match f.vertex_index.get(&id) {
                Some(&i) => f.vertices[i] = vertex,
                None => {
                    f.vertices.push(vertex);
                    f.vertex_index.insert(id.clone(), f.vertices.len() - 1);
                }
            }
            self.connectors.push(id.clone());
            f.vertex_counter += 1;
        } else if !title.is_empty() {
            let i = f.vertex_index[&id];
            f.vertices[i].text = Some(resolved);
        }
        Ok(id)
    }

    /// `destructLink(_str, _startStr)` (no start arrow heads).
    fn destruct_link(end: &str, start: Option<&str>) -> LinkInfo {
        let s = trim(end);
        let units: Vec<char> = s.chars().collect();
        let last = units.last().copied();
        let mut line: String = units[..units.len().saturating_sub(1)].iter().collect();
        let mut kind = "arrow_open";
        match last {
            Some('x') => kind = "arrow_cross",
            Some('>') => kind = "arrow_point",
            Some('-' | '.') => line = s.to_owned(),
            _ => {}
        }
        let mut stroke = "normal";
        let mut length = line.encode_utf16().count() as f64 - 1.0;
        let dots = line.chars().filter(|&c| c == '.').count();
        if dots > 0 {
            stroke = "dotted";
            length = dots as f64;
        }
        if let Some(start) = start.filter(|s| !s.is_empty()) {
            let start_stroke = if start.trim().contains('.') { "dotted" } else { "normal" };
            if start_stroke != stroke {
                return LinkInfo {
                    kind: "INVALID".into(),
                    stroke: "INVALID".into(),
                    length: None,
                };
            }
        }
        LinkInfo {
            kind: kind.into(),
            stroke: stroke.into(),
            length: Some(length),
        }
    }

    fn kind_of(&self, id: &str) -> Option<&'static str> {
        if self.connectors.iter().any(|c| c == id) {
            return Some("connector");
        }
        let v = self.flow.vertices.get(*self.flow.vertex_index.get(id)?)?;
        let raw = v.kind.as_deref();
        if raw.is_some_and(|k| SUBROUTINE_ALIASES.contains(&k)) {
            return Some("tool");
        }
        Some(match raw.map(resolve_alias) {
            Some("hexagon" | "hex") => "action",
            Some("lean-right" | "lean_right") => "input",
            Some("lin-doc" | "lined-document") => "refdoc",
            Some("diamond") => "decision",
            _ => "task",
        })
    }

    /// `getData()`.
    pub(crate) fn data(&self) -> Res<LayoutData> {
        let f = &self.flow;
        let config = &f.config;
        let look = config.get("look").filter(|v| !v.is_null()).cloned();
        let sgs = &f.sub_graphs;
        let mut hidden: HashSet<String> = HashSet::new();
        let mut ancestor_of: HashMap<String, String> = HashMap::new();
        /// The descendants of collapsed group `ancestor`, depth first in
        /// containment order, on an explicit stack of the groups being
        /// walked (each with its next child), so depth is not bounded by the
        /// call stack.
        fn collect(
            f: &FlowDb<'_>,
            ancestor: &str,
            seen: &mut HashSet<String>,
            hidden: &mut HashSet<String>,
            ancestor_of: &mut HashMap<String, String>,
        ) {
            let mut stack: Vec<(usize, usize)> = vec![];
            if seen.insert(ancestor.to_owned())
                && let Some(&i) = f.sub_graph_lookup.get(ancestor)
            {
                stack.push((i, 0));
            }
            while let Some((i, next)) = stack.last_mut() {
                let Some(child) = f.sub_graphs[*i].nodes.get(*next) else {
                    stack.pop();
                    continue;
                };
                *next += 1;
                if child == ancestor || seen.contains(child) {
                    continue;
                }
                hidden.insert(child.clone());
                ancestor_of.insert(child.clone(), ancestor.to_owned());
                seen.insert(child.clone());
                if let Some(&j) = f.sub_graph_lookup.get(child) {
                    stack.push((j, 0));
                }
            }
        }
        let collapsed = |sg: &SubGraph| sg.metadata.as_ref().and_then(|m| m.get("view")).is_some_and(|v| v == "collapsed");
        for sg in sgs {
            if collapsed(sg) && !hidden.contains(&sg.id) {
                collect(f, &sg.id, &mut HashSet::new(), &mut hidden, &mut ancestor_of);
            }
        }
        let mut parent_db: HashMap<String, String> = HashMap::new();
        let mut sub_graph_db: HashSet<String> = HashSet::new();
        for sg in sgs.iter().rev() {
            if hidden.contains(&sg.id) {
                continue;
            }
            if !sg.nodes.is_empty() {
                sub_graph_db.insert(sg.id.clone());
            }
            for id in &sg.nodes {
                // A parent that would close a containment cycle is refused.
                let mut seen = HashSet::new();
                let mut current = Some(sg.id.clone());
                let mut cycle = false;
                while let Some(c) = current {
                    if !seen.insert(c.clone()) {
                        break;
                    }
                    if c == *id {
                        cycle = true;
                        break;
                    }
                    current = parent_db.get(&c).cloned();
                }
                if !cycle {
                    parent_db.insert(id.clone(), sg.id.clone());
                }
            }
        }
        let mut nodes: Vec<LayoutNode> = vec![];
        for sg in sgs.iter().rev() {
            if hidden.contains(&sg.id) {
                continue;
            }
            let is_collapsed = collapsed(sg);
            let metadata = if is_collapsed {
                let mut m = sg.metadata.clone().unwrap_or_default();
                m.insert("containerType".into(), Value::from("flow"));
                Some(m)
            } else {
                sg.metadata.clone()
            };
            nodes.push(LayoutNode {
                id: sg.id.clone(),
                label: sg.title.clone(),
                label_type: sg.label_type.clone(),
                parent_id: parent_db.get(&sg.id).cloned(),
                padding: Value::from(8),
                css_compiled_styles: f.compiled_styles(sg.classes.iter().map(String::as_str)),
                css_classes: sg.classes.join(" "),
                dir: sg.dir.clone().filter(|_| !sg.inherited_root_dir || !parent_db.contains_key(&sg.id)),
                look: look.clone(),
                is_group: !is_collapsed,
                shape: if is_collapsed { "collapsedGroup" } else { "flowGroup" }.into(),
                metadata,
                ..LayoutNode::default()
            });
        }
        let padding = match config.pointer("/flowchart/padding") {
            v if js::truthy_opt(v) => v.cloned().unwrap(),
            _ => Value::from(8),
        };
        for vertex in &f.vertices {
            if hidden.contains(&vertex.id) {
                continue;
            }
            if let Some(node) = nodes.iter_mut().find(|n| n.id == vertex.id) {
                node.css_styles = Some(vertex.styles.clone());
                node.css_compiled_styles = f.compiled_styles(vertex.classes.iter().map(String::as_str));
                node.css_classes = vertex.classes.join(" ");
                continue;
            }
            let is_group = sub_graph_db.contains(&vertex.id);
            let shape = if is_group {
                "rect".to_owned()
            } else {
                match vertex.kind.as_deref().map(resolve_alias) {
                    Some("square") | None => "squareRect".into(),
                    Some("round") => "roundedRect".into(),
                    Some(other) => other.into(),
                }
            };
            nodes.push(LayoutNode {
                id: vertex.id.clone(),
                label: vertex.text.clone().unwrap_or_default(),
                label_type: vertex.label_type.clone(),
                parent_id: parent_db.get(&vertex.id).cloned(),
                padding: padding.clone(),
                css_styles: Some(vertex.styles.clone()),
                css_compiled_styles: f.compiled_styles(["default", "node"].into_iter().chain(vertex.classes.iter().map(String::as_str))),
                css_classes: format!("default {}", vertex.classes.join(" ")),
                dir: vertex.dir.clone(),
                dom_id: Some(vertex.dom_id.clone()),
                look: look.clone(),
                link: vertex.link.clone(),
                link_target: vertex.link_target.clone(),
                tooltip: f.tooltips.get(&vertex.id).cloned(),
                is_group,
                shape,
                wrapping_width: if is_group {
                    None
                } else {
                    config.pointer("/agentflow/wrappingWidth").filter(|v| !v.is_null()).cloned()
                },
                min_width: if is_group {
                    None
                } else {
                    config.pointer("/agentflow/minNodeWidth").filter(|v| !v.is_null()).cloned()
                },
                metadata: vertex.metadata.clone(),
                ..LayoutNode::default()
            });
        }
        let mut edges = vec![];
        for raw in &f.edges {
            let start = ancestor_of.get(&raw.start).unwrap_or(&raw.start);
            let end = ancestor_of.get(&raw.end).unwrap_or(&raw.end);
            if start == end && raw.start != raw.end {
                continue;
            }
            let (mut arrow_start, mut arrow_end) = ("none", "arrow_point");
            match raw.kind.as_deref() {
                Some(t @ ("arrow_point" | "arrow_circle" | "arrow_cross" | "arrow_hierarchy")) => arrow_end = t,
                Some(t @ ("double_arrow_point" | "double_arrow_circle" | "double_arrow_cross")) => {
                    arrow_start = &t["double_".len()..];
                    arrow_end = arrow_start;
                }
                _ => {}
            }
            let mut style = f.default_style.clone().unwrap_or_default();
            if let Some(s) = &raw.style {
                style.extend(s.iter().cloned());
            }
            let invisible = raw.stroke.as_deref() == Some("invisible");
            let no_arrows = invisible || raw.kind.as_deref() == Some("arrow_open");
            let curve = [raw.interpolate.as_ref(), f.default_interpolate.as_ref()]
                .into_iter()
                .find(|v| js::truthy_opt(*v))
                .flatten()
                .or_else(|| config.pointer("/flowchart/curve"))
                .filter(|v| !v.is_null())
                .cloned();
            edges.push(LayoutEdge {
                id: raw.id.clone(),
                is_user_defined_id: raw.is_user_defined_id,
                start: start.clone(),
                end: end.clone(),
                kind: raw.kind.clone().unwrap_or_else(|| "normal".into()),
                label: raw.text.clone(),
                label_type: raw.label_type.clone(),
                thickness: raw.stroke.clone(),
                minlen: raw.length,
                classes: if invisible {
                    String::new()
                } else {
                    "edge-thickness-normal edge-pattern-solid flowchart-link".into()
                },
                arrow_type_start: if no_arrows { "none" } else { arrow_start }.into(),
                arrow_type_end: if no_arrows { "none" } else { arrow_end }.into(),
                css_compiled_styles: f.compiled_styles(raw.classes.iter().map(String::as_str)),
                style,
                pattern: raw.stroke.clone(),
                look: look.clone(),
                animate: raw.animate.clone(),
                animation: raw.animation.clone(),
                curve,
                ..LayoutEdge::default()
            });
        }
        // `normaliseNodeShapes`.
        for node in nodes.iter_mut().filter(|n| !n.is_group) {
            if node.shape.is_empty() || node.shape == "squareRect" || node.shape == "rect" {
                node.shape = "roundedRect".into();
            }
            if REMOVED_SHAPES.contains(&node.shape.as_str()) || !ALLOWED_SHAPES.contains(&node.shape.as_str()) {
                node.shape = "roundedRect".into();
            }
        }
        // `assignColorSlots`: containers by declaration order (a pre-order
        // walk of containment), the other nodes by kind class.
        let mut child_containers: Vec<(String, Vec<String>)> = vec![];
        for sg in sgs {
            if let Some(parent) = parent_db.get(&sg.id) {
                match child_containers.iter_mut().find(|(p, _)| p == parent) {
                    Some((_, c)) => c.push(sg.id.clone()),
                    None => child_containers.push((parent.clone(), vec![sg.id.clone()])),
                }
            }
        }
        let mut order: HashMap<String, usize> = HashMap::new();
        /// Numbers `id`'s containers in pre-order (on an explicit stack, so
        /// depth is not bounded by the call stack).
        fn walk(id: &str, order: &mut HashMap<String, usize>, children: &[(String, Vec<String>)]) {
            let mut stack = vec![id.to_owned()];
            while let Some(id) = stack.pop() {
                if order.contains_key(&id) {
                    continue;
                }
                let n = order.len();
                if let Some((_, c)) = children.iter().find(|(p, _)| *p == id) {
                    stack.extend(c.iter().rev().cloned());
                }
                order.insert(id, n);
            }
        }
        for sg in sgs {
            if !parent_db.contains_key(&sg.id) {
                walk(&sg.id, &mut order, &child_containers);
            }
        }
        let palette = config
            .pointer("/themeVariables/borderColorArray")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let slots = (palette.saturating_sub(KINDS.len())).max(1);
        // `containerColors` (no colour theme): the groups take the container
        // colours in order, from the first.
        let colour_theme = matches!(config.get("theme").and_then(Value::as_str), Some("redux-color" | "redux-dark-color"));
        let containers = (!colour_theme).then(|| crate::diagrams::graph::paint::container_colors(config)).flatten();
        let mut fallback = order.len();
        for node in &mut nodes {
            if node.is_group || node.shape == "collapsedGroup" {
                let n = match order.get(&node.id) {
                    Some(&n) => n,
                    None => {
                        fallback += 1;
                        fallback - 1
                    }
                };
                node.color_index = Some(match containers {
                    Some(count) => n % count,
                    None => {
                        let slot = KINDS.len() + n % slots;
                        if palette > 0 { slot % palette } else { slot }
                    }
                });
                continue;
            }
            if let Some(kind) = self.kind_of(&node.id) {
                let classes = format!("{} af-kind-{kind}", node.css_classes);
                node.css_classes = classes.split_whitespace().collect::<Vec<_>>().join(" ");
            }
        }
        // The reserved `connectors` id makes no node, so its edges have no
        // end there (Mermaid 12.4.1 and 13, `AGENTFLOW_RESERVED_ID`): they
        // are left out where the layout would fail.
        let ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        let before = edges.len();
        edges.retain(|e: &LayoutEdge| ids.contains(e.start.as_str()) && ids.contains(e.end.as_str()));
        let claimed = f.sub_graph_lookup.contains_key("connectors") || self.connectors.iter().any(|c| c == "connectors");
        if (self.reserved_mentioned && !claimed) || edges.len() < before {
            crate::engine::warn(
                crate::engine::WarningKind::IgnoredStatement,
                "`connectors` is a reserved id: the node is left out of the diagram, and so are its edges; use another id",
            );
        }
        Ok(LayoutData { nodes, edges })
    }
}

impl Sink for AgentflowDb<'_> {
    fn at(&mut self, offset: usize) {
        self.flow.at(offset);
    }
    fn set_direction(&mut self, dir: &str) {
        self.flow.set_direction(dir);
    }
    fn add_vertex(&mut self, id: &str, text: Option<&FlowText>, kind: Option<&str>, style: Option<&[String]>, shape_data: Option<&str>) -> Res<()> {
        AgentflowDb::add_vertex(self, id, text, kind, style, shape_data)
    }
    fn destruct_link(&self, end: &str, start: Option<&str>) -> LinkInfo {
        AgentflowDb::destruct_link(end, start)
    }
    fn add_link(&mut self, starts: &[String], ends: &[String], link: &Link) -> Res<()> {
        Sink::add_link(&mut self.flow, starts, ends, link)
    }
    fn add_sub_graph(&mut self, id: Option<&FlowText>, members: &[Member], title: Option<&FlowText>, same: bool) -> Res<String> {
        AgentflowDb::add_sub_graph(self, id, members, title, same)
    }
    fn set_acc_title(&mut self, text: &str) -> Res<()> {
        Sink::set_acc_title(&mut self.flow, text)
    }
    fn set_acc_description(&mut self, text: &str) -> Res<()> {
        Sink::set_acc_description(&mut self.flow, text)
    }
    fn add_class(&mut self, ids: &str, styles: &[String]) {
        Sink::add_class(&mut self.flow, ids, styles);
    }
    fn set_class(&mut self, ids: &str, class: &str) {
        Sink::set_class(&mut self.flow, ids, class);
    }
    fn set_tooltip(&mut self, ids: &str, tooltip: &str) -> Res<()> {
        Sink::set_tooltip(&mut self.flow, ids, tooltip)
    }
    fn set_link(&mut self, ids: &str, url: &str, target: Option<&str>) -> Res<()> {
        Sink::set_link(&mut self.flow, ids, url, target)
    }
    fn set_click_event(&mut self, ids: &str) {
        self.flow.set_click_event(ids);
    }
    fn update_link(&mut self, positions: &[Position], style: &[String]) -> Res<()> {
        Sink::update_link(&mut self.flow, positions, style)
    }
    fn update_link_interpolate(&mut self, positions: &[Position], interpolate: &str) -> Res<()> {
        Sink::update_link_interpolate(&mut self.flow, positions, interpolate)
    }
    fn add_global(&mut self, members: &[Member]) -> Res<()> {
        AgentflowDb::add_global(self, members);
        Ok(())
    }
    fn add_connector(&mut self, text: &FlowText, title: &FlowText) -> Res<String> {
        AgentflowDb::add_connector(self, text, title)
    }
}

use crate::text::sanitize::sanitize_text;

#[cfg(test)]
mod tests;

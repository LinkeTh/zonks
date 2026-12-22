//! Mermaid's `MindmapDB` (`mindmapDb.ts`): the node tree and `getData()`.
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode};
use crate::text::sanitize::sanitize_text;
use serde_json::Value;

type Res<T> = Result<T, String>;

pub(crate) const DEFAULT: u8 = 0;
const ROUNDED_RECT: u8 = 1;
const RECT: u8 = 2;
const CIRCLE: u8 = 3;
const CLOUD: u8 = 4;
const BANG: u8 = 5;
const HEXAGON: u8 = 6;
/// `MAX_SECTIONS` (`svgDraw.ts`).
const MAX_SECTIONS: usize = 12;

#[derive(Clone, Debug)]
pub(crate) struct MindmapNode {
    pub(crate) id: usize,
    /// The authored id (`placementId` in the grid's placement map).
    pub(crate) node_id: String,
    pub(crate) level: usize,
    pub(crate) descr: String,
    pub(crate) kind: u8,
    pub(crate) children: Vec<usize>,
    pub(crate) width: Value,
    pub(crate) padding: f64,
    pub(crate) is_root: bool,
    pub(crate) icon: Option<String>,
    pub(crate) class: Option<String>,
    pub(crate) section: Option<usize>,
    /// The parser input offset of the node's statement (diagnostics).
    pub(crate) at: usize,
}

#[derive(Debug)]
pub(crate) struct MindmapDb<'c> {
    config: &'c Value,
    pub(crate) nodes: Vec<MindmapNode>,
    base_level: Option<usize>,
}

impl<'c> MindmapDb<'c> {
    pub(crate) fn new(config: &'c Value) -> Self {
        Self {
            config,
            nodes: vec![],
            base_level: None,
        }
    }

    pub(crate) fn from_input(input: &str, config: &'c Value) -> Result<Self, crate::diagnostics::ParseFailure> {
        let mut db = Self::new(config);
        super::parser::parse(input, &mut db)?;
        Ok(db)
    }

    fn parent(&self, level: usize) -> Option<usize> {
        (0..self.nodes.len()).rev().find(|&i| self.nodes[i].level < level)
    }

    /// `addNode(level, id, descr, type)`; `at` is the parser input offset of
    /// the node (diagnostics).
    pub(super) fn add_node(&mut self, level: usize, id: &str, descr: &str, kind: u8, at: usize) -> Res<()> {
        let mut level = level as i64;
        let is_root;
        if self.nodes.is_empty() {
            self.base_level = Some(level as usize);
            level = 0;
            is_root = true;
        } else {
            level -= self.base_level.unwrap_or(0) as i64;
            is_root = false;
        }
        if level < 0 {
            return Err("mindmap nodes left of the root are not implemented".into());
        }
        let level = level as usize;
        let mindmap = self.config.get("mindmap");
        let mut padding = crate::config::number_or(mindmap.and_then(|m| m.get("padding")), 10.0);
        if matches!(kind, ROUNDED_RECT | RECT | HEXAGON) {
            padding *= 2.0;
        }
        let node = MindmapNode {
            id: self.nodes.len(),
            node_id: sanitize_text(id, self.config)?,
            level,
            descr: sanitize_text(descr, self.config)?,
            kind,
            children: vec![],
            // A value that is not a number is the default.
            width: mindmap
                .and_then(|m| m.get("maxNodeWidth"))
                .filter(|v| v.is_number())
                .cloned()
                .unwrap_or(Value::from(200)),
            padding,
            is_root,
            icon: None,
            class: None,
            section: None,
            at,
        };
        // `count++` counts every node, also one that fails below.
        match self.parent(level) {
            Some(p) => {
                let id = node.id;
                self.nodes.push(node);
                self.nodes[p].children.push(id);
            }
            None if is_root => self.nodes.push(node),
            None => {
                return Err(format!("There can be only one root. No parent could be found for (\"{}\")", node.descr));
            }
        }
        Ok(())
    }

    /// `getType(startStr, endStr)`.
    pub(super) fn get_type(start: &str, end: &str) -> u8 {
        match start {
            "[" => RECT,
            "(" => {
                if end == ")" {
                    ROUNDED_RECT
                } else {
                    CLOUD
                }
            }
            "((" => CIRCLE,
            ")" => CLOUD,
            "))" => BANG,
            "{{" => HEXAGON,
            _ => DEFAULT,
        }
    }

    /// `decorateNode({icon, class})`.
    pub(super) fn decorate_node(&mut self, icon: Option<&str>, class: Option<&str>) -> Res<()> {
        let Some(node) = self.nodes.last_mut() else {
            return Err("a mindmap decoration before any node".into());
        };
        if let Some(icon) = icon.filter(|i| !i.is_empty()) {
            node.icon = Some(sanitize_text(icon, self.config)?);
        }
        if let Some(class) = class.filter(|c| !c.is_empty()) {
            node.class = Some(sanitize_text(class, self.config)?);
        }
        Ok(())
    }

    fn assign_sections(&mut self, node: usize, section: Option<usize>, depth: usize, by_depth: bool) {
        self.nodes[node].section = if self.nodes[node].level == 0 {
            None
        } else if by_depth {
            Some((depth - 1) % (MAX_SECTIONS - 1))
        } else {
            section
        };
        let root = self.nodes[node].level == 0;
        for (index, child) in self.nodes[node].children.clone().into_iter().enumerate() {
            let s = if root { Some(index % (MAX_SECTIONS - 1)) } else { section };
            self.assign_sections(child, s, depth + 1, by_depth);
        }
    }

    fn shape(&self, kind: u8) -> &'static str {
        let theme = self.config.get("theme").and_then(Value::as_str).unwrap_or("").to_lowercase();
        match kind {
            CIRCLE => "mindmapCircle",
            RECT => "rect",
            ROUNDED_RECT => "rounded",
            CLOUD => "cloud",
            BANG => "bang",
            HEXAGON => "hexagon",
            DEFAULT if theme.contains("redux") => "rounded",
            DEFAULT => "defaultMindmapNode",
            _ => "rect",
        }
    }

    /// The parser input offset where the layout element `id` of `kind` is
    /// declared: a node (by its index) or the edge to a child (by the
    /// child's).
    pub(crate) fn declared_at(&self, kind: crate::diagnostics::Element, id: &str) -> Option<usize> {
        let index = match kind {
            crate::diagnostics::Element::Node => id,
            crate::diagnostics::Element::Edge => id.strip_prefix("edge_")?.rsplit_once('_')?.1,
            crate::diagnostics::Element::Subgraph => return None,
        };
        self.nodes.get(index.parse::<usize>().ok()?).map(|n| n.at)
    }

    fn flatten(&self, node: usize, out: &mut Vec<LayoutNode>) {
        let n = &self.nodes[node];
        let mut classes = vec!["mindmap-node".to_owned()];
        if n.is_root {
            classes.push("section-root".into());
            classes.push("section--1".into());
        } else if let Some(s) = n.section {
            classes.push(format!("section-{s}"));
        }
        if let Some(c) = &n.class {
            classes.push(c.clone());
        }
        out.push(LayoutNode {
            id: n.id.to_string(),
            placement_id: Some(n.node_id.clone()),
            dom_id: Some(format!("node_{}", n.id)),
            label: n.descr.clone(),
            label_type: crate::config::label_type(crate::config::markdown_always_on(self.config, "mindmap")),
            shape: self.shape(n.kind).into(),
            // `labelHelper` wraps at `node.width || …`.
            wrapping_width: crate::config::js::truthy(&n.width).then(|| n.width.clone()),
            padding: Value::from(n.padding),
            node_type: Some(n.kind),
            css_classes: classes.join(" "),
            css_styles: Some(vec![]),
            center_label: true,
            look: self.config.get("look").cloned(),
            icon: n.icon.clone(),
            ..LayoutNode::default()
        });
        for &c in &n.children {
            self.flatten(c, out);
        }
    }

    fn edges(&self, node: usize, out: &mut Vec<LayoutEdge>) {
        let n = &self.nodes[node];
        for &c in &n.children {
            let child = &self.nodes[c];
            let mut classes = "edge".to_owned();
            if let Some(s) = child.section {
                classes.push_str(&format!(" section-edge-{s}"));
            }
            classes.push_str(&format!(" edge-depth-{}", n.level + 1));
            out.push(LayoutEdge {
                id: format!("edge_{}_{}", n.id, child.id),
                start: n.id.to_string(),
                end: child.id.to_string(),
                kind: "normal".into(),
                thickness: Some("normal".into()),
                look: self.config.get("look").cloned(),
                classes,
                // Mermaid passes `[edge.style]` with `style` undefined; the
                // intent is no style.
                style: vec![],
                ..LayoutEdge::default()
            });
            self.edges(c, out);
        }
    }

    /// `getData()`'s nodes and edges.
    pub(crate) fn data(&mut self) -> LayoutData {
        if self.nodes.is_empty() {
            return LayoutData {
                nodes: vec![],
                edges: vec![],
            };
        }
        let by_depth = self.config.pointer("/mindmap/colorBy").and_then(Value::as_str) == Some("depth");
        self.assign_sections(0, None, 0, by_depth);
        let mut nodes = vec![];
        let mut edges = vec![];
        self.flatten(0, &mut nodes);
        self.edges(0, &mut edges);
        LayoutData { nodes, edges }
    }
}

#[cfg(test)]
mod tests;

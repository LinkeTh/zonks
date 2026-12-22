//! Mermaid's `blockDB.ts`: the parsed statements become a tree of blocks
//! (`populateBlockDatabase`), edges, class definitions and styles, with
//! Mermaid 13's model fixes (D442, D443: chains, `class` on later ids,
//! `root` as an ordinary id, reopened blocks, deferred `style`).
//!
//! JavaScript keeps each block object once and shares it between the
//! database map and its parent's `children`; here blocks live in an arena
//! and both refer to them by index.
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::HashMap;

/// A parsed statement object (`$$` of the grammar's statement rules).
#[derive(Clone, Debug, Default)]
pub(crate) struct Raw {
    pub(crate) id: Option<String>,
    pub(crate) label: Option<String>,
    pub(crate) kind: String,
    pub(crate) directions: Option<Vec<String>>,
    pub(crate) width_in_columns: Option<i64>,
    /// `space` widths.
    pub(crate) width: Option<i64>,
    pub(crate) columns: Option<i64>,
    pub(crate) children: Option<Children>,
    pub(crate) start: Option<String>,
    pub(crate) end: Option<String>,
    pub(crate) thickness: Option<String>,
    pub(crate) pattern: Option<String>,
    pub(crate) arrow_type_end: Option<String>,
    pub(crate) arrow_type_start: Option<String>,
    /// `classDef` styles, `class` names, `style` declarations.
    pub(crate) css: Option<String>,
    pub(crate) style_class: Option<String>,
    pub(crate) styles_str: Option<String>,
    /// A composite header's chain after its first block (`block:a --> b`):
    /// the edges and blocks, at the composite's own level.
    pub(crate) header_rest: Vec<Raw>,
}

/// A composite statement's `document`. Statements nest in it; dropping
/// it moves nested documents onto a stack, so a deep tree (also one a parse
/// error leaves half built) is dropped without recursion.
#[derive(Clone, Debug, Default)]
pub(crate) struct Children(Vec<Item>);

impl Children {
    pub(crate) fn new(items: Vec<Item>) -> Self {
        Self(items)
    }

    /// The statements, moved out.
    pub(crate) fn into_inner(mut self) -> Vec<Item> {
        std::mem::take(&mut self.0)
    }
}

impl Drop for Children {
    fn drop(&mut self) {
        let mut documents = vec![std::mem::take(&mut self.0)];
        while let Some(items) = documents.pop() {
            for item in items {
                let raws = match item {
                    Item::One(raw) => vec![raw],
                    Item::Many(raws) => raws,
                };
                // Each statement's document is emptied before it drops.
                documents.extend(raws.into_iter().filter_map(|mut raw| raw.children.take().map(Children::into_inner)));
            }
        }
    }
}

/// An element of a `document` array: a statement or the array a
/// `nodeStatement link node` statement produces.
// Parse results only live during the parse.
#[expect(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub(crate) enum Item {
    One(Raw),
    Many(Vec<Raw>),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Block {
    pub(crate) id: String,
    pub(crate) label: Option<String>,
    pub(crate) kind: String,
    pub(crate) directions: Option<Vec<String>>,
    pub(crate) width_in_columns: Option<i64>,
    pub(crate) columns: Option<i64>,
    pub(crate) children: Vec<usize>,
    pub(crate) classes: Option<Vec<String>>,
    pub(crate) styles: Option<Vec<String>>,
    pub(crate) color_index: Option<usize>,
    /// `size` (set by the measurement and the layout).
    pub(crate) size: Option<Size>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Size {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Edge {
    pub(crate) id: String,
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) label: String,
    pub(crate) thickness: String,
    pub(crate) pattern: String,
    pub(crate) arrow_type_end: String,
    pub(crate) arrow_type_start: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ClassDef {
    pub(crate) styles: Vec<String>,
    pub(crate) text_styles: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct BlockDb<'c> {
    pub(crate) blocks: Vec<Block>,
    pub(crate) by_id: HashMap<String, usize>,
    pub(crate) edges: Vec<Edge>,
    edge_count: HashMap<String, usize>,
    pub(crate) classes: Vec<(String, ClassDef)>,
    /// Classes named for ids not declared yet (D442).
    pending_classes: HashMap<String, Vec<String>>,
    /// The `style` statements (trimmed ids, styles), applied after every
    /// statement (D443).
    styles: Vec<(Vec<String>, String)>,
    next_color_index: usize,
    config: &'c Value,
}

pub(crate) const ROOT: usize = 0;

impl<'c> BlockDb<'c> {
    /// `clear()`.
    pub(crate) fn new(config: &'c Value) -> Self {
        let root = Block {
            id: "root".into(),
            kind: "composite".into(),
            columns: Some(-1),
            ..Block::default()
        };
        Self {
            blocks: vec![root],
            // `root` is an ordinary id (Mermaid 13, D442): the top level is
            // no block of the map.
            by_id: HashMap::new(),
            edges: vec![],
            edge_count: HashMap::new(),
            classes: vec![],
            pending_classes: HashMap::new(),
            styles: vec![],
            next_color_index: 0,
            config,
        }
    }

    fn sanitize(&self, text: &str) -> Result<String> {
        crate::text::sanitize::sanitize_text(text, self.config).map_err(anyhow::Error::new)
    }

    /// `blockDatabase.set(id, block)`: the block joins the arena and its
    /// id names it from now on. A block the id named before stays where
    /// the tree holds it (a JavaScript `Map` replaces the object the key
    /// refers to, not the object itself).
    fn set(&mut self, block: Block) -> usize {
        let i = self.blocks.len();
        self.by_id.insert(block.id.clone(), i);
        self.blocks.push(block);
        i
    }

    pub(crate) fn get(&self, id: &str) -> Option<&Block> {
        self.by_id.get(id).map(|&i| &self.blocks[i])
    }

    pub(crate) fn class(&self, id: &str) -> Option<&ClassDef> {
        self.classes.iter().find(|(k, _)| k == id).map(|(_, c)| c)
    }

    /// `addStyleClass(id, styleAttributes)`.
    fn add_style_class(&mut self, id: &str, attributes: &str) {
        if self.class(id).is_none() {
            self.classes.push((id.to_owned(), ClassDef::default()));
        }
        let class = &mut self.classes.iter_mut().find(|(k, _)| k == id).expect("class just added").1;
        // Mermaid 13 joins the pieces of a value the split cut (D706).
        for attrib in crate::theme::classes::join_valid_style(attributes.split(','), &format!("class {id}")) {
            // `attrib.replace(/([^;]*);/, '$1').trim()`: the first `;` goes.
            let fixed = match attrib.find(';') {
                Some(i) => format!("{}{}", &attrib[..i], &attrib[i + 1..]),
                None => attrib.to_owned(),
            };
            let fixed = fixed.trim_matches(crate::parse::js_space).to_owned();
            if attrib.contains("color") {
                let s1 = fixed.replacen("fill", "bgFill", 1);
                class.text_styles.push(s1.replacen("color", "fill", 1));
            }
            class.styles.push(fixed);
        }
    }

    /// `class ids name` for one trimmed id, declared now or later (Mermaid
    /// 13, D442; Mermaid 12 made a hidden block for an id not declared yet,
    /// and looked a padded id up as written).
    fn add_class(&mut self, id: &str, class: &str) {
        match self.by_id.get(id) {
            Some(&i) => self.blocks[i].classes.get_or_insert_with(Vec::new).push(class.to_owned()),
            None => self.pending_classes.entry(id.to_owned()).or_default().push(class.to_owned()),
        }
    }

    /// The classes named before `id` was declared.
    fn take_classes(&mut self, id: &str) -> Option<Vec<String>> {
        self.pending_classes.remove(id)
    }

    /// The statements, then every `style` statement (Mermaid 13 applies
    /// them after all statements, D443).
    pub(crate) fn set_hierarchy(&mut self, document: Vec<Item>) -> Result<()> {
        self.populate(document, ROOT)?;
        self.apply_styles();
        Ok(())
    }

    /// Each `style` in order replaces its blocks' styles with its text split
    /// at `,` and joined back where that cut a value (`addStyle2Node`, D706); ids no statement declares are skipped with
    /// one warning listing them, where Mermaid 12 threw a `TypeError`.
    fn apply_styles(&mut self) {
        let mut unknown: Vec<String> = vec![];
        for (ids, styles) in std::mem::take(&mut self.styles) {
            for id in ids {
                match self.by_id.get(&id) {
                    Some(&i) if !styles.is_empty() => {
                        // Mermaid 13 joins the pieces of a value the split cut (D706).
                        let joined = crate::theme::classes::join_valid_style(styles.split(','), &format!("style {id}"));
                        self.blocks[i].styles = Some(joined);
                    }
                    Some(_) => {}
                    None if !unknown.contains(&id) => unknown.push(id),
                    None => {}
                }
            }
        }
        if !unknown.is_empty() {
            crate::engine::warn(
                crate::engine::WarningKind::UnknownTarget,
                format!("`style` names ids no block declares: {}; they are not styled", unknown.join(", ")),
            );
        }
    }

    /// `populateBlockDatabase` with Mermaid 13's model fixes (D442): every
    /// block sits where its id first appears and a later mention merges
    /// into it; a later `block:id … end` makes it a composite and appends
    /// its children. The recursion into a composite's statements runs on an
    /// explicit stack, so nesting depth is not bounded by the call stack.
    fn populate(&mut self, list: Vec<Item>, parent: usize) -> Result<()> {
        let mut stack = vec![(flat(list), parent)];
        loop {
            let Some((statements, parent)) = stack.last_mut() else {
                return Ok(());
            };
            let parent = *parent;
            let Some(raw) = statements.next() else {
                stack.pop();
                continue;
            };
            if let Some((target, nested)) = self.statement(raw, parent)? {
                stack.push((flat(nested), target));
            }
        }
    }

    /// One statement at the level of block `parent`: the composite block
    /// and its statements when it opens one.
    fn statement(&mut self, mut raw: Raw, parent: usize) -> Result<Option<(usize, Vec<Item>)>> {
        if let Some(label) = &raw.label
            && !label.is_empty()
        {
            raw.label = Some(self.sanitize(label)?);
        }
        let id = raw.id.clone().context("block without an id");
        match raw.kind.as_str() {
            "classDef" => {
                self.add_style_class(&id?, raw.css.as_deref().unwrap_or(""));
                return Ok(None);
            }
            "applyClass" => {
                let class = raw.style_class.as_deref().unwrap_or("");
                for one in id?.split(',').map(|s| s.trim_matches(crate::parse::js_space)).filter(|s| !s.is_empty()) {
                    self.add_class(one, class);
                }
                return Ok(None);
            }
            "applyStyles" => {
                let ids = id?
                    .split(',')
                    .map(|s| s.trim_matches(crate::parse::js_space))
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                self.styles.push((ids, raw.styles_str.unwrap_or_default()));
                return Ok(None);
            }
            "column-setting" => {
                self.blocks[parent].columns = Some(raw.columns.unwrap_or(-1));
                return Ok(None);
            }
            "edge" => {
                let base = id?;
                let count = self.edge_count.get(&base).copied().unwrap_or(0) + 1;
                self.edge_count.insert(base.clone(), count);
                self.edges.push(Edge {
                    id: format!("{count}-{base}"),
                    start: raw.start.context("edge start")?,
                    end: raw.end.context("edge end")?,
                    label: raw.label.unwrap_or_default(),
                    thickness: raw.thickness.unwrap_or_default(),
                    pattern: raw.pattern.unwrap_or_default(),
                    arrow_type_end: raw.arrow_type_end.unwrap_or_default(),
                    arrow_type_start: raw.arrow_type_start.unwrap_or_default(),
                });
                return Ok(None);
            }
            "space" => {
                // The space statement stays in the map under its generated
                // id; its copies, one per cell, are the children.
                let id = id?;
                let index = self.set(Block {
                    id: id.clone(),
                    label: raw.label,
                    kind: raw.kind,
                    ..Block::default()
                });
                for j in 0..raw.width.unwrap_or(1) {
                    let mut copy = self.blocks[index].clone();
                    copy.id = format!("{id}-{j}");
                    let c = self.set(copy);
                    self.blocks[parent].children.push(c);
                }
                return Ok(None);
            }
            _ => {}
        }
        let id = id?;
        let composite = raw.kind == "composite";
        if raw.label.as_deref().is_none_or(str::is_empty) {
            raw.label = Some(if composite { String::new() } else { id.clone() });
        }
        let index = match self.by_id.get(&id).copied() {
            None => {
                let color_index = composite.then(|| self.next_color());
                let classes = self.take_classes(&id);
                let i = self.set(Block {
                    id: id.clone(),
                    label: raw.label.clone(),
                    kind: raw.kind.clone(),
                    directions: raw.directions.clone(),
                    width_in_columns: raw.width_in_columns,
                    columns: raw.columns,
                    color_index,
                    classes,
                    ..Block::default()
                });
                self.blocks[parent].children.push(i);
                i
            }
            Some(i) => {
                // A later type other than `na` and a label other than the
                // id win; span and directions stay the first's.
                if raw.kind != "na" {
                    self.blocks[i].kind = raw.kind.clone();
                }
                if raw.label.as_deref() != Some(id.as_str()) {
                    self.blocks[i].label = raw.label.clone();
                }
                if composite && self.blocks[i].color_index.is_none() {
                    self.blocks[i].color_index = Some(self.next_color());
                }
                i
            }
        };
        // The rest of a composite header's chain (`block:a --> b`) stands
        // at this level, before the composite's statements.
        for rest in std::mem::take(&mut raw.header_rest) {
            self.statement(rest, parent)?;
        }
        Ok(raw.children.take().map(|nested| (index, nested.into_inner())))
    }

    fn next_color(&mut self) -> usize {
        self.next_color_index += 1;
        self.next_color_index - 1
    }
}

/// `.flat()`: one level.
fn flat(list: Vec<Item>) -> std::vec::IntoIter<Raw> {
    list.into_iter()
        .flat_map(|item| match item {
            Item::One(raw) => vec![raw],
            Item::Many(raws) => raws,
        })
        .collect::<Vec<Raw>>()
        .into_iter()
}

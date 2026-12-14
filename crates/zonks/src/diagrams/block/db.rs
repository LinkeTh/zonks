//! Mermaid's `blockDB.ts`: the parsed statements become a tree of blocks
//! (`populateBlockDatabase`), edges, class definitions and styles.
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
            by_id: HashMap::from([("root".to_owned(), ROOT)]),
            edges: vec![],
            edge_count: HashMap::new(),
            classes: vec![],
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
        for attrib in attributes.split(',') {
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

    /// `addStyle2Node(id, styles)`.
    fn add_style_to_node(&mut self, id: &str, styles: &str) -> Result<()> {
        // `blockDatabase.get(id)!`: an unknown id throws.
        let &i = self
            .by_id
            .get(id)
            .with_context(|| format!("Cannot set properties of undefined (setting 'styles') for {id}"))?;
        self.blocks[i].styles = Some(styles.split(',').map(str::to_owned).collect());
        Ok(())
    }

    /// `setCssClass(itemIds, cssClassName)`.
    fn set_css_class(&mut self, ids: &str, class: &str) -> Result<()> {
        for id in ids.split(',') {
            let i = match self.by_id.get(id) {
                Some(&i) => i,
                None => {
                    let trimmed = id.trim_matches(crate::parse::js_space).to_owned();
                    // A padded id (`class a, b c`) is looked up as is; its
                    // trimmed form names a new block even where that id
                    // exists. The block it replaces stays in the tree
                    // without the class.
                    self.set(Block {
                        id: trimmed,
                        kind: "na".into(),
                        ..Block::default()
                    })
                }
            };
            self.blocks[i].classes.get_or_insert_with(Vec::new).push(class.to_owned());
        }
        Ok(())
    }

    /// `setHierarchy(blocks)`.
    pub(crate) fn set_hierarchy(&mut self, document: Vec<Item>) -> Result<()> {
        self.populate(document, ROOT)
    }

    /// `populateBlockDatabase(blockList, parent)`. Its recursion into a
    /// composite's statements runs on an explicit stack of levels (each with
    /// its statements left, its children so far and the statement whose
    /// statements it is populating), in the same order, so nesting depth is
    /// not bounded by the call stack.
    fn populate(&mut self, list: Vec<Item>, parent: usize) -> Result<()> {
        /// A statement whose nested statements are being populated: what
        /// remains of it once they are.
        struct Rest {
            index: Option<usize>,
            id: String,
            space: bool,
            width: i64,
        }
        struct Level {
            list: std::vec::IntoIter<Raw>,
            parent: usize,
            children: Vec<usize>,
            rest: Option<Rest>,
        }
        // `.flat()`: one level.
        let flat = |list: Vec<Item>| {
            list.into_iter()
                .flat_map(|item| match item {
                    Item::One(raw) => vec![raw],
                    Item::Many(raws) => raws,
                })
                .collect::<Vec<Raw>>()
                .into_iter()
        };
        let mut levels = vec![Level {
            list: flat(list),
            parent,
            children: vec![],
            rest: None,
        }];
        loop {
            let level = levels.last_mut().expect("a level");
            let Some(mut raw) = level.list.next() else {
                let done = levels.pop().expect("a level");
                self.blocks[done.parent].children = done.children;
                let Some(level) = levels.last_mut() else {
                    return Ok(());
                };
                let rest = level.rest.take().expect("the populated statement");
                self.finish_statement(rest.index, &rest.id, rest.space, rest.width, &mut level.children)?;
                continue;
            };
            if let Some(label) = &raw.label
                && !label.is_empty()
            {
                raw.label = Some(self.sanitize(label)?);
            }
            let id = || raw.id.clone().context("block without an id");
            match raw.kind.as_str() {
                "classDef" => {
                    self.add_style_class(&id()?, raw.css.as_deref().unwrap_or(""));
                    continue;
                }
                "applyClass" => {
                    self.set_css_class(&id()?, raw.style_class.as_deref().unwrap_or(""))?;
                    continue;
                }
                "applyStyles" => {
                    if let Some(styles) = raw.styles_str.as_deref().filter(|s| !s.is_empty()) {
                        self.add_style_to_node(&id()?, styles)?;
                    }
                    continue;
                }
                "column-setting" => {
                    self.blocks[level.parent].columns = Some(raw.columns.unwrap_or(-1));
                    continue;
                }
                "edge" => {
                    let base = id()?;
                    let count = self.edge_count.get(&base).copied().unwrap_or(0) + 1;
                    self.edge_count.insert(base.clone(), count);
                    // A chained edge starts at `undefined`: never drawn.
                    let Some(start) = raw.start.clone() else {
                        continue;
                    };
                    self.edges.push(Edge {
                        id: format!("{count}-{base}"),
                        start,
                        end: raw.end.clone().context("edge end")?,
                        label: raw.label.clone().unwrap_or_default(),
                        thickness: raw.thickness.clone().unwrap_or_default(),
                        pattern: raw.pattern.clone().unwrap_or_default(),
                        arrow_type_end: raw.arrow_type_end.clone().unwrap_or_default(),
                        arrow_type_start: raw.arrow_type_start.clone().unwrap_or_default(),
                    });
                    continue;
                }
                _ => {}
            }
            // `undefined`: the head of a chained edge or an edge header.
            let id = raw.id.clone().unwrap_or_else(|| "undefined".into());
            if raw.label.as_deref().is_none_or(str::is_empty) {
                raw.label = Some(if raw.kind == "composite" || raw.id.is_none() {
                    String::new()
                } else {
                    id.clone()
                });
            }
            let existing = self.by_id.get(&id).copied();
            let index = match existing {
                None => {
                    let color_index = (raw.kind == "composite").then(|| {
                        self.next_color_index += 1;
                        self.next_color_index - 1
                    });
                    Some(self.set(Block {
                        id: id.clone(),
                        label: raw.label.clone(),
                        kind: raw.kind.clone(),
                        directions: raw.directions.clone(),
                        width_in_columns: raw.width_in_columns,
                        columns: raw.columns,
                        color_index,
                        ..Block::default()
                    }))
                }
                Some(i) => {
                    if raw.kind != "na" {
                        self.blocks[i].kind = raw.kind.clone();
                    }
                    if raw.label.as_deref() != Some(id.as_str()) {
                        self.blocks[i].label = raw.label.clone();
                    }
                    None
                }
            };
            let space = raw.kind == "space";
            let width = raw.width.unwrap_or(1);
            if let Some(nested) = raw.children.take() {
                // The statement object is the parent of its statements
                // (`populateBlockDatabase(block.children, block)`). A
                // redeclared block keeps its first children: the statement
                // object of the redeclaration, its `columns` and children
                // stay out of the tree, though new ids among them still
                // name blocks.
                let target = index.unwrap_or_else(|| {
                    self.blocks.push(Block {
                        id: id.clone(),
                        label: raw.label.clone(),
                        kind: raw.kind.clone(),
                        columns: raw.columns,
                        ..Block::default()
                    });
                    self.blocks.len() - 1
                });
                level.rest = Some(Rest { index, id, space, width });
                levels.push(Level {
                    list: flat(nested.into_inner()),
                    parent: target,
                    children: vec![],
                    rest: None,
                });
                continue;
            }
            self.finish_statement(index, &id, space, width, &mut level.children)?;
        }
    }

    /// The end of a populated statement: its block, or a space's copies,
    /// joins its parent's children.
    fn finish_statement(&mut self, index: Option<usize>, id: &str, space: bool, width: i64, children: &mut Vec<usize>) -> Result<()> {
        if space {
            let index = index.context("redeclared space blocks are not implemented")?;
            // The space statement itself stays in the map (its id is a
            // fresh `generateId`), its copies are the children.
            for j in 0..width {
                let mut copy = self.blocks[index].clone();
                copy.id = format!("{id}-{j}");
                copy.children = vec![];
                let c = self.set(copy);
                children.push(c);
            }
        } else if let Some(i) = index {
            children.push(i);
        }
        Ok(())
    }
}

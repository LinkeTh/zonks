//! Mermaid's `c4Db.ts`: elements, boundaries and relationships as the
//! attribute bags the parser fills.
use crate::parse::parse_int;
use anyhow::{Result, bail};
use rustc_hash::FxHashMap;
use serde_json::Value;

/// A bag value: `{ text }` (the text fields), a plain string, a number
/// (`parseInt` offsets), or the `{ key: value }` object of a `$key=value`
/// pair in a slot Mermaid stores as given (an alias, a label).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Val {
    Text(String),
    Str(String),
    Num(f64),
    /// An object, numbered: it equals only itself, as JavaScript compares
    /// objects, and reads as [`OBJECT`] where Mermaid stringifies it.
    Obj(u32),
}

/// The empty name.
impl Default for Val {
    fn default() -> Self {
        Val::Str(String::new())
    }
}

/// `String({ key: value })`.
pub(crate) const OBJECT: &str = "[object Object]";

/// An `alias` or `parentBoundary` as Mermaid compares them (`===`): a name,
/// or an object that equals only itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key<'a> {
    Name(&'a str),
    Obj(u32),
}

impl Val {
    fn key(&self) -> Option<Key<'_>> {
        match self {
            Val::Str(s) => Some(Key::Name(s)),
            Val::Obj(n) => Some(Key::Obj(*n)),
            Val::Text(_) | Val::Num(_) => None,
        }
    }
}

/// A JavaScript object's own properties in insertion order.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Bag(pub(crate) Vec<(std::borrow::Cow<'static, str>, Val)>);

/// A property name: the ones the database sets itself borrowed, others
/// (from `$key=value` pairs) owned.
fn property(key: &str) -> std::borrow::Cow<'static, str> {
    const KNOWN: &[&str] = &[
        "alias",
        "label",
        "type",
        "descr",
        "techn",
        "sprite",
        "tags",
        "link",
        "parentBoundary",
        "wrap",
        "typeC4Shape",
        "nodeType",
        "from",
        "to",
        "bgColor",
        "fontColor",
        "borderColor",
        "textColor",
        "lineColor",
        "offsetX",
        "offsetY",
    ];
    match KNOWN.iter().find(|k| **k == key) {
        Some(k) => std::borrow::Cow::Borrowed(k),
        None => std::borrow::Cow::Owned(key.to_owned()),
    }
}

impl Bag {
    pub(crate) fn get(&self, key: &str) -> Option<&Val> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub(crate) fn set(&mut self, key: &str, value: Val) {
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value,
            None => self.0.push((property(key), value)),
        }
    }
    /// `bag[key]?.text` for a `{ text }` value.
    pub(crate) fn text(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Val::Text(t)) => Some(t),
            _ => None,
        }
    }
    /// `bag[key]` as a plain string.
    pub(crate) fn str(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Val::Str(s)) => Some(s),
            _ => None,
        }
    }
    /// `bag[key]` as an identity: a plain string or an object.
    pub(crate) fn key(&self, key: &str) -> Option<Key<'_>> {
        self.get(key).and_then(Val::key)
    }
    /// A property that is set and truthy as JavaScript reads it.
    pub(crate) fn truthy(&self, key: &str) -> bool {
        match self.get(key) {
            None => false,
            Some(Val::Text(_)) => true,
            Some(Val::Str(s)) => !s.is_empty(),
            Some(Val::Num(n)) => *n != 0.0 && !n.is_nan(),
            Some(Val::Obj(_)) => true,
        }
    }
}

/// A parser attribute: positional, or a single `$key="value"`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Attr {
    Str(String),
    Kv(String, String),
}

/// The fields stored as `{ text }`.
fn text_field(key: &str) -> bool {
    matches!(key, "label" | "descr" | "techn" | "type")
}

/// `{ text }` for the text fields, else the plain value.
fn wrap(key: &str, value: &str) -> Val {
    if text_field(key) {
        Val::Text(value.to_owned())
    } else {
        Val::Str(value.to_owned())
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct C4Db {
    pub(crate) shapes: Vec<Bag>,
    pub(crate) boundaries: Vec<Bag>,
    pub(crate) rels: Vec<Bag>,
    boundary_stack: Vec<Val>,
    current_boundary: Val,
    parent_boundary: Val,
    pub(crate) title: String,
    pub(crate) acc_description: String,
    /// `setWrap(config.wrap)` (`init`): the root `wrap`.
    wrap: Option<bool>,
    pub(crate) shape_in_row: i64,
    pub(crate) boundary_in_row: i64,
    pub(crate) c4_type: String,
    /// The render's configuration, shared.
    config: std::sync::Arc<Value>,
    /// The first element and boundary per alias, valid while no bag's alias
    /// was rewritten (see `aliases_rewritten`).
    shape_index: FxHashMap<String, usize>,
    boundary_index: FxHashMap<String, usize>,
    /// A `$alias=...` pair may have rewritten a bag's alias: the indexes no
    /// longer tell the first bag of an alias, so lookups scan as Mermaid's.
    aliases_rewritten: bool,
    /// The objects made so far, which numbers the next.
    objects: u32,
}

/// The bags of each parent boundary, in creation order: `getC4ShapeArray`
/// and `getBoundaries` without a scan per boundary.
pub(crate) struct Children<'a> {
    shapes: FxHashMap<Key<'a>, Vec<usize>>,
    boundaries: FxHashMap<Key<'a>, Vec<usize>>,
}

impl<'a> Children<'a> {
    pub(crate) fn new(db: &'a C4Db) -> Self {
        fn group(bags: &[Bag]) -> FxHashMap<Key<'_>, Vec<usize>> {
            let mut map: FxHashMap<Key<'_>, Vec<usize>> = FxHashMap::default();
            for (i, bag) in bags.iter().enumerate() {
                if let Some(parent) = bag.key("parentBoundary") {
                    map.entry(parent).or_default().push(i);
                }
            }
            map
        }
        Self {
            shapes: group(&db.shapes),
            boundaries: group(&db.boundaries),
        }
    }

    /// `getC4ShapeArray(parentBoundary)`.
    pub(crate) fn shapes_in(&self, parent: Key<'a>) -> &[usize] {
        self.shapes.get(&parent).map_or(&[], Vec::as_slice)
    }

    /// `getBoundaries(parentBoundary)`.
    pub(crate) fn boundaries_in(&self, parent: Key<'a>) -> &[usize] {
        self.boundaries.get(&parent).map_or(&[], Vec::as_slice)
    }
}

impl C4Db {
    /// `clear()`, then `init`'s `setWrap(wrap)`.
    pub(crate) fn new(config: std::sync::Arc<Value>) -> Self {
        let mut global = Bag::default();
        global.set("alias", Val::Str("global".into()));
        global.set("label", Val::Text("global".into()));
        global.set("type", Val::Text("global".into()));
        global.set("parentBoundary", Val::Str(String::new()));
        // `wrap` is read for its truthiness.
        let wrap = config.get("wrap").map(crate::config::js::truthy);
        Self {
            boundaries: vec![global],
            boundary_index: FxHashMap::from_iter([("global".to_owned(), 0)]),
            boundary_stack: vec![Val::Str(String::new())],
            current_boundary: Val::Str("global".into()),
            parent_boundary: Val::Str(String::new()),
            wrap,
            shape_in_row: 4,
            boundary_in_row: 2,
            config,
            ..Self::default()
        }
    }

    fn sanitize(&self, text: &str) -> Result<String> {
        crate::text::sanitize::sanitize_text(text, &self.config)
            .map(|t| crate::text::sanitize::text_value(&t))
            .map_err(anyhow::Error::new)
    }

    /// `autoWrap()`: `undefined` when the root `wrap` is unset.
    fn auto_wrap(&self) -> Val {
        match self.wrap {
            Some(true) => Val::Str("true".into()),
            _ => Val::Str(String::new()),
        }
    }

    pub(crate) fn set_title(&mut self, text: &str) -> Result<()> {
        self.title = self.sanitize(text)?;
        Ok(())
    }

    /// `setAccDescription`: sanitized, `/\n\s+/g` to `\n`.
    pub(crate) fn set_acc_description(&mut self, text: &str) -> Result<()> {
        let s = self.sanitize(text)?;
        let mut out = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\n' && chars.peek().is_some_and(|&n| crate::parse::js_space(n)) {
                while chars.peek().is_some_and(|&n| crate::parse::js_space(n)) {
                    chars.next();
                }
                out.push('\n');
            } else {
                out.push(c);
            }
        }
        self.acc_description = out;
        Ok(())
    }

    pub(crate) fn set_c4_type(&mut self, text: &str) -> Result<()> {
        self.c4_type = self.sanitize(text)?;
        Ok(())
    }

    /// An optional slot: positional strings land as `field`, `$key` pairs
    /// as `key`.
    fn assign(bag: &mut Bag, field: &str, value: Option<&Attr>, text: bool) {
        match value {
            None => {}
            Some(Attr::Kv(k, v)) => bag.set(k, wrap(k, v)),
            Some(Attr::Str(s)) if text => bag.set(field, Val::Text(s.clone())),
            Some(Attr::Str(s)) => bag.set(field, Val::Str(s.clone())),
        }
    }

    /// `rel.techn ??= { text: '' }` style defaults for missing text slots.
    fn text_slot(bag: &mut Bag, field: &str, value: Option<&Attr>) {
        match value {
            None => {
                if bag.get(field).is_none() {
                    bag.set(field, Val::Text(String::new()));
                }
            }
            v => Self::assign(bag, field, v, true),
        }
    }

    fn object(&mut self) -> Val {
        self.objects += 1;
        Val::Obj(self.objects)
    }

    /// A positional slot Mermaid stores as given: a `$key=value` pair there
    /// stays the object `{ key: value }` (`c4Db` moves no argument).
    fn raw(&mut self, value: Option<&Attr>) -> Option<Val> {
        match value? {
            Attr::Str(s) => Some(Val::Str(s.clone())),
            Attr::Kv(..) => Some(self.object()),
        }
    }

    /// The name a lookup slot (`updateElStyle`'s element, `updateRelStyle`'s
    /// ends) compares: an object there matches nothing.
    fn name(value: Option<&Attr>) -> Option<&str> {
        match value? {
            Attr::Str(s) => Some(s),
            Attr::Kv(..) => None,
        }
    }

    /// `{ text: label }`: a missing label is empty, an object stays one.
    fn label(&mut self, value: Option<&Attr>) -> Val {
        match self.raw(value) {
            None => Val::Text(String::new()),
            Some(Val::Str(s)) => Val::Text(s),
            Some(v) => v,
        }
    }

    /// `addRel(type, from, to, label, techn, descr, sprite, tags, link)`.
    pub(crate) fn add_rel(&mut self, kind: &str, a: &[Attr]) -> Result<()> {
        let (Some(from), Some(to), Some(_)) = (a.first(), a.get(1), a.get(2)) else {
            return Ok(());
        };
        // An object end is a new relationship whose end no element or
        // boundary is: Mermaid's `drawRels` throws for it.
        let (Some(from), Some(to)) = (Self::name(Some(from)), Self::name(Some(to))) else {
            let end = |v: &Attr| Self::name(Some(v)).unwrap_or(OBJECT).to_owned();
            bail!("C4 rel \"{}\" -> \"{}\" references an unknown shape or boundary", end(from), end(to))
        };
        let (from, to) = (from.to_owned(), to.to_owned());
        let label = self.label(a.get(2));
        let index = match self
            .rels
            .iter()
            .position(|r| r.str("from") == Some(from.as_str()) && r.str("to") == Some(to.as_str()))
        {
            Some(i) => i,
            None => {
                self.rels.push(Bag::default());
                self.rels.len() - 1
            }
        };
        let wrap = self.auto_wrap();
        let rel = &mut self.rels[index];
        rel.set("type", Val::Str(kind.into()));
        rel.set("from", Val::Str(from));
        rel.set("to", Val::Str(to));
        rel.set("label", label);
        Self::text_slot(rel, "techn", a.get(3));
        Self::text_slot(rel, "descr", a.get(4));
        Self::assign(rel, "sprite", a.get(5), false);
        Self::assign(rel, "tags", a.get(6), false);
        Self::assign(rel, "link", a.get(7), false);
        rel.set("wrap", wrap);
        Ok(())
    }

    /// The element `alias` names, else a new one. An object alias is
    /// always new.
    fn element(&mut self, alias: &Val) -> usize {
        let found = match alias {
            Val::Str(alias) if self.aliases_rewritten => self.shapes.iter().position(|s| s.str("alias") == Some(alias)),
            Val::Str(alias) => self.shape_index.get(alias).copied(),
            _ => None,
        };
        found.unwrap_or_else(|| {
            let mut bag = Bag::default();
            bag.set("alias", alias.clone());
            self.shapes.push(bag);
            let i = self.shapes.len() - 1;
            if let Val::Str(alias) = alias {
                self.shape_index.entry(alias.clone()).or_insert(i);
            }
            i
        })
    }

    /// Notes a `$alias=...` pair among `a`, which rewrites a bag's alias.
    fn note_alias_pairs(&mut self, a: &[Attr]) {
        if a.iter().any(|v| matches!(v, Attr::Kv(k, _) if k == "alias")) {
            self.aliases_rewritten = true;
        }
    }

    /// `addPersonOrSystem(type, alias, label, descr, sprite, tags, link)`.
    pub(crate) fn add_person_or_system(&mut self, kind: &str, a: &[Attr]) -> Result<()> {
        let Some(alias) = self.raw(a.first()) else {
            bail!("C4 elements without an alias are not implemented");
        };
        let label = self.label(a.get(1));
        let i = self.element(&alias);
        self.note_alias_pairs(a);
        let (wrap, parent) = (self.auto_wrap(), self.current_boundary.clone());
        let bag = &mut self.shapes[i];
        bag.set("label", label);
        Self::text_slot(bag, "descr", a.get(2));
        Self::assign(bag, "sprite", a.get(3), false);
        Self::assign(bag, "tags", a.get(4), false);
        Self::assign(bag, "link", a.get(5), false);
        bag.set("typeC4Shape", Val::Text(kind.into()));
        bag.set("parentBoundary", parent);
        bag.set("wrap", wrap);
        Ok(())
    }

    /// `addContainer` and `addComponent(type, alias, label, techn, descr,
    /// sprite, tags, link)`.
    pub(crate) fn add_container(&mut self, kind: &str, a: &[Attr]) -> Result<()> {
        let Some(alias) = self.raw(a.first()) else {
            bail!("C4 elements without an alias are not implemented");
        };
        let label = self.label(a.get(1));
        let i = self.element(&alias);
        self.note_alias_pairs(a);
        let (wrap, parent) = (self.auto_wrap(), self.current_boundary.clone());
        let bag = &mut self.shapes[i];
        bag.set("label", label);
        Self::text_slot(bag, "techn", a.get(2));
        Self::text_slot(bag, "descr", a.get(3));
        Self::assign(bag, "sprite", a.get(4), false);
        Self::assign(bag, "tags", a.get(5), false);
        Self::assign(bag, "link", a.get(6), false);
        bag.set("wrap", wrap);
        bag.set("typeC4Shape", Val::Text(kind.into()));
        bag.set("parentBoundary", parent);
        Ok(())
    }

    /// The boundary `alias` names, else a new one. An object alias is
    /// always new.
    fn boundary(&mut self, alias: &Val) -> usize {
        let found = match alias {
            Val::Str(alias) if self.aliases_rewritten => self.boundaries.iter().position(|s| s.str("alias") == Some(alias)),
            Val::Str(alias) => self.boundary_index.get(alias).copied(),
            _ => None,
        };
        found.unwrap_or_else(|| {
            let mut bag = Bag::default();
            bag.set("alias", alias.clone());
            self.boundaries.push(bag);
            let i = self.boundaries.len() - 1;
            if let Val::Str(alias) = alias {
                self.boundary_index.entry(alias.clone()).or_insert(i);
            }
            i
        })
    }

    fn push_boundary(&mut self, alias: Val) {
        self.parent_boundary = self.current_boundary.clone();
        self.current_boundary = alias;
        self.boundary_stack.push(self.parent_boundary.clone());
    }

    /// `addPersonOrSystemBoundary` / `addContainerBoundary(alias, label,
    /// type, tags, link)`.
    pub(crate) fn add_boundary(&mut self, default_type: &str, a: &[Attr]) -> Result<()> {
        let Some(alias) = self.raw(a.first()) else {
            bail!("C4 boundaries without an alias are not implemented");
        };
        let label = self.label(a.get(1));
        let i = self.boundary(&alias);
        self.note_alias_pairs(a);
        let (wrap, parent) = (self.auto_wrap(), self.current_boundary.clone());
        let bag = &mut self.boundaries[i];
        bag.set("label", label);
        match a.get(2) {
            None => bag.set("type", Val::Text(default_type.into())),
            v => Self::assign(bag, "type", v, true),
        }
        Self::assign(bag, "tags", a.get(3), false);
        Self::assign(bag, "link", a.get(4), false);
        bag.set("parentBoundary", parent);
        bag.set("wrap", wrap);
        self.push_boundary(alias);
        Ok(())
    }

    /// `addDeploymentNode(nodeType, alias, label, type, descr, sprite, tags,
    /// link)`: the sprite is not kept.
    pub(crate) fn add_deployment_node(&mut self, node_type: &str, a: &[Attr]) -> Result<()> {
        let Some(alias) = self.raw(a.first()) else {
            bail!("C4 deployment nodes without an alias are not implemented");
        };
        let label = self.label(a.get(1));
        let i = self.boundary(&alias);
        self.note_alias_pairs(a);
        let (wrap, parent) = (self.auto_wrap(), self.current_boundary.clone());
        let bag = &mut self.boundaries[i];
        bag.set("label", label);
        match a.get(2) {
            None => bag.set("type", Val::Text("node".into())),
            v => Self::assign(bag, "type", v, true),
        }
        Self::text_slot(bag, "descr", a.get(3));
        Self::assign(bag, "tags", a.get(5), false);
        Self::assign(bag, "link", a.get(6), false);
        bag.set("nodeType", Val::Str(node_type.into()));
        bag.set("parentBoundary", parent);
        bag.set("wrap", wrap);
        self.push_boundary(alias);
        Ok(())
    }

    /// `popBoundaryParseStack()`.
    pub(crate) fn pop_boundary(&mut self) {
        self.current_boundary = self.parent_boundary.clone();
        self.boundary_stack.pop();
        // `pop()!` of an empty stack is `undefined` in JavaScript.
        self.parent_boundary = self.boundary_stack.pop().unwrap_or_default();
        self.boundary_stack.push(self.parent_boundary.clone());
    }

    /// `updateElStyle(type, elementName, bgColor, fontColor, borderColor,
    /// shadowing, shape, sprite, techn, legendText, legendSprite)`: values are
    /// stored as plain strings.
    pub(crate) fn update_el_style(&mut self, a: &[Attr]) -> Result<()> {
        let Some(name) = Self::name(a.first()) else {
            return Ok(());
        };
        let name = Some(name.to_owned());
        self.note_alias_pairs(&a[1..]);
        let bag = if let Some(i) = self.shapes.iter().position(|s| s.str("alias") == name.as_deref()) {
            &mut self.shapes[i]
        } else if let Some(i) = self.boundaries.iter().position(|s| s.str("alias") == name.as_deref()) {
            &mut self.boundaries[i]
        } else {
            return Ok(());
        };
        for (field, value) in [
            "bgColor",
            "fontColor",
            "borderColor",
            "shadowing",
            "shape",
            "sprite",
            "techn",
            "legendText",
            "legendSprite",
        ]
        .into_iter()
        .zip(a.iter().skip(1))
        {
            match value {
                Attr::Kv(k, v) => bag.set(k, Val::Str(v.clone())),
                Attr::Str(s) => bag.set(field, Val::Str(s.clone())),
            }
        }
        Ok(())
    }

    /// `updateRelStyle(type, from, to, textColor, lineColor, offsetX,
    /// offsetY)`: the offsets are `parseInt`ed.
    pub(crate) fn update_rel_style(&mut self, a: &[Attr]) -> Result<()> {
        let (Some(from), Some(to)) = (Self::name(a.first()), Self::name(a.get(1))) else {
            return Ok(());
        };
        let Some(rel) = self.rels.iter_mut().find(|r| r.str("from") == Some(from) && r.str("to") == Some(to)) else {
            return Ok(());
        };
        for (i, (field, int)) in [("textColor", false), ("lineColor", false), ("offsetX", true), ("offsetY", true)]
            .into_iter()
            .enumerate()
        {
            let Some(value) = a.get(i + 2) else { continue };
            let (key, v) = match value {
                Attr::Kv(k, v) => (k.as_str(), v.as_str()),
                Attr::Str(s) => (field, s.as_str()),
            };
            rel.set(key, if int { Val::Num(parse_int(v, None)) } else { Val::Str(v.to_owned()) });
        }
        Ok(())
    }

    /// `updateLayoutConfig(type, c4ShapeInRow, c4BoundaryInRow)`.
    pub(crate) fn update_layout_config(&mut self, a: &[Attr]) {
        let value = |v: Option<&Attr>| match v {
            None => f64::NAN,
            Some(Attr::Str(s)) | Some(Attr::Kv(_, s)) => parse_int(s, None),
        };
        let (shapes, boundaries) = (value(a.first()), value(a.get(1)));
        if shapes >= 1.0 {
            self.shape_in_row = shapes as i64;
        }
        if boundaries >= 1.0 {
            self.boundary_in_row = boundaries as i64;
        }
    }
}

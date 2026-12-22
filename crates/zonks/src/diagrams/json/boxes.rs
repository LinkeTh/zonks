//! From the model to what is drawn (Mermaid 13 `diagram-json/src/layout/
//! boxes.ts`): boxes of rows. A box is an object or an array; a row a key
//! (or an index) and a value. A non-empty nested value is a summary in its
//! row and a box of its own; an array whose items are all non-empty
//! objects or arrays has no box: its row fans out to one box per item. A
//! folded box (`path@{ view: collapsed }`, or deeper than
//! `json.collapseDepth`) and everything under it are left out, and its row
//! shows the collapsed marker; a folded fan-out item stays as a stub.
use super::model::{Kind, Model, ROOT_PATH, Value};

/// What a row's value is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowKind {
    String,
    Number,
    Boolean,
    Null,
    Summary,
    Empty,
    Alias,
}

impl RowKind {
    pub(super) fn class(self) -> &'static str {
        match self {
            RowKind::String => "string",
            RowKind::Number => "number",
            RowKind::Boolean => "boolean",
            RowKind::Null => "null",
            RowKind::Summary => "summary",
            RowKind::Empty => "empty",
            RowKind::Alias => "alias",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    pub(super) path: String,
    pub(super) ast: String,
    /// The key or the index; none for a top-level scalar.
    pub(super) key: Option<String>,
    pub(super) index: bool,
    /// The value's lines as drawn.
    pub(super) lines: Vec<String>,
    /// Whether the lines are kept as written (a YAML literal block).
    pub(super) multiline: bool,
    pub(super) kind: RowKind,
    /// The row stands for a YAML alias.
    pub(super) alias: bool,
    /// The text a colour swatch reads (an aliased string's own).
    pub(super) swatch_text: Option<String>,
    /// The AST ids of the boxes that draw the value.
    pub(super) children: Vec<String>,
    /// The AST ids of the drawn boxes an alias row links to.
    pub(super) aliases: Vec<String>,
    /// Every box of the value is folded: the row shows the marker.
    pub(super) folded: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct JsonBox {
    pub(super) path: String,
    pub(super) ast: String,
    pub(super) depth: usize,
    pub(super) header: Option<String>,
    pub(super) rows: Vec<Row>,
    /// A folded fan-out item: its header and the marker, no rows.
    pub(super) stub: bool,
}

/// A string as drawn: characters a line of text cannot hold (control
/// characters, DEL) as their JSON escapes.
pub(super) fn drawn(text: &str) -> String {
    if !text.chars().any(|c| c <= '\u{1f}' || c == '\u{7f}') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '\u{7f}' => out.push_str("\\u007f"),
            c if c <= '\u{1f}' => {
                let s = super::model::json_string(&c.to_string());
                out.push_str(&s[1..s.len() - 1]);
            }
            c => out.push(c),
        }
    }
    out
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// Whether an array fans out from its row: every item is non-empty and nested.
fn fans_out(value: &Value) -> bool {
    matches!(&value.kind, Kind::Array(items) if !items.is_empty() && items.iter().all(Value::nested))
}

/// A non-alias value's cell: its lines, whether kept as written, its kind.
fn cell(value: &Value) -> (Vec<String>, bool, RowKind) {
    match &value.kind {
        Kind::String { value, multiline: true } => {
            let raw = value.strip_suffix('\n').unwrap_or(value);
            (raw.split('\n').map(drawn).collect(), true, RowKind::String)
        }
        Kind::String { value, .. } => (vec![drawn(value)], false, RowKind::String),
        Kind::Number(text) => (vec![text.clone()], false, RowKind::Number),
        Kind::Bool(b) => (vec![b.to_string()], false, RowKind::Boolean),
        Kind::Null => (vec!["null".into()], false, RowKind::Null),
        Kind::Object(m) if m.is_empty() => (vec!["{ }".into()], false, RowKind::Empty),
        Kind::Object(m) => (vec![format!("{{{}}}", count(m.len(), "key"))], false, RowKind::Summary),
        Kind::Array(i) if i.is_empty() => (vec!["[ ]".into()], false, RowKind::Empty),
        Kind::Array(i) => (vec![format!("[{}]", count(i.len(), "item"))], false, RowKind::Summary),
        Kind::Alias { name, .. } => (vec![format!("*{name}")], false, RowKind::Alias),
    }
}

/// Every value by AST id.
fn by_ast<'a>(value: &'a Value, out: &mut Vec<&'a Value>) {
    out.push(value);
    match &value.kind {
        Kind::Object(m) => m.iter().for_each(|m| by_ast(&m.value, out)),
        Kind::Array(i) => i.iter().for_each(|v| by_ast(v, out)),
        _ => {}
    }
}

fn find<'a>(all: &[&'a Value], ast: &str) -> Option<&'a Value> {
    all.iter().find(|v| v.ast == ast).copied()
}

/// The row of `value`.
fn row(value: &Value, all: &[&Value], key: Option<&str>, index: bool) -> Row {
    let mut r = Row {
        path: value.path.clone(),
        ast: value.ast.clone(),
        key: key.map(|k| if index { k.to_owned() } else { drawn(k) }),
        index,
        lines: vec![],
        multiline: false,
        kind: RowKind::Alias,
        alias: false,
        swatch_text: None,
        children: vec![],
        aliases: vec![],
        folded: false,
    };
    let marked = |r: &mut Row, target: &Value, name: &str| {
        let (mut lines, multiline, kind) = cell(target);
        let marker = format!("(*{name})");
        let last = lines.last_mut().expect("a line");
        *last = if last.is_empty() { marker } else { format!("{last} {marker}") };
        r.lines = lines;
        r.multiline = multiline;
        r.kind = kind;
        r.alias = true;
        if let Kind::String { value, multiline: false } = &target.kind {
            r.swatch_text = Some(value.clone());
        }
    };
    match &value.kind {
        Kind::Alias { name, target, scalar } => {
            if let Some(scalar) = scalar {
                marked(&mut r, scalar, name);
            } else {
                match find(all, target).filter(|t| !matches!(t.kind, Kind::Alias { .. })) {
                    Some(t) if !t.nested() => marked(&mut r, t, name),
                    Some(t) => {
                        r.lines = vec![format!("*{name}")];
                        r.alias = true;
                        r.aliases = vec![t.ast.clone()];
                    }
                    None => {
                        r.lines = vec![format!("*{name}")];
                        r.alias = true;
                    }
                }
            }
        }
        _ => {
            let (lines, multiline, kind) = cell(value);
            r.lines = lines;
            r.multiline = multiline;
            r.kind = kind;
        }
    }
    r
}

/// A box still to add.
#[derive(Clone)]
struct Pending<'a> {
    value: &'a Value,
    depth: usize,
    name: String,
    header: Option<String>,
    open: bool,
    stub: bool,
}

/// The boxes that draw a row's value.
fn boxes_of<'a>(value: &'a Value, depth: usize, name: &str, header: &str) -> Vec<Pending<'a>> {
    if !value.nested() {
        return vec![];
    }
    if let (true, Kind::Array(items)) = (fans_out(value), &value.kind) {
        return items
            .iter()
            .enumerate()
            .map(|(i, item)| Pending {
                value: item,
                depth,
                name: i.to_string(),
                header: Some(format!("{name}[{i}]")),
                open: false,
                stub: false,
            })
            .collect();
    }
    vec![Pending {
        value,
        depth,
        name: name.to_owned(),
        header: Some(header.to_owned()),
        open: false,
        stub: false,
    }]
}

/// What folds.
struct Folds<'m> {
    folded: &'m [String],
    expanded: &'m [String],
    depth: Option<f64>,
}

impl Folds<'_> {
    fn deep(&self, b: &Pending) -> bool {
        self.depth.is_some_and(|d| b.depth as f64 > d) && !b.open
    }
    fn folds(&self, b: &Pending, value: &Value) -> bool {
        self.folded.contains(&value.ast) || self.folded.contains(&b.value.ast) || self.deep(b)
    }
    fn stubs(&self, b: &Pending, value: &Value) -> bool {
        !std::ptr::eq(b.value, value) && self.folded.contains(&b.value.ast) && !self.folded.contains(&value.ast) && !self.deep(b)
    }
}

/// The rows of `b` and the boxes they lead to, in row order.
fn rows<'a>(b: &Pending<'a>, f: &Folds, all: &[&Value]) -> (Vec<Row>, Vec<Pending<'a>>) {
    let mut next = vec![];
    let mut joined = |mut r: Row, of: &'a Value, children: Vec<Pending<'a>>| {
        let total = children.len();
        let kept: Vec<Pending<'a>> = children
            .into_iter()
            .map(|mut c| {
                if b.open || f.expanded.contains(&of.ast) || f.expanded.contains(&c.value.ast) {
                    c.open = true;
                }
                if f.stubs(&c, of) {
                    c.stub = true;
                }
                c
            })
            .filter(|c| c.stub || !f.folds(c, of))
            .collect();
        if kept.is_empty() {
            r.folded = total > 0;
        } else {
            r.children = kept.iter().map(|c| c.value.ast.clone()).collect();
        }
        next.extend(kept);
        r
    };
    let out = match &b.value.kind {
        Kind::Object(members) => members
            .iter()
            .map(|m| {
                let key = drawn(&m.key);
                joined(
                    row(&m.value, all, Some(&m.key), false),
                    &m.value,
                    boxes_of(&m.value, b.depth + 1, &key, &key),
                )
            })
            .collect(),
        Kind::Array(items) => items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let header = format!("{}[{i}]", b.name);
                joined(
                    row(item, all, Some(&i.to_string()), true),
                    item,
                    boxes_of(item, b.depth + 1, &i.to_string(), &header),
                )
            })
            .collect(),
        _ => vec![row(b.value, all, None, false)],
    };
    (out, next)
}

/// The boxes of the document, the root first and each box before its
/// children; `collapse_depth` is `json.collapseDepth`.
pub(super) fn boxes(model: &Model, collapse_depth: Option<f64>) -> Vec<JsonBox> {
    let Some(root) = &model.root else {
        return vec![];
    };
    let mut all = vec![];
    by_ast(root, &mut all);
    let f = Folds {
        folded: &model.folded,
        expanded: &model.expanded,
        depth: collapse_depth,
    };
    let mut out = vec![];
    let mut todo = vec![Pending {
        value: root,
        depth: 0,
        name: ROOT_PATH.into(),
        header: model.title.clone().filter(|t| !t.is_empty()),
        open: model.expanded.contains(&root.ast),
        stub: false,
    }];
    while let Some(b) = todo.pop() {
        let (rows, next) = if b.stub { (vec![], vec![]) } else { rows(&b, &f, &all) };
        out.push(JsonBox {
            path: b.value.path.clone(),
            ast: b.value.ast.clone(),
            depth: b.depth,
            header: b.header.clone(),
            rows,
            stub: b.stub,
        });
        todo.extend(next.into_iter().rev());
    }
    // Alias targets against the boxes actually drawn.
    let drawn_ids: Vec<String> = out.iter().map(|b| b.ast.clone()).collect();
    for b in &mut out {
        for r in &mut b.rows {
            let Some(target) = r.aliases.first().cloned() else {
                continue;
            };
            r.aliases = if drawn_ids.contains(&target) {
                vec![target]
            } else {
                match find(&all, &target) {
                    Some(t) if fans_out(t) => match &t.kind {
                        Kind::Array(items) => items.iter().map(|i| i.ast.clone()).filter(|a| drawn_ids.contains(a)).collect(),
                        _ => vec![],
                    },
                    _ => vec![],
                }
            };
        }
    }
    out
}

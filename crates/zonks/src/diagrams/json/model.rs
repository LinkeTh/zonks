//! The JSON diagram's model (Mermaid 13 `diagram-json/src/model.ts`): the
//! document's values, each with its path and AST id, and what the
//! statements give them. Plain data; the parsers (`strict.rs`, `yaml.rs`)
//! build it, `boxes.rs` turns it into what is drawn.

/// A value of the document.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Value {
    /// The value's path: `$` for the document, then `fruits[0].details`.
    pub(super) path: String,
    /// The AST id: the path, with `@n` on the later values of a repeated key.
    pub(super) ast: String,
    /// The byte offset of the value in the parser's input.
    pub(super) at: usize,
    pub(super) kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Kind {
    /// A string, escapes decoded. `multiline`: a YAML literal block, whose
    /// line breaks are drawn as lines.
    String {
        value: String,
        multiline: bool,
    },
    /// A number as written.
    Number(String),
    Bool(bool),
    Null,
    /// The members in source order; a repeated key is kept.
    Object(Vec<Member>),
    Array(Vec<Value>),
    /// A YAML alias `*name`: the AST id of the anchored node, and the
    /// anchored scalar when the anchor is on a scalar.
    Alias {
        name: String,
        target: String,
        scalar: Option<Box<Value>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Member {
    pub(super) key: String,
    pub(super) value: Value,
}

impl Value {
    /// A non-empty object or array: a summary row with a box of its own.
    pub(super) fn nested(&self) -> bool {
        match &self.kind {
            Kind::Object(m) => !m.is_empty(),
            Kind::Array(i) => !i.is_empty(),
            _ => false,
        }
    }

    /// An object or an array, empty or not.
    pub(super) fn collection(&self) -> bool {
        matches!(self.kind, Kind::Object(_) | Kind::Array(_))
    }
}

/// The layout direction (`direction LR`, the default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Direction {
    #[default]
    Lr,
    Rl,
    Tb,
    Bt,
}

/// What `class` and `style` give one value: its classes and its own
/// styles, in statement order.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Styled {
    pub(super) ast: String,
    pub(super) classes: Vec<String>,
    pub(super) styles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Model {
    pub(super) root: Option<Value>,
    /// The front-matter title: the root box's header.
    pub(super) title: Option<String>,
    pub(super) direction: Direction,
    /// `classDef` names with their styles, in first-appearance order.
    pub(super) class_defs: Vec<(String, Vec<String>)>,
    pub(super) styled: Vec<Styled>,
    /// The AST ids `path@{ view: collapsed }` folds, and those `view:
    /// expanded` keeps open under `json.collapseDepth`.
    pub(super) folded: Vec<String>,
    pub(super) expanded: Vec<String>,
    pub(super) acc_title: String,
    pub(super) acc_descr: String,
}

/// The document's path.
pub(super) const ROOT_PATH: &str = "$";

/// `^[A-Za-z_$][A-Za-z0-9_$]*$`: a key a path writes bare.
fn identifier(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

/// The path of key `key` of the object at `parent` (`path.ts` `keyPath`).
pub(super) fn key_path(parent: &str, key: &str) -> String {
    let base = if parent == ROOT_PATH { "" } else { parent };
    // A top-level key `$` is quoted, or its path would be the document's.
    if !identifier(key) || (base.is_empty() && key == ROOT_PATH) {
        return format!("{base}[{}]", json_string(key));
    }
    if base.is_empty() { key.to_owned() } else { format!("{base}.{key}") }
}

/// The path of item `index` of the array at `parent`.
pub(super) fn index_path(parent: &str, index: usize) -> String {
    format!("{parent}[{index}]")
}

/// `JSON.stringify(text)`: quoted, with JSON's escapes (lone surrogates
/// cannot occur in Rust text).
pub(super) fn json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

/// The path `text` names, as the model writes it (`path.ts` `readPath`),
/// or the offset of its problem in `text` and the message.
pub(super) fn read_path(text: &str) -> Result<String, (usize, String)> {
    const BAD: &str = "this is not a path; write it as the headers do: `key`, `key[0].other`, `[\"a key\"]` or `$` for the document";
    let bytes = text.as_bytes();
    let bare_end = |at: usize| -> Option<usize> {
        let first = *bytes.get(at)?;
        if !(first.is_ascii_alphabetic() || first == b'_' || first == b'$') {
            return None;
        }
        let mut end = at + 1;
        while bytes.get(end).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'$') {
            end += 1;
        }
        Some(end)
    };
    let (mut path, mut i) = if text.starts_with('$') && matches!(bytes.get(1), None | Some(b'.' | b'[')) {
        (ROOT_PATH.to_owned(), 1)
    } else if text.starts_with('[') {
        (ROOT_PATH.to_owned(), 0)
    } else {
        let end = bare_end(0).ok_or((0, BAD.to_owned()))?;
        (key_path(ROOT_PATH, &text[..end]), end)
    };
    while i < text.len() {
        let bad = || (i, BAD.to_owned());
        match bytes[i] {
            b'.' => {
                let end = bare_end(i + 1).ok_or_else(bad)?;
                path = key_path(&path, &text[i + 1..end]);
                i = end;
            }
            b'[' if bytes.get(i + 1) == Some(&b'"') => {
                let mut j = i + 2;
                let close = loop {
                    match bytes.get(j) {
                        None => return Err(bad()),
                        Some(b'"') => break j,
                        Some(b'\\') => j += 2,
                        Some(_) => j += 1,
                    }
                };
                if bytes.get(close + 1) != Some(&b']') {
                    return Err(bad());
                }
                let key = super::strict::read_string(&text[i + 1..=close]).map_err(|(at, m)| (i + 1 + at, m))?;
                path = key_path(&path, &key);
                i = close + 2;
            }
            b'[' => {
                let digits = text[i + 1..].bytes().take_while(u8::is_ascii_digit).count();
                let end = i + 1 + digits;
                if digits == 0 || bytes.get(end) != Some(&b']') || (digits > 1 && bytes[i + 1] == b'0') {
                    return Err(bad());
                }
                let index: usize = text[i + 1..end].parse().map_err(|_| bad())?;
                path = index_path(&path, index);
                i = end + 1;
            }
            _ => return Err(bad()),
        }
    }
    Ok(path)
}

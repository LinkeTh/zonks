//! The treemap grammar (`treemap.langium`) and `db.ts`'s `populate`,
//! `addClass` and `buildHierarchy`:
//!
//! ```text
//! Treemap: TREEMAP_KEYWORD (TitleAndAccessibilities | TreemapRow)*
//! TreemapRow: indent=INDENTATION? (Item | CLASS_DEF)
//! Section: name=STRING2 (":::" classSelector=ID2)?
//! Leaf: name=STRING2 INDENTATION? (":" | ",") INDENTATION? value=NUMBER2 (":::" classSelector=ID2)?
//! ```
//!
//! Line breaks are hidden: rows are token sequences, so a row's
//! `INDENTATION` is the blank run before its name wherever it stands.
use crate::diagnostics::ParseFailure;
use crate::diagrams::graph::measure::is_label_style;
use crate::diagrams::label::{LabelText, Reader};
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::js_space;
use crate::parse::tokens::{Token, Tokens, unexpected};
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Common(common::Kind),
    Keyword,
    ClassDef,
    StyleSeparator,
    Separator,
    Comma,
    Indentation,
    Id,
    Number,
    String,
}

/// `[ \t]+`.
fn blanks(rest: &str) -> usize {
    rest.len() - rest.trim_start_matches([' ', '\t']).len()
}

/// JavaScript's `\s+`.
fn spaces(rest: &str) -> usize {
    rest.len() - rest.trim_start_matches(js_space).len()
}

/// `CLASS_DEF`: `classDef\s+([a-zA-Z_][a-zA-Z0-9_]+)(?:\s+([^;\r\n]*))?(?:;)?`,
/// with the class name and style text.
fn class_def(rest: &str) -> Option<(usize, &str, &str)> {
    let after = rest.strip_prefix("classDef")?;
    let gap = spaces(after);
    if gap == 0 {
        return None;
    }
    let name_at = 8 + gap;
    let b = &rest.as_bytes()[name_at..];
    if !b.first().is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_') {
        return None;
    }
    let name_len = 1 + b[1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
    if name_len < 2 {
        return None;
    }
    let mut end = name_at + name_len;
    let name = &rest[name_at..end];
    let mut style = "";
    let gap = spaces(&rest[end..]);
    if gap > 0 {
        let from = end + gap;
        let len = rest[from..].find([';', '\r', '\n']).unwrap_or(rest.len() - from);
        style = &rest[from..from + len];
        end = from + len;
    }
    if rest[end..].starts_with(';') {
        end += 1;
    }
    Some((end, name, style))
}

/// The tokens of the input, in the lexer's order (hidden ones dropped).
fn lex(input: &str) -> Result<Vec<Token<'_, Kind>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        let ascii = |f: fn(&u8) -> bool| rest.bytes().take_while(&f).count();
        let (kind, len) = if let Some((k, len)) = common::token(rest) {
            (Kind::Common(k), len)
        } else if rest.starts_with("treemap-beta") {
            (Kind::Keyword, 12)
        } else if rest.starts_with("treemap") {
            (Kind::Keyword, 7)
        } else if let Some((len, _, _)) = class_def(rest) {
            (Kind::ClassDef, len)
        } else if rest.starts_with(":::") {
            (Kind::StyleSeparator, 3)
        } else if rest.starts_with(':') {
            (Kind::Separator, 1)
        } else if rest.starts_with(',') {
            (Kind::Comma, 1)
        } else if blanks(rest) > 0 {
            (Kind::Indentation, blanks(rest))
        } else if rest.starts_with("%%") {
            // `ML_COMMENT`: `%%[^\n]*` (hidden).
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        } else if rest.starts_with('\n') || rest.starts_with("\r\n") {
            at += if rest.starts_with('\n') { 1 } else { 2 };
            continue;
        } else if rest.bytes().next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_') {
            // `ID2`: `[a-zA-Z_][a-zA-Z0-9_]*`.
            (Kind::Id, ascii(|b| b.is_ascii_alphanumeric() || *b == b'_'))
        } else if ascii(|b| b.is_ascii_digit() || matches!(b, b'_' | b'.' | b',')) > 0 {
            // `NUMBER2`: `[0-9_\.\,]+`.
            (Kind::Number, ascii(|b| b.is_ascii_digit() || matches!(b, b'_' | b'.' | b',')))
        } else if let Some(len) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')).and_then(|q| rest[1..].find(q)) {
            // `STRING2`: `"[^"]*"|'[^']*'`.
            (Kind::String, len + 2)
        } else {
            return Err(unexpected(input, at, "a treemap"));
        };
        out.push(Token {
            kind,
            text: &rest[..len],
            at,
        });
        at += len;
    }
    Ok(out)
}

/// A row of the parse.
#[derive(Debug)]
enum Row {
    ClassDef {
        name: String,
        style: String,
    },
    Item {
        indent: Option<usize>,
        name: String,
        /// `Some` for a leaf (`NUMBER2` through `parseFloat`).
        value: Option<f64>,
        class_selector: Option<String>,
    },
}

/// The parsed treemap.
#[derive(Debug, Default)]
pub(crate) struct Ast {
    common: Statements,
    rows: Vec<Row>,
}

/// `STRING2`'s value: `input.substring(1, input.length - 1)`.
fn unquote(token: &str) -> String {
    token[1..token.len() - 1].to_owned()
}

/// Parses the parser input.
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut p = Tokens::new(lex(input)?, input);
    let mut ast = Ast::default();
    p.expect(Kind::Keyword, "`treemap`")?;
    while let Some(kind) = p.peek() {
        if let Kind::Common(k) = kind {
            let text = p.bump().text;
            ast.common.set(k, common::value(k, text));
            continue;
        }
        let indent = p.eat(Kind::Indentation).map(|t| t.text.len());
        if let Some(t) = p.eat(Kind::ClassDef) {
            let (_, name, style) = class_def(t.text).expect("a CLASS_DEF token");
            ast.rows.push(Row::ClassDef {
                name: name.to_owned(),
                style: style.to_owned(),
            });
            continue;
        }
        // `classDef` without a `CLASS_DEF` name (one character, say) lexes
        // as an `ID2`, which no row starts with: Mermaid fails there too.
        if let Some(t) = p.tokens.get(p.i).filter(|t| t.kind == Kind::Id && t.text == "classDef") {
            return Err(crate::parse::failure_at(
                t.at,
                "treemap classDef names need at least two characters (`[a-zA-Z_][a-zA-Z0-9_]+`)",
            ));
        }
        let name = unquote(p.expect(Kind::String, "a quoted name or `classDef`")?.text).to_owned();
        // `Leaf` when a separator follows (after optional blanks).
        let blank = usize::from(p.is(Kind::Indentation));
        let value = if matches!(p.nth(blank), Some(Kind::Separator | Kind::Comma)) {
            p.i += blank + 1;
            p.eat(Kind::Indentation);
            let number = p.expect(Kind::Number, "a number")?.text;
            Some(crate::parse::parse_float(&number.replace(',', "")).unwrap_or(f64::NAN))
        } else {
            None
        };
        let class_selector = match p.eat(Kind::StyleSeparator) {
            Some(_) => Some(p.expect(Kind::Id, "a class name")?.text.to_owned()),
            None => None,
        };
        ast.rows.push(Row::Item {
            indent,
            name,
            value,
            class_selector,
        });
    }
    Ok(ast)
}

/// A `TreemapNode` of `buildHierarchy`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Node {
    pub(crate) name: LabelText,
    /// `None` for leaves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) children: Option<Vec<Node>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) class_selector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) css_compiled_styles: Option<Vec<String>>,
    /// A leaf's value (NaN where `parseFloat` gives it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) value: Option<f64>,
}

/// `getRoot()`: the unnamed root over the top-level nodes.
#[derive(Debug, Serialize)]
pub(crate) struct Root {
    pub(crate) name: String,
    pub(crate) children: Vec<Node>,
}

/// A class definition (`addClass`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Class {
    pub(crate) id: String,
    pub(crate) styles: Vec<String>,
    pub(crate) text_styles: Vec<String>,
}

/// The treemap database after the parse.
#[derive(Debug, Serialize)]
pub(crate) struct Db {
    #[serde(flatten)]
    pub(crate) common: CommonDb,
    pub(crate) root: Root,
    pub(crate) classes: Vec<Class>,
}

/// `addClass(id, style)`.
fn add_class(classes: &mut Vec<Class>, id: &str, style: &str) {
    let at = match classes.iter().position(|c| c.id == id) {
        Some(i) => i,
        None => {
            classes.push(Class {
                id: id.to_owned(),
                styles: vec![],
                text_styles: vec![],
            });
            classes.len() - 1
        }
    };
    let styles = style
        .replace("\\,", "\u{a7}\u{a7}\u{a7}")
        .replace(',', ";")
        .replace("\u{a7}\u{a7}\u{a7}", ",");
    for s in styles.split(';') {
        // `isLabelStyle(s)` on the whole declaration: only a bare key.
        if is_label_style(s) {
            classes[at].text_styles.push(s.to_owned());
        }
        classes[at].styles.push(s.to_owned());
    }
}

/// `populate`: the class definitions first, then the items nested by
/// `buildHierarchy` (a section closes the open ones of its level or
/// deeper; leaves never open).
pub(crate) fn db(ast: Ast, frontmatter_title: Option<&str>, config: &Value) -> Result<Db> {
    let common = common::populate(&ast.common, frontmatter_title, Some(Reader::new(config, "treemap")))?;
    let labels = Reader::new(config, "treemap");
    let mut classes = vec![];
    for row in &ast.rows {
        if let Row::ClassDef { name, style } = row {
            add_class(&mut classes, name, style);
        }
    }
    let mut roots: Vec<Node> = vec![];
    // The open sections and their levels.
    let mut stack: Vec<(Node, usize)> = vec![];
    let close = |stack: &mut Vec<(Node, usize)>, roots: &mut Vec<Node>| {
        let (node, _) = stack.pop().expect("an open section");
        match stack.last_mut() {
            Some((parent, _)) => parent.children.get_or_insert_with(Vec::new).push(node),
            None => roots.push(node),
        }
    };
    for row in ast.rows {
        let Row::Item {
            indent,
            name,
            value,
            class_selector,
        } = row
        else {
            continue;
        };
        let level = indent.unwrap_or(0);
        let styles = class_selector
            .as_deref()
            .and_then(|c| classes.iter().find(|k| k.id == c))
            .map(|c| c.styles.clone())
            .filter(|s| !s.is_empty());
        let node = Node {
            name: labels.quoted(&name)?,
            children: value.is_none().then(Vec::new),
            class_selector,
            css_compiled_styles: styles,
            value,
        };
        while stack.last().is_some_and(|&(_, l)| l >= level) {
            close(&mut stack, &mut roots);
        }
        if node.value.is_some() {
            match stack.last_mut() {
                Some((parent, _)) => parent.children.get_or_insert_with(Vec::new).push(node),
                None => roots.push(node),
            }
        } else {
            stack.push((node, level));
        }
    }
    while !stack.is_empty() {
        close(&mut stack, &mut roots);
    }
    Ok(Db {
        common,
        root: Root {
            name: String::new(),
            children: roots,
        },
        classes,
    })
}

/// The database of a treemap source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    let ast = crate::parse::langium_input_with(code, config, parse)?.0;
    // `setDiagramTitle(frontmatter.title)` before the parse: a `title` statement wins.
    db(ast, code.title.as_deref(), config)
}

#[cfg(test)]
mod tests;

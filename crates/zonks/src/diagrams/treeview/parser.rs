//! The tree view grammar (`treeView.langium`), `preprocessBoxDrawing` and
//! `db.addNode`:
//!
//! ```text
//! TreeView: ("treeView-beta" | "treeView") (ACC_DESCR | ACC_TITLE | TITLE)* TreeNode*
//! TreeNode: INDENTATION? (QUOTED_NAME | BARE_NAME)
//!           (CLASS_ANNOTATION | ICON_ANNOTATION | DESC_ANNOTATION)*
//! ```
//!
//! Line breaks are hidden, so a node is only a token sequence: blanks after
//! a quoted name start the next node, and the common statements' leading
//! blanks take precedence over `INDENTATION`, as in Mermaid. Mermaid 13
//! also takes a bare `treeView` as the header before any other token
//! (D946); later it is a node name.
use crate::diagnostics::ParseFailure;
use crate::diagrams::label::{LabelText, Reader};
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::keyword_end;
use crate::parse::tokens::{Token, Tokens, unexpected};
use crate::parse::{js_space, substring};
use anyhow::{Result, bail, ensure};
#[cfg(test)]
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Header,
    Common(common::Kind),
    Class,
    Icon,
    Desc,
    Indentation,
    Quoted,
    Bare,
}

/// `[ \t]+`.
fn blanks(rest: &str) -> usize {
    rest.len() - rest.trim_start_matches([' ', '\t']).len()
}

/// `[\w-]*` (ASCII word characters).
fn word_dash(rest: &str) -> usize {
    rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')).count()
}

/// `CLASS_ANNOTATION`: `[ \t]+:::[ \t]*[A-Za-z_][\w-]*`.
fn class_len(rest: &str) -> Option<usize> {
    let b = blanks(rest);
    if b == 0 {
        return None;
    }
    let after = rest[b..].strip_prefix(":::")?;
    let gap = blanks(after);
    let name = &after[gap..];
    let first = name.bytes().next()?;
    (first.is_ascii_alphabetic() || first == b'_').then(|| rest.len() - name.len() + 1 + word_dash(&name[1..]))
}

/// `ICON_ANNOTATION`: `[ \t]+icon\([\w-]*(?::[\w-]+)?\)`.
fn icon_len(rest: &str) -> Option<usize> {
    let b = blanks(rest);
    if b == 0 {
        return None;
    }
    let after = rest[b..].strip_prefix("icon(")?;
    let mut n = word_dash(after);
    if let Some(r) = after[n..].strip_prefix(':') {
        let m = word_dash(r);
        if m > 0 {
            n += 1 + m;
        }
    }
    after[n..].starts_with(')').then(|| rest.len() - after.len() + n + 1)
}

/// `DESC_ANNOTATION`: `[ \t]+##[^\n\r]*`.
fn desc_len(rest: &str) -> Option<usize> {
    let b = blanks(rest);
    let after = rest[b..].strip_prefix("##")?;
    (b > 0).then(|| rest.len() - after.len() + after.find(['\n', '\r']).unwrap_or(after.len()))
}

/// `QUOTED_NAME`: `"[^"]*"|'[^']*'`.
fn quoted_len(rest: &str) -> Option<usize> {
    let q = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    rest[1..].find(q).map(|i| i + 2)
}

/// Whether an annotation starts at `rest` (`BARE_NAME`'s inner look-ahead:
/// `[ \t]+:::[ \t]*[A-Za-z_]|[ \t]+icon\(|[ \t]+##`).
fn annotation_ahead(rest: &str) -> bool {
    let b = blanks(rest);
    if b == 0 {
        return false;
    }
    let after = &rest[b..];
    if let Some(r) = after.strip_prefix(":::") {
        let r = &r[blanks(r)..];
        return r.bytes().next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_');
    }
    after.starts_with("icon(") || after.starts_with("##")
}

/// `BARE_NAME`: `(?!:::|icon\(|##)[^ \t\n\r"'](?:(?!annotation)[^\n\r])*`.
fn bare_len(rest: &str) -> Option<usize> {
    if rest.starts_with(":::") || rest.starts_with("icon(") || rest.starts_with("##") {
        return None;
    }
    let first = rest.chars().next().filter(|c| !matches!(c, ' ' | '\t' | '\n' | '\r' | '"' | '\''))?;
    let start = first.len_utf8();
    for (i, c) in rest[start..].char_indices() {
        let at = start + i;
        if c == '\n' || c == '\r' || annotation_ahead(&rest[at..]) {
            return Some(at);
        }
    }
    Some(rest.len())
}

/// The tokens of the input, in the lexer's order (hidden ones dropped).
fn lex(input: &str) -> Result<Vec<Token<'_, Kind>>, ParseFailure> {
    let mut out = vec![];
    let mut at = 0;
    while at < input.len() {
        let rest = &input[at..];
        let (kind, len) = if rest.starts_with("treeView-beta") && keyword_end(&rest[13..]) && bare_len(rest).is_none_or(|n| n <= 13) {
            (Kind::Header, 13)
        } else if out.is_empty() && rest.starts_with("treeView") && keyword_end(&rest[8..]) && bare_len(rest).is_none_or(|n| n <= 8) {
            (Kind::Header, 8)
        } else if let Some((k, len)) = common::token(rest) {
            (Kind::Common(k), len)
        } else if let Some(len) = class_len(rest) {
            (Kind::Class, len)
        } else if let Some(len) = icon_len(rest) {
            (Kind::Icon, len)
        } else if let Some(len) = desc_len(rest) {
            (Kind::Desc, len)
        } else if blanks(rest) > 0 {
            (Kind::Indentation, blanks(rest))
        } else if let Some(len) = quoted_len(rest) {
            (Kind::Quoted, len)
        } else if rest.starts_with("%%") {
            // `ML_COMMENT`: `%%[^\n]*` (hidden).
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        } else if rest.starts_with('\n') || rest.starts_with("\r\n") {
            at += if rest.starts_with('\n') { 1 } else { 2 };
            continue;
        } else if let Some(len) = bare_len(rest) {
            (Kind::Bare, len)
        } else {
            return Err(unexpected(input, at, "a tree view"));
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

/// A node of the parse.
#[derive(Debug, Default)]
struct AstNode {
    indent: Option<usize>,
    name: String,
    class: Option<String>,
    icon: Option<String>,
    description: Option<String>,
}

/// The parsed tree view.
#[derive(Debug, Default)]
pub(crate) struct Ast {
    common: Statements,
    nodes: Vec<AstNode>,
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Parses the parser input (after `preprocessBoxDrawing`).
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut p = Tokens::new(lex(input)?, input);
    let mut ast = Ast::default();
    p.expect(Kind::Header, "`treeView` or `treeView-beta`")?;
    while let Some(Kind::Common(k)) = p.peek() {
        let text = p.bump().text;
        ast.common.set(k, common::value(k, text));
    }
    let trim = |t: &str| t.trim_matches(js_space).to_owned();
    while !p.at_end() {
        let mut node = AstNode {
            indent: p.eat(Kind::Indentation).map(|t| units(t.text)),
            ..AstNode::default()
        };
        node.name = if let Some(t) = p.eat(Kind::Quoted) {
            substring(t.text, 1, Some(units(t.text) as i64 - 1))
        } else if let Some(t) = p.eat(Kind::Bare) {
            t.text.trim_end_matches([' ', '\t']).to_owned()
        } else {
            return Err(p.expected("a file or directory name"));
        };
        // The last annotation of each kind wins.
        loop {
            if let Some(t) = p.eat(Kind::Class) {
                node.class = Some(trim(&substring(&trim(t.text), 3, None)));
            } else if let Some(t) = p.eat(Kind::Icon) {
                let t = trim(t.text);
                node.icon = Some(substring(&t, 5, Some(units(&t) as i64 - 1)));
            } else if let Some(t) = p.eat(Kind::Desc) {
                node.description = Some(trim(&substring(&trim(t.text), 2, None)));
            } else {
                break;
            }
        }
        ast.nodes.push(node);
    }
    Ok(ast)
}

/// `NodeType`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(test, derive(Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) enum NodeType {
    File,
    Directory,
}

/// A node of `db.getRoot()`'s tree.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct Node {
    pub(crate) level: f64,
    pub(crate) name: LabelText,
    pub(crate) node_type: NodeType,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) css_class: Option<String>,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) icon: Option<String>,
    #[cfg_attr(test, serde(skip_serializing_if = "Option::is_none"))]
    pub(crate) description: Option<String>,
    pub(crate) children: Vec<Node>,
}

/// The tree view database after the parse.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Db {
    #[cfg_attr(test, serde(flatten))]
    pub(crate) common: CommonDb,
    pub(crate) root: Node,
}

/// `populate`: each node through `db.addNode` (a stack of open nodes; a
/// node closes the open ones of its level or deeper).
pub(crate) fn db(ast: Ast, frontmatter_title: Option<&str>, config: &Value) -> Result<Db> {
    let labels = Reader::new(config, "treeView");
    let common = common::populate(&ast.common, frontmatter_title, Some(labels))?;
    // The open nodes, root first; each is moved into its parent on close.
    let mut stack = vec![Node {
        level: -1.0,
        name: "/".into(),
        node_type: NodeType::Directory,
        css_class: None,
        icon: None,
        description: None,
        children: vec![],
    }];
    let close = |stack: &mut Vec<Node>| {
        let node = stack.pop().expect("an open node");
        stack.last_mut().expect("the root stays open").children.push(node);
    };
    for n in ast.nodes {
        let level = n.indent.unwrap_or(0) as f64;
        while stack.len() > 1 && level <= stack[stack.len() - 1].level {
            close(&mut stack);
        }
        let (name, node_type) = match n.name.strip_suffix('/') {
            Some(name) => (name, NodeType::Directory),
            None => (n.name.as_str(), NodeType::File),
        };
        let name = labels.quoted(name)?;
        // Mermaid 13 draws a description as written, also tags and Markdown.
        let description = n.description.filter(|d| !d.is_empty()).map(|d| crate::diagrams::label::characters(&d));
        stack.push(Node {
            level,
            name,
            node_type,
            css_class: n.class.filter(|c| !c.is_empty()),
            icon: n.icon.map(|i| if i.is_empty() { "none".into() } else { i }),
            description,
            children: vec![],
        });
    }
    while stack.len() > 1 {
        close(&mut stack);
    }
    Ok(Db {
        common,
        root: stack.pop().expect("the root"),
    })
}

/// The database of a tree view source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    let ast = crate::parse::langium_prepared(code, config, |i| preprocess(&i), parse)?.0;
    db(ast, code.title.as_deref(), config)
}

/// `preprocessBoxDrawing(input).text`.
fn preprocess(input: &str) -> Result<String> {
    let lines: Vec<&str> = input.split('\n').collect();
    let js_trim = |l: &str| l.trim_matches(js_space).to_owned();
    let Some(keyword) = lines.iter().position(|l| matches!(js_trim(l).as_str(), "treeView-beta" | "treeView")) else {
        return Ok(input.to_owned());
    };
    let is_box = |c: char| "─━│┃└┗├┣".contains(c);
    let is_branch = |c: char| "└┗├┣".contains(c);
    let decoration = |l: &str| !l.is_empty() && l.chars().all(|c| js_space(c) || "│┃".contains(c));
    let comment = |l: &str| l.trim_start_matches(js_space).starts_with("%%");
    let metadata = |l: &str| {
        let t = l.trim_start_matches(js_space);
        let after = |p: &str| t.strip_prefix(p);
        after("title").is_some_and(|r| r.starts_with(['\t', ' ']))
            || after("accTitle").is_some_and(|r| r.trim_start_matches(['\t', ' ']).starts_with(':'))
            || after("accDescr").is_some_and(|r| r.trim_start_matches(['\t', ' ']).starts_with([':', '{']))
    };
    let content: Vec<String> = lines[keyword + 1..]
        .iter()
        .filter(|l| !(js_trim(l).is_empty() || comment(l) || metadata(l) || decoration(l)))
        .map(|l| l.replace('\t', "    "))
        .collect();
    if !content.iter().any(|l| l.chars().any(is_box)) {
        return Ok(input.to_owned());
    }
    // `inferSegmentWidth`: the first branch character's column (UTF-16).
    let column = |l: &str| {
        l.chars()
            .position(is_branch)
            .map(|p| l.chars().take(p).map(char::len_utf16).sum::<usize>())
    };
    let segment = content.iter().find_map(|l| column(l).filter(|&c| c > 0)).unwrap_or(4) as f64;
    let mut out: Vec<String> = lines[..=keyword].iter().map(|s| (*s).to_owned()).collect();
    for (i, line) in lines.iter().enumerate().skip(keyword + 1) {
        if js_trim(line).is_empty() || comment(line) || metadata(line) {
            out.push((*line).to_owned());
            continue;
        }
        if decoration(line) {
            continue;
        }
        let normalized = line.replace('\t', "    ");
        if let Some(col) = column(&normalized) {
            let depth = (col as f64 / segment).round() + 1.0;
            let chars: Vec<char> = normalized.chars().collect();
            let mut pos = chars.iter().position(|&c| is_branch(c)).unwrap() + 1;
            while pos < chars.len() && "─━".contains(chars[pos]) {
                pos += 1;
            }
            while pos < chars.len() && chars[pos] == ' ' {
                pos += 1;
            }
            let rest: String = chars[pos..].iter().collect();
            let rest = rest.trim_end_matches(js_space);
            ensure!(
                !rest.is_empty(),
                "Line {}: Empty node — expected a filename or directory name after the box-drawing prefix",
                i + 1
            );
            out.push("    ".repeat(depth as usize) + rest);
        } else if normalized.chars().all(|c| js_space(c) || is_box(c)) {
            continue;
        } else if normalized.chars().any(is_box) {
            out.push((*line).to_owned());
        } else if normalized.starts_with(js_space) {
            bail!(
                "Line {}: Unexpected indentation without box-drawing characters. In box-drawing format, use ├── or └── prefixes for indented nodes.",
                i + 1
            );
        } else {
            out.push((*line).to_owned());
        }
    }
    Ok(out.join("\n"))
}

#[cfg(test)]
mod tests;

//! The Sankey grammar (`sankey.jison`, a CSV dialect) and `sankeyDB`.
//!
//! ```text
//! start: ("sankey" | "sankey-beta") NEWLINE record (NEWLINE record)*
//! record: field "," field "," field
//! field: '"' (text but '"' | "," | CR | LF | '""')+ '"'
//!      | (text but '"' and ",")+
//! ```
//!
//! The keyword is case-insensitive and ends at a word boundary; the text is
//! `prepareTextForParsing`'d first (outer blanks and blank lines dropped).
use crate::diagnostics::ParseFailure;
use crate::diagrams::label::{LabelText, Reader, in_backticks};
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::{Scanner, js_space};
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

/// A record as written: source, target and value fields (quoted fields
/// without their quotes, `""` still doubled).
#[derive(Debug, PartialEq)]
pub(crate) struct Record {
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) value: String,
    /// Whether the source and the target are Markdown strings (`"`…`"`).
    pub(crate) markdown: [bool; 2],
}

#[derive(Debug, Serialize)]
pub(crate) struct Node {
    pub(crate) id: String,
    /// The name as it is drawn.
    #[serde(skip)]
    pub(crate) label: LabelText,
}

#[derive(Debug, Serialize)]
pub(crate) struct Link {
    pub(crate) source: String,
    pub(crate) target: String,
    /// `parseFloat` of the value field; 0 where that is no finite number
    /// of 0 or more (Mermaid 13, D394).
    pub(crate) value: f64,
}

/// `sankeyDB` after the parse (`getGraph()`).
#[derive(Debug, Serialize)]
pub(crate) struct Db {
    #[serde(flatten)]
    pub(crate) common: CommonDb,
    pub(crate) nodes: Vec<Node>,
    pub(crate) links: Vec<Link>,
}

/// `prepareTextForParsing`: the text's leading and trailing blanks (the
/// regex has no `m` flag), runs of line breaks to one `\n`, then `trim()`.
pub(crate) fn prepare(text: &str) -> String {
    let blank = |c: char| js_space(c) && c != '\n' && c != '\r';
    let t = text.trim_start_matches(blank).trim_end_matches(blank);
    let mut out = String::new();
    let mut breaking = false;
    for c in t.chars() {
        if c == '\n' || c == '\r' {
            if !breaking {
                out.push('\n');
            }
            breaking = true;
        } else {
            out.push(c);
            breaking = false;
        }
    }
    out.trim_matches(js_space).to_owned()
}

/// Any character but controls, `"` and `,` (Mermaid's `NON_ESCAPED_TEXT`
/// is printable ASCII only, which refuses `Äpfel` and entity references).
fn text_char(c: char) -> bool {
    !c.is_control() && c != '"' && c != ','
}

fn field<'a>(s: &mut Scanner<'a>) -> Result<&'a str, ParseFailure> {
    if s.eat("\"") {
        let start = s.pos;
        loop {
            let rest = s.rest();
            if rest.starts_with("\"\"") {
                s.pos += 2;
            } else if let Some(c) = rest
                .chars()
                .next()
                .filter(|&c| c != '"' && (text_char(c) || matches!(c, ',' | '\r' | '\n')))
            {
                s.pos += c.len_utf8();
            } else {
                break;
            }
        }
        let text = &s.text[start..s.pos];
        if text.is_empty() {
            return Err(s.fail("empty quoted field"));
        }
        if !s.eat("\"") {
            return Err(s.expected("text or `\"` in the quoted field"));
        }
        return Ok(text);
    }
    let text = s.eat_while(text_char);
    if text.is_empty() {
        return Err(s.expected("a field (text or a quoted field)"));
    }
    Ok(text)
}

/// Parses prepared text.
pub(crate) fn parse(input: &str) -> Result<Vec<Record>, ParseFailure> {
    let mut s = Scanner::new(input);
    // `sankey-beta\b` or `sankey\b`, case-insensitively.
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let head = ["sankey-beta", "sankey"]
        .into_iter()
        .find(|k| s.rest().get(..k.len()).is_some_and(|h| h.eq_ignore_ascii_case(k)) && !s.rest()[k.len()..].chars().next().is_some_and(word));
    let Some(head) = head else {
        return Err(s.expected("`sankey`"));
    };
    s.pos += head.len();
    if !s.newline() {
        return Err(s.expected("a line break after `sankey`"));
    }
    let mut records = vec![];
    loop {
        let quoted = s.rest().starts_with('"');
        let source = field(&mut s)?.to_owned();
        let markdown = |quoted: bool, name: &str| quoted && in_backticks(name.trim_matches(js_space)).is_some();
        let from = markdown(quoted, &source);
        let next = |s: &mut Scanner<'_>| -> Result<String, ParseFailure> {
            if !s.eat(",") {
                return Err(s.expected("`,`"));
            }
            Ok(field(s)?.to_owned())
        };
        let quoted = s.rest().starts_with(",\"");
        let target = next(&mut s)?;
        let to = markdown(quoted, &target);
        let value = next(&mut s)?;
        records.push(Record {
            source,
            target,
            value,
            markdown: [from, to],
        });
        if s.at_end() {
            return Ok(records);
        }
        if !s.newline() {
            return Err(s.expected("`,` or a line break"));
        }
    }
}

/// `findOrCreateNode` (sanitized IDs) and `addLink` for each record.
pub(crate) fn db(records: Vec<Record>, frontmatter_title: Option<&str>, config: &Value) -> Result<Db> {
    let common = common::populate(&Statements::default(), frontmatter_title, Some(Reader::new(config, "sankey")))?;
    let trim = |t: &str| t.trim_matches(js_space).replace("\"\"", "\"");
    // Entity references become their characters once the name is plain.
    let node = |raw: &str| {
        crate::text::sanitize::sanitize_text(&trim(raw), config)
            .map(|name| crate::text::sanitize::text_value(&name))
            .map_err(anyhow::Error::new)
    };
    let labels = Reader::new(config, "sankey");
    // First mention determines node order and how the name is drawn.
    let mut seen = std::collections::HashSet::new();
    let mut nodes = vec![];
    let mut mention = |raw: &str, markdown: bool| -> Result<String> {
        let id = node(raw)?;
        if seen.insert(id.clone()) {
            let source = trim(raw);
            let label = if markdown { labels.quoted(&source)? } else { labels.text(&source)? };
            nodes.push(Node { id: id.clone(), label });
        }
        Ok(id)
    };
    let mut links = Vec::with_capacity(records.len());
    // Mermaid 13 (D394): a value that is no finite number of 0 or more
    // counts as 0, with one warning for all of them.
    let mut bad: Vec<(String, &'static str)> = vec![];
    for r in records {
        let source = mention(&r.source, r.markdown[0])?;
        let target = mention(&r.target, r.markdown[1])?;
        let text = r.value.trim_matches(js_space);
        let mut value = crate::parse::parse_float(text).unwrap_or(f64::NAN);
        let invalid = if value.is_nan() {
            Some("is not a number")
        } else if value == f64::INFINITY {
            Some("is not a finite number")
        } else if value < 0.0 {
            Some("is negative")
        } else {
            None
        };
        if let Some(why) = invalid {
            bad.push((format!("the value \"{text}\" of the link from \"{source}\" to \"{target}\""), why));
            value = 0.0;
        }
        links.push(Link { source, target, value });
    }
    if let Some((first, why)) = bad.first() {
        let message = if bad.len() == 1 {
            let mut upper = first.clone();
            upper.replace_range(..1, "T");
            format!("{upper} {why}, so the link counts as 0.")
        } else {
            format!(
                "{} links have a value that is not a finite number of 0 or more (the first is {first}), so each counts as 0.",
                bad.len()
            )
        };
        crate::engine::warn(crate::engine::WarningKind::InvalidValue, message);
    }
    Ok(Db { common, nodes, links })
}

/// The database of a Sankey source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    let records = crate::parse::langium_prepared(code, config, |i| Ok(prepare(&i)), parse)?.0;
    db(records, code.title.as_deref(), config)
}

#[cfg(test)]
mod tests;

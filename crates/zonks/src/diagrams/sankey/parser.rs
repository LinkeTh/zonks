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
}

#[derive(Debug, Serialize)]
pub(crate) struct Node {
    pub(crate) id: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Link {
    pub(crate) source: String,
    pub(crate) target: String,
    /// `parseFloat` of the value field: NaN when it is not a number.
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
        let source = field(&mut s)?.to_owned();
        let next = |s: &mut Scanner<'_>| -> Result<String, ParseFailure> {
            if !s.eat(",") {
                return Err(s.expected("`,`"));
            }
            Ok(field(s)?.to_owned())
        };
        let target = next(&mut s)?;
        let value = next(&mut s)?;
        records.push(Record { source, target, value });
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
    let common = common::populate(&Statements::default(), frontmatter_title, config)?;
    let trim = |t: &str| t.trim_matches(js_space).replace("\"\"", "\"");
    // Entity references become their characters once the name is plain.
    let node = |raw: &str| {
        crate::text::sanitize::sanitize_text(&trim(raw), config)
            .map(|name| crate::text::sanitize::text_value(&name))
            .map_err(anyhow::Error::msg)
    };
    let mut links = Vec::with_capacity(records.len());
    for r in records {
        let source = node(&r.source)?;
        let target = node(&r.target)?;
        links.push(Link {
            source,
            target,
            value: crate::parse::parse_float(r.value.trim_matches(js_space)).unwrap_or(f64::NAN),
        });
    }
    // First mention determines node order. The links own both endpoints,
    // so the membership set can borrow the sanitized names.
    let mut seen = std::collections::HashSet::new();
    let nodes = links
        .iter()
        .flat_map(|l| [&l.source, &l.target])
        .filter(|id| seen.insert(id.as_str()))
        .map(|id| Node { id: id.clone() })
        .collect();
    Ok(Db { common, nodes, links })
}

/// The database of a Sankey source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    let records = crate::parse::langium_prepared(code, config, |i| Ok(prepare(&i)), parse)?.0;
    db(records, code.title.as_deref(), config)
}

#[cfg(test)]
mod tests;

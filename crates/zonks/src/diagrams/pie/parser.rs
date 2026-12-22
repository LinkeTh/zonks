//! The pie grammar (`pie.langium`) and `pieDb`:
//!
//! ```text
//! Pie: NEWLINE* "pie" showData?="showData"? (TitleAndAccessibilities | sections+=PieSection | NEWLINE)*
//! PieSection: label=STRING ":" value=NUMBER_PIE EOL
//! ```
use crate::diagnostics::ParseFailure;
use crate::diagrams::label::{LabelText, Reader};
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::{Scanner, convert_string, string_len};
use anyhow::{Result, bail};
#[cfg(test)]
use serde::Serialize;
use serde_json::Value;

/// The parsed pie chart.
#[derive(Debug, Default)]
pub(crate) struct Ast {
    pub(crate) common: Statements,
    pub(crate) show_data: bool,
    pub(crate) sections: Vec<(String, f64)>,
}

/// `pieDb` after the parse.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct Db {
    #[cfg_attr(test, serde(flatten))]
    pub(crate) common: CommonDb,
    pub(crate) show_data: bool,
    pub(crate) sections: Vec<Section>,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Section {
    pub(crate) label: LabelText,
    pub(crate) value: f64,
}

/// `NUMBER_PIE`: `-?[0-9]+\.[0-9]+(?!\.)` or `-?(0|[1-9][0-9]*)(?!\.)`.
fn number_len(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    let sign = usize::from(b.first() == Some(&b'-'));
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let int = digits(sign);
    if int == 0 {
        return None;
    }
    let dot = sign + int;
    if b.get(dot) == Some(&b'.') {
        let frac = digits(dot + 1);
        // A fraction followed by another `.` backtracks one digit.
        let end = dot + 1 + frac;
        match (frac, b.get(end)) {
            (0, _) => {}
            (_, Some(b'.')) if frac >= 2 => return Some(end - 1),
            (_, Some(b'.')) => {}
            _ => return Some(end),
        }
    }
    // The integer form: `0` alone or no leading zero, not before a `.`.
    let int = if b[sign] == b'0' { 1 } else { int };
    (b.get(sign + int) != Some(&b'.')).then_some(sign + int)
}

/// Parses the parser input (`encodeEntities(text) + '\n'`).
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut s = Scanner::new(input);
    let mut ast = Ast::default();
    loop {
        s.skip_hidden();
        if !s.newline() {
            break;
        }
    }
    if !s.keyword("pie") {
        return Err(s.expected("`pie`"));
    }
    s.skip_hidden();
    ast.show_data = s.keyword("showData");
    loop {
        s.skip_hidden();
        if s.at_end() {
            return Ok(ast);
        }
        if s.newline() {
            continue;
        }
        if let Some((kind, len)) = common::token(s.rest()) {
            let token = &s.rest()[..len];
            ast.common.set(kind, common::value(kind, token));
            s.pos += len;
            if !s.eol() {
                return Err(s.expected("a line break after the statement"));
            }
            continue;
        }
        let Some(len) = string_len(s.rest()) else {
            return Err(s.expected("a quoted section label"));
        };
        let label = convert_string(&s.rest()[..len]);
        s.pos += len;
        s.skip_hidden();
        if !s.eat(":") {
            return Err(s.expected("`:` after the section label"));
        }
        s.skip_hidden();
        let Some(len) = number_len(s.rest()) else {
            return Err(s.expected("a number"));
        };
        let value: f64 = s.rest()[..len].parse().map_err(|_| s.fail("invalid number"))?;
        s.pos += len;
        if !s.eol() {
            return Err(s.expected("a line break after the section value"));
        }
        ast.sections.push((label, value));
    }
}

/// `populateDb`: the common statements, `showData` and `addSection` (the
/// first value of each label; negative values fail).
pub(crate) fn db(ast: Ast, frontmatter_title: Option<&str>, config: &Value) -> Result<Db> {
    let common = common::populate(&ast.common, frontmatter_title, Some(Reader::new(config, "pie")))?;
    let labels = Reader::new(config, "pie");
    let mut sections: Vec<Section> = vec![];
    for (label, value) in ast.sections {
        if value < 0.0 {
            bail!(
                "\"{label}\" has invalid value: {}. Negative values are not allowed in pie charts. All slice values must be >= 0.",
                crate::output::dom::num(value)
            );
        }
        let label = labels.quoted(&label)?;
        // Mermaid 13 (D226): a value too large for a double is left out.
        if !value.is_finite() {
            crate::engine::warn(
                crate::engine::WarningKind::InvalidValue,
                format!("\"{label}\" has a value too large to draw: the section is left out. Slice values must be below 1.8e308."),
            );
            continue;
        }
        if !sections.iter().any(|s| s.label == label) {
            sections.push(Section { label, value });
        }
    }
    Ok(Db {
        common,
        show_data: ast.show_data,
        sections,
    })
}

/// The database of a pie chart source, as the renderer reads it.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<Db> {
    let ast = crate::parse::langium_input_with(code, config, parse)?.0;
    db(ast, code.title.as_deref(), config)
}

#[cfg(test)]
mod tests;

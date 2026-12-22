//! Mermaid's common statements: `title`, `accTitle` and `accDescr` (the
//! Langium `TitleAndAccessibilities` terminals and their value converter,
//! `matcher.ts`) and `populateCommonDb`.
use super::js_space;
use crate::diagrams::label::{LabelText, Reader, characters};
use crate::text::sanitize::text_value;
use anyhow::Result;
use serde::Serialize;
use std::sync::OnceLock;

/// The kind of a common statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Title,
    AccTitle,
    AccDescr,
}

/// The common statements of a parse (the last of each kind wins).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Statements {
    pub(crate) title: Option<String>,
    pub(crate) acc_title: Option<String>,
    pub(crate) acc_descr: Option<String>,
}

impl Statements {
    pub(crate) fn set(&mut self, kind: Kind, value: String) {
        *match kind {
            Kind::Title => &mut self.title,
            Kind::AccTitle => &mut self.acc_title,
            Kind::AccDescr => &mut self.acc_descr,
        } = Some(value);
    }
}

/// The length and kind of a common statement token at the start of `rest`
/// (leading `[\t ]*` included), in Mermaid's token order: `ACC_DESCR`,
/// `ACC_TITLE`, `TITLE`.
///
/// - `ACC_DESCR`: `[\t ]*accDescr(?:[\t ]*:([^\n\r]*?(?=%%)|[^\n\r]*)|\s*{([^}]*)})`
/// - `ACC_TITLE`: `[\t ]*accTitle[\t ]*:(?:[^\n\r]*?(?=%%)|[^\n\r]*)`
/// - `TITLE`: `[\t ]*title(?:[\t ][^\n\r]*?(?=%%)|[\t ][^\n\r]*|)`
pub(crate) fn token(rest: &str) -> Option<(Kind, usize)> {
    let blanks = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let body = &rest[blanks..];
    // The rest of the line, up to a `%%` if one follows.
    let line_len = |s: &str| {
        let line = s.find(['\n', '\r']).unwrap_or(s.len());
        s[..line].find("%%").unwrap_or(line)
    };
    if let Some(after) = body.strip_prefix("accDescr") {
        let colon = after.trim_start_matches([' ', '\t']);
        if let Some(value) = colon.strip_prefix(':') {
            return Some((Kind::AccDescr, rest.len() - value.len() + line_len(value)));
        }
        let brace = after.trim_start_matches(js_space);
        if let Some(inner) = brace.strip_prefix('{')
            && let Some(close) = inner.find('}')
        {
            return Some((Kind::AccDescr, rest.len() - inner.len() + close + 1));
        }
        return None;
    }
    if let Some(after) = body.strip_prefix("accTitle") {
        let value = after.trim_start_matches([' ', '\t']).strip_prefix(':')?;
        return Some((Kind::AccTitle, rest.len() - value.len() + line_len(value)));
    }
    if let Some(after) = body.strip_prefix("title") {
        let at = rest.len() - after.len();
        return Some(match after.chars().next() {
            Some(' ' | '\t') => (Kind::Title, at + 1 + line_len(&after[1..])),
            _ => (Kind::Title, at),
        });
    }
    None
}

/// `AbstractMermaidValueConverter.runCommonConverter`: the value of a
/// common statement token.
pub(crate) fn value(kind: Kind, token: &str) -> String {
    static REGEXES: OnceLock<[regex::Regex; 5]> = OnceLock::new();
    let [descr, acc_title, title, spaces, breaks] = REGEXES.get_or_init(|| {
        [
            // JavaScript's `\s` before the brace.
            regex::Regex::new(&format!(r"accDescr(?:[\t ]*:([^\n\r]*)|{}*\{{([^}}]*)\}})", super::JS_SPACE_CLASS)).expect("accDescr regex"),
            regex::Regex::new(r"accTitle[\t ]*:([^\n\r]*)").expect("accTitle regex"),
            regex::Regex::new(r"title([\t ][^\n\r]*|)").expect("title regex"),
            regex::Regex::new(r"[\t ]{2,}").expect("spaces regex"),
            regex::Regex::new(r"[\n\r]{2,}").expect("breaks regex"),
        ]
    });
    let re = match kind {
        Kind::AccDescr => descr,
        Kind::AccTitle => acc_title,
        Kind::Title => title,
    };
    let Some(m) = re.captures(token) else {
        return String::new();
    };
    if let Some(single) = m.get(1) {
        let trimmed = single.as_str().trim_matches(js_space);
        return spaces.replace_all(trimmed, " ").into_owned();
    }
    if let Some(multi) = m.get(2) {
        let s = js_strip_line_starts(multi.as_str());
        let s = js_strip_line_ends(&s);
        let s = spaces.replace_all(&s, " ");
        return breaks.replace_all(&s, "\n").into_owned();
    }
    String::new()
}

/// JavaScript line terminators (multiline `^` and `$`).
fn js_line_break(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `s.replace(/^\s*/gm, '')` with JavaScript's `\s` and line anchors.
pub(crate) fn js_strip_line_starts(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if i == 0 || js_line_break(chars[i - 1]) {
            while i < chars.len() && js_space(chars[i]) {
                i += 1;
            }
        }
        if let Some(&c) = chars.get(i) {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// `s.replace(/\s+$/gm, '')` with JavaScript's `\s` and line anchors: a
/// white space run loses its longest prefix that ends at a line end.
pub(crate) fn js_strip_line_ends(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if !js_space(chars[i]) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut j = i;
        while j < chars.len() && js_space(chars[j]) {
            j += 1;
        }
        // The longest match from `i`: up to the input end, or else up to
        // the last line terminator inside the run.
        let end = if j == chars.len() {
            Some(j)
        } else {
            (i + 1..j).rev().find(|&k| js_line_break(chars[k]))
        };
        match end {
            Some(k) => i = k,
            None => {
                out.extend(&chars[i..j]);
                i = j;
            }
        }
    }
    out
}

/// `text.replace(/\n\s+/g, '\n')` with JavaScript `\s`: how
/// `populateCommonDb` and the flowchart, class, state, ER, requirement and
/// sequence dbs' `setAccDescription` store an accessibility description.
pub(crate) fn collapse_newline_space(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '\n' {
            while chars.peek().is_some_and(|c| js_space(*c)) {
                chars.next();
            }
        }
    }
    out
}

/// The accessible title an `accTitle` statement's `text` stands for: the
/// text as written, its entity codes (`#name;`) read. It is no label
/// (Mermaid 13): a tag, an `&` and an `&name;` in it are text, which the
/// SVG writer escapes.
pub(crate) fn acc_title(text: &str) -> String {
    text_value(text).trim_start_matches(js_space).to_owned()
}

/// The accessible description an `accDescr` statement's `text` stands for,
/// read as [`acc_title`] reads a title, white space after its line breaks
/// dropped.
pub(crate) fn acc_description(text: &str) -> String {
    collapse_newline_space(&text_value(text))
}

/// `commonDb` after `Diagram.fromText` and `populateCommonDb(ast, db)`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommonDb {
    pub(crate) title: LabelText,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
}

/// The front matter `title`, then `populateCommonDb`: `accDescr`,
/// `accTitle` and `title` when the parse has them. `titles` reads the title
/// of a family that draws it as a label with markup; any other draws it as
/// written, its character references read.
pub(crate) fn populate(statements: &Statements, frontmatter_title: Option<&str>, titles: Option<Reader<'_>>) -> Result<CommonDb> {
    let title = match statements.title.as_deref().filter(|s| !s.is_empty()).or(frontmatter_title) {
        Some(t) => match titles {
            Some(reader) => reader.label(t)?,
            None => characters(t).into(),
        },
        None => LabelText::default(),
    };
    let mut db = CommonDb {
        title,
        ..CommonDb::default()
    };
    if let Some(d) = statements.acc_descr.as_deref().filter(|s| !s.is_empty()) {
        db.acc_description = acc_description(d);
    }
    if let Some(t) = statements.acc_title.as_deref().filter(|s| !s.is_empty()) {
        db.acc_title = acc_title(t);
    }
    Ok(db)
}

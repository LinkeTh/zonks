//! Lexer rules Mermaid's line-based jison grammars (journey, timeline)
//! share, in their order: comments, line breaks, white space, `#`
//! comments, and the `accTitle`/`accDescr` statements with their value
//! states. The grammars are `case-insensitive`: keywords compare ASCII
//! letters without case (JavaScript's non-Unicode `/i` folds no other
//! character to ASCII).
use super::js_space;

/// What the leading rules make of the input at a position.
#[derive(Debug, PartialEq)]
pub(crate) enum Lead {
    /// A comment or white space of this length (skipped).
    Skip(usize),
    /// A run of line breaks of this length.
    Newline(usize),
}

fn to_line_end(rest: &str) -> usize {
    rest.find('\n').unwrap_or(rest.len())
}

/// The `\s*` run at the start of `rest`.
pub(crate) fn spaces_len(rest: &str) -> usize {
    rest.find(|c| !js_space(c)).unwrap_or(rest.len())
}

/// `%(?!\{)[^\n]*`, `[^\}]%%[^\n]*`, `[\n]+`, `\s+`, `#[^\n]*`.
pub(crate) fn lead(rest: &str) -> Option<Lead> {
    let first = rest.chars().next()?;
    let after = &rest[first.len_utf8()..];
    if first == '%' && !after.starts_with('{') {
        return Some(Lead::Skip(to_line_end(rest)));
    }
    if first != '}' && after.starts_with("%%") {
        let start = first.len_utf8() + 2;
        return Some(Lead::Skip(start + to_line_end(&rest[start..])));
    }
    if first == '\n' {
        return Some(Lead::Newline(rest.len() - rest.trim_start_matches('\n').len()));
    }
    if js_space(first) {
        return Some(Lead::Skip(spaces_len(rest)));
    }
    (first == '#').then(|| Lead::Skip(to_line_end(rest)))
}

/// Whether `rest` starts with keyword `kw` (ASCII case-insensitively).
pub(crate) fn keyword(rest: &str, kw: &str) -> bool {
    rest.get(..kw.len()).is_some_and(|h| h.eq_ignore_ascii_case(kw))
}

/// Whether `rest` starts with keyword `kw` followed by a word boundary
/// (`kw\b`, ASCII word characters).
pub(crate) fn keyword_bounded(rest: &str, kw: &str) -> bool {
    keyword(rest, kw) && !rest[kw.len()..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// An accessibility statement.
#[derive(Debug, PartialEq)]
pub(crate) enum Acc<'a> {
    /// `accTitle\s*:\s*` and its `[^\n]*` value.
    Title(&'a str),
    /// `accDescr\s*:\s*` and its value, or `accDescr\s*\{\s*`, `[^\}]*`
    /// and `}` (an unclosed block runs to the end of the input). An empty
    /// closed block yields no statement (`None`).
    Descr(Option<&'a str>),
}

/// The accessibility statement at the start of `rest` and its length.
pub(crate) fn acc(rest: &str) -> Option<(Acc<'_>, usize)> {
    for (kw, title) in [("accTitle", true), ("accDescr", false)] {
        if !keyword(rest, kw) {
            continue;
        }
        let gap = kw.len() + spaces_len(&rest[kw.len()..]);
        let tail = &rest[gap..];
        if let Some(after) = tail.strip_prefix(':') {
            let start = gap + 1 + spaces_len(after);
            let end = start + to_line_end(&rest[start..]);
            let value = &rest[start..end];
            return Some((if title { Acc::Title(value) } else { Acc::Descr(Some(value)) }, end));
        }
        if let Some(after) = tail.strip_prefix('{').filter(|_| !title) {
            let start = gap + 1 + spaces_len(after);
            let close = rest[start..].find('}');
            let end = start + close.unwrap_or(rest.len() - start);
            let value = &rest[start..end];
            let len = (end + 1).min(rest.len());
            let value = (!value.is_empty() || close.is_none()).then_some(value);
            return Some((Acc::Descr(value), len));
        }
    }
    None
}

//! Mermaid 13's `MARKDOWN_NOT_READ`: Markdown is read only in a Markdown
//! string (`"`…`"`) or with `markdownAlwaysOn`; a plain label that holds
//! some is drawn as written and says so, once per render (its
//! `markdown-warning.ts`).
use serde_json::Value;
use zonks_num::string::is_whitespace as space;

/// The message of the warning for Markdown drawn as written.
pub(crate) const MARKDOWN_NOT_READ: &str =
    "Markdown is read only in a Markdown string (\"`…`\") or with `markdownAlwaysOn: true`; it is drawn as written";

/// Warns when the plain label `text` (its text as written, before its
/// markup is read) holds Markdown Mermaid 13 would have read.
pub(crate) fn check(text: &str, config: &Value) {
    // Most labels hold none of the marks.
    if !text.bytes().any(|b| matches!(b, b'*' | b'_' | b'(')) {
        return;
    }
    let images = config.get("imageLabels").and_then(Value::as_bool) == Some(true);
    if has_markdown(text, images) {
        crate::engine::warn(crate::engine::WarningKind::UnsupportedMarkup, MARKDOWN_NOT_READ);
    }
}

/// Whether `text` holds an emphasis pair, a Markdown link or (with
/// `images`) a Markdown image outside math and code spans.
fn has_markdown(text: &str, images: bool) -> bool {
    let pairs = text.contains(['*', '_']);
    let links = text.contains("](");
    if !pairs && !links {
        return false;
    }
    // A written `\n` is a line break by now.
    let text = zonks_html::literal::with_written_breaks(text);
    pairs && has_pair(&text) || links && prepared_for_links(&text).split('\n').any(|line| has_link(line, images))
}

/// JavaScript's `\w`.
fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The end of the `$$…$$` math that opens at `at`.
fn math_end(text: &str, at: usize) -> Option<usize> {
    let rest = text[at..].strip_prefix("$$")?;
    rest.find("$$").map(|end| at + 2 + end + 2)
}

/// Whether `text` holds a pair of `**`, `__`, `*` or `_` around text in one
/// line, outside math and code spans (`RE_PAIR`): the opening mark not
/// after a word character, the closing one not before one or a file
/// extension, neither next to a blank or another mark. So `snake_case`,
/// `__init__.py`, `2*3*4`, `a * b` and `[*]` hold none.
fn has_pair(text: &str) -> bool {
    let bytes = text.as_bytes();
    // Per mark (`*`, `_`, `**`, `__`): the line's end up to which `closes`
    // was read and its last closing mark there.
    let mut closes: [Option<(usize, Option<usize>)>; 4] = [None; 4];
    // No math or code span closes after a failed search.
    let (mut math, mut code) = (true, true);
    let mut before = None;
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let skipped = match c {
            '$' if math && bytes.get(at + 1) == Some(&b'$') => {
                let end = math_end(text, at);
                math = end.is_some();
                end
            }
            '`' if code => {
                let end = text[at + 1..].find('`').map(|end| at + 1 + end + 1);
                code = end.is_some();
                end
            }
            _ => None,
        };
        if let Some(end) = skipped {
            before = text[..end].chars().next_back();
            at = end;
            continue;
        }
        if matches!(c, '*' | '_') && !before.is_some_and(word) {
            let double = bytes.get(at + 1) == Some(&bytes[at]);
            let mark = if double { &text[at..at + 2] } else { &text[at..at + 1] };
            let from = at + mark.len();
            if let Some(first) = text[from..].chars().next().filter(|&c| !space(c) && !matches!(c, '*' | '_')) {
                let kind = usize::from(c == '_') + 2 * usize::from(double);
                let last = match closes[kind] {
                    Some((end, last)) if from <= end => last,
                    _ => {
                        let end = text[from..].find('\n').map_or(text.len(), |i| from + i);
                        let last = last_close(&text[..end], from, mark, text);
                        closes[kind] = Some((end, last));
                        last
                    }
                };
                if last.is_some_and(|last| last >= from + first.len_utf8()) {
                    return true;
                }
            }
        }
        before = Some(c);
        at += c.len_utf8();
    }
    false
}

/// The last place in `line` after `from` where `mark` closes a pair, its
/// surroundings read in `text` (which `line` starts).
fn last_close(line: &str, from: usize, mark: &str, text: &str) -> Option<usize> {
    // Not `rmatch_indices`: a single mark also closes inside a run of them.
    line[from..].char_indices().rev().map(|(i, _)| from + i).find(|&at| {
        let before = text[..at].chars().next_back();
        let after = text.get(at + mark.len()..).unwrap_or_default();
        let after = after.strip_prefix('.').unwrap_or(after);
        line[at..].starts_with(mark) && before.is_some_and(|c| !space(c) && !matches!(c, '*' | '_')) && !after.starts_with(word)
    })
}

/// Whether the character at `at` is a backslash escaping punctuation.
fn escape(text: &str, at: usize) -> bool {
    text[at..].starts_with('\\') && text[at + 1..].starts_with(|c: char| c.is_ascii_punctuation())
}

/// The closing backtick of the code span that opens at `at` (not empty).
fn code_end(text: &str, at: usize) -> Option<usize> {
    let end = text[at..].strip_prefix('`')?.find('`')?;
    (end > 0).then_some(at + 1 + end)
}

/// The length of the `<br>` that starts `text`.
fn break_len(text: &str) -> Option<usize> {
    let rest = text.strip_prefix('<')?;
    let rest = rest.get(..2).filter(|b| b.eq_ignore_ascii_case("br")).map(|_| &rest[2..])?;
    let rest = rest.trim_start_matches(space);
    let rest = rest.strip_prefix('/').unwrap_or(rest).strip_prefix('>')?;
    Some(text.len() - rest.len())
}

/// `text` for the link search: math as one character (a line break when it
/// spans lines) and each `<br>` and line end as `\n`; escapes and code
/// spans stay as they are.
fn prepared_for_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut math, mut code) = (true, true);
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        if c == '\\' && escape(text, at) {
            out.push_str(&text[at..at + 2]);
            at += 2;
            continue;
        }
        if c == '`' && code {
            code = text[at + 1..].contains('`');
            if let Some(end) = code_end(text, at)
                && let span = &text[at..=end]
                && !span.contains(['\r', '\n'])
                && !span.match_indices('<').any(|(i, _)| break_len(&span[i..]).is_some())
            {
                out.push_str(span);
                at = end + 1;
                continue;
            }
        }
        if c == '$' && math && text[at..].starts_with("$$") {
            if let Some(end) = math_end(text, at) {
                out.push(if text[at..end].contains(['\r', '\n']) { '\n' } else { '.' });
                at = end;
                continue;
            }
            math = false;
        }
        let line_break = match c {
            '\r' => Some(if text[at..].starts_with("\r\n") { 2 } else { 1 }),
            _ => break_len(&text[at..]),
        };
        if let Some(len) = line_break {
            out.push('\n');
            at += len;
            continue;
        }
        out.push(c);
        at += c.len_utf8();
    }
    out
}

/// A Markdown link `[label](dest "title")` of a line: whether its label is
/// blank, its destination, and where it ends.
struct Link {
    blank: bool,
    dest: String,
    end: usize,
}

/// Whether `line` holds a Markdown link, or (with `images`) an image, whose
/// destination looks like one (a URL, path, file name or anchor): prose
/// such as `see [1](2)` holds none.
fn has_link(line: &str, images: bool) -> bool {
    if !line.contains("](") {
        return false;
    }
    let links = links(line);
    let mut escaped_bang = false;
    let mut code = true;
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        if c == '\\' && escape(line, at) {
            escaped_bang = line[at + 1..].starts_with('!');
            at += 2;
            continue;
        }
        if c == '`' && code {
            code = line[at + 1..].contains('`');
            if let Some(end) = code_end(line, at) {
                at = end + 1;
                escaped_bang = false;
                continue;
            }
        }
        if c == '['
            && let Some(link) = links.get(&at)
        {
            let mut before = line[..at].chars().rev();
            let mut previous = before.next();
            let image = previous == Some('!') && !escaped_bang;
            if image {
                previous = before.next();
            }
            let active = if image { images } else { !link.blank };
            if active && !previous.is_some_and(word) && is_destination(&link.dest) {
                return true;
            }
            at = link.end;
            escaped_bang = false;
            continue;
        }
        escaped_bang = false;
        at += c.len_utf8();
    }
    false
}

/// `RE_LINK_DEST`: `mailto:` with an address, or any of `.`, `/` and `#`
/// (which `scheme://` holds).
fn is_destination(dest: &str) -> bool {
    dest.contains(['.', '/', '#'])
        || dest.get(..7).is_some_and(|scheme| scheme.eq_ignore_ascii_case("mailto:")) && dest[7..].starts_with(|c: char| !space(c))
}

/// The links of `line` by the place of their `[` (`bracketMap`).
fn links(line: &str) -> std::collections::HashMap<usize, Link> {
    let mut open = vec![];
    let mut links = std::collections::HashMap::new();
    let last_paren = line.rfind(')').unwrap_or(0);
    let mut code = true;
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        let mut next = at + c.len_utf8();
        match c {
            '[' => open.push(at),
            ']' => {
                if let Some(start) = open.pop()
                    && at < last_paren
                    && line[next..].starts_with('(')
                    && let Some((dest, end)) = link_tail(line, next + 1)
                {
                    let blank = line[start + 1..at].trim_matches(space).is_empty();
                    links.insert(start, Link { blank, dest, end });
                    next = end;
                }
            }
            '\\' => next += line[next..].chars().next().map_or(0, char::len_utf8),
            '`' if code => {
                code = line[next..].contains('`');
                if let Some(end) = code_end(line, at) {
                    next = end + 1;
                }
            }
            '<' => next = tag_end(line, at).unwrap_or(next),
            _ => {}
        }
        at = next;
    }
    links
}

/// The end of the HTML tag that opens at `at`, whose attributes may hold
/// brackets.
fn tag_end(line: &str, at: usize) -> Option<usize> {
    let name = &line[at + 1..];
    let len = name.find(|c: char| !(word(c) || matches!(c, ':' | '-'))).unwrap_or(name.len());
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || !name[len..].starts_with(|c: char| space(c) || matches!(c, '/' | '>')) {
        return None;
    }
    let mut quote = None;
    for (i, c) in name[len..].char_indices() {
        match (quote, c) {
            (Some(q), _) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(at + 1 + len + i + 1),
            (None, '<' | ']') => return None,
            (None, _) => {}
        }
    }
    None
}

/// The destination after a link's `](` and the end of the link.
fn link_tail(line: &str, from: usize) -> Option<(String, usize)> {
    let blanks = |at: usize| at + line[at..].len() - line[at..].trim_start_matches([' ', '\t']).len();
    let start = blanks(from);
    let (dest, end) = if line[start..].starts_with('<') {
        delimited(line, start, '>', Some('<'))?
    } else {
        bare_destination(line, start)?
    };
    if dest.trim_matches(space).is_empty() {
        return None;
    }
    let mut at = blanks(end);
    if at > end
        && let Some(quote) = line[at..].chars().next().filter(|c| matches!(c, '"' | '\''))
    {
        at = blanks(delimited(line, at, quote, None)?.1);
    }
    line[at..].starts_with(')').then_some((dest, at + 1))
}

/// The text from the delimiter at `from` to `close`, escapes undone, and
/// the place after it.
fn delimited(line: &str, from: usize, close: char, forbidden: Option<char>) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut at = from + 1;
    while let Some(c) = line[at..].chars().next() {
        if c == close {
            return Some((out, at + 1));
        }
        if Some(c) == forbidden {
            return None;
        }
        at += usize::from(escape(line, at));
        let c = line[at..].chars().next()?;
        out.push(c);
        at += c.len_utf8();
    }
    None
}

/// The most parentheses a bare destination nests (`MAX_PARENS`).
const MAX_PARENS: usize = 32;

/// A destination up to a blank or the link's `)`, escapes undone.
fn bare_destination(line: &str, from: usize) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut depth = 0;
    let mut at = from;
    while let Some(mut c) = line[at..].chars().next() {
        if space(c) || (c == ')' && depth == 0) {
            break;
        }
        if escape(line, at) {
            at += 1;
            c = line[at..].chars().next()?;
        } else if c == '(' {
            depth += 1;
            if depth > MAX_PARENS {
                return None;
            }
        } else if c == ')' {
            depth -= 1;
        }
        out.push(c);
        at += c.len_utf8();
    }
    (depth == 0).then_some((out, at))
}

#[cfg(test)]
mod tests;

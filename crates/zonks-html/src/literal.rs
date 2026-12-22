//! Mermaid 13's reading of label markup (`packages/core/src/text`:
//! `formatting-tag.ts`, `link-label.ts`, `entities.ts`): which tags a label
//! draws and which character references it decodes. Everything else is
//! text, drawn as written.
//!
//! [`literal_markup`] runs before the label subset sanitizer
//! ([`crate::label`]): it escapes every `<` that starts no drawn tag and
//! every `&` of a reference Mermaid 13 does not decode, so the sanitizer
//! and the label parse see only the drawn tags and the drawn references,
//! and the rest reaches the measurement and the SVG as the text it is.
//!
//! The drawn tags:
//!
//! - the formatting tags `b`/`strong`, `i`/`em`, `u`/`ins`,
//!   `s`/`strike`/`del`, `sub`, `sup` and `br`, start or end, with any
//!   attributes (`<(\/?)(br|b|…)(?:\s[^<>]*)?\/?>`, any case);
//! - `<a …>` (up to the first `>` outside quotes, no `<` before it) and
//!   `</a>`, one link at a time: an `<a>` inside an open link and a `</a>`
//!   outside one are text;
//! - `<img …>` only when the integrator turned `imageLabels` on;
//! - `<span …>` and `</span>`: a zonks deviation. Mermaid 13 draws a
//!   `span` as text; zonks keeps its inline `style` colours (the only
//!   thing a `span` sets);
//! - with [`Markup::Internal`], also `p` and `code`: the paragraphs and
//!   code spans zonks itself writes around a label (`nonMarkdownToHTML`,
//!   the Markdown reader), never ones from the diagram source, which went
//!   through [`Markup::Label`] before.
//!
//! The decoded references (`entities.ts`): numeric ones (with or without
//! `;`), about seventy names with their `;`, and the first twenty of them
//! (HTML's legacy names) also without it, in text also as the start of a
//! longer word (`&copyright` is `©right`). Any other name is text
//! (`&alpha;` draws as written).
use std::borrow::Cow;

/// Which tags [`literal_markup`] keeps besides the formatting tags, links
/// and `span`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Markup {
    /// A label from the diagram source: `p` and `code` are text.
    Label,
    /// Markup zonks wrote around a label it already read as
    /// [`Markup::Label`]: its `p` and `code` elements are kept.
    Internal,
}

/// What [`literal_markup`] read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Literal {
    /// A `<` that starts a tag Mermaid 13 does not draw (a `<` before a
    /// letter, `/`, `!` or `?`: `<div>`,
    /// `List<T>`'s `<T>`, `<img>` without `imageLabels`) was escaped: the
    /// tag is drawn as written (Mermaid's `HTML_NOT_RENDERED`).
    pub tags: bool,
}

/// The formatting tags Mermaid 13 draws (`TAG_STYLE`), and `br`.
const FORMATTING: &[&str] = &["br", "b", "strong", "i", "em", "sub", "sup", "u", "ins", "s", "strike", "del"];

/// The names `entities.ts` decodes with their `;`; the first
/// [`LEGACY_NAMES`] also without it.
const NAMED: &[&str] = &[
    "amp", "lt", "gt", "quot", "nbsp", "shy", "copy", "reg", "deg", "plusmn", "times", "divide", "middot", "sect", "para", "pound", "yen", "cent",
    "laquo", "raquo", "apos", "trade", "bull", "hellip", "ndash", "mdash", "lsquo", "rsquo", "ldquo", "rdquo", "euro", "larr", "rarr", "uarr",
    "darr", "harr", "rArr", "lArr", "hArr", "ne", "le", "ge", "infin", "check", "hearts", "colon", "semi", "vert", "verbar", "lpar", "rpar", "lsqb",
    "rsqb", "lcub", "rcub", "num", "excl", "quest", "commat", "equals", "plus", "comma", "period", "sol", "bsol", "grave", "lowbar", "percnt",
    "dollar", "ast",
];

/// How many of [`NAMED`] are HTML's legacy names (`LEGACY`).
const LEGACY_NAMES: usize = 20;

/// `markup` with every `<` that starts no drawn tag written `&lt;` and
/// every `&` of a reference Mermaid 13 does not decode written `&amp;`
/// (see the module documentation), and what it read. Attribute values of
/// the kept tags are left as written. Borrowed when nothing changes.
pub fn literal_markup(markup: &str, rules: Markup, images: bool) -> (Cow<'_, str>, Literal) {
    let mut literal = Literal::default();
    if !markup.contains(['<', '&']) {
        return (Cow::Borrowed(markup), literal);
    }
    let bytes = markup.as_bytes();
    let mut out = String::with_capacity(markup.len() + 16);
    // The source copied up to here.
    let mut copied = 0;
    let mut link_open = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'<' => {
                if let Some(end) = kept_tag(markup, i, rules, images, &mut link_open) {
                    i = end;
                    continue;
                }
                out.push_str(&markup[copied..i]);
                out.push_str("&lt;");
                copied = i + 1;
                // A tag shape, not a comparison (`a < b`).
                literal.tags |= bytes
                    .get(i + 1)
                    .is_some_and(|&b| b.is_ascii_alphabetic() || matches!(b, b'/' | b'!' | b'?'));
            }
            b'&' => {
                if let Some(replacement) = reference(&markup[i + 1..]) {
                    out.push_str(&markup[copied..i]);
                    out.push_str(&replacement);
                    let len = reference_len(&markup[i + 1..]);
                    copied = i + 1 + len;
                    i = copied;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if copied == 0 {
        return (Cow::Borrowed(markup), literal);
    }
    out.push_str(&markup[copied..]);
    (Cow::Owned(out), literal)
}

/// The end of the drawn tag at `at` (a `<`), or `None` when it starts none.
fn kept_tag(markup: &str, at: usize, rules: Markup, images: bool, link_open: &mut bool) -> Option<usize> {
    let rest = &markup[at + 1..];
    let (closing, rest) = match rest.strip_prefix('/') {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let name_len = rest.bytes().take_while(u8::is_ascii_alphanumeric).count();
    let name = &rest[..name_len];
    let after = at + 1 + usize::from(closing) + name_len;
    let is = |n: &str| name.eq_ignore_ascii_case(n);
    if FORMATTING.iter().any(|n| is(n)) {
        return formatting_end(markup, after);
    }
    if is("a") {
        if closing {
            let end = close_end(markup, after).filter(|_| *link_open)?;
            *link_open = false;
            return Some(end);
        }
        if *link_open {
            return None;
        }
        // `<a(?=[\s>])`.
        let next = markup[after..].chars().next()?;
        if !(next.is_whitespace() || next == '>') {
            return None;
        }
        let end = tag_end(markup, after)?;
        *link_open = true;
        return Some(end);
    }
    let element = is("span") || (images && is("img") && !closing) || (rules == Markup::Internal && (is("p") || is("code")));
    if !element {
        return None;
    }
    if closing {
        return close_end(markup, after);
    }
    let next = markup[after..].chars().next()?;
    if !(next.is_whitespace() || next == '>' || next == '/') {
        return None;
    }
    tag_end(markup, after)
}

/// The end of a formatting tag whose name ends at `from`:
/// `(?:\s[^<>]*)?\/?>`.
fn formatting_end(markup: &str, from: usize) -> Option<usize> {
    let rest = &markup[from..];
    let first = rest.chars().next()?;
    if first.is_whitespace() {
        let stop = rest.find(['<', '>'])?;
        return (rest.as_bytes()[stop] == b'>').then_some(from + stop + 1);
    }
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    rest.starts_with('>').then(|| markup.len() - rest.len() + 1)
}

/// The end of an end tag whose name ends at `from`: `\s*>`.
fn close_end(markup: &str, from: usize) -> Option<usize> {
    let rest = &markup[from..];
    let trimmed = rest.trim_start_matches(char::is_whitespace);
    trimmed.starts_with('>').then(|| markup.len() - trimmed.len() + 1)
}

/// `tagEnd`: the index after the first `>` from `from` outside quotes;
/// `None` at a `<` outside quotes or without one.
fn tag_end(markup: &str, from: usize) -> Option<usize> {
    let mut quote = None;
    for (i, b) in markup.bytes().enumerate().skip(from) {
        match (quote, b) {
            (Some(q), _) if b == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return Some(i + 1),
            (None, b'<') => return None,
            _ => {}
        }
    }
    None
}

/// The length of the reference after an `&` that [`reference`] rewrites:
/// its name and its `;`.
fn reference_len(after: &str) -> usize {
    let len = after.bytes().take_while(u8::is_ascii_alphanumeric).count();
    len + usize::from(after.as_bytes().get(len) == Some(&b';'))
}

/// The longest legacy name `name` starts with (`namedAt`).
fn legacy_start(name: &str) -> Option<&'static str> {
    NAMED[..LEGACY_NAMES]
        .iter()
        .filter(|l| name.starts_with(**l))
        .max_by_key(|l| l.len())
        .copied()
}

/// Whether Mermaid 13 decodes `&name;` (`entityAt`): a name of its table,
/// or one that starts with a legacy name.
pub(crate) fn decodes(name: &str) -> bool {
    NAMED.contains(&name) || legacy_start(name).is_some()
}

/// How a named reference after an `&` is written so that the HTML parse
/// decodes it as `entityAt` does: `None` to leave it (numeric references,
/// no name, a name decoded as written), else its replacement for `&name;`
/// ([`reference_len`] bytes after the `&`): the legacy name it starts with,
/// terminated, and the rest as text; or, for a name Mermaid 13 does not
/// know, the whole as text.
fn reference(after: &str) -> Option<String> {
    let bytes = after.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let len = bytes.iter().take_while(|b| b.is_ascii_alphanumeric()).count();
    let name = &after[..len];
    let semi = bytes.get(len) == Some(&b';');
    if semi && NAMED.contains(&name) {
        return None;
    }
    let tail = if semi { ";" } else { "" };
    Some(match legacy_start(name) {
        Some(l) => format!("&{l};{}{tail}", &name[l.len()..]),
        None => format!("&amp;{name}{tail}"),
    })
}

/// The character reference after an `&` that Mermaid 13 decodes
/// (`entityAt`): the bytes of `after` it takes and the characters it stands
/// for.
pub fn decoded_reference(after: &str) -> Option<(usize, String)> {
    let decode = |reference: &str| crate::entities::character_reference(reference, crate::entities::Context::Text);
    if after.starts_with('#') {
        return decode(after);
    }
    let len = after.bytes().take_while(u8::is_ascii_alphanumeric).count();
    let name = &after[..len];
    if after[len..].starts_with(';') && NAMED.contains(&name) {
        return decode(&after[..=len]);
    }
    let legacy = legacy_start(name)?;
    let (_, chars) = decode(&format!("{legacy};"))?;
    Some((legacy.len(), chars))
}

/// The ranges of `text` that are `$$…$$` math (`RE_WRITTEN_BREAK`'s
/// first branch: lazy, an unclosed `$$` is none).
pub fn math_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut ranges = vec![];
    let mut from = 0;
    while let Some(open) = text[from..].find("$$").map(|i| from + i) {
        let Some(close) = text[open + 2..].find("$$").map(|i| open + 2 + i) else {
            break;
        };
        ranges.push(open..close + 2);
        from = close + 2;
    }
    ranges
}

/// The written line breaks of `text` (Mermaid 13's `labelSource`): every
/// `\n` (a backslash and an `n`, either case) outside `$$…$$` math, whose
/// TeX holds such pairs (`\neq`), as their byte ranges.
pub fn written_breaks(text: &str) -> Vec<std::ops::Range<usize>> {
    if !text.contains('\\') {
        return vec![];
    }
    let math = math_ranges(text);
    text.match_indices('\\')
        .filter(|&(i, _)| matches!(text.as_bytes().get(i + 1), Some(b'n' | b'N')))
        .filter(|&(i, _)| !math.iter().any(|m| m.contains(&i)))
        .map(|(i, _)| i..i + 2)
        .collect()
}

/// `text` with each written line break ([`written_breaks`]) as `<br>`.
pub fn with_written_breaks(text: &str) -> Cow<'_, str> {
    let breaks = written_breaks(text);
    if breaks.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 2 * breaks.len());
    let mut at = 0;
    for b in breaks {
        out.push_str(&text[at..b.start]);
        out.push_str("<br>");
        at = b.end;
    }
    out.push_str(&text[at..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests;

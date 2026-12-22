//! Mermaid's entity syntax in diagram text.
//!
//! `encodeEntities` turns `#name;` and `#123;` in the diagram source into
//! placeholders (`ﬂ°name¶ß`, `ﬂ°°123¶ß`), so that the parsers do not read
//! their `#` and `;`. [`decode_value`] turns them into the characters they
//! stand for once the text is plain (after line breaks and label markup
//! are read), which the output then escapes as any other text.
use std::borrow::Cow;

/// `ﬂ°°`, `ﬂ°` and `¶ß`.
const NUMERIC: &str = "\u{fb02}\u{b0}\u{b0}";
const AMPERSAND: &str = "\u{fb02}\u{b0}";
const SEMICOLON: &str = "\u{b6}\u{df}";

/// A placeholder at the start of `rest` whose name Mermaid 13 does not
/// decode (`#bogus;`): the name, which is drawn as `#name;`, as written
/// (`decodePlaceholders`), and the text after it.
fn unknown_name(rest: &str) -> Option<(&str, &str)> {
    let after = rest.strip_prefix(AMPERSAND)?;
    let len = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
    let (name, end) = after.split_at(len);
    let end = end.strip_prefix(SEMICOLON)?;
    (len > 0 && !crate::literal::decodes(name)).then_some((name, end))
}

/// `text` with its placeholders as the character references they stand for
/// (`&name;`, `&#123;`), for text read as label markup afterwards; an
/// unknown name is `#name;` again, as written.
pub fn placeholder_references(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(AMPERSAND) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((name, after)) = unknown_name(rest) {
            out.extend(["#", name, ";"]);
            rest = after;
        } else if let Some(after) = rest.strip_prefix(NUMERIC) {
            out.push_str("&#");
            rest = after;
        } else {
            out.push('&');
            rest = &rest[AMPERSAND.len()..];
        }
    }
    out.push_str(rest);
    out.replace(SEMICOLON, ";")
}

/// Where a value is read: character data or an attribute value (HTML
/// decodes a legacy named reference without `;` differently there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    Text,
    Attribute,
}

/// The plain characters raw text `raw` stands for: `¶ß` is `;`; a name
/// Mermaid 13 does not decode is `#name;`, as written; a `ﬂ°` or
/// `ﬂ°°` that starts a character reference (HTML's tokenizer rules for
/// `context`, the WHATWG named table) is replaced by the characters it
/// stands for, any other is a literal `&`. Only placeholder `&`s start a
/// reference (a literal `&` stays one); code points XML does not allow
/// (the C0 controls but tab, line feed and carriage return; U+FFFE,
/// U+FFFF) become U+FFFD.
pub fn decode_value(raw: &str, context: Context) -> Cow<'_, str> {
    if !raw.contains(AMPERSAND) && !raw.contains(SEMICOLON) {
        return Cow::Borrowed(raw);
    }
    // The placeholders replaced, with the offsets of the `&`s they wrote.
    let mut text = String::with_capacity(raw.len());
    let mut starts = vec![];
    let mut rest = raw;
    while !rest.is_empty() {
        if let Some((name, r)) = unknown_name(rest) {
            text.extend(["#", name, ";"]);
            rest = r;
        } else if let Some(r) = rest.strip_prefix(NUMERIC) {
            starts.push(text.len());
            text.push_str("&#");
            rest = r;
        } else if let Some(r) = rest.strip_prefix(AMPERSAND) {
            starts.push(text.len());
            text.push('&');
            rest = r;
        } else if let Some(r) = rest.strip_prefix(SEMICOLON) {
            text.push(';');
            rest = r;
        } else {
            let c = rest.chars().next().expect("non-empty");
            text.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for start in starts {
        if start < at {
            // Inside a reference an earlier `&` consumed.
            continue;
        }
        out.push_str(&text[at..start]);
        match character_reference(&text[start + 1..], context) {
            Some((len, chars)) => {
                out.extend(chars.chars().map(|c| if xml_char(c) { c } else { '\u{fffd}' }));
                at = start + 1 + len;
            }
            None => {
                out.push('&');
                at = start + 1;
            }
        }
    }
    out.push_str(&text[at..]);
    Cow::Owned(out)
}

/// `text` with the literal `&`s that start a character reference Mermaid 13
/// decodes as placeholders, so that [`decode_value`] reads these too; any
/// other `&` (`R&D`, `&alpha;`) is text.
pub fn references(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        let (before, after) = (&rest[..at], &rest[at + 1..]);
        out.push_str(before);
        let name = after.bytes().take_while(u8::is_ascii_alphanumeric).count();
        out.push_str(if after.starts_with('#') || crate::literal::decodes(&after[..name]) {
            AMPERSAND
        } else {
            "&"
        });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// An XML 1.0 `Char`.
pub(crate) fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}'))
}

/// The character reference HTML's tokenizer reads after an `&` at the
/// start of `after` in `context`: the bytes it consumes and the characters
/// it stands for. `None` when the `&` is literal text.
pub fn character_reference(after: &str, context: Context) -> Option<(usize, String)> {
    if let Some(number) = after.strip_prefix('#') {
        let (hex, digits_from) = match number.strip_prefix(['x', 'X']) {
            Some(h) => (true, h),
            None => (false, number),
        };
        let len = digits_from
            .bytes()
            .take_while(|b| if hex { b.is_ascii_hexdigit() } else { b.is_ascii_digit() })
            .count();
        if len == 0 {
            return None;
        }
        // Saturating: anything past U+10FFFF is out of range.
        let code = digits_from[..len].chars().fold(0u32, |acc, d| {
            let v = d.to_digit(16).expect("digit");
            acc.saturating_mul(if hex { 16 } else { 10 }).saturating_add(v)
        });
        let consumed = (number.len() - digits_from.len()) + 1 + len;
        let consumed = consumed + usize::from(digits_from[len..].starts_with(';'));
        return Some((consumed, numeric_character(code).to_string()));
    }
    let (len, first, second) = named_reference(after)?;
    // In an attribute, a match not ending in `;` followed by `=` or an
    // alphanumeric stays text.
    let next = after[len..].chars().next();
    if context == Context::Attribute && !after[..len].ends_with(';') && next.is_some_and(|c| c == '=' || c.is_ascii_alphanumeric()) {
        return None;
    }
    let chars = [first, second]
        .into_iter()
        .filter(|&c| c != 0)
        .map(|c| char::from_u32(c).unwrap_or('\u{fffd}'))
        .collect();
    Some((len, chars))
}

/// The longest named character reference that starts at `after`, its length
/// in bytes and its one or two Unicode scalar values.
pub(crate) fn named_reference(after: &str) -> Option<(usize, u32, u32)> {
    // The named character reference state: the longest name of the WHATWG
    // table (html5ever's copy, which also lists every prefix, valued (0, 0)).
    let mut matched = None;
    for (i, c) in after.char_indices() {
        if !(c.is_ascii_alphanumeric() || c == ';') {
            break;
        }
        let Some(&(first, second)) = html5ever::data::NAMED_ENTITIES.get(&after[..=i]) else {
            break;
        };
        if first != 0 {
            matched = Some((i + 1, first, second));
        }
        if c == ';' {
            break;
        }
    }
    matched
}

/// The numeric character reference end state: NUL, surrogates and code
/// points past U+10FFFF become U+FFFD, C1 controls with a windows-1252
/// meaning become that character; anything else is kept.
pub(crate) fn numeric_character(code: u32) -> char {
    const C1: [u32; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018,
        0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    let code = match code {
        0x80..=0x9F => C1[(code - 0x80) as usize],
        c => c,
    };
    if code == 0 {
        return '\u{fffd}';
    }
    char::from_u32(code).unwrap_or('\u{fffd}')
}

#[cfg(test)]
mod tests;

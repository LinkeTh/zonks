//! Output handling: post-processing of a finished engine SVG (characters
//! and attribute names XML rejects, the background, embedded fonts) and the
//! SVG tree renderers build on. Nothing here renders.
use anyhow::{Context, Result, ensure};

pub(crate) mod dom;
mod embed;
pub(crate) mod svg_text;
pub(crate) use embed::embed_fonts;
pub use embed::inline::{InlineStylesError, inline_styles};

/// Byte scanning eight bytes at a time: a word test flags each 8-byte
/// word that may hold a wanted byte (false positives only cost time), the
/// byte test finds it.
pub(crate) mod scan {
    const LOW: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;

    /// Whether some byte of `word` is `byte`.
    #[inline]
    pub(crate) fn has(word: u64, byte: u8) -> bool {
        let x = word ^ (u64::from(byte) * LOW);
        x.wrapping_sub(LOW) & !x & HIGH != 0
    }

    /// Whether some byte of `word` is below `bound` (at most 128).
    #[inline]
    pub(crate) fn has_below(word: u64, bound: u8) -> bool {
        word.wrapping_sub(u64::from(bound) * LOW) & !word & HIGH != 0
    }

    /// The first index at or after `from` whose byte `hit` accepts;
    /// `word` holds for every 8-byte word with such a byte.
    #[inline]
    pub(crate) fn find(bytes: &[u8], from: usize, word: impl Fn(u64) -> bool, hit: impl Fn(u8) -> bool) -> Option<usize> {
        let mut i = from;
        while let Some(chunk) = bytes.get(i..i + 8) {
            let w = u64::from_le_bytes(chunk.try_into().expect("eight bytes"));
            if word(w) {
                break;
            }
            i += 8;
        }
        bytes[i..].iter().position(|&b| hit(b)).map(|k| i + k)
    }
}

/// Rejects background colours other than a CSS colour: a named colour,
/// `transparent`, `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, or `rgb()`,
/// `rgba()`, `hsl()`, `hsla()` with numeric arguments (comma- or
/// space-separated, `/ alpha` in the latter form).
pub(crate) fn check_background(color: &str) -> Result<()> {
    ensure!(is_css_color(color), "unsupported background color {color:?}");
    Ok(())
}

fn is_css_color(color: &str) -> bool {
    let lower = color.to_ascii_lowercase();
    if lower == "transparent" || crate::theme::classes::is_named_color(&lower) {
        return true;
    }
    if let Some(hex) = lower.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let Some((name, rest)) = lower.split_once('(') else {
        return false;
    };
    let Some(args) = rest.strip_suffix(')') else {
        return false;
    };
    let hue = match name {
        "rgb" | "rgba" => false,
        "hsl" | "hsla" => true,
        _ => return false,
    };
    let number = |arg: &str, angle: bool| {
        let digits = ["deg", "grad", "rad", "turn", "%"]
            .iter()
            .filter(|unit| angle || **unit == "%")
            .find_map(|unit| arg.strip_suffix(unit))
            .unwrap_or(arg);
        let digits = digits.strip_prefix(['+', '-']).unwrap_or(digits);
        let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
        !(int.is_empty() && frac.is_empty()) && int.bytes().all(|b| b.is_ascii_digit()) && frac.bytes().all(|b| b.is_ascii_digit())
    };
    let (channels, alpha): (Vec<&str>, Option<&str>) = if args.contains(',') {
        let parts: Vec<&str> = args.split(',').map(str::trim).collect();
        match parts.len() {
            3 => (parts, None),
            4 => (parts[..3].to_vec(), Some(parts[3])),
            _ => return false,
        }
    } else {
        let (channels, alpha) = match args.split_once('/') {
            Some((channels, alpha)) => (channels, Some(alpha.trim())),
            None => (args, None),
        };
        (channels.split_whitespace().collect(), alpha)
    };
    channels.len() == 3 && channels.iter().enumerate().all(|(i, c)| number(c, hue && i == 0)) && alpha.is_none_or(|a| number(a, false))
}

/// The opening SVG tag, excluding its final `>`.
fn root_tag(svg: &str) -> Result<std::ops::Range<usize>> {
    let start = svg.find("<svg").context("output is not an SVG document")?;
    let end = tag_end(svg.as_bytes(), start);
    ensure!(svg.as_bytes()[end - 1] == b'>', "unterminated root SVG tag");
    Ok(start..end - 1)
}

/// Some Mermaid renderers omit the literal id `id` from their root.
/// The native stylesheet needs its matching ID even for that spelling.
pub(crate) fn restore_scope_id(svg: &mut String) -> Result<()> {
    let root = root_tag(svg)?;
    // All family writers serialize attributes with double quotes.
    if !svg[root.clone()].contains(" id=\"") {
        svg.insert_str(root.start + "<svg".len(), " id=\"id\"");
    }
    Ok(())
}

/// Paints `color` behind the diagram: `background-color` appended to the
/// root `<svg>` style.
pub(crate) fn background(svg: &str, color: &str) -> Result<String> {
    check_background(color)?;
    let root = root_tag(svg)?;
    let (start, end) = (root.start, root.end);
    let tag = &svg[root];
    let declaration = format!("background-color: {color};");
    let tag = if let Some(at) = tag.find(" style=\"") {
        let value_start = at + " style=\"".len();
        let value_end = value_start + tag[value_start..].find('"').context("unterminated style")?;
        let value = tag[value_start..value_end].trim_end();
        let value = if value.is_empty() {
            declaration
        } else if value.ends_with(';') {
            format!("{value} {declaration}")
        } else {
            format!("{value}; {declaration}")
        };
        format!("{}{value}{}", &tag[..value_start], &tag[value_end..])
    } else {
        let name_end = "<svg".len();
        format!("{} style=\"{declaration}\"{}", &tag[..name_end], &tag[name_end..])
    };
    Ok(format!("{}{tag}{}", &svg[..start], &svg[end..]))
}

/// The output with every character XML 1.0 does not allow replaced by
/// U+FFFD: the C0 controls other than tab, line feed and carriage return,
/// and the noncharacters U+FFFE and U+FFFF (a Rust string holds no
/// surrogates). Mermaid copies them from labels into the SVG, which XML
/// parsers then reject; the replacement keeps a visible mark where the
/// input had one.
pub(crate) fn xml_chars(svg: String) -> String {
    let invalid = |c: char| matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}');
    // The same test over bytes: the controls are single bytes, U+FFFE and
    // U+FFFF are `EF BF BE` and `EF BF BF` (`EF` only ever leads a
    // character).
    let bytes = svg.as_bytes();
    let mut from = 0;
    let found = loop {
        let Some(at) = scan::find(bytes, from, |w| scan::has_below(w, 0x20) || scan::has(w, 0xEF), |b| b < 0x20 || b == 0xEF) else {
            break false;
        };
        let b = bytes[at];
        if (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r'))
            || (b == 0xEF && bytes.get(at + 1) == Some(&0xBF) && matches!(bytes.get(at + 2), Some(0xBE | 0xBF)))
        {
            break true;
        }
        from = at + 1;
    };
    if !found {
        return svg;
    }
    svg.replace(invalid, "\u{fffd}")
}

/// Every engine SVG: [`xml_chars`], then the check that every attribute
/// name is one XML can hold ([`xml_attribute_names`] drops none). No
/// producer writes such names: the tree's attribute names are the
/// renderers' own, labels are SVG text laid out from the parsed label (its
/// HTML attributes stay in the input), and the verbatim markup left (static
/// definitions, tree-view icons, registered icon bodies) is owned or
/// validated; a violation is an internal error, not a repair.
pub(crate) fn xml_output(svg: String) -> anyhow::Result<String> {
    let svg = xml_chars(svg);
    anyhow::ensure!(
        matches!(xml_attribute_names(&svg), std::borrow::Cow::Borrowed(_)),
        "the SVG holds an attribute XML cannot hold (an internal error)"
    );
    Ok(svg)
}

/// The SVG with the attributes XML cannot hold dropped from its start
/// tags: names that are not XML `Name`s (HTML labels may carry `data-*`
/// names DOMPurify allows, such as `data-×`), prefixed names whose prefix
/// is not bound where they stand (`xml`, the `xlink` the tree's serializer binds,
/// or an `xmlns:` attribute of the element or an ancestor), namespace
/// declarations XML rejects (an empty or reserved namespace), and repeated
/// attributes: the same name, or the same namespace and local name through
/// different prefixes (also after [`xml_chars`]' replacements; the first one
/// stays, as an HTML parser keeps it); [`xml_output`] requires that it drops
/// none. Text, comments and CDATA sections are copied unchanged, and
/// declarations are only read from attributes.
pub(crate) fn xml_attribute_names(svg: &str) -> std::borrow::Cow<'_, str> {
    let mut out = String::new();
    let mut copied = 0;
    let mut i = 0;
    let bytes = svg.as_bytes();
    // The open elements with the prefixes they bind, innermost last.
    let mut scopes: Vec<(&str, Vec<(String, String)>)> = vec![];
    let mut scratch = TagScratch::default();
    while let Some(lt) = svg[i..].find('<').map(|j| i + j) {
        let rest = &svg[lt..];
        let verbatim = [("<![CDATA[", "]]>"), ("<!--", "-->"), ("<?", "?>")]
            .iter()
            .find(|(open, _)| rest.starts_with(open));
        if let Some((open, close)) = verbatim {
            i = rest[open.len()..].find(close).map_or(svg.len(), |j| lt + open.len() + j + close.len());
            continue;
        }
        let end = tag_end(bytes, lt);
        let tag = &svg[lt..end];
        i = end;
        let (closing, name) = tag_name(tag);
        if closing {
            // Up to the matching start tag (an unclosed HTML `<br>` inside
            // it closes with it).
            if let Some(k) = scopes.iter().rposition(|(n, _)| *n == name) {
                scopes.truncate(k);
            }
            continue;
        }
        if tag.starts_with("<!") {
            continue;
        }
        // HTML void elements (`<br>` from `outerHTML`) have no content.
        let open = !tag.ends_with("/>") && !VOID.contains(&name);
        let Some((fixed, bindings)) = tag_attribute_names(tag, &scopes, &mut scratch) else {
            // Not a tag this scanner understands: kept, binding nothing.
            if open {
                scopes.push((name, vec![]));
            }
            continue;
        };
        if open {
            scopes.push((name, bindings));
        }
        if let Some(fixed) = fixed {
            out.push_str(&svg[copied..lt]);
            out.push_str(&fixed);
            copied = end;
        }
    }
    if copied == 0 {
        return std::borrow::Cow::Borrowed(svg);
    }
    out.push_str(&svg[copied..]);
    std::borrow::Cow::Owned(out)
}

const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NAMESPACE: &str = "http://www.w3.org/2000/xmlns/";
const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";

/// Buffers [`tag_attribute_names`] reuses from tag to tag.
#[derive(Default)]
struct TagScratch<'s> {
    attributes: Vec<(usize, usize, &'s str, &'s str)>,
    declarations: Vec<bool>,
}

/// The start tag without the attributes [`xml_attribute_names`] drops
/// (`None` when it keeps them all) and the prefixes it binds, given the
/// bindings of its ancestors; `None` for a tag the scanner cannot read.
#[expect(clippy::type_complexity)]
fn tag_attribute_names<'s>(
    tag: &'s str,
    scopes: &[(&str, Vec<(String, String)>)],
    scratch: &mut TagScratch<'s>,
) -> Option<(Option<String>, Vec<(String, String)>)> {
    let (_, name) = tag_name(tag);
    let body_start = 1 + name.len();
    // The attributes: (start of the leading white space, end, name, value).
    let TagScratch { attributes, declarations } = scratch;
    attributes.clear();
    let mut j = body_start;
    let b = tag.as_bytes();
    loop {
        let start = j;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() || b[j] == b'>' || b[j] == b'/' {
            break;
        }
        let name_start = j;
        while j < b.len() && !b[j].is_ascii_whitespace() && !matches!(b[j], b'=' | b'>' | b'/') {
            j += 1;
        }
        let name = &tag[name_start..j];
        let mut value = "";
        if j < b.len() && b[j] == b'=' {
            j += 1;
            if let Some(&q) = b.get(j).filter(|q| matches!(q, b'"' | b'\'')) {
                let close = tag[j + 1..].find(q as char).map_or(tag.len(), |k| j + 1 + k);
                value = &tag[j + 1..close];
                j = (close + 1).min(tag.len());
            } else {
                let value_start = j;
                while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                    j += 1;
                }
                value = &tag[value_start..j];
            }
        }
        if name.is_empty() {
            // A stray `=`: not an attribute this scanner understands.
            return None;
        }
        attributes.push((start, j.min(tag.len()), name, value));
    }
    // The element's own declarations (they apply to all its attributes).
    let mut bindings: Vec<(String, String)> = vec![];
    declarations.clear();
    declarations.resize(attributes.len(), false);
    for (k, &(_, _, name, value)) in attributes.iter().enumerate() {
        let Some(prefix) = name.strip_prefix("xmlns:") else {
            continue;
        };
        let uri = xml_unescape(value);
        let valid = xml_name(name)
            && nc_name(prefix)
            && prefix != "xmlns"
            && !uri.is_empty()
            && uri != XMLNS_NAMESPACE
            && ((prefix == "xml") == (uri == XML_NAMESPACE))
            && !bindings.iter().any(|(p, _)| p == prefix);
        if valid {
            bindings.push((prefix.to_owned(), uri));
            declarations[k] = true;
        }
    }
    let resolve = |prefix: &str| -> Option<&str> {
        bindings
            .iter()
            .chain(scopes.iter().rev().flat_map(|(_, b)| b))
            .find(|(p, _)| p == prefix)
            .map(|(_, uri)| uri.as_str())
            .or(match prefix {
                "xml" => Some(XML_NAMESPACE),
                "xlink" => Some(XLINK_NAMESPACE),
                _ => None,
            })
    };
    // Expanded names (namespace, local name) seen so far: a list on the
    // stack for the usual few attributes, a set beyond.
    let mut seen: [(&str, &str); 16] = [("", ""); 16];
    let mut seen_len = 0;
    let mut seen_set: std::collections::HashSet<(&str, &str)> = std::collections::HashSet::new();
    let many = attributes.len() > 16;
    let mut dropped = vec![];
    for (k, &(_, _, name, value)) in attributes.iter().enumerate() {
        let expanded = if !xml_name(name) {
            None
        } else if name == "xmlns" {
            let uri = xml_unescape(value);
            (uri != XML_NAMESPACE && uri != XMLNS_NAMESPACE).then_some((XMLNS_NAMESPACE, ""))
        } else if name.starts_with("xmlns:") {
            declarations[k].then(|| (XMLNS_NAMESPACE, &name[6..]))
        } else {
            match name.split_once(':') {
                None => Some(("", name)),
                Some((prefix, local)) if nc_name(prefix) && nc_name(local) => resolve(prefix).map(|uri| (uri, local)),
                Some(_) => None,
            }
        };
        let new = expanded.is_some_and(|e| {
            if many {
                seen_set.insert(e)
            } else if seen[..seen_len].contains(&e) {
                false
            } else {
                seen[seen_len] = e;
                seen_len += 1;
                true
            }
        });
        if !new {
            dropped.push(k);
        }
    }
    if dropped.is_empty() {
        return Some((None, bindings));
    }
    let mut out = String::with_capacity(tag.len());
    let mut at = 0;
    for k in dropped {
        let (start, end, _, _) = attributes[k];
        out.push_str(&tag[at..start]);
        at = end;
    }
    out.push_str(&tag[at..]);
    Some((Some(out), bindings))
}

/// An attribute value's characters: XML's predefined entities and
/// character references decoded (anything else is kept as written).
fn xml_unescape(value: &str) -> String {
    if !value.contains('&') {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').and_then(|semi| {
            let c = match &rest[1..semi] {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                r => r.strip_prefix('#').and_then(|n| {
                    match n.strip_prefix('x') {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => n.parse().ok(),
                    }
                    .and_then(char::from_u32)
                }),
            };
            c.map(|c| (c, semi + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Namespaces in XML 1.0 `NCName`: a `Name` without colons. Both parts of a
/// prefixed name (`QName`) must be one (`xmlns:1`, `xml:1` are not).
fn nc_name(name: &str) -> bool {
    !name.contains(':') && xml_name(name)
}

/// The XML 1.0 (fifth edition) `Name` production.
fn xml_name(name: &str) -> bool {
    if name.is_ascii() {
        // The production's ASCII part.
        let start = |b: u8| b == b':' || b == b'_' || b.is_ascii_alphabetic();
        let bytes = name.as_bytes();
        return bytes.first().is_some_and(|&b| start(b)) && bytes[1..].iter().all(|&b| start(b) || b == b'-' || b == b'.' || b.is_ascii_digit());
    }
    let start = |c: char| {
        matches!(c, ':' | 'A'..='Z' | '_' | 'a'..='z' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}'
            | '\u{f8}'..='\u{2ff}' | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}'
            | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}'
            | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}'
            | '\u{10000}'..='\u{effff}')
    };
    let mut chars = name.chars();
    chars.next().is_some_and(start)
        && chars.all(|c| {
            start(c)
                || matches!(c, '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}'
                    | '\u{203f}'..='\u{2040}')
        })
}

/// Markup written as text with each tab, line feed and carriage return
/// inside an attribute value as a character reference (`&#9;`, `&#10;`,
/// `&#13;`), as `XMLSerializer` writes them and XML parsers keep them (a
/// literal one normalizes to a space). Text, comments and CDATA sections
/// are copied unchanged. The tree's serializer writes its own attributes so
/// ([`dom::Dom::serialize`]); this is for markup it cannot see into (its
/// verbatim fragments) and the renderers that write their document as
/// text.
pub(crate) fn attribute_whitespace(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains(['\t', '\n', '\r']) {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        rest = &rest[lt..];
        let verbatim = [("<![CDATA[", "]]>"), ("<!--", "-->"), ("<?", "?>")]
            .iter()
            .find(|(open, _)| rest.starts_with(open));
        if let Some((open, close)) = verbatim {
            let end = rest[open.len()..].find(close).map_or(rest.len(), |j| open.len() + j + close.len());
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        // A tag: escape inside its quoted values, up to its `>`.
        let mut quote: Option<char> = None;
        let mut end = rest.len();
        for (i, c) in rest.char_indices() {
            match (quote, c) {
                (Some(q), c) if c == q => {
                    quote = None;
                    out.push(c);
                }
                (Some(_), '\t') => out.push_str("&#9;"),
                (Some(_), '\n') => out.push_str("&#10;"),
                (Some(_), '\r') => out.push_str("&#13;"),
                (None, '"' | '\'') => {
                    quote = Some(c);
                    out.push(c);
                }
                (None, '>') => {
                    out.push(c);
                    end = i + 1;
                    break;
                }
                _ => out.push(c),
            }
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// HTML void elements: `outerHTML` writes them without a closing slash.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
];

/// The end of the tag starting at `i`: after its `>` (skipping quoted
/// attribute values), or the end of the input.
fn tag_end(bytes: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    loop {
        let found = scan::find(
            bytes,
            j,
            |w| scan::has(w, b'"') || scan::has(w, b'\'') || scan::has(w, b'>'),
            |b| matches!(b, b'"' | b'\'' | b'>'),
        );
        let Some(at) = found else {
            return bytes.len();
        };
        let q = bytes[at];
        if q == b'>' {
            return at + 1;
        }
        // Up to the closing quote.
        match scan::find(bytes, at + 1, |w| scan::has(w, q), |b| b == q) {
            Some(close) => j = close + 1,
            None => return bytes.len(),
        }
    }
}

/// Whether `tag` is a closing tag, and its element name.
fn tag_name(tag: &str) -> (bool, &str) {
    let t = &tag[1..];
    let (closing, t) = match t.strip_prefix('/') {
        Some(t) => (true, t),
        None => (false, t),
    };
    let len = t.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(t.len());
    (closing, &t[..len])
}

#[cfg(test)]
mod tests;

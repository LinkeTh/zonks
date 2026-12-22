//! Output handling: post-processing of a finished engine SVG (characters
//! and attribute names XML rejects, the background, embedded fonts) and the
//! SVG tree renderers build on. Nothing here renders.
use anyhow::{Context, Result, ensure};

pub(crate) mod dom;
mod embed;
pub(crate) mod paint;
pub(crate) mod svg_text;
pub(crate) use embed::embed_fonts;
pub use embed::faces::split_text_by_face;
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

    /// Whether some byte of `word` with the bits `clear` cleared is `byte`:
    /// two bytes that differ in one bit in one test.
    #[inline]
    pub(crate) fn has_masked(word: u64, clear: u8, byte: u8) -> bool {
        has(word & !(u64::from(clear) * LOW), byte)
    }

    /// The first index at or after `from` whose byte `hit` accepts;
    /// `word` holds for every 8-byte word with such a byte (and may hold
    /// for others), but not for one of the letter `a` alone.
    #[inline]
    pub(crate) fn find(bytes: &[u8], from: usize, word: impl Fn(u64) -> bool, hit: impl Fn(u8) -> bool) -> Option<usize> {
        let mut i = from;
        while let Some(chunk) = bytes.get(i..i + 8) {
            let w = u64::from_le_bytes(chunk.try_into().expect("eight bytes"));
            if word(w)
                && let Some(k) = chunk.iter().position(|&b| hit(b))
            {
                return Some(i + k);
            }
            i += 8;
        }
        let rest = &bytes[i..];
        if rest.is_empty() {
            return None;
        }
        // The rest as one word: the last eight bytes, or padded.
        let w = match bytes.last_chunk() {
            Some(last) => u64::from_le_bytes(*last),
            None => rest.iter().fold(u64::from(b'a') * LOW, |w, &b| w << 8 | u64::from(b)),
        };
        if !word(w) {
            return None;
        }
        rest.iter().position(|&b| hit(b)).map(|k| i + k)
    }
}

/// Rejects background colours other than a CSS colour
/// ([`zonks_html::style_attribute::is_colour`]) and those built on
/// `currentColor` (alone, mixed or as a relative colour's origin), which
/// has no colour of its own on the canvas.
pub(crate) fn check_background(color: &str) -> Result<()> {
    ensure!(
        !color.to_ascii_lowercase().contains("currentcolor") && zonks_html::style_attribute::is_colour(color),
        "unsupported background color {color:?}"
    );
    Ok(())
}

/// The opening SVG tag, excluding its final `>`.
fn root_tag(svg: &str) -> Result<std::ops::Range<usize>> {
    let start = svg.find("<svg").context("output is not an SVG document")?;
    let end = tag_end(svg.as_bytes(), start);
    ensure!(svg.as_bytes()[end - 1] == b'>', "unterminated root SVG tag");
    Ok(start..end - 1)
}

/// A renderer's finished SVG: written by the SVG tree, which may have made
/// [`xml_output`]'s attribute checks while writing it
/// ([`dom::Dom::document`]), or written as text.
#[derive(Debug)]
pub(crate) struct Rendered {
    svg: String,
    /// The tree's writer found that [`scan_attributes`] (with the URI
    /// check) keeps every attribute of `svg` as it is. Only the writer sets
    /// it; every change to `svg` clears it.
    checked: bool,
}

impl Rendered {
    /// A document written as text: [`xml_output`] checks all of it.
    pub(crate) fn text(svg: String) -> Self {
        Self { svg, checked: false }
    }

    /// The markup, unchecked from here on.
    #[cfg(test)]
    pub(crate) fn into_string(self) -> String {
        self.svg
    }
}

impl std::ops::Deref for Rendered {
    type Target = str;
    fn deref(&self) -> &str {
        &self.svg
    }
}

/// Some Mermaid renderers omit the literal id `id` from their root.
/// The native stylesheet needs its matching ID even for that spelling.
pub(crate) fn restore_scope_id(svg: &mut Rendered) -> Result<()> {
    let root = root_tag(&svg.svg)?;
    // All family writers serialize attributes with double quotes.
    if !svg.svg[root.clone()].contains(" id=\"") {
        svg.svg.insert_str(root.start + "<svg".len(), " id=\"id\"");
        svg.checked = false;
    }
    Ok(())
}

/// Paints `color` behind the diagram: `background-color` appended to the
/// root `<svg>` style ([`background`]).
pub(crate) fn paint_background(svg: Rendered, color: &str) -> Result<Rendered> {
    Ok(Rendered::text(background(&svg.svg, color)?))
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
    if !has_invalid_xml_chars(&svg) {
        return svg;
    }
    svg.replace(invalid, "\u{fffd}")
}

/// Whether `svg` holds a character [`xml_chars`] replaces.
fn has_invalid_xml_chars(svg: &str) -> bool {
    // The test over bytes: the controls are single bytes, U+FFFE and
    // U+FFFF are `EF BF BE` and `EF BF BF` (`EF` only ever leads a
    // character).
    let bytes = svg.as_bytes();
    let mut from = 0;
    loop {
        let Some(at) = scan::find(bytes, from, |w| scan::has_below(w, 0x20) || scan::has(w, 0xEF), |b| b < 0x20 || b == 0xEF) else {
            return false;
        };
        let b = bytes[at];
        if (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r'))
            || (b == 0xEF && bytes.get(at + 1) == Some(&0xBF) && matches!(bytes.get(at + 2), Some(0xBE | 0xBF)))
        {
            return true;
        }
        from = at + 1;
    }
}

/// Every engine SVG: [`xml_chars`], then the check that every attribute
/// name is one XML can hold ([`xml_attribute_names`] drops none), and the
/// attributes Mermaid's final DOMPurify pass removes for their value
/// ([`zonks_html::sanitize::uri_check_keeps`]: a user's `stroke:foo:bar`
/// colour on a marker) dropped, the element kept. No
/// producer writes names XML cannot hold: the tree's attribute names are the
/// renderers' own, labels are SVG text laid out from the parsed label (its
/// HTML attributes stay in the input), and the verbatim markup left (static
/// definitions, tree-view icons, registered icon bodies) is owned or
/// validated; a violation is an internal error, not a repair.
///
/// A document the tree's writer checked ([`Rendered`]) and [`xml_chars`]
/// leaves as it is is not scanned again: the writer found that the scan
/// keeps it as it is.
pub(crate) fn xml_output(svg: Rendered) -> anyhow::Result<String> {
    let Rendered { svg, checked, .. } = svg;
    if checked && !has_invalid_xml_chars(&svg) {
        debug_assert!(
            matches!(scan_attributes(&svg, true), (std::borrow::Cow::Borrowed(_), false)),
            "the tree's writer passed an SVG the scan changes: {svg}"
        );
        return Ok(svg);
    }
    let svg = xml_chars(svg);
    let (out, xml_dropped) = scan_attributes(&svg, true);
    anyhow::ensure!(!xml_dropped, "the SVG holds an attribute XML cannot hold (an internal error)");
    Ok(match out {
        std::borrow::Cow::Borrowed(_) => svg,
        std::borrow::Cow::Owned(out) => out,
    })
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
#[cfg(test)]
pub(crate) fn xml_attribute_names(svg: &str) -> std::borrow::Cow<'_, str> {
    scan_attributes(svg, false).0
}

/// [`xml_attribute_names`]; `purify`: also without the attributes
/// DOMPurify's URI check removes (namespace declarations aside). The flag
/// tells whether an attribute XML cannot hold was dropped.
fn scan_attributes(svg: &str, purify: bool) -> (std::borrow::Cow<'_, str>, bool) {
    let mut out = String::new();
    let mut copied = 0;
    let report = scan_tags(svg, &mut vec![], &mut TagScratch::default(), purify, |tag, fixed| {
        out.push_str(&svg[copied..tag.start]);
        out.push_str(&fixed);
        copied = tag.end;
    });
    if copied == 0 {
        return (std::borrow::Cow::Borrowed(svg), report.xml_dropped);
    }
    out.push_str(&svg[copied..]);
    (std::borrow::Cow::Owned(out), report.xml_dropped)
}

/// An open element and the prefixes it binds (prefix, namespace).
pub(crate) type Scope<'s> = (&'s str, Vec<(String, String)>);

/// What [`scan_tags`] met besides the tags it fixed.
pub(crate) struct ScanReport {
    /// An attribute XML cannot hold was dropped.
    pub(crate) xml_dropped: bool,
    /// A tag, comment, CDATA section or processing instruction ran to the
    /// end of the input without its close.
    pub(crate) unclosed: bool,
}

/// [`scan_attributes`]' walk over the tags of `svg`, with `scopes` the
/// elements open where `svg` starts (innermost last, left as open where it
/// ends): `fixed` gets each start tag's range in `svg` and the tag without
/// the attributes the scan drops, for the tags it drops some from.
pub(crate) fn scan_tags<'s>(
    svg: &'s str,
    scopes: &mut Vec<Scope<'s>>,
    scratch: &mut TagScratch,
    purify: bool,
    mut fixed: impl FnMut(std::ops::Range<usize>, String),
) -> ScanReport {
    let mut report = ScanReport {
        xml_dropped: false,
        unclosed: false,
    };
    let mut i = 0;
    let bytes = svg.as_bytes();
    while let Some(lt) = svg[i..].find('<').map(|j| i + j) {
        if let Some((end, closed)) = verbatim(svg, lt) {
            report.unclosed |= !closed;
            i = end;
            continue;
        }
        let simple = simple_start_tag(svg, lt, &mut scratch.attributes);
        let end = match simple {
            Some(end) => end,
            None => {
                let (end, closed) = tag_end_closed(bytes, lt);
                report.unclosed |= !closed;
                end
            }
        };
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
        let Some((fix, bindings, xml)) = tag_attribute_names(tag, name, scopes, scratch, simple.is_some(), purify) else {
            // Not a tag this scanner understands: kept, binding nothing.
            if open {
                scopes.push((name, vec![]));
            }
            continue;
        };
        report.xml_dropped |= xml;
        if open {
            scopes.push((name, bindings));
        }
        if let Some(fix) = fix {
            fixed(lt..end, fix);
        }
    }
    report
}

const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NAMESPACE: &str = "http://www.w3.org/2000/xmlns/";
const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";

/// An attribute of a start tag, as offsets into the tag: from the white
/// space before it to its end, its name and its value as written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Attribute {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) name: (usize, usize),
    pub(crate) value: (usize, usize),
    /// The name is a valid XML name without a prefix (and not `xmlns`) or
    /// `xml:space`,
    /// known to the writer: [`tag_attribute_names`] need not test it.
    pub(crate) plain: bool,
}

/// Buffers [`tag_attribute_names`] reuses from tag to tag.
#[derive(Default)]
pub(crate) struct TagScratch {
    pub(crate) attributes: Vec<Attribute>,
    declarations: Vec<bool>,
}

/// The end of the start tag at `lt` of `svg` when it has the form the
/// tree's serializer writes, with its attributes in `attributes` as
/// [`read_attributes`] reads them: an ASCII name of no quotes, then
/// attributes `name="value"` each after ASCII white space (names of no
/// quotes, values of no `"`), optional white space, an optional `/`, and
/// `>`; [`tag_end`] ends such a tag at the same `>`. `None` (and
/// `attributes` undefined) for any other tag.
pub(crate) fn simple_start_tag(svg: &str, lt: usize, attributes: &mut Vec<Attribute>) -> Option<usize> {
    let b = svg.as_bytes();
    if !b.get(lt + 1).is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let mut j = lt + 2;
    while j < b.len() && simple_name_byte(b[j]) {
        j += 1;
    }
    attributes.clear();
    loop {
        let start = j;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        match b.get(j)? {
            b'>' => return Some(j + 1),
            b'/' => return (b.get(j + 1) == Some(&b'>')).then_some(j + 2),
            _ if j == start => return None,
            _ => {}
        }
        let name_start = j;
        while j < b.len() && simple_name_byte(b[j]) {
            j += 1;
        }
        if j == name_start || b.get(j) != Some(&b'=') || b.get(j + 1) != Some(&b'"') {
            return None;
        }
        let close = scan::find(b, j + 2, |w| scan::has(w, b'"'), |c| c == b'"')?;
        attributes.push(Attribute {
            start: start - lt,
            end: close + 1 - lt,
            name: (name_start - lt, j - lt),
            value: (j + 2 - lt, close - lt),
            plain: false,
        });
        j = close + 1;
    }
}

/// A byte of an element or attribute name in the form
/// [`simple_start_tag`] reads.
fn simple_name_byte(c: u8) -> bool {
    SIMPLE_NAME_BYTES[usize::from(c)]
}

/// [`simple_name_byte`] by byte.
const SIMPLE_NAME_BYTES: [bool; 256] = {
    let mut table = [false; 256];
    let mut b = 0;
    while b < 256 {
        let c = b as u8;
        table[b] = c.is_ascii() && !c.is_ascii_whitespace() && !matches!(c, b'\x0b' | b'>' | b'/' | b'"' | b'\'' | b'=');
        b += 1;
    }
    table
};

/// Whether `tag`, written as `<tag`, starts a tag [`simple_start_tag`]
/// reads with this element name.
pub(crate) fn simple_tag_name(tag: &str) -> bool {
    tag.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && tag.bytes().all(simple_name_byte)
}

/// Whether `name`, written as ` name="…"`, is an attribute
/// [`simple_start_tag`] reads with this name.
pub(crate) fn simple_attribute_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(simple_name_byte)
}

/// The attributes of start tag `tag` (its element name `name`): (start of
/// the leading white space, end, name, value); `None` for a tag the scanner
/// cannot read.
fn read_attributes(tag: &str, name: &str, attributes: &mut Vec<Attribute>) -> Option<()> {
    let body_start = 1 + name.len();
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
        let name = (name_start, j);
        let mut value = (j, j);
        if j < b.len() && b[j] == b'=' {
            j += 1;
            if let Some(&q) = b.get(j).filter(|q| matches!(q, b'"' | b'\'')) {
                let close = scan::find(b, j + 1, |w| scan::has(w, q), |c| c == q).unwrap_or(tag.len());
                value = (j + 1, close);
                j = (close + 1).min(tag.len());
            } else {
                let value_start = j;
                while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                    j += 1;
                }
                value = (value_start, j);
            }
        }
        if name.0 == name.1 {
            // A stray `=`: not an attribute this scanner understands.
            return None;
        }
        attributes.push(Attribute {
            start,
            end: j.min(tag.len()),
            name,
            value,
            plain: false,
        });
    }
    Some(())
}

/// The start tag without the attributes [`scan_attributes`] drops
/// (`None` when it keeps them all), the prefixes it binds, given the
/// bindings of its ancestors, and whether it dropped one XML cannot hold;
/// `None` for a tag the scanner cannot read. `element`: the tag's name
/// ([`tag_name`]); `read`: the scratch already holds the tag's attributes
/// ([`simple_start_tag`]).
#[expect(clippy::type_complexity)]
pub(crate) fn tag_attribute_names(
    tag: &str,
    element: &str,
    scopes: &[Scope<'_>],
    scratch: &mut TagScratch,
    read: bool,
    purify: bool,
) -> Option<(Option<String>, Vec<(String, String)>, bool)> {
    let TagScratch { attributes, declarations } = scratch;
    if !read {
        read_attributes(tag, element, attributes)?;
    }
    let name_value = |a: &Attribute| (&tag[a.name.0..a.name.1], &tag[a.value.0..a.value.1]);
    // The element's own declarations (they apply to all its attributes).
    let mut bindings: Vec<(String, String)> = vec![];
    declarations.clear();
    declarations.resize(attributes.len(), false);
    for (k, a) in attributes.iter().enumerate() {
        // Most names are no declaration: told from their bytes.
        if !tag.as_bytes()[a.name.0..a.name.1].starts_with(b"xmlns:") {
            continue;
        }
        let (name, value) = name_value(a);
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
            bindings.push((prefix.to_owned(), uri.into_owned()));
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
    // A bit per fingerprint of the listed names: a name whose bit is clear
    // is not in the list (equal names have equal fingerprints).
    let fingerprint = |(namespace, local): (&str, &str)| -> u64 {
        let l = local.as_bytes();
        let first = l.first().map_or(0, |&b| usize::from(b));
        let last = l.last().map_or(0, |&b| usize::from(b));
        1 << ((l.len() * 7 + namespace.len() * 3 + first + last * 5) % 64)
    };
    let mut seen_bits = 0u64;
    let many = attributes.len() > 16;
    let mut seen_set: Option<std::collections::HashSet<(&str, &str)>> = many.then(std::collections::HashSet::new);
    let mut dropped = vec![];
    let mut xml_dropped = false;
    for (k, a) in attributes.iter().enumerate() {
        let (name, value) = name_value(a);
        let expanded = if a.plain {
            Some(("", name))
        } else if !xml_name(name) {
            None
        } else if name == "xmlns" {
            let uri = xml_unescape(value);
            (uri != XML_NAMESPACE && uri != XMLNS_NAMESPACE).then_some((XMLNS_NAMESPACE, ""))
        } else if name.starts_with("xmlns:") {
            declarations[k].then(|| (XMLNS_NAMESPACE, &name[6..]))
        } else {
            match name.bytes().position(|c| c == b':').map(|at| (&name[..at], &name[at + 1..])) {
                None => Some(("", name)),
                Some((prefix, local)) if nc_name(prefix) && nc_name(local) => resolve(prefix).map(|uri| (uri, local)),
                Some(_) => None,
            }
        };
        let new = expanded.is_some_and(|e| {
            if let Some(seen_set) = &mut seen_set {
                seen_set.insert(e)
            } else {
                let bit = fingerprint(e);
                if seen_bits & bit != 0 && seen[..seen_len].contains(&e) {
                    false
                } else {
                    seen_bits |= bit;
                    seen[seen_len] = e;
                    seen_len += 1;
                    true
                }
            }
        });
        if !new {
            xml_dropped = true;
            dropped.push(k);
        } else if purify && !declarations[k] && name != "xmlns" && !purify_keeps(element, name, value) {
            dropped.push(k);
        }
    }
    if dropped.is_empty() {
        return Some((None, bindings, false));
    }
    let mut out = String::with_capacity(tag.len());
    let mut at = 0;
    for k in dropped {
        let Attribute { start, end, .. } = attributes[k];
        out.push_str(&tag[at..start]);
        at = end;
    }
    out.push_str(&tag[at..]);
    Some((Some(out), bindings, xml_dropped))
}

/// [`zonks_html::sanitize::uri_check_keeps`] of an attribute as written
/// (references decoded first); a value that starts with an ASCII character
/// other than a letter, white space or `&` passes without the check, and so
/// does every value of a name the check skips. A link's target passes when
/// the render's link policy allows it (`linkSchemes` may list schemes the
/// check does not know).
fn purify_keeps(element: &str, name: &str, value: &str) -> bool {
    let bytes = value.as_bytes();
    let fast = match bytes.first() {
        None => true,
        Some(&b) if b.is_ascii() && !b.is_ascii_alphabetic() && b > b' ' && b != b'&' => true,
        // A run of letters, `+`, `.` and `-` (ASCII white space between
        // them is `ATTR_WHITESPACE`, which the check removes) up to the end
        // or to an ASCII character other than `:` or `&` (no reference can
        // change the run): `allowed_uri` matches, as the check would.
        Some(&b) if b.is_ascii_alphabetic() => bytes
            .iter()
            .find(|&&c| !(c.is_ascii_alphabetic() || matches!(c, b'+' | b'.' | b'-') || c <= b' '))
            .is_none_or(|&c| c.is_ascii() && !matches!(c, b':' | b'&')),
        Some(_) => false,
    };
    fast || zonks_html::sanitize::uri_check_skips(name) || {
        let value = xml_unescape(value);
        zonks_html::sanitize::uri_check_keeps(element, name, &value)
            || (element == "a" && matches!(name, "href" | "xlink:href") && crate::text::sanitize::checked_plain_link(&value).is_some())
    }
}

/// An attribute value's characters: XML's predefined entities and
/// character references decoded (anything else is kept as written).
fn xml_unescape(value: &str) -> std::borrow::Cow<'_, str> {
    if !value.contains('&') {
        return std::borrow::Cow::Borrowed(value);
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
    std::borrow::Cow::Owned(out)
}

/// Namespaces in XML 1.0 `NCName`: a `Name` without colons. Both parts of a
/// prefixed name (`QName`) must be one (`xmlns:1`, `xml:1` are not).
fn nc_name(name: &str) -> bool {
    !name.contains(':') && xml_name(name)
}

/// [`NAME_BYTES`]: an ASCII `NameStartChar`.
const NAME_START: u8 = 2;

/// Per byte: [`NAME_START`], 1 for the other ASCII `NameChar`s, 0 else.
const NAME_BYTES: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut b = 0;
    while b < 128 {
        let c = b as u8;
        table[b] = if c == b':' || c == b'_' || c.is_ascii_alphabetic() {
            NAME_START
        } else if c == b'-' || c == b'.' || c.is_ascii_digit() {
            1
        } else {
            0
        };
        b += 1;
    }
    table
};

/// The XML 1.0 (fifth edition) `Name` production.
fn xml_name(name: &str) -> bool {
    // The production's ASCII part, in one pass over the bytes; a name with
    // other characters takes the whole production.
    let bytes = name.as_bytes();
    let mut ascii = true;
    let valid = bytes.first().is_some_and(|&b| NAME_BYTES[usize::from(b)] == NAME_START)
        && bytes[1..].iter().all(|&b| {
            ascii &= b.is_ascii();
            NAME_BYTES[usize::from(b)] != 0
        });
    if ascii && (valid || bytes.first().is_none_or(u8::is_ascii)) {
        return valid;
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
/// ([`dom::Dom::document`]); this is for the markup it cannot see into,
/// its verbatim fragments.
pub(crate) fn attribute_whitespace(s: &str) -> std::borrow::Cow<'_, str> {
    // The test over bytes: verbatim markup is long (icon bodies, data URIs).
    let white = |b: u8| matches!(b, b'\t' | b'\n' | b'\r');
    if scan::find(s.as_bytes(), 0, |w| scan::has_below(w, b'\r' + 1), white).is_none() {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        rest = &rest[lt..];
        if let Some(end) = skip_verbatim(rest, 0) {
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
pub(crate) const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
];

/// The end of the comment, CDATA section or processing instruction
/// starting at `at` in `s`: after its close, or the end of the input;
/// `None` when none starts there.
fn skip_verbatim(s: &str, at: usize) -> Option<usize> {
    verbatim(s, at).map(|(end, _)| end)
}

/// [`skip_verbatim`], and whether its close was found.
fn verbatim(s: &str, at: usize) -> Option<(usize, bool)> {
    let rest = &s[at..];
    let (open, close) = [("<![CDATA[", "]]>"), ("<!--", "-->"), ("<?", "?>")]
        .into_iter()
        .find(|(open, _)| rest.starts_with(open))?;
    Some(
        rest[open.len()..]
            .find(close)
            .map_or((s.len(), false), |j| (at + open.len() + j + close.len(), true)),
    )
}

/// The end of the tag starting at `i`: after its `>` (skipping quoted
/// attribute values), or the end of the input.
fn tag_end(bytes: &[u8], i: usize) -> usize {
    tag_end_closed(bytes, i).0
}

/// [`tag_end`], and whether the tag's `>` was found.
fn tag_end_closed(bytes: &[u8], i: usize) -> (usize, bool) {
    let mut closed = false;
    let end = tag_end_spans_inner(bytes, i, |_| {}, &mut closed);
    (end, closed)
}

/// [`tag_end`], passing `unquoted` each span of the tag outside its quoted
/// values (quotes, `<` and `>` left out).
fn tag_end_spans(bytes: &[u8], i: usize, unquoted: impl FnMut(std::ops::Range<usize>)) -> usize {
    tag_end_spans_inner(bytes, i, unquoted, &mut false)
}

/// [`tag_end_spans`]; `closed`: set when the tag's `>` was found.
fn tag_end_spans_inner(bytes: &[u8], i: usize, mut unquoted: impl FnMut(std::ops::Range<usize>), closed: &mut bool) -> usize {
    let mut j = i + 1;
    loop {
        let found = scan::find(
            bytes,
            j,
            |w| scan::has(w, b'"') || scan::has(w, b'\'') || scan::has(w, b'>'),
            |b| matches!(b, b'"' | b'\'' | b'>'),
        );
        let Some(at) = found else {
            unquoted(j..bytes.len());
            return bytes.len();
        };
        unquoted(j..at);
        let q = bytes[at];
        if q == b'>' {
            *closed = true;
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
    // ASCII bytes end the name or not by themselves (`char::is_whitespace`
    // holds for `\t` to `\r` and the space); from the first other byte on,
    // characters decide.
    let len = match t.bytes().position(|b| !b.is_ascii() || matches!(b, b'\t'..=b'\r' | b' ' | b'>' | b'/')) {
        Some(at) if !t.as_bytes()[at].is_ascii() => at + t[at..].find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(t.len() - at),
        Some(at) => at,
        None => t.len(),
    };
    (closing, &t[..len])
}

#[cfg(test)]
mod tests;

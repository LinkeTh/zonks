//! Embedding the fonts a diagram draws with (`EngineSession::set_embed_fonts`):
//! every face the SVG's rendered text resolves to, subset to the characters
//! it draws (`subset`), as an `@font-face` rule with a `data:` URL, so
//! viewers draw the text with the faces it was laid out with.
//!
//! Each text element's `font-family`, `font-weight` and `font-style` come
//! from the CSS cascade (`css`: stylesheets, inline styles, presentation
//! attributes, inheritance). A face is declared under the first family of
//! the list that selected it, which shadows a viewer's own font of that
//! name. When two lists share a first family but select different faces
//! (`"Foo", serif` and `"Foo", sans-serif` with no Foo supplied), the later
//! one is declared under an alias (`Foo 2`) that its text elements put
//! first in an inline `font-family`. Lists whose first family is generic
//! (`sans-serif`, …) cannot be shadowed, and lists the fonts cannot satisfy
//! were never measured with a supplied face: both are left to the viewer.
//!
//! Characters the selected face lacks were measured with another face (a
//! further family of the list, or a supplied fallback face; the faces come
//! from the measurement itself, `RenderFonts::drawn_faces`, which reuses
//! the runs the layout shaped in the session). Each such face is declared
//! once, under its own family name (aliased like the lists' when taken),
//! with its own weight and style (a viewer synthesizes bold and oblique as
//! the measurement assumed) and a `unicode-range` of exactly the
//! characters it draws; the text elements that use it name it right after
//! their shadowed first family in an inline `font-family`. A character one
//! element draws with a later fallback face that an earlier one in its list
//! also lists fails explicitly. Lists whose first family is generic leave
//! these characters to the viewer as well.
//!
//! Font collections, faces whose OS/2 `fsType` is "restricted license
//! embedding" and more than [`MAX_EMBEDDED_BYTES`] of font data fail
//! explicitly. Faces that cannot be subset, and every face of a shadowed
//! list when the document's CSS generates characters zonks cannot
//! determine (`subset::Widening`), are embedded whole with a `whole-font`
//! warning.
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use read_fonts::TableProvider;
use roxmltree::{Node, NodeId};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use super::dom::escape_attribute;
use crate::engine::{WarningKind, warn};
use crate::fonts::RenderFonts;

pub(super) mod css;
pub(crate) mod faces;
pub(crate) mod inline;
mod subset;

/// The most font data one SVG embeds (before base64), 32 MiB.
pub(crate) const MAX_EMBEDDED_BYTES: usize = 32 << 20;

/// CSS generic family keywords: an `@font-face` cannot take their names.
const GENERIC: &[&str] = &[
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
    "ui-rounded",
    "emoji",
    "math",
    "fangsong",
];

/// A font request: CSS weight and italic.
type Request = (u16, bool);

/// A text element that draws characters, its family list and request.
type TextUse = (NodeId, String, Request);

/// A face declared for the characters a list's selected face lacks: its
/// family name and those characters.
struct Fallback {
    face: fontdb::ID,
    name: String,
    chars: BTreeSet<char>,
}

/// The family lists sharing one `@font-face` family name.
struct Group {
    name: String,
    /// The first family of its lists (the name, unless an alias).
    base: String,
    lists: Vec<usize>,
    requests: BTreeSet<Request>,
}

/// `svg` (well-formed XML) with a `<style>` of `@font-face` rules for the
/// faces of `fonts` its text uses, inserted as the root's first child, and
/// the inline aliases (see the module documentation). Unchanged when no
/// list can be shadowed.
pub(crate) fn embed_fonts<'a>(svg: &'a str, fonts: &RenderFonts) -> Result<Cow<'a, str>> {
    let doc = roxmltree::Document::parse(svg).context("output is not well-formed XML")?;
    let uses = text_uses(&doc)?;
    // The distinct family lists in document order, with their requests.
    let mut lists: Vec<(String, BTreeSet<Request>)> = vec![];
    let mut list_of = Vec::with_capacity(uses.len());
    for (_, families, request) in &uses {
        let index = match lists.iter().position(|(l, _)| l == families) {
            Some(index) => index,
            None => {
                lists.push((families.clone(), BTreeSet::new()));
                lists.len() - 1
            }
        };
        lists[index].1.insert(*request);
        list_of.push(index);
    }
    let mut cache = BTreeMap::new();
    let mut face = |list: usize, (weight, italic): Request| {
        *cache
            .entry((list, weight, italic))
            .or_insert_with(|| fonts.face_for(&lists[list].0, weight, italic))
    };
    // Per use, the characters drawn with a face other than the selected one
    // (cluster starts flagged), as the measurement resolved them.
    let mut drawn: Vec<Vec<(char, fontdb::ID, bool)>> = Vec::with_capacity(uses.len());
    // Per use, the selected face and the characters drawn with it.
    let mut own: Vec<Option<(fontdb::ID, BTreeSet<char>)>> = Vec::with_capacity(uses.len());
    for ((node, families, request), &list) in uses.iter().zip(&list_of) {
        let Some(primary) = face(list, *request) else {
            drawn.push(vec![]);
            own.push(None);
            continue;
        };
        let node = doc.get_node(*node).context("unknown node")?;
        let text: String = node.children().filter_map(|c| c.is_text().then(|| c.text()).flatten()).collect();
        let faces = fonts
            .drawn_faces(families, request.0, request.1, &text)
            .with_context(|| format!("text {text:?}"))?;
        let mut previous = None;
        let mut indicators = 0;
        let mut further = vec![];
        let mut chars = BTreeSet::new();
        for (c, f) in faces {
            let starts = previous.is_none_or(|p| crate::text::measure::cluster_start(p, c, indicators));
            indicators = if ('\u{1f1e6}'..='\u{1f1ff}').contains(&c) { indicators + 1 } else { 0 };
            previous = Some(c);
            if f != primary {
                further.push((c, f, starts));
            } else {
                chars.insert(c);
            }
        }
        drawn.push(further);
        own.push(Some((primary, chars)));
    }
    let mut taken: BTreeSet<String> = lists.iter().filter_map(|(l, _)| first_family(l)).map(|f| f.to_lowercase()).collect();
    let mut groups: Vec<Group> = vec![];
    let mut group_of: Vec<Option<usize>> = vec![None; lists.len()];
    for list in 0..lists.len() {
        let Some(base) = first_family(&lists[list].0) else {
            continue;
        };
        let requests = lists[list].1.clone();
        if requests.iter().all(|&r| face(list, r).is_none()) {
            continue;
        }
        let compatible = groups.iter().position(|g| {
            g.base == base
                && g.lists
                    .iter()
                    .all(|&other| requests.iter().chain(&g.requests).all(|&r| face(list, r) == face(other, r)))
        });
        let group = match compatible {
            Some(group) => group,
            None => {
                let name = if groups.iter().any(|g| g.base == base) {
                    let alias = (2..)
                        .map(|k| format!("{base} {k}"))
                        .find(|a| !taken.contains(&a.to_lowercase()))
                        .context("no alias name")?;
                    taken.insert(alias.to_lowercase());
                    alias
                } else {
                    base.clone()
                };
                groups.push(Group {
                    name,
                    base,
                    lists: vec![],
                    requests: BTreeSet::new(),
                });
                groups.len() - 1
            }
        };
        groups[group].lists.push(list);
        groups[group].requests.extend(requests);
        group_of[list] = Some(group);
    }
    if groups.is_empty() {
        return Ok(Cow::Borrowed(svg));
    }
    let book = fonts.book()?;
    let database = book.database();
    // The characters each face of a shadowed list draws for it, widened
    // by the document's CSS.
    let widening = subset::Widening::of(&doc);
    let mut kept: BTreeMap<fontdb::ID, BTreeSet<char>> = BTreeMap::new();
    for (own, &list) in own.iter().zip(&list_of) {
        if let (Some((id, chars)), Some(_)) = (own, group_of[list]) {
            kept.entry(*id).or_default().extend(chars);
        }
    }
    for chars in kept.values_mut() {
        // SVG text draws tabs and line breaks as spaces (white space
        // collapsing).
        if chars.iter().any(|c| matches!(c, '\t' | '\n' | '\r')) {
            chars.insert(' ');
        }
        chars.extend(&widening.chars);
        if widening.case {
            *chars = subset::with_cases(chars);
        }
    }
    // The fallback faces of the shadowed lists, each declared once.
    let mut fallbacks: Vec<Fallback> = vec![];
    for (further, &list) in drawn.iter().zip(&list_of) {
        if group_of[list].is_none() {
            continue;
        }
        for &(c, id, _) in further {
            let index = match fallbacks.iter().position(|f| f.face == id) {
                Some(index) => index,
                None => {
                    let family = database
                        .face(id)
                        .and_then(|f| f.families.first())
                        .map(|(name, _)| name.clone())
                        .filter(|name| safe_family_name(name))
                        .unwrap_or_else(|| "fallback".into());
                    let name = std::iter::once(family.clone())
                        .chain((2..).map(|k| format!("{family} {k}")))
                        .find(|a| !taken.contains(&a.to_lowercase()))
                        .context("no fallback name")?;
                    taken.insert(name.to_lowercase());
                    fallbacks.push(Fallback {
                        face: id,
                        name,
                        chars: BTreeSet::new(),
                    });
                    fallbacks.len() - 1
                }
            };
            fallbacks[index].chars.insert(c);
        }
    }
    let mut total = 0;
    let end = super::root_tag(svg)?.end + 1;
    let mut out = String::with_capacity(svg.len());
    out.push_str(&svg[..end]);
    out.push_str("<style>");
    for group in &groups {
        let mut declared: BTreeMap<(u16, &str), fontdb::ID> = BTreeMap::new();
        for &request in &group.requests {
            let Some(id) = face(group.lists[0], request) else {
                continue;
            };
            let info = database.face(id).context("unknown face")?;
            let style = if info.style == fontdb::Style::Normal { "normal" } else { "italic" };
            match declared.get(&(info.weight.0, style)) {
                Some(&other) if other == id => continue,
                Some(_) => bail!(
                    "font family {:?} selects two faces of weight {} and style {style}, which cannot be embedded",
                    group.name,
                    info.weight.0
                ),
                None => {}
            }
            declared.insert((info.weight.0, style), id);
            // A face whose lists draw every character with other faces is
            // still declared (only its .notdef): it shadows a viewer's font
            // of the name and keeps the weight and style matching.
            let empty = BTreeSet::new();
            let keep = match &widening.whole {
                Some(why) => Keep::Whole(why),
                None => Keep::Chars(kept.get(&id).unwrap_or(&empty), widening.features),
            };
            write_face(&mut out, book, info, &group.name, None, keep, &mut total)?;
        }
    }
    for fallback in &fallbacks {
        let info = database.face(fallback.face).context("unknown face")?;
        let keep = Keep::Chars(&fallback.chars, widening.features);
        write_face(&mut out, book, info, &fallback.name, Some(&fallback.chars), keep, &mut total)?;
    }
    out.push_str("</style>");
    // The alias lists' text elements name their alias first, and the text
    // elements with fallback characters their fallback faces after it.
    let mut last = end;
    for (((node, families, _), list), further) in uses.iter().zip(&list_of).zip(&drawn) {
        let Some(group) = group_of[*list].map(|g| &groups[g]) else {
            continue;
        };
        let mut stack: Vec<&Fallback> = vec![];
        for &(c, id, starts) in further {
            let position = match stack.iter().position(|f| f.face == id) {
                Some(position) => position,
                None => {
                    stack.push(fallbacks.iter().find(|f| f.face == id).context("undeclared fallback face")?);
                    stack.len() - 1
                }
            };
            if let Some(earlier) = stack[..position].iter().find(|f| starts && f.chars.contains(&c)) {
                bail!(
                    "{c:?} is drawn with {:?} after {:?}, which also draws it elsewhere: the fallback faces cannot be embedded",
                    stack[position].name,
                    earlier.name
                );
            }
        }
        if group.name == group.base && stack.is_empty() {
            continue;
        }
        let node = doc.get_node(*node).context("unknown node")?;
        let names: String = std::iter::once(&group.name)
            .chain(stack.iter().map(|f| &f.name))
            .map(|name| format!("\"{name}\", "))
            .collect();
        let declaration = format!("font-family: {names}{families} !important;");
        let style = node.attributes().find(|a| a.name() == "style" && a.namespace().is_none());
        let (range, text) = match style {
            Some(style) => {
                let value = style.value().trim_end();
                let separator = if value.is_empty() || value.ends_with(';') { "" } else { ";" };
                let range = style.range_value();
                (range, escape_attribute(&format!("{value}{separator} {declaration}")))
            }
            None => {
                let open = node.range().start + 1;
                let name_end = open
                    + svg[open..]
                        .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
                        .context("unterminated tag")?;
                (name_end..name_end, format!(" style=\"{}\"", escape_attribute(&declaration)))
            }
        };
        // text_uses visits elements in document order.
        out.push_str(&svg[last..range.start]);
        out.push_str(&text);
        last = range.end;
    }
    out.reserve_exact(svg.len() - last);
    out.push_str(&svg[last..]);
    Ok(Cow::Owned(out))
}

/// What a face rule embeds of its font file.
#[derive(Clone, Copy)]
enum Keep<'a> {
    /// The subset for these characters, with every layout feature if set.
    Chars(&'a BTreeSet<char>, bool),
    /// The whole file: the CSS declaration whose characters are unknown.
    Whole(&'a str),
}

/// Append one face rule from the supplied font file, subset as `keep`
/// says; `chars`, if given, is its `unicode-range`.
fn write_face(
    out: &mut String,
    book: &crate::text::fonts::FontBook,
    info: &fontdb::FaceInfo,
    family: &str,
    chars: Option<&BTreeSet<char>>,
    keep: Keep,
    total: &mut usize,
) -> Result<()> {
    book.database()
        .with_face_data(info.id, |bytes, index| {
            let name = &info.post_script_name;
            ensure!(
                index == 0 && !bytes.starts_with(b"ttcf"),
                "font {name} is in a font collection, which cannot be embedded"
            );
            let (mime, format) = if bytes.starts_with(b"OTTO") {
                ("font/otf", "opentype")
            } else if bytes.starts_with(&[0, 1, 0, 0]) || bytes.starts_with(b"true") {
                ("font/ttf", "truetype")
            } else {
                bail!("font {name} is not a TrueType or OpenType file, which cannot be embedded")
            };
            let face = book.face(info.id).with_context(|| format!("font {name} cannot be parsed"))?;
            let restricted = face.font.tables().os2().is_ok_and(|os2| {
                let rights = os2.fs_type() & 0x0f;
                // Through OS/2 v2 the most permissive bit wins. Later versions require exclusive rights.
                if os2.version() <= 2 { matches!(rights, 1..=3) } else { rights == 2 }
            });
            ensure!(
                !restricted,
                "font {name} does not allow embedding (OS/2 fsType: restricted license embedding)"
            );
            let subset;
            let bytes: &[u8] = match keep {
                Keep::Whole(why) => {
                    warn(
                        WarningKind::WholeFont,
                        format!("font {name} is embedded whole: the CSS declaration {why:?} draws characters zonks cannot determine"),
                    );
                    bytes
                }
                Keep::Chars(keep, features) => {
                    let font = read_fonts::FontRef::new(bytes).with_context(|| format!("font {name} cannot be parsed"))?;
                    match subset::unsubsettable(&font) {
                        Some(why) => {
                            warn(WarningKind::WholeFont, format!("font {name} is embedded whole: {why}"));
                            bytes
                        }
                        None => match subset::subset(&font, keep, features) {
                            Ok(bytes) => {
                                subset = bytes;
                                &subset
                            }
                            Err(e) => {
                                warn(WarningKind::WholeFont, format!("font {name} is embedded whole: subsetting failed: {e:#}"));
                                bytes
                            }
                        },
                    }
                }
            };
            *total += bytes.len();
            ensure!(*total <= MAX_EMBEDDED_BYTES, "the embedded fonts exceed {} MiB", MAX_EMBEDDED_BYTES >> 20);
            let style = if info.style == fontdb::Style::Normal { "normal" } else { "italic" };
            write!(
                out,
                "@font-face{{font-family:\"{family}\";font-weight:{};font-style:{style};src:url(data:{mime};base64,",
                info.weight.0
            )?;
            out.reserve(bytes.len().div_ceil(3) * 4 + 64);
            STANDARD.encode_string(bytes, out);
            write!(out, ") format(\"{format}\");")?;
            if let Some(chars) = chars {
                write!(out, "unicode-range:{};", unicode_range(chars))?;
            }
            out.push('}');
            Ok(())
        })
        .context("font data unavailable")?
}

/// A CSS `unicode-range` of `chars`: consecutive code points as ranges.
fn unicode_range(chars: &BTreeSet<char>) -> String {
    let mut spans: Vec<(u32, u32)> = vec![];
    for &c in chars {
        let c = u32::from(c);
        match spans.last_mut() {
            Some((_, end)) if *end + 1 == c => *end = c,
            _ => spans.push((c, c)),
        }
    }
    spans
        .iter()
        .map(|&(start, end)| {
            if start == end {
                format!("U+{start:X}")
            } else {
                format!("U+{start:X}-{end:X}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// The text elements of `doc` that draw characters, in document order, with
/// their computed family list, weight and italic; elements whose family is
/// the viewer's default are left out.
fn text_uses(doc: &roxmltree::Document) -> Result<Vec<TextUse>> {
    let referenced = css::var_references(doc.input_text());
    let sheet = css::Sheet::parse(doc, css::Keep::Fonts(&referenced))?;
    let mut out = vec![];
    visit(&sheet, doc.root_element(), &css::Computed::initial(), &mut out)?;
    Ok(out)
}

/// The text uses of `root` and its descendants in document order, each
/// element's style computed from its parent's. The walk keeps an explicit
/// stack (elements with the index of their parent's computed style), so
/// depth is not bounded by the call stack.
fn visit(sheet: &css::Sheet, root: Node, initial: &css::Computed, out: &mut Vec<TextUse>) -> Result<()> {
    // Computed styles of visited elements; the stack refers to them by index.
    let mut styles: Vec<css::Computed> = vec![];
    let mut stack: Vec<(Node, Option<usize>, bool)> = vec![(root, None, false)];
    while let Some((node, parent, in_foreign)) = stack.pop() {
        let name = node.tag_name().name();
        if matches!(name, "style" | "script") {
            continue;
        }
        let parent = parent.map_or(initial, |i| &styles[i]);
        let computed = sheet.compute(node, parent).with_context(|| format!("<{name}> element"))?;
        let draws = (in_foreign || matches!(name, "text" | "tspan" | "textPath"))
            && node.children().any(|c| c.is_text() && c.text().is_some_and(|t| !t.is_empty()));
        if draws && let Some(families) = &computed.families {
            out.push((node.id(), families.clone(), (computed.weight, computed.italic)));
        }
        let in_foreign = in_foreign || name == "foreignObject";
        let index = styles.len();
        styles.push(computed);
        let children: Vec<Node> = node.children().filter(Node::is_element).collect();
        stack.extend(children.into_iter().rev().map(|c| (c, Some(index), in_foreign)));
    }
    Ok(())
}

/// The first family of a CSS `font-family` list, unquoted; `None` when it
/// is a generic family or unusable as an `@font-face` name.
fn first_family(families: &str) -> Option<String> {
    let first = families.split(',').next()?.trim();
    let quoted = first
        .strip_prefix('"')
        .and_then(|f| f.strip_suffix('"'))
        .or_else(|| first.strip_prefix('\'').and_then(|f| f.strip_suffix('\'')));
    let name = match quoted {
        Some(name) => name.to_owned(),
        None => {
            if GENERIC.iter().any(|g| g.eq_ignore_ascii_case(first)) {
                return None;
            }
            first.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
        }
    };
    safe_family_name(&name).then_some(name)
}

fn safe_family_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

#[cfg(test)]
mod tests;

//! The face of each character pinned in the document, for rasterizers
//! whose own font fallback differs from zonks's: usvg shapes a span's whole
//! text in the first fallback face that has one missing character (a label
//! with `→` comes out in Noto Sans Mono), copies glyphs only when both
//! shapings have as many, and merges the spans of one text chunk by byte
//! counts, which breaks on clusters of several characters. So each run of
//! one face becomes a text chunk of its own, placed where zonks's layout
//! puts it.
use anyhow::{Context, Result, ensure};
use roxmltree::{Node, NodeId};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use super::{css, safe_family_name, text_uses};
use crate::fonts::{FontSet, RenderFonts};
use crate::output::dom::escape_attribute;

/// `svg` as [`inline_styles`](crate::inline_styles) returns it (no
/// `<style>` elements) with the text of each line that draws characters
/// with more than one face split into one positioned `<tspan>` per run of
/// one face: its own text chunk at the `x` zonks's layout gives the run
/// (`text-anchor: start`, the runs placed in visual order), naming that
/// face alone in `font-family` as `family` names it (called once per face,
/// with the face's ID in [`FontSet::database`]; a name of letters, digits,
/// spaces, `-` and `_`). A renderer that draws each such span with the
/// named face alone, without a fallback of its own, draws the glyphs and
/// advances zonks measured. The faces are those of the text layout (the
/// family list, weight and style of the CSS cascade, as font embedding
/// reads them; `font-size` and `text-anchor` from the `style` and
/// presentation attributes).
///
/// A line is the text from an element with an `x` to the next one, as
/// zonks writes labels (inline elements such as bold spans inside it
/// keep their styles). A `<text>` element is left as it is when any of its
/// text is outside a line or lines nest, or it uses position lists or
/// positions inside a line, `rotate`, `textLength`, letter or word
/// spacing, vertical writing, right-to-left `direction`, or a `font-size`
/// other than a length in `px`, `em`, `rem` or `%` (or a keyword); so is
/// a line whose family lists `fonts` cannot satisfy. `Cow::Borrowed` when
/// nothing changes.
pub fn split_text_by_face<'a>(svg: &'a str, fonts: &FontSet, mut family: impl FnMut(fontdb::ID) -> String) -> Result<Cow<'a, str>> {
    let doc = roxmltree::Document::parse(svg).context("the SVG is not well-formed XML")?;
    ensure!(
        !doc.descendants().any(|n| n.has_tag_name("style")),
        "the SVG's stylesheet must be inlined first"
    );
    let mut splitter = Splitter {
        uses: text_uses(&doc)?.into_iter().map(|(id, f, r)| (id, (f, r))).collect(),
        fonts,
        render: RenderFonts::new(fonts, None),
        names: BTreeMap::new(),
        family: &mut family,
    };
    let mut edits: Vec<Edit> = vec![];
    for root in doc.descendants().filter(|n| n.has_tag_name("text")) {
        let Some(lines) = lines(root) else {
            continue;
        };
        for (line, texts) in lines {
            if let Some(line_edits) = splitter.split_line(line, &texts)? {
                edits.extend(line_edits);
            }
        }
    }
    if edits.is_empty() {
        return Ok(Cow::Borrowed(svg));
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(svg.len() + edits.len() * 96);
    let mut at = 0;
    for (range, text) in edits {
        out.push_str(&svg[at..range.start]);
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(&svg[at..]);
    Ok(Cow::Owned(out))
}

/// A text use's family list, weight and style.
type Use = (String, (u16, bool));

/// A byte range of the document and its replacement.
type Edit = (std::ops::Range<usize>, String);

/// What splitting the lines reads and the face names it gave.
struct Splitter<'a, F> {
    uses: HashMap<NodeId, Use>,
    fonts: &'a FontSet,
    render: RenderFonts<'a>,
    names: BTreeMap<fontdb::ID, String>,
    family: &'a mut F,
}

/// The lines of the `<text>` element `root` with their text nodes, in
/// document order; `None` when its runs cannot be placed (see
/// [`split_text_by_face`]).
fn lines<'a, 'input>(root: Node<'a, 'input>) -> Option<Vec<(Node<'a, 'input>, Vec<Node<'a, 'input>>)>> {
    let mut out: Vec<(Node, Vec<Node>)> = vec![];
    for n in root.descendants() {
        if n.is_element() {
            if !matches!(n.tag_name().name(), "text" | "tspan") {
                return None;
            }
            if ["rotate", "textLength", "lengthAdjust"].iter().any(|a| n.attribute(*a).is_some()) {
                return None;
            }
            for (name, plain) in [
                ("letter-spacing", &["normal", "0", "0px"][..]),
                ("word-spacing", &["normal", "0", "0px"][..]),
                ("writing-mode", &["horizontal-tb", "lr", "lr-tb"][..]),
                ("direction", &["ltr"][..]),
            ] {
                if own(n, name).is_some_and(|v| !plain.contains(&v.as_str())) {
                    return None;
                }
            }
            if own(n, "font-size").is_some_and(|v| font_size(&v, 16.0).is_none()) {
                return None;
            }
            // A single `x`, and `dx`, on lines only (checked below).
            if n.attribute("x").is_some_and(|x| number(x).is_none()) || n.attribute("dx").is_some_and(|dx| number(dx).is_none()) {
                return None;
            }
            continue;
        }
        if !n.is_text() || n.text().is_none_or(str::is_empty) {
            continue;
        }
        // The nearest element with an `x`, with no other position between.
        let mut line = None;
        for a in n
            .ancestors()
            .skip(1)
            .take_while(|a| a.id() != root.parent().map_or(root.id(), |p| p.id()))
        {
            if a.attribute("x").is_some() {
                line = Some(a);
                break;
            }
            if ["y", "dx", "dy"].iter().any(|p| a.attribute(*p).is_some()) {
                return None;
            }
        }
        let line = line?;
        match out.last_mut() {
            Some((last, texts)) if *last == line => texts.push(n),
            _ => {
                if out.iter().any(|(l, _)| *l == line) {
                    // A line's text after another line's: lines nest.
                    return None;
                }
                out.push((line, vec![n]));
            }
        }
    }
    // A line's text ends where a nested line starts.
    for (line, _) in &out {
        if line.descendants().skip(1).any(|d| d.is_element() && d.attribute("x").is_some()) {
            return None;
        }
    }
    Some(out)
}

/// A single number, optionally in `px`.
fn number(value: &str) -> Option<f64> {
    let value = value.trim();
    value
        .strip_suffix("px")
        .unwrap_or(value)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

/// `node`'s own value of a property: its `style` declaration (the last
/// important one, else the last), else its presentation attribute.
fn own(node: Node, name: &str) -> Option<String> {
    let declarations = node.attribute("style").map(css::declarations).unwrap_or_default();
    let declared = declarations
        .iter()
        .rev()
        .filter(|d| d.name == name)
        .max_by_key(|d| d.important)
        .map(|d| d.value.trim().to_owned());
    declared
        .or_else(|| node.attribute(name).map(|v| v.trim().to_owned()))
        .filter(|v| !matches!(v.as_str(), "inherit" | "unset" | ""))
}

/// The computed value of an inherited property for `node`.
fn inherited(node: Node, name: &str) -> Option<String> {
    node.ancestors().filter(Node::is_element).find_map(|n| own(n, name))
}

/// A `font-size` in px given the parent's; `None` when unsupported.
fn font_size(value: &str, parent: f64) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    let keyword = match value.as_str() {
        "xx-small" => Some(9.0),
        "x-small" => Some(10.0),
        "small" => Some(13.0),
        "medium" | "initial" => Some(16.0),
        "large" => Some(18.0),
        "x-large" => Some(24.0),
        "xx-large" => Some(32.0),
        "xxx-large" => Some(48.0),
        "smaller" => Some(parent / 1.2),
        "larger" => Some(parent * 1.2),
        _ => None,
    };
    let size = keyword.or_else(|| {
        let parse = |n: &str| n.trim().parse::<f64>().ok();
        if let Some(n) = value.strip_suffix("rem") {
            parse(n).map(|n| n * 16.0)
        } else if let Some(n) = value.strip_suffix("em") {
            parse(n).map(|n| n * parent)
        } else if let Some(n) = value.strip_suffix('%') {
            parse(n).map(|n| n * parent / 100.0)
        } else {
            parse(value.strip_suffix("px").unwrap_or(&value))
        }
    })?;
    (size.is_finite() && size > 0.0).then_some(size)
}

/// The computed `font-size` of `node` in px.
fn computed_font_size(node: Node) -> Option<f64> {
    let chain: Vec<Node> = node.ancestors().filter(Node::is_element).collect();
    let mut size = 16.0;
    for n in chain.iter().rev() {
        if let Some(value) = own(*n, "font-size") {
            size = font_size(&value, size)?;
        }
    }
    Some(size)
}

impl<F: FnMut(fontdb::ID) -> String> Splitter<'_, F> {
    /// The edits splitting the text nodes `texts` of `line` into positioned
    /// runs of one face, if the line draws with more than one.
    fn split_line(&mut self, line: Node, texts: &[Node]) -> Result<Option<Vec<Edit>>> {
        let Some(x) = line.attribute("x").and_then(number) else {
            return Ok(None);
        };
        let dx = line.attribute("dx").and_then(number);
        let anchor = match inherited(line, "text-anchor").as_deref() {
            None | Some("start") => 0.0,
            Some("middle") => 0.5,
            Some("end") => 1.0,
            Some(_) => return Ok(None),
        };
        let text: String = texts.iter().filter_map(|t| t.text()).collect();
        let levels = unicode_bidi::BidiInfo::new(&text, Some(unicode_bidi::Level::ltr()));
        // Per piece: its text node, byte range in the line, face and advance.
        let mut pieces: Vec<(usize, std::ops::Range<usize>, fontdb::ID, f64)> = vec![];
        let mut mixed = false;
        let mut offset = 0;
        for (index, node) in texts.iter().enumerate() {
            let part = node.text().unwrap_or_default();
            let element = node.parent_element().context("text without an element")?;
            let Some((families, (weight, italic))) = self.uses.get(&element.id()) else {
                return Ok(None);
            };
            let (Some(primary), Some(size)) = (self.fonts.face_for(families, *weight, *italic), computed_font_size(element)) else {
                return Ok(None);
            };
            // Text the layout cannot measure is left to the renderer.
            let Ok(runs) = self.render.drawn_runs(families, *weight, *italic, size, part) else {
                return Ok(None);
            };
            let first = pieces.len();
            for (range, face, advance) in runs {
                mixed |= face != primary;
                let range = offset + range.start..offset + range.end;
                ensure!(range.start < range.end, "an empty run");
                match pieces.last_mut() {
                    Some((i, last, last_face, width))
                        if *i == index
                            && last.end == range.start
                            && *last_face == face
                            && levels.levels[last.start] == levels.levels[range.start] =>
                    {
                        last.end = range.end;
                        *width += advance;
                    }
                    _ => pieces.push((index, range, face, advance)),
                }
            }
            ensure!(
                pieces.get(first).map(|p| p.1.start) == Some(offset) && pieces.last().map(|p| p.1.end) == Some(offset + part.len()),
                "the runs do not cover the text"
            );
            offset += part.len();
        }
        if !mixed {
            return Ok(None);
        }
        // Visual order: the level runs of the line, right-to-left ones reversed.
        let paragraph = levels.paragraphs.first().context("no paragraph")?;
        let (_, visual) = levels.visual_runs(paragraph, paragraph.range.clone());
        let mut order: Vec<usize> = vec![];
        for run in visual {
            let mut inside: Vec<usize> = (0..pieces.len())
                .filter(|&i| pieces[i].1.start >= run.start && pieces[i].1.end <= run.end)
                .collect();
            if inside.first().is_some_and(|&i| levels.levels[pieces[i].1.start].is_rtl()) {
                inside.reverse();
            }
            order.extend(inside);
        }
        ensure!(order.len() == pieces.len(), "a run crosses a direction change");
        let width: f64 = pieces.iter().map(|p| p.3).sum();
        let mut positions = vec![0.0; pieces.len()];
        let mut at = x + dx.unwrap_or(0.0) - width * anchor;
        for i in order {
            positions[i] = at;
            at += pieces[i].3;
        }
        let mut spans = vec![String::new(); texts.len()];
        for ((index, range, face, _), position) in pieces.iter().zip(positions) {
            let name = match self.names.get(face) {
                Some(name) => name,
                None => {
                    let name = (self.family)(*face);
                    ensure!(safe_family_name(&name), "unusable font family name {name:?}");
                    self.names.entry(*face).or_insert(name)
                }
            };
            let out = &mut spans[*index];
            out.push_str(&format!("<tspan x=\"{position}\""));
            if dx.is_some() {
                out.push_str(" dx=\"0\"");
            }
            out.push_str(" text-anchor=\"start\" font-family=\"&quot;");
            out.push_str(name);
            out.push_str("&quot;\">");
            out.push_str(&escape_attribute(&text[range.clone()]));
            out.push_str("</tspan>");
        }
        Ok(Some(texts.iter().map(|t| t.range()).zip(spans).collect()))
    }
}

#[cfg(test)]
mod tests;

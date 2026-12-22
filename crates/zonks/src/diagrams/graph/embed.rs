//! Embedded diagram blocks (Mermaid 13, ADR-15): `mermaid <id>["Title"] {`,
//! a whole diagram of any type, `}`, in a flowchart or a state diagram. The
//! block is a node of its host; the diagram inside is rendered on its own,
//! through the same engine ([`Host`]), and drawn in the node as a nested
//! `<svg>` at its natural size. `<id>@{ view: collapsed }` folds a block: it
//! is then neither parsed nor rendered, and drawn as a small box with its
//! title and type.
//!
//! The hosts share the line rules here: [`extract`] finds each block in the
//! host's text by Mermaid 13's rules (`openerBrace`, `closingLine`) and
//! blanks its body, so the host's own parser reads only the opener and the
//! closing `}` and never the inner diagram, at unchanged offsets.
use anyhow::{Context, Result, bail};

/// How deep blocks may nest: a block in the host is level 1 (Mermaid 13's
/// `MAX_BLOCK_DEPTH`).
pub(crate) const MAX_DEPTH: usize = 4;

/// Space between the frame and the inner diagram's panel (left, right,
/// bottom, and the top of an untitled block), as Mermaid 13's frame.
const INSET: f64 = 8.0;
/// Space above and below the title in its band.
const TITLE_PAD: f64 = 6.0;

/// One block of a host's text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Block {
    /// The id as the opener line writes it (for messages; the host parser
    /// reads its own).
    pub(crate) id: String,
    /// The title between the opener's `[` and `]`, quotes removed (the
    /// state host's; the flowchart parser reads its label itself).
    pub(crate) title: Option<String>,
    /// The offset of the opener's `mermaid` in the scanned text.
    pub(crate) opener: usize,
    /// The body as written, from the line after the opener up to the
    /// closing line.
    pub(crate) body: String,
    /// The offset of the body in the scanned text.
    pub(crate) body_offset: usize,
}

/// A host text with its blocks' bodies blanked, and the blocks in text
/// order.
#[derive(Debug)]
pub(crate) struct Extracted {
    pub(crate) text: String,
    pub(crate) blocks: Vec<Block>,
}

/// A block whose closing `}` line is missing: its id and opener offset.
#[derive(Debug, PartialEq)]
pub(crate) struct Unclosed {
    pub(crate) id: String,
    pub(crate) opener: usize,
}

impl Unclosed {
    /// Mermaid 13's message (`UNCLOSED`).
    pub(crate) fn message(&self) -> String {
        format!(
            "Unclosed block: the `mermaid {}` block has no closing `}}`. Add `}}` on its own line to close it.",
            self.id
        )
    }
}

fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// The opener line `line` (without its line break, first non-blank
/// character `mermaid`): its id, or `None` when the line opens no block.
/// A block opens with `mermaid`, a blank, an id, an optional `[…]` title,
/// and `{` as the line's last non-blank character (`openerBrace`);
/// `mermaid`, `mermaid["T"]` and `mermaid --> B` stay the host's syntax.
pub(crate) fn opener(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(blank).strip_prefix("mermaid")?;
    if !rest.starts_with(blank) {
        return None;
    }
    let head = rest.trim_end_matches(blank).strip_suffix('{')?.trim_matches(blank);
    let id = &head[..head.find(|c: char| c == '[' || blank(c)).unwrap_or(head.len())];
    (!head.is_empty()).then_some(id)
}

/// The title of opener line `line`: the text between the `[` after the id
/// and its `]` (after a closing quote when it opens with one), quotes and
/// the blanks around it removed (the state host's `EMBED_TITLE`).
pub(crate) fn opener_title(line: &str) -> Option<String> {
    let head = line.trim_end_matches(blank).strip_suffix('{')?;
    let open = head.find('[')?;
    let inner = &head[open + 1..];
    let close = if inner.trim_start().starts_with('"') {
        let q = inner.find('"')?;
        let end = inner[q + 1..].find('"').map_or(inner.len(), |e| q + 1 + e);
        end + inner[end..].find(']')?
    } else {
        inner.find(']')?
    };
    let title = inner[..close].trim();
    let title = title.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(title);
    Some(title.to_owned())
}

/// Whether `line` ends in a `{` outside a `"…"` string (`endsInBrace`).
fn ends_in_brace(line: &str) -> bool {
    let mut quoted = false;
    let mut last = None;
    for c in line.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if !c.is_whitespace() {
            last = Some((c, quoted));
        }
    }
    last == Some(('{', false))
}

/// The lines of `text` from `from`: (start offset, the line without its
/// line break, the offset after its line break).
fn lines(text: &str, from: usize) -> impl Iterator<Item = (usize, &str, usize)> {
    let mut at = from;
    std::iter::from_fn(move || {
        if at >= text.len() {
            return None;
        }
        let rest = &text[at..];
        let len = rest.find(['\n', '\r']).unwrap_or(rest.len());
        let brk = match &rest[len..] {
            r if r.starts_with("\r\n") => 2,
            "" => 0,
            _ => 1,
        };
        let line = (at, &rest[..len], at + len + brk);
        at += len + brk;
        Some(line)
    })
}

/// The start of the line whose `}` closes the block whose body starts at
/// `from` (`closingLine`): a line starting with `}` closes a level, a line
/// ending in `{` (outside a string) opens one; `%%` comment lines count for
/// neither. `None` when the text ends first.
fn closing_line(text: &str, from: usize) -> Option<usize> {
    let mut depth = 1usize;
    for (start, line, _) in lines(text, from) {
        let trimmed = line.trim_start();
        if trimmed.starts_with("%%") {
            continue;
        }
        if trimmed.starts_with('}') {
            depth -= 1;
            if depth == 0 {
                return Some(start);
            }
        }
        if ends_in_brace(trimmed) {
            depth += 1;
        }
    }
    None
}

/// The blocks of a host's `text`, their bodies replaced by blanks of the
/// same byte length (line breaks kept), so the host parser reads the
/// opener and closing lines at their offsets; `None` when `text` has no
/// block (the host reads `text` itself).
pub(crate) fn extract(text: &str) -> std::result::Result<Option<Extracted>, Unclosed> {
    if !text.contains("mermaid") {
        return Ok(None);
    }
    let mut blocks = vec![];
    let mut at = 0;
    while let Some((start, line, next)) = lines(text, at).next() {
        at = next;
        let Some(id) = opener(line) else {
            continue;
        };
        let opener_at = start + (line.len() - line.trim_start_matches(blank).len());
        let close = closing_line(text, next).ok_or_else(|| Unclosed {
            id: id.to_owned(),
            opener: opener_at,
        })?;
        blocks.push(Block {
            id: id.to_owned(),
            title: opener_title(line),
            opener: opener_at,
            body: text[next..close].to_owned(),
            body_offset: next,
        });
        // The scan goes on after the closing line.
        at = lines(text, close).next().map_or(text.len(), |(_, _, n)| n);
    }
    if blocks.is_empty() {
        return Ok(None);
    }
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for b in &blocks {
        out.push_str(&text[from..b.body_offset]);
        for c in b.body.chars() {
            match c {
                '\n' | '\r' => out.push(c),
                _ => out.extend(std::iter::repeat_n(' ', c.len_utf8())),
            }
        }
        from = b.body_offset + b.body.len();
    }
    out.push_str(&text[from..]);
    Ok(Some(Extracted { text: out, blocks }))
}

/// A host's text as its parser reads it: the text with its blocks' bodies
/// blanked (or the text itself without blocks), and the blocks.
pub(crate) struct HostText<'t> {
    pub(crate) text: std::borrow::Cow<'t, str>,
    pub(crate) blocks: Vec<Block>,
}

impl<'t> HostText<'t> {
    /// [`extract`] of the host's cleaned `text` (of `code`); an unclosed
    /// block fails as a parse error at its opener.
    pub(crate) fn new(code: &crate::config::Preprocessed, text: &'t str) -> Result<Self> {
        match extract(text) {
            Ok(None) => Ok(Self {
                text: std::borrow::Cow::Borrowed(text),
                blocks: vec![],
            }),
            Ok(Some(Extracted { text, blocks })) => Ok(Self {
                text: std::borrow::Cow::Owned(text),
                blocks,
            }),
            Err(unclosed) => {
                let map = crate::diagnostics::SourceMap::with_cleaned(code, text, text);
                Err(crate::parse::located(crate::parse::failure_at(unclosed.opener, unclosed.message()), &map))
            }
        }
    }

    /// The source line of an offset of the host's cleaned `text`.
    pub(crate) fn line_of(code: &crate::config::Preprocessed, text: &str, offset: usize) -> Option<usize> {
        crate::diagnostics::SourceMap::with_cleaned(code, text, text)
            .position(offset)
            .map(|(line, _)| line)
    }
}

/// `body` without the indentation its non-blank lines share (D633), and
/// that indentation's width in characters.
pub(crate) fn dedent(body: &str) -> (String, usize) {
    let indent = body
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches(blank).len())
        .min()
        .unwrap_or(0);
    if indent == 0 {
        return (body.to_owned(), 0);
    }
    let mut out = String::with_capacity(body.len());
    for line in body.split_inclusive('\n') {
        let lead = line.len() - line.trim_start_matches(blank).len();
        out.push_str(&line[lead.min(indent)..]);
    }
    (out, indent)
}

/// A block's id prefix: the host's, `-`, then the block id with every
/// character but an ASCII letter or digit encoded (`_` as `__`, any other
/// as `_<hex code>_`), one-to-one and never `-`, so the ids inside two
/// blocks never collide (Mermaid 13's `blockPrefix`).
pub(crate) fn prefix(host: &str, id: &str) -> String {
    let mut out = format!("{host}-");
    for c in id.chars() {
        match c {
            c if c.is_ascii_alphanumeric() => out.push(c),
            '_' => out.push_str("__"),
            c => out.push_str(&format!("_{:x}_", u32::from(c))),
        }
    }
    out
}

/// The type a folded block shows: its body's detected diagram type (the
/// configuration section's name), else the first word of its type line, as
/// Mermaid 13 shows an unknown one.
pub(crate) fn folded_type(body: &str) -> String {
    let (body, _) = dedent(body);
    if let Some(detected) = crate::config::detect_type(&body) {
        return crate::config::config_key(detected).to_owned();
    }
    let text = match crate::config::match_front_matter(&body) {
        Some(front) => &body[front.end..],
        None => &body,
    };
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))
        .unwrap_or_default();
    line[..line.find(|c: char| c.is_whitespace() || "{[(;:".contains(c)).unwrap_or(line.len())].to_owned()
}

/// Where a block's body is in the source the user wrote: the 1-based line
/// of its first line and the indentation [`dedent`] removed, so an inner
/// error points at the author's line and column.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Origin {
    pub(crate) id: String,
    pub(crate) line: Option<usize>,
    pub(crate) indent: usize,
}

/// The engine side of a render: renders a block's diagram text on its own.
pub(crate) trait Host {
    /// The diagram `body` (dedented) rendered as `render_id`, one level
    /// deeper than the host; `origin` places its errors in the host's
    /// source.
    fn render(&self, body: &str, render_id: &str, origin: &Origin) -> Result<Inner>;
}

/// A host that renders no blocks (front ends driven outside a session).
#[cfg(test)]
pub(crate) struct NoHost;

#[cfg(test)]
impl Host for NoHost {
    fn render(&self, _: &str, _: &str, origin: &Origin) -> Result<Inner> {
        bail!("the `mermaid {}` block needs an engine session to render", origin.id)
    }
}

/// A rendered block: its `<svg>` at its natural size.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Inner {
    pub(crate) markup: String,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

impl Inner {
    /// The rendered `svg` as a nested `<svg>` at its natural size: its
    /// `viewBox` size as `width` and `height`, without `max-width` (which
    /// `useMaxWidth` writes) and with its block's id `id` as `data-id` in
    /// place of its `id`, which nothing refers to.
    pub(crate) fn new(svg: &str, id: &str) -> Result<Self> {
        // Every family writes Mermaid 13's structure itself (no stylesheet
        // to resolve, arrowheads drawn in place): the block is the inner
        // render as it is, self-contained as Mermaid 13 draws it.
        let doc = roxmltree::Document::parse(svg).context("an embedded diagram's SVG")?;
        let root = doc.root_element();
        let (width, height) = match root.attribute("viewBox") {
            Some(vb) => {
                let n: Vec<f64> = vb
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .map(str::parse)
                    .collect::<std::result::Result<_, _>>()
                    .context("an embedded diagram's viewBox")?;
                match n[..] {
                    [_, _, w, h] => (w, h),
                    _ => bail!("an embedded diagram's viewBox is not four numbers"),
                }
            }
            None => (
                root.attribute("width").and_then(|w| w.parse().ok()).unwrap_or(0.0),
                root.attribute("height").and_then(|h| h.parse().ok()).unwrap_or(0.0),
            ),
        };
        let range = root.range();
        let after = root.attributes().map(|a| a.range().end).max().unwrap_or(range.start + "<svg".len());
        let close = after + svg[after..].find('>').context("the embedded diagram's root tag")?;
        let self_closing = svg[..close].ends_with('/');
        let n = crate::svg::common::number;
        let mut tag = String::from("<svg");
        for a in root.attributes() {
            let value = match a.name() {
                "width" | "height" => continue,
                "id" => {
                    tag.push_str(&format!(" data-id=\"{}\"", crate::output::dom::escape_attribute(id)));
                    continue;
                }
                "style" => {
                    let kept: Vec<&str> = a
                        .value()
                        .split(';')
                        .map(str::trim)
                        .filter(|d| !d.is_empty() && !d.starts_with("max-width"))
                        .collect();
                    if kept.is_empty() {
                        continue;
                    }
                    format!("{};", kept.join("; "))
                }
                _ => a.value().to_owned(),
            };
            let name = match a.namespace() {
                Some("http://www.w3.org/1999/xlink") => format!("xlink:{}", a.name()),
                _ => a.name().to_owned(),
            };
            tag.push_str(&format!(" {name}=\"{}\"", crate::output::dom::escape_attribute(&value)));
        }
        tag.push_str(&format!(" width=\"{}\" height=\"{}\"", n(width), n(height)));
        // The root's namespace declaration is not an attribute roxmltree lists.
        if !tag.contains(" xmlns=") {
            tag.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
        }
        tag.push_str(if self_closing { "/>" } else { ">" });
        let mut markup = String::with_capacity(svg.len() + 32);
        markup.push_str(&tag);
        markup.push_str(&svg[close + 1..range.end]);
        Ok(Self { markup, width, height })
    }
}

/// A block node's content (`LayoutNode::embed`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EmbedNode {
    /// An open block: its diagram.
    Open(Inner),
    /// A folded block: the type it shows.
    Folded(String),
}

/// The frame of an open block of `inner` with a title `title` (width,
/// height; `None`: untitled): its size and the title band's height.
pub(crate) fn frame_size(inner: (f64, f64), title: Option<(f64, f64)>) -> (f64, f64, f64) {
    let strip = title.map_or(0.0, |(_, h)| h + 2.0 * TITLE_PAD);
    let w = inner.0.max(title.map_or(0.0, |(w, _)| w)) + 2.0 * INSET;
    let h = if strip > 0.0 { strip + inner.1 + INSET } else { inner.1 + 2.0 * INSET };
    (w, h, strip)
}

/// The space above the title (in its band) and the inset of the panel.
pub(crate) const fn spacing() -> (f64, f64) {
    (TITLE_PAD, INSET)
}

/// Renders the open blocks among `nodes` (shape `embed`) through `host` and
/// marks the folded ones: `blocks` are the host text's blocks in order,
/// `ids` the host's block ids in the same order with whether each is
/// folded, and `line_of` the source line of a body offset.
pub(crate) fn attach(
    nodes: &mut [super::data::LayoutNode],
    blocks: &[Block],
    ids: &[(String, bool)],
    host: &dyn Host,
    render_id: &str,
    line_of: &dyn Fn(usize) -> Option<usize>,
) -> Result<()> {
    if blocks.len() != ids.len() {
        bail!("the host read {} embedded blocks where its text has {}", ids.len(), blocks.len());
    }
    for (block, (id, folded)) in blocks.iter().zip(ids) {
        let Some(node) = nodes.iter_mut().find(|n| n.id == *id && n.shape == "embed") else {
            // Hidden (inside a folded subgraph): never drawn.
            continue;
        };
        node.embed = Some(Box::new(if *folded {
            EmbedNode::Folded(folded_type(&block.body))
        } else {
            let (body, indent) = dedent(&block.body);
            let origin = Origin {
                id: id.clone(),
                line: line_of(block.body_offset),
                indent,
            };
            EmbedNode::Open(host.render(&body, &prefix(render_id, id), &origin)?)
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests;

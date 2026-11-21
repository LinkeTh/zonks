//! Mermaid's markdown strings (backtick labels) on `pulldown-cmark`
//! (CommonMark with GFM tables and strikethrough), reduced to what
//! Mermaid's `markdownToHTML` and `markdownToLines` read from marked's
//! tokens: paragraphs of text, strong and em runs and inline HTML. Every
//! other construct keeps its source text, which Mermaid shows as typed
//! (headings, lists, code, links, strikethrough, line breaks, tables,
//! link definitions).
//!
//! Text keeps its source spelling as marked's tokens do: character
//! references stay undecoded and a paragraph's lines keep their line
//! breaks and indentation; a backslash escape is its own token.
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

/// A top-level block.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Block {
    Paragraph(Vec<Inline>),
    /// An HTML block's source.
    Html(String),
    /// Any other block's source.
    Other(String),
}

/// An inline token of a paragraph.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Inline {
    /// Text as written (soft line breaks included).
    Text(String),
    /// A backslash-escaped character (without the backslash).
    Escape(String),
    Strong(Vec<Inline>),
    Em(Vec<Inline>),
    /// An inline HTML tag or comment.
    Html(String),
    /// Any other inline construct's source (code spans, links, images,
    /// strikethrough, hard line breaks).
    Other(String),
}

/// The blocks of `src` (line endings normalized to `\n` first).
pub(crate) fn parse(src: &str) -> Vec<Block> {
    let src = src.replace("\r\n", "\n").replace('\r', "\n");
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let mut events = Parser::new_ext(&src, options).into_offset_iter();
    let mut blocks = vec![];
    // The end of the last block: source between blocks that no event
    // covers (link reference definitions) is kept as its text.
    let mut covered = 0;
    // White space after a block's source belongs to it, as in marked's raw
    // text (paragraphs keep only their text).
    let gap = |blocks: &mut Vec<Block>, from: usize, to: usize| {
        let text = src.get(from..to).unwrap_or("");
        if !text.trim().is_empty() {
            blocks.push(Block::Other(text.trim_start_matches('\n').to_owned()));
        } else if let Some(Block::Html(raw) | Block::Other(raw)) = blocks.last_mut() {
            raw.push_str(text);
        }
    };
    while let Some((event, range)) = events.next() {
        if range.start < covered {
            continue;
        }
        // A block's source starts at its line's indentation (indented code).
        let line = src[..range.start].rfind('\n').map_or(0, |i| i + 1).max(covered);
        let start = if src[line..range.start].chars().all(|c| c == ' ' || c == '\t') {
            line
        } else {
            range.start
        };
        gap(&mut blocks, covered, start);
        covered = range.end;
        let text = || src[start..range.end].to_owned();
        match event {
            Event::Start(Tag::Paragraph) => {
                // From the first line's indentation.
                let inlines = Inlines::new(&src, start).read(&mut events, TagEnd::Paragraph);
                blocks.push(Block::Paragraph(inlines));
            }
            Event::Start(Tag::HtmlBlock) => {
                skip(&mut events);
                blocks.push(Block::Html(text()));
            }
            Event::Start(_) => {
                skip(&mut events);
                blocks.push(Block::Other(text()));
            }
            _ => blocks.push(Block::Other(text())),
        }
    }
    gap(&mut blocks, covered, src.len());
    blocks
}

type Events<'a> = pulldown_cmark::OffsetIter<'a>;

/// Skips to the end of the container just started.
fn skip(events: &mut Events) {
    let mut depth = 1;
    for (event, _) in events.by_ref() {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return;
        }
    }
}

/// A paragraph's inline tokens.
struct Inlines<'s> {
    src: &'s str,
    /// The end of the last event read.
    pos: usize,
    /// The text run being collected.
    run: Option<Range<usize>>,
}

impl<'s> Inlines<'s> {
    fn new(src: &'s str, start: usize) -> Self {
        Inlines { src, pos: start, run: None }
    }

    /// Reads tokens up to the end of the container `end`.
    fn read(&mut self, events: &mut Events, end: TagEnd) -> Vec<Inline> {
        let mut out = vec![];
        while let Some((event, range)) = events.next() {
            let src = self.src;
            // Source no event covers: white space pulldown-cmark trims (at
            // line ends and starts, kept as text as marked does) and the
            // backslash of an escape.
            let to = match event {
                Event::End(_) => src[..range.end].trim_end_matches('\n').len(),
                _ => range.start,
            };
            let gap = src.get(self.pos..to).unwrap_or("");
            let escaped = gap.ends_with('\\');
            let white = &gap[..gap.len() - usize::from(escaped)];
            if !white.is_empty() && white.chars().all(|c| c == ' ' || c == '\t') {
                self.extend(self.pos..self.pos + white.len(), &mut out);
            }
            // Emphasis is read inside; every other event is passed whole.
            let inside = matches!(event, Event::Start(Tag::Strong | Tag::Emphasis));
            self.pos = self.pos.max(if inside { range.start } else { range.end });
            match event {
                Event::End(e) if e == end => break,
                Event::Text(_) if escaped => {
                    self.flush(&mut out);
                    let c = src[range.start..].chars().next().unwrap_or('\\');
                    out.push(Inline::Escape(c.to_string()));
                    let rest = range.start + c.len_utf8();
                    if rest < range.end {
                        self.extend(rest..range.end, &mut out);
                    }
                }
                Event::Text(_) => self.extend(range, &mut out),
                Event::SoftBreak => self.extend(range, &mut out),
                Event::Start(tag @ (Tag::Strong | Tag::Emphasis)) => {
                    self.flush(&mut out);
                    let strong = matches!(tag, Tag::Strong);
                    let end = if strong { TagEnd::Strong } else { TagEnd::Emphasis };
                    let children = self.read(events, end);
                    out.push(if strong { Inline::Strong(children) } else { Inline::Em(children) });
                }
                Event::InlineHtml(_) | Event::Html(_) => {
                    self.flush(&mut out);
                    out.push(Inline::Html(self.src[range].to_owned()));
                }
                Event::Start(_) => {
                    self.flush(&mut out);
                    skip(events);
                    out.push(Inline::Other(self.src[range].to_owned()));
                }
                _ => {
                    self.flush(&mut out);
                    out.push(Inline::Other(self.src[range].to_owned()));
                }
            }
        }
        self.flush(&mut out);
        out
    }

    /// Adds `range` to the text run; a gap that is not white space (a
    /// stripped backslash) ends the run first.
    fn extend(&mut self, range: Range<usize>, out: &mut Vec<Inline>) {
        if let Some(run) = &mut self.run {
            let between = &self.src[run.end.min(range.start)..range.start];
            if between.chars().all(char::is_whitespace) {
                run.end = range.end;
                return;
            }
            self.flush(out);
        }
        self.run = Some(range);
    }

    fn flush(&mut self, out: &mut Vec<Inline>) {
        if let Some(run) = self.run.take() {
            out.push(Inline::Text(self.src[run].to_owned()));
        }
    }
}

#[cfg(test)]
mod tests;

//! Mermaid's markdown strings (backtick labels) on `pulldown-cmark`
//! (CommonMark with GFM tables and strikethrough), reduced to Mermaid 13's
//! subset: paragraphs of text, strong and em runs, code spans, inline
//! links, `-`/`*` bullet lists (one nested level) and inline HTML. Every
//! other construct keeps its source text, which Mermaid shows as typed
//! (headings, ordered lists, strikethrough, line breaks, tables, link
//! definitions); GFM's bare URLs and emails, which pulldown-cmark does
//! not link, are split from the text as marked does.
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
    /// A `-`/`*` bullet list (Mermaid 13): its items, each nested one
    /// level or not.
    List(Vec<ListItem>),
    /// An HTML block's source.
    Html(String),
    /// Any other block's source.
    Other(String),
}

/// An item of a [`Block::List`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListItem {
    /// Indented under another item (Mermaid 13 draws one nested level).
    pub(crate) nested: bool,
    pub(crate) inlines: Vec<Inline>,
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
    /// A code span's text (Mermaid 13 draws it monospace).
    Code(String),
    /// An inline link `[text](dest "title")` (Mermaid 13).
    Link {
        dest: String,
        title: String,
        children: Vec<Inline>,
    },
    /// Any other inline construct's source (reference and auto links,
    /// bare URLs and emails, images, strikethrough, hard line breaks).
    Other(String),
}

/// The blocks of `src` (line endings normalized to `\n` first).
pub(crate) fn parse(src: &str) -> Vec<Block> {
    let src = lone_backticks(src.replace("\r\n", "\n").replace('\r', "\n"));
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
            Event::Start(Tag::List(None)) => {
                skip(&mut events);
                let source = text();
                blocks.push(list(&source).unwrap_or(Block::Other(source)));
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

/// `src` with each run of backticks that no other run of its line closes
/// as character references: Mermaid 13 reads Markdown line by line, so a
/// code span ends in its line and a lone backtick is text.
fn lone_backticks(src: String) -> String {
    if !src.contains('`') || !src.contains('\n') {
        return src;
    }
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        // The line's runs of backticks: their place, length and whether a
        // backslash escapes their first.
        let mut runs: Vec<(usize, usize, bool)> = vec![];
        let bytes = line.as_bytes();
        let mut at = 0;
        let mut slashes = 0;
        while at < bytes.len() {
            if bytes[at] == b'`' {
                let len = bytes[at..].iter().take_while(|&&b| b == b'`').count();
                runs.push((at, len, slashes % 2 == 1));
                at += len;
                slashes = 0;
            } else {
                slashes = if bytes[at] == b'\\' { slashes + 1 } else { 0 };
                at += 1;
            }
        }
        // The last run of each length: one after an opening run closes it.
        let mut last = std::collections::HashMap::new();
        for (i, &(_, len, _)) in runs.iter().enumerate() {
            last.insert(len, i);
        }
        let mut copied = 0;
        let mut i = 0;
        while let Some(&(start, len, escaped)) = runs.get(i) {
            // An escaped backtick is text; the rest of its run opens.
            let (start, len) = (start + usize::from(escaped), len - usize::from(escaped));
            if last.get(&len).is_some_and(|&last| last > i) {
                i += 1;
                while runs[i].1 != len {
                    i += 1;
                }
            } else {
                out.push_str(&line[copied..start]);
                out.push_str(&"&#96;".repeat(len));
                copied = start + len;
            }
            i += 1;
        }
        out.push_str(&line[copied..]);
    }
    out
}

/// A bullet list's source as Mermaid 13 reads it (`markdownLines`): lines
/// that start with `- ` or `* ` are items (indented: nested), other lines
/// continue the item before them. `None` for another marker (`+`).
fn list(source: &str) -> Option<Block> {
    let mut items: Vec<(bool, String)> = vec![];
    for line in source.lines() {
        let text = line.trim_start_matches([' ', '\t']);
        if text.is_empty() {
            continue;
        }
        let item = ["- ", "* ", "-\t", "*\t"]
            .iter()
            .find_map(|m| text.strip_prefix(m))
            .or_else(|| (text == "-" || text == "*").then_some(""));
        match item {
            Some(rest) => items.push((text.len() < line.len(), rest.trim().to_owned())),
            None => {
                let (_, last) = items.last_mut()?;
                last.push(' ');
                last.push_str(text.trim_end());
            }
        }
    }
    let items = items
        .into_iter()
        .map(|(nested, text)| {
            let inlines = match parse(&text).into_iter().next() {
                Some(Block::Paragraph(inlines)) => inlines,
                Some(Block::Html(s) | Block::Other(s)) => vec![Inline::Text(s.trim_end().to_owned())],
                Some(Block::List(_)) => vec![Inline::Text(text)],
                None => vec![],
            };
            ListItem { nested, inlines }
        })
        .collect::<Vec<_>>();
    (!items.is_empty()).then_some(Block::List(items))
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
                Event::Code(code) => {
                    self.flush(&mut out);
                    out.push(Inline::Code(code.into_string()));
                }
                Event::Start(Tag::Link {
                    link_type: pulldown_cmark::LinkType::Inline,
                    dest_url,
                    title,
                    ..
                }) => {
                    self.flush(&mut out);
                    self.pos = range.start + 1;
                    let children = self.read(events, TagEnd::Link);
                    self.pos = self.pos.max(range.end);
                    out.push(Inline::Link {
                        dest: dest_url.into_string(),
                        title: title.into_string(),
                        children,
                    });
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
            autolinks(&self.src[run], out);
        }
    }
}

/// A text run split at marked's GFM autolinks (its `url` tokenizer): bare
/// `http(s)://`, `ftp://` and `www.` URLs and email addresses become
/// [`Inline::Other`]. marked tries them where a token starts (the run's
/// start, after a link, with the scheme in any case) and where its text
/// tokenizer stops (before a lowercase scheme or `www.`, and in a run of
/// email characters before an `@`).
fn autolinks(text: &str, out: &mut Vec<Inline>) {
    let b = text.as_bytes();
    // An email's local part `[A-Za-z0-9._+-]+@` starts at `i`. The text
    // tokenizer stops at every character of a run of `[a-zA-Z0-9.!#$%&'*+/=?_`{|}~-]`
    // before an `@`, a superset: the first local part found is marked's.
    let mut local = vec![false; b.len() + 1];
    for i in (0..b.len()).rev() {
        local[i] = (b[i].is_ascii_alphanumeric() || b"._+-".contains(&b[i])) && (b.get(i + 1) == Some(&b'@') || local[i + 1]);
    }
    let (mut from, mut token, mut i) = (0, 0, 0);
    let mut domain: Option<(usize, Option<usize>)> = None;
    while i < b.len() {
        let rest = &text[i..];
        let scheme = ["https://", "http://", "ftp://", "www."].iter().find_map(|s| {
            let head = rest.get(..s.len())?;
            (if i == token { head.eq_ignore_ascii_case(s) } else { head == *s }).then_some(s.len())
        });
        let end = scheme
            .filter(|&n| b.get(i + n).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-'))
            .map(|n| {
                // `[^\s<]*`, then `_backpedal`.
                let url = rest[n..].find(|c| crate::parse::js_space(c) || c == '<').map_or(rest.len(), |e| n + e);
                i + backpedal(&b[i..i + url])
            })
            .or_else(|| {
                if !local[i] {
                    return None;
                }
                // The `@` of the last local part tried, when it is this one's.
                if domain.is_none_or(|(at, _)| at < i) {
                    let at = i + rest.find('@')?;
                    domain = Some((at, email_domain(b, at + 1)));
                }
                domain.and_then(|(_, end)| end)
            });
        match end {
            Some(end) => {
                if from < i {
                    out.push(Inline::Text(text[from..i].to_owned()));
                }
                out.push(Inline::Other(text[i..end].to_owned()));
                (from, token, i) = (end, end, end);
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    if from < b.len() {
        out.push(Inline::Text(text[from..].to_owned()));
    }
}

/// The end of an email's domain from `at` (marked:
/// `[a-zA-Z0-9-_]+(?:\.[a-zA-Z0-9-_]*[a-zA-Z0-9])+(?![-_])`, with its
/// backtracking).
fn email_domain(b: &[u8], at: usize) -> Option<usize> {
    let label = |c: &&u8| c.is_ascii_alphanumeric() || **c == b'-' || **c == b'_';
    let mut pos = at + b[at.min(b.len())..].iter().take_while(label).count();
    if pos == at {
        return None;
    }
    let mut any = false;
    loop {
        if b.get(pos) == Some(&b'.') {
            let run = pos + 1 + b[pos + 1..].iter().take_while(label).count();
            // A label ending in a letter or digit: the next one may follow.
            if run > pos + 1 && b[run - 1].is_ascii_alphanumeric() {
                (pos, any) = (run, true);
                continue;
            }
            // Else its longest prefix that ends in one before another.
            if let Some(end) = (pos + 2..run)
                .rev()
                .find(|&e| b[e - 1].is_ascii_alphanumeric() && b[e].is_ascii_alphanumeric())
            {
                return Some(end);
            }
        }
        return (any && !matches!(b.get(pos), Some(b'-' | b'_'))).then_some(pos);
    }
}

/// The length of `url` after marked's `_backpedal` loop (trailing
/// punctuation, an unclosed `(` and a trailing character reference are
/// dropped until nothing changes). The first pass runs the pattern; the
/// later ones can only drop the tail, which the loop below does directly.
fn backpedal(url: &[u8]) -> usize {
    const STOP: &[u8] = b"?!.,:;*_'\"~()&";
    const PUNCT: &[u8] = b"?!.,:;*_'\"~)";
    // `&(?![a-zA-Z0-9]+;$)` fails at `i` in `s`.
    let reference = |s: &[u8], i: usize| {
        let n = s[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric()).count();
        n > 0 && i + 1 + n + 1 == s.len() && s[i + 1 + n] == b';'
    };
    let (n, mut i) = (url.len(), 0);
    while i < n {
        let c = url[i];
        if !STOP.contains(&c) {
            i += url[i..].iter().take_while(|c| !STOP.contains(c)).count();
        } else if c == b'(' {
            match url[i..].iter().position(|&c| c == b')') {
                Some(close) => i += close + 1,
                None => break,
            }
        } else if c == b'&' && !reference(url, i) {
            i += 1;
        } else if PUNCT.contains(&c) {
            let run = url[i..].iter().take_while(|c| PUNCT.contains(c)).count();
            // `(?!$)`: a run to the end leaves its last character.
            if i + run < n {
                i += run;
            } else if run > 1 {
                i += run - 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    let mut end = i;
    loop {
        let s = &url[..end];
        // A reference at the end: `&`, letters or digits, `;`.
        let name = s.iter().rev().skip(1).take_while(|c| c.is_ascii_alphanumeric()).count();
        let amp = end.checked_sub(name + 2).filter(|&a| name > 0 && s[end - 1] == b';' && s[a] == b'&');
        if let Some(amp) = amp {
            end = amp;
        } else if s.last().is_some_and(|c| PUNCT.contains(c))
            // A `)` closing a `(...)` group stays.
            && !(s.last() == Some(&b')') && {
                let open = s[..end - 1].iter().rposition(|&c| c == b')').map_or(0, |p| p + 1);
                s[open..end - 1].contains(&b'(')
            })
        {
            end -= 1;
        } else {
            return end;
        }
    }
}

#[cfg(test)]
mod tests;

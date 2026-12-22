//! Markdown and plain-text labels: SVG word lines, `markdownToHTML`,
//! line-break tags, entities and icon substitution.
use crate::text::measure::TextStyle;
use anyhow::{Result, ensure};

/// `decodeEntities`: reverts `encodeEntities`' placeholders.
pub(crate) fn decode_entities(text: &str) -> String {
    zonks_html::entities::placeholder_references(text)
}

/// A word of `markdownToLines` or `nonMarkdownToLines`: its content as
/// upstream keeps it (before `decodeHTMLEntities`) and its type (`strong`
/// is bold, `em` italic).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SvgWord {
    pub(crate) content: String,
    pub(crate) style: TextStyle,
}

impl SvgWord {
    /// `updateTextContentAndStyles`: the inner tspan's text for the word at
    /// `index` in its line (a leading space after the first), its entity
    /// placeholders decoded.
    pub(crate) fn run_text(&self, index: usize) -> String {
        let text = crate::text::sanitize::text_value(&decode_html_entities(&self.content));
        if index == 0 { text } else { format!(" {text}") }
    }
}

/// `decodeHTMLEntities`: `&amp;`, `&lt;` and `&gt;` in one pass.
pub(crate) fn decode_html_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let found = [("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>')]
            .into_iter()
            .find(|(e, _)| rest.starts_with(e));
        match found {
            Some((e, c)) => {
                out.push(c);
                rest = &rest[e.len()..];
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

/// The length of a `<br\s*\/?>` tag at the start of `text` (`ignore_case`:
/// the regex's `i` flag).
fn br_tag(text: &str, ignore_case: bool) -> Option<usize> {
    let head = text.get(..3)?;
    let matches = if ignore_case { head.eq_ignore_ascii_case("<br") } else { head == "<br" };
    if !matches {
        return None;
    }
    let rest = &text[3..];
    let spaces: usize = rest.chars().take_while(|&c| crate::parse::js_space(c)).map(char::len_utf8).sum();
    let rest = &rest[spaces..];
    let slash = usize::from(rest.starts_with('/'));
    rest[slash..].starts_with('>').then_some(3 + spaces + slash + 1)
}

/// `text.replace(/<br\s*\/?>/g, with)` (`ignore_case` adds the `i` flag).
pub(super) fn replace_br_tags(text: &str, ignore_case: bool, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if let Some(len) = br_tag(&text[i..], ignore_case) {
            out.push_str(with);
            i += len;
        } else {
            let c = text[i..].chars().next().expect("in bounds");
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

/// `nonMarkdownToLines`: lines split at `\n`, newlines and `<br>` tags,
/// each trimmed and matched against `/<[^>]+>|[^\s<>]+/g` (other `<` and
/// `>` are dropped).
pub(super) fn non_markdown_lines(text: &str) -> Vec<Vec<SvgWord>> {
    let split = replace_br_tags(text, true, "\n").replace("\\n", "\n").replace("\\N", "\n");
    split
        .split('\n')
        .map(|line| {
            let line = line.trim_matches(crate::parse::js_space);
            let mut words = vec![];
            let mut rest = line;
            while let Some(c) = rest.chars().next() {
                let len = if c == '<' {
                    rest[1..].find('>').filter(|&j| j > 0).map(|j| j + 2)
                } else {
                    None
                };
                let len = len.unwrap_or_else(|| {
                    rest.char_indices()
                        .find(|&(_, c)| crate::parse::js_space(c) || c == '<' || c == '>')
                        .map_or(rest.len(), |(j, _)| j)
                });
                if len == 0 {
                    rest = &rest[c.len_utf8()..];
                    continue;
                }
                words.push(SvgWord {
                    content: rest[..len].to_owned(),
                    style: TextStyle::default(),
                });
                rest = &rest[len..];
            }
            words
        })
        .collect()
}

/// `ts-dedent` on one string: the trailing line break (with its
/// indentation) and a leading line break go, and the smallest indentation
/// after a line break is removed after every line break.
pub(super) fn dedent(text: &str) -> String {
    let mut text = text.to_owned();
    if let Some(i) = text.rfind('\n')
        && text[i + 1..].chars().all(|c| c == ' ' || c == '\t')
    {
        let end = if text[..i].ends_with('\r') { i - 1 } else { i };
        text.truncate(end);
    }
    let indent = |rest: &str| rest.chars().take_while(|&c| c == ' ' || c == '\t').count();
    let min = text
        .match_indices('\n')
        .filter_map(|(i, _)| {
            let rest = &text[i + 1..];
            match indent(rest) {
                0 => rest.chars().next().filter(|&c| !crate::parse::js_space(c)).map(|_| 0),
                n => Some(n),
            }
        })
        .min();
    if let Some(min) = min
        && min > 0
    {
        let mut out = String::with_capacity(text.len());
        let mut parts = text.split('\n');
        out.push_str(parts.next().unwrap_or(""));
        for part in parts {
            out.push('\n');
            // Exactly `min` tabs or spaces go (the regex needs them all).
            let n = indent(part);
            out.push_str(if n >= min { &part[min..] } else { part });
        }
        text = out;
    }
    match text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n')) {
        Some(rest) => rest.to_owned(),
        None => text,
    }
}

/// `markdownToLines(markdown, config)`: `preprocessMarkdown` (`<br/>` as
/// line breaks, runs of newlines collapsed, `ts-dedent`), then the markdown
/// tokens as words: a paragraph's text, strong and em runs (the innermost
/// emphasis gives the word's type) and HTML; other inline tokens are
/// dropped, any other top-level block is one word of its source text.
pub(crate) fn svg_markdown_lines(text: &str) -> Result<Vec<Vec<SvgWord>>> {
    use crate::text::markdown::{self, Block, Inline};
    let text = text.replace("<br/>", "\n");
    let mut collapsed = String::with_capacity(text.len());
    for c in text.chars() {
        if !(c == '\n' && collapsed.ends_with('\n')) {
            collapsed.push(c);
        }
    }
    let text = dedent(&collapsed);
    #[derive(Clone, Copy, PartialEq)]
    enum Emphasis {
        Strong,
        Em,
    }
    let word = |content: &str, emphasis: Option<Emphasis>| SvgWord {
        content: content.to_owned(),
        style: TextStyle {
            weight: if emphasis == Some(Emphasis::Strong) { 700 } else { 400 },
            italic: emphasis == Some(Emphasis::Em),
            ..TextStyle::default()
        },
    };
    fn push(lines: &mut Vec<Vec<SvgWord>>, word: SvgWord) {
        match lines.last_mut() {
            Some(line) => line.push(word),
            None => lines.push(vec![word]),
        }
    }
    fn process(node: &Inline, parent: Option<Emphasis>, lines: &mut Vec<Vec<SvgWord>>, word: &dyn Fn(&str, Option<Emphasis>) -> SvgWord) {
        match node {
            Inline::Text(text) => {
                for (i, line) in text.split('\n').enumerate() {
                    if i != 0 {
                        lines.push(vec![]);
                    }
                    for w in line.split(' ') {
                        let w = w.replace("&#39;", "'");
                        if !w.is_empty() {
                            push(lines, word(&w, parent));
                        }
                    }
                }
            }
            Inline::Strong(children) | Inline::Em(children) => {
                let emphasis = if matches!(node, Inline::Strong(_)) {
                    Emphasis::Strong
                } else {
                    Emphasis::Em
                };
                for child in children {
                    process(child, Some(emphasis), lines, word);
                }
            }
            Inline::Html(html) => push(lines, word(html, None)),
            // Mermaid 13: a code span is drawn monospace, a link's text as
            // text (SVG labels draw no links here).
            Inline::Code(code) => {
                let mut w = word(code, parent);
                w.style.mono = true;
                push(lines, w);
            }
            Inline::Link { children, .. } => {
                for child in children {
                    process(child, parent, lines, word);
                }
            }
            Inline::Escape(_) | Inline::Other(_) => {}
        }
    }
    let mut lines: Vec<Vec<SvgWord>> = vec![vec![]];
    for block in markdown::parse(&text) {
        match block {
            Block::Paragraph(children) => {
                for child in &children {
                    process(child, None, &mut lines, &word);
                }
            }
            Block::List(items) => {
                for item in items {
                    if lines.last().is_some_and(|l| !l.is_empty()) {
                        lines.push(vec![]);
                    }
                    push(&mut lines, word(if item.nested { "\u{a0}\u{a0}\u{25e6}" } else { "\u{2022}" }, None));
                    for child in &item.inlines {
                        process(child, None, &mut lines, &word);
                    }
                }
            }
            Block::Html(source) | Block::Other(source) => push(&mut lines, word(&source, None)),
        }
    }
    Ok(lines)
}

/// `splitLineToFitWidth`: words move to the next line while the line no
/// longer fits; a word too wide on its own is split by graphemes
/// (`splitWordToFitWidth`).
pub(super) fn split_line_to_fit_width(line: Vec<SvgWord>, fits: &dyn Fn(&[SvgWord]) -> Result<bool>) -> Result<Vec<Vec<SvgWord>>> {
    // Words are never a lone space here, so upstream's joiner never applies.
    let mut words: std::collections::VecDeque<SvgWord> = line.into();
    let (mut lines, mut new_line) = (vec![], vec![]);
    while let Some(next) = words.pop_front() {
        let mut with_next = new_line.clone();
        with_next.push(next.clone());
        if fits(&with_next)? {
            new_line = with_next;
            continue;
        }
        if !new_line.is_empty() {
            lines.push(std::mem::take(&mut new_line));
            words.push_front(next);
        } else if !next.content.is_empty() {
            let (line, rest) = split_word_to_fit_width(next, fits)?;
            lines.push(vec![line]);
            if !rest.content.is_empty() {
                words.push_front(rest);
            }
        }
    }
    if !new_line.is_empty() {
        lines.push(new_line);
    }
    Ok(lines)
}

/// `splitWordToFitWidth`: the longest prefix of whole graphemes that fits
/// (at least one), and the rest.
fn split_word_to_fit_width(word: SvgWord, fits: &dyn Fn(&[SvgWord]) -> Result<bool>) -> Result<(SvgWord, SvgWord)> {
    // `Intl.Segmenter` graphemes are single characters in Latin text.
    ensure!(
        word.content
            .chars()
            .all(|c| ('\u{20}'..='\u{24f}').contains(&c) && !('\u{7f}'..'\u{a0}').contains(&c)),
        "splitting SVG label words outside Latin text into graphemes is not implemented"
    );
    let chars: Vec<char> = word.content.chars().collect();
    let piece = |range: &[char]| SvgWord {
        content: range.iter().collect(),
        style: word.style,
    };
    let mut used = 0;
    while used < chars.len() && fits(&[piece(&chars[..=used])])? {
        used += 1;
    }
    let used = used.max(1);
    Ok((piece(&chars[..used]), piece(&chars[used..])))
}

/// `nonMarkdownToHTML`.
pub(super) fn non_markdown_to_html(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let text = crate::text::sanitize::literal_label(text);
    format!("<p>{}</p>", text.replace("\\n", "<br />").replace('\n', "<br />"))
}

/// `markdownToHTML(markdown, config)`: the markdown tokens with Mermaid's
/// output (text with `\n *` as `<br/>` and, without `markdownAutoWrap`,
/// spaces as `&nbsp;`; strong, em and paragraph elements; HTML and escapes
/// as their text; any other token as its source text). `auto_wrap` is
/// `markdownAutoWrap` ([`super::Measure::markdown_auto_wrap`]).
pub(super) fn markdown_to_html(text: &str, auto_wrap: bool) -> Result<String> {
    use crate::text::markdown::{self, Block, Inline};
    fn output(node: &Inline, auto_wrap: bool) -> String {
        let children = |tag: &str, nodes: &[Inline]| {
            let inner: String = nodes.iter().map(|t| output(t, auto_wrap)).collect();
            format!("<{tag}>{inner}</{tag}>")
        };
        match node {
            Inline::Text(text) => {
                // `/\n */g` to `<br/>`.
                let mut out = String::new();
                let mut chars = text.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '\n' {
                        while chars.peek() == Some(&' ') {
                            chars.next();
                        }
                        out.push_str("<br/>");
                    } else {
                        out.push(c);
                    }
                }
                if auto_wrap { out } else { out.replace(' ', "&nbsp;") }
            }
            Inline::Strong(nodes) => children("strong", nodes),
            Inline::Em(nodes) => children("em", nodes),
            // Mermaid 13: monospace code (its text as written), and links.
            Inline::Code(code) => format!("<code>{code}</code>"),
            Inline::Link { dest, title, children } => {
                let inner: String = children.iter().map(|t| output(t, auto_wrap)).collect();
                let quote = |v: &str| v.replace('"', "&quot;");
                let title = if title.is_empty() {
                    String::new()
                } else {
                    format!(" title=\"{}\"", quote(title))
                };
                format!("<a href=\"{}\"{title}>{inner}</a>", quote(dest))
            }
            Inline::Html(text) | Inline::Escape(text) | Inline::Other(text) => text.clone(),
        }
    }
    // Line breaks (`<br>`, a written `\n`) end a line before the Markdown
    // is read, so a list may follow them (Mermaid 13's `markdownLines`).
    let text = replace_br_tags(&crate::text::sanitize::literal_label(text), true, "\n");
    Ok(markdown::parse(&text)
        .iter()
        .map(|block| match block {
            Block::Paragraph(nodes) => {
                let inner: String = nodes.iter().map(|t| output(t, auto_wrap)).collect();
                format!("<p>{inner}</p>")
            }
            // Mermaid 13's bullets, one item a line.
            Block::List(items) => {
                let lines: Vec<String> = items
                    .iter()
                    .map(|item| {
                        let bullet = if item.nested { "&nbsp;&nbsp;\u{25e6} " } else { "\u{2022} " };
                        let inner: String = item.inlines.iter().map(|t| output(t, auto_wrap)).collect();
                        format!("{bullet}{inner}")
                    })
                    .collect();
                format!("<p>{}</p>", lines.join("<br/>"))
            }
            Block::Html(text) | Block::Other(text) => text.clone(),
        })
        .collect())
}

/// `replaceIconSubstring`'s matches: each `/(fa[bdklrs]?):fa-([\w-]+)/g`
/// (Mermaid 13's prefixes, `fad` added)
/// becomes `<i class='fa fa-name'></i>` (the match with its first `:`
/// replaced by a space). Mermaid inlines a registered icon (`fa:name`) as
/// SVG markup instead; here the empty `<i>` carries the reference through
/// the sanitizer and the label walk draws it from the registered pack
/// (`html::LineWalk::icon`).
pub(crate) fn replace_icons(text: &str) -> String {
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut copied = 0;
    while i < bytes.len() {
        let found = bytes[i..].starts_with(b"fa").then(|| {
            let mut j = i + 2;
            // `[bdklrs]?` is greedy but may backtrack.
            for prefix_end in [j + 1, j] {
                let has_letter = prefix_end > j;
                if has_letter && !bytes.get(j).is_some_and(|b| b"bdklrs".contains(b)) {
                    continue;
                }
                if bytes[prefix_end..].starts_with(b":fa-") {
                    let start = prefix_end + 4;
                    let name = bytes[start..].iter().take_while(|&&b| word(b)).count();
                    if name > 0 {
                        j = start + name;
                        return Some(j);
                    }
                }
            }
            None
        });
        if let Some(Some(end)) = found {
            out.push_str(&text[copied..i]);
            let full = &text[i..end];
            out.push_str(&format!("<i class='{}'></i>", full.replacen(':', " ", 1)));
            i = end;
            copied = end;
        } else {
            i += 1;
        }
    }
    out.push_str(&text[copied..]);
    out
}

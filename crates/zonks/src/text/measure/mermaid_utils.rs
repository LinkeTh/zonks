//! Mermaid's text helpers in `utils.ts` (`calculateTextDimensions`,
//! `wrapLabel`, `breakString`) and its `<br>` line splitting.
use super::svg_box::svg_text_box_at;
use crate::text::fonts::FontBook;
use anyhow::Result;

/// `utils.calculateTextDimensions(text, {fontSize, fontWeight, fontFamily})`:
/// per `<br>` line the rounded text box in `sans-serif` and in
/// `family`, the maxima of the widths and line heights and the sum of the
/// heights; the `sans-serif` result only when it is larger in every
/// respect. `(width, height, lineHeight)`; an empty text measures zero.
pub(crate) fn calculate_text_dimensions(book: &FontBook, text: &str, family: &str, size: f64, weight: u16) -> Result<(f64, f64, f64)> {
    if text.is_empty() {
        return Ok((0.0, 0.0, 0.0));
    }
    let round = |v: f64| (v + 0.5).floor();
    let lines = split_line_breaks(text);
    let mut dims = vec![];
    for family in ["sans-serif", family] {
        // A dropped declaration leaves the probe text (appended to the
        // body) in the page's initial family.
        let family = if crate::text::fonts::dropped_family(family) {
            crate::text::fonts::INITIAL_FAMILY
        } else {
            family
        };
        let font = book.font_or_standard(family, weight, false, size)?;
        let (mut width, mut height, mut line_height) = (0.0_f64, 0.0_f64, 0.0_f64);
        for line in &lines {
            // Measured as shown: the line's entities decoded.
            let line = crate::text::sanitize::text_value(line);
            let line = if line.is_empty() { "\u{200b}".to_owned() } else { line };
            let b = svg_text_box_at(book, &[(font, line)], 0.0)?;
            width = round(width.max(b.width));
            let h = round(b.height);
            height += h;
            line_height = round(line_height.max(h));
        }
        dims.push((width, height, line_height));
    }
    let (a, b) = (dims[0], dims[1]);
    Ok(if a.1 > b.1 && a.0 > b.0 && a.2 > b.2 { a } else { b })
}

/// `utils.wrapLabel(label, maxWidth, font)`.
pub(crate) fn wrap_label(label: &str, max_width: f64, measure: &dyn Fn(&str) -> Result<f64>) -> Result<String> {
    if label.is_empty() {
        return Ok(String::new());
    }
    if split_line_breaks(label).len() > 1 {
        return Ok(label.to_owned());
    }
    let width = |t: &str| measure(t);
    let words: Vec<&str> = label.split(' ').filter(|w| !w.is_empty()).collect();
    let mut completed: Vec<String> = vec![];
    let mut next_line = String::new();
    for (index, word) in words.iter().enumerate() {
        let word_length = width(&format!("{word} "))?;
        let next_line_length = width(&next_line)?;
        if word_length > max_width {
            let (hyphenated, remaining) = break_string(word, max_width, measure)?;
            completed.push(next_line.clone());
            completed.extend(hyphenated);
            next_line = remaining;
        } else if next_line_length + word_length >= max_width {
            completed.push(next_line.clone());
            next_line = (*word).to_owned();
        } else {
            next_line = [next_line.as_str(), word]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ");
        }
        if index + 1 == words.len() {
            completed.push(next_line.clone());
        }
    }
    Ok(completed.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("<br/>"))
}

/// `breakString(word, maxWidth, '-', font)`.
fn break_string(word: &str, max_width: f64, measure: &dyn Fn(&str) -> Result<f64>) -> Result<(Vec<String>, String)> {
    let characters: Vec<char> = word.chars().collect();
    let mut lines = vec![];
    let mut current = String::new();
    for (index, c) in characters.iter().enumerate() {
        let next = format!("{current}{c}");
        if measure(&next)? >= max_width {
            let last = characters.len() == index + 1;
            lines.push(if last { next } else { format!("{next}-") });
            current = String::new();
        } else {
            current = next;
        }
    }
    Ok((lines, current))
}

/// `text.split(common.lineBreakRegex)` (`/<br\s*\/?>/gi`), and at every
/// written `\n` outside `$$…$$` math (Mermaid 13 breaks there in every
/// label, [`zonks_html::literal::written_breaks`]).
pub(crate) fn split_line_breaks(text: &str) -> Vec<&str> {
    let mut written = zonks_html::literal::written_breaks(text).into_iter().peekable();
    let mut lines = vec![];
    let mut at = 0;
    let mut i = 0;
    while let Some(offset) = text[i..].find(['<', '\\']) {
        let start = i + offset;
        while written.next_if(|b| b.start < start).is_some() {}
        let len = if text.as_bytes()[start] == b'<' {
            line_break_len(&text[start..])
        } else {
            written.next_if(|b| b.start == start).map(|b| b.len())
        };
        match len {
            Some(len) => {
                lines.push(&text[at..start]);
                at = start + len;
                i = at;
            }
            None => i = start + 1,
        }
    }
    lines.push(&text[at..]);
    lines
}

/// The length of the `<br\s*\/?>` tag (case-insensitive, JavaScript's `\s`)
/// that `rest` starts with.
fn line_break_len(rest: &str) -> Option<usize> {
    let after = rest
        .get(..3)
        .filter(|tag| tag.eq_ignore_ascii_case("<br"))
        .map(|_| rest[3..].trim_start_matches(crate::parse::js_space))?;
    let after = after.strip_prefix('/').unwrap_or(after);
    after.starts_with('>').then(|| rest.len() - after.len() + 1)
}

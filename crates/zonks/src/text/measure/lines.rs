//! The lines of a measured HTML label box, for drawing it as SVG text, and
//! the lines of text a family sets in a fixed box.
use super::html::{
    HtmlBlock, HtmlLayout, PaintedRun, TAB, Tabs, TextStyle, WhiteSpace, html_blocks_box, line_box, positions, script_offset, style_font, wrap,
};
use crate::output::svg_text::{Align, BlockFill, Paint, TextLabel, TextLine, TextRun};
use crate::text::fonts::{Font, FontBook};
use anyhow::{Result, ensure};

/// The lines of simple inline HTML (text, `b`/`strong`, `i`/`em`, `br`,
/// attribute-free `span`s), as a family's fixed-box text holds it (already
/// sanitized). Anything else fails.
pub(crate) fn inline_html_lines(html: &str) -> Result<Vec<Vec<(String, TextStyle)>>> {
    use crate::text::html_tree::{Kind, Tree};
    fn walk(tree: &Tree, id: usize, style: TextStyle, lines: &mut Vec<Vec<(String, TextStyle)>>, depth: usize) -> Result<()> {
        if depth > 32 {
            return Err(crate::diagnostics::input_limit("label measurement", "label nesting is too deep"));
        }
        for &child in &tree.nodes[id].children {
            match &tree.nodes[child].kind {
                Kind::Text(text) => lines.last_mut().expect("a line").push((text.clone(), style)),
                // Attributes are ignored; unknown elements are their
                // children as text.
                Kind::Element(e) => {
                    let inner = match e.name.as_str() {
                        "br" => {
                            lines.push(vec![]);
                            continue;
                        }
                        "b" | "strong" => TextStyle {
                            weight: crate::text::fonts::bolder(style.weight),
                            ..style
                        },
                        "i" | "em" => TextStyle { italic: true, ..style },
                        _ => style,
                    };
                    walk(tree, child, inner, lines, depth + 1)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
    let tree = Tree::parse_fragment(html, "span");
    let mut lines = vec![vec![]];
    walk(&tree, tree.fragment_root(), TextStyle::default(), &mut lines, 0)?;
    Ok(lines)
}

/// Text a family sets in a fixed box (centred both ways, `white-space:
/// normal`, `line-height: normal`): each line's white space collapsed,
/// wrapped to the box width at the line-break opportunities.
pub(crate) fn boxed_label(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    family: &str,
    lines: &[Vec<(String, TextStyle)>],
    size: (f64, f64),
) -> Result<TextLabel> {
    clamped_boxed_label(book, fonts, family, lines, size, usize::MAX)
}

/// [`boxed_label`] under `-webkit-line-clamp: clamp`: the lines after the
/// `clamp`th go, which then ends in an ellipsis, its last characters
/// dropped until both fit the width.
pub(crate) fn clamped_boxed_label(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    family: &str,
    lines: &[Vec<(String, TextStyle)>],
    (width, height): (f64, f64),
    clamp: usize,
) -> Result<TextLabel> {
    let regular = fonts(TextStyle::default())?;
    let (ascent, descent) = super::ascent_descent(book, regular)?;
    let line_box = super::normal_line_spacing(book, regular)?;
    let mut laid: Vec<Vec<PaintedRun>> = vec![];
    for line in lines {
        let collapsed: Vec<PaintedRun> = collapse(line).into_iter().map(|(t, s)| (t, s, Paint::default())).collect();
        if collapsed.is_empty() {
            laid.push(collapsed);
            continue;
        }
        laid.extend(wrap(book, fonts, &collapsed, width, WhiteSpace::Normal)?.0);
    }
    // The empty line after a final `<br>` (or of empty content) takes no
    // line box.
    if laid.last().is_some_and(Vec::is_empty) {
        laid.pop();
    }
    if laid.len() > clamp {
        laid.truncate(clamp);
        if let Some(last) = laid.last_mut() {
            ellipsize(book, fonts, last, width)?;
        }
    }
    let top = (height - laid.len() as f64 * line_box) / 2.0;
    let mut out = vec![];
    for (i, runs) in laid.iter().enumerate() {
        // Blink: the rounded ascent plus the half-leading floored.
        let baseline = top + i as f64 * line_box + ((line_box - (ascent.round() + descent.round())) / 2.0).floor() + ascent.round();
        out.push(text_line(book, fonts, runs, baseline)?);
    }
    Ok(TextLabel {
        family: book.drawn_family(family, regular.weight, regular.italic)?,
        size: regular.size,
        weight: regular.weight,
        italic: regular.italic,
        width,
        height,
        ascent,
        descent,
        align: Align::Center,
        inset: 0.0,
        lines: out,
        fills: vec![],
        marks: vec![],
    })
}

/// A clamped line's ellipsis: `…` after the line's text, whose last
/// characters go until the line fits `width`.
fn ellipsize(book: &FontBook, fonts: &dyn Fn(TextStyle) -> Result<Font>, line: &mut Vec<PaintedRun>, width: f64) -> Result<()> {
    loop {
        let mut with = line.clone();
        match with.last_mut() {
            Some(run) => run.0.push('…'),
            None => with.push(("…".into(), TextStyle::default(), Paint::default())),
        }
        let borrowed: Vec<(&str, TextStyle)> = with.iter().map(|(t, s, _)| (t.as_str(), *s)).collect();
        let fits = *positions(book, fonts, &borrowed)?.last().unwrap_or(&0.0) <= width;
        if fits || line.is_empty() {
            *line = with;
            return Ok(());
        }
        let run = line.last_mut().expect("a run");
        run.0.pop();
        if run.0.is_empty() {
            line.pop();
        }
    }
}

/// `white-space: normal` on one line: white space runs collapse to one
/// space across runs; the line's leading and trailing spaces go.
fn collapse(line: &[(String, TextStyle)]) -> Vec<(String, TextStyle)> {
    let mut out: Vec<(String, TextStyle)> = vec![];
    let mut after_space = true;
    for (text, style) in line {
        let mut run = String::new();
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                if !after_space {
                    run.push(' ');
                    after_space = true;
                }
            } else {
                run.push(c);
                after_space = false;
            }
        }
        out.push((run, *style));
    }
    if let Some(last) = out.iter_mut().rev().find(|(t, _)| !t.is_empty())
        && last.0.ends_with(' ')
    {
        last.0.pop();
    }
    out.retain(|(t, _)| !t.is_empty());
    out
}

/// One laid-out line at `baseline`: its runs, each placed (`x`, `width`)
/// when a run has a background to fill, or the line holds an image or a
/// tab. A tab (kept by `white-space: break-spaces`) advances to its tab
/// stop and is a run of its own, which the drawing skips (`svg_text`
/// places the run after it).
pub(super) fn text_line(book: &FontBook, fonts: &dyn Fn(TextStyle) -> Result<Font>, runs: &[PaintedRun], baseline: f64) -> Result<TextLine> {
    // One shaping pass over the line; each run's place is read off it.
    let borrowed: Vec<(&str, TextStyle)> = runs.iter().map(|(t, s, _)| (t.as_str(), *s)).collect();
    let tabbed = runs.iter().any(|(t, _, _)| t.contains(TAB));
    let mut pos = positions(book, fonts, &borrowed)?;
    if tabbed {
        pos = Tabs::new(book, fonts, &borrowed)?.stopped(&pos);
    }
    let width = *pos.last().unwrap_or(&0.0);
    let backgrounds = tabbed || runs.iter().any(|(_, s, p)| p.background.is_some() || s.object.is_some());
    let mut out = vec![];
    let mut at = 0;
    let regular = fonts(TextStyle::default())?;
    for (text, style, paint) in runs {
        let font = style_font(fonts, *style)?;
        let rise = script_offset(book, regular, style.script)?;
        for piece in tab_pieces(text) {
            let end = at + piece.chars().count();
            let (x, w) = if backgrounds { (pos[at], pos[end] - pos[at]) } else { (0.0, 0.0) };
            at = end;
            out.push(TextRun {
                text: piece.to_owned(),
                weight: font.weight,
                italic: font.italic,
                mono: style.mono,
                paint: paint.clone(),
                x,
                width: w,
                size: (!style.script.is_baseline()).then_some(font.size),
                rise,
            });
        }
    }
    Ok(TextLine { baseline, width, runs: out })
}

/// `text` split into its runs of tabs and the text between them (the
/// whole text when it has no tab, even when empty).
fn tab_pieces(text: &str) -> Vec<&str> {
    if !text.contains(TAB) {
        return vec![text];
    }
    let mut out = vec![];
    let mut start = 0;
    let mut tabs = false;
    for (k, c) in text.char_indices() {
        if (c == TAB) != tabs {
            if k > start {
                out.push(&text[start..k]);
            }
            start = k;
            tabs = c == TAB;
        }
    }
    out.push(&text[start..]);
    out
}

/// The text of a measured HTML label box (`measured`, its `lines` and
/// `fills` laid out with `fonts`), centred, in `family`.
pub(crate) fn html_text_label(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    (lines, fills): HtmlText,
    measured: (f64, f64, HtmlLayout),
    family: &str,
) -> Result<TextLabel> {
    let regular = fonts(TextStyle::default())?;
    let (ascent, descent) = super::ascent_descent(book, regular)?;
    Ok(TextLabel {
        family: book.drawn_family(family, regular.weight, regular.italic)?,
        size: regular.size,
        weight: regular.weight,
        italic: regular.italic,
        width: measured.0,
        height: measured.1,
        ascent,
        descent,
        align: Align::Center,
        inset: 0.0,
        lines,
        fills,
        marks: vec![],
    })
}

/// An HTML label's text lines and paragraph backgrounds.
pub(crate) type HtmlText = (Vec<TextLine>, Vec<BlockFill>);

/// The box of an HTML label of `blocks` (`html_blocks_box` for `max_width`,
/// `min_width` and `white_space`) and its lines: each line's runs, width and baseline from
/// the box top (the line box's half-leading above the regular face's
/// ascent), and the paragraph backgrounds.
pub(crate) fn html_blocks_text(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    blocks: &[HtmlBlock],
    max_width: f64,
    min_width: f64,
    white_space: WhiteSpace,
) -> Result<((f64, f64, HtmlLayout), HtmlText)> {
    let (measured, per_block) = html_blocks_box(book, fonts, blocks, max_width, min_width, white_space)?;
    // Text in zero-height line boxes is still drawn (only empty content
    // has no lines).
    let (_, height, _) = measured;
    let regular = fonts(TextStyle::default())?;
    let size = regular.size;
    let (ascent, descent) = super::ascent_descent(book, regular)?;
    let (mut y, mut group) = (0.0, 0.0f64);
    let mut lines = vec![];
    let mut fills = vec![];
    for (block, block_lines) in blocks.iter().zip(per_block) {
        group = group.max(block.margin_top);
        if block_lines.is_empty() && block.padding == 0.0 {
            group = group.max(block.margin_bottom);
            continue;
        }
        y += group;
        let strut = block.line_box(size);
        let top = y;
        y += block.padding;
        for runs in block_lines {
            let (height, up) = line_box(book, fonts, block, &runs)?;
            let baseline = y + up + (strut - (ascent + descent)) / 2.0 + ascent;
            lines.push(text_line(book, fonts, &runs, baseline)?);
            y += height;
        }
        y += block.padding;
        if let Some(color) = &block.paint.background {
            fills.push(BlockFill {
                y: top,
                height: y - top,
                color: color.clone(),
            });
        }
        group = block.margin_bottom;
    }
    ensure!(
        (y + group - height).abs() < 0.01,
        "the label's text layout ({}) does not reproduce its measured height ({height})",
        y + group
    );
    Ok((measured, (lines, fills)))
}

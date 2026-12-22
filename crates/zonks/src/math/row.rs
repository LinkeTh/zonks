//! Math labels as Mermaid's `renderKatexSanitized` writes them: each
//! `$$…$$` formula rendered with KaTeX as MathML, the text between them
//! kept, the line a flex row (`align-items: center`, `white-space: nowrap`).
use crate::output::svg_text::{Formula, Image, ImageSource, Paint, TextLabel};
use crate::text::fonts::{Font, FontBook};
use crate::text::measure::{
    HtmlBlock, HtmlLayout, HtmlLine, LineHeight, OBJECT, ObjectSize, TextStyle, WhiteSpace, ascent_descent, html_blocks_text, html_text_label,
};
use anyhow::Result;
use std::fmt::Write;

/// The most formulas a label typesets (Mermaid 13's `MAX_BOXES`); the
/// rest are drawn as written (its `INLINE_LIMIT`).
pub(crate) const MAX_FORMULAS: usize = 32;

/// A typeset formula: its box and its drawing.
pub(crate) struct Drawing {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) formula: Formula,
}

/// `tex` typeset at `size` px, or `None` with a warning where it does not
/// typeset (TeX that does not parse, a construct the math layout lacks):
/// Mermaid 13 draws such a formula as written (`MATH_ERROR`), where 12
/// failed the render. A limit of the input still fails it.
pub(crate) fn drawing(tex: &str, fonts: &super::metrics::MathFonts<'_>, size: f64) -> Result<Option<Drawing>> {
    match super::layout::draw(tex, fonts, size) {
        Ok(drawing) => Ok(Some(Drawing {
            width: drawing.width,
            height: drawing.height,
            formula: Formula {
                tex: tex.split_whitespace().collect::<Vec<_>>().join(" "),
                marks: drawing.marks,
            },
        })),
        Err(e) if crate::diagnostics::describe(&e).limit.is_some() => Err(e),
        Err(e) => {
            crate::engine::warn(
                crate::engine::WarningKind::UnrenderedMath,
                format!("`$${tex}$$` is not drawn as math ({e:#}); it is shown as written"),
            );
            Ok(None)
        }
    }
}

/// `katexRegex`'s matches in `text`: the text around and between the
/// `$$…$$` pairs (the shortest; an unpaired `$$` stays text) and the
/// formulas, or `None` without a pair.
pub(crate) fn split(text: &str) -> Option<(Vec<&str>, Vec<&str>)> {
    let mut prose = vec![];
    let mut formulas = vec![];
    let mut rest = text;
    while let Some((before, tail)) = rest.split_once("$$")
        && let Some((tex, after)) = tail.split_once("$$")
    {
        prose.push(before);
        formulas.push(tex);
        rest = after;
    }
    prose.push(rest);
    (!formulas.is_empty()).then_some((prose, formulas))
}

/// Whether [`label`] lays `text` out as it is: it has a `$$…$$` pair, and
/// its text holds no markup, entity or lone `$$`.
pub(crate) fn supported(text: &str) -> bool {
    split(text).is_some_and(|(prose, _)| !prose.iter().any(|p| p.contains(['<', '&']) || p.contains("$$")))
}

/// `text` with each run of ASCII white space one space, at its ends too.
fn collapsed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c.is_ascii_whitespace() {
            true if out.ends_with(' ') => {}
            true => out.push(' '),
            false => out.push(c),
        }
    }
    out
}

/// The label of `formulas` and the text around and between them (`prose`,
/// [`split`]'s parts as the characters they stand for: no markup and no
/// character references) in `family` (`fonts`, its default style the
/// label's font): a formula
/// alone centred in a box widened to `min_width`, otherwise one row of the
/// text items (white space collapsed, kept beside a formula and trimmed at
/// the row's ends, as Mermaid 13 draws them) with each formula an inline
/// box, its middle on the text line's (lines `line_height` high).
pub(crate) fn label(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    family: &str,
    (prose, formulas): (&[impl AsRef<str>], &[impl AsRef<str>]),
    base: TextStyle,
    line_height: LineHeight,
    min_width: f64,
) -> Result<(HtmlLayout, TextLabel)> {
    let font = fonts(TextStyle::default())?;
    let size = font.size;
    let math_fonts = super::metrics::MathFonts::new(book)?;
    // A formula that does not typeset stays text as written, `$$` and all
    // (Mermaid 13's `MATH_ERROR`); the text around it joins it.
    let mut items: Vec<(String, Option<Drawing>)> = vec![(prose[0].as_ref().to_owned(), None)];
    for (i, (tex, after)) in formulas.iter().zip(&prose[1..]).enumerate() {
        let (tex, after) = (tex.as_ref(), after.as_ref());
        let drawn = if i < MAX_FORMULAS {
            drawing(tex, &math_fonts, size)?
        } else {
            crate::engine::warn(
                crate::engine::WarningKind::UnrenderedMath,
                format!("a label has more than {MAX_FORMULAS} formulas; the rest are shown as written"),
            );
            None
        };
        match drawn {
            Some(drawing) => items.push((String::new(), Some(drawing))),
            None => write!(items.last_mut().expect("an item").0, "$${tex}$$")?,
        }
        match items.last_mut() {
            Some((text, None)) => text.push_str(after),
            _ => items.push((after.to_owned(), None)),
        }
    }
    let (prose, drawings): (Vec<String>, Vec<Drawing>) = {
        let mut prose = vec![];
        let mut drawings = vec![];
        for (text, drawing) in items {
            match drawing {
                Some(drawing) => drawings.push(drawing),
                None => prose.push(collapsed(&text)),
            }
        }
        if let Some(first) = prose.first_mut() {
            first.drain(..first.len() - first.trim_start_matches(' ').len());
        }
        if let Some(last) = prose.last_mut() {
            last.truncate(last.trim_end_matches(' ').len());
        }
        (prose, drawings)
    };
    if let [drawing] = drawings.as_slice()
        && prose.iter().all(String::is_empty)
    {
        let width = drawing.width.max(min_width);
        let dx = (width - drawing.width) / 2.0;
        let label = TextLabel {
            size,
            width,
            height: drawing.height,
            marks: vec![drawing.formula.translated(dx, 0.0)],
            ..TextLabel::empty()
        };
        let layout = if drawing.width < min_width {
            HtmlLayout::MinWidth
        } else {
            HtmlLayout::Natural
        };
        return Ok((layout, label));
    }
    let (ascent, descent) = ascent_descent(book, font)?;
    let style = TextStyle {
        weight: base.weight,
        italic: base.italic,
        mono: base.mono,
        ..TextStyle::default()
    };
    let mut line = HtmlLine {
        runs: vec![],
        paints: vec![],
        preserved: None,
    };
    let mut push = |run: String, object: Option<ObjectSize>, paint: Paint| {
        if !run.is_empty() {
            line.runs.push((run, TextStyle { object, ..style }));
            line.paints.push(paint);
        }
    };
    for (text, drawing) in prose.into_iter().zip(drawings.into_iter().map(Some).chain([None])) {
        push(text, None, Paint::default());
        let Some(drawing) = drawing else { break };
        // `align-items: center`: the formula's middle on the text line's.
        let drop = (drawing.height + descent - ascent) / 2.0;
        let object = ObjectSize {
            width: drawing.width,
            height: drawing.height,
            drop,
        };
        let image = Image {
            source: ImageSource::Formula(drawing.formula),
            width: drawing.width,
            height: drawing.height,
            drop,
        };
        let paint = Paint {
            image: Some(image),
            ..Paint::default()
        };
        push(OBJECT.to_string(), Some(object), paint);
    }
    let block = HtmlBlock {
        lines: vec![line],
        line_height,
        margin_top: 0.0,
        margin_bottom: 0.0,
        padding: 0.0,
        paint: Paint::default(),
    };
    // `white-space: nowrap`: the row never wraps.
    let (measured, lines) = html_blocks_text(book, fonts, &[block], f64::INFINITY, min_width, WhiteSpace::Normal)?;
    let label = html_text_label(book, fonts, lines, measured, family)?;
    Ok((measured.2, label))
}

//! Math labels as Mermaid's `renderKatexSanitized` writes them: each
//! `$$…$$` formula rendered with KaTeX as MathML, the text between them
//! kept, the line a flex row (`align-items: center`, `white-space: nowrap`).
use crate::output::svg_text::{Image, ImageSource, Paint, TextLabel};
use crate::text::fonts::{Font, FontBook};
use crate::text::measure::{
    HtmlBlock, HtmlLayout, HtmlLine, LineHeight, OBJECT, ObjectSize, TextStyle, WhiteSpace, ascent_descent, html_blocks_text, html_text_label,
};
use anyhow::{Result, ensure};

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

/// Whether [`label`] lays `text` out: it has a `$$…$$` pair, and its text
/// holds no markup, entity or lone `$$`.
pub(crate) fn supported(text: &str) -> bool {
    split(text).is_some_and(|(prose, _)| !prose.iter().any(|p| p.contains(['<', '&']) || p.contains("$$")))
}

/// The label of `text`'s formulas and text in `family` (`fonts`, its
/// default style the label's font), `None` without a `$$…$$` pair in it
/// (`hasKatex`; a lone `$$` is text): a formula
/// alone centred in a box widened to `min_width`, otherwise one row of the
/// text items (trimmed: the flex row drops the white space between items)
/// with each formula an inline box, its middle on the text line's (lines
/// `line_height` high).
pub(crate) fn label(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    family: &str,
    text: &str,
    base: TextStyle,
    line_height: LineHeight,
    min_width: f64,
) -> Result<Option<(HtmlLayout, TextLabel)>> {
    let Some((prose, formulas)) = split(text) else {
        return Ok(None);
    };
    let font = fonts(TextStyle::default())?;
    let size = font.size;
    let math_fonts = super::metrics::MathFonts::new(book)?;
    let drawings = formulas
        .iter()
        .map(|tex| super::layout::draw(tex, &math_fonts, size))
        .collect::<Result<Vec<_>>>()?;
    let prose: Vec<String> = prose.iter().map(|s| s.split_ascii_whitespace().collect::<Vec<_>>().join(" ")).collect();
    if let [drawing] = drawings.as_slice()
        && prose.iter().all(String::is_empty)
    {
        let width = drawing.width.max(min_width);
        let dx = (width - drawing.width) / 2.0;
        let label = TextLabel {
            size,
            width,
            height: drawing.height,
            marks: drawing.marks.iter().map(|m| m.translated(dx, 0.0)).collect(),
            ..TextLabel::empty()
        };
        let layout = if drawing.width < min_width {
            HtmlLayout::MinWidth
        } else {
            HtmlLayout::Natural
        };
        return Ok(Some((layout, label)));
    }
    ensure!(supported(text), "HTML markup or a lone `$$` beside math in labels is not implemented");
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
            source: ImageSource::Formula(drawing.marks),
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
    Ok(Some((measured.2, label)))
}

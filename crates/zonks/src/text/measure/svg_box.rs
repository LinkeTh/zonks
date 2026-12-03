//! SVG `<text>` boxes: `white-space` collapsing and the logical box of a
//! line (its advance horizontally, the fonts' ascent and descent
//! vertically).
use super::metrics::ascent_descent;
use super::shaping::advance;
use crate::text::fonts::{Font, FontBook};
use anyhow::Result;

/// SVG text's `white-space: normal` over a `<text>`'s runs: spaces, tabs
/// and line breaks collapse to one space across run boundaries, and the
/// line's leading and trailing spaces go; runs left empty disappear. Each
/// remaining run comes with its index in `runs`.
pub(crate) fn svg_collapse(runs: &[String]) -> Result<Vec<(usize, String)>> {
    let collapsible = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r');
    let mut out = vec![];
    // Whether the text so far ends in a space (true at the line start).
    let mut space = true;
    for run in runs {
        let mut kept = String::new();
        for c in run.chars() {
            if collapsible(c) {
                if !space {
                    kept.push(' ');
                }
                space = true;
            } else {
                kept.push(c);
                space = false;
            }
        }
        out.push(kept);
    }
    // The line's trailing space.
    if let Some(last) = out.iter_mut().rev().find(|r| !r.is_empty())
        && last.ends_with(' ')
    {
        last.pop();
    }
    Ok(out.into_iter().enumerate().filter(|(_, r)| !r.is_empty()).collect())
}

/// The logical box of one SVG text line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SvgBox {
    /// The box's x for `text-anchor: middle` at x = 0.
    pub(crate) x: f64,
    /// The box's x for the default `text-anchor: start` at x = 0.
    pub(crate) start_x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// The advance of styled runs: consecutive runs in one font are shaped as
/// one text (kerning continues across them).
pub(crate) fn runs_advance(book: &FontBook, runs: &[(Font, &str)]) -> Result<f64> {
    let mut width = 0.0;
    let mut i = 0;
    while i < runs.len() {
        let font = runs[i].0;
        let mut text = String::new();
        while i < runs.len() && runs[i].0 == font {
            text.push_str(runs[i].1);
            i += 1;
        }
        width += advance(book, font, &text)?;
    }
    Ok(width)
}

/// The box of a one-line SVG text at `x = 0` whose baseline is `baseline`,
/// holding one `<tspan>` per run, each in its own font, after white-space
/// collapsing: horizontally the runs' advance, vertically the largest
/// ascent and descent of their fonts around the baseline. Empty text has
/// an empty box.
pub(crate) fn svg_text_box_at(book: &FontBook, runs: &[(Font, String)], baseline: f64) -> Result<SvgBox> {
    let texts: Vec<String> = runs.iter().map(|(_, r)| r.clone()).collect();
    let collapsed: Vec<(Font, String)> = svg_collapse(&texts)?.into_iter().map(|(i, r)| (runs[i].0, r)).collect();
    text_box(book, &collapsed, baseline)
}

/// [`svg_text_box_at`] under `white-space: pre`: spaces kept as they are.
fn svg_text_box_pre(book: &FontBook, runs: &[(Font, String)], baseline: f64) -> Result<SvgBox> {
    let kept: Vec<(Font, String)> = runs.iter().filter(|(_, r)| !r.is_empty()).cloned().collect();
    text_box(book, &kept, baseline)
}

fn text_box(book: &FontBook, runs: &[(Font, String)], baseline: f64) -> Result<SvgBox> {
    if runs.is_empty() {
        return Ok(SvgBox::default());
    }
    let (mut ascent, mut descent) = (0.0_f64, 0.0_f64);
    for (font, _) in runs {
        let (a, d) = ascent_descent(book, *font)?;
        (ascent, descent) = (ascent.max(a), descent.max(d));
    }
    let borrowed: Vec<(Font, &str)> = runs.iter().map(|(f, t)| (*f, t.as_str())).collect();
    let width = runs_advance(book, &borrowed)?;
    Ok(SvgBox {
        x: -width / 2.0,
        start_x: 0.0,
        y: baseline - ascent,
        width,
        height: ascent + descent,
    })
}

/// One SVG text line's box relative to its position (`x`, `y`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LineEdges {
    /// The left edge for `text-anchor: start`.
    pub(crate) start_x: f64,
    /// The box width.
    pub(crate) width: f64,
    /// The logical advance (the anchors move the box by it).
    pub(crate) logical: f64,
    pub(crate) top: f64,
    pub(crate) bottom: f64,
}

impl LineEdges {
    /// The left edge for `anchor` (`start`, `middle` or `end`).
    pub(crate) fn left(&self, anchor: &str) -> f64 {
        match anchor {
            "middle" => self.start_x - self.logical / 2.0,
            "end" => self.start_x - self.logical,
            _ => self.start_x,
        }
    }

    /// The line's box with its text at `(x, y)` and `anchor`.
    pub(crate) fn bounds(&self, x: f64, y: f64, anchor: &str) -> crate::svg::Bounds {
        let (top, bottom) = (y + self.top, y + self.bottom);
        crate::svg::Bounds {
            x: x + self.left(anchor),
            y: top,
            w: self.width,
            h: bottom - top,
        }
    }
}

fn edges(b: SvgBox, shift: f64) -> LineEdges {
    LineEdges {
        start_x: b.start_x,
        width: b.width,
        logical: b.width,
        top: shift + b.y,
        bottom: shift + b.y + b.height,
    }
}

/// One line's [`LineEdges`] with its baseline `shift`ed below `y`
/// (`dominant-baseline`). `None` for an empty line.
pub(crate) fn svg_line_edges(book: &FontBook, font: Font, text: &str, shift: f64) -> Result<Option<LineEdges>> {
    // Only XML white space collapses; other spaces have width.
    if text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
        return Ok(None);
    }
    let b = svg_text_box_at(book, &[(font, text.to_owned())], 0.0)?;
    Ok(Some(edges(b, shift)))
}

/// [`svg_line_edges`] under `white-space: pre` (every space kept).
pub(crate) fn svg_line_edges_pre(book: &FontBook, font: Font, text: &str, shift: f64) -> Result<Option<LineEdges>> {
    if text.is_empty() {
        return Ok(None);
    }
    let b = svg_text_box_pre(book, &[(font, text.to_owned())], 0.0)?;
    Ok(Some(edges(b, shift)))
}

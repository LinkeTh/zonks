//! Vertical font metrics from the face's tables, unrounded: the x-height,
//! the ascent and descent, `line-height: normal` and the
//! `dominant-baseline` shift.
use crate::text::fonts::{Font, FontBook};
use anyhow::{Context, Result};

/// `f` of the font's primary face, with its scale (pixels per font unit).
fn with_face<T>(book: &FontBook, font: Font, f: impl FnOnce(&ttf_parser::Face<'_>, f64) -> Result<T>) -> Result<T> {
    let face = &book.face(font.face).context("invalid font data")?.metrics;
    let scale = font.size / f64::from(face.units_per_em());
    f(face, scale)
}

/// The face's x-height (OS/2 `sxHeight`) at the font's size: the
/// `dominant-baseline: middle` shift is half of it.
pub(crate) fn x_height(book: &FontBook, font: Font) -> Result<f64> {
    with_face(book, font, |face, scale| {
        let x = face.x_height().context("font without an x-height")?;
        Ok(f64::from(x) * scale)
    })
}

/// The face's ascent and descent at the font's size (hhea ascender and
/// descender, as `ttf-parser` selects them).
pub(crate) fn ascent_descent(book: &FontBook, font: Font) -> Result<(f64, f64)> {
    with_face(book, font, |face, scale| {
        Ok((f64::from(face.ascender()) * scale, -f64::from(face.descender()) * scale))
    })
}

/// `line-height: normal` for `font`: ascent, descent and line gap.
pub(crate) fn normal_line_spacing(book: &FontBook, font: Font) -> Result<f64> {
    with_face(book, font, |face, scale| {
        Ok((f64::from(face.ascender()) - f64::from(face.descender()) + f64::from(face.line_gap())) * scale)
    })
}

/// How far a superscript's baseline lies above the text's (a subscript's:
/// negative, below it): the face's OS/2 offsets, or a third and a fifth of
/// an em without them.
pub(crate) fn script_rise(book: &FontBook, font: Font, sup: bool) -> Result<f64> {
    with_face(book, font, |face, scale| {
        let metrics = if sup { face.superscript_metrics() } else { face.subscript_metrics() };
        Ok(match (metrics, sup) {
            (Some(m), true) => f64::from(m.y_offset) * scale,
            (Some(m), false) => -f64::from(m.y_offset) * scale,
            (None, true) => font.size / 3.0,
            (None, false) => -font.size / 5.0,
        })
    })
}

/// The `dominant-baseline` shift: how far the alphabetic baseline lies
/// below the text's `y`.
pub(crate) fn dominant_baseline_shift(book: &FontBook, font: Font, baseline: &str) -> Result<f64> {
    let (ascent, descent) = ascent_descent(book, font)?;
    Ok(match baseline {
        "auto" | "baseline" | "alphabetic" => 0.0,
        "middle" => x_height(book, font)? / 2.0,
        "hanging" => ascent * 0.8,
        "central" => (ascent - descent) / 2.0,
        other => anyhow::bail!("dominant-baseline {other} is not implemented"),
    })
}

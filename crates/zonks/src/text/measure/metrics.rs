//! Vertical font metrics from the face's tables, unrounded: the x-height,
//! the ascent and descent, `line-height: normal` and the
//! `dominant-baseline` shift.
use crate::text::fonts::{Font, FontBook};
use anyhow::{Context, Result};
use read_fonts::{TableProvider, model::Font as FontFace, tables::os2::SelectionFlags};

/// `f` of the font's primary face, with its scale (pixels per font unit).
fn with_face<T>(book: &FontBook, font: Font, f: impl FnOnce(&FontFace, f64) -> Result<T>) -> Result<T> {
    let face = &book.face(font.face).context("invalid font data")?.font;
    let scale = font.size / f64::from(face.units_per_em());
    f(face, scale)
}

/// The face's x-height (OS/2 `sxHeight`) at the font's size: the
/// `dominant-baseline: middle` shift is half of it.
pub(crate) fn x_height(book: &FontBook, font: Font) -> Result<f64> {
    with_face(book, font, |face, scale| {
        let x = face.tables().os2().ok().and_then(|t| t.sx_height()).context("font without an x-height")?;
        Ok(f64::from(x) * scale)
    })
}

/// The horizontal line metrics in font units. Unless the OS/2 typographic
/// metrics are requested, each missing hhea extent falls back independently.
fn line_metrics(face: &FontFace) -> Result<(i32, i32, i32)> {
    let tables = face.tables();
    let hhea = tables.hhea()?;
    let ascent = i32::from(hhea.ascender().to_i16());
    let descent = i32::from(hhea.descender().to_i16());
    let gap = i32::from(hhea.line_gap().to_i16());
    let Ok(os2) = tables.os2() else { return Ok((ascent, descent, gap)) };
    let typo_ascent = i32::from(os2.s_typo_ascender());
    let typo_descent = i32::from(os2.s_typo_descender());
    let typo_gap = i32::from(os2.s_typo_line_gap());
    if os2.version() >= 4 && os2.fs_selection().contains(SelectionFlags::USE_TYPO_METRICS) {
        return Ok((typo_ascent, typo_descent, typo_gap));
    }
    if ascent != 0 && descent != 0 {
        return Ok((ascent, descent, gap));
    }
    let extent = |hhea, typo, win| {
        if hhea != 0 {
            hhea
        } else if typo != 0 {
            typo
        } else {
            win
        }
    };
    Ok((
        extent(ascent, typo_ascent, i32::from(os2.us_win_ascent())),
        extent(descent, typo_descent, -i32::from(os2.us_win_descent())),
        if typo_ascent != 0 || typo_descent != 0 { typo_gap } else { 0 },
    ))
}

/// The face's ascent and descent at the font's size.
pub(crate) fn ascent_descent(book: &FontBook, font: Font) -> Result<(f64, f64)> {
    with_face(book, font, |face, scale| {
        let (ascent, descent, _) = line_metrics(face)?;
        Ok((f64::from(ascent) * scale, -f64::from(descent) * scale))
    })
}

/// `line-height: normal` for `font`: ascent, descent and line gap, each
/// rounded to whole pixels as Blink's `SimpleFontData` does.
pub(crate) fn normal_line_spacing(book: &FontBook, font: Font) -> Result<f64> {
    with_face(book, font, |face, scale| {
        let (ascent, descent, gap) = line_metrics(face)?;
        Ok([ascent, -descent, gap].iter().map(|&v| (f64::from(v) * scale).round()).sum())
    })
}

/// How far a superscript's baseline lies above the text's (a subscript's:
/// negative, below it): the face's OS/2 offsets, or a third and a fifth of
/// an em without them.
pub(crate) fn script_rise(book: &FontBook, font: Font, sup: bool) -> Result<f64> {
    with_face(book, font, |face, scale| {
        Ok(match (face.tables().os2(), sup) {
            (Ok(t), true) => f64::from(t.y_superscript_y_offset()) * scale,
            (Ok(t), false) => -f64::from(t.y_subscript_y_offset()) * scale,
            (Err(_), true) => font.size / 3.0,
            (Err(_), false) => -font.size / 5.0,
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

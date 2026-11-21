//! Bounded MathML token metrics and glyph runs over the session's fonts.
//! Markup parsing is in the KaTeX and HTML adapters.
//!
//! Math text is set in the generic `serif` family (Liberation Serif in the
//! bundled set). A character its face lacks takes the supplied face that
//! covers it ([`FontBook::fallback_face`]); one no supplied face covers
//! fails explicitly, naming the character. Identifiers (`mi`) use the
//! Mathematical Alphanumeric italic letter when the serif face covers it,
//! else the letter in the italic face of the serif family, else the
//! Mathematical Alphanumeric letter of a supplied face that covers it.
use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
use fontdb::ID;
use formel::unicode_math::{Family, convert_character_to_family};
use rustybuzz::{Face, UnicodeBuffer};

pub(crate) struct MathFonts<'a> {
    book: &'a FontBook<'a>,
    /// The serif family's upright and italic faces.
    upright: ID,
    italic: Option<ID>,
}

/// Glyphs of one face at a horizontal offset (from the token's start).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GlyphRun {
    pub face: ID,
    pub x: f64,
    pub text: String,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Token {
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
    /// What draws it, at its size.
    pub runs: Vec<GlyphRun>,
}

impl<'a> MathFonts<'a> {
    pub fn new(book: &'a FontBook) -> Result<Self> {
        let upright = book
            .font("serif", 400, false, 16.0)
            .context("math labels need the serif family (Liberation Serif)")?
            .face;
        let italic = book.font("serif", 400, true, 16.0).ok().map(|f| f.face).filter(|&f| f != upright);
        let fonts = Self { book, upright, italic };
        fonts.with_face(upright, |face| {
            ensure!(
                face.tables().math.is_none(),
                "math primary-font MATH constants require a separate adapter"
            );
            Ok(())
        })?;
        Ok(fonts)
    }

    fn with_face<T>(&self, id: ID, f: impl FnOnce(&Face<'_>) -> Result<T>) -> Result<T> {
        let face = self.book.face(id).context("invalid font data")?;
        f(&face)
    }

    fn covers(&self, id: ID, ch: char) -> Result<bool> {
        self.with_face(id, |face| Ok(face.glyph_index(ch).is_some()))
    }

    /// The face that draws `ch`: the serif face, else the supplied face
    /// covering it.
    fn face(&self, ch: char) -> Result<ID> {
        if self.covers(self.upright, ch)? {
            return Ok(self.upright);
        }
        self.book.fallback_face(ch, 400, false)?.with_context(|| {
            format!(
                "no supplied font has the math glyph {ch:?} (U+{:04X}); supply a font that covers it (e.g. DejaVu Sans or Noto Sans Math)",
                ch as u32
            )
        })
    }

    /// The family, weight and style a face is drawn with.
    pub fn style(&self, id: ID) -> Result<(String, u16, bool)> {
        let info = self.book.database().face(id).context("unknown face")?;
        let family = info
            .families
            .first()
            .map(|(name, _)| name.clone())
            .context("a face without a family name")?;
        Ok((family, info.weight.0, info.style != fontdb::Style::Normal))
    }

    fn checked_size(size: f64) -> Result<f64> {
        ensure!(size.is_finite() && (1.0..=128.0).contains(&size), "bounded math font size required");
        Ok(size)
    }

    /// The shaped runs of `text` at `size` and their advance: contiguous
    /// runs per covering face (`faces` gives a char's face), the invisible
    /// operators skipped and the math spaces at their em fractions.
    fn shape(&self, text: &str, size: f64, faces: &dyn Fn(char) -> Result<ID>) -> Result<(Vec<GlyphRun>, f64)> {
        let mut width = 0.0;
        let mut runs = vec![];
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if matches!(chars[i], '\u{2061}'..='\u{2064}') {
                i += 1;
                continue;
            }
            if let Some(divisor) = math_space(chars[i]) {
                width += size / divisor;
                i += 1;
                continue;
            }
            let face = faces(chars[i])?;
            let start = i;
            i += 1;
            while i < chars.len() && !matches!(chars[i], '\u{2061}'..='\u{2064}') && math_space(chars[i]).is_none() && faces(chars[i])? == face {
                i += 1;
            }
            let run: String = chars[start..i].iter().collect();
            let advance = self.with_face(face, |f| {
                let mut buffer = UnicodeBuffer::new();
                buffer.push_str(&run);
                buffer.guess_segment_properties();
                let shaped = rustybuzz::shape(f, &[], buffer);
                let scale = size / f64::from(f.units_per_em());
                Ok(shaped.glyph_positions().iter().map(|p| f64::from(p.x_advance) * scale).sum::<f64>())
            })?;
            runs.push(GlyphRun { face, x: width, text: run });
            width += advance;
        }
        Ok((runs, width))
    }

    /// The primary face's x-height and rule thickness at `size`.
    pub fn constants(&self, size: f64) -> Result<(f64, f64)> {
        let size = Self::checked_size(size)?;
        self.with_face(self.upright, |face| {
            let scale = size / f64::from(face.units_per_em());
            Ok((
                f64::from(face.x_height().context("math x-height required")?) * scale,
                f64::from(face.underline_metrics().context("math underline metrics required")?.thickness) * scale,
            ))
        })
    }

    pub fn operator(&self, text: &str, size: f64) -> Result<Token> {
        ensure!(text.chars().count() == 1, "single scalar math operator required");
        let (ascent, descent) = self.ink(text, size)?;
        let (runs, width) = self.shape(text, Self::checked_size(size)?, &|c| self.face(c))?;
        Ok(Token {
            width,
            ascent,
            descent,
            runs,
        })
    }

    /// The ink extent above and below the baseline of the glyphs' outlines
    /// (bounding boxes). Positive lower bounds give a negative descent
    /// (e.g. '+').
    pub fn ink(&self, text: &str, size: f64) -> Result<(f64, f64)> {
        if text.len() > 4096 {
            return Err(crate::diagnostics::input_limit("math layout", "math token exceeds 4096 bytes"));
        }
        let size = Self::checked_size(size)?;
        let (mut ascent, mut descent) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for ch in text.chars() {
            if ch.is_whitespace() || matches!(ch, '\u{2061}'..='\u{2064}') {
                continue;
            }
            let id = self.face(ch)?;
            let bounds = self.with_face(id, |face| {
                let glyph = face.glyph_index(ch).context("missing math ink glyph")?;
                Ok(face.glyph_bounding_box(glyph).map(|b| {
                    let scale = size / f64::from(face.units_per_em());
                    (f64::from(b.y_max) * scale, -f64::from(b.y_min) * scale)
                }))
            })?;
            if let Some((top, bottom)) = bounds {
                ascent = ascent.max(top);
                descent = descent.max(bottom);
            }
        }
        Ok(if ascent.is_finite() { (ascent, descent) } else { (0.0, 0.0) })
    }

    pub fn token(&self, tag: &str, text: &str, normal: bool, size: f64) -> Result<Token> {
        ensure!(matches!(tag, "mi" | "mn" | "mtext"), "math operator layout requires its own adapter");
        ensure!(
            !text.is_empty() && !text.chars().any(char::is_control),
            "nonempty math token without control characters required"
        );
        if text.len() > 4096 {
            return Err(crate::diagnostics::input_limit("math layout", "math token exceeds 4096 bytes"));
        }
        let size = Self::checked_size(size)?;
        let (ascent, descent) = self.ink(text, size)?;
        let single = (tag == "mi" && !normal && text.chars().count() == 1)
            .then(|| text.chars().next())
            .flatten();
        let (runs, width) = match single {
            Some(c) => {
                let italic = convert_character_to_family(c, Family::Italics);
                match self.italic {
                    _ if self.covers(self.upright, italic)? => self.shape(&italic.to_string(), size, &|c| self.face(c))?,
                    Some(face) if self.covers(face, c)? => self.shape(text, size, &|_| Ok(face))?,
                    _ if self.book.fallback_face(italic, 400, false)?.is_some() => self.shape(&italic.to_string(), size, &|c| self.face(c))?,
                    _ => self.shape(text, size, &|c| self.face(c))?,
                }
            }
            None => self.shape(text, size, &|c| self.face(c))?,
        };
        Ok(Token {
            width,
            ascent,
            descent,
            runs,
        })
    }
}

/// The em fraction of a math space character.
fn math_space(c: char) -> Option<f64> {
    match c {
        '\u{2005}' => Some(4.0),
        '\u{2009}' => Some(5.0),
        '\u{200a}' => Some(16.0),
        _ => None,
    }
}

#[cfg(test)]
mod tests;

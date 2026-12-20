//! Bounded MathML token metrics and glyph runs over the session's fonts.
//! Markup parsing is in the KaTeX and HTML adapters.
//!
//! Math text is set in the generic `serif` family (Noto Serif in the
//! bundled set). A character its face lacks takes the supplied face that
//! covers it ([`FontBook::fallback_face`]: a dedicated fallback such as
//! Noto Sans Math before Noto Sans or Noto Sans Mono); one no supplied face covers
//! draws as the serif face's missing glyph, with a `missing-glyph` warning. Identifiers (`mi`) use the
//! Mathematical Alphanumeric italic letter when the serif face covers it,
//! else the letter in the italic face of the serif family, else the
//! Mathematical Alphanumeric letter of a supplied face that covers it.
use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
use fontdb::ID;
use formel::unicode_math::{Family, convert_character_to_family};
use harfrust::Buffer;
use read_fonts::{
    TableProvider,
    model::glyph::outline::{ControlBoundsSink, DrawMemory, DrawOptions},
};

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
            .context("math labels need the serif family (Noto Serif)")?
            .face;
        let italic = book.font("serif", 400, true, 16.0).ok().map(|f| f.face).filter(|&f| f != upright);
        let fonts = Self { book, upright, italic };
        ensure!(
            fonts.book.face(upright).context("invalid font data")?.font.tables().math().is_err(),
            "math primary-font MATH constants require a separate adapter"
        );
        Ok(fonts)
    }

    fn covers(&self, id: ID, ch: char) -> Result<bool> {
        Ok(self.book.face(id).context("invalid font data")?.glyph_index(ch).is_some())
    }

    /// The face that draws `ch`: the serif face, else the supplied face
    /// covering it.
    fn face(&self, ch: char) -> Result<ID> {
        if self.covers(self.upright, ch)? {
            return Ok(self.upright);
        }
        Ok(self.book.fallback_face(ch, 400, false)?.unwrap_or_else(|| {
            // The serif face's missing glyph, as text labels draw it.
            crate::engine::warn(
                crate::engine::WarningKind::MissingGlyph,
                format!(
                    "no supplied font has the math glyph {ch:?} (U+{:04X}); it is drawn as the missing glyph (a font that covers it: e.g. DejaVu Sans or Noto Sans Math)",
                    ch as u32
                ),
            );
            self.upright
        }))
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

    /// A positive size of at most 128 px. Scripts and nested fractions shrink
    /// by 0.71 per level without a minimum, as MathML Core's `font-size:
    /// math` (Chromium) does, so deep ones go below 1 px.
    fn checked_size(size: f64) -> Result<f64> {
        ensure!(size.is_finite() && size > 0.0 && size <= 128.0, "bounded math font size required");
        Ok(size)
    }

    /// The shaped runs of `text` at `size` and their advance: contiguous
    /// runs per covering face (`faces` gives a char's face), the invisible
    /// operators skipped and the math spaces (U+2005, U+2009, U+200A) as
    /// advances without a run: the glyph's when the face drawing a plain
    /// space has it, else the em fraction HarfBuzz synthesizes (Chromium
    /// takes no other face for them).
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
                let face = faces(' ')?;
                width += if self.covers(face, chars[i])? {
                    self.advance(face, &chars[i].to_string(), size)?
                } else {
                    size / divisor
                };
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
            let advance = self.advance(face, &run, size)?;
            runs.push(GlyphRun { face, x: width, text: run });
            width += advance;
        }
        Ok((runs, width))
    }

    /// The shaped advance of `text` in one face at `size`.
    fn advance(&self, face: ID, text: &str, size: f64) -> Result<f64> {
        let f = self.book.face(face).context("invalid font data")?;
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        f.shape(&mut buffer, None)?;
        let scale = size / f64::from(f.font.units_per_em());
        Ok(buffer.glyph_positions().iter().map(|p| f64::from(p.x_advance) * scale).sum())
    }

    /// The primary face's x-height and rule thickness at `size`.
    pub fn constants(&self, size: f64) -> Result<(f64, f64)> {
        let size = Self::checked_size(size)?;
        let font = &self.book.face(self.upright).context("invalid font data")?.font;
        let scale = size / f64::from(font.units_per_em());
        let tables = font.tables();
        let x_height = tables.os2().ok().and_then(|t| t.sx_height()).context("math x-height required")?;
        let thickness = tables.post().context("math underline metrics required")?.underline_thickness().to_i16();
        Ok((f64::from(x_height) * scale, f64::from(thickness) * scale))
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

    /// The outline bounds of `glyph` in face `id` at `size` (`[x_min,
    /// y_min, x_max, y_max]`, y up), `None` for a glyph without ink.
    fn bounds(&self, id: ID, glyph: harfrust::GlyphId, size: f64) -> Result<Option<[f64; 4]>> {
        let face = self.book.face(id).context("invalid font data")?;
        let mut bounds = ControlBoundsSink::new();
        if let Some(outline) = face.font.outline_glyphs().get(glyph)
            && outline.draw(&DrawOptions::default(), DrawMemory::Scratch, &mut bounds).is_ok()
            && let Some(b) = bounds.bounding_box()
        {
            let scale = size / f64::from(face.font.units_per_em());
            return Ok(Some([b.x_min, b.y_min, b.x_max, b.y_max].map(|v| f64::from(v.trunc()) * scale)));
        }
        Ok(None)
    }

    /// The ink extent above and below the baseline of the glyphs' outlines
    /// (bounding boxes). Positive lower bounds give a negative descent
    /// (e.g. '+').
    pub fn ink(&self, text: &str, size: f64) -> Result<(f64, f64)> {
        if text.len() > 4096 {
            return Err(crate::diagnostics::input_limit("math layout", "math token exceeds 4096 bytes"));
        }
        let size = Self::checked_size(size)?;
        let mut chars = vec![];
        for ch in text.chars() {
            if !ch.is_whitespace() && !matches!(ch, '\u{2061}'..='\u{2064}') {
                chars.push((self.face(ch)?, ch));
            }
        }
        self.chars_ink(chars, size)
    }

    /// The ink extent above and below the baseline of the glyphs `runs`
    /// draw, each character in its run's face (an italic identifier in
    /// the italic face).
    fn runs_ink(&self, runs: &[GlyphRun], size: f64) -> Result<(f64, f64)> {
        let chars = runs
            .iter()
            .flat_map(|run| run.text.chars().map(|ch| (run.face, ch)))
            .filter(|(_, ch)| !ch.is_whitespace() && !matches!(ch, '\u{2061}'..='\u{2064}'));
        self.chars_ink(chars, size)
    }

    /// The ink extent above and below the baseline of characters in faces.
    fn chars_ink(&self, chars: impl IntoIterator<Item = (ID, char)>, size: f64) -> Result<(f64, f64)> {
        let (mut ascent, mut descent) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (id, ch) in chars {
            let face = self.book.face(id).context("invalid font data")?;
            let glyph = face.glyph_index(ch).unwrap_or(harfrust::GlyphId::NOTDEF);
            if let Some([_, y_min, _, y_max]) = self.bounds(id, glyph, size)? {
                ascent = ascent.max(y_max);
                descent = descent.max(-y_min);
            }
        }
        Ok(if ascent.is_finite() { (ascent, descent) } else { (0.0, 0.0) })
    }

    /// The horizontal ink extent of `token`'s shaped glyphs at `size`, from
    /// the token's start (left and right edge); `None` without ink.
    pub fn ink_x(&self, token: &Token, size: f64) -> Result<Option<(f64, f64)>> {
        let size = Self::checked_size(size)?;
        let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
        for run in &token.runs {
            let f = self.book.face(run.face).context("invalid font data")?;
            let mut buffer = Buffer::new();
            buffer.push_str(&run.text);
            buffer.guess_segment_properties();
            f.shape(&mut buffer, None)?;
            let scale = size / f64::from(f.font.units_per_em());
            let mut pen = run.x;
            for (info, pos) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
                let x = pen + f64::from(pos.x_offset) * scale;
                if let Some([x_min, _, x_max, _]) = self.bounds(run.face, harfrust::GlyphId::new(info.glyph_id), size)? {
                    left = left.min(x + x_min);
                    right = right.max(x + x_max);
                }
                pen += f64::from(pos.x_advance) * scale;
            }
        }
        Ok((left < right).then_some((left, right)))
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
        // The upright letter's ink, as Chromium sizes the box (`fixtures/mathml-metrics.json`), and the ink of the
        // glyph that draws it: an italic letter can reach further (the italic f's descender).
        let (mut ascent, mut descent) = self.ink(text, size)?;
        if single.is_some() {
            let (drawn_ascent, drawn_descent) = self.runs_ink(&runs, size)?;
            (ascent, descent) = (ascent.max(drawn_ascent), descent.max(drawn_descent));
        }
        Ok(Token {
            width,
            ascent,
            descent,
            runs,
        })
    }
}

/// The em divisor of a math space, synthesized for a face without its
/// glyph.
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

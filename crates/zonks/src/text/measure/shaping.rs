//! Shaping (rustybuzz) of text into per-face runs with per-glyph font
//! fallback, and the advances built on it: a text's advance is the sum of
//! its shaped glyph advances in `f64`.
use crate::text::fonts::{Font, FontBook};
use anyhow::{Context, Result, ensure};
use std::borrow::Cow;
use std::sync::Arc;

/// One shaped glyph, in its face's font units.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyph {
    pub(crate) advance: i32,
    /// The byte offset of the glyph's cluster from its run's start.
    pub(crate) cluster: u32,
}

/// A run of text drawn in one face (`font_runs`).
#[derive(Clone, Debug)]
pub(crate) struct FontRun {
    /// The run's byte range in the text.
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) glyphs: Box<[Glyph]>,
    /// Font units per em of the face.
    pub(crate) units_per_em: u16,
    /// The face that draws it.
    pub(crate) face: fontdb::ID,
}

impl FontRun {
    /// A glyph's advance in pixels at `size`.
    pub(crate) fn advance(&self, glyph: &Glyph, size: f64) -> f64 {
        f64::from(glyph.advance) * size / f64::from(self.units_per_em)
    }
}

/// The clusters of `text` (offset `base`) shaped in `face`: the covered
/// byte ranges with their glyphs, and the ranges holding a missing glyph.
type Split = (Vec<FontRun>, Vec<std::ops::Range<usize>>);

/// A face for shaping: a variable face at the requested weight (the `wght`
/// axis follows `font-weight`).
fn shaping_face<'b>(book: &'b FontBook, face: fontdb::ID, weight: u16) -> Result<Cow<'b, rustybuzz::Face<'b>>> {
    let mut f = book.face(face).context("invalid font data")?;
    let wght = rustybuzz::ttf_parser::Tag::from_bytes(b"wght");
    if f.variation_axes().into_iter().any(|a| a.tag == wght) {
        f.to_mut().set_variations(&[rustybuzz::Variation {
            tag: wght,
            value: f32::from(weight),
        }]);
    }
    Ok(f)
}

fn shape_split(book: &FontBook, face: fontdb::ID, weight: u16, text: &str, base: usize) -> Result<Split> {
    let f = shaping_face(book, face, weight)?;
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    ensure!(
        buffer.direction() == rustybuzz::Direction::LeftToRight,
        "right-to-left text is not implemented"
    );
    // `rustybuzz::shape` with the face's kept plan for these properties
    // (the script it guessed, `None` where the public accessor says
    // unknown; no language is guessed).
    let script = Some(buffer.script()).filter(|s| *s != rustybuzz::script::UNKNOWN);
    let plan = book.shape_plan(face, &f, weight, buffer.direction(), script, buffer.language());
    let shaped = rustybuzz::shape_with_plan(&f, &plan, buffer);
    // Fallback retries a whole cluster when any of its glyphs is missing.
    // Gather neighboring clusters with the same coverage before allocating
    // the run's glyphs so their exact length is known.
    let infos = shaped.glyph_infos();
    let positions = shaped.glyph_positions();
    let mut clusters = infos
        .chunk_by(|a, b| a.cluster == b.cluster)
        .map(|cluster| (cluster.len(), cluster.iter().all(|g| g.glyph_id != 0)))
        .peekable();
    let (mut covered, mut missing) = (vec![], vec![]);
    let mut first = 0;
    while let Some((count, present)) = clusters.next() {
        let mut end = first + count;
        while let Some((count, _)) = clusters.next_if(|&(_, next_present)| next_present == present) {
            end += count;
        }
        let start_byte = infos[first].cluster;
        let end_byte = infos.get(end).map_or(text.len(), |g| g.cluster as usize);
        let range = base + start_byte as usize..base + end_byte;
        if present {
            let glyphs = infos[first..end]
                .iter()
                .zip(&positions[first..end])
                .map(|(info, pos)| Glyph {
                    advance: pos.x_advance,
                    cluster: info.cluster - start_byte,
                })
                .collect();
            covered.push(FontRun {
                range,
                glyphs,
                units_per_em: f.units_per_em() as u16,
                face,
            });
        } else {
            missing.push(range);
        }
        first = end;
    }
    Ok((covered, missing))
}

/// `text` split into runs per face: shaped in the primary face, clusters
/// with a missing glyph shaped again in the further faces of the CSS family
/// list, then per character in the supplied face that covers it
/// ([`FontBook::fallback_face`]): a missing stretch is shaped in its first
/// character's face up to the next character another face covers first
/// (combining marks, joiners, variation selectors, emoji modifiers, the
/// character after a joiner and a regional indicator's partner stay with
/// their base), so each character's face does not depend on its
/// neighbours. The replacement character
/// U+FFFD, and the characters the SVG output replaces by it (controls and
/// noncharacters), are measured as U+FFFD in the same order of faces, and
/// as the primary face's missing glyph when no face has one; any other
/// character no supplied face covers fails explicitly.
///
/// In a session the runs are memoized per font (all but its size) and text
/// (`cache`; the session's font set is fixed).
pub(crate) fn font_runs(book: &FontBook, font: Font, text: &str) -> Result<Arc<[FontRun]>> {
    // Charged before the cache, so a warm session charges as a fresh one.
    zonks_flow::meter::charge(text.len() as u64, zonks_flow::meter::Stage::TextShaping)?;
    let face = font.face_key();
    if let Some(caches) = book.caches()
        && let Some(runs) = caches.shaped(face, text)
    {
        return Ok(runs);
    }
    let runs: Arc<[FontRun]> = shape_runs(book, font, text)?.into();
    if let Some(caches) = book.caches() {
        let glyphs: usize = runs.iter().map(|r| r.glyphs.len()).sum();
        let bytes = std::mem::size_of::<crate::cache::RunKey>() + text.len() + std::mem::size_of_val(&*runs) + glyphs * std::mem::size_of::<Glyph>();
        caches.insert(&caches.runs, || (face, Cow::Owned(text.to_owned())), &runs, bytes);
    }
    Ok(runs)
}

/// [`font_runs`], shaped.
fn shape_runs(book: &FontBook, font: Font, text: &str) -> Result<Vec<FontRun>> {
    let mut runs = vec![];
    let mut pending: Vec<std::ops::Range<usize>> = std::iter::once(0..text.len()).collect();
    for face in std::iter::once(font.face).chain(font.list.iter().flatten().copied()) {
        let mut next = vec![];
        for range in pending {
            let (covered, missing) = shape_split(book, face, font.weight, &text[range.clone()], range.start)?;
            runs.extend(covered);
            next.extend(missing);
        }
        pending = next;
    }
    while let Some(range) = pending.pop() {
        let hint = text[range.clone()].chars().next().context("empty range")?;
        if replaced(hint) {
            let next = range.start + hint.len_utf8();
            let mut replacement = vec![];
            let faces = std::iter::once(Some(font.face))
                .chain(font.list.iter().copied())
                .chain(std::iter::once(book.fallback_face('\u{fffd}', font.weight, font.italic)?));
            for face in faces.flatten() {
                (replacement, _) = shape_split(book, face, font.weight, "\u{fffd}", 0)?;
                if !replacement.is_empty() {
                    break;
                }
            }
            if replacement.is_empty() {
                // The primary face's missing glyph itself.
                replacement = vec![missing_glyph(book, font.face, range.start..next)?];
            } else {
                for run in &mut replacement {
                    run.range = range.start..next;
                }
            }
            runs.extend(replacement);
            if next < range.end {
                pending.push(next..range.end);
            }
            continue;
        }
        let face = book
            .fallback_face(hint, font.weight, font.italic)?
            .with_context(|| format!("no supplied font has a glyph for {hint:?} (U+{:04X})", hint as u32))?;
        let end = stretch_end(book, font, text, range.clone(), face)?;
        let (covered, missing) = shape_split(book, face, font.weight, &text[range.start..end], range.start)?;
        ensure!(!covered.is_empty(), "no supplied font shapes {:?}", &text[range.start..end]);
        runs.extend(covered);
        pending.extend(missing);
        if end < range.end {
            pending.push(end..range.end);
        }
    }
    runs.sort_by_key(|r| r.range.start);
    Ok(runs)
}

/// The end of the stretch of `range` (missing in the font's own faces)
/// that `face`, the fallback face of its first character, draws: before the
/// first later cluster start whose fallback face differs, or a character
/// the output replaces.
fn stretch_end(book: &FontBook, font: Font, text: &str, range: std::ops::Range<usize>, face: fontdb::ID) -> Result<usize> {
    let mut previous: Option<char> = None;
    let mut indicators = 0;
    for (offset, c) in text[range.clone()].char_indices() {
        let starts = previous.is_some_and(|p| cluster_start(p, c, indicators));
        // Characters the output replaces are measured on their own.
        if replaced(c) || (starts && book.fallback_face(c, font.weight, font.italic)? != Some(face)) {
            return Ok(range.start + offset);
        }
        indicators = if is_regional_indicator(c) { indicators + 1 } else { 0 };
        previous = Some(c);
    }
    Ok(range.end)
}

fn is_regional_indicator(c: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&c)
}

/// Whether `c` after `previous` starts a new cluster for font fallback:
/// not a combining mark, joiner, variation selector or emoji modifier, not
/// the character after a joiner, not the second of a regional indicator
/// pair (`indicators`: the regional indicators just before `c`).
pub(crate) fn cluster_start(previous: char, c: char, indicators: usize) -> bool {
    use unicode_linebreak::{BreakClass, break_property};
    let continues = matches!(
        break_property(u32::from(c)),
        BreakClass::CombiningMark | BreakClass::ZeroWidthJoiner | BreakClass::EmojiModifier
    ) || break_property(u32::from(previous)) == BreakClass::ZeroWidthJoiner
        || (is_regional_indicator(c) && indicators % 2 == 1);
    !continues
}

/// Whether the output draws `c` as the replacement character U+FFFD.
fn replaced(c: char) -> bool {
    c == '\u{fffd}' || c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}')
}

/// A run of the face's missing glyph (glyph 0) over `range`.
fn missing_glyph(book: &FontBook, face: fontdb::ID, range: std::ops::Range<usize>) -> Result<FontRun> {
    let f = book.face(face).context("invalid font data")?;
    let advance = f.glyph_hor_advance(rustybuzz::ttf_parser::GlyphId(0)).unwrap_or(0);
    Ok(FontRun {
        glyphs: Box::new([Glyph {
            advance: i32::from(advance),
            cluster: 0,
        }]),
        range,
        units_per_em: f.units_per_em() as u16,
        face,
    })
}

/// The pen position at each character boundary of `text` (one shaping
/// pass): a boundary's position is the advance of the glyphs of the
/// clusters before it.
pub(super) fn char_positions(book: &FontBook, font: Font, text: &str) -> Result<Vec<f64>> {
    let mut glyphs: Vec<(usize, f64)> = vec![];
    for run in font_runs(book, font, text)?.iter() {
        for g in &run.glyphs {
            glyphs.push((run.range.start + g.cluster as usize, run.advance(g, font.size)));
        }
    }
    glyphs.sort_by_key(|g| g.0);
    let mut out = vec![0.0];
    let (mut x, mut next) = (0.0, 0);
    for (byte, c) in text.char_indices() {
        let end = byte + c.len_utf8();
        while next < glyphs.len() && glyphs[next].0 < end {
            x += glyphs[next].1;
            next += 1;
        }
        out.push(x);
    }
    Ok(out)
}

/// The advance width of `text` in `font`, with per-glyph font fallback.
/// Synthetic bold and obliques keep the advances.
pub(crate) fn advance(book: &FontBook, font: Font, text: &str) -> Result<f64> {
    if text.is_empty() {
        return Ok(0.0);
    }
    let mut width = 0.0;
    for run in font_runs(book, font, text)?.iter() {
        width += run.glyphs.iter().map(|g| run.advance(g, font.size)).sum::<f64>();
    }
    Ok(width)
}

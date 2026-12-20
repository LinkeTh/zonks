//! Shaping (HarfRust) of text into per-face runs with per-glyph font
//! fallback, and the advances built on it: a text's advance is the sum of
//! its shaped glyph advances in `f64`.
use crate::text::fonts::{Font, FontBook};
use anyhow::{Context, Result};
use read_fonts::TableProvider;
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

fn shape_split(book: &FontBook, face: fontdb::ID, weight: u16, text: &str, base: usize, rtl: bool) -> Result<Split> {
    shape_clusters(book, face, weight, text, base, rtl, false)
}

/// [`shape_split`], or with `whole` every cluster as covered, missing
/// glyphs included.
fn shape_clusters(book: &FontBook, face: fontdb::ID, weight: u16, text: &str, base: usize, rtl: bool, whole: bool) -> Result<Split> {
    let f = book.face(face).context("invalid font data")?;
    let mut buffer = harfrust::Buffer::new();
    buffer.push_str(text);
    buffer.set_direction(if rtl {
        harfrust::Direction::RightToLeft
    } else {
        harfrust::Direction::LeftToRight
    });
    buffer.guess_segment_properties();
    f.shape(&mut buffer, Some(weight))?;
    if rtl {
        // Back to logical order: the runs below read clusters ascending.
        buffer.reverse_clusters();
    }
    // Fallback retries a whole cluster when any of its glyphs is missing.
    // Gather neighboring clusters with the same coverage before allocating
    // the run's glyphs so their exact length is known.
    let infos = buffer.glyph_infos();
    let positions = buffer.glyph_positions();
    let mut clusters = infos
        .chunk_by(|a, b| a.cluster == b.cluster)
        .map(|cluster| (cluster.len(), whole || cluster.iter().all(|g| g.glyph_id != 0)))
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
                units_per_em: f.font.units_per_em(),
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
/// neighbours. A cluster that face cannot shape whole (a base with a mark
/// it lacks) is shaped in the first face that can ([`FontBook::fallback_faces`]
/// order: a keycap from the emoji face); without one, in the font's own
/// face covering its base (else the base's face), its missing characters
/// drawn as that face's missing glyph with a `missing-glyph` warning. The
/// replacement character
/// U+FFFD, and the characters the SVG output replaces by it (controls and
/// noncharacters), are measured as U+FFFD in the same order of faces, and
/// as the primary face's missing glyph when no face has one; any other
/// character no supplied face covers is the primary face's missing glyph,
/// with a `missing-glyph` warning.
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

/// [`font_runs`], shaped: each directional run of the text (UAX #9 at a
/// left-to-right paragraph level, as CSS `direction: ltr` and SVG text
/// resolve it) shaped on its own in its direction, in logical order. The
/// output keeps the logical order too; the viewer reorders each line.
fn shape_runs(book: &FontBook, font: Font, text: &str) -> Result<Vec<FontRun>> {
    let mut runs = vec![];
    for (range, rtl) in directional_runs(text) {
        shape_directional(book, font, text, range, rtl, &mut runs)?;
    }
    runs.sort_by_key(|r| r.range.start);
    Ok(runs)
}

/// The level runs of `text` in logical order, each with whether it is
/// right-to-left; one left-to-right run when nothing in it can raise a
/// level to odd.
pub(super) fn directional_runs(text: &str) -> Vec<(std::ops::Range<usize>, bool)> {
    use unicode_bidi::{BidiClass, ParagraphBidiInfo, bidi_class};
    // No character below U+0590 is right-to-left (the scan skips the lookup).
    if !text.chars().any(|c| {
        c >= '\u{590}'
            && matches!(
                bidi_class(c),
                BidiClass::R | BidiClass::AL | BidiClass::RLE | BidiClass::RLO | BidiClass::RLI
            )
    }) {
        return vec![(0..text.len(), false)];
    }
    let info = ParagraphBidiInfo::new(text, Some(unicode_bidi::Level::ltr()));
    let mut runs: Vec<(std::ops::Range<usize>, bool)> = vec![];
    let mut start = 0;
    for (i, _) in text.char_indices().skip(1) {
        if info.levels[i] != info.levels[start] {
            runs.push((start..i, info.levels[start].is_rtl()));
            start = i;
        }
    }
    runs.push((start..text.len(), info.levels[start].is_rtl()));
    runs
}

/// The runs of the `range` of `text` in one direction, with font fallback.
fn shape_directional(book: &FontBook, font: Font, text: &str, range: std::ops::Range<usize>, rtl: bool, runs: &mut Vec<FontRun>) -> Result<()> {
    let mut pending = vec![range];
    for face in std::iter::once(font.face).chain(font.list.iter().flatten().copied()) {
        let mut next = vec![];
        for range in pending {
            let (covered, missing) = shape_split(book, face, font.weight, &text[range.clone()], range.start, rtl)?;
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
                (replacement, _) = shape_split(book, face, font.weight, "\u{fffd}", 0, false)?;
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
        let Some(face) = book.fallback_face(hint, font.weight, font.italic)? else {
            // No supplied face covers it: the primary face's missing glyph.
            crate::engine::warn(
                crate::engine::WarningKind::MissingGlyph,
                format!(
                    "no supplied font has a glyph for {hint:?} (U+{:04X}); it is drawn as the missing glyph",
                    hint as u32
                ),
            );
            let next = range.start + hint.len_utf8();
            runs.push(missing_glyph(book, font.face, range.start..next)?);
            if next < range.end {
                pending.push(next..range.end);
            }
            continue;
        };
        let end = stretch_end(book, font, text, range.clone(), face)?;
        let (covered, missing) = shape_split(book, face, font.weight, &text[range.start..end], range.start, rtl)?;
        if covered.is_empty() {
            // The stretch starts with a cluster `face` cannot shape whole.
            let cluster = range.start..first_cluster_end(text, range.start..end);
            runs.extend(shape_cluster(book, font, text, cluster.clone(), face, rtl)?);
            if cluster.end < range.end {
                pending.push(cluster.end..range.end);
            }
            continue;
        }
        runs.extend(covered);
        pending.extend(missing);
        if end < range.end {
            pending.push(end..range.end);
        }
    }
    Ok(())
}

/// The end of the first cluster of `range` (as font fallback groups
/// characters, [`cluster_start`]).
fn first_cluster_end(text: &str, range: std::ops::Range<usize>) -> usize {
    let mut previous: Option<char> = None;
    let mut indicators = 0;
    for (offset, c) in text[range.clone()].char_indices() {
        if previous.is_some_and(|p| cluster_start(p, c, indicators)) {
            return range.start + offset;
        }
        indicators = if is_regional_indicator(c) { indicators + 1 } else { 0 };
        previous = Some(c);
    }
    range.end
}

/// The runs of one cluster that `face`, its base's fallback face, cannot
/// shape whole (see [`font_runs`]).
fn shape_cluster(book: &FontBook, font: Font, text: &str, cluster: std::ops::Range<usize>, face: fontdb::ID, rtl: bool) -> Result<Vec<FontRun>> {
    let slice = &text[cluster.clone()];
    let base = slice.chars().next().context("empty cluster")?;
    for other in book.fallback_faces(base, font.weight, font.italic)? {
        if other == face {
            continue;
        }
        let (covered, missing) = shape_split(book, other, font.weight, slice, cluster.start, rtl)?;
        if missing.is_empty() && !covered.is_empty() {
            return Ok(covered);
        }
    }
    // No face draws it whole: the base in the font's own face that has it
    // (else its fallback face), the characters that face lacks as its
    // missing glyph.
    let own = std::iter::once(font.face).chain(font.list.iter().flatten().copied());
    let mut drawing = face;
    for candidate in own {
        if book.covers(candidate, base)? {
            drawing = candidate;
            break;
        }
    }
    for c in slice.chars() {
        if book.covers(drawing, c)? || default_ignorable(c) {
            continue;
        }
        let message = if book.fallback_face(c, font.weight, font.italic)?.is_some() {
            format!(
                "no supplied font has a glyph for {c:?} (U+{:04X}) with {base:?}; it is drawn as the missing glyph",
                c as u32
            )
        } else {
            format!(
                "no supplied font has a glyph for {c:?} (U+{:04X}); it is drawn as the missing glyph",
                c as u32
            )
        };
        crate::engine::warn(crate::engine::WarningKind::MissingGlyph, message);
    }
    let (covered, _) = shape_clusters(book, drawing, font.weight, slice, cluster.start, rtl, true)?;
    Ok(covered)
}

/// Whether the shaper hides `c` when a face lacks it (default ignorable
/// code points: joiners, variation selectors, format controls), rather
/// than drawing the missing glyph.
fn default_ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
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
    let advance = f
        .font
        .tables()
        .hmtx()
        .ok()
        .and_then(|t| t.advance(harfrust::GlyphId::NOTDEF))
        .unwrap_or(0);
    Ok(FontRun {
        glyphs: Box::new([Glyph {
            advance: i32::from(advance),
            cluster: 0,
        }]),
        range,
        units_per_em: f.font.units_per_em(),
        face,
    })
}

/// The pen position at each character boundary of `text` (one shaping
/// pass): a boundary's position is the advance of the glyphs of the
/// clusters before it.
pub(super) fn char_positions(book: &FontBook, font: Font, text: &str) -> Result<Vec<f64>> {
    let runs = font_runs(book, font, text)?;
    let mut glyphs: Vec<(usize, f64)> = Vec::with_capacity(runs.iter().map(|r| r.glyphs.len()).sum());
    for run in runs.iter() {
        glyphs.extend(
            run.glyphs
                .iter()
                .map(|g| (run.range.start + g.cluster as usize, run.advance(g, font.size))),
        );
    }
    glyphs.sort_by_key(|g| g.0);
    let mut out = Vec::with_capacity(text.len() + 1);
    out.push(0.0);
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

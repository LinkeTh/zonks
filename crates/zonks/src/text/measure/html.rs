//! HTML label boxes: lines of styled runs measured by their shaped
//! advances, wrapped greedily at line-break opportunities when a line is
//! wider than the label's maximum width.
use super::shaping::{advance, char_positions};
use crate::output::svg_text::Paint;
use crate::text::fonts::{Font, FontBook};
use anyhow::{Result, ensure};

/// One line of an HTML label (a `<br>` ends it): its runs after white-space
/// collapsing, each with its inline style and paint.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HtmlLine {
    pub(crate) runs: Vec<(String, TextStyle)>,
    /// The paint of each run: colours, backgrounds and decorations, which
    /// never change the layout.
    pub(crate) paints: Vec<Paint>,
    /// The line with its white space kept, as `white-space: break-spaces`
    /// lays it out (runs of spaces, leading and trailing spaces, tabs, and
    /// segment breaks as `\n`), when that differs from `runs`.
    pub(crate) preserved: Option<Vec<PaintedRun>>,
}

impl HtmlLine {
    #[cfg(test)]
    pub(crate) fn text(&self) -> String {
        self.runs.iter().map(|(t, _)| t.as_str()).collect()
    }
}

/// An inline style: the weight (`strong`/`b` are `bolder`), `em`/`i`
/// (italic), `code`, `sup`/`sub`, or an image (an atomic inline box of a
/// given size).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextStyle {
    /// The computed CSS `font-weight` (400 by default).
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    /// `code`: the generic `monospace` family.
    pub(crate) mono: bool,
    pub(crate) script: Script,
    /// An image: the run is one [`OBJECT`] character of this size.
    pub(crate) object: Option<ObjectSize>,
}

/// The character an image run holds (CSS line breaking treats atomic
/// inlines as U+FFFC).
pub(crate) const OBJECT: char = '\u{fffc}';

/// The size of an atomic inline box (an image or icon) in px, and how far
/// its bottom lies below the baseline (an icon's `vertical-align:
/// -0.125em`; 0 for an image).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ObjectSize {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) drop: f64,
}

impl PartialEq for ObjectSize {
    fn eq(&self, other: &Self) -> bool {
        self.width.to_bits() == other.width.to_bits()
            && self.height.to_bits() == other.height.to_bits()
            && self.drop.to_bits() == other.drop.to_bits()
    }
}

impl Eq for ObjectSize {}

/// The superscripts and subscripts a run sits in, outermost first: each
/// level is drawn at [`SCRIPT_SIZE`] of its parent's size on a baseline
/// shifted from its parent's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Script {
    depth: u8,
    /// Bit `i`: level `i` is a superscript.
    sup: u8,
}

impl Script {
    /// The deepest nesting supported.
    pub(crate) const MAX_DEPTH: u8 = 4;

    /// No superscript or subscript.
    pub(crate) fn is_baseline(self) -> bool {
        self.depth == 0
    }

    /// A `sup` (`sup: true`) or `sub` inside this one.
    pub(crate) fn nested(self, sup: bool) -> Result<Script> {
        ensure!(
            self.depth < Self::MAX_DEPTH,
            "superscripts and subscripts nested deeper than {} levels in labels are not implemented",
            Self::MAX_DEPTH
        );
        Ok(Script {
            depth: self.depth + 1,
            sup: self.sup | (u8::from(sup) << self.depth),
        })
    }

    /// Each level, outermost first: whether it is a superscript.
    pub(crate) fn levels(self) -> impl Iterator<Item = bool> {
        (0..self.depth).map(move |i| self.sup & (1 << i) != 0)
    }

    /// Its size relative to the text it is in.
    pub(crate) fn scale(self) -> f64 {
        (0..self.depth).fold(1.0, |s, _| s * SCRIPT_SIZE)
    }
}

/// The size of superscripts and subscripts relative to their text (CSS
/// `font-size: smaller`).
pub(crate) const SCRIPT_SIZE: f64 = 5.0 / 6.0;

/// The font of `style`: the family's face for its weight and slope from
/// `fonts`, at the script size for superscripts and subscripts.
pub(crate) fn style_font(fonts: &dyn Fn(TextStyle) -> Result<Font>, style: TextStyle) -> Result<Font> {
    let mut font = fonts(TextStyle {
        script: Script::default(),
        object: None,
        ..style
    })?;
    font.size *= style.script.scale();
    Ok(font)
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            weight: 400,
            italic: false,
            mono: false,
            script: Script::default(),
            object: None,
        }
    }
}

/// How a label box was laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum HtmlLayout {
    /// Every line at its natural width.
    Natural,
    /// Lines wrapped to the maximum width.
    Wrapped,
    /// Widened to the minimum width.
    MinWidth,
}

/// A block's `line-height`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LineHeight {
    /// The label's own (`line-height: 1.5`).
    Inherited,
    /// A number: `font-size × number`.
    Number(f64),
    /// A length in px.
    Px(f64),
}

/// A block box of an HTML label: a paragraph, or the anonymous block of the
/// inline content around paragraphs. Its text uses the block's own font
/// and line-height.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HtmlBlock {
    pub(crate) lines: Vec<HtmlLine>,
    pub(crate) line_height: LineHeight,
    /// Vertical margins in px, not negative.
    pub(crate) margin_top: f64,
    pub(crate) margin_bottom: f64,
    /// Vertical padding in px, above and below its lines (an icon
    /// label's `.icon-shape p { padding: 2px }`): it keeps its margins
    /// apart and an empty block open.
    pub(crate) padding: f64,
    /// The paragraph's own paint (its background).
    pub(crate) paint: Paint,
}

impl HtmlBlock {
    /// The height of one of its line boxes at `size` px.
    pub(super) fn line_box(&self, size: f64) -> f64 {
        match self.line_height {
            LineHeight::Inherited => size * 1.5,
            LineHeight::Number(n) => size * n,
            LineHeight::Px(px) => px,
        }
    }

    /// Its lines that take a line box: all but an empty last one (after a
    /// final `<br>`, or the only line of an empty block).
    pub(super) fn kept_lines(&self) -> &[HtmlLine] {
        let n = self.lines.len() - usize::from(self.lines.last().is_some_and(|l| l.runs.is_empty()));
        &self.lines[..n]
    }

    /// The lines a wrapped box lays out under `white_space`, before
    /// wrapping. Under [`WhiteSpace::Normal`] its [kept
    /// lines](Self::kept_lines). Under [`WhiteSpace::BreakSpaces`] each
    /// line's preserved runs, split at segment breaks (each a forced break;
    /// the block's last one opens no line): Chromium gives a line of spaces
    /// (`<p> </p>`, `a<br> `) its line box.
    fn source_lines(&self, white_space: WhiteSpace) -> Result<Vec<Vec<PaintedRun>>> {
        if white_space == WhiteSpace::Normal {
            return self.kept_lines().iter().map(painted).collect();
        }
        let mut out = vec![];
        for (i, line) in self.lines.iter().enumerate() {
            let runs = match &line.preserved {
                Some(runs) => runs.clone(),
                None => painted(line)?,
            };
            let last = i + 1 == self.lines.len();
            if last && runs.is_empty() {
                break;
            }
            let mut segments = split_segments(&runs);
            if last && segments.len() > 1 && segments.last().is_some_and(Vec::is_empty) {
                segments.pop();
            }
            out.extend(segments);
        }
        Ok(out)
    }
}

/// U+000A: a segment break, which `break-spaces` keeps as a forced line
/// break.
const SEGMENT_BREAK: char = '\n';

/// `runs` split at their segment breaks (which go).
fn split_segments(runs: &[PaintedRun]) -> Vec<Vec<PaintedRun>> {
    let mut out: Vec<Vec<PaintedRun>> = vec![vec![]];
    for (text, style, paint) in runs {
        for (k, part) in text.split(SEGMENT_BREAK).enumerate() {
            if k > 0 {
                out.push(vec![]);
            }
            if !part.is_empty() {
                out.last_mut().expect("a segment").push((part.to_owned(), *style, paint.clone()));
            }
        }
    }
    out
}

/// U+0009, which `break-spaces` keeps: it advances to the next tab stop.
pub(super) const TAB: char = '\t';

/// The tabs of a text: each one's char offset and its tab stop interval
/// (`tab-size: 8`: eight spaces of its own font).
pub(super) struct Tabs(Vec<(usize, f64)>);

impl Tabs {
    pub(super) fn new(book: &FontBook, fonts: &dyn Fn(TextStyle) -> Result<Font>, runs: &[(&str, TextStyle)]) -> Result<Tabs> {
        let mut tabs = vec![];
        let mut k = 0;
        for (text, style) in runs {
            for c in text.chars() {
                if c == TAB && style.object.is_none() {
                    tabs.push((k, 8.0 * advance(book, style_font(fonts, *style)?, " ")?));
                }
                k += 1;
            }
        }
        Ok(Tabs(tabs))
    }

    /// The width of chars `from..to` on a line that starts at `from`, given
    /// `pos` (the shaped pen at each char boundary): each tab advances to
    /// the next stop from the line start, or (Blink) to the one after when
    /// that is less than half a space away. Without tabs `pos[to] -
    /// pos[from]`.
    pub(super) fn span(&self, pos: &[f64], from: usize, to: usize) -> f64 {
        let first = self.0.partition_point(|&(k, _)| k < from);
        let mut extra = 0.0;
        let mut tabbed = false;
        for &(k, stop) in self.0[first..].iter().take_while(|&&(k, _)| k < to) {
            extra += Self::advance(pos[k] - pos[from] + extra, stop) - (pos[k + 1] - pos[k]);
            tabbed = true;
        }
        if tabbed { pos[to] - pos[from] + extra } else { pos[to] - pos[from] }
    }

    /// `pos` with its tabs advanced to their stops from a line start at 0.
    pub(super) fn stopped(&self, pos: &[f64]) -> Vec<f64> {
        if self.0.is_empty() {
            return pos.to_vec();
        }
        let mut out = pos.to_vec();
        let mut extra = 0.0;
        let mut tabs = self.0.iter().peekable();
        for k in 0..pos.len().saturating_sub(1) {
            if let Some(&(_, stop)) = tabs.next_if(|&&(t, _)| t == k) {
                extra += Self::advance(pos[k] + extra, stop) - (pos[k + 1] - pos[k]);
            }
            out[k + 1] = pos[k + 1] + extra;
        }
        out
    }

    /// The advance of a tab at `x` from the line start.
    fn advance(x: f64, stop: f64) -> f64 {
        if stop <= 0.0 {
            return 0.0;
        }
        let distance = stop - x.max(0.0) % stop;
        if distance < stop / 16.0 { distance + stop } else { distance }
    }
}

/// A run with its paint.
pub(crate) type PaintedRun = (String, TextStyle, Paint);

/// The pen position at each char boundary of `runs`: consecutive runs of
/// one style are shaped as one text.
pub(super) fn positions(book: &FontBook, fonts: &dyn Fn(TextStyle) -> Result<Font>, runs: &[(&str, TextStyle)]) -> Result<Vec<f64>> {
    let mut out = vec![0.0];
    let mut r = 0;
    while r < runs.len() {
        let style = runs[r].1;
        let end = (r..runs.len()).find(|&k| runs[k].1 != style).unwrap_or(runs.len());
        let text: String = runs[r..end].iter().map(|(t, _)| *t).collect();
        let base = *out.last().unwrap_or(&0.0);
        if let Some(object) = style.object {
            let n = text.chars().count();
            out.extend((1..=n).map(|k| base + k as f64 * object.width));
        } else {
            let shaped = char_positions(book, style_font(fonts, style)?, &text)?;
            out.extend(shaped[1..].iter().map(|p| base + p));
        }
        r = end;
    }
    Ok(out)
}

/// The width of styled runs: consecutive runs of one style shaped as one
/// text.
pub(crate) fn runs_width(book: &FontBook, fonts: &dyn Fn(TextStyle) -> Result<Font>, runs: &[(String, TextStyle)]) -> Result<f64> {
    let mut width = 0.0;
    let mut r = 0;
    while r < runs.len() {
        let style = runs[r].1;
        let end = (r..runs.len()).find(|&k| runs[k].1 != style).unwrap_or(runs.len());
        let text: String = runs[r..end].iter().map(|(t, _)| t.as_str()).collect();
        width += match style.object {
            Some(object) => text.chars().count() as f64 * object.width,
            None => advance(book, style_font(fonts, style)?, &text)?,
        };
        r = end;
    }
    Ok(width)
}

/// The char offsets where a line may break (`text::linebreak`), each the
/// start of the next segment; a segment's trailing spaces hang.
fn opportunities(chars: &[char]) -> Result<Vec<usize>> {
    crate::text::linebreak::opportunities(chars)
}

/// U+00AD: a break opportunity, invisible unless a line breaks there.
const SOFT_HYPHEN: char = '\u{ad}';

/// Whether `c` hangs at a line end (collapsed white space).
fn hangs(c: char) -> bool {
    c == ' '
}

/// How wrapped lines treat white space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WhiteSpace {
    /// `white-space: normal`: the spaces before a break hang (take no
    /// width and are not drawn).
    Normal,
    /// `white-space: break-spaces` (Mermaid's `addHtmlSpan` once a label
    /// wraps): white space is kept ([`HtmlLine::preserved`]) and takes
    /// width wherever it is, the spaces before a break included, for
    /// fitting, centring and the min-content width alike. A line may break
    /// after every space or tab (between spaces too); a tab advances to its
    /// tab stop.
    BreakSpaces,
}

/// The lines of `runs` (collapsed white space) wrapped greedily into
/// `width` at the line-break opportunities, and the widest unbreakable
/// segment's width (the min-content width). A segment wider than `width`
/// takes a line of its own. The spaces before each break hang (are
/// removed) under [`WhiteSpace::Normal`] and stay under
/// [`WhiteSpace::BreakSpaces`], which also breaks after every space or tab
/// and advances tabs to their stops.
pub(crate) fn wrap(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    runs: &[PaintedRun],
    width: f64,
    white_space: WhiteSpace,
) -> Result<(Vec<Vec<PaintedRun>>, f64)> {
    let chars: Vec<char> = runs.iter().flat_map(|(t, _, _)| t.chars()).collect();
    let borrowed: Vec<(&str, TextStyle)> = runs.iter().map(|(t, s, _)| (t.as_str(), *s)).collect();
    let pos = positions(book, fonts, &borrowed)?;
    let breaks_spaces = white_space == WhiteSpace::BreakSpaces;
    // Tabs only survive `break-spaces`.
    let tabs = if breaks_spaces {
        Tabs::new(book, fonts, &borrowed)?
    } else {
        Tabs(vec![])
    };
    // The end of the visible text before `at` (hanging spaces excluded):
    // under `break-spaces` nothing hangs.
    let visible = |from: usize, mut at: usize| {
        if breaks_spaces {
            return at;
        }
        while at > from && hangs(chars[at - 1]) {
            at -= 1;
        }
        at
    };
    // A line ending at a soft hyphen draws a hyphen there (it is invisible elsewhere).
    let mut hyphen = vec![0.0; chars.len() + 1];
    let styles = runs.iter().flat_map(|(t, s, _)| t.chars().map(move |_| *s));
    for (k, (c, style)) in chars.iter().zip(styles).enumerate().take(chars.len().saturating_sub(1)) {
        if *c == SOFT_HYPHEN {
            hyphen[k + 1] = advance(book, style_font(fonts, style)?, "-")?;
        }
    }
    let span = |from: usize, to: usize| tabs.span(&pos, from, visible(from, to)) + hyphen[to];
    let mut bounds = opportunities(&chars)?;
    if breaks_spaces {
        // CSS Text 3: a break opportunity after every preserved space or
        // tab, before a character UAX #14 keeps with it too (Chromium
        // breaks `a !` and `a  b` between the spaces).
        bounds.extend((1..chars.len()).filter(|&k| matches!(chars[k - 1], ' ' | TAB)));
        bounds.sort_unstable();
        bounds.dedup();
    }
    bounds.push(chars.len());
    let mut starts = vec![0];
    let (mut start, mut prev, mut widest) = (0, 0, 0.0_f64);
    for &end in &bounds {
        widest = widest.max(span(prev, end));
        // A tolerance for the sums' rounding error.
        if prev > start && span(start, end) > width + 1e-9 {
            starts.push(prev);
            start = prev;
        }
        prev = end;
    }
    let mut lines = split_at(runs, &starts);
    let broken = lines.len() - 1;
    for (i, line) in lines.iter_mut().enumerate() {
        if let Some(last) = line.iter_mut().rev().find(|r| !r.0.is_empty()) {
            if !breaks_spaces {
                let kept = last.0.trim_end_matches(hangs).len();
                last.0.truncate(kept);
            }
            if i < broken && last.0.ends_with(SOFT_HYPHEN) {
                last.0.pop();
                last.0.push('-');
            }
        }
        line.retain(|r| !r.0.is_empty());
    }
    Ok((lines, widest))
}

/// `runs` split into lines at the char offsets `breaks` (the first is 0).
fn split_at(runs: &[PaintedRun], breaks: &[usize]) -> Vec<Vec<PaintedRun>> {
    let mut lines: Vec<Vec<PaintedRun>> = vec![vec![]];
    let mut next = 1;
    let mut offset = 0;
    for (text, style, paint) in runs {
        let mut current = String::new();
        for c in text.chars() {
            if next < breaks.len() && offset == breaks[next] {
                let run = (std::mem::take(&mut current), *style, paint.clone());
                lines.last_mut().expect("a line").push(run);
                lines.push(vec![]);
                next += 1;
            }
            current.push(c);
            offset += 1;
        }
        lines.last_mut().expect("a line").push((current, *style, paint.clone()));
    }
    lines
}

/// A line's runs with their paints.
pub(super) fn painted(line: &HtmlLine) -> Result<Vec<PaintedRun>> {
    ensure!(line.runs.len() == line.paints.len(), "a label line without a paint per run");
    Ok(line.runs.iter().zip(&line.paints).map(|((t, s), p)| (t.clone(), *s, p.clone())).collect())
}

/// Each block's lines, each line's runs.
pub(super) type BlockLines = Vec<Vec<Vec<PaintedRun>>>;

/// The laid-out lines of each block: at their natural width, or wrapped
/// into `width` under `white_space`.
pub(super) fn block_lines(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    blocks: &[HtmlBlock],
    width: Option<f64>,
    white_space: WhiteSpace,
) -> Result<BlockLines> {
    let mut out = vec![];
    for block in blocks {
        let mut lines = vec![];
        let Some(width) = width else {
            // At their natural width (`white-space: nowrap`): collapsed.
            out.push(block.kept_lines().iter().map(painted).collect::<Result<_>>()?);
            continue;
        };
        for runs in block.source_lines(white_space)? {
            if runs.is_empty() {
                lines.push(runs);
            } else {
                lines.extend(wrap(book, fonts, &runs, width, white_space)?.0);
            }
        }
        out.push(lines);
    }
    Ok(out)
}

/// The box of an HTML label of `blocks`: each line at its natural width;
/// when one is wider than `max_width`, every line is wrapped into a box
/// `max_width` wide (wider when a segment does not fit); a narrower box is
/// widened to `min_width`. Wrapped lines treat the spaces before their
/// breaks as `white_space` says. `fonts` gives the face for each inline
/// style; line heights follow the regular face's size.
///
/// The blocks stack: each contributes its line boxes, and adjoining
/// vertical margins collapse to their maximum (an empty block's own margins
/// adjoin); the first and last margins count.
///
/// Also each block's lines as laid out in the box, for drawing them
/// (`lines::html_blocks_text`).
pub(super) fn html_blocks_box(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    blocks: &[HtmlBlock],
    max_width: f64,
    min_width: f64,
    white_space: WhiteSpace,
) -> Result<((f64, f64, HtmlLayout), BlockLines)> {
    let mut width: f64 = 0.0;
    for line in blocks.iter().flat_map(|b| &b.lines) {
        width = width.max(runs_width(book, fonts, &line.runs)?);
    }
    let (layout, width, lines) = if width > max_width {
        let table = wrapped_width(book, fonts, blocks, max_width, white_space)?;
        let lines = block_lines(book, fonts, blocks, Some(table), white_space)?;
        (HtmlLayout::Wrapped, table.max(min_width), lines)
    } else {
        let lines = block_lines(book, fonts, blocks, None, white_space)?;
        let layout = if width < min_width { HtmlLayout::MinWidth } else { HtmlLayout::Natural };
        (layout, width.max(min_width), lines)
    };
    if lines.iter().all(Vec::is_empty) && !blocks.iter().any(|b| b.margin_top != 0.0 || b.margin_bottom != 0.0 || b.padding != 0.0) {
        // No text at all: an empty box.
        return Ok(((if min_width > 0.0 { min_width } else { 0.0 }, 0.0, layout), lines));
    }
    Ok(((width, stack(book, fonts, blocks, &lines)?, layout), lines))
}

/// The width of the wrapped box: `max_width`, or the widest unbreakable
/// segment (with the space after it under `break-spaces`) when that is
/// wider.
pub(super) fn wrapped_width(
    book: &FontBook,
    fonts: &dyn Fn(TextStyle) -> Result<Font>,
    blocks: &[HtmlBlock],
    max_width: f64,
    white_space: WhiteSpace,
) -> Result<f64> {
    let mut table = max_width;
    for block in blocks {
        for runs in block.source_lines(white_space)? {
            if !runs.is_empty() {
                table = table.max(wrap(book, fonts, &runs, max_width, white_space)?.1);
            }
        }
    }
    Ok(table)
}

/// The stacked height of `blocks` with their laid-out `lines`.
fn stack(book: &FontBook, fonts: &dyn Fn(TextStyle) -> Result<Font>, blocks: &[HtmlBlock], lines: &BlockLines) -> Result<f64> {
    let (mut height, mut group) = (0.0, 0.0f64);
    for (block, lines) in blocks.iter().zip(lines) {
        group = group.max(block.margin_top);
        if lines.is_empty() && block.padding == 0.0 {
            group = group.max(block.margin_bottom);
            continue;
        }
        height += group + 2.0 * block.padding;
        for runs in lines {
            height += line_box(book, fonts, block, runs)?.0;
        }
        group = block.margin_bottom;
    }
    Ok(height + group)
}

/// How far the baseline of a run in `script` lies above its line's: each
/// level's rise from its parent's baseline, by the parent's size.
pub(super) fn script_offset(book: &FontBook, regular: Font, script: Script) -> Result<f64> {
    let (mut rise, mut size) = (0.0, regular.size);
    for sup in script.levels() {
        rise += super::script_rise(book, Font { size, ..regular }, sup)?;
        size *= SCRIPT_SIZE;
    }
    Ok(rise)
}

/// The line box of `runs` in `block`: its height and how far its top lies
/// above the strut's. The strut (the regular face with the block's
/// line-height, the leading split in half) sets it unless the inline box
/// of a superscript or subscript (each enclosing level's: its own size and
/// line-height on its shifted baseline) or an image or icon (its bottom
/// `drop` below the baseline) reaches beyond it.
pub(super) fn line_box(book: &FontBook, fonts: &dyn Fn(TextStyle) -> Result<Font>, block: &HtmlBlock, runs: &[PaintedRun]) -> Result<(f64, f64)> {
    let regular = fonts(TextStyle::default())?;
    let line = block.line_box(regular.size);
    if runs.iter().all(|(_, s, _)| s.script.is_baseline() && s.object.is_none()) {
        return Ok((line, 0.0));
    }
    let (ascent, descent) = super::ascent_descent(book, regular)?;
    let half = (line - (ascent + descent)) / 2.0;
    let (top, bottom) = (ascent + half, descent + half);
    let (mut up, mut down) = (0.0f64, 0.0f64);
    for (_, style, _) in runs {
        if let Some(object) = style.object {
            up = up.max(object.height - object.drop - top);
            down = down.max(object.drop - bottom);
        }
        let (mut rise, mut size) = (0.0, regular.size);
        for sup in style.script.levels() {
            rise += super::script_rise(book, Font { size, ..regular }, sup)?;
            size *= SCRIPT_SIZE;
            let (a, d) = super::ascent_descent(book, Font { size, ..regular })?;
            let leading = (block.line_box(size) - (a + d)) / 2.0;
            up = up.max(rise + a + leading - top);
            down = down.max(d + leading - rise - bottom);
        }
    }
    Ok((line + up + down, up))
}

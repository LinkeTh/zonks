//! Mermaid 13's inline boxes in the plain labels of the families that draw
//! their text themselves (pie, gantt, timeline, …): `$$…$$` formulas and
//! Font Awesome icons (`fa:fa-car`), which core's `layoutLabel` lays out
//! when the family passes its inline providers.
//!
//! A family keeps drawing a label without a box as it always did (its own
//! `<text>`); a label with one is laid out here, as one row per line of
//! text runs and inline boxes (a formula's middle on the text line's, as
//! the graph families' math rows put it; an icon 1em high with its bottom
//! 0.125em below the baseline), and drawn with
//! [`crate::output::svg_text::append_label`] at the place the family's
//! `<text>` would take ([`Placed`]). A formula that does not typeset and an
//! icon no registered pack holds stay text as written, with their
//! warnings; a label left without any box is the family's plain label.
use crate::engine::IconPacks;
use crate::output::dom::{Dom, NodeId};
use crate::output::svg_text::{Align, Image, ImageSource, Paint, TextLabel};
use crate::text::fonts::{Font, FontBook};
use crate::text::measure::{
    HtmlBlock, HtmlLine, LineHeight, OBJECT, ObjectSize, TextStyle, WhiteSpace, ascent_descent, html_blocks_text, html_text_label,
    normal_line_spacing,
};
use anyhow::Result;

/// Whether `text` holds what Mermaid 13 draws as an inline box: a
/// `$$…$$` pair or a Font Awesome reference.
pub(crate) fn has_boxes(text: &str) -> bool {
    crate::math::row::split(text).is_some() || !icon_spans(text).is_empty()
}

/// The byte ranges of `text`'s Font Awesome references
/// (`/(fa[bdklrs]?):fa-([\w-]+)/g`) with their prefix and name.
fn icon_spans(text: &str) -> Vec<(usize, usize, &str, &str)> {
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    let mut out = vec![];
    let mut i = 0;
    while i < bytes.len() {
        let mut found = None;
        if bytes[i..].starts_with(b"fa") {
            // `[bdklrs]?` is greedy but may backtrack.
            for prefix_end in [i + 3, i + 2] {
                if prefix_end > i + 2 && !bytes.get(i + 2).is_some_and(|b| b"bdklrs".contains(b)) {
                    continue;
                }
                if bytes.get(prefix_end..).is_some_and(|rest| rest.starts_with(b":fa-")) {
                    let start = prefix_end + 4;
                    let name = bytes[start..].iter().take_while(|&&b| word(b)).count();
                    if name > 0 {
                        found = Some((prefix_end, start, start + name));
                        break;
                    }
                }
            }
        }
        match found {
            Some((prefix_end, start, end)) => {
                out.push((i, end, &text[i..prefix_end], &text[start..end]));
                i = end;
            }
            None => i += 1,
        }
    }
    out
}

/// The font a family sets a label in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LabelFont<'a> {
    /// The CSS `font-family` list.
    pub(crate) family: &'a str,
    pub(crate) size: f64,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
}

impl<'a> LabelFont<'a> {
    /// A regular face of `family` at `size`.
    pub(crate) fn new(family: &'a str, size: f64) -> Self {
        Self {
            family,
            size,
            weight: 400,
            italic: false,
        }
    }

    /// The face of a run of `style` (its weight, italics and `code`'s
    /// monospace; the default style is the label's own).
    pub(crate) fn font(&self, book: &FontBook, style: TextStyle) -> Result<Font> {
        let weight = if style.weight == TextStyle::default().weight {
            self.weight
        } else {
            style.weight
        };
        let family = if style.mono { "monospace" } else { self.family };
        book.font_or_standard(family, weight, self.italic || style.italic, self.size)
    }
}

/// How a family lays a label's lines out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lines {
    /// The distance between baselines in px (`None`: the font's normal
    /// line spacing). A line with a taller box grows.
    pub(crate) height: Option<f64>,
    /// The width the text wraps at (`f64::INFINITY`: only at its lines).
    pub(crate) wrap: f64,
}

impl Default for Lines {
    fn default() -> Self {
        Self {
            height: None,
            wrap: f64::INFINITY,
        }
    }
}

/// `lines` (each a line of the family's plain text) laid out with their
/// formulas and icons as inline boxes, or `None` when no line draws one
/// (the family then draws its plain label as before).
pub(crate) fn label(book: &FontBook, icons: &IconPacks, font: LabelFont<'_>, lines: &[&str], how: Lines) -> Result<Option<TextLabel>> {
    if !lines.iter().any(|l| has_boxes(l)) {
        return Ok(None);
    }
    let fonts = |style: TextStyle| font.font(book, style);
    let regular = fonts(TextStyle::default())?;
    let mut boxed = Formulas::new(book, regular)?;
    let mut boxes = 0;
    let mut html_lines = vec![];
    for line in lines {
        let mut runs: Vec<(String, Option<Image>)> = vec![];
        let text = |runs: &mut Vec<(String, Option<Image>)>, s: &str| match runs.last_mut() {
            Some((t, None)) => t.push_str(s),
            _ => runs.push((s.to_owned(), None)),
        };
        let (prose, formulas) = crate::math::row::split(line).unwrap_or((vec![line], vec![]));
        for (k, part) in prose.into_iter().enumerate() {
            if k > 0 {
                let tex = formulas[k - 1];
                match boxed.next(tex)? {
                    Some(image) => runs.push((OBJECT.to_string(), Some(image))),
                    None => text(&mut runs, &format!("$${tex}$$")),
                }
            }
            let mut at = 0;
            for (start, end, prefix, name) in icon_spans(part) {
                text(&mut runs, &part[at..start]);
                at = end;
                match crate::icons::label::lookup(icons, prefix, name) {
                    Ok(icon) => {
                        let size = font.size;
                        runs.push((
                            OBJECT.to_string(),
                            Some(Image {
                                width: icon.box_em * size,
                                height: size,
                                drop: 0.125 * size,
                                source: ImageSource::Icon(icon),
                            }),
                        ));
                    }
                    Err(e) if e.is::<crate::icons::label::MissingIcon>() => {
                        crate::engine::warn(crate::engine::WarningKind::MissingIcon, format!("{e:#}; it is shown as written"));
                        text(&mut runs, &part[start..end]);
                    }
                    Err(e) => return Err(e),
                }
            }
            text(&mut runs, &part[at..]);
        }
        boxes += runs.iter().filter(|(_, image)| image.is_some()).count();
        html_lines.push(html_line(runs));
    }
    if boxes == 0 {
        return Ok(None);
    }
    let spacing = match how.height {
        Some(height) => height,
        None => normal_line_spacing(book, regular)?,
    };
    let block = HtmlBlock {
        lines: html_lines,
        line_height: LineHeight::Px(spacing),
        margin_top: 0.0,
        margin_bottom: 0.0,
        padding: 0.0,
        paint: Paint::default(),
    };
    let (measured, text) = html_blocks_text(book, &fonts, &[block], how.wrap, 0.0, WhiteSpace::Normal)?;
    let mut label = html_text_label(book, &fonts, text, measured, font.family)?;
    label.family = book.drawn_family(font.family, font.weight, font.italic)?;
    label.weight = font.weight;
    label.italic = font.italic;
    Ok(Some(label))
}

/// The `$$…$$` formulas of a label typeset as inline boxes, in order.
pub(crate) struct Formulas<'a> {
    book: &'a FontBook<'a>,
    font: Font,
    ascent: f64,
    descent: f64,
    fonts: Option<crate::math::metrics::MathFonts<'a>>,
    count: usize,
}

impl<'a> Formulas<'a> {
    /// Formulas beside text in `font`.
    pub(crate) fn new(book: &'a FontBook<'a>, font: Font) -> Result<Self> {
        let (ascent, descent) = ascent_descent(book, font)?;
        Ok(Self {
            book,
            font,
            ascent,
            descent,
            fonts: None,
            count: 0,
        })
    }

    /// The next formula, its middle on the text line's (`align-items:
    /// center`); `None` with a warning for one that does not typeset or is
    /// beyond the label's most formulas, which is shown as written.
    pub(crate) fn next(&mut self, tex: &str) -> Result<Option<Image>> {
        self.count += 1;
        if self.count > crate::math::row::MAX_FORMULAS {
            crate::engine::warn(
                crate::engine::WarningKind::UnrenderedMath,
                format!(
                    "a label has more than {} formulas; the rest are shown as written",
                    crate::math::row::MAX_FORMULAS
                ),
            );
            return Ok(None);
        }
        if self.fonts.is_none() {
            self.fonts = Some(crate::math::metrics::MathFonts::new(self.book)?);
        }
        let drawn = crate::math::row::drawing(tex, self.fonts.as_ref().expect("set above"), self.font.size)?;
        Ok(drawn.map(|d| Image {
            source: ImageSource::Formula(d.formula),
            width: d.width,
            height: d.height,
            drop: (d.height + self.descent - self.ascent) / 2.0,
        }))
    }
}

/// A line's runs, white space collapsed as `white-space: normal` does (no
/// space at the line's ends).
fn html_line(runs: Vec<(String, Option<Image>)>) -> HtmlLine {
    let mut line = HtmlLine {
        runs: vec![],
        paints: vec![],
        preserved: None,
    };
    let mut after_space = true;
    for (text, image) in runs {
        match image {
            Some(image) => {
                let object = ObjectSize {
                    width: image.width,
                    height: image.height,
                    drop: image.drop,
                };
                line.runs.push((
                    text,
                    TextStyle {
                        object: Some(object),
                        ..TextStyle::default()
                    },
                ));
                line.paints.push(Paint {
                    image: Some(image),
                    ..Paint::default()
                });
                after_space = false;
            }
            None => {
                let mut run = String::new();
                for c in text.chars() {
                    if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                        if !after_space {
                            run.push(' ');
                            after_space = true;
                        }
                    } else {
                        run.push(c);
                        after_space = false;
                    }
                }
                if !run.is_empty() {
                    line.runs.push((run, TextStyle::default()));
                    line.paints.push(Paint::default());
                }
            }
        }
    }
    if let Some((last, style)) = line.runs.last_mut()
        && style.object.is_none()
        && last.ends_with(' ')
    {
        last.pop();
        if last.is_empty() {
            line.runs.pop();
            line.paints.pop();
        }
    }
    line
}

/// The horizontal anchor of a family's `<text>` (`text-anchor`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Anchor {
    #[default]
    Start,
    Middle,
    End,
}

impl Anchor {
    /// The anchor a `text-anchor` value names (`start` otherwise).
    pub(crate) fn of(value: &str) -> Self {
        match value {
            "middle" => Self::Middle,
            "end" => Self::End,
            _ => Self::Start,
        }
    }
}

/// The vertical anchor of a family's `<text>`: where its `y` falls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Baseline {
    /// The first line's baseline (`dominant-baseline: alphabetic`).
    #[default]
    Alphabetic,
    /// The middle of the label's box (`middle`, `central`).
    Middle,
    /// The box's top (`hanging`, `text-before-edge`).
    Top,
    /// The box's bottom (`text-after-edge`).
    Bottom,
}

impl Baseline {
    /// The anchor a `dominant-baseline` value names (`alphabetic`
    /// otherwise).
    pub(crate) fn of(value: &str) -> Self {
        match value {
            "middle" | "central" => Self::Middle,
            "hanging" | "text-before-edge" => Self::Top,
            "text-after-edge" => Self::Bottom,
            _ => Self::Alphabetic,
        }
    }
}

/// Where and how a label with inline boxes is drawn in place of a family's
/// `<text x y>`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Placed<'a> {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) anchor: Anchor,
    pub(crate) baseline: Baseline,
    /// The family's class for the text (on the label's group).
    pub(crate) class: &'a str,
    /// Classes for the label's `<text>` (the family's stylesheet rules
    /// that fill its text by class).
    pub(crate) text_class: &'a str,
    /// The text's colour (CSS), which formulas and icons take too.
    pub(crate) color: Option<&'a str>,
    /// A `transform` the family's `<text>` had (a rotation), applied
    /// around the label's group.
    pub(crate) transform: Option<&'a str>,
}

impl Placed<'_> {
    /// The top left of `label`'s box.
    pub(crate) fn origin(&self, label: &TextLabel) -> (f64, f64) {
        let left = match self.anchor {
            Anchor::Start => self.x,
            Anchor::Middle => self.x - label.width / 2.0,
            Anchor::End => self.x - label.width,
        };
        let top = match self.baseline {
            Baseline::Alphabetic => self.y - label.lines.first().map_or(label.ascent, |l| l.baseline),
            Baseline::Middle => self.y - label.height / 2.0,
            Baseline::Top => self.y,
            Baseline::Bottom => self.y - label.height,
        };
        (left, top)
    }

    /// The bounds of `label` drawn here (before [`Self::transform`]).
    pub(crate) fn bounds(&self, label: &TextLabel) -> crate::svg::Bounds {
        let (left, top) = self.origin(label);
        crate::svg::Bounds {
            x: left,
            y: top,
            w: label.width,
            h: label.height,
        }
    }
}

/// Appends `label` to `parent` where `at` puts it: a `<g>` (the family's
/// class, the colour) moved to its box, the lines aligned by the anchor.
/// Returns the group.
pub(crate) fn append(dom: &mut Dom, parent: NodeId, label: &TextLabel, at: &Placed<'_>) -> Result<NodeId> {
    use crate::svg::common::number as n;
    let mut label = label.clone();
    label.align = match at.anchor {
        Anchor::Start => Align::Start,
        Anchor::Middle => Align::Center,
        Anchor::End => Align::End,
    };
    let outer = match at.transform {
        Some(transform) => {
            let g = dom.append(parent, "g");
            dom.attr(g, "transform", transform);
            g
        }
        None => parent,
    };
    let (left, top) = at.origin(&label);
    let g = dom.append(outer, "g");
    if !at.class.is_empty() {
        dom.attr(g, "class", at.class);
    }
    dom.attr(g, "transform", format!("translate({}, {})", n(left), n(top)));
    let style = at.color.map(|c| format!("color: {c}")).unwrap_or_default();
    crate::output::svg_text::append_label(
        dom,
        g,
        &label,
        &crate::output::svg_text::Look {
            class: at.text_class,
            style: &style,
            ..Default::default()
        },
    )?;
    Ok(g)
}

#[cfg(test)]
mod tests;

//! The labels of the families that draw their text themselves (pie, gantt,
//! timeline, …), read as Mermaid 13's `readLabel` and `layoutLabel` read
//! them: a Markdown string (`"`…`"`), or every label with
//! `markdownAlwaysOn`, is Markdown; the label tags (`b`, `i`, `u`, `s`,
//! `sub`, `sup`, `a`, zonks' `span` colours) draw in every label.
//!
//! A label holding none of these stays the family's plain text
//! ([`LabelText`] is that text), drawn as before. One that does carries its
//! markup too: the graph families' label path lays it out ([`label`]), with
//! its formulas and icons as inline boxes ([`crate::text::inline`]), and
//! the family puts the drawing where its `<text>` would stand.
use super::graph::measure::{label_markup, markup_text, sanitized_lines};
use crate::engine::IconPacks;
use crate::output::svg_text::{Paint, TextLabel};
use crate::text::fonts::FontBook;
use crate::text::inline::{Formulas, LabelFont, Lines};
use crate::text::measure::{HtmlLine, LineHeight, OBJECT, ObjectSize, TextStyle, WhiteSpace, html_blocks_text, html_text_label, normal_line_spacing};
use crate::text::sanitize::text_value;
use crate::theme::stylesheet::Mentions;
use anyhow::Result;
use serde_json::Value;

/// Stands for a formula in a label's markup, which is read without its TeX
/// (a noncharacter: no label holds it).
pub(crate) const FORMULA: char = '\u{fdd0}';

/// A label: its plain text as the family draws it, and its markup when it
/// needs more than that text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LabelText {
    plain: String,
    markup: Option<Box<Markup>>,
}

/// A label's markup for the label path.
#[derive(Clone, Debug, PartialEq)]
struct Markup {
    /// Sanitized, each formula a [`FORMULA`].
    html: String,
    formulas: Vec<String>,
}

impl LabelText {
    pub(crate) fn as_str(&self) -> &str {
        &self.plain
    }

    /// Whether the label path lays the label out: it has markup (not
    /// whether it has formulas or icons only).
    pub(crate) fn is_rich(&self) -> bool {
        self.markup.is_some()
    }

    /// Whether the label is drawn as a laid out [`TextLabel`], not as the
    /// family's `<text>`: it has markup, formulas or icons.
    pub(crate) fn has_boxes(&self) -> bool {
        self.is_rich() || crate::text::inline::has_boxes(&self.plain)
    }

    /// The label's text on one line without its markup, as an SVG `<title>`
    /// holds it: formulas as their source, runs of white space one space.
    pub(crate) fn one_line(&self) -> String {
        let text = match &self.markup {
            Some(markup) => markup
                .formulas
                .iter()
                .fold(markup_text(&markup.html), |text, tex| text.replacen(FORMULA, &format!("$${tex}$$"), 1)),
            None => self.plain.clone(),
        };
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The label drawn through the label path in any case: a Markdown
    /// string without markup is its text without the backticks, which the
    /// family's plain drawing of the source would show.
    pub(crate) fn laid_out(mut self) -> Self {
        if self.markup.is_none() {
            self.markup = Some(Box::new(Markup {
                html: crate::svg::escape(&self.plain).to_string(),
                formulas: vec![],
            }));
        }
        self
    }

    /// The label with the plain text `prefix` before it.
    pub(crate) fn prefixed(&self, prefix: &str) -> Self {
        let markup = self.markup.as_ref().map(|m| {
            let mut html = m.html.clone();
            let start = if html.starts_with("<p>") { "<p>".len() } else { 0 };
            html.insert_str(start, &crate::svg::escape(prefix));
            Box::new(Markup {
                html,
                formulas: m.formulas.clone(),
            })
        });
        Self {
            plain: format!("{prefix}{}", self.plain),
            markup,
        }
    }

    /// The label with the plain text `suffix` after it.
    pub(crate) fn suffixed(&self, suffix: &str) -> Self {
        let markup = self.markup.as_ref().map(|m| {
            let mut html = m.html.clone();
            let end = html.strip_suffix("</p>").map_or(html.len(), str::len);
            html.insert_str(end, &crate::svg::escape(suffix));
            Box::new(Markup {
                html,
                formulas: m.formulas.clone(),
            })
        });
        Self {
            plain: format!("{}{suffix}", self.plain),
            markup,
        }
    }
}

impl std::ops::Deref for LabelText {
    type Target = str;

    fn deref(&self) -> &str {
        &self.plain
    }
}

impl std::fmt::Display for LabelText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.plain)
    }
}

impl serde::Serialize for LabelText {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.plain)
    }
}

/// Plain text.
impl From<String> for LabelText {
    fn from(plain: String) -> Self {
        Self { plain, markup: None }
    }
}

impl From<&str> for LabelText {
    fn from(plain: &str) -> Self {
        plain.to_owned().into()
    }
}

impl PartialEq<str> for LabelText {
    fn eq(&self, other: &str) -> bool {
        self.plain == other
    }
}

impl PartialEq<&str> for LabelText {
    fn eq(&self, other: &&str) -> bool {
        self.plain == *other
    }
}

/// The inside of a quoted Markdown string (`"`…`"`, no backtick inside
/// the outer pair; `RE_QUOTED_MARKDOWN`).
pub(crate) fn quoted_markdown(text: &str) -> Option<&str> {
    let inner = text.trim().strip_prefix("\"`")?.strip_suffix("`\"")?;
    (!inner.contains('`')).then_some(inner)
}

/// The inside of a Markdown string whose parser gives the token between
/// its quotes (`` `…` ``, no backtick within).
pub(crate) fn in_backticks(token: &str) -> Option<&str> {
    let inner = token.strip_prefix('`')?.strip_suffix('`')?;
    (!inner.contains('`')).then_some(inner)
}

/// A text in brackets that ends in a Markdown string (`` [Container: `…`] ``):
/// what stands before the string, its inside and what stands after it.
fn bracketed_markdown(text: &str) -> Option<(&str, &str, &str)> {
    let (open, rest) = text.split_once('`')?;
    let (inner, close) = rest.split_once('`')?;
    (open.starts_with('[') && close == "]").then_some((open, inner, close))
}

/// How a family's labels are read.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    config: &'a Value,
    /// `markdownAlwaysOn`.
    markdown: bool,
    /// Whether the family breaks its plain text at line breaks itself.
    breaks: bool,
}

impl<'a> Reader<'a> {
    /// The reading of the labels of the family whose configuration section
    /// is `section`.
    pub(crate) fn new(config: &'a Value, section: &str) -> Self {
        Self {
            config,
            markdown: crate::config::markdown_always_on(config, section),
            breaks: false,
        }
    }

    /// For a family that breaks its plain text's lines itself.
    fn with_own_breaks(self) -> Self {
        Self { breaks: true, ..self }
    }

    /// The label `source` as written, which is a Markdown string when it
    /// is one with its quotes.
    pub(crate) fn label(&self, source: &str) -> Result<LabelText> {
        match quoted_markdown(source) {
            Some(inner) => self.markdown(inner),
            None => self.read(source, self.markdown),
        }
    }

    /// The quoted label whose text between its quotes is `token`, a
    /// Markdown string when it stands in backticks.
    pub(crate) fn quoted(&self, token: &str) -> Result<LabelText> {
        match in_backticks(token) {
            Some(inner) => self.markdown(inner),
            None => self.read(token, self.markdown),
        }
    }

    /// The Markdown string whose text between its backticks is `inner`.
    pub(crate) fn markdown(&self, inner: &str) -> Result<LabelText> {
        self.read(inner, true)
    }

    /// The label `source`, which cannot be a Markdown string.
    pub(crate) fn text(&self, source: &str) -> Result<LabelText> {
        self.read(source, self.markdown)
    }

    /// Lays the label `source` as written out for a family that breaks its
    /// plain text's lines itself, or `None` when the family draws it plain.
    pub(crate) fn lines(&self, book: &FontBook, icons: &IconPacks, font: LabelFont<'_>, source: &str, how: Lines) -> Result<Option<TextLabel>> {
        let text = self.with_own_breaks().label(source)?;
        lay_out_lines(book, icons, font, text, source, how)
    }

    /// [`Self::lines`] of a quoted label whose text between its quotes is
    /// `token`, or of such a text in brackets (a C4 `[technology]`).
    pub(crate) fn quoted_lines(&self, book: &FontBook, icons: &IconPacks, font: LabelFont<'_>, token: &str, how: Lines) -> Result<Option<TextLabel>> {
        let labels = self.with_own_breaks();
        let text = match bracketed_markdown(token) {
            Some((open, inner, close)) => labels.markdown(inner)?.prefixed(open).suffixed(close),
            None => labels.quoted(token)?,
        };
        lay_out_lines(book, icons, font, text, token, how)
    }

    fn read(&self, source: &str, markdown: bool) -> Result<LabelText> {
        let rich = if markdown {
            // Text no Markdown rule reads stays plain.
            source
                .trim()
                .contains(|c: char| !(c.is_alphabetic() || matches!(c, ' ' | ',' | ';' | '\'' | '"' | '?' | '%')))
        } else {
            crate::text::not_read::check(source, self.config);
            self.draws_markup(source)
        };
        let plain = characters(source);
        if !rich {
            return Ok(plain.into());
        }
        // The formulas are taken out first: their TeX is no markup.
        let (source, formulas) = match crate::math::row::split(source) {
            Some((prose, formulas)) if !source.contains(FORMULA) => {
                let formulas = formulas.into_iter().map(text_value).collect();
                (prose.join(&FORMULA.to_string()), formulas)
            }
            _ => (source.to_owned(), vec![]),
        };
        let html = label_markup(&source, markdown, self.config)?;
        // Markdown that is one paragraph of text only is plain.
        if markdown
            && let Some(text) = html.trim().strip_prefix("<p>").and_then(|t| t.strip_suffix("</p>"))
            && !text.contains('<')
        {
            return Ok(if formulas.is_empty() { characters(text).into() } else { plain.into() });
        }
        Ok(LabelText {
            plain,
            markup: Some(Box::new(Markup { html, formulas })),
        })
    }

    /// Whether `source`, no Markdown, holds what the family's plain text
    /// does not draw: a tag Mermaid 13 draws, or a line break the family
    /// or a character reference it does not read itself. Warns about tags
    /// drawn as written.
    fn draws_markup(&self, source: &str) -> bool {
        let breaks = if self.breaks {
            source.contains('&') && characters(source) != text_value(source)
        } else {
            source.contains('\n') || !zonks_html::literal::written_breaks(source).is_empty()
        };
        if !source.contains('<') {
            return breaks;
        }
        let images = self.config.get("imageLabels").and_then(Value::as_bool) == Some(true);
        let (read, literal) = zonks_html::literal::literal_markup(source, zonks_html::sanitize::Markup::Label, images);
        if literal.tags {
            crate::engine::warn(crate::engine::WarningKind::UnsupportedMarkup, crate::text::sanitize::LITERAL_TAGS);
        }
        let lines = crate::text::measure::split_line_breaks(&read);
        breaks || (!self.breaks && lines.len() > 1) || lines.iter().any(|line| line.contains('<'))
    }
}

/// The characters plain text stands for: its character references read, as
/// Mermaid 13 reads them in every label, also those written with an `&`.
pub(crate) fn characters(text: &str) -> String {
    if text.contains('&') {
        text_value(&zonks_html::entities::references(text))
    } else {
        text_value(text)
    }
}

/// How much taller `label` is than one line of it (a label broken into
/// lines), for a family that places its labels a line apart.
pub(crate) fn extra_height(label: Option<&TextLabel>) -> f64 {
    label
        .filter(|l| l.lines.len() > 1)
        .map_or(0.0, |l| l.height - l.height / l.lines.len() as f64)
}

/// `text` laid out with its markup, formulas and icons, or `None` when it
/// has none of these (the family then draws its plain label). Markup the
/// label path cannot lay out draws as the plain text, with a warning.
pub(crate) fn label(book: &FontBook, icons: &IconPacks, font: LabelFont<'_>, text: &LabelText, how: Lines) -> Result<Option<TextLabel>> {
    if let Some(markup) = &text.markup {
        match lay_out(book, icons, font, markup, how) {
            Err(e) if crate::diagnostics::describe(&e).limit.is_none() => crate::engine::warn(
                crate::engine::WarningKind::UnsupportedMarkup,
                format!("a label's markup is not drawn ({e:#}); its text is shown as written"),
            ),
            laid => return laid.map(Some),
        }
    }
    crate::text::inline::label(book, icons, font, &[text], how)
}

/// [`label`] of `text`, read from `source`, for a family that breaks its
/// plain text's lines itself.
fn lay_out_lines(
    book: &FontBook,
    icons: &IconPacks,
    font: LabelFont<'_>,
    mut text: LabelText,
    source: &str,
    how: Lines,
) -> Result<Option<TextLabel>> {
    if !text.is_rich() && text.plain != text_value(source) {
        // A Markdown string without markup: its text without the wrapper.
        text = text.laid_out();
    }
    if text.is_rich() {
        return label(book, icons, font, &text, how);
    }
    if !crate::text::inline::has_boxes(source) {
        return Ok(None);
    }
    let lines: Vec<String> = crate::text::measure::split_line_breaks(source).iter().map(|l| text_value(l)).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    crate::text::inline::label(book, icons, font, &lines, how)
}

fn lay_out(book: &FontBook, icons: &IconPacks, font: LabelFont<'_>, markup: &Markup, how: Lines) -> Result<TextLabel> {
    let fonts = |style: TextStyle| font.font(book, style);
    let regular = fonts(TextStyle::default())?;
    let base = TextStyle {
        weight: font.weight,
        italic: font.italic,
        ..TextStyle::default()
    };
    // No stylesheet: `class` and `id` paint nothing.
    let (_, mut blocks) = sanitized_lines(markup.html.clone(), icons, base, Some(&Mentions::none()), font.size, 0.0)?;
    let spacing = match how.height {
        Some(height) => height,
        None => normal_line_spacing(book, regular)?,
    };
    let mut typeset = Formulas::new(book, regular)?;
    let mut formulas = markup.formulas.iter();
    for block in &mut blocks {
        if block.line_height == LineHeight::Inherited {
            block.line_height = LineHeight::Px(spacing);
        }
        if formulas.len() > 0 {
            for line in &mut block.lines {
                with_formulas(line, &mut formulas, &mut typeset)?;
            }
        }
    }
    let (measured, text) = html_blocks_text(book, &fonts, &blocks, how.wrap, 0.0, WhiteSpace::Normal)?;
    html_text_label(book, &fonts, text, measured, font.family)
}

/// Puts the label's next `formulas` where `line` has their marks: inline
/// boxes, or their source in the text's own style when they do not typeset.
pub(crate) fn with_formulas(line: &mut HtmlLine, formulas: &mut std::slice::Iter<'_, String>, typeset: &mut Formulas<'_>) -> Result<()> {
    if !line.runs.iter().any(|(text, _)| text.contains(FORMULA)) {
        return Ok(());
    }
    let runs = std::mem::take(&mut line.runs);
    let paints = std::mem::take(&mut line.paints);
    line.preserved = None;
    for ((text, style), paint) in runs.into_iter().zip(paints) {
        for (k, part) in text.split(FORMULA).enumerate() {
            let mut part = part.to_owned();
            if k > 0
                && let Some(tex) = formulas.next()
            {
                match typeset.next(tex)? {
                    Some(image) => {
                        let object = ObjectSize {
                            width: image.width,
                            height: image.height,
                            drop: image.drop,
                        };
                        line.runs.push((
                            OBJECT.to_string(),
                            TextStyle {
                                object: Some(object),
                                ..style
                            },
                        ));
                        line.paints.push(Paint {
                            image: Some(image),
                            ..paint.clone()
                        });
                    }
                    None => part.insert_str(0, &format!("$${tex}$$")),
                }
            }
            if !part.is_empty() {
                line.runs.push((part, style));
                line.paints.push(paint.clone());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

//! Mermaid 13's common label path for sequence labels (`readLabel` and
//! `layoutLabel`, also for ZenUML): the title, participants, boxes,
//! messages, notes and block labels draw the label tags (`b`, `i`, `u`,
//! `s`, `sub`, `sup`, links, zonks' `span` colours), Font Awesome icons and
//! Markdown strings (`"`…`"`, or every label with `markdownAlwaysOn`).
//!
//! A label holding none of these keeps Mermaid 12's SVG text (`drawText`,
//! `byTspan`): only labels that need it are laid out through the shared HTML
//! label path ([`Measure::create_styled_text`]) and drawn as one
//! [`TextLabel`]. Formulas (`$$…$$`) keep their own path ([`Draw::math`]).
use super::Draw;
use crate::diagrams::graph::measure::{Measure, Overrides, replace_icons};
use crate::diagrams::label::quoted_markdown;
use crate::diagrams::sequence::conf::FontConf;
use crate::output::dom::{NodeId, num};
use crate::output::svg_text::{Align, Look, TextLabel, append_label};
use crate::text::measure::{TextStyle, split_line_breaks};
use anyhow::{Context, Result};

/// How a label is read: its text to lay out and whether as Markdown.
type Reading<'t> = (&'t str, bool);

/// Whether `text` holds a tag the label path draws besides `<br>`, after
/// Mermaid 13's tag reading ([`zonks_html::literal::literal_markup`]: tags
/// it does not draw stay text).
pub(super) fn drawn_tags(text: &str, images: bool) -> bool {
    if !text.contains('<') {
        return false;
    }
    let (read, _) = zonks_html::literal::literal_markup(text, zonks_html::sanitize::Markup::Label, images);
    split_line_breaks(&read).iter().any(|line| line.contains('<'))
}

/// Whether two `$$` stand in `text`: the formula path's (or its raw text's)
/// label.
fn has_formula(text: &str) -> bool {
    text.match_indices("$$").nth(1).is_some()
}

impl Draw<'_> {
    /// How the label path reads `text`, or `None` for a label Mermaid 12's
    /// SVG text draws as it is.
    fn reading<'t>(&self, text: &'t str) -> Option<Reading<'t>> {
        if text.is_empty() || has_formula(text) {
            return None;
        }
        if let Some(inner) = quoted_markdown(text) {
            return Some((inner, true));
        }
        if self.labels.markdown {
            return Some((text, true));
        }
        let images = self.labels.config.get("imageLabels").and_then(serde_json::Value::as_bool) == Some(true);
        (drawn_tags(text, images) || replace_icons(text) != text).then_some((text, false))
    }

    /// Whether `text` is drawn by the label path ([`Self::rich`]).
    pub(crate) fn is_rich(&self, text: &str) -> bool {
        self.reading(text).is_some()
    }

    /// `text` laid out by the label path in `font`, its lines broken only
    /// where it breaks them (`<br>`, a written `\n`, Markdown paragraphs);
    /// `None` when Mermaid 12's SVG text draws it.
    pub(crate) fn rich(&self, text: &str, font: &FontConf) -> Result<Option<TextLabel>> {
        let Some((read, markdown)) = self.reading(text) else {
            return Ok(None);
        };
        self.lay_out(read, markdown, font).map(Some)
    }

    /// `text` laid out by the label path whether or not it needs it (a
    /// title with line breaks, which Mermaid 12 drew on one line).
    pub(crate) fn laid_out(&self, text: &str, font: &FontConf) -> Result<TextLabel> {
        let (read, markdown) = self.reading(text).unwrap_or((text, false));
        self.lay_out(read, markdown, font)
    }

    /// `text` laid out as HTML (or Markdown), memoised by text and font.
    fn lay_out(&self, text: &str, markdown: bool, font: &FontConf) -> Result<TextLabel> {
        let key = (text.to_owned(), markdown, self.font_memo_index(font)?);
        if let Some(label) = self.labels.memo.borrow().get(&key) {
            return Ok(label.clone());
        }
        let family = self.drawn_family(font)?;
        let (size, _) = font.size()?;
        let size_css = format!("{}px", num(size));
        let measure = Measure {
            config: self.labels.config,
            fonts: self.book,
            icons: self.labels.icons,
            merged_svg: false,
            mentions: None,
            overrides: Overrides {
                font_family: Some(&family),
                font_size: Some(&size_css),
                ..Default::default()
            },
        };
        // `sanitizeText(decodeEntities(label))`, then `createText`.
        let resolved = measure.resolve_label(text)?;
        let base = TextStyle {
            weight: font.weight()?,
            ..TextStyle::default()
        };
        let measured = measure.create_styled_text(&resolved, markdown, true, f64::INFINITY, 0.0, base, None)?;
        let label = measured.html.context("a sequence label laid out as HTML")?.text;
        self.labels.memo.borrow_mut().insert(key, label.clone());
        Ok(label)
    }

    /// The width of `text` as the label path draws it, for wrapping.
    fn rich_width(&self, text: &str, font: &FontConf) -> Result<f64> {
        Ok(self.lay_out(text, false, font)?.width)
    }

    /// `wrapLabel` for a label the label path draws: the words (split at
    /// blanks outside tags) measured as drawn, a line broken (`<br/>`) before
    /// the word that would reach `max_width`. A word wider than `max_width`
    /// stays whole on its own line (Mermaid 13's `keepWords`), so no tag is
    /// cut.
    pub(crate) fn wrap_rich(&self, label: &str, max_width: f64, font: &FontConf) -> Result<String> {
        if split_line_breaks(label).len() > 1 {
            return Ok(label.to_owned());
        }
        let mut words = vec![];
        let mut start = 0;
        let mut in_tag = false;
        for (i, c) in label.char_indices() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                ' ' if !in_tag => {
                    words.push(&label[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        words.push(&label[start..]);
        let mut lines: Vec<String> = vec![];
        let mut line = String::new();
        for word in words.into_iter().filter(|w| !w.is_empty()) {
            if line.is_empty() {
                line.push_str(word);
                continue;
            }
            let joined = format!("{line} {word}");
            if self.rich_width(&joined, font)? >= max_width {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            } else {
                line = joined;
            }
        }
        lines.push(line);
        Ok(lines.join("<br/>"))
    }

    /// `label` drawn with its box's top left at (`left`, `top`), its lines
    /// aligned by `align`, its `<text>` of class `class`.
    pub(crate) fn draw_rich(&mut self, parent: NodeId, label: &TextLabel, left: f64, top: f64, align: Align, class: &str) -> Result<NodeId> {
        let g = self.dom.append(parent, "g");
        self.dom.attr(g, "transform", format!("translate({}, {})", num(left), num(top)));
        let label = TextLabel { align, ..label.clone() };
        append_label(&mut self.dom, g, &label, &Look { class, ..Look::default() })?;
        self.theme.write_label(&mut self.dom, g, super::paint::class::bits(class));
        Ok(g)
    }
}

/// The distance from a label's top to the middle of its first line.
pub(super) fn first_line_middle(label: &TextLabel) -> f64 {
    label
        .lines
        .first()
        .map_or(label.height / 2.0, |l| l.baseline - (label.ascent - label.descent) / 2.0)
}

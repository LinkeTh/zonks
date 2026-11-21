//! `createText`: HTML and SVG label text, Markdown and plain, with the
//! label's inline style.
use super::html::html_lines;
use super::markdown::{
    SvgWord, decode_entities, markdown_to_html, non_markdown_lines, non_markdown_to_html, replace_br_tags, replace_icons, split_line_to_fit_width,
    svg_markdown_lines,
};
use super::{HtmlMarkup, LabelBox, Measure, Rect};
use crate::output::svg_text::{Align, TextLabel};
use crate::text::fonts::Font;
use crate::text::measure::{HtmlLayout, TextStyle, ascent_descent, html_blocks_box, html_blocks_text};
use anyhow::{Context, Result, ensure};
use serde_json::Value;

impl Measure<'_> {
    /// The text lines of a measured HTML label box (`measured`, laid out
    /// with `fonts` for `max_width`), centred, in `family`.
    pub(crate) fn text_label(
        &self,
        fonts: &dyn Fn(TextStyle) -> Result<Font>,
        blocks: &[crate::text::measure::HtmlBlock],
        max_width: f64,
        measured: (f64, f64, HtmlLayout),
        family: &str,
    ) -> Result<TextLabel> {
        let regular = fonts(TextStyle::default())?;
        let (lines, fills) = html_blocks_text(self.fonts, fonts, blocks, max_width, measured)?;
        let (ascent, descent) = ascent_descent(self.fonts, regular)?;
        Ok(TextLabel {
            family: self.fonts.drawn_family(family, regular.weight, regular.italic)?,
            size: regular.size,
            weight: regular.weight,
            italic: regular.italic,
            width: measured.0,
            height: measured.1,
            ascent,
            descent,
            align: Align::Center,
            lines,
            fills,
            marks: vec![],
        })
    }

    /// A label holding one `$$…$$` formula (Mermaid renders it with KaTeX
    /// as MathML): the native MathML layout at the label's font size,
    /// drawn as positioned glyphs and rules and centred in a box widened
    /// to `min_width`. Math mixed with text fails explicitly.
    fn math_label(&self, text: &str, size: f64, min_width: f64) -> Result<Option<LabelBox>> {
        if !text.contains("$$") {
            return Ok(None);
        }
        let tex = text
            .trim_matches(|c: char| c.is_ascii_whitespace())
            .strip_prefix("$$")
            .and_then(|t| t.strip_suffix("$$"))
            .filter(|t| !t.contains("$$"))
            .context("math mixed with text in labels is not implemented (a label is one $$…$$ formula)")?;
        let fonts = crate::math::metrics::MathFonts::new(self.fonts)?;
        let drawing = crate::math::layout::draw(tex, &fonts, size)?;
        let width = drawing.width.max(min_width);
        let dx = (width - drawing.width) / 2.0;
        let text = TextLabel {
            size,
            width,
            height: drawing.height,
            marks: drawing.marks.iter().map(|m| m.translated(dx, 0.0)).collect(),
            ..TextLabel::empty()
        };
        let layout = if drawing.width < min_width {
            HtmlLayout::MinWidth
        } else {
            HtmlLayout::Natural
        };
        Ok(Some(LabelBox {
            width,
            height: drawing.height,
            svg: false,
            svg_box: Rect::default(),
            svg_start_x: 0.0,
            svg_lines: vec![],
            c4: None,
            html: Some(HtmlMarkup {
                layout,
                inner: crate::svg::escape(tex),
                classes: "",
                text,
            }),
        }))
    }

    /// `sanitizeText(decodeEntities(label), config)`: the label resolved
    /// once, for `createText`.
    pub(crate) fn resolve_label(&self, raw: &str) -> Result<String> {
        crate::text::sanitize::sanitize_text(&decode_entities(raw), self.config).map_err(anyhow::Error::msg)
    }

    /// `createText(el, text, {useHtmlLabels, markdown, width, minWidth})`:
    /// the measured box of the HTML `div` or the SVG `<text>`.
    pub(crate) fn create_text(&self, text: &str, markdown: bool, html: bool, width: f64, min_width: f64) -> Result<LabelBox> {
        self.create_styled_text(text, markdown, html, width, min_width, TextStyle::default(), None)
    }

    /// The `textContent` of a markdown HTML label's `span.nodeLabel` as
    /// `createText` fills it: `markdownToHTML`, `decodeEntities`,
    /// `replaceIconSubstring`, then `addHtmlSpan`'s `sanitizeText` and
    /// `innerHTML` parsing.
    pub(crate) fn markdown_text_content(&self, text: &str) -> Result<String> {
        ensure!(!text.contains("$$"), "KaTeX labels are not implemented");
        let html = decode_entities(&markdown_to_html(text, self.config)?);
        let html = replace_icons(&html);
        ensure!(!html.contains("$$"), "KaTeX labels are not implemented");
        let sanitized = crate::text::sanitize::sanitize_text(&html, self.config).map_err(anyhow::Error::msg)?;
        let tree = crate::text::html_tree::Tree::parse_fragment(&sanitized, "span");
        Ok(tree.text_content(tree.fragment_root()))
    }

    /// `createText` with SVG text measured centred (`text-anchor: middle`).
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn create_styled_text(
        &self,
        text: &str,
        markdown: bool,
        html: bool,
        width: f64,
        min_width: f64,
        base: TextStyle,
        size: Option<f64>,
    ) -> Result<LabelBox> {
        let mut font = self.label_font()?;
        ensure!(!base.italic || html, "italic SVG labels are not implemented");
        if base.italic || base.bold {
            let family = self.config["themeVariables"]["fontFamily"]
                .as_str()
                .context("themeVariables.fontFamily")?;
            let weight = if base.bold { 700 } else { 400 };
            font = self.fonts.font_or_standard(family, weight, base.italic, font.size)?;
        }
        if let Some(size) = size {
            font.size = size;
        }
        let fonts = |style: TextStyle| -> Result<Font> {
            if style == TextStyle::default() {
                return Ok(font);
            }
            let family = if style.mono {
                "monospace"
            } else {
                self.config["themeVariables"]["fontFamily"]
                    .as_str()
                    .context("themeVariables.fontFamily")?
            };
            let weight = if base.bold { style.weight().max(700) } else { style.weight() };
            self.fonts.font_or_standard(family, weight, style.italic, font.size)
        };
        if html && let Some(math) = self.math_label(text, font.size, min_width)? {
            return Ok(math);
        }
        if html {
            let html = if markdown {
                markdown_to_html(text, self.config)?
            } else {
                non_markdown_to_html(text)
            };
            let (inner, blocks) = html_lines(&html, self.config, self.icons, base, self.stylesheet, font.size)?;
            let measured = html_blocks_box(self.fonts, &fonts, &blocks, width, min_width)?;
            let (w, h, layout) = measured;
            let family = self.config["themeVariables"]["fontFamily"]
                .as_str()
                .context("themeVariables.fontFamily")?;
            let text = self.text_label(&fonts, &blocks, width, measured, family)?;
            return Ok(LabelBox {
                width: w,
                height: h,
                svg: false,
                svg_box: Rect::default(),
                svg_start_x: 0.0,
                svg_lines: vec![],
                c4: None,
                html: Some(HtmlMarkup {
                    layout,
                    inner,
                    classes: "",
                    text,
                }),
            });
        }
        // `sanitizeBR` (`<br\s*/?>` to `<br/>`, then `decodeEntities`), then
        // `markdownToLines` or `nonMarkdownToLines`.
        let sanitized = replace_br_tags(text, false, "<br/>");
        let structured = if markdown {
            svg_markdown_lines(&sanitized)?
        } else {
            non_markdown_lines(&sanitized)
        };
        // `createFormattedText`: a line wider than `width`
        // (`computeWidthOfText`, the test tspan's `getComputedTextLength`:
        // the sum of its inner tspans' advances after white-space
        // collapsing) is split to fit.
        let fits = |line: &[SvgWord]| -> Result<bool> {
            let texts: Vec<String> = line.iter().enumerate().map(|(i, w)| w.run_text(i)).collect();
            let mut length = 0.0;
            let collapsed = crate::text::measure::svg_collapse(&texts)?;
            if self.merged_svg && line.iter().all(|w| w.style == line[0].style) {
                // `getComputedTextLength` of one shaped text.
                let whole: String = collapsed.iter().map(|(_, r)| r.as_str()).collect();
                if !whole.is_empty() {
                    length = crate::text::measure::advance(self.fonts, fonts(line[0].style)?, &whole)?;
                }
                return Ok(length <= width);
            }
            for (i, run) in collapsed {
                length += crate::text::measure::advance(self.fonts, fonts(line[i].style)?, &run)?;
            }
            Ok(length <= width)
        };
        let mut lines: Vec<Vec<SvgWord>> = vec![];
        for line in structured {
            if fits(&line)? {
                lines.push(line);
            } else {
                lines.extend(split_line_to_fit_width(line, &fits)?);
            }
        }
        let size = font.size;
        let mut union: Option<(Rect, Rect)> = None;
        for (i, line) in lines.iter().enumerate() {
            ensure!(!line.is_empty(), "empty SVG label lines are not implemented");
            let runs = line
                .iter()
                .enumerate()
                .map(|(i, w)| Ok((fonts(w.style)?, w.run_text(i))))
                .collect::<Result<Vec<_>>>()?;
            // The tspan's `y = (i * 1.1 - 0.1)em` and `dy = 1.1em`.
            let y_em = i as f64 * 1.1 - 0.1;
            let baseline = y_em * size + 1.1 * size;
            let b = crate::text::measure::svg_text_box_at(self.fonts, &runs, baseline)?;
            // The line's box centred and start-anchored.
            let middle = Rect {
                x: b.x,
                y: b.y,
                w: b.width,
                h: b.height,
            };
            let left = Rect { x: b.start_x, ..middle };
            union = Some(match union {
                None => (middle, left),
                Some((m, s)) => (crate::svg::path::union(m, middle), crate::svg::path::union(s, left)),
            });
        }
        let (b, left) = union.context("empty SVG label")?;
        // `withMinWidth` widens the measured box (not the `<text>`, whose
        // `getBBox()` stays `svg_box`) around its centre; see
        // `label_origin`.
        let width = if b.w < min_width { min_width } else { b.w };
        Ok(LabelBox {
            width,
            height: b.h,
            svg: true,
            svg_box: b,
            svg_start_x: left.x,
            svg_lines: lines,
            c4: None,
            html: None,
        })
    }
}

impl Measure<'_> {
    /// `calculateTextDimensions(text, config).width`: the SVG text width
    /// (rounded) in `sans-serif` and in `fontFamily`, whichever the
    /// comparison of their boxes picks.
    pub(crate) fn calculate_text_width(&self, text: &str) -> Result<f64> {
        if text.is_empty() {
            return Ok(0.0);
        }
        let size = match self.config.get("fontSize") {
            None | Some(Value::Null) => 12.0,
            Some(Value::Number(v)) => v.as_f64().context("fontSize")?,
            Some(Value::String(s)) => s
                .strip_suffix("px")
                .unwrap_or(s)
                .parse()
                .ok()
                .filter(|v: &f64| v.is_finite())
                .with_context(|| format!("fontSize {s:?} is not implemented"))?,
            Some(other) => return Err(crate::diagnostics::unsupported_setting("fontSize", other)),
        };
        let weight = match self.config.get("fontWeight") {
            None | Some(Value::Null) => 400,
            Some(Value::Number(v)) => v.as_u64().filter(|w| (1..=1000).contains(w)).context("fontWeight")? as u16,
            Some(other) => {
                return Err(crate::diagnostics::unsupported_setting("fontWeight", other));
            }
        };
        let family = match self.config.get("fontFamily") {
            None | Some(Value::Null) => "Arial",
            Some(Value::String(s)) => s.as_str(),
            Some(other) => {
                return Err(crate::diagnostics::unsupported_setting("fontFamily", other));
            }
        };
        let (width, _, _) = crate::text::measure::calculate_text_dimensions(self.fonts, text, family, size, weight)?;
        Ok(width)
    }
}

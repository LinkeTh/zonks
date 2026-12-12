//! `createText`: HTML and SVG label text, Markdown and plain, with the
//! label's inline style.
use super::html::html_lines;
use super::markdown::{
    SvgWord, decode_entities, markdown_to_html, non_markdown_lines, non_markdown_to_html, replace_br_tags, replace_icons, split_line_to_fit_width,
    svg_markdown_lines,
};
use super::{HtmlMarkup, LabelBox, Measure, Rect};
use crate::output::svg_text::{Paint, TextLabel};
use crate::text::fonts::Font;
use crate::text::measure::{HtmlBlock, HtmlLayout, HtmlLine, LineHeight, TextStyle, html_blocks_text, html_text_label};
use anyhow::{Context, Result, ensure};
use serde_json::Value;

impl Measure<'_> {
    /// A label holding `$$…$$` formulas (`math::row::label`), centred in
    /// a box widened to `min_width`; with markup or entities beside them
    /// (outside `math::row`'s subset) its raw text, one row like the formula row.
    fn math_label(&self, text: &str, base: TextStyle, fonts: &dyn Fn(TextStyle) -> Result<Font>, min_width: f64) -> Result<Option<LabelBox>> {
        let family = self.config["themeVariables"]["fontFamily"]
            .as_str()
            .context("themeVariables.fontFamily")?;
        if crate::math::row::split(text).is_some() && !crate::math::row::supported(text) {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedMarkup,
                "labels draw KaTeX (`$$…$$`) with markup beside it as their raw text",
            );
            let run = text.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
            let block = HtmlBlock {
                lines: vec![HtmlLine {
                    runs: vec![(run, base)],
                    paints: vec![Paint::default()],
                }],
                line_height: LineHeight::Inherited,
                margin_top: 0.0,
                margin_bottom: 0.0,
                padding: 0.0,
                paint: Paint::default(),
            };
            let (measured, lines) = html_blocks_text(self.fonts, fonts, &[block], f64::INFINITY, min_width)?;
            let label = html_text_label(self.fonts, fonts, lines, measured, family)?;
            let (w, h, layout) = measured;
            return Ok(Some(html_box(w, h, layout, crate::svg::escape(text), label)));
        }
        let label = crate::math::row::label(self.fonts, fonts, family, text, base, LineHeight::Inherited, min_width)?;
        Ok(label.map(|(layout, label)| html_box(label.width, label.height, layout, crate::svg::escape(text), label)))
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
        let html = decode_entities(&markdown_to_html(text, self.config)?);
        let html = replace_icons(&html);
        if crate::math::row::split(&html).is_some() {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedMarkup,
                "text content with KaTeX (`$$…$$`) keeps the formula's raw text",
            );
        }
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
        self.create_padded_text(text, markdown, html, width, min_width, base, size, 0.0)
    }

    /// [`Self::create_styled_text`] with each HTML paragraph padded
    /// vertically by `paragraph_padding` (`html_lines`).
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn create_padded_text(
        &self,
        text: &str,
        markdown: bool,
        html: bool,
        width: f64,
        min_width: f64,
        base: TextStyle,
        size: Option<f64>,
        paragraph_padding: f64,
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
        if html && let Some(math) = self.math_label(text, base, &fonts, min_width)? {
            return Ok(math);
        }
        if html {
            let html = if markdown {
                markdown_to_html(text, self.config)?
            } else {
                non_markdown_to_html(text)
            };
            let (inner, blocks) = html_lines(&html, self.config, self.icons, base, self.stylesheet, font.size, paragraph_padding)?;
            let (measured, text) = html_blocks_text(self.fonts, &fonts, &blocks, width, min_width)?;
            let (w, h, layout) = measured;
            let family = self.config["themeVariables"]["fontFamily"]
                .as_str()
                .context("themeVariables.fontFamily")?;
            let text = html_text_label(self.fonts, &fonts, text, measured, family)?;
            return Ok(html_box(w, h, layout, inner, text));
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
            // An empty line (e.g. a lone code span, which `markdownToLines`
            // drops) is an outer tspan without glyphs: it takes its line
            // index but adds nothing to the `<text>`'s `getBBox()`.
            if line.is_empty() {
                continue;
            }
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
        // A `<text>` without glyphs: `getBBox()` is the empty box at its origin.
        let (b, left) = union.unwrap_or_default();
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

/// An HTML label's measured box.
fn html_box(width: f64, height: f64, layout: HtmlLayout, inner: String, text: TextLabel) -> LabelBox {
    LabelBox {
        width,
        height,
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
        // Unreadable values are the defaults.
        let size = match self.config.get("fontSize") {
            Some(Value::Number(v)) => v.as_f64(),
            Some(Value::String(s)) => s.strip_suffix("px").unwrap_or(s).parse().ok(),
            _ => None,
        }
        .filter(|v: &f64| v.is_finite() && *v >= 0.0)
        .unwrap_or(12.0);
        let weight = match self.config.get("fontWeight") {
            Some(Value::Number(v)) => v.as_u64().filter(|w| (1..=1000).contains(w)).map_or(400, |w| w as u16),
            _ => 400,
        };
        let family = self.config.get("fontFamily").and_then(Value::as_str).unwrap_or("Arial");
        let (width, _, _) = crate::text::measure::calculate_text_dimensions(self.fonts, text, family, size, weight)?;
        Ok(width)
    }
}

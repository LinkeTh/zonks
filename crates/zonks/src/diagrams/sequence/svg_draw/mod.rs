//! Mermaid's sequence `svgDraw.js` (with `svgDrawCommon.ts` and
//! `actorBands.ts`): the participant shapes, text, loops, activations,
//! boxes, popups and the static definitions, drawn into [`Dom`].
use super::conf::{Conf, FontConf};
use crate::output::dom::{Dom, NodeId, num};
use crate::output::svg_text::{Align, Paint, TextLabel};
use crate::text::fonts::FontBook;
use crate::text::measure::{
    HtmlBlock, HtmlLine, LineHeight, TextStyle, WhiteSpace, html_blocks_text, html_text_label, normal_line_spacing, split_line_breaks,
};
use crate::text::sanitize::text_value;
use anyhow::{Context, Result, ensure};
use paint::{El, Tag, class};
use rustc_hash::FxHashMap;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;

mod actor;
mod blocks;
mod boxed_actors;
mod defs;
mod figure_actors;
pub(crate) mod paint;
mod popup;
mod rich;
#[cfg(test)]
mod tests;

pub(crate) const ACTOR_TYPE_WIDTH: f64 = 18.0 * 2.0;
const ACTOR_GLYPH_TOP: f64 = -5.0;
const ACTOR_GLYPH_BOTTOM: f64 = 60.0;
const ACTOR_GLYPH_HEIGHT: f64 = ACTOR_GLYPH_BOTTOM - ACTOR_GLYPH_TOP;
pub(crate) const GLYPH_BAND_HEIGHT: f64 = 44.0;
const GLYPH_LABEL_GAP: f64 = 6.0;
const LABEL_LIFELINE_GAP: f64 = 6.0;
const ZERO_WIDTH_SPACE: &str = "\u{200b}";
/// A browser's default `body` `font-size`, where `calculateMathMLDimensions`
/// measures formulas.
const BODY_FONT_SIZE: f64 = 16.0;

/// Whether [`Draw::math`] lays `text` out: a formula, each line between
/// line breaks a `math::row` or text without markup or `$$`.
pub(crate) fn math_supported(text: &str) -> bool {
    text.contains("$$")
        && split_line_breaks(text)
            .iter()
            .all(|row| crate::math::row::supported(row) || !row.contains(['<', '&']) && !row.contains("$$"))
}

/// `actorStackHeight(textHeight)`.
pub(crate) fn actor_stack_height(text_height: f64) -> f64 {
    GLYPH_BAND_HEIGHT + GLYPH_LABEL_GAP + text_height + LABEL_LIFELINE_GAP
}

/// An actor with its rendering data.
#[derive(Clone, Debug)]
pub(crate) struct RActor {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) wrap: bool,
    pub(crate) kind: String,
    pub(crate) seq_box: Option<usize>,
    pub(crate) prev_actor: Option<String>,
    pub(crate) next_actor: Option<String>,
    pub(crate) links: super::db::Links,
    pub(crate) properties: Map<String, Value>,
    pub(crate) x: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) margin: Option<f64>,
    pub(crate) starty: f64,
    pub(crate) stopy: Option<f64>,
    pub(crate) actor_cnt: Option<i64>,
    pub(crate) rect_data: Option<Rect>,
    pub(crate) actor_text_height: Option<f64>,
}

/// `getNoteRect()` with the fields the shapes set.
#[derive(Clone, Debug)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) fill: Option<String>,
    pub(crate) stroke: Option<String>,
    pub(crate) rx: f64,
    pub(crate) ry: f64,
    pub(crate) name: Option<String>,
    pub(crate) class: Option<String>,
}

impl Rect {
    pub(crate) fn note() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
            fill: Some("#EDF2AE".into()),
            stroke: Some("#666".into()),
            rx: 0.0,
            ry: 0.0,
            name: None,
            class: None,
        }
    }
}

/// A `textObj` for `drawText`.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextData<'f> {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: Option<f64>,
    pub(crate) height: Option<f64>,
    pub(crate) text: String,
    pub(crate) class: Option<Cow<'f, str>>,
    pub(crate) dy: Option<Cow<'f, str>>,
    pub(crate) fill: Option<String>,
    pub(crate) font: Option<&'f FontConf>,
    pub(crate) anchor: Option<Cow<'f, str>>,
    pub(crate) valign: Option<Cow<'f, str>>,
    pub(crate) text_margin: f64,
    pub(crate) tspan: bool,
    pub(crate) dominant_baseline: Option<Cow<'f, str>>,
    pub(crate) alignment_baseline: Option<Cow<'f, str>>,
}

/// The header or footer band geometry (`actorBands.ts`).
#[derive(Clone, Copy, Debug)]
struct Bands {
    lifeline_start_y: f64,
    glyph_bottom_y: f64,
    label_center_y: f64,
}

/// One font's measurements in [`Draw::dims`] and [`Draw::text_bbox_height`]:
/// the font as `conf` holds it, resolved once to the family, size and weight
/// it measures in, and its texts' measurements.
pub(crate) struct FontMemo {
    font: FontConf,
    family: String,
    size: f64,
    weight: u16,
    dims: FxHashMap<String, (f64, f64, f64)>,
    bbox: FxHashMap<String, f64>,
}

pub(crate) struct Draw<'a> {
    pub(crate) dom: Dom,
    pub(crate) conf: &'a Conf<'a>,
    pub(crate) book: &'a FontBook<'a>,
    /// This render's measurements by font (a render has a handful), so each
    /// text is measured once per font.
    pub(crate) font_memo: RefCell<Vec<FontMemo>>,
    /// This render's KaTeX labels, by text, font size (its bits) and
    /// whether text lines wrap.
    pub(crate) math_memo: RefCell<HashMap<(String, u64, bool), TextLabel>>,
    pub(crate) id: String,
    /// The lifelines drawn so far, less one (Mermaid's `actorCnt`).
    pub(crate) actor_cnt: i64,
    /// What the label path reads (`rich`).
    pub(crate) labels: Labels<'a>,
    /// The theme's paint (Mermaid 13's SVG: written by the painter).
    pub(crate) theme: paint::Theme,
    /// The drop shadow's definition, once inserted.
    pub(crate) shadow: Option<NodeId>,
    /// Each lifeline drawn, by its number (`actorCnt`).
    pub(crate) lifelines: FxHashMap<i64, NodeId>,
}

/// What Mermaid 13's label path reads for sequence labels (`rich`).
pub(crate) struct Labels<'a> {
    /// The effective configuration (`imageLabels`, the link policy).
    pub(crate) config: &'a Value,
    /// The registered icon packs, for Font Awesome references.
    pub(crate) icons: &'a crate::engine::IconPacks,
    /// `markdownAlwaysOn`: every label is Markdown.
    pub(crate) markdown: bool,
    /// This render's labels, by text, Markdown and font.
    pub(crate) memo: RefCell<HashMap<(String, bool, usize), TextLabel>>,
}

const COLOR_THEMES: [&str; 2] = ["redux-color", "redux-dark-color"];

/// `paletteColor(palette, index)`.
fn palette_color(palette: &Value, index: usize) -> Option<String> {
    let a = palette.as_array().filter(|a| !a.is_empty())?;
    a[index % a.len()].as_str().map(str::to_owned)
}

impl Draw<'_> {
    /// The `data-id` of a shape part of actor `a`, `-bottom` on its footer
    /// copy (Mermaid's id without the diagram's: nothing refers to it).
    fn part_data_id(name: &str, a: &RActor, footer: bool) -> Result<String> {
        let cnt = a.actor_cnt.context("an actor part before its lifeline")?;
        let bottom = if footer { "-bottom" } else { "" };
        Ok(format!("{name}{cnt}{bottom}"))
    }

    pub(crate) fn root(&self) -> NodeId {
        Dom::ROOT
    }

    fn color_theme(&self) -> bool {
        COLOR_THEMES.contains(&self.conf.theme.as_str())
    }

    fn drop_shadow(&self) -> String {
        format!("url(#{}-drop-shadow)", self.id)
    }

    /// `calculateTextDimensions(text, font)`: `(width, height, lineHeight)`,
    /// measured in the family the text is drawn in. Mermaid's probe drops a
    /// `;`-ended family and measures in the page's serif while the drawn
    /// text inherits the root family, so wider fonts overflowed their boxes.
    pub(crate) fn dims(&self, text: &str, font: &FontConf) -> Result<(f64, f64, f64)> {
        font.size()?;
        ensure!(!font.family.is_empty(), "sequence fonts without a family");
        let at = self.font_memo_index(font)?;
        let dims = {
            let memo = self.font_memo.borrow();
            let m = &memo[at];
            if let Some(dims) = m.dims.get(text) {
                return Ok(*dims);
            }
            crate::text::measure::calculate_text_dimensions(self.book, text, &m.family, m.size, m.weight)?
        };
        self.font_memo.borrow_mut()[at].dims.insert(text.to_owned(), dims);
        Ok(dims)
    }

    /// The index of `font`'s entry in [`Self::font_memo`], resolved (size,
    /// drawn family, weight) and added on first use.
    fn font_memo_index(&self, font: &FontConf) -> Result<usize> {
        if let Some(at) = self.font_memo.borrow().iter().position(|m| m.font == *font) {
            return Ok(at);
        }
        let (size, _) = font.size()?;
        let family = self.drawn_family(font)?;
        let weight = font.weight()?;
        let mut memo = self.font_memo.borrow_mut();
        memo.push(FontMemo {
            font: font.clone(),
            family,
            size,
            weight,
            dims: FxHashMap::default(),
            bbox: FxHashMap::default(),
        });
        Ok(memo.len() - 1)
    }

    /// The KaTeX label of `text` (`math::row`) as `drawKatex`'s `div` lays it
    /// out in the diagram root's font (`line-height: normal`), or `None` for
    /// text outside the native subset (drawn as its raw text).
    pub(crate) fn math(&self, text: &str) -> Result<Option<TextLabel>> {
        // The root's `font-size` (`themeVariables.fontSize`).
        let size = match self.conf.theme_variables.get("fontSize") {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(s)) => s.trim().trim_end_matches("px").parse().ok(),
            _ => None,
        }
        .filter(|v: &f64| v.is_finite() && *v > 0.0)
        .unwrap_or(BODY_FONT_SIZE);
        // The `foreignObject` starts 0 wide: its `fit-content` box takes the
        // min-content width, text lines wrapping at every word that fits no more.
        self.math_at(text, size, true)
    }

    /// [`Self::math`] at `size` px, text lines wrapped to the min-content
    /// width when `wrap`. `renderKatexSanitized` makes each line (between
    /// line breaks) a `div`: a centred flex row with a formula, else left
    /// aligned text; the lines stack.
    fn math_at(&self, text: &str, size: f64, wrap: bool) -> Result<Option<TextLabel>> {
        if !math_supported(text) {
            return Ok(None);
        }
        let key = (text.to_owned(), size.to_bits(), wrap);
        if let Some(label) = self.math_memo.borrow().get(&key) {
            return Ok(Some(label.clone()));
        }
        let root = self
            .conf
            .theme_variables
            .get("fontFamily")
            .and_then(Value::as_str)
            .context("sequence text without a family")?;
        let family = root.split(';').next().unwrap_or(root);
        let fonts = |style: TextStyle| self.book.font_or_standard(family, style.weight, style.italic, size);
        let line = LineHeight::Px(normal_line_spacing(self.book, fonts(TextStyle::default())?)?);
        let text_label = |row: &str, max_width: f64| -> Result<TextLabel> {
            let row = text_value(row).split_ascii_whitespace().collect::<Vec<_>>().join(" ");
            let runs: Vec<_> = (!row.is_empty()).then(|| (row, TextStyle::default())).into_iter().collect();
            let block = HtmlBlock {
                lines: vec![HtmlLine {
                    paints: vec![Paint::default(); runs.len()],
                    runs,
                    preserved: None,
                }],
                line_height: line,
                margin_top: 0.0,
                margin_bottom: 0.0,
                padding: 0.0,
                paint: Paint::default(),
            };
            let (measured, lines) = html_blocks_text(self.book, &fonts, &[block], max_width, 0.0, WhiteSpace::Normal)?;
            html_text_label(self.book, &fonts, lines, measured, family)
        };
        let rows = split_line_breaks(text);
        let mut parts = vec![];
        for row in &rows {
            parts.push(match crate::math::row::split(row) {
                Some((prose, formulas)) => {
                    // The characters their entity codes (`#35;`) stand for.
                    let plain = |parts: Vec<&str>| parts.into_iter().map(text_value).collect::<Vec<_>>();
                    let (prose, formulas) = (plain(prose), plain(formulas));
                    let label = crate::math::row::label(self.book, &fonts, family, (&prose, &formulas), TextStyle::default(), line, 0.0)?;
                    Some(label.1)
                }
                None => None,
            });
        }
        // The widest formula row or word.
        let mut min_content: f64 = 0.0;
        for (row, part) in rows.iter().zip(&parts) {
            min_content = min_content.max(match part {
                Some(label) => label.width,
                None => text_label(row, 0.0)?.width,
            });
        }
        let max_width = if wrap { min_content } else { f64::INFINITY };
        let parts = rows
            .iter()
            .zip(parts)
            .map(|(row, part)| Ok((part.is_none(), part.map_or_else(|| text_label(row, max_width), Ok)?)))
            .collect::<Result<Vec<_>>>()?;
        let width = parts.iter().map(|(_, p)| p.width).fold(0.0, f64::max);
        let base = parts
            .iter()
            .find(|(_, p)| !p.lines.is_empty())
            .map_or_else(|| parts[0].1.clone(), |(_, p)| p.clone());
        let mut label = TextLabel {
            width,
            height: 0.0,
            lines: vec![],
            marks: vec![],
            fills: vec![],
            ..base
        };
        for (is_text, part) in parts {
            let y = label.height;
            label.lines.extend(part.lines.into_iter().map(|mut l| {
                l.baseline += y;
                // A centred line as wide as the box starts at its left edge.
                if is_text {
                    l.width = width;
                }
                l
            }));
            let dx = (width - part.width) / 2.0;
            label.marks.extend(part.marks.iter().map(|f| f.translated(dx, y)));
            label.height += part.height;
        }
        self.math_memo.borrow_mut().insert(key, label.clone());
        Ok(Some(label))
    }

    /// `calculateMathMLDimensions` (the `div`'s whole-pixel client size) for
    /// KaTeX text, else [`Self::dims`]. That `div` sits in the page's `body`,
    /// not the diagram, so the formula takes the browser's default size.
    pub(crate) fn label_dims(&self, text: &str, font: &FontConf) -> Result<(f64, f64, f64)> {
        Ok(match self.math_at(text, BODY_FONT_SIZE, false)? {
            Some(label) => (label.width.round(), label.height.round(), label.height.round()),
            None => self.text_dims(text, font)?,
        })
    }

    /// The size of `text` as drawn without formulas: by the label path
    /// ([`Self::rich`]: `(width, height, height / lines)`), else
    /// [`Self::dims`].
    pub(crate) fn text_dims(&self, text: &str, font: &FontConf) -> Result<(f64, f64, f64)> {
        Ok(match self.rich(text, font)? {
            Some(label) => (label.width, label.height, label.height / label.lines.len().max(1) as f64),
            None => self.dims(text, font)?,
        })
    }

    /// `drawKatex`'s `foreignObject`: `label` with its box's top left at
    /// (`x`, `y`).
    pub(crate) fn draw_math(&mut self, parent: NodeId, label: &TextLabel, x: f64, y: f64) -> Result<()> {
        let g = self.dom.append(parent, "g");
        self.dom.attr(g, "transform", format!("translate({}, {})", num(x), num(y)));
        crate::output::svg_text::append_label(&mut self.dom, g, label, &crate::output::svg_text::Look::default())?;
        self.theme.write_label(&mut self.dom, g, 0);
        Ok(())
    }

    /// Writes the paint of the element `node` of the kind `el`, its
    /// attributes set ([`paint::Theme::write`]).
    pub(crate) fn paint(&mut self, node: NodeId, el: El) {
        self.theme.write(&mut self.dom, node, el);
    }

    /// The family `font`'s text is drawn in: a dropped declaration inherits
    /// the diagram root's family, the theme's `fontFamily` up to the `;` that
    /// ends it in the stylesheet.
    fn drawn_family(&self, font: &FontConf) -> Result<String> {
        if !crate::text::fonts::dropped_family(&font.family) {
            return Ok(font.family.clone());
        }
        let root = self
            .conf
            .theme_variables
            .get("fontFamily")
            .and_then(serde_json::Value::as_str)
            .context("sequence text without a family")?;
        Ok(root.split(';').next().unwrap_or(root).to_owned())
    }

    /// `utils.wrapLabel(label, maxWidth, font)`.
    pub(crate) fn wrap_label(&self, label: &str, max_width: f64, font: &FontConf) -> Result<String> {
        if self.is_rich(label) {
            return self.wrap_rich(label, max_width, font);
        }
        crate::text::measure::wrap_label(label, max_width, &|t: &str| Ok(self.dims(t, font)?.0))
    }

    /// The SVG text box height of `text` in `font` (`getBBox().height`).
    fn text_bbox_height(&self, text: &str, font: &FontConf) -> Result<f64> {
        let at = self.font_memo_index(font)?;
        let height = {
            let memo = self.font_memo.borrow();
            let m = &memo[at];
            if let Some(height) = m.bbox.get(text) {
                return Ok(*height);
            }
            let f = self.book.font_or_standard(&m.family, m.weight, false, m.size)?;
            crate::text::measure::svg_text_box_at(self.book, &[(f, text.to_owned())], 0.0)?.height
        };
        self.font_memo.borrow_mut()[at].bbox.insert(text.to_owned(), height);
        Ok(height)
    }

    /// `svgDrawCommon.drawRect` (and `svgDraw.drawRect`'s `data-look`).
    pub(crate) fn draw_rect(&mut self, elem: NodeId, r: &Rect) -> NodeId {
        self.draw_rect_look(elem, r, true)
    }

    /// `svgDrawCommon.drawRect`, with the default `data-look` when `look`.
    fn draw_rect_look(&mut self, elem: NodeId, r: &Rect, look: bool) -> NodeId {
        let d = &mut self.dom;
        let rect = d.append(elem, "rect");
        d.attr_num(rect, "x", r.x);
        d.attr_num(rect, "y", r.y);
        match &r.fill {
            Some(f) => d.attr(rect, "fill", f.as_str()),
            None => d.remove_attr(rect, "fill"),
        }
        match &r.stroke {
            Some(s) => d.attr(rect, "stroke", s.as_str()),
            None => d.remove_attr(rect, "stroke"),
        }
        d.attr_num(rect, "width", r.width);
        d.attr_num(rect, "height", r.height);
        if let Some(n) = r.name.as_ref().filter(|n| !n.is_empty()) {
            d.attr(rect, "name", n.as_str());
        }
        if r.rx != 0.0 && !r.rx.is_nan() {
            d.attr_num(rect, "rx", r.rx);
        }
        if r.ry != 0.0 && !r.ry.is_nan() {
            d.attr_num(rect, "ry", r.ry);
        }
        if let Some(c) = r.class.as_ref().filter(|c| !c.is_empty()) {
            d.attr(rect, "class", c.as_str());
        }
        if look {
            self.dom.attr(rect, "data-look", "default");
        }
        rect
    }

    /// `svgDrawCommon.drawBackgroundRect(elem, bounds)`.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn draw_background_rect(
        &mut self,
        elem: NodeId,
        startx: f64,
        starty: f64,
        stopx: f64,
        stopy: f64,
        fill: Option<String>,
        stroke: Option<String>,
    ) {
        let r = Rect {
            x: startx,
            y: starty,
            width: stopx - startx,
            height: stopy - starty,
            fill,
            stroke,
            rx: 0.0,
            ry: 0.0,
            name: None,
            class: Some("rect".into()),
        };
        // `svgDrawCommon.drawRect`: without the `data-look`.
        let rect = self.draw_rect_look(elem, &r, false);
        self.paint(rect, El::new(Tag::Rect, class::RECT).in_g(elem != Dom::ROOT));
        self.dom.lower(rect);
    }

    /// `drawText(elem, textData)`: one `<text>` per line.
    pub(crate) fn draw_text(&mut self, elem: NodeId, t: &mut TextData<'_>) -> Result<Vec<(NodeId, f64)>> {
        align_anchor(t);
        let t = &*t;
        if let Some(font) = t.font
            && let Some(label) = self.rich(&t.text, font)?
        {
            return self.draw_rich_text(elem, t, font, &label);
        }
        let lines = split_line_breaks(&t.text);
        let (font_size, font_px) = match t.font {
            Some(f) => {
                let (n, css) = f.size()?;
                (Some(n), Some(css))
            }
            None => (None, None),
        };
        let mut prev_text_height = 0.0;
        let mut text_height = 0.0;
        let valigned = t.valign.is_some() && t.text_margin > 0.0;
        let (y0, margin, valign) = (t.y, t.text_margin, t.valign.as_deref());
        let yfunc = move |prev: f64, height: f64| -> f64 {
            if !valigned {
                return y0;
            }
            match valign {
                Some("top" | "start") => (y0 + margin + 0.5).floor(),
                Some("middle" | "center") => (y0 + (prev + height + margin) / 2.0 + 0.5).floor(),
                Some("bottom" | "end") => (y0 + (prev + height + 2.0 * margin) - margin + 0.5).floor(),
                _ => y0,
            }
        };
        let classes = t.class.as_deref().map_or(0, class::bits);
        let mut out = vec![];
        for (i, line) in lines.iter().enumerate() {
            let mut dy = 0.0;
            if t.text_margin == 0.0
                && let Some(size) = font_size
            {
                dy = i as f64 * size;
            }
            let d = &mut self.dom;
            let text = d.append(elem, "text");
            d.attr_num(text, "x", t.x);
            d.attr_num(text, "y", yfunc(prev_text_height, text_height));
            text_line_attrs(d, text, t, font_px, dy)?;
            self.theme.write(d, text, El::new(Tag::Text, classes));
            let line = text_value(line);
            let content = if line.is_empty() { ZERO_WIDTH_SPACE } else { line.as_str() };
            // d3's `text()`: markup stays text (escaped on output).
            if t.tspan {
                let span = d.append(text, "tspan");
                d.attr_num(span, "x", t.x);
                if let Some(fill) = &t.fill {
                    d.attr(span, "fill", fill.as_str());
                }
                self.theme.write(d, span, El::tspan_in_text(classes));
                d.text(span, content);
            } else {
                d.text(text, content);
            }
            let mut height = 0.0;
            if valigned || t.class.as_deref() == Some("noteText") || t.class.as_deref() == Some("loopText") {
                let font = t.font.context("measured text without a font")?;
                height = self.text_bbox_height(content, font)?;
            }
            if valigned {
                text_height += height;
                prev_text_height = text_height;
            }
            out.push((text, height));
        }
        Ok(out)
    }

    /// [`Self::draw_text`] for a label the label path draws: its first line
    /// where `drawText` puts the middle of the first line, its lines aligned
    /// to the anchor.
    fn draw_rich_text(&mut self, elem: NodeId, t: &TextData<'_>, font: &FontConf, label: &TextLabel) -> Result<Vec<(NodeId, f64)>> {
        let (size, _) = font.size()?;
        let valigned = t.valign.is_some() && t.text_margin > 0.0;
        let y = if valigned {
            first_line_y(t.y, t.text_margin, t.valign.as_deref())
        } else {
            t.y
        };
        // `dy`: `1em` where set, else the first line's 0.
        let dy = if t.dy.as_deref() == Some("1em") { size } else { 0.0 };
        // An alphabetic baseline sits about a third of the size below the
        // line's middle.
        let shift = if t.dominant_baseline.is_some() { 0.0 } else { size / 3.0 };
        let middle = y + dy - shift;
        let (left, align) = match t.anchor.as_deref() {
            Some("middle" | "center") => (t.x - label.width / 2.0, Align::Center),
            Some("end" | "right") => (t.x - label.width, Align::End),
            _ => (t.x, Align::Start),
        };
        let class = t.class.as_deref().unwrap_or_default();
        let g = self.draw_rich(elem, label, left, middle - rich::first_line_middle(label), align, class)?;
        Ok(vec![(g, label.height)])
    }

    /// `drawLabel(elem, txtObject)`: the label box polygon and its text.
    fn draw_label(&mut self, elem: NodeId, t: &mut TextData<'_>) -> Result<NodeId> {
        let (x, y) = (t.x, t.y);
        let (w, h) = (t.width.unwrap_or(f64::NAN), t.height.unwrap_or(f64::NAN));
        let cut = 7.0;
        let corners = [(x, y), (x + w, y), (x + w, y + h - cut), (x + w - cut * 1.2, y + h), (x, y + h)];
        let mut points = String::with_capacity(64);
        for (i, (px, py)) in corners.into_iter().enumerate() {
            if i > 0 {
                points.push(' ');
            }
            push_num(&mut points, px);
            points.push(',');
            push_num(&mut points, py);
        }
        let polygon = self.dom.append(elem, "polygon");
        self.dom.attr(polygon, "points", points);
        self.dom.attr(polygon, "class", "labelBox");
        self.paint(polygon, El::new(Tag::Other, class::LABEL_BOX));
        t.y += h / 2.0;
        self.draw_text(elem, t)?;
        Ok(polygon)
    }

    /// `_drawTextCandidateFunc(conf, hasKatex(content))` for an actor's
    /// description.
    #[expect(clippy::too_many_arguments)]
    fn text_candidate(&mut self, content: &str, g: NodeId, x: f64, y: f64, width: f64, height: f64, class: &str) -> Result<()> {
        // `byKatex`: a `foreignObject` of the formula's `body` size centred
        // in the box, the formula at the diagram's size centred across its top.
        if let Some(label) = self.math(content)? {
            let (_, h, _) = self.label_dims(content, &self.conf.actor_font)?;
            return self.draw_math(g, &label, x + width / 2.0 - label.width / 2.0, y + height / 2.0 - h / 2.0);
        }
        if let Some(label) = self.rich(content, &self.conf.actor_font)? {
            let (left, top) = (x + width / 2.0 - label.width / 2.0, y + height / 2.0 - label.height / 2.0);
            self.draw_rich(g, &label, left, top, Align::Center, class)?;
            return Ok(());
        }
        self.by_tspan(content, g, x, y, width, height, class)
    }

    /// `byTspan`: one text per line, centred in the box.
    #[expect(clippy::too_many_arguments)]
    fn by_tspan(&mut self, content: &str, g: NodeId, x: f64, y: f64, width: f64, height: f64, class: &str) -> Result<()> {
        let (size, px) = self.conf.actor_font.size()?;
        let weight = self.conf.actor_font.weight_css();
        let family = self.conf.actor_font.family.as_str();
        let lines = split_line_breaks(content);
        let count = lines.len() as f64;
        let classes = class::bits(class);
        for (i, line) in lines.iter().enumerate() {
            let dy = i as f64 * size - (size * (count - 1.0)) / 2.0;
            let d = &mut self.dom;
            let text = d.append(g, "text");
            d.attr_num(text, "x", x + width / 2.0);
            // Set to `y` first, moved to the middle below: the attribute
            // keeps its place.
            d.attr_num(text, "y", y + height / 2.0);
            d.style(text, "text-anchor", Some("middle"))?;
            d.style(text, "font-size", Some(px))?;
            d.style(text, "font-weight", Some(weight))?;
            d.style(text, "font-family", Some(family))?;
            let span = d.append(text, "tspan");
            d.attr_num(span, "x", x + width / 2.0);
            d.attr_num(span, "dy", dy);
            self.theme.write(d, span, El::tspan_in_text(classes));
            d.text(span, &text_value(line));
            d.attr(text, "dominant-baseline", "central");
            d.attr(text, "alignment-baseline", "central");
            d.attr(text, "class", class);
            self.theme.write(d, text, El::new(Tag::Text, classes));
        }
        Ok(())
    }
}

/// [`num`] appended to `out`.
fn push_num(out: &mut String, value: f64) {
    if value.is_finite() {
        zonks_num::number::push_finite(out, value);
    } else {
        out.push_str(&num(value));
    }
}

/// `drawText`'s `yfunc` for the first line: the `y` of a text aligned by
/// `valign` with `margin`.
fn first_line_y(y0: f64, margin: f64, valign: Option<&str>) -> f64 {
    match valign {
        Some("top" | "start") => (y0 + margin + 0.5).floor(),
        Some("middle" | "center") => (y0 + margin / 2.0 + 0.5).floor(),
        Some("bottom" | "end") => (y0 + margin + 0.5).floor(),
        _ => y0,
    }
}

/// `drawText`'s anchor handling: moves `x` to the anchor and sets the
/// middle baselines when the text has an anchor and a width.
fn align_anchor(t: &mut TextData<'_>) {
    let (Some(anchor), Some(width)) = (t.anchor.as_deref(), t.width) else {
        return;
    };
    let (x, a) = match anchor {
        "left" | "start" => ((t.x + t.text_margin + 0.5).floor(), "start"),
        "middle" | "center" => ((t.x + width / 2.0 + 0.5).floor(), "middle"),
        "right" | "end" => ((t.x + width - t.text_margin + 0.5).floor(), "end"),
        _ => return,
    };
    t.x = x;
    t.anchor = Some(a.into());
    t.dominant_baseline = Some("middle".into());
    t.alignment_baseline = Some("middle".into());
}

/// The anchor, font, fill, class and `dy` attributes of one `drawText` line.
fn text_line_attrs(d: &mut Dom, text: NodeId, t: &TextData<'_>, font_px: Option<&str>, dy: f64) -> Result<()> {
    if let Some(a) = &t.anchor {
        d.attr(text, "text-anchor", a.as_ref());
        if let Some(b) = &t.dominant_baseline {
            d.attr(text, "dominant-baseline", b.as_ref());
        }
        if let Some(b) = &t.alignment_baseline {
            d.attr(text, "alignment-baseline", b.as_ref());
        }
    }
    if let Some(f) = &t.font {
        d.style(text, "font-family", Some(&f.family))?;
    }
    if let Some(px) = font_px {
        d.style(text, "font-size", Some(px))?;
    }
    if let Some(f) = &t.font {
        d.style(text, "font-weight", Some(f.weight_css()))?;
    }
    if let Some(fill) = &t.fill {
        d.attr(text, "fill", fill.as_str());
    }
    if let Some(c) = &t.class {
        d.attr(text, "class", c.as_ref());
    }
    if let Some(dy_attr) = &t.dy {
        d.attr(text, "dy", dy_attr.as_ref());
    } else if dy != 0.0 {
        d.attr_num(text, "dy", dy);
    }
    Ok(())
}

/// A loop model (`createLoop`).
#[derive(Clone, Debug, Default)]
pub(crate) struct LoopModel {
    pub(crate) startx: Option<f64>,
    pub(crate) starty: f64,
    pub(crate) stopx: Option<f64>,
    pub(crate) stopy: Option<f64>,
    pub(crate) title: Option<String>,
    pub(crate) height: f64,
    pub(crate) fill: Option<String>,
    pub(crate) sections: Option<Vec<Section>>,
    pub(crate) section_titles: Option<Vec<Option<String>>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Section {
    pub(crate) y: f64,
    pub(crate) height: f64,
}

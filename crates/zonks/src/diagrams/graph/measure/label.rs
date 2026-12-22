//! Label measurement: `labelHelper`, `createText`, cluster titles, edge
//! labels and C4 labels.
use super::style::{
    label_font_family, label_font_size, label_italic, label_nowrap, label_text_align, label_weight, styles_to_strings, warn_unmeasured_label_styles,
};
use super::{C4Sections, LabelBox, Measure, Overrides, Rect};
use crate::diagrams::graph::data::{LayoutEdge, LayoutNode};
use crate::diagrams::label::LabelText;
use crate::output::dom::Fragment;
use crate::svg::common::number as n;
use crate::text::fonts::Font;
use crate::text::inline::{Anchor, LabelFont, Placed};
use crate::text::measure::TextStyle;
use anyhow::{Context, Result, ensure};

/// The deterministic shaping charge of a measured set of labels. Layout
/// and painting each account for their use of a label, even when sharing
/// its already measured box.
pub(crate) struct LabelWork(u64);

impl LabelWork {
    pub(crate) fn measure<T>(meter: Option<&zonks_flow::meter::Meter>, measure: impl FnOnce() -> Result<T>) -> Result<(T, Self)> {
        let before = meter.map_or(0, |m| m.spent());
        let value = measure()?;
        Ok((value, Self(meter.map_or(0, |m| m.spent() - before))))
    }

    pub(crate) fn replay(&self, measure: impl FnOnce() -> Result<()>) -> Result<()> {
        if self.0 != 0
            && let Some(meter) = zonks_flow::meter::current()
        {
            if self.0 > meter.limit().saturating_sub(meter.spent()) {
                // At the limit, keep the exact failing label, diagnostic
                // and spent units of the original sequence of charges.
                return measure();
            }
            meter.charge(self.0, zonks_flow::meter::Stage::TextShaping)?;
        }
        Ok(())
    }
}

pub(crate) struct TerminalLabel<'a> {
    pub(crate) key: &'static str,
    pub(crate) text: &'a str,
    pub(crate) label: LabelBox,
}

pub(crate) struct MeasuredTerminals<'a> {
    pub(crate) labels: Vec<TerminalLabel<'a>>,
    pub(crate) work: LabelWork,
}

/// A diagram's title, measured ([`Measure::title`]).
pub(crate) struct Title {
    pub(crate) text: LabelText,
    /// The title laid out with its markup; `None` for plain text.
    pub(crate) laid: Option<crate::output::svg_text::TextLabel>,
    /// Its first baseline.
    pub(crate) baseline: f64,
    /// Its box when centred on `x = 0`.
    pub(crate) bounds: Rect,
}

impl Title {
    /// Where a laid out title goes: centred on `x`, its first baseline at
    /// `baseline`.
    pub(crate) fn place<'a>(x: f64, baseline: f64) -> Placed<'a> {
        Placed {
            x,
            y: baseline,
            anchor: Anchor::Middle,
            ..Default::default()
        }
    }
}

impl Measure<'_> {
    /// `flowchart.wrappingWidth` (a numeric string reads as its number), or
    /// its override.
    fn wrapping_width(&self, default: f64) -> f64 {
        match self.overrides.wrapping_width {
            Some(width) => width,
            None => crate::config::number_at(self.config.pointer("/flowchart/wrappingWidth"), default, Some("flowchart.wrappingWidth")),
        }
    }
    /// The label font: `themeVariables.fontFamily` (`.label`) at
    /// `themeVariables.fontSize` (inherited from the diagram root).
    pub(crate) fn label_font(&self) -> Result<Font> {
        let family = self.font_family()?;
        let size = self.theme_font_size().context("themeVariables.fontSize")?;
        let size: f64 = size
            .strip_suffix("px")
            .and_then(|s| s.parse().ok())
            .filter(|s: &f64| s.is_finite() && *s > 0.0)
            .with_context(|| format!("unsupported font size {size:?}"))?;
        self.fonts.font_or_standard(family, 400, false, size)
    }

    /// A markdown cluster title as `insertCluster` paints it: `createText`
    /// at the cluster's `width`.
    pub(crate) fn markdown_cluster_title(&self, node: &LayoutNode, width: f64) -> Result<Option<LabelBox>> {
        if node.label.is_empty() {
            return Ok(None);
        }
        ensure!(node.icon.is_none() && node.img.is_none(), "icon and image labels are not implemented");
        // `createText` without its configuration argument: markdown keeps
        // its default `markdownAutoWrap`.
        let measure = Measure {
            overrides: Overrides {
                default_markdown_auto_wrap: true,
                ..self.overrides
            },
            ..*self
        };
        Ok(Some(measure.create_text(
            &super::markdown::decode_entities(&node.label),
            true,
            true,
            width,
            0.0,
        )?))
    }

    /// A diagram's title (Mermaid's `insertTitle`: the diagram's font,
    /// `text-anchor: middle`) with its first baseline at `baseline`.
    /// `size` is the title class's font size (`None`: inherited from the
    /// diagram root, `themeVariables.fontSize`).
    pub(crate) fn title(&self, title: LabelText, baseline: f64, size: Option<f64>) -> Result<Title> {
        let family = self.font_family()?;
        let size = match size {
            Some(size) => size,
            None => self.label_font()?.size,
        };
        let laid = if title.is_rich() {
            crate::diagrams::label::label(self.fonts, self.icons, LabelFont::new(family, size), &title, Default::default())?
        } else {
            None
        };
        // The last line of a broken title keeps the title's place.
        let baseline = baseline - crate::diagrams::label::extra_height(laid.as_ref());
        let bounds = match &laid {
            Some(laid) => Title::place(0.0, baseline).bounds(laid),
            None => {
                let font = self.fonts.font_or_standard(family, 400, false, size)?;
                let b = crate::text::measure::svg_text_box_at(self.fonts, &[(font, title.to_string())], baseline)?;
                Rect {
                    x: b.x,
                    y: b.y,
                    w: b.width,
                    h: b.height,
                }
            }
        };
        Ok(Title {
            text: title,
            laid,
            baseline,
            bounds,
        })
    }

    /// `createText(el, text, { style: labelStyle, width })` for an HTML
    /// text of `node` other than its label (`insertLabel` with the node's
    /// `labelStyle`): measured with the node's label font family, size,
    /// weight and style.
    pub(crate) fn node_styled_text(&self, node: &LayoutNode, text: &str, markdown: bool, width: f64) -> Result<LabelBox> {
        if let Some(family) = label_font_family(node)
            && self.theme_font_family() != Some(family.as_str())
        {
            let measure = Measure {
                overrides: Overrides {
                    font_family: Some(&family),
                    ..self.overrides
                },
                ..*self
            };
            return measure.node_styled_text(node, text, markdown, width);
        }
        let base = TextStyle {
            weight: label_weight(node),
            italic: label_italic(node),
            ..TextStyle::default()
        };
        self.create_styled_text(text, markdown, true, width, 0.0, base, label_font_size(node)?)
    }

    /// `labelHelper(parent, node)`: the label's box, widened to the node's
    /// `minWidth`.
    pub(crate) fn label(&self, node: &LayoutNode, ignore_min_width: bool) -> Result<LabelBox> {
        if let Some(c4) = &node.c4 {
            return self.c4_label(node, c4);
        }
        // A `font-family` label style: the label measures (and draws) with it.
        if let Some(family) = label_font_family(node)
            && self.theme_font_family() != Some(family.as_str())
        {
            let measure = Measure {
                overrides: Overrides {
                    font_family: Some(&family),
                    ..self.overrides
                },
                ..*self
            };
            return measure.label(node, ignore_min_width);
        }
        ensure!(
            (node.img.is_none() || image_shape(node))
                && (node.icon.is_none()
                    || matches!(node.shape.as_str(), "icon" | "iconSquare" | "iconRounded" | "iconCircle")
                    || node.node_type.is_some()),
            "icon and image labels are not implemented"
        );
        let label = node.label.as_str();
        // `icon` sets `node.width` before `labelHelper`: the label wraps at
        // it and has no minimum width.
        // Mindmap nodes (`node.type`) draw their icon beside the label
        // (`Measure::mindmap_icon`); here it only gives the label its
        // background (`addBackground`).
        let icon_width = icon_shape(node).then(|| icon_size(node));
        // An image node sets `node.width` to its image's width likewise.
        let asset_width = icon_width.or_else(|| image_shape(node).then(|| image_size(node).0));
        let preset_width = node.preset.as_ref().and_then(|p| p.width).is_some_and(|w| w != 0.0 && !w.is_nan());
        let min_width = if label.is_empty() || ignore_min_width || asset_width.is_some() || preset_width {
            0.0
        } else {
            crate::config::number_or(node.min_width.as_ref(), 0.0)
        };
        let text = self.resolve_label(label)?;
        // `node.width || node.wrappingWidth || flowchart.wrappingWidth`.
        let preset_wrapping = node
            .preset
            .as_ref()
            .map(|p| p.width.filter(|w| *w != 0.0 && !w.is_nan()).unwrap_or(p.wrapping));
        let wrapping = node
            .wrapping_width
            .as_ref()
            .filter(|v| crate::config::js::truthy(v))
            .map(|v| crate::config::number_or(Some(v), f64::NAN))
            .filter(|w| !w.is_nan())
            .unwrap_or_else(|| self.wrapping_width(200.0));
        let wrapping = preset_wrapping.unwrap_or(wrapping);
        let wrapping = match asset_width {
            Some(size) => {
                let configured = self.wrapping_width(0.0);
                size.max(configured)
            }
            None => wrapping,
        };
        let base = TextStyle {
            weight: label_weight(node),
            italic: label_italic(node),
            ..TextStyle::default()
        };
        let size = label_font_size(node)?;
        if !text.is_empty() {
            warn_unmeasured_label_styles(node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten()), false);
        }
        let markdown = node.label_type == "markdown";
        // `.icon-shape p { padding: 2px }` (labels of icon shapes): the
        // paragraphs' text wraps 4px narrower than the `div`, and each
        // paragraph is 4px taller.
        let padded = icon_width.is_some();
        let (text_width, paragraph_padding) = if padded {
            (wrapping - 2.0 * ICON_PARAGRAPH_PADDING, ICON_PARAGRAPH_PADDING)
        } else {
            (wrapping, 0.0)
        };
        let mut label = self.create_padded_text(&text, markdown, true, text_width, min_width, base, size, paragraph_padding)?;
        // A `white-space: nowrap` label style (class diagram notes) keeps
        // the span's lines whole: a wrapped (`display: table`) div grows to
        // the unwrapped lines.
        if label_nowrap(node) && label.html.as_ref().is_some_and(|h| h.layout == crate::text::measure::HtmlLayout::Wrapped) {
            let natural = self.create_padded_text(&text, markdown, true, f64::INFINITY, min_width, base, size, paragraph_padding)?;
            ensure!(
                natural.width >= label.width,
                "nowrap labels narrower than their wrapping width are not implemented"
            );
            label.width = natural.width;
            label.height = natural.height;
            // The drawn lines are the unwrapped ones too.
            if let (Some(markup), Some(whole)) = (&mut label.html, natural.html) {
                markup.text = whole.text;
            }
        }
        if node.label_type == "markdown"
            && let Some(markup) = &mut label.html
        {
            markup.classes = "markdown-node-label";
        }
        // A `text-align` label style lines the label's lines up in the
        // label box (Mermaid 12.2.0, probed for `left`: plain and markdown
        // labels alike). A math label ignores it: a formula alone has no
        // lines, and a row of text and formulas is a flex line its
        // `justify-content: center` centres.
        if let Some(markup) = &mut label.html
            && !markup.text.lines.is_empty()
            && !markup.text.lines.iter().flat_map(|l| &l.runs).any(|r| {
                r.paint
                    .image
                    .as_ref()
                    .is_some_and(|i| matches!(i.source, crate::output::svg_text::ImageSource::Formula(_)))
            })
            && let Some(value) = label_text_align(node)
        {
            use crate::output::svg_text::Align;
            markup.text.align = match value.as_str() {
                "left" | "start" => Align::Start,
                "center" => Align::Center,
                // Left to right text: `end` is `right`.
                "right" | "end" => Align::End,
                "justify" => {
                    // One line (the last) is not stretched.
                    if markup.text.lines.len() > 1 {
                        crate::engine::warn(
                            crate::engine::WarningKind::UnsupportedSetting,
                            "text-align: justify is drawn left-aligned (lines are not stretched)",
                        );
                    }
                    Align::Start
                }
                // A browser drops a declaration it cannot parse; the label
                // keeps its centred lines.
                other => {
                    crate::engine::warn(
                        crate::engine::WarningKind::UnsupportedSetting,
                        format!("text-align: {other} is not supported; the label stays centred"),
                    );
                    Align::Center
                }
            };
            // The icon's paragraph padding keeps start and end aligned lines
            // off the label box's edge.
            if padded {
                markup.text.inset = ICON_PARAGRAPH_PADDING;
            }
        }
        // An empty label has no `<p>`, nor does a KaTeX one (whose formula
        // does not wrap). A wrapped label is padded too (its connectors may
        // end on the icon box inside the label outline).
        if padded && label.html.as_ref().is_some_and(|h| icon_paragraphs(&h.inner) > 0) {
            pad_icon_paragraphs(&mut label)?;
        }
        Ok(label)
    }

    /// `measureGroupLabel(nodesGroup, node, unwrap ? Infinity : undefined)`
    /// for ELK (`unwrapGroupLabels`): the group's `labelBBox`. Non-markdown
    /// titles are measured unwrapped; an empty title measures nothing.
    pub(crate) fn group_label(&self, node: &LayoutNode) -> Result<Option<LabelBox>> {
        ensure!(node.is_group, "not a group");
        if node.label.is_empty() {
            return Ok(None);
        }
        ensure!(node.icon.is_none() && node.img.is_none(), "icon and image labels are not implemented");
        let markdown = node.label_type == "markdown";
        let text = self.resolve_label(&node.label)?;
        let (width, min_width) = if markdown {
            let wrapping = self.wrapping_width(200.0);
            (wrapping, crate::config::number_or(node.min_width.as_ref(), 0.0))
        } else {
            (f64::INFINITY, 0.0)
        };
        let mut label = self.create_text(&text, markdown, true, width, min_width)?;
        if markdown && let Some(markup) = &mut label.html {
            markup.classes = "markdown-node-label";
        }
        Ok(Some(label))
    }

    /// `insertEdgeLabel`'s label box (the `createText` result), `None`
    /// without a label.
    pub(crate) fn edge_label_box(&self, edge: &LayoutEdge) -> Result<Option<LabelBox>> {
        if edge.label.is_empty() {
            return Ok(None);
        }
        warn_unmeasured_label_styles(edge.css_compiled_styles.iter().chain(&edge.style), true);
        let mut b = self.create_styled_text(
            &super::markdown::decode_entities(&edge.label),
            edge.label_type == "markdown",
            true,
            self.overrides.edge_wrapping_width.unwrap_or(200.0),
            0.0,
            TextStyle::default(),
            edge.label_font_size,
        )?;
        b.width += edge.label_padding_x * 2.0;
        Ok(Some(b))
    }

    /// `createLabel(el, node.label, labelStyle, undefined, true)`: a
    /// cluster title as plain text, unbounded.
    pub(crate) fn plain_title(&self, node: &LayoutNode) -> Result<LabelBox> {
        let text = self.resolve_label(&node.label)?;
        self.create_text(&text, false, true, f64::INFINITY, 0.0)
    }

    /// `insertEdgeLabel`'s terminal labels (`createLabel(inner, text, style,
    /// false, false)`: plain text, unbounded), in insertion order with their
    /// `terminalLabelSizes` key.
    pub(crate) fn terminal_labels<'a>(&self, edge: &'a LayoutEdge, diagram_type: &str) -> Result<Vec<TerminalLabel<'a>>> {
        // The class stylesheet's `.edgeTerminals { font-size: 11px }`.
        let size = (diagram_type == "classDiagram").then_some(11.0);
        let mut out = vec![];
        for (key, text) in [("startRight", &edge.start_label_right), ("endLeft", &edge.end_label_left)] {
            if text.is_empty() {
                continue;
            }
            let label = self.create_styled_text(
                &super::markdown::decode_entities(text),
                false,
                true,
                f64::INFINITY,
                0.0,
                TextStyle::default(),
                size,
            )?;
            out.push(TerminalLabel { key, text, label });
        }
        Ok(out)
    }

    /// The label `insertEdgeLabel` creates for an edge without text.
    pub(crate) fn empty_edge_label(&self) -> Result<LabelBox> {
        self.create_text("", false, true, 200.0, 0.0)
    }

    /// [`Self::create_text`] in a span (and `div`) whose inherited style is
    /// `base` (`font-weight: bold`, `font-style: italic`) and whose
    /// `font-size` is `size` pixels.
    /// `c4LabelHelper`: the name, stereotype and description lines, each a
    /// `createText` SVG section (wrapped with the inner tspans' `normal`
    /// weight, measured in the section's CSS weight once those attributes
    /// are removed), stacked and centred.
    fn c4_label(&self, node: &LayoutNode, c4: &crate::diagrams::graph::data::C4Node) -> Result<LabelBox> {
        const SECTION_GAP: f64 = 3.0;
        let padding = node.padding(0.0);
        let preset_width = node.preset.as_ref().and_then(|p| p.width).filter(|w| *w != 0.0 && !w.is_nan());
        let wrap_width = match (c4.wrap_width, preset_width) {
            (Some(w), _) => w,
            (None, Some(w)) => (w - 2.0 * padding).max(32.0),
            (None, None) => self.wrapping_width(200.0),
        };
        let width = if c4.wrap { wrap_width } else { f64::INFINITY };
        let mut sections: Vec<(&str, &'static str, f64, u16)> = vec![
            (node.label.as_str(), "c4-name", c4.font_size, 700),
            (c4.stereotype.as_str(), "c4-type", c4.font_size * 0.75, c4.font_weight),
        ];
        for line in &c4.description {
            sections.push((line.as_str(), "c4-descr", c4.font_size * 0.82, c4.font_weight));
        }
        sections.retain(|(text, ..)| !text.is_empty());
        let measure = Measure {
            overrides: Overrides {
                font_family: Some(&c4.font_family),
                ..self.overrides
            },
            ..*self
        };
        let (label_styles, _) = styles_to_strings(node);
        let text_style = crate::diagrams::graph::paint::node_label_text_style(&label_styles);
        let mut rendered = vec![];
        // A section with markup, formulas or icons is laid out with them, in
        // the label's colour.
        let labels = crate::diagrams::label::Reader::new(self.config, "c4");
        let color = text_style
            .split(';')
            .find_map(|d| d.trim().strip_prefix("fill:"))
            .map(|c| c.trim().to_owned());
        let mut boxed = vec![];
        for (text, class, size, weight) in sections {
            let font = crate::text::inline::LabelFont {
                weight,
                ..crate::text::inline::LabelFont::new(&c4.font_family, size)
            };
            let how = crate::text::inline::Lines {
                height: Some(1.1 * size),
                wrap: width,
            };
            if let Some(laid) = labels.quoted_lines(self.fonts, self.icons, font, text, how)? {
                let b = Rect {
                    x: 0.0,
                    y: 0.0,
                    w: laid.width,
                    h: laid.height,
                };
                boxed.push((rendered.len(), laid));
                rendered.push((class, b, None));
                continue;
            }
            // Sanitized with its entity placeholders, which the SVG words
            // decode to their characters (`SvgWord::run_text`).
            let text = crate::text::sanitize::sanitize_text(text, self.config).map_err(anyhow::Error::new)?;
            let glyph_size = size;
            let label = measure.create_styled_text(&text, false, false, width, 0.0, TextStyle::default(), Some(glyph_size))?;
            let font = self.fonts.font_or_standard(&c4.font_family, weight, false, glyph_size)?;
            let mut union: Option<Rect> = None;
            for (i, line) in label.svg_lines.iter().enumerate() {
                // An empty line adds no glyphs to the `<text>`'s `getBBox()`.
                if line.is_empty() {
                    continue;
                }
                let runs: Vec<(Font, String)> = line.iter().enumerate().map(|(j, w)| (font, w.run_text(j))).collect();
                ensure!(
                    line.iter().all(|w| w.style == TextStyle::default()),
                    "styled C4 label words are not implemented"
                );
                let y_em = i as f64 * 1.1 - 0.1;
                let baseline = y_em * size + 1.1 * size;
                // The words' tspans share one font: shaped as one text.
                let b = crate::text::measure::svg_text_box_at(self.fonts, &runs, baseline)?;
                let r = Rect {
                    x: b.x,
                    y: b.y,
                    w: b.width,
                    h: b.height,
                };
                crate::output::dom::bbox::grow(&mut union, r);
            }
            // A section without glyphs: the empty box at its origin.
            let b = union.unwrap_or_default();
            rendered.push((class, b, Some(label)));
        }
        let total_width = rendered.iter().map(|(_, b, _)| b.w).fold(0.0, f64::max);
        let mut y = 0.0;
        let mut markup = Fragment::new();
        let mut union: Option<Rect> = None;
        for (k, (class, b, label)) in rendered.iter().enumerate() {
            let (bx, by, bw, bh) = (b.x, b.y, b.w, b.h);
            let (tx, ty) = (total_width / 2.0 - bx - bw / 2.0, y - by);
            let section = markup.append_with(
                Fragment::ROOT,
                "g",
                &[("class", class), ("transform", &format!("translate({}, {})", n(tx), n(ty)))],
            );
            if let Some((_, laid)) = boxed.iter().find(|(i, _)| *i == k) {
                let at = crate::text::inline::Placed {
                    anchor: crate::text::inline::Anchor::Start,
                    baseline: crate::text::inline::Baseline::Top,
                    color: color.as_deref(),
                    ..Default::default()
                };
                crate::text::inline::append(&mut markup, section, laid, &at)?;
                crate::output::dom::bbox::grow(&mut union, b.translated(tx, ty));
                y += bh + SECTION_GAP;
                continue;
            }
            let label = label.as_ref().expect("a section without boxes has its text");
            let inner = markup.append(section, "g");
            markup.append_with(inner, "rect", &[("class", "background"), ("style", "stroke: none")]);
            // The section's `createText` output: centred lines, the words
            // without their presentation attributes.
            let text = crate::diagrams::graph::paint::append_svg_text_lines(&mut markup, inner, label, Some(&text_style));
            for row in markup.children(text).to_vec() {
                markup.attr(row, "text-anchor", "middle");
                for word in markup.children(row).to_vec() {
                    markup.remove_attr(word, "font-style");
                    markup.remove_attr(word, "font-weight");
                }
            }
            crate::output::dom::bbox::grow(&mut union, b.translated(tx, ty));
            y += bh + SECTION_GAP;
        }
        let total_height = if rendered.is_empty() { 0.0 } else { y - SECTION_GAP };
        let svg_box = union.unwrap_or_default();
        Ok(LabelBox {
            width: svg_box.w,
            height: svg_box.h,
            svg: true,
            svg_box,
            svg_start_x: svg_box.x,
            svg_lines: vec![],
            c4: Some(Box::new(C4Sections {
                markup,
                translate: (-total_width / 2.0, -total_height / 2.0),
            })),
            html: None,
        })
    }
}

/// `.icon-shape p, .image-shape p { padding: 2px }` (flowchart, swimlane,
/// agentflow).
const ICON_PARAGRAPH_PADDING: f64 = 2.0;

/// An icon shape (`icon`, `iconSquare`, ...): a node with an icon that is
/// not a mindmap node (whose icon only gives the label its background).
pub(crate) fn icon_shape(node: &LayoutNode) -> bool {
    node.icon.is_some() && node.node_type.is_none()
}

/// An icon shape's icon size: `max(assetHeight ?? 48, assetWidth ?? 48)`
/// (the `w` and `h` shape data).
pub(crate) fn icon_size(node: &LayoutNode) -> f64 {
    node.asset_height.unwrap_or(48.0).max(node.asset_width.unwrap_or(48.0))
}

/// A flowchart image node (`@{ img: … }`, the `imageSquare` shape).
pub(crate) fn image_shape(node: &LayoutNode) -> bool {
    node.img.is_some() && node.shape == "imageSquare"
}

/// An image node's image size (width, height): its `w` and `h` shape data
/// (`assetWidth`, `assetHeight`) above 0 and at most 4000, else Mermaid
/// 13's 80 px. zonks never fetches the image, so its natural size (which
/// Mermaid 12 read) is unknown; Mermaid 13 does not read it either.
pub(crate) fn image_size(node: &LayoutNode) -> (f64, f64) {
    let side = |v: Option<f64>| v.filter(|v| *v > 0.0 && *v <= 4000.0).unwrap_or(80.0);
    (side(node.asset_width), side(node.asset_height))
}

/// The `<p>` elements of an HTML label's markup (`.icon-shape p` pads each).
pub(crate) fn icon_paragraphs(inner: &str) -> usize {
    inner.matches("<p>").count() + inner.matches("<p ").count()
}

/// An icon shape's label with its paragraphs' horizontal padding (the
/// layout pads them vertically): the `div` (`getBoundingClientRect`, the
/// label box) and the paragraphs, which fill it, grow by the padding on
/// both sides and the text moves in by it.
fn pad_icon_paragraphs(label: &mut LabelBox) -> Result<()> {
    let pad = ICON_PARAGRAPH_PADDING;
    let text = &mut label.html.as_mut().context("an HTML label")?.text;
    label.width += 2.0 * pad;
    text.width += 2.0 * pad;
    for formula in &mut text.marks {
        *formula = formula.translated(pad, 0.0);
    }
    Ok(())
}

//! `renderer.ts`: the sections and leaves with their fitted labels and
//! values.

use super::paint::{LeafChild, Theme};
use super::{HNode, Item, Rect, SECTION_HEADER_HEIGHT, ValueFormat, n};
use crate::config::js::number_truthy;
use crate::config::zonks_defaults::treemap_value_space;
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{border_and_background_styles, is_label_style, styles_to_strings};
use crate::diagrams::label::LabelText;
use crate::output::dom::bbox::{grow, rect};
use crate::output::dom::{Dom, NodeId};
use zonks_num::math::max as js_max;

use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
use zonks_num::math::round as js_round;

/// The font of a node's labels: the theme's or its classes' family, and
/// its classes' `font-weight`, `font-style` and `font-size`, which the
/// inline label styles carry (`!important`) over the renderer's own.
struct Face {
    family: String,
    weight: Option<u16>,
    italic: Option<bool>,
    /// The declared pixel size.
    size: Option<f64>,
}

impl Face {
    /// The weight and style over the element's own (`font-weight` and
    /// `font-style` of its attributes or inline style).
    fn over(&self, weight: u16, italic: bool) -> (u16, bool) {
        (self.weight.unwrap_or(weight), self.italic.unwrap_or(italic))
    }
}

/// `textNode.getComputedTextLength()` of `text`: its advance, white
/// space collapsed as SVG text collapses it.
fn text_length(book: &FontBook, family: &str, (weight, italic): (u16, bool), size: f64, text: &str) -> Result<f64> {
    let font = book.font_or_standard(family, weight, italic, size)?;
    let collapsed: String = crate::text::measure::svg_collapse(&[text.to_owned()])?
        .into_iter()
        .map(|(_, run)| run)
        .collect();
    crate::text::measure::advance(book, font, &collapsed)
}

/// The box of a section header's `dominant-baseline: middle` text at
/// (`x`, 12.5), ending at `x` when `end` (`text-anchor: end`); `None` when
/// empty.
fn header_text_box(book: &FontBook, family: &str, (weight, italic): (u16, bool), size: f64, text: &str, x: f64, end: bool) -> Result<Option<Rect>> {
    use crate::text::measure::{dominant_baseline_shift, svg_text_box_at};
    let font = book.font_or_standard(family, weight, italic, size)?;
    let b = svg_text_box_at(book, &[(font, text.to_owned())], 12.5 + dominant_baseline_shift(book, font, "middle")?)?;
    Ok((b.width > 0.0).then(|| rect(if end { x - b.width } else { x }, b.y, b.width, b.height)))
}

/// A text with markup, formulas or icons laid out, and its bounds where
/// `at` puts it; `None` when `text` has none of these.
pub(super) fn inline_label(
    book: &FontBook,
    icons: &crate::engine::IconPacks,
    font: crate::text::inline::LabelFont<'_>,
    text: &LabelText,
    at: &crate::text::inline::Placed<'_>,
) -> Result<Option<(crate::output::svg_text::TextLabel, Rect)>> {
    let Some(label) = crate::diagrams::label::label(book, icons, font, text, Default::default())? else {
        return Ok(None);
    };
    let b = at.bounds(&label);
    Ok(Some((label, rect(b.x, b.y, b.w, b.h))))
}

/// An [`inline_label`] drawn where `at` puts it in `parent`, inside a
/// group clipped by `clip` (a `clipPath` id); returns the clip group, else
/// the label's group.
pub(super) fn append_inline(
    dom: &mut Dom,
    parent: NodeId,
    label: &crate::output::svg_text::TextLabel,
    at: &crate::text::inline::Placed<'_>,
    clip: Option<&str>,
) -> Result<NodeId> {
    let Some(clip) = clip else {
        return crate::text::inline::append(dom, parent, label, at);
    };
    let g = dom.append(parent, "g");
    dom.attr(g, "clip-path", format!("url(#{clip})"));
    crate::text::inline::append(dom, g, label, at)?;
    Ok(g)
}

/// The last `color` a node's label styles declare (its classes' text
/// colour), over the renderer's `fill`.
fn class_color(label_styles: &str) -> Option<String> {
    label_styles.split(';').rev().find_map(|d| {
        let (key, value) = d.split_once(':')?;
        (key.trim() == "color").then(|| value.trim().trim_end_matches("!important").trim().to_owned())
    })
}

/// `getBBox`'s union of a drawn box: Chrome skips empty ones.
fn grow_drawn(bounds: &mut Option<Rect>, b: Rect) {
    if b.w > 0.0 && b.h > 0.0 {
        grow(bounds, b);
    }
}

/// An inline `style` that CSSOM edits re-serialize: the original text
/// until `font-size` changes or `display: none` is set, then the
/// declarations as Chromium writes them (colours as `rgb()`).
struct InlineStyle {
    original: String,
    /// The `font-size` the original declares: its last one, a class's
    /// `!important` one when `important`.
    declared: f64,
    important: bool,
    /// The `font-size` `style("font-size", …)` set, if it did.
    size: Option<f64>,
    hidden: bool,
}

impl InlineStyle {
    fn new(original: String, base: f64, class_size: Option<f64>) -> Self {
        Self {
            original,
            declared: class_size.unwrap_or(base),
            important: class_size.is_some(),
            size: None,
            hidden: false,
        }
    }

    /// The pixel size the text draws in.
    fn size(&self) -> f64 {
        self.size.unwrap_or(self.declared)
    }

    fn text(&self) -> Result<String> {
        // Setting the same value changes nothing; a plain value replaces an
        // `!important` one.
        let resized = self.size.filter(|&s| s != self.declared || self.important);
        if resized.is_none() && !self.hidden {
            return Ok(self.original.clone());
        }
        // A class style a comma split left with an open parenthesis takes
        // the declarations after it along (`Draw::face`).
        let original = crate::theme::classes::drop_open_parentheses(&self.original);
        let edited = match resized {
            // The last `font-size` declaration is the one the block keeps.
            Some(size) => {
                let at = original.rfind("font-size").context("a label font size")?;
                let end = original[at..].find(';').map_or(original.len(), |k| at + k);
                format!("{}font-size: {}px{}", &original[..at], n(size), &original[end..])
            }
            None => original.into_owned(),
        };
        let mut out = crate::theme::classes::reserialize_inline_style(&edited).map_err(anyhow::Error::msg)?;
        if self.hidden {
            out.push_str(" display: none;");
        }
        Ok(out)
    }
}

/// What drawing the sections and leaves reads.
pub(super) struct Draw<'a> {
    pub(super) id: &'a str,
    pub(super) h: &'a [HNode],
    pub(super) items: &'a [Item],
    pub(super) book: &'a FontBook<'a>,
    pub(super) family: &'a str,
    pub(super) show_values: bool,
    pub(super) format: &'a ValueFormat,
    /// The render's icon packs, for the labels' Font Awesome icons.
    pub(super) icons: &'a crate::engine::IconPacks,
    /// The paint of each element kind.
    pub(super) theme: &'a Theme,
}

impl Draw<'_> {
    pub(super) fn name(&self, i: usize) -> &str {
        self.h[i].item.map_or("", |k| self.items[k].name.as_str())
    }

    /// [`Self::name`] of a node with an item, as its label.
    fn label(&self, i: usize) -> &LabelText {
        static ROOT: std::sync::LazyLock<LabelText> = std::sync::LazyLock::new(LabelText::default);
        self.h[i].item.map_or(&*ROOT, |k| &self.items[k].name)
    }

    fn css(&self, i: usize) -> Vec<String> {
        self.h[i].item.map(|k| self.items[k].css.clone()).unwrap_or_default()
    }

    /// The font a node's labels draw (and measure) in: its classes'
    /// `font-family` (else the theme's), `font-weight`, `font-style` and
    /// `font-size`, each its last declaration.
    fn face(&self, i: usize) -> Result<Face> {
        let css = self.css(i);
        // The label styles a parenthesis left open by a comma split takes
        // along declare nothing (`drop_open_parentheses`).
        let (label, _) = styles_to_strings(&LayoutNode {
            css_compiled_styles: css.clone(),
            ..LayoutNode::default()
        });
        let kept = crate::theme::classes::drop_open_parentheses(&label);
        let kept_keys: Option<Vec<&str>> =
            (kept.len() != label.len()).then(|| kept.split(';').filter_map(|d| Some(d.split_once(':')?.0.trim())).collect());
        let declared = |property: &str| {
            if kept_keys.as_ref().is_some_and(|keys| !keys.contains(&property)) {
                return None;
            }
            css.iter().rev().find_map(|s| {
                let (key, value) = s.split_once(':')?;
                let value = value.trim().trim_end_matches("!important").trim();
                (key.trim() == property).then_some(value)
            })
        };
        let family = declared("font-family")
            .filter(|v| !v.is_empty())
            .map_or_else(|| self.family.to_owned(), str::to_owned);
        // `bolder` and `lighter` are relative to the inherited normal weight.
        let weight = match declared("font-weight") {
            None => None,
            Some(v) => {
                Some(crate::text::fonts::css_font_weight(v, 400).with_context(|| format!("treemap class font-weight {v:?} is not implemented"))?)
            }
        };
        let italic = match declared("font-style").map(str::to_ascii_lowercase).as_deref() {
            None => None,
            Some("normal") => Some(false),
            Some("italic" | "oblique") => Some(true),
            Some(v) => anyhow::bail!("treemap class font-style {v:?} is not implemented"),
        };
        // Plain `<digits>[.<digits>]px`: `parseInt` reads its integer part.
        let size = match declared("font-size") {
            None => None,
            Some(v) => Some(
                v.strip_suffix("px")
                    .filter(|d| d.split('.').count() <= 2 && d.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
                    .and_then(|d| d.parse::<f64>().ok())
                    .filter(|s| s.is_finite() && *s <= 1e4)
                    .with_context(|| format!("treemap class font sizes other than px are not implemented: {v:?}"))?,
            ),
        };
        Ok(Face {
            family,
            weight,
            italic,
            size,
        })
    }

    /// The label, shape and border styles of a node's classes.
    fn styles(&self, i: usize) -> Result<(String, String, Vec<String>)> {
        let node = LayoutNode {
            css_compiled_styles: self.css(i),
            ..LayoutNode::default()
        };
        let (label, shape) = styles_to_strings(&node);
        let (border, _) = border_and_background_styles(&node);
        // Other label styles would change the measured text (the font is
        // measured: `Draw::face`).
        for s in self.css(i) {
            let key = s.split(':').next().unwrap_or("").trim().to_owned();
            ensure!(
                !is_label_style(&key) || matches!(key.as_str(), "color" | "font-family" | "font-weight" | "font-style" | "font-size"),
                "treemap class label styles other than color, font-family, font-weight, font-style and font-size are not implemented"
            );
        }
        Ok((label, shape, border))
    }

    /// The sections: header, box, truncated label and value.
    pub(super) fn sections(
        &self,
        (dom, parent): (&mut Dom, NodeId),
        branches: &[usize],
        fills: &[String],
        peers: &[String],
        section_labels: &[String],
        bounds: &mut Option<Rect>,
    ) -> Result<()> {
        let id = self.id;
        for (k, &i) in branches.iter().enumerate() {
            let node = &self.h[i];
            let (w, hh) = (node.x1 - node.x0, node.y1 - node.y0);
            let root = node.depth == 0;
            let (label_styles, node_styles, border) = self.styles(i)?;
            let face = self.face(i)?;
            let family = &face.family;
            // The label's `font-weight="bold"` and the value's
            // `font-style="italic"` attributes yield to class styles.
            let (label_size, value_size) = (face.size.unwrap_or(12.0), face.size.unwrap_or(10.0));
            let hidden = "display: none;";
            let rect_style = if root {
                hidden.to_owned()
            } else {
                format!("{node_styles};{}", border.join(";"))
            };
            let label_style = if root {
                hidden.to_owned()
            } else {
                format!(
                    "dominant-baseline: middle; font-size: 12px; fill:{}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;{}",
                    section_labels[k],
                    label_styles.replacen("color:", "fill:", 1)
                )
            };
            let value_text = if number_truthy(node.value) {
                self.format.format(node.value)?
            } else {
                String::new()
            };
            // A label with inline boxes (Mermaid 13 keeps them whole) is
            // drawn untruncated, clipped by the header.
            let inline = if root {
                None
            } else {
                let (weight, italic) = face.over(700, false);
                let font = crate::text::inline::LabelFont {
                    family,
                    size: label_size,
                    weight,
                    italic,
                };
                let color = class_color(&label_styles).unwrap_or_else(|| section_labels[k].clone());
                let at = crate::text::inline::Placed {
                    x: 6.0,
                    y: 12.5,
                    baseline: crate::text::inline::Baseline::Middle,
                    class: "treemapSectionLabel",
                    color: Some(&color),
                    ..Default::default()
                };
                inline_label(self.book, self.icons, font, self.label(i), &at)?.map(|(label, b)| (label, b, color.clone()))
            };
            // The section label, truncated with an ellipsis to fit.
            let mut label = String::new();
            if let Some((_, b, _)) = &inline {
                grow_drawn(bounds, rect(node.x0, node.y0, w, SECTION_HEADER_HEIGHT));
                grow_drawn(bounds, rect(node.x0 + b.x, node.y0 + b.y, b.w, b.h));
            } else if !root {
                let original = self.name(i).to_owned();
                let space = if self.show_values && number_truthy(node.value) {
                    let value = text_length(self.book, family, face.over(400, true), value_size, &value_text)?;
                    w - 10.0 - treemap_value_space(value) - 10.0 - 6.0
                } else {
                    w - 6.0 - 6.0
                };
                let available = js_max(15.0, space);
                let measure = |t: &str| text_length(self.book, family, face.over(700, false), label_size, t);
                label = original.clone();
                if measure(&original)? > available {
                    let units: Vec<u16> = original.encode_utf16().collect();
                    let mut len = units.len();
                    while len > 0 {
                        len -= 1;
                        if len == 0 {
                            label = "...".into();
                            if measure(&label)? > available {
                                label.clear();
                            }
                            break;
                        }
                        let truncated = String::from_utf16(&units[..len]).context("treemap names split inside a surrogate pair")?;
                        label = format!("{truncated}...");
                        if measure(&label)? <= available {
                            break;
                        }
                    }
                }
                // `getBBox` ignores the clip: the label and the header (25 px
                // even over a lower section) count in full.
                grow_drawn(bounds, rect(node.x0, node.y0, w, SECTION_HEADER_HEIGHT));
                if let Some(b) = header_text_box(self.book, family, face.over(700, false), label_size, &label, 6.0, false)? {
                    grow_drawn(bounds, rect(node.x0 + b.x, node.y0 + b.y, b.w, b.h));
                }
            }
            // A referenced id takes the diagram's id as its prefix.
            let clip_id = format!("{id}-clip-section-{id}-{k}");
            let g = dom.append(parent, "g");
            dom.attr(g, "class", "treemapSection");
            dom.attr(g, "transform", format!("translate({},{})", n(node.x0), n(node.y0)));
            let header = dom.append(g, "rect");
            dom.attrs(
                header,
                &[
                    ("width", &n(w)),
                    ("height", "25"),
                    ("class", "treemapSectionHeader"),
                    ("fill", "none"),
                    ("fill-opacity", "0.6"),
                    ("stroke-width", "0.6"),
                    ("style", if root { hidden } else { "" }),
                ],
            );
            self.theme.plain(dom, header);
            let clip = dom.append(g, "clipPath");
            dom.attr(clip, "id", &clip_id);
            let clip_rect = dom.append(clip, "rect");
            dom.attrs(clip_rect, &[("width", &n((w - 12.0).max(0.0))), ("height", "25")]);
            let section = dom.append(g, "rect");
            dom.attrs(
                section,
                &[
                    ("width", &n(w)),
                    ("height", &n(hh)),
                    ("class", &format!("treemapSection section{k}")),
                    ("fill", &fills[k]),
                    ("fill-opacity", "0.6"),
                    ("stroke", &peers[k]),
                    ("stroke-width", "2"),
                    ("stroke-opacity", "0.4"),
                    ("style", &rect_style),
                ],
            );
            self.theme.section_box(dom, section);
            match &inline {
                Some((label, _, color)) => {
                    let at = crate::text::inline::Placed {
                        x: 6.0,
                        y: 12.5,
                        baseline: crate::text::inline::Baseline::Middle,
                        class: "treemapSectionLabel",
                        color: Some(color),
                        ..Default::default()
                    };
                    let clip = append_inline(dom, g, label, &at, Some(&clip_id))?;
                    self.theme.section_label(dom, clip);
                }
                None => {
                    let t = dom.append(g, "text");
                    dom.attrs(
                        t,
                        &[
                            ("class", "treemapSectionLabel"),
                            ("x", "6"),
                            ("y", "12.5"),
                            ("dominant-baseline", "middle"),
                            ("font-weight", "bold"),
                            ("clip-path", &format!("url(#{clip_id})")),
                            ("style", &label_style),
                        ],
                    );
                    dom.text(t, &label);
                    self.theme.plain(dom, t);
                }
            }
            if self.show_values {
                let style = if root {
                    hidden.to_owned()
                } else {
                    // Anchored at its end, `w - 10`; it may reach out of the
                    // section to the left.
                    if let Some(b) = header_text_box(self.book, family, face.over(400, true), value_size, &value_text, w - 10.0, true)? {
                        grow_drawn(bounds, rect(node.x0 + b.x, node.y0 + b.y, b.w, b.h));
                    }
                    format!(
                        "text-anchor: end; dominant-baseline: middle; font-size: 10px; fill:{}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;{}",
                        section_labels[k],
                        label_styles.replacen("color:", "fill:", 1)
                    )
                };
                let t = dom.append(g, "text");
                dom.attrs(
                    t,
                    &[
                        ("class", "treemapSectionValue"),
                        ("x", &n(w - 10.0)),
                        ("y", "12.5"),
                        ("text-anchor", "end"),
                        ("dominant-baseline", "middle"),
                        ("font-style", "italic"),
                        ("style", &style),
                    ],
                );
                dom.text(t, &value_text);
                self.theme.plain(dom, t);
            }
            if !root {
                grow_drawn(bounds, rect(node.x0, node.y0, w, hh));
            }
        }
        Ok(())
    }

    /// The leaves: box, label and value sized to fit.
    pub(super) fn leaves(
        &self,
        (dom, parent): (&mut Dom, NodeId),
        leaves: &[usize],
        leaf_fills: &[String],
        leaf_labels: &[String],
        complex: bool,
        bounds: &mut Option<Rect>,
    ) -> Result<()> {
        let id = self.id;
        let (base_label, base_value): (f64, f64) = if complex { (16.0, 14.0) } else { (38.0, 28.0) };
        let (min_label, min_value) = if complex { (4.0, 4.0) } else { (8.0, 6.0) };
        let label_padding = if complex { 2.0 } else { 4.0 };
        let threshold = if complex { 8.0 } else { 10.0 };
        let spacing = if complex { 1.0 } else { 2.0 };
        let value_of = |fs: f64| js_max(min_value, base_value.min(js_round(fs * 0.6)));
        for (k, &i) in leaves.iter().enumerate() {
            let node = &self.h[i];
            let (w, hh) = (node.x1 - node.x0, node.y1 - node.y0);
            let (label_styles, node_styles, _) = self.styles(i)?;
            let face = self.face(i)?;
            let (family, style) = (&face.family, face.over(400, false));
            let class_selector = node
                .item
                .and_then(|k| self.items[k].class_selector.clone())
                .map(|c| format!(" {c}"))
                .unwrap_or_default();
            let leaf_name = self.label(i);
            let fill = &leaf_fills[k];
            let extra = label_styles.replacen("color:", "fill:", 1);
            let mut label = InlineStyle::new(
                format!(
                    "text-anchor: middle; dominant-baseline: middle; font-size: {}px;fill:{};{extra}",
                    n(base_label),
                    leaf_labels[k]
                ),
                base_label,
                face.size,
            );
            let (aw, ah) = (w - 2.0 * label_padding, hh - 2.0 * label_padding);
            let mut overflow: Option<f64> = None;
            // A name with markup, formulas or icons fits as it is laid out:
            // its width, and its height when it breaks into lines.
            let boxed = leaf_name.has_boxes();
            let inline_font = |size: f64| crate::text::inline::LabelFont {
                family,
                size,
                weight: style.0,
                italic: style.1,
            };
            let laid_out = |size: f64| crate::diagrams::label::label(self.book, self.icons, inline_font(size), leaf_name, Default::default());
            let measure = |size: f64| -> Result<f64> {
                if boxed && let Some(laid) = laid_out(size)? {
                    return Ok(laid.width);
                }
                text_length(self.book, family, style, size, leaf_name)
            };
            let height = |size: f64| -> Result<f64> {
                let laid = if leaf_name.is_rich() { laid_out(size)? } else { None };
                Ok(laid.filter(|l| l.lines.len() > 1).map_or(size, |l| l.height))
            };
            if aw < threshold || ah < threshold {
                label.hidden = true;
            } else {
                // `parseInt(style("font-size"))`; the first measure is at the
                // declared size.
                let mut fs = label.declared.trunc();
                let mut current = label.declared;
                while measure(current)? > aw && fs > min_label {
                    fs -= 1.0;
                    current = fs;
                }
                let mut prospective = value_of(fs);
                let mut combined = height(fs)? + spacing + prospective;
                while combined > ah && fs > min_label {
                    fs -= 1.0;
                    prospective = value_of(fs);
                    if prospective < min_value && fs == min_label {
                        break;
                    }
                    combined = height(fs)? + spacing + prospective;
                }
                label.size = Some(fs);
                label.hidden = if complex {
                    fs < min_label || ah < min_label
                } else {
                    measure(fs)? > aw || fs < min_label || ah < height(fs)?
                };
                // A complex treemap's label may overflow its leaf sideways
                // (vertically it stays inside).
                if !label.hidden {
                    let len = measure(fs)?;
                    if len > w {
                        overflow = Some(len);
                    }
                }
            }
            let group_class = format!("treemapNode treemapLeafGroup leaf{k}{class_selector}");
            let g = dom.append(parent, "g");
            dom.attr(g, "class", &group_class);
            dom.attr(g, "transform", format!("translate({},{})", n(node.x0), n(node.y0)));
            self.theme.leaf_group(dom, g, &group_class);
            let r = dom.append(g, "rect");
            dom.attrs(
                r,
                &[
                    ("width", &n(w)),
                    ("height", &n(hh)),
                    ("class", "treemapLeaf"),
                    ("fill", fill),
                    ("style", &node_styles),
                    ("fill-opacity", "0.3"),
                    ("stroke", fill),
                    ("stroke-width", "3"),
                ],
            );
            self.theme.leaf_child(dom, r, LeafChild::Rect, &group_class);
            // A referenced id takes the diagram's id as its prefix.
            let clip_id = format!("{id}-clip-{id}-{k}");
            let clip = dom.append(g, "clipPath");
            dom.attr(clip, "id", &clip_id);
            let clip_rect = dom.append(clip, "rect");
            dom.attrs(clip_rect, &[("width", &n((w - 4.0).max(0.0))), ("height", &n((hh - 4.0).max(0.0)))]);
            self.theme.leaf_child(dom, clip, LeafChild::ClipPath, &group_class);
            let color = class_color(&label_styles).unwrap_or_else(|| leaf_labels[k].clone());
            let at = crate::text::inline::Placed {
                x: w / 2.0,
                y: hh / 2.0,
                anchor: crate::text::inline::Anchor::Middle,
                baseline: crate::text::inline::Baseline::Middle,
                class: "treemapLabel",
                color: Some(&color),
                ..Default::default()
            };
            let inline = if boxed && !label.hidden {
                inline_label(self.book, self.icons, inline_font(label.size()), leaf_name, &at)?
            } else {
                None
            };
            match inline {
                Some((laid, _)) => {
                    let clip = append_inline(dom, g, &laid, &at, Some(&clip_id))?;
                    self.theme.leaf_child(dom, clip, LeafChild::Clip, &group_class);
                }
                None => {
                    let t = dom.append(g, "text");
                    dom.attrs(
                        t,
                        &[
                            ("class", "treemapLabel"),
                            ("x", &n(w / 2.0)),
                            ("y", &n(hh / 2.0)),
                            ("style", &label.text()?),
                            ("clip-path", &format!("url(#{clip_id})")),
                        ],
                    );
                    dom.text(t, leaf_name);
                    self.theme.leaf_child(dom, t, LeafChild::Label, &group_class);
                }
            }
            if self.show_values {
                let value_text = if number_truthy(node.value) {
                    self.format.format(node.value)?
                } else {
                    String::new()
                };
                let mut value = InlineStyle::new(
                    format!(
                        "text-anchor: middle; dominant-baseline: hanging; font-size: {}px;fill:{};{extra}",
                        n(base_value),
                        leaf_labels[k]
                    ),
                    base_value,
                    face.size,
                );
                let mut y = hh / 2.0;
                if label.hidden {
                    value.hidden = true;
                } else {
                    let actual = value_of(label.size());
                    value.size = Some(actual);
                    y = hh / 2.0 + height(label.size())? / 2.0 + spacing;
                    let width = text_length(self.book, family, style, actual, &value_text)?;
                    value.hidden = width > aw || y + actual > hh - 4.0 || actual < min_value;
                }
                let t = dom.append(g, "text");
                dom.attrs(
                    t,
                    &[
                        ("class", "treemapValue"),
                        ("x", &n(w / 2.0)),
                        ("y", &n(y)),
                        ("style", &value.text()?),
                        ("clip-path", &format!("url(#{clip_id})")),
                    ],
                );
                dom.text(t, &value_text);
                self.theme.leaf_child(dom, t, LeafChild::Value, &group_class);
            }
            grow_drawn(bounds, rect(node.x0, node.y0, w, hh));
            if let Some(len) = overflow {
                grow(bounds, rect(node.x0 + w / 2.0 - len / 2.0, node.y0, len, hh));
            }
        }
        Ok(())
    }
}

//! `renderer.ts`: the sections and leaves with their fitted labels and
//! values.

use super::{HNode, Item, Rect, SECTION_HEADER_HEIGHT, ValueFormat, e, n};
use crate::config::js::number_truthy;
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{border_and_background_styles, is_label_style, styles_to_strings};
use crate::output::dom::bbox::{grow, rect};
use zonks_num::math::max as js_max;

use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
use std::fmt::Write;
use zonks_num::math::round as js_round;

/// `textNode.getComputedTextLength()` of `text`: its advance, white
/// space collapsed as SVG text collapses it.
fn text_length(book: &FontBook, family: &str, bold: bool, size: f64, text: &str) -> Result<f64> {
    let font = book.font_or_standard(family, if bold { 700 } else { 400 }, false, size)?;
    let collapsed: String = crate::text::measure::svg_collapse(&[text.to_owned()])?
        .into_iter()
        .map(|(_, run)| run)
        .collect();
    crate::text::measure::advance(book, font, &collapsed)
}

/// The box of a section header's `dominant-baseline: middle` text at
/// (`x`, 12.5), ending at `x` when `end` (`text-anchor: end`); `None` when
/// empty.
fn header_text_box(book: &FontBook, family: &str, bold: bool, size: f64, text: &str, x: f64, end: bool) -> Result<Option<Rect>> {
    use crate::text::measure::{dominant_baseline_shift, svg_text_box_at};
    let font = book.font_or_standard(family, if bold { 700 } else { 400 }, false, size)?;
    let b = svg_text_box_at(book, &[(font, text.to_owned())], 12.5 + dominant_baseline_shift(book, font, "middle")?)?;
    Ok((b.width > 0.0).then(|| rect(if end { x - b.width } else { x }, b.y, b.width, b.height)))
}

/// `getBBox`'s union of a drawn box: Chrome skips empty ones.
fn grow_drawn(bounds: &mut Option<Rect>, b: Rect) {
    if b.w > 0.0 && b.h > 0.0 {
        grow(bounds, b);
    }
}

/// An inline `style` that CSSOM edits re-serialize: the original text
/// until `font-size` changes or `display: none` is set.
struct InlineStyle {
    original: String,
    base_size: f64,
    size: f64,
    hidden: bool,
}

impl InlineStyle {
    fn text(&self) -> Result<String> {
        if self.size == self.base_size && !self.hidden {
            return Ok(self.original.clone());
        }
        let size = format!("font-size: {}px;", n(self.base_size));
        ensure!(
            self.original.matches("font-size").count() == 1,
            "treemap label font sizes from class styles are not implemented"
        );
        let edited = self.original.replacen(&size, &format!("font-size: {}px;", n(self.size)), 1);
        let mut out = crate::theme::classes::serialize_inline_style(&edited).map_err(anyhow::Error::msg)?;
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
}

impl Draw<'_> {
    pub(super) fn name(&self, i: usize) -> &str {
        self.h[i].item.map_or("", |k| self.items[k].name.as_str())
    }

    fn css(&self, i: usize) -> Vec<String> {
        self.h[i].item.map(|k| self.items[k].css.clone()).unwrap_or_default()
    }

    /// The family a node's labels draw (and measure) in: its classes'
    /// `font-family`, else the theme's.
    fn family(&self, i: usize) -> String {
        let declared = self.css(i).iter().rev().find_map(|s| {
            let (key, value) = s.split_once(':')?;
            let value = value.trim().trim_end_matches("!important").trim();
            (key.trim() == "font-family" && !value.is_empty()).then(|| value.to_owned())
        });
        declared.unwrap_or_else(|| self.family.to_owned())
    }

    /// The label, shape and border styles of a node's classes.
    fn styles(&self, i: usize) -> Result<(String, String, Vec<String>)> {
        let node = LayoutNode {
            css_compiled_styles: self.css(i),
            ..LayoutNode::default()
        };
        let (label, shape) = styles_to_strings(&node);
        let (border, _) = border_and_background_styles(&node);
        // Other label styles would change the measured text (`font-family`
        // is measured: `Draw::family`).
        for s in self.css(i) {
            let key = s.split(':').next().unwrap_or("").trim().to_owned();
            ensure!(
                !is_label_style(&key) || matches!(key.as_str(), "color" | "font-family"),
                "treemap class label styles other than color and font-family are not implemented"
            );
        }
        Ok((label, shape, border))
    }

    /// The sections: header, box, truncated label and value.
    pub(super) fn sections(
        &self,
        branches: &[usize],
        fills: &[String],
        peers: &[String],
        section_labels: &[String],
        bounds: &mut Option<Rect>,
    ) -> Result<String> {
        let id = self.id;
        let mut sections_svg = String::new();
        for (k, &i) in branches.iter().enumerate() {
            let node = &self.h[i];
            let (w, hh) = (node.x1 - node.x0, node.y1 - node.y0);
            let root = node.depth == 0;
            let (label_styles, node_styles, border) = self.styles(i)?;
            let family = self.family(i);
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
            // The section label, truncated with an ellipsis to fit.
            let mut label = String::new();
            if !root {
                let original = self.name(i).to_owned();
                let space = if self.show_values && number_truthy(node.value) {
                    w - 10.0 - 30.0 - 10.0 - 6.0
                } else {
                    w - 6.0 - 6.0
                };
                let available = js_max(15.0, space);
                let measure = |t: &str| text_length(self.book, &family, true, 12.0, t);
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
                if let Some(b) = header_text_box(self.book, &family, true, 12.0, &label, 6.0, false)? {
                    grow_drawn(bounds, rect(node.x0 + b.x, node.y0 + b.y, b.w, b.h));
                }
            }
            let value_text = if number_truthy(node.value) {
                self.format.format(node.value)?
            } else {
                String::new()
            };
            write!(
                sections_svg,
                "<g class=\"treemapSection\" transform=\"translate({},{})\"><rect width=\"{}\" height=\"25\" class=\"treemapSectionHeader\" fill=\"none\" fill-opacity=\"0.6\" stroke-width=\"0.6\" style=\"{}\"></rect><clipPath id=\"clip-section-{id}-{k}\"><rect width=\"{}\" height=\"25\"></rect></clipPath><rect width=\"{}\" height=\"{}\" class=\"treemapSection section{k}\" fill=\"{}\" fill-opacity=\"0.6\" stroke=\"{}\" stroke-width=\"2\" stroke-opacity=\"0.4\" style=\"{}\"></rect><text class=\"treemapSectionLabel\" x=\"6\" y=\"12.5\" dominant-baseline=\"middle\" font-weight=\"bold\" clip-path=\"url(#clip-section-{id}-{k})\" style=\"{}\">{}</text>",
                n(node.x0),
                n(node.y0),
                n(w),
                if root { hidden } else { "" },
                n((w - 12.0).max(0.0)),
                n(w),
                n(hh),
                e(&fills[k]),
                e(&peers[k]),
                e(&rect_style),
                e(&label_style),
                e(&label)
            )?;
            if self.show_values {
                let style = if root {
                    hidden.to_owned()
                } else {
                    // Anchored at its end, `w - 10`; it may reach out of the
                    // section to the left.
                    if let Some(b) = header_text_box(self.book, &family, false, 10.0, &value_text, w - 10.0, true)? {
                        grow_drawn(bounds, rect(node.x0 + b.x, node.y0 + b.y, b.w, b.h));
                    }
                    format!(
                        "text-anchor: end; dominant-baseline: middle; font-size: 10px; fill:{}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;{}",
                        section_labels[k],
                        label_styles.replacen("color:", "fill:", 1)
                    )
                };
                write!(
                    sections_svg,
                    "<text class=\"treemapSectionValue\" x=\"{}\" y=\"12.5\" text-anchor=\"end\" dominant-baseline=\"middle\" font-style=\"italic\" style=\"{}\">{}</text>",
                    n(w - 10.0),
                    e(&style),
                    e(&value_text)
                )?;
            }
            sections_svg.push_str("</g>");
            if !root {
                grow_drawn(bounds, rect(node.x0, node.y0, w, hh));
            }
        }
        Ok(sections_svg)
    }

    /// The leaves: box, label and value sized to fit.
    pub(super) fn leaves(
        &self,
        body: &mut String,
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
            let family = self.family(i);
            let class_selector = node
                .item
                .and_then(|k| self.items[k].class_selector.clone())
                .map(|c| format!(" {c}"))
                .unwrap_or_default();
            let leaf_name = self.name(i).to_owned();
            let fill = &leaf_fills[k];
            let extra = label_styles.replacen("color:", "fill:", 1);
            let mut label = InlineStyle {
                original: format!(
                    "text-anchor: middle; dominant-baseline: middle; font-size: {}px;fill:{};{extra}",
                    n(base_label),
                    leaf_labels[k]
                ),
                base_size: base_label,
                size: base_label,
                hidden: false,
            };
            let (aw, ah) = (w - 2.0 * label_padding, hh - 2.0 * label_padding);
            let mut overflow: Option<f64> = None;
            let measure = |size: f64| text_length(self.book, &family, false, size, &leaf_name);
            if aw < threshold || ah < threshold {
                label.hidden = true;
            } else {
                let mut fs = base_label;
                while measure(fs)? > aw && fs > min_label {
                    fs -= 1.0;
                }
                let mut prospective = value_of(fs);
                let mut combined = fs + spacing + prospective;
                while combined > ah && fs > min_label {
                    fs -= 1.0;
                    prospective = value_of(fs);
                    if prospective < min_value && fs == min_label {
                        break;
                    }
                    combined = fs + spacing + prospective;
                }
                label.size = fs;
                label.hidden = if complex {
                    fs < min_label || ah < min_label
                } else {
                    measure(fs)? > aw || fs < min_label || ah < fs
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
            write!(
                *body,
                "<g class=\"treemapNode treemapLeafGroup leaf{k}{class_selector}x\" transform=\"translate({},{})\"><rect width=\"{}\" height=\"{}\" class=\"treemapLeaf\" fill=\"{}\" style=\"{}\" fill-opacity=\"0.3\" stroke=\"{}\" stroke-width=\"3\"></rect><clipPath id=\"clip-{id}-{k}\"><rect width=\"{}\" height=\"{}\"></rect></clipPath><text class=\"treemapLabel\" x=\"{}\" y=\"{}\" style=\"{}\" clip-path=\"url(#clip-{id}-{k})\">{}</text>",
                n(node.x0),
                n(node.y0),
                n(w),
                n(hh),
                e(fill),
                e(&node_styles),
                e(fill),
                n((w - 4.0).max(0.0)),
                n((hh - 4.0).max(0.0)),
                n(w / 2.0),
                n(hh / 2.0),
                e(&label.text()?),
                e(&leaf_name)
            )?;
            if self.show_values {
                let value_text = if number_truthy(node.value) {
                    self.format.format(node.value)?
                } else {
                    String::new()
                };
                let mut value = InlineStyle {
                    original: format!(
                        "text-anchor: middle; dominant-baseline: hanging; font-size: {}px;fill:{};{extra}",
                        n(base_value),
                        leaf_labels[k]
                    ),
                    base_size: base_value,
                    size: base_value,
                    hidden: false,
                };
                let mut y = hh / 2.0;
                if label.hidden {
                    value.hidden = true;
                } else {
                    let actual = value_of(label.size);
                    value.size = actual;
                    y = hh / 2.0 + label.size / 2.0 + spacing;
                    let width = text_length(self.book, &family, false, actual, &value_text)?;
                    value.hidden = width > aw || y + actual > hh - 4.0 || actual < min_value;
                }
                write!(
                    body,
                    "<text class=\"treemapValue\" x=\"{}\" y=\"{}\" style=\"{}\" clip-path=\"url(#clip-{id}-{k})\">{}</text>",
                    n(w / 2.0),
                    n(y),
                    e(&value.text()?),
                    e(&value_text)
                )?;
            }
            body.push_str("</g>");
            grow_drawn(bounds, rect(node.x0, node.y0, w, hh));
            if let Some(len) = overflow {
                grow(bounds, rect(node.x0 + w / 2.0 - len / 2.0, node.y0, len, hh));
            }
        }
        Ok(())
    }
}

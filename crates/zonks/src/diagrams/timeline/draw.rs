//! `svgDraw.ts`: wrapped texts, the node shapes and the boxes they take.

use super::{Draw, Node, Rect, paint};
use crate::diagrams::label::{self, LabelText};
use crate::output::dom::bbox;
use crate::output::dom::{Dom, NodeId, num};
use crate::text::inline::{LabelFont, Lines, Placed, append};
use anyhow::Result;
use std::rc::Rc;

/// `text.split(/(\s+|<br>)/)`: the words with the separators (runs of
/// JavaScript white space, `<br>`) kept between them.
fn split_keeping_separators(text: &str) -> Vec<String> {
    let mut words = vec![];
    let mut at = 0;
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        let len = if crate::parse::js_space(c) {
            rest.len() - rest.trim_start_matches(crate::parse::js_space).len()
        } else if rest.starts_with("<br>") {
            "<br>".len()
        } else {
            0
        };
        if len == 0 {
            i += c.len_utf8();
            continue;
        }
        words.push(text[at..i].to_owned());
        words.push(rest[..len].to_owned());
        i += len;
        at = i;
    }
    words.push(text[at..].to_owned());
    words
}

impl Draw<'_> {
    /// `getComputedTextLength()` of `text` (white space collapsed).
    fn text_length(&self, text: &str) -> Result<f64> {
        let spaces = [' ', '\t', '\n', '\r'];
        let collapsed = !text.starts_with(' ') && !text.ends_with(' ') && !text.contains(['\t', '\n', '\r']) && !text.contains("  ");
        if collapsed {
            return crate::text::measure::advance(self.book, self.font, text);
        }
        let joined = text.split(spaces).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        crate::text::measure::advance(self.book, self.font, &joined)
    }

    /// `wrap(text, width)`: the tspans' texts (each line's `line.join(' ')`
    /// trimmed), the words' entities decoded.
    fn wrap(&self, text: &str, width: f64) -> Result<Vec<String>> {
        let trim = |s: &str| s.trim_matches(crate::parse::js_space).to_owned();
        // The finished lines; the last one is `line.join(' ')` (`joined`,
        // `count` words), or `last` as pushed when the final word broke.
        let mut lines: Vec<String> = vec![];
        let mut joined = String::new();
        let mut count = 0_usize;
        let mut last: Option<String> = None;
        // Words and separators alternate.
        for (i, word) in split_keeping_separators(text).into_iter().enumerate() {
            let br = i % 2 == 1 && word == "<br>";
            let word = if i % 2 == 0 { crate::text::sanitize::text_value(&word) } else { word };
            last = None;
            let before = joined.len();
            if count > 0 {
                joined.push(' ');
            }
            joined.push_str(&word);
            count += 1;
            if self.text_length(joined.trim_matches(crate::parse::js_space))? > width || br {
                joined.truncate(before);
                lines.push(trim(&joined));
                if br {
                    joined.clear();
                } else {
                    joined.clone_from(&word);
                }
                count = 1;
                last = Some(word);
            }
        }
        lines.push(last.unwrap_or_else(|| trim(&joined)));
        Ok(lines)
    }

    /// `node`'s text laid out with its markup, formulas and icons in the
    /// current font, wrapped to `width`, its lines 1.1em apart; `None` when
    /// it has none of these.
    fn inline(&self, text: &str, width: f64) -> Result<Option<crate::output::svg_text::TextLabel>> {
        let font = LabelFont {
            weight: self.font.weight,
            ..LabelFont::new(&self.family, self.font.size)
        };
        let how = Lines {
            height: Some(1.1 * self.font.size),
            wrap: width,
        };
        self.labels.lines(self.book, self.icons, font, text, how)
    }

    /// The box of an inline label drawn by [`Self::text`]: centred on
    /// x = 0, from y = 0 down.
    fn inline_box(label: &crate::output::svg_text::TextLabel) -> Rect {
        Rect {
            x: -label.width / 2.0,
            y: 0.0,
            w: label.width,
            h: label.height,
        }
    }

    /// The wrapped lines of `node` in the current font and their box
    /// (`getBBox()` of the `<text>`), measured once per font, text and
    /// width: the virtual measurement and the drawing share it.
    fn measured(&mut self, node: &Node) -> Result<(Rc<[String]>, Option<Rect>)> {
        let key = (node.descr.clone(), node.width.to_bits());
        if let Some(hit) = self.measured.get(&key).and_then(|m| m.iter().find(|m| m.0 == self.font)) {
            return Ok((Rc::clone(&hit.1), hit.2));
        }
        let lines: Rc<[String]> = self.wrap(&node.descr, node.width)?.into();
        let shift = crate::text::measure::dominant_baseline_shift(self.book, self.font, "middle")?;
        let size = self.font.size;
        let mut y = 0.0_f64;
        let mut out: Option<Rect> = None;
        for (i, line) in lines.iter().enumerate() {
            // The `dy`s accumulate; a tspan without characters has none to
            // move.
            if !line.is_empty() {
                y += if i == 0 { size } else { 1.1 * size };
            }
            if let Some(e) = crate::text::measure::svg_line_edges(self.book, self.font, line, shift)? {
                crate::output::dom::bbox::grow(&mut out, e.bounds(0.0, y, "middle"));
            }
        }
        self.measured.entry(key).or_default().push((self.font, Rc::clone(&lines), out));
        Ok((lines, out))
    }

    /// The `<text>` with its wrapped tspans and its box (`getBBox()`).
    fn text(&mut self, parent: NodeId, node: &Node) -> Result<(NodeId, Option<Rect>)> {
        if let Some(label) = self.inline(&node.descr, node.width)? {
            use crate::text::inline::{Anchor, Baseline, Placed, append};
            let at = Placed {
                anchor: Anchor::Middle,
                baseline: Baseline::Top,
                ..Default::default()
            };
            let g = append(&mut self.dom, parent, &label, &at)?;
            return Ok((g, Some(Self::inline_box(&label))));
        }
        let (lines, out) = self.measured(node)?;
        let t = self.dom.append(parent, "text");
        self.dom.attr(t, "dy", "1em");
        self.dom.attr(t, "alignment-baseline", "middle");
        self.dom.attr(t, "dominant-baseline", "middle");
        self.dom.attr(t, "text-anchor", "middle");
        for (i, line) in lines.iter().enumerate() {
            let s = self.dom.append(t, "tspan");
            self.dom.attr(s, "x", "0");
            self.dom.attr(s, "dy", if i == 0 { "1em" } else { "1.1em" });
            self.dom.text(s, line);
        }
        Ok((t, out))
    }

    /// The widest line of `text` unwrapped (`<br>` still breaks it), in
    /// the drawing's font and in the root font the heights are measured in.
    pub(super) fn natural_width(&mut self, text: &str) -> Result<f64> {
        let drawn = self.font;
        let mut width = 0.0_f64;
        for font in [drawn, self.root_font] {
            self.font = font;
            let laid = self.inline(text, f64::INFINITY);
            self.font = drawn;
            if let Some(label) = laid? {
                width = width.max(label.width);
                continue;
            }
            self.font = font;
            let widest = self
                .wrap(text, f64::INFINITY)
                .and_then(|lines| lines.iter().try_fold(0.0_f64, |w, line| Ok(w.max(self.text_length(line)?))));
            self.font = drawn;
            width = width.max(widest?);
        }
        Ok(width)
    }

    /// `getVirtualNodeHeight(elem, node, conf)`: the box of the node's
    /// text, drawn below the SVG and removed again (nothing of it stays).
    pub(super) fn virtual_height(&mut self, node: &Node) -> Result<f64> {
        // Measured below the SVG, outside `.section-*`: the root's weight.
        let styled = std::mem::replace(&mut self.font, self.root_font);
        let measured = self.inline(&node.descr, node.width).and_then(|laid| match laid {
            Some(label) => Ok((None, Some(Self::inline_box(&label)))),
            None => self.measured(node).map(|(l, b)| (Some(l), b)),
        });
        self.font = styled;
        let (_, b) = measured?;
        let h = b.map_or(0.0, |b| b.h);
        Ok(h + self.font_size * 1.1 * 0.5 + node.padding)
    }

    /// `drawNode(elem, node, fullSection, conf, diagramId, isEvent)`: its
    /// height and width afterwards.
    pub(super) fn node(&mut self, elem: NodeId, node: &Node, full_section: i64, is_event: bool) -> Result<(f64, f64)> {
        let redux = self.theme.contains("redux");
        let section = full_section % self.max_sections - 1;
        let g = self.dom.append(elem, "g");
        self.dom.attr(g, "class", format!("timeline-node section-{section}"));
        let bkg = self.dom.append(g, "g");
        let text_g = self.dom.append(g, "g");
        let (_, tb) = self.text(text_g, node)?;
        let t = &self.paint;
        crate::output::paint::inline_styles(&mut self.dom, text_g, &|d, n| paint::section_element(d, n, t, section));
        let h = tb.map_or(0.0, |b| b.h) + self.font_size * 1.1 * 0.5 + node.padding;
        let height = h.max(node.max_height);
        let width = node.width + 2.0 * node.padding;
        if let Some(b) = tb {
            self.boxes.leaf(self.dom.children(text_g)[0], b);
        }
        let (tx, ty) = if redux {
            (width / 2.0, if is_event { node.padding / 2.0 + 3.0 } else { node.padding })
        } else {
            (width / 2.0, node.padding / 2.0)
        };
        self.dom.attr(text_g, "transform", format!("translate({}, {})", num(tx), num(ty)));
        self.boxes.translate(text_g, tx, ty);
        // `defaultBkg`.
        let (r, rd) = (if redux { 0.0 } else { 5.0 }, 5.0);
        let d = if r > 0.0 {
            format!(
                "M0 {} v{} q0,-{},{},-{} h{} q{},0,{},{} v{} H0 Z",
                num(height - rd),
                num(-height + 2.0 * rd),
                num(r),
                num(r),
                num(r),
                num(width - 2.0 * rd),
                num(r),
                num(r),
                num(r),
                num(height - rd)
            )
        } else {
            format!("M0 {} v{} h{} v{} H0 Z", num(height - rd), num(-(height - rd)), num(width), num(height))
        };
        let path = self.dom.append(bkg, "path");
        crate::output::paint::data_id(&mut self.dom, path, &format!("node-{}", self.node_count));
        self.node_count += 1;
        self.dom.attr(path, "class", "node-bkg");
        self.dom.attr(path, "d", d);
        paint::shape(&self.paint, section).write(&mut self.dom, path, None);
        self.boxes.leaf(path, path_box(height, width, r, rd));
        if !redux {
            let l = self.dom.append(bkg, "line");
            self.dom.attr(l, "class", format!("node-line-{section}"));
            self.dom.attr(l, "x1", "0");
            self.dom.attr_num(l, "y1", height);
            self.dom.attr_num(l, "x2", width);
            self.dom.attr_num(l, "y2", height);
            paint::line(&self.paint, section).write(&mut self.dom, l, None);
            self.boxes.leaf(l, bbox::line(0.0, height, width, height));
        }
        self.dom.attr(g, "data-look", "default");
        if redux && !self.drop_shadow {
            // One `<filter id="{svgId}-drop-shadow">` in the first defs.
            self.drop_shadow = true;
            let dark = self.theme.contains("dark");
            let defs = self.defs;
            let f = self.dom.append(defs, "filter");
            self.dom.attr(f, "id", format!("{}-drop-shadow", self.id));
            self.dom.attr(f, "height", "130%");
            self.dom.attr(f, "width", "130%");
            let s = self.dom.append(f, "feDropShadow");
            self.dom.attr(s, "dx", "4");
            self.dom.attr(s, "dy", "4");
            self.dom.attr(s, "stdDeviation", "0");
            self.dom.attr(s, "flood-opacity", if dark { "0.2" } else { "0.06" });
            self.dom.attr(s, "flood-color", if dark { "#FFFFFF" } else { "#000000" });
        }
        Ok((height, width))
    }

    pub(super) fn line(&mut self, parent: NodeId, x1: f64, y1: f64, x2: f64, y2: f64) -> NodeId {
        let l = self.dom.append(parent, "line");
        self.dom.attr_num(l, "x1", x1);
        self.dom.attr_num(l, "y1", y1);
        self.dom.attr_num(l, "x2", x2);
        self.dom.attr_num(l, "y2", y2);
        self.boxes.leaf(l, bbox::line(x1, y1, x2, y2));
        l
    }

    /// A wrapper group translated to `(x, y)`.
    pub(super) fn wrapper(&mut self, class: Option<&str>) -> NodeId {
        let g = self.dom.append(Dom::ROOT, "g");
        if let Some(c) = class {
            self.dom.attr(g, "class", c);
        }
        if class == Some("eventWrapper") {
            paint::event_wrapper().write(&mut self.dom, g, None);
        }
        g
    }

    /// A line of a `.lineWrapper` ending in the arrowhead.
    pub(super) fn wrapper_line(&mut self, l: NodeId) {
        paint::wrapper_line(&self.paint).write(&mut self.dom, l, None);
        self.arrows.push(l);
    }

    pub(super) fn place(&mut self, g: NodeId, x: f64, y: f64) {
        self.dom.attr(g, "transform", format!("translate({}, {})", num(x), num(y)));
        self.boxes.translate(g, x, y);
    }
}

/// The node background's box: the path's points (relative segments
/// accumulated), the corner curves within them.
fn path_box(height: f64, width: f64, r: f64, rd: f64) -> Rect {
    let mut pts = vec![];
    let (mut x, mut y) = (0.0_f64, height - rd);
    pts.push((x, y));
    if r > 0.0 {
        y += -height + 2.0 * rd;
        pts.push((x, y));
        let (cx, cy) = (x, y - r);
        x += r;
        y -= r;
        pts.push((cx, cy));
        pts.push((x, y));
        x += width - 2.0 * rd;
        pts.push((x, y));
        x += r;
        y += r;
        pts.push((x, y));
        y += height - rd;
        pts.push((x, y));
    } else {
        y -= height - rd;
        pts.push((x, y));
        x += width;
        pts.push((x, y));
        y += height;
        pts.push((x, y));
    }
    pts.push((0.0, y));
    let (x0, y0) = pts.iter().fold((f64::INFINITY, f64::INFINITY), |(a, b), p| (a.min(p.0), b.min(p.1)));
    let (x1, y1) = pts
        .iter()
        .fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.max(p.0), b.max(p.1)));
    Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

/// The title `<text>` (`font-size: 4ex`, bold) at `(x, 20)` and its box.
pub(super) fn title(d: &mut Draw, text: &LabelText, x: f64) -> Result<()> {
    if text.has_boxes() {
        let size = crate::text::measure::x_height(d.book, d.font)? * 4.0;
        let font = LabelFont {
            weight: 700,
            ..LabelFont::new(&d.family, size)
        };
        if let Some(laid) = label::label(d.book, d.icons, font, text, Lines::default())? {
            let at = Placed {
                x,
                y: 20.0,
                color: d.text_color,
                ..Default::default()
            };
            let g = append(&mut d.dom, Dom::ROOT, &laid, &at)?;
            crate::output::paint::label(&mut d.dom, g, &d.paint.shared.svg);
            d.boxes.leaf(g, at.bounds(&laid));
            return Ok(());
        }
    }
    let t = d.dom.append(Dom::ROOT, "text");
    d.dom.text(t, text);
    d.dom.attr_num(t, "x", x);
    d.dom.attr(t, "font-size", "4ex");
    d.dom.attr(t, "font-weight", "bold");
    d.dom.attr(t, "y", "20");
    // `ex`: the parent font's x-height.
    let size = crate::text::measure::x_height(d.book, d.font)? * 4.0;
    let bold = d.book.font_or_standard(&d.family, 700, false, size)?;
    if let Some(e) = crate::text::measure::svg_line_edges(d.book, bold, text, 0.0)? {
        d.boxes.leaf(t, e.bounds(x, 20.0, "start"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn wrap_words_keep_their_separators() {
        let words = super::split_keeping_separators("a  b<br>c\u{feff}\u{85}<BR><br>");
        assert_eq!(words, ["a", "  ", "b", "<br>", "c", "\u{feff}", "\u{85}<BR>", "<br>", ""]);
    }
}

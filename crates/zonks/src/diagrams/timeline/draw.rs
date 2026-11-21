//! `svgDraw.ts`: wrapped texts, the node shapes and the boxes they take.

use super::{Draw, Node, Rect};
use crate::output::dom::bbox;
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Result, ensure};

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
        let collapsed = text
            .split([' ', '\t', '\n', '\r'])
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        crate::text::measure::advance(self.book, self.font, &collapsed)
    }

    /// `wrap(text, width)`: the tspans' texts (each line's `line.join(' ')`
    /// trimmed), the words' entities decoded.
    fn wrap(&self, text: &str, width: f64) -> Result<Vec<String>> {
        let words = split_keeping_separators(text);
        let trim = |s: String| s.trim_matches(crate::parse::js_space).to_owned();
        let mut lines: Vec<String> = vec![String::new()];
        let mut line: Vec<String> = vec![];
        // Words and separators alternate.
        for (i, word) in words.into_iter().enumerate() {
            let br = i % 2 == 1 && word == "<br>";
            let word = if i % 2 == 0 { crate::text::sanitize::text_value(&word) } else { word };
            line.push(word.clone());
            *lines.last_mut().expect("line") = trim(line.join(" "));
            let current = lines.last().expect("line").clone();
            if self.text_length(&current)? > width || br {
                line.pop();
                *lines.last_mut().expect("line") = trim(line.join(" "));
                line = if br { vec![String::new()] } else { vec![word.clone()] };
                lines.push(word);
            }
        }
        Ok(lines)
    }

    /// The `<text>` with its wrapped tspans and its box (`getBBox()`).
    fn text(&mut self, parent: NodeId, node: &Node) -> Result<(NodeId, Option<Rect>)> {
        let lines = self.wrap(&node.descr, node.width)?;
        let t = self.dom.append(parent, "text");
        self.dom.attr(t, "dy", "1em");
        self.dom.attr(t, "alignment-baseline", "middle");
        self.dom.attr(t, "dominant-baseline", "middle");
        self.dom.attr(t, "text-anchor", "middle");
        let shift = crate::text::measure::dominant_baseline_shift(self.book, self.font, "middle")?;
        let size = self.font.size;
        let mut y = 0.0_f64;
        let mut out: Option<Rect> = None;
        for (i, line) in lines.iter().enumerate() {
            let s = self.dom.append(t, "tspan");
            self.dom.attr(s, "x", "0");
            self.dom.attr(s, "dy", if i == 0 { "1em" } else { "1.1em" });
            self.dom.text(s, line);
            // The `dy`s accumulate; a tspan without characters has none to
            // move.
            if !line.is_empty() {
                y += if i == 0 { size } else { 1.1 * size };
            }
            ensure!(
                !line.contains(['\t', '\r', '\n']),
                "timeline texts with tabs or line feeds are not implemented"
            );
            if let Some(e) = crate::text::measure::svg_line_edges(self.book, self.font, line, shift)? {
                let (top, bottom) = (y + e.top, y + e.bottom);
                let r = Rect {
                    x: e.left("middle"),
                    y: top,
                    w: e.width,
                    h: bottom - top,
                };
                out = Some(match out {
                    None => r,
                    Some(a) => crate::svg::path::union(a, r),
                });
            }
        }
        Ok((t, out))
    }

    /// `getVirtualNodeHeight(elem, node, conf)`.
    pub(super) fn virtual_height(&mut self, node: &Node) -> Result<f64> {
        // Measured below the SVG, outside `.section-*`: the root's weight.
        let styled = std::mem::replace(&mut self.font, self.root_font);
        let g = self.dom.append(Dom::ROOT, "g");
        let measured = self.text(g, node);
        self.font = styled;
        let (_, b) = measured?;
        self.dom.remove(g);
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
        self.dom.attr(path, "id", format!("{}-node-{}", self.id, self.node_count));
        self.node_count += 1;
        self.dom.attr(path, "class", "node-bkg");
        self.dom.attr(path, "d", d);
        self.boxes.leaf(path, path_box(height, width, r, rd));
        if !redux {
            let l = self.dom.append(bkg, "line");
            self.dom.attr(l, "class", format!("node-line-{section}"));
            self.dom.attr(l, "x1", "0");
            self.dom.attr(l, "y1", num(height));
            self.dom.attr(l, "x2", num(width));
            self.dom.attr(l, "y2", num(height));
            self.boxes.leaf(l, bbox::line(0.0, height, width, height));
        }
        if self.look == "neo" {
            self.dom.attr(g, "data-look", "neo");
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
        }
        Ok((height, width))
    }

    pub(super) fn line(&mut self, parent: NodeId, x1: f64, y1: f64, x2: f64, y2: f64) -> NodeId {
        let l = self.dom.append(parent, "line");
        self.dom.attr(l, "x1", num(x1));
        self.dom.attr(l, "y1", num(y1));
        self.dom.attr(l, "x2", num(x2));
        self.dom.attr(l, "y2", num(y2));
        self.boxes.leaf(l, bbox::line(x1, y1, x2, y2));
        l
    }

    /// A wrapper group translated to `(x, y)`.
    pub(super) fn wrapper(&mut self, class: Option<&str>) -> NodeId {
        let g = self.dom.append(Dom::ROOT, "g");
        if let Some(c) = class {
            self.dom.attr(g, "class", c);
        }
        g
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
pub(super) fn title(d: &mut Draw, text: &str, x: f64) -> Result<()> {
    let t = d.dom.append(Dom::ROOT, "text");
    d.dom.text(t, text);
    d.dom.attr(t, "x", num(x));
    d.dom.attr(t, "font-size", "4ex");
    d.dom.attr(t, "font-weight", "bold");
    d.dom.attr(t, "y", "20");
    // `ex`: the parent font's x-height.
    let size = crate::text::measure::x_height(d.book, d.font)? * 4.0;
    let bold = d.book.font_or_standard(&d.family, 700, false, size)?;
    d.title = Some(t);
    if let Some(e) = crate::text::measure::svg_line_edges(d.book, bold, text, 0.0)? {
        let (top, bottom) = (20.0 + e.top, 20.0 + e.bottom);
        d.boxes.leaf(
            t,
            Rect {
                x: x + e.start_x,
                y: top,
                w: e.width,
                h: bottom - top,
            },
        );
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

//! `journeyRenderer.ts` and `svgDraw.js`: the actor legend, the sections
//! and tasks with their faces, and the drawing's extent.

use super::{Draw, Task};
use crate::output::dom::{Dom, NodeId, num};
use crate::text::inline::{LabelFont, Lines};
use crate::text::measure::split_line_breaks;
use anyhow::{Context, Result};
use std::f64::consts::PI;

impl Draw<'_> {
    /// `getBoundingClientRect().width` of a start-anchored text at `x` in
    /// the SVG.
    fn client_width(&self, text: &str) -> Result<f64> {
        let collapsed = text
            .split([' ', '\t', '\n', '\r'])
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if collapsed.is_empty() {
            return Ok(0.0);
        }
        let b = crate::text::measure::svg_text_box_at(self.book, &[(self.font, collapsed)], 0.0)?;
        Ok(b.width)
    }

    /// A task or section name laid out with its markup, formulas and icons,
    /// `None` when it has none of these: its lines in the task font, wrapped
    /// to `wrap` under the `fo` placement.
    fn inline_label(&self, content: &str, wrap: f64) -> Result<Option<crate::output::svg_text::TextLabel>> {
        let fo = self.conf.text_placement == "fo";
        let how = Lines {
            height: (!fo).then_some(self.conf.task_font_size),
            wrap: if fo { wrap } else { f64::INFINITY },
        };
        let font = LabelFont::new(&self.family, self.font.size);
        self.labels.lines(self.book, self.icons, font, content, how)
    }

    /// `svgDraw.drawCircle`.
    fn circle(&mut self, parent: NodeId, cx: f64, cy: f64, fill: &str, pos: usize, title: Option<&str>) {
        let c = self.dom.append(parent, "circle");
        self.dom.attr_num(c, "cx", cx);
        self.dom.attr_num(c, "cy", cy);
        self.dom.attr(c, "class", format!("actor-{pos}"));
        self.dom.attr(c, "fill", fill);
        self.dom.attr(c, "stroke", "#000");
        self.dom.attr(c, "r", "7");
        if let Some(t) = title {
            let tt = self.dom.append(c, "title");
            self.dom.text(tt, &crate::text::sanitize::text_value(t));
        }
    }

    /// `svgDrawCommon.drawRect` for a note rectangle.
    #[expect(clippy::too_many_arguments)]
    fn rect(&mut self, parent: NodeId, x: f64, y: f64, w: f64, h: f64, fill: &str, class: &str) {
        let r = self.dom.append(parent, "rect");
        self.dom.attr_num(r, "x", x);
        self.dom.attr_num(r, "y", y);
        self.dom.attr(r, "fill", fill);
        self.dom.attr(r, "stroke", "#666");
        self.dom.attr_num(r, "width", w);
        self.dom.attr_num(r, "height", h);
        self.dom.attr(r, "rx", "3");
        self.dom.attr(r, "ry", "3");
        self.dom.attr(r, "class", class);
        if let Some(paint) = self.type_paint(class) {
            paint.write(&mut self.dom, r, None);
        }
    }

    /// `.task-type-N,.section-type-N{fill:${fillTypeN};}` for an element of
    /// `class`.
    fn type_paint(&self, class: &str) -> Option<crate::output::paint::Paint> {
        class
            .split_ascii_whitespace()
            .filter_map(|c| c.strip_prefix("task-type-").or_else(|| c.strip_prefix("section-type-")))
            .filter_map(|n| n.parse::<usize>().ok())
            .filter_map(|n| self.theme.of_type(n))
            .fold(None, |acc: Option<crate::output::paint::Paint>, p| Some(acc.unwrap_or_default().over(p)))
    }

    /// `_drawTextCandidateFunc(conf)(content, g, x, y, w, h, {class}, conf, colour)`.
    #[expect(clippy::too_many_arguments)]
    fn text(&mut self, g: NodeId, content: &str, x: f64, y: f64, w: f64, h: f64, class: &str, colour: &str) -> Result<()> {
        // Task and section names with markup, formulas or icons are centred
        // in the box.
        if let Some(label) = self.inline_label(content, w)? {
            use crate::text::inline::{Anchor, Baseline, Placed, append};
            let at = Placed {
                x: x + w / 2.0,
                y: y + h / 2.0,
                anchor: Anchor::Middle,
                baseline: Baseline::Middle,
                class: "label",
                // The `fo` label takes `.label`'s `color`.
                color: (self.conf.text_placement != "fo").then_some(colour),
                ..Default::default()
            };
            let label = append(&mut self.dom, g, &label, &at)?;
            let theme = &self.theme;
            crate::output::paint::inline_styles(&mut self.dom, label, &|d, n| theme.label_rules(d, n));
            return Ok(());
        }
        match self.conf.text_placement.as_str() {
            // The `foreignObject` branch: the text in its box (a centred
            // `table-cell` in the page font, wrapped), as SVG text.
            "fo" => {
                use crate::text::measure::{TextStyle, boxed_label};
                let fonts = |s: TextStyle| self.book.font_or_standard(&self.family, s.weight, s.italic, self.font.size);
                let lines = text_lines(content);
                let label = boxed_label(self.book, &fonts, &self.family, &lines, (w, h))?;
                let t = self.dom.append(g, "g");
                self.dom.attr(t, "transform", format!("translate({}, {})", num(x), num(y)));
                crate::output::svg_text::append_label(
                    &mut self.dom,
                    t,
                    &label,
                    &crate::output::svg_text::Look {
                        class: "label",
                        ..Default::default()
                    },
                )?;
                let theme = &self.theme;
                crate::output::paint::inline_styles(&mut self.dom, t, &|d, n| theme.label_rules(d, n));
            }
            _ => self.tspans(g, content, x, y, w, h, class, Some(colour))?,
        }
        Ok(())
    }

    /// `byTspan`.
    #[expect(clippy::too_many_arguments)]
    fn tspans(&mut self, g: NodeId, content: &str, x: f64, y: f64, w: f64, h: f64, class: &str, colour: Option<&str>) -> Result<()> {
        let lines = split_line_breaks(content);
        let size = self.conf.task_font_size;
        for (i, line) in lines.iter().enumerate() {
            let dy = i as f64 * size - (size * (lines.len() - 1) as f64) / 2.0;
            let t = self.dom.append(g, "text");
            self.dom.attr_num(t, "x", x + w / 2.0);
            self.dom.attr_num(t, "y", y);
            if let Some(c) = colour {
                self.dom.attr(t, "fill", c);
            }
            // The type rule (`.section-type-N`) under the inline style.
            let inline = crate::output::paint::Paint::inline(&[
                ("text-anchor", "middle"),
                ("font-size", &format!("{}px", num(size))),
                ("font-family", &self.conf.task_font_family),
            ]);
            self.type_paint(class).unwrap_or_default().over(&inline).write(&mut self.dom, t, None);
            let s = self.dom.append(t, "tspan");
            self.dom.attr_num(s, "x", x + w / 2.0);
            self.dom.attr_num(s, "dy", dy);
            self.dom.text(s, &crate::text::sanitize::text_value(line));
            self.dom.attr_num(t, "y", y + h / 2.0);
            self.dom.attr(t, "dominant-baseline", "central");
            self.dom.attr(t, "alignment-baseline", "central");
            self.dom.attr(t, "class", class);
        }
        Ok(())
    }
}

/// `initGraphics(diagram, id)`'s arrowhead marker (`refX 5`, `refY 2`,
/// `markerWidth 6`, `markerHeight 4`, `orient auto`, units of the stroke
/// width; its path `M 0,0 V 4 L6,2 Z`, inside its viewport).
pub(super) const ARROWHEAD: crate::output::paint::MarkerSpec = crate::output::paint::MarkerSpec {
    view_box: None,
    reference: (5.0, 2.0),
    size: (6.0, 4.0),
    stroke_units: true,
    orient: crate::output::paint::Orient::Auto,
    aspect: None,
    bounds: Some((0.0, 0.0, 6.0, 4.0)),
};

/// How far the axis arrow's head reaches above and below the axis: half
/// [`ARROWHEAD`]'s height of 4 in units of the stroke width 4.
pub(super) const ARROWHEAD_HALF_HEIGHT: f64 = 8.0;

/// The axis arrow's head, drawn in place after the axis `line` (stroke
/// width 4) ending at `(x, y)`, pointing right.
pub(super) fn arrowhead(dom: &mut Dom, line: NodeId, x: f64, y: f64) {
    let end = crate::output::paint::EdgeEnd {
        x,
        y,
        angle: 0.0,
        start: false,
    };
    let into = crate::output::paint::arrowhead(dom, line, "marker", &ARROWHEAD, end, 4.0);
    let path = dom.append(into, "path");
    dom.attr(path, "d", "M 0,0 V 4 L6,2 Z");
}

/// An actor's legend lines: wrapped at spaces to `maxLabelWidth`, words
/// broken with hyphens.
fn legend_lines(d: &Draw, person: &str) -> Result<Vec<String>> {
    let full = d.client_width(person)?;
    let mut lines: Vec<String> = vec![];
    if full <= d.conf.max_label_width {
        lines.push(person.to_owned());
    } else {
        let mut current = String::new();
        for word in person.split(' ') {
            let test = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if d.client_width(&test)? > d.conf.max_label_width {
                if !current.is_empty() {
                    lines.push(current.clone());
                }
                current = word.to_owned();
                if d.client_width(word)? > d.conf.max_label_width {
                    let mut broken = String::new();
                    for c in word.chars() {
                        broken.push(c);
                        if d.client_width(&format!("{broken}-"))? > d.conf.max_label_width {
                            let mut head = broken.clone();
                            // `brokenWord.slice(0, -1)` drops one UTF-16 unit: of
                            // an astral character, a lone surrogate stays, which
                            // the SVG output writes as U+FFFD.
                            if head.pop().is_some_and(|c| c.len_utf16() == 2) {
                                head.push('\u{fffd}');
                            }
                            lines.push(format!("{head}-"));
                            broken = c.to_string();
                        }
                    }
                    current = broken;
                }
            } else {
                current = test;
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    Ok(lines)
}

/// A name's lines for the `fo` placement's box.
fn text_lines(content: &str) -> Vec<Vec<(String, crate::text::measure::TextStyle)>> {
    split_line_breaks(content)
        .iter()
        .map(|line| vec![(crate::text::sanitize::text_value(line), Default::default())])
        .collect()
}

/// `drawActorLegend`: the actors' circles and names; returns the widest
/// name that widens the left margin.
pub(super) fn actor_legend(d: &mut Draw, names: &[String], legend: &[usize], colours: &[String]) -> Result<f64> {
    let mut max_width = 0.0_f64;
    let mut y_pos = 60.0;
    for &pos in legend {
        let person = &names[pos];
        d.circle(Dom::ROOT, 20.0, y_pos, &colours[pos], pos, None);
        // A name with markup, formulas or icons is laid out, wrapped to
        // `maxLabelWidth`.
        let font = LabelFont::new(&d.family, d.font.size);
        let how = Lines {
            height: Some(20.0),
            wrap: d.conf.max_label_width,
        };
        if let Some(label) = d.labels.lines(d.book, d.icons, font, person, how)? {
            let at = crate::text::inline::Placed {
                x: 40.0 + d.conf.box_text_margin * 2.0,
                y: y_pos + 7.0,
                class: "legend",
                color: d.theme.text_color.as_deref(),
                ..Default::default()
            };
            let g = crate::text::inline::append(&mut d.dom, Dom::ROOT, &label, &at)?;
            let theme = &d.theme;
            crate::output::paint::inline_styles(&mut d.dom, g, &|dom, n| theme.label_rules(dom, n));
            let w = label.width;
            if w > max_width && w > d.conf.left_margin - w {
                max_width = w;
            }
            y_pos += label.height.max(20.0);
            continue;
        }
        let lines = legend_lines(d, person)?;
        for (index, line) in lines.iter().enumerate() {
            // `svgDrawCommon.drawText`.
            let x = 40.0;
            let t = d.dom.append(Dom::ROOT, "text");
            d.dom.attr_num(t, "x", x);
            d.dom.attr_num(t, "y", y_pos + 7.0 + index as f64 * 20.0);
            d.dom.attr(t, "class", "legend");
            d.theme.legend().write(&mut d.dom, t, None);
            let text = crate::text::sanitize::text_value(&split_line_breaks(line).join(" "));
            let s = d.dom.append(t, "tspan");
            let tx = x + d.conf.box_text_margin * 2.0;
            d.dom.attr_num(s, "x", tx);
            d.dom.text(s, &text);
            let w = d.client_width(&text)?;
            if w > max_width && w > d.conf.left_margin - w {
                max_width = w;
            }
        }
        y_pos += (lines.len() as f64 * 20.0).max(20.0);
    }
    Ok(max_width)
}

/// `bounds.insert(startx, starty, stopx, stopy)`: the drawing's extent.
#[derive(Default)]
pub(super) struct Bounds(pub(super) Option<[f64; 4]>);

impl Bounds {
    pub(super) fn insert(&mut self, a: f64, b: f64, c: f64, e: f64) {
        let r = [a.min(c), b.min(e), a.max(c), b.max(e)];
        self.0 = Some(match self.0 {
            None => r,
            Some(o) => [o[0].min(r[0]), o[1].min(r[1]), o[2].max(r[2]), o[3].max(r[3])],
        });
    }
}

/// The task width the content needs unwrapped: each task's widest line
/// and each section's title over its run of tasks (a header spans
/// `width · count + diagramMarginX · (count − 1)`), with a 10 px inset on
/// both sides.
pub(super) fn content_width(d: &Draw, tasks: &[Task]) -> Result<f64> {
    const INSET: f64 = 2.0 * 10.0;
    let widest = |text: &str| -> Result<f64> {
        if let Some(label) = d.inline_label(text, f64::INFINITY)? {
            return Ok(label.width);
        }
        split_line_breaks(text)
            .iter()
            .try_fold(0.0_f64, |w, line| Ok(w.max(d.client_width(line)?)))
    };
    let mx = d.conf.diagram_margin_x;
    let mut width = 0.0_f64;
    let mut i = 0;
    while i < tasks.len() {
        let section = &tasks[i].section;
        let count = tasks[i..].iter().take_while(|t| t.section == *section).count();
        // Unsectioned tasks draw no header.
        if !section.is_empty() {
            let n = count as f64;
            width = width.max((widest(section)? + INSET - mx * (n - 1.0)) / n);
        }
        for task in &tasks[i..i + count] {
            width = width.max(widest(&task.task)? + INSET);
        }
        i += count;
    }
    Ok(width)
}

/// The box height the task names and section titles need as they wrap
/// in their boxes (at the task width already set): the most lines any of
/// them takes, each a line box high, and
/// [`crate::config::zonks_defaults::JOURNEY_TEXT_PAD`] above and below.
/// Only the `fo` placement wraps; the others stack their `<br>` lines
/// `taskFontSize` apart.
pub(super) fn content_height(d: &Draw, tasks: &[Task]) -> Result<f64> {
    let c = &d.conf;
    let (cw, mx) = (c.width, c.diagram_margin_x);
    let fo = c.text_placement == "fo";
    let line = if fo {
        crate::text::measure::normal_line_spacing(d.book, d.font)?
    } else {
        c.task_font_size
    };
    // The height of `text`'s lines at width `w`.
    let lines = |text: &str, w: f64| -> Result<f64> {
        if let Some(label) = d.inline_label(text, w)? {
            return Ok(label.height);
        }
        if !fo {
            return Ok(split_line_breaks(text).len() as f64 * line);
        }
        use crate::text::measure::{TextStyle, boxed_label};
        let fonts = |s: TextStyle| d.book.font_or_standard(&d.family, s.weight, s.italic, d.font.size);
        Ok(boxed_label(d.book, &fonts, &d.family, &text_lines(text), (w, c.height))?.lines.len() as f64 * line)
    };
    let mut most = 0.0_f64;
    let mut i = 0;
    while i < tasks.len() {
        let section = &tasks[i].section;
        let count = tasks[i..].iter().take_while(|t| t.section == *section).count();
        if !section.is_empty() {
            let n = count as f64;
            most = most.max(lines(section, cw * n + mx * (n - 1.0))?);
        }
        for task in &tasks[i..i + count] {
            most = most.max(lines(&task.task, cw)?);
        }
        i += count;
    }
    Ok(most + 2.0 * crate::config::zonks_defaults::JOURNEY_TEXT_PAD)
}

/// `drawTasks`: the section headers and each task's line, face, box,
/// actors and text.
pub(super) fn draw_tasks(d: &mut Draw, tasks: &[Task], names: &[String], colours: &[String], left_margin: f64, bounds: &mut Bounds) -> Result<()> {
    let c = &d.conf;
    let (cw, ch, mx, my, tm) = (c.width, c.height, c.diagram_margin_x, c.diagram_margin_y, c.task_margin);
    // The boxes are `bh` high; what they grew by beyond `height` moves the
    // task row (below the sections) and the faces (below the tasks) down
    // by as much per row, keeping Mermaid's gaps.
    let bh = c.box_height;
    let grow = bh - ch;
    let task_pos = ch * 2.0 + my + grow;
    let faces = 300.0 + 2.0 * grow;
    // `lastSection = ''`: unsectioned tasks draw no header.
    let mut last_section = String::new();
    let mut section_number = 0usize;
    let (mut fill, mut colour, mut num_) = ("#CCC".to_owned(), "black".to_owned(), 0usize);
    for (i, task) in tasks.iter().enumerate() {
        let x = i as f64 * tm + i as f64 * cw + left_margin;
        if last_section != task.section {
            fill = d.conf.section_fills[section_number % d.conf.section_fills.len()].clone();
            num_ = section_number % d.conf.section_fills.len();
            colour = d.conf.section_colours[section_number % d.conf.section_colours.len()].clone();
            let count = tasks[i..].iter().take_while(|t| t.section == task.section).count();
            let g = d.dom.append(Dom::ROOT, "g");
            let class = format!("journey-section section-type-{num_}");
            let w = cw * count as f64 + mx * (count as f64 - 1.0);
            d.rect(g, x, 50.0, w, bh, &fill, &class);
            d.text(g, &task.section, x, 50.0, w, bh, &class, &colour)?;
            last_section = task.section.clone();
            section_number += 1;
        }
        // `drawTask`.
        let center = x + cw / 2.0;
        let g = d.dom.append(Dom::ROOT, "g");
        let l = d.dom.append(g, "line");
        crate::output::paint::data_id(&mut d.dom, l, &format!("task{i}"));
        d.dom.attr_num(l, "x1", center);
        d.dom.attr_num(l, "y1", task_pos);
        d.dom.attr_num(l, "x2", center);
        d.dom.attr_num(l, "y2", faces + 150.0);
        d.dom.attr(l, "class", "task-line");
        d.dom.attr(l, "stroke-width", "1px");
        d.dom.attr(l, "stroke-dasharray", "4 2");
        d.dom.attr(l, "stroke", "#666");
        d.theme.line().write(&mut d.dom, l, None);
        // A score that is not a finite number (`Number("0x")`) has no
        // face: Mermaid would draw it at y = NaN.
        if task.score.is_finite() {
            let cy = faces + (5.0 - task.score) * 30.0;
            face(&mut d.dom, &d.theme, g, center, cy, task.score);
            // The face with its stroke (radius 15, width 2) stays inside
            // the viewBox; Mermaid's bounds stop at the score-0 centre.
            bounds.insert(center - 16.0, cy - 16.0, center + 16.0, cy + 16.0);
        }
        let class = format!("task task-type-{num_}");
        d.rect(g, x, task_pos, cw, bh, &fill, &class);
        let mut x_pos = x + 14.0;
        for person in &task.people {
            let pos = names.iter().position(|n| n == person).context("journey actor")?;
            d.circle(g, x_pos, task_pos, &colours[pos], pos, Some(person));
            x_pos += 10.0;
        }
        d.text(g, &task.task, x, task_pos, cw, bh, "task", &colour)?;
        bounds.insert(x, task_pos, x + mx + tm, faces + 5.0 * 30.0);
    }
    Ok(())
}

/// `drawFace(g, {cx, cy, score})`.
fn face(dom: &mut Dom, theme: &super::paint::Theme, g: NodeId, cx: f64, cy: f64, score: f64) {
    let radius = 15.0;
    let c = dom.append(g, "circle");
    dom.attr_num(c, "cx", cx);
    dom.attr_num(c, "cy", cy);
    dom.attr(c, "class", "face");
    dom.attr_num(c, "r", radius);
    dom.attr(c, "stroke-width", "2");
    dom.attr(c, "overflow", "visible");
    theme.face().write(dom, c, None);
    let f = dom.append(g, "g");
    for dx in [-radius / 3.0, radius / 3.0] {
        let e = dom.append(f, "circle");
        dom.attr_num(e, "cx", cx + dx);
        dom.attr_num(e, "cy", cy - radius / 3.0);
        dom.attr(e, "r", "1.5");
        dom.attr(e, "stroke-width", "2");
        dom.attr(e, "fill", "#666");
        dom.attr(e, "stroke", "#666");
    }
    if score > 3.0 {
        let p = dom.append(f, "path");
        dom.attr(p, "class", "mouth");
        dom.attr(
            p,
            "d",
            crate::svg::d3_arc::arc_path(radius / 2.0, radius / 2.2, PI / 2.0, 3.0 * (PI / 2.0)),
        );
        dom.attr(p, "transform", format!("translate({},{})", num(cx), num(cy + 2.0)));
        theme.mouth().write(dom, p, None);
    } else if score < 3.0 {
        let p = dom.append(f, "path");
        dom.attr(p, "class", "mouth");
        dom.attr(
            p,
            "d",
            crate::svg::d3_arc::arc_path(radius / 2.0, radius / 2.2, (3.0 * PI) / 2.0, 5.0 * (PI / 2.0)),
        );
        dom.attr(p, "transform", format!("translate({},{})", num(cx), num(cy + 7.0)));
        theme.mouth().write(dom, p, None);
    } else {
        let l = dom.append(f, "line");
        dom.attr(l, "class", "mouth");
        dom.attr(l, "stroke", "#666");
        dom.attr_num(l, "x1", cx - 5.0);
        dom.attr_num(l, "y1", cy + 7.0);
        dom.attr_num(l, "x2", cx + 5.0);
        dom.attr_num(l, "y2", cy + 7.0);
        dom.attr(l, "stroke-width", "1px");
        theme.mouth().write(dom, l, None);
    }
}

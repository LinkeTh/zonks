//! `journeyRenderer.ts` and `svgDraw.js`: the actor legend, the sections
//! and tasks with their faces, and the drawing's extent.

use super::{Draw, Task};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Context, Result, bail, ensure};
use std::f64::consts::PI;
use std::sync::LazyLock;

/// `/<br\s*\/?>/gi`.
static BR: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"(?i)<br\s*/?>").expect("br regex"));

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

    /// `svgDraw.drawCircle`.
    fn circle(&mut self, parent: NodeId, cx: f64, cy: f64, fill: &str, pos: usize, title: Option<&str>) {
        let c = self.dom.append(parent, "circle");
        self.dom.attr(c, "cx", num(cx));
        self.dom.attr(c, "cy", num(cy));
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
        self.dom.attr(r, "x", num(x));
        self.dom.attr(r, "y", num(y));
        self.dom.attr(r, "fill", fill);
        self.dom.attr(r, "stroke", "#666");
        self.dom.attr(r, "width", num(w));
        self.dom.attr(r, "height", num(h));
        self.dom.attr(r, "rx", "3");
        self.dom.attr(r, "ry", "3");
        self.dom.attr(r, "class", class);
    }

    /// `_drawTextCandidateFunc(conf)(content, g, x, y, w, h, {class}, conf, colour)`.
    #[expect(clippy::too_many_arguments)]
    fn text(&mut self, g: NodeId, content: &str, x: f64, y: f64, w: f64, h: f64, class: &str, colour: &str) -> Result<()> {
        match self.conf.text_placement.as_str() {
            // The `foreignObject` branch: the text in its box (a centred
            // `table-cell` in the page font, wrapped), as SVG text.
            "fo" => {
                use crate::text::measure::{TextStyle, boxed_label};
                let fonts = |s: TextStyle| self.book.font_or_standard(&self.family, s.weight(), s.italic, self.font.size);
                let text = crate::text::sanitize::text_value(content);
                let lines = [vec![(text, TextStyle::default())]];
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
            }
            "old" => bail!("journey textPlacement old is not implemented"),
            _ => self.tspans(g, content, x, y, w, h, class, Some(colour))?,
        }
        Ok(())
    }

    /// `byTspan`.
    #[expect(clippy::too_many_arguments)]
    fn tspans(&mut self, g: NodeId, content: &str, x: f64, y: f64, w: f64, h: f64, class: &str, colour: Option<&str>) -> Result<()> {
        let lines: Vec<&str> = BR.split(content).collect();
        let size = self.conf.task_font_size;
        for (i, line) in lines.iter().enumerate() {
            let dy = i as f64 * size - (size * (lines.len() - 1) as f64) / 2.0;
            let t = self.dom.append(g, "text");
            self.dom.attr(t, "x", num(x + w / 2.0));
            self.dom.attr(t, "y", num(y));
            if let Some(c) = colour {
                self.dom.attr(t, "fill", c);
            }
            self.dom.style(t, "text-anchor", Some("middle"))?;
            self.dom.style(t, "font-size", Some(&format!("{}px", num(size))))?;
            let family = self.conf.task_font_family.clone();
            self.dom.style(t, "font-family", Some(&family))?;
            let s = self.dom.append(t, "tspan");
            self.dom.attr(s, "x", num(x + w / 2.0));
            self.dom.attr(s, "dy", num(dy));
            self.dom.text(s, &crate::text::sanitize::text_value(line));
            self.dom.attr(t, "y", num(y + h / 2.0));
            self.dom.attr(t, "dominant-baseline", "central");
            self.dom.attr(t, "alignment-baseline", "central");
            self.dom.attr(t, "class", class);
        }
        Ok(())
    }
}

/// `initGraphics(diagram, id)`: the arrowhead marker.
pub(super) fn init_graphics(d: &mut Draw, id: &str) {
    let defs = d.dom.append(Dom::ROOT, "defs");
    let marker = d.dom.append(defs, "marker");
    for (k, v) in [
        ("id", format!("{id}-arrowhead")),
        ("refX", "5".into()),
        ("refY", "2".into()),
        ("markerWidth", "6".into()),
        ("markerHeight", "4".into()),
        ("orient", "auto".into()),
    ] {
        d.dom.attr(marker, k, v);
    }
    let mp = d.dom.append(marker, "path");
    d.dom.attr(mp, "d", "M 0,0 V 4 L6,2 Z");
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
                            // `brokenWord.slice(0, -1)`: one UTF-16 unit.
                            ensure!(
                                (head.chars().last().map_or(1, char::len_utf16)) == 1,
                                "journey actor names with astral characters are not implemented"
                            );
                            head.pop();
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

/// `drawActorLegend`: the actors' circles and names; returns the widest
/// name that widens the left margin.
pub(super) fn actor_legend(d: &mut Draw, names: &[String], colours: &[String]) -> Result<f64> {
    let mut max_width = 0.0_f64;
    let mut y_pos = 60.0;
    for (pos, person) in names.iter().enumerate() {
        d.circle(Dom::ROOT, 20.0, y_pos, &colours[pos], pos, None);
        let lines = legend_lines(d, person)?;
        for (index, line) in lines.iter().enumerate() {
            // `svgDrawCommon.drawText`.
            let x = 40.0;
            let t = d.dom.append(Dom::ROOT, "text");
            d.dom.attr(t, "x", num(x));
            d.dom.attr(t, "y", num(y_pos + 7.0 + index as f64 * 20.0));
            d.dom.attr(t, "class", "legend");
            let text = crate::text::sanitize::text_value(&BR.replace_all(line, " "));
            let s = d.dom.append(t, "tspan");
            let tx = x + d.conf.box_text_margin * 2.0;
            d.dom.attr(s, "x", num(tx));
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

/// `drawTasks`: the section headers and each task's line, face, box,
/// actors and text.
pub(super) fn draw_tasks(
    d: &mut Draw,
    tasks: &[Task],
    names: &[String],
    colours: &[String],
    left_margin: f64,
    id: &str,
    bounds: &mut Bounds,
) -> Result<()> {
    let c = &d.conf;
    let (cw, ch, mx, my, tm) = (c.width, c.height, c.diagram_margin_x, c.diagram_margin_y, c.task_margin);
    let task_pos = ch * 2.0 + my;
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
            d.rect(g, x, 50.0, w, ch, &fill, &class);
            d.text(g, &task.section, x, 50.0, w, ch, &class, &colour)?;
            last_section = task.section.clone();
            section_number += 1;
        }
        // `drawTask`.
        let center = x + cw / 2.0;
        let g = d.dom.append(Dom::ROOT, "g");
        let l = d.dom.append(g, "line");
        d.dom.attr(l, "id", format!("{id}-task{i}"));
        d.dom.attr(l, "x1", num(center));
        d.dom.attr(l, "y1", num(task_pos));
        d.dom.attr(l, "x2", num(center));
        d.dom.attr(l, "y2", "450");
        d.dom.attr(l, "class", "task-line");
        d.dom.attr(l, "stroke-width", "1px");
        d.dom.attr(l, "stroke-dasharray", "4 2");
        d.dom.attr(l, "stroke", "#666");
        // A score that is not a finite number (`Number("0x")`) has no
        // face: Mermaid would draw it at y = NaN.
        if task.score.is_finite() {
            let cy = 300.0 + (5.0 - task.score) * 30.0;
            face(&mut d.dom, g, center, cy, task.score);
            // The face with its stroke (radius 15, width 2) stays inside
            // the viewBox; Mermaid's bounds stop at the score-0 centre.
            bounds.insert(center - 16.0, cy - 16.0, center + 16.0, cy + 16.0);
        }
        let class = format!("task task-type-{num_}");
        d.rect(g, x, task_pos, cw, ch, &fill, &class);
        let mut x_pos = x + 14.0;
        for person in &task.people {
            let pos = names.iter().position(|n| n == person).context("journey actor")?;
            d.circle(g, x_pos, task_pos, &colours[pos], pos, Some(person));
            x_pos += 10.0;
        }
        d.text(g, &task.task, x, task_pos, cw, ch, "task", &colour)?;
        bounds.insert(x, task_pos, x + mx + tm, 300.0 + 5.0 * 30.0);
    }
    Ok(())
}

/// `drawFace(g, {cx, cy, score})`.
fn face(dom: &mut Dom, g: NodeId, cx: f64, cy: f64, score: f64) {
    let radius = 15.0;
    let c = dom.append(g, "circle");
    dom.attr(c, "cx", num(cx));
    dom.attr(c, "cy", num(cy));
    dom.attr(c, "class", "face");
    dom.attr(c, "r", num(radius));
    dom.attr(c, "stroke-width", "2");
    dom.attr(c, "overflow", "visible");
    let f = dom.append(g, "g");
    for dx in [-radius / 3.0, radius / 3.0] {
        let e = dom.append(f, "circle");
        dom.attr(e, "cx", num(cx + dx));
        dom.attr(e, "cy", num(cy - radius / 3.0));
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
    } else if score < 3.0 {
        let p = dom.append(f, "path");
        dom.attr(p, "class", "mouth");
        dom.attr(
            p,
            "d",
            crate::svg::d3_arc::arc_path(radius / 2.0, radius / 2.2, (3.0 * PI) / 2.0, 5.0 * (PI / 2.0)),
        );
        dom.attr(p, "transform", format!("translate({},{})", num(cx), num(cy + 7.0)));
    } else {
        let l = dom.append(f, "line");
        dom.attr(l, "class", "mouth");
        dom.attr(l, "stroke", "#666");
        dom.attr(l, "x1", num(cx - 5.0));
        dom.attr(l, "y1", num(cy + 7.0));
        dom.attr(l, "x2", num(cx + 5.0));
        dom.attr(l, "y2", num(cy + 7.0));
        dom.attr(l, "stroke-width", "1px");
    }
}

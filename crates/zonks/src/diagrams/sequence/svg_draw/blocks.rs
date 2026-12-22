//! Participant boxes, activations and loops (`drawBox`, `drawActivation`,
//! `drawLoop`).
use super::paint::{El, Tag, class};
use super::{Draw, LoopModel, Rect, TextData, palette_color};
use crate::output::dom::{Dom, NodeId, num};
use crate::output::svg_text::TextLabel;
use anyhow::{Result, bail, ensure};

impl Draw<'_> {
    /// `drawBox(elem, box, conf)`.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn draw_box(
        &mut self,
        startx: f64,
        starty: f64,
        stopx: f64,
        stopy: f64,
        fill: &str,
        name: Option<&str>,
        x: f64,
        y: f64,
        width: f64,
        text_max_height: f64,
    ) -> Result<()> {
        let root = self.root();
        let g = self.dom.append(root, "g");
        self.draw_background_rect(g, startx, starty, stopx, stopy, Some(fill.to_owned()), Some("rgb(0,0,0, 0.5)".into()));
        let font = &self.conf.message_font;
        if let Some(name) = name.filter(|n| !n.is_empty())
            && let Some(label) = self.rich(name, font)?
        {
            // Measured in the message font (`calculateActorMargins`).
            let (left, top) = (
                x + width / 2.0 - label.width / 2.0,
                y + self.conf.box_text_margin + text_max_height / 2.0 - label.height / 2.0,
            );
            self.draw_rich(g, &label, left, top, crate::output::svg_text::Align::Center, "text")?;
        } else if let Some(name) = name.filter(|n| !n.is_empty()) {
            self.by_tspan(name, g, x, y + self.conf.box_text_margin + text_max_height / 2.0, width, 0.0, "text")?;
        }
        self.dom.lower(g);
        Ok(())
    }

    /// `drawActivation(elem, bounds, verticalPos, conf, actorActivations)`.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn draw_activation(
        &mut self,
        anchored: NodeId,
        startx: f64,
        starty: f64,
        stopx: f64,
        vertical_pos: f64,
        activations: usize,
        index: usize,
    ) -> Result<()> {
        let mut rect = Rect::note();
        rect.x = startx;
        rect.y = starty;
        let classes = [class::ACTIVATION0, class::ACTIVATION1, class::ACTIVATION2][activations % 3];
        rect.class = Some(format!("activation{}", activations % 3));
        rect.width = stopx - startx;
        rect.height = vertical_pos - starty;
        let elem = self.draw_rect(anchored, &rect);
        if self.color_theme() {
            let tv = &self.conf.theme_variables;
            let stroke = palette_color(&tv["borderColorArray"], index);
            self.dom.style(elem, "stroke", stroke.as_deref())?;
            let fill = palette_color(&tv["bkgColorArray"], index).or_else(|| tv["mainBkg"].as_str().map(str::to_owned));
            self.dom.style(elem, "fill", fill.as_deref())?;
        }
        self.paint(elem, El::new(Tag::Rect, classes).looked().in_g(true));
        Ok(())
    }

    /// The width of a block's label tab drawing `label` (`loop`, `alt`, …):
    /// `sequence.labelBoxWidth` when the user set it, else the zonks
    /// default that fits the label
    /// ([`crate::config::zonks_defaults::sequence_label_box_width`]).
    pub(crate) fn label_box_width(&self, label: &str) -> Result<f64> {
        let c = self.conf;
        if !c.label_box_grows {
            return Ok(c.label_box_width);
        }
        let (width, _, _) = self.dims(label, &c.message_font)?;
        Ok(crate::config::zonks_defaults::sequence_label_box_width(c.label_box_width, width))
    }

    /// `drawLoop(elem, loopModel, labelText, conf, msg)`; returns the
    /// loop's height and updates the sections' heights.
    pub(crate) fn draw_loop(&mut self, l: &mut LoopModel, label: &str, msg_id: &str) -> Result<()> {
        let c = self.conf;
        let root = self.root();
        let g = self.dom.append(root, "g");
        self.dom.attr(g, "data-et", "control-structure");
        self.dom.attr(g, "data-id", format!("i{msg_id}"));
        // A block without content keeps `undefined` bounds, which d3
        // drops from the lines.
        let (Some(sx), Some(ex), Some(ey)) = (l.startx, l.stopx, l.stopy) else {
            bail!("sequence blocks without content are not implemented");
        };
        let sy = l.starty;
        // Each corner coordinate is written four times: format it once.
        let [left, right, top, bottom] = [sx, ex, sy, ey].map(num);
        let line = |d: &mut Dom, x1: &str, y1: &str, x2: &str, y2: &str| -> NodeId {
            let n = d.append(g, "line");
            d.attr(n, "x1", x1);
            d.attr(n, "y1", y1);
            d.attr(n, "x2", x2);
            d.attr(n, "y2", y2);
            d.attr(n, "class", "loopLine");
            n
        };
        let loop_line = El::new(Tag::Line, class::LOOP_LINE);
        for (x1, y1, x2, y2) in [
            (&left, &top, &right, &top),
            (&right, &top, &right, &bottom),
            (&left, &bottom, &right, &bottom),
            (&left, &top, &left, &bottom),
        ] {
            let n = line(&mut self.dom, x1, y1, x2, y2);
            self.paint(n, loop_line);
        }
        if let Some(sections) = &l.sections {
            for s in sections {
                let y = num(s.y);
                let n = line(&mut self.dom, &left, &y, &right, &y);
                self.dom.style(n, "stroke-dasharray", Some("3, 3"))?;
                self.paint(n, loop_line);
            }
        }
        let font = &c.message_font;
        let label_box_width = self.label_box_width(label)?;
        let mut txt = TextData {
            text: label.to_owned(),
            x: sx,
            y: sy,
            font: Some(font),
            anchor: Some("middle".into()),
            valign: Some("middle".into()),
            tspan: false,
            width: Some(label_box_width.max(50.0)),
            height: Some({
                let h = c.label_box_height + 15.0;
                if h == 0.0 || h.is_nan() { 20.0 } else { h }
            }),
            text_margin: c.box_text_margin,
            class: Some("labelText".into()),
            ..TextData::default()
        };
        self.draw_label(g, &mut txt)?;
        let title = l.title.clone().unwrap_or_default();
        let mut txt = TextData {
            text: if l.title.is_some() { title } else { "undefined".into() },
            x: sx + label_box_width / 2.0 + (ex - sx) / 2.0,
            y: sy + c.box_margin + c.box_text_margin,
            anchor: Some("middle".into()),
            valign: Some("middle".into()),
            text_margin: c.box_text_margin,
            class: Some("loopText".into()),
            font: Some(font),
            tspan: true,
            ..TextData::default()
        };
        ensure!(l.title.is_some(), "loops without a title text are not implemented");
        // `drawKatex` centres a formula on the frame (`loopText`: its top on
        // the frame's).
        let math_x = |label: &TextLabel| (sx + (ex - sx) / 2.0 - label.width / 2.0).round();
        let text_elems = match self.math(&txt.text)? {
            Some(label) => {
                self.draw_math(g, &label, math_x(&label), sy.round())?;
                vec![(g, label.height.round())]
            }
            None => self.draw_text(g, &mut txt)?,
        };
        let mut sy = sy;
        if let (Some(titles), Some(sections)) = (&l.section_titles, &mut l.sections) {
            for (idx, item) in titles.iter().enumerate() {
                let Some(message) = item.as_ref().filter(|m| !m.is_empty()) else {
                    continue;
                };
                txt.text = message.clone();
                txt.x = sx + (ex - sx) / 2.0;
                txt.y = sections[idx].y + c.box_margin + c.box_text_margin;
                txt.class = Some("sectionTitle".into());
                txt.anchor = Some("middle".into());
                txt.valign = Some("middle".into());
                txt.tspan = false;
                if let Some(label) = self.math(&txt.text)? {
                    // Mermaid moves the loop's `starty` to the section's
                    // line, and the formula's bottom onto it.
                    sy = sections[idx].y;
                    self.draw_math(g, &label, math_x(&label), (sy - label.height).round())?;
                } else {
                    self.draw_text(g, &mut txt)?;
                }
                // The loop title's text heights (`textElem`), as written.
                let section_height: f64 = text_elems.iter().map(|(_, h)| *h).sum();
                sections[idx].height += (section_height + 0.5).floor() - (c.box_margin + c.box_text_margin);
            }
        }
        l.height = (ey - sy + 0.5).floor();
        Ok(())
    }
}

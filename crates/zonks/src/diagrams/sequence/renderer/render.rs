//! `draw`: the message loop, the drawing passes and the final svg size.
use super::{L, LoopWidth, Msg, MsgModel, Renderer, get_max, round};
use crate::diagrams::sequence::conf::Conf;
use crate::diagrams::sequence::svg_draw::LoopModel;
use crate::output::dom::num;
use anyhow::{Context, Result, bail, ensure};
use std::collections::HashMap;

/// A bounded message waiting to be drawn: its model and line y.
type PendingMessage = (MsgModel, f64);

impl Renderer<'_> {
    /// `draw(text, id, version, diagObj)`: the diagram's content and the
    /// `viewBox`, size and title.
    pub(crate) fn render(&mut self) -> Result<()> {
        let c = self.draw.conf;
        let (order, widths) = self.max_message_width_per_actor()?;
        self.actor_height = self.calculate_actor_margins(&order, &widths)?;
        self.draw.insert_defs(&["computer", "database", "clock"]);
        let has_boxes = !self.boxes.is_empty();
        if has_boxes {
            self.bump_vertical_pos(c.box_margin);
            if self.boxes.iter().any(|b| b.name.as_ref().is_some_and(|n| !n.is_empty())) {
                let h = self.boxes[0].text_max_height;
                self.bump_vertical_pos(h);
            }
        }
        let keys = self.participant_keys(c);
        let mut index_map: HashMap<String, usize> = HashMap::new();
        for (i, k) in keys.iter().enumerate() {
            let name = self.actor(k).map(|a| a.name.clone()).unwrap_or_else(|| k.clone());
            index_map.insert(name, i);
        }
        self.add_actor_rendering_data(&keys, 0.0)?;
        let mut messages = std::mem::take(&mut self.messages);
        let loop_widths = self.calculate_loop_bounds(&mut messages)?;
        // `insert*Head`: the arrow heads are drawn in place (Mermaid 13).
        self.draw.insert_drop_shadow();
        let (to_draw, backgrounds) = self.layout_messages(messages, c, &loop_widths, &index_map)?;
        self.draw_actors(&keys, false, &index_map)?;
        for (mut m, y) in to_draw {
            self.draw_message(&mut m, y)?;
        }
        if c.mirror_actors {
            self.draw_actors(&keys, true, &index_map)?;
        }
        self.draw_backgrounds(&backgrounds)?;
        let open_lifelines = self.fix_life_line_heights(c, &keys)?;
        self.draw_boxes(c)?;
        if has_boxes {
            self.bump_vertical_pos(c.box_margin);
        }
        let (max_height, max_width) = self.draw_actors_popup(&keys)?;
        self.configure_size(c, max_height, max_width, &open_lifelines)?;
        Ok(())
    }

    /// The drawn actor keys: all of them, or only those used by a message
    /// with `hideUnusedParticipants`.
    fn participant_keys(&self, c: &Conf) -> Vec<String> {
        let mut keys: Vec<String> = self.actors.iter().map(|(k, _)| k.clone()).collect();
        if c.hide_unused_participants {
            let used: Vec<Option<&str>> = self.messages.iter().flat_map(|m| [m.from.as_deref(), m.to.as_deref()]).collect();
            keys.retain(|k| used.contains(&Some(k.as_str())));
        }
        keys
    }

    /// The `messages.forEach` loop of `draw`: draws notes, activations and
    /// loops, bounds the messages and returns them (drawn after the actors)
    /// with the rect backgrounds.
    fn layout_messages(
        &mut self,
        messages: Vec<Msg>,
        c: &Conf,
        loop_widths: &HashMap<String, LoopWidth>,
        index_map: &HashMap<String, usize>,
    ) -> Result<(Vec<PendingMessage>, Vec<LoopModel>)> {
        let mut sequence_index = 1.0_f64;
        let mut sequence_step = 1.0_f64;
        let mut to_draw: Vec<PendingMessage> = vec![];
        let mut backgrounds: Vec<LoopModel> = vec![];
        let bm = c.box_margin;
        let btm = c.box_text_margin;
        for (index, mut msg) in messages.into_iter().enumerate() {
            let k = msg.kind;
            if k == L::Note {
                let mut note = msg.note_model.take().context("note model")?;
                self.draw_note(&mut note, &msg.id)?;
            } else if matches!(k, L::ActiveStart | L::CentralConnection | L::CentralConnectionReverse) {
                self.new_activation(&msg)?;
            } else if k == L::ActiveEnd {
                self.close_activation(&msg, index_map)?;
            } else if k.starts_titled_loop() {
                let adjust = self.adjust_loop_height(loop_widths, &mut msg, bm, bm + btm)?;
                self.new_loop(Some(&msg), None);
                self.bump_vertical_pos(adjust);
            } else if k.starts_section() {
                let adjust = self.adjust_loop_height(loop_widths, &mut msg, bm + btm, bm)?;
                self.add_section_to_loop(&msg)?;
                self.bump_vertical_pos(adjust);
            } else if k == L::RectStart {
                let adjust = self.adjust_loop_height(loop_widths, &mut msg, bm, bm)?;
                self.new_loop(None, Some(rect_fill(c, &msg)));
                self.bump_vertical_pos(adjust);
            } else if k == L::RectEnd {
                self.span_empty_block(None)?;
                let l = self.sequence_items.pop().context("rect end without a start")?;
                let stopy = l.stopy.unwrap_or(f64::NAN);
                backgrounds.push(l);
                let vp = self.vertical_pos;
                self.bump_vertical_pos(stopy - vp);
            } else if let Some(label) = k.end_label() {
                self.span_empty_block(msg.from.as_deref())?;
                let mut l = self.sequence_items.pop().context("block end without a start")?;
                self.draw.draw_loop(&mut l, label, &msg.id)?;
                let stopy = l.stopy.unwrap_or(f64::NAN);
                let vp = self.vertical_pos;
                self.bump_vertical_pos(stopy - vp);
            } else if k == L::Autonumber {
                let (start, step, visible) = msg.autonumber.context("autonumber settings")?;
                let truthy = |v: Option<f64>| v.filter(|v| *v != 0.0 && !v.is_nan());
                sequence_index = truthy(start).unwrap_or(sequence_index);
                sequence_step = truthy(step).unwrap_or(sequence_step);
                self.sequence_numbers = visible;
            } else if let Some(mut m) = msg.msg_model.take() {
                m.starty = self.vertical_pos;
                m.sequence_index = sequence_index;
                m.sequence_visible = self.sequence_numbers;
                let y = self.bound_message(&mut m)?;
                self.adjust_created_destroyed(&msg, &mut m, y, index)?;
                m.id = msg.id;
                m.from = msg.from.unwrap_or_default();
                m.to = msg.to.unwrap_or_default();
                to_draw.push((m, y));
                sequence_index = round((sequence_index + sequence_step) * 100.0) / 100.0;
            } else {
                bail!("sequence message type Some({}) is not implemented", k as i64);
            }
        }
        Ok((to_draw, backgrounds))
    }

    /// A block without content has no bounds of its own: an empty ZenUML
    /// fragment spans its `anchor`'s participant box, an empty Mermaid block
    /// or `rect` the participants (Mermaid 13; 12.4.1 drew no frame and
    /// zonks failed), tall enough for `drawLoop`'s label box.
    fn span_empty_block(&mut self, anchor: Option<&str>) -> Result<()> {
        let c = self.draw.conf;
        let Some(starty) = self.sequence_items.last().filter(|l| l.startx.is_none()).map(|l| l.starty) else {
            return Ok(());
        };
        let (left, right) = self.empty_block_span(anchor)?;
        let vp = self.vertical_pos;
        let bottom = get_max(&[vp, starty + c.label_box_height + 15.0 - c.box_margin]);
        self.insert(left, vp, right, bottom);
        Ok(())
    }

    /// The x span of a block without content: its ZenUML `anchor`'s
    /// participant box, else every participant's (without any, from 0
    /// to [`Self::bare_block_width`]).
    pub(super) fn empty_block_span(&self, anchor: Option<&str>) -> Result<(f64, f64)> {
        Ok(match anchor {
            Some(anchor) => {
                let a = self.actor_req(Some(anchor))?;
                (a.x, a.x + a.width)
            }
            None => self
                .actors
                .iter()
                .map(|(_, a)| (a.x, a.x + a.width))
                .reduce(|(l, r), (x, e)| (l.min(x), r.max(e)))
                .unwrap_or((0.0, self.bare_width)),
        })
    }

    /// An `ACTIVE_END` message: ends the actor's activation and draws it.
    fn close_activation(&mut self, msg: &Msg, index_map: &HashMap<String, usize>) -> Result<()> {
        let vp = self.vertical_pos;
        let mut act = self.end_activation(msg)?;
        let mut vertical = vp;
        let starty = act.starty.unwrap_or(f64::NAN);
        let starty = if starty + 18.0 > vertical {
            vertical += 12.0;
            vp - 6.0
        } else {
            starty
        };
        act.starty = Some(starty);
        let count = self.actor_activations(msg.from.as_deref()).len();
        let i = msg.from.as_ref().and_then(|f| index_map.get(f)).copied().unwrap_or(0);
        self.draw.draw_activation(
            act.anchored.context("activation group")?,
            act.startx,
            starty,
            act.stopx,
            vertical,
            count,
            i,
        )?;
        self.insert(act.startx, vertical - 10.0, act.stopx, vertical);
        Ok(())
    }

    /// The `rect` blocks' backgrounds, drawn after the messages.
    fn draw_backgrounds(&mut self, backgrounds: &[LoopModel]) -> Result<()> {
        for l in backgrounds {
            ensure!(
                l.startx.is_some() && l.stopx.is_some() && l.stopy.is_some(),
                "sequence rect blocks without content are not implemented"
            );
            let root = self.draw.root();
            self.draw.draw_background_rect(
                root,
                l.startx.unwrap_or(f64::NAN),
                l.starty,
                l.stopx.unwrap_or(f64::NAN),
                l.stopy.unwrap_or(f64::NAN),
                l.fill.clone(),
                None,
            );
        }
        Ok(())
    }

    /// `fixLifeLineHeights(diagram, actors, actorKeys, conf)`; returns the
    /// lifelines it leaves at Mermaid's fixed `y2="2000"` (unmirrored actors
    /// that are not destroyed), which [`Self::configure_size`] ends at the
    /// viewBox bottom.
    fn fix_life_line_heights(&mut self, c: &Conf, keys: &[String]) -> Result<Vec<crate::output::dom::NodeId>> {
        let mut open = vec![];
        for key in keys {
            let a = self.actor_req(Some(key))?.clone();
            let Some(cnt) = a.actor_cnt else { continue };
            let Some(&node) = self.draw.lifelines.get(&cnt) else {
                continue;
            };
            let stopy = a.stopy.filter(|v| *v != 0.0 && !v.is_nan());
            if !c.mirror_actors
                && let Some(s) = stopy
            {
                self.draw.dom.attr_num(node, "y2", s + a.height / 2.0);
            } else if c.mirror_actors {
                self.draw.dom.attr_num(node, "y2", a.stopy.unwrap_or(f64::NAN));
            } else {
                open.push(node);
            }
        }
        Ok(open)
    }

    /// The participant boxes (`drawBox` for each model box).
    fn draw_boxes(&mut self, c: &Conf) -> Result<()> {
        for b in self.model_boxes.clone() {
            let bx = self.boxes[b].clone();
            let height = self.vertical_pos - bx.y;
            self.insert(bx.x, bx.y, bx.x + bx.width, height);
            let pad = c.box_margin * 2.0;
            let startx = bx.x - pad;
            let starty = bx.y - pad * 0.25;
            let stopx = startx + bx.width + 2.0 * pad;
            let stopy = starty + height + pad * 0.75;
            self.draw.draw_box(
                startx,
                starty,
                stopx,
                stopy,
                &bx.fill,
                bx.name.as_deref(),
                bx.x,
                bx.y,
                bx.width,
                bx.text_max_height,
            )?;
        }
        Ok(())
    }

    /// `drawActorsPopup`: the popups' maximal height and right edge.
    fn draw_actors_popup(&mut self, keys: &[String]) -> Result<(f64, f64)> {
        let (mut max_height, mut max_width) = (0.0_f64, 0.0_f64);
        for key in keys {
            let a = self.actor_req(Some(key))?.clone();
            let (h, w) = self.draw.draw_popup(&a, self.required_popup_width(&a)?)?;
            if h > max_height {
                max_height = h;
            }
            if w + a.x > max_width {
                max_width = w + a.x;
            }
        }
        Ok((max_height, max_width))
    }

    /// The title, `configureSvgSize` and the `viewBox` from the bounds.
    fn configure_size(&mut self, c: &Conf, max_height: f64, max_width: f64, open_lifelines: &[crate::output::dom::NodeId]) -> Result<()> {
        let startx = self.data.startx.unwrap_or(0.0);
        // The `viewBox` starts above 0, so the height counts from there:
        // without participants the first bounds are a block's content, far
        // below its frame's top.
        let starty = self.data.starty.unwrap_or(0.0).min(0.0);
        let stopx = self.data.stopx.unwrap_or(0.0);
        let stopy = self.data.stopy.unwrap_or(0.0);
        let mut box_height = stopy - starty;
        if box_height < max_height {
            box_height = max_height;
        }
        let mut height = box_height + 2.0 * c.diagram_margin_y;
        if c.mirror_actors {
            height = height - c.box_margin + c.bottom_margin_adj;
        }
        let mut box_width = stopx - startx;
        if box_width < max_width {
            box_width = max_width;
        }
        let width = box_width + 2.0 * c.diagram_margin_x;
        let root = self.draw.root();
        if !self.title.is_empty() {
            let x = (stopx - startx) / 2.0 - 2.0 * c.diagram_margin_x;
            // A title with breaks or markup is laid out as a label.
            let laid_out = self.draw.is_rich(&self.title) || crate::text::measure::split_line_breaks(&self.title).len() > 1;
            if laid_out {
                let label = self.draw.laid_out(&self.title, &c.title_font)?;
                // The first baseline at the text's `y`.
                let top = -25.0 - label.lines.first().map_or(0.0, |l| l.baseline);
                self.draw.draw_rich(root, &label, x, top, crate::output::svg_text::Align::Start, "")?;
            } else {
                let t = self.draw.dom.append(root, "text");
                let title = crate::diagrams::label::characters(&self.title);
                self.draw.dom.text(t, &title);
                self.draw.dom.attr_num(t, "x", x);
                self.draw.dom.attr(t, "y", "-25");
            }
        }
        // `configureSvgSize(diagram, height, width, useMaxWidth)`.
        if c.use_max_width {
            self.draw.dom.attr(root, "width", "100%");
            self.draw.dom.attr(root, "style", format!("max-width: {}px;", num(width)));
        } else {
            self.draw.dom.attr_num(root, "height", height);
            self.draw.dom.attr_num(root, "width", width);
        }
        let extra_title = if self.title.is_empty() { 0.0 } else { 40.0 };
        let extra_actors = if self.actors.is_empty() { 0.0 } else { 30.0 };
        // Mermaid's unended lifelines run to y = 2000, far below the
        // viewBox; they end at its bottom instead (the same visible line).
        let bottom = height + extra_actors - c.diagram_margin_y;
        for &line in open_lifelines {
            self.draw.dom.attr_num(line, "y2", bottom);
        }
        self.draw.dom.attr(
            root,
            "viewBox",
            format!(
                "{} -{} {} {}",
                num(startx - c.diagram_margin_x),
                num(c.diagram_margin_y + extra_title),
                num(width),
                num(height + extra_title + extra_actors)
            ),
        );
        Ok(())
    }
}

/// A `rect` block's fill: its message, else the theme's rect background.
fn rect_fill(c: &Conf, msg: &Msg) -> String {
    if msg.message.is_empty() {
        let tv = &c.theme_variables;
        let pick = |k: &str| tv.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty());
        pick("rectBkgColor")
            .or_else(|| pick("actorBkg"))
            .unwrap_or("rgba(128, 128, 128, 0.5)")
            .to_owned()
    } else {
        msg.message.clone()
    }
}

//! The actor, note, message and loop models computed before drawing.
use super::{Activation, Font, L, LINE_TYPES, LoopWidth, Msg, MsgModel, NoteModel, Renderer, get_max, get_min, js_key_order};
use crate::diagrams::sequence::conf::FontConf;
use crate::diagrams::sequence::db::Placement;
use crate::diagrams::sequence::svg_draw::{RActor, actor_stack_height};
use anyhow::{Context, Result};
use std::borrow::Cow;
use std::collections::HashMap;

impl Renderer<'_> {
    pub(super) fn font_dims(&self, text: &str, which: Font) -> Result<(f64, f64, f64)> {
        self.draw.label_dims(text, self.font(which))
    }

    pub(super) fn font(&self, which: Font) -> &FontConf {
        match which {
            Font::Actor => &self.draw.conf.actor_font,
            Font::Note => &self.draw.conf.note_font,
            Font::Message => &self.draw.conf.message_font,
        }
    }

    pub(super) fn wrap(&self, text: &str, width: f64, which: Font) -> Result<String> {
        self.draw.wrap_label(text, width, self.font(which))
    }

    /// `getMaxMessageWidthPerActor(actors, messages)`.
    pub(super) fn max_message_width_per_actor(&self) -> Result<(Vec<String>, HashMap<String, f64>)> {
        let c = self.draw.conf;
        let mut order: Vec<String> = vec![];
        let mut widths: HashMap<String, f64> = HashMap::new();
        let mut set = |key: String, v: f64| {
            if !widths.contains_key(&key) {
                order.push(key.clone());
            }
            let old = widths.get(&key).copied().unwrap_or(0.0);
            widths.insert(key, get_max(&[old, v]));
        };
        for msg in &self.messages {
            let (Some(to), Some(_from)) = (
                msg.to.as_deref().and_then(|k| self.actor(k)),
                msg.from.as_deref().and_then(|k| self.actor(k)),
            ) else {
                continue;
            };
            if msg.placement == Some(Placement::LeftOf as i64) && to.prev_actor.is_none() {
                continue;
            }
            if msg.placement == Some(Placement::RightOf as i64) && to.next_actor.is_none() {
                continue;
            }
            let is_note = msg.placement.is_some();
            let font = if is_note { Font::Note } else { Font::Message };
            let wrapped = if msg.wrap {
                Cow::Owned(self.wrap(&msg.message, c.width - 2.0 * c.wrap_padding, font)?)
            } else {
                Cow::Borrowed(msg.message.as_str())
            };
            let width = self.font_dims(&wrapped, font)?.0 + 2.0 * c.wrap_padding;
            let from = msg.from.clone().unwrap_or_default();
            let undefined = || "undefined".to_owned();
            if !is_note && msg.from == to.next_actor {
                set(msg.to.clone().unwrap_or_default(), width);
            } else if !is_note && msg.from == to.prev_actor {
                set(from, width);
            } else if !is_note && msg.from == msg.to {
                set(from.clone(), width / 2.0);
                set(msg.to.clone().unwrap_or_default(), width / 2.0);
            } else if msg.placement == Some(Placement::RightOf as i64) {
                set(from, width);
            } else if msg.placement == Some(Placement::LeftOf as i64) {
                set(to.prev_actor.clone().unwrap_or_else(undefined), width);
            } else if msg.placement == Some(Placement::Over as i64) {
                if let Some(prev) = &to.prev_actor {
                    set(prev.clone(), width / 2.0);
                }
                if to.next_actor.is_some() {
                    set(from, width / 2.0);
                }
            }
        }
        Ok((order, widths))
    }

    /// `getRequiredPopupWidth(actor)`: the widest link label with padding.
    pub(super) fn required_popup_width(&self, a: &RActor) -> Result<f64> {
        let c = self.draw.conf;
        let mut required = 0.0;
        for (key, _) in &a.links.0 {
            let width = self.font_dims(key, Font::Actor)?.0 + 2.0 * c.wrap_padding + 2.0 * c.box_margin;
            if required < width {
                required = width;
            }
        }
        Ok(required)
    }

    /// `calculateActorMargins(actors, actorToMessageWidth, boxes)`.
    pub(super) fn calculate_actor_margins(&mut self, order: &[String], widths: &HashMap<String, f64>) -> Result<f64> {
        let c = self.draw.conf;
        let mut max_height = 0.0_f64;
        for i in 0..self.actors.len() {
            let mut a = self.actors[i].1.clone();
            if a.wrap {
                a.description = self.wrap(&a.description, c.width - 2.0 * c.wrap_padding, Font::Actor)?;
            }
            let (w, h, _) = self.font_dims(&a.description, Font::Actor)?;
            a.width = if a.wrap {
                c.width
            } else {
                get_max(&[c.width, w + 2.0 * c.wrap_padding])
            };
            a.actor_text_height = Some(h);
            a.height = get_max(&[actor_stack_height(h), self.actor_height]);
            max_height = get_max(&[max_height, a.height]);
            self.actors[i].1 = a;
        }
        for key in js_key_order(order) {
            let Some(idx) = self.actor_idx(&key) else {
                continue;
            };
            let a = &self.actors[idx].1;
            let message_width = widths[&key];
            let next = a.next_actor.as_deref().and_then(|n| self.actor(n));
            let margin = match next {
                None => get_max(&[message_width + c.actor_margin - a.width / 2.0, c.actor_margin]),
                Some(next) => get_max(&[message_width + c.actor_margin - a.width / 2.0 - next.width / 2.0, c.actor_margin]),
            };
            self.actors[idx].1.margin = Some(margin);
        }
        let mut max_box_height = 0.0_f64;
        for b in 0..self.boxes.len() {
            let mut total = 0.0;
            for k in &self.boxes[b].actor_keys {
                let a = self.actor_req(Some(k))?;
                total += a.width + a.margin.filter(|m| *m != 0.0 && !m.is_nan()).unwrap_or(0.0);
            }
            total += c.box_margin * 8.0;
            total -= 2.0 * c.box_text_margin;
            if self.boxes[b].wrap {
                let name = self.boxes[b].name.clone().unwrap_or_default();
                let wrapped = self.wrap(&name, total - 2.0 * c.wrap_padding, Font::Message)?;
                self.boxes[b].name = Some(wrapped);
            }
            let name = self.boxes[b].name.clone();
            let (w, h, _) = match &name {
                // Box names draw as their raw text or by the label path.
                Some(n) => self.draw.text_dims(n, self.font(Font::Message))?,
                None => (0.0, 0.0, 0.0),
            };
            max_box_height = get_max(&[h, max_box_height]);
            let min_width = get_max(&[total, w + 2.0 * c.wrap_padding]);
            let mut margin = c.box_text_margin;
            if total < min_width {
                margin += (min_width - total) / 2.0;
            }
            self.boxes[b].margin = margin;
        }
        for b in &mut self.boxes {
            b.text_max_height = max_box_height;
        }
        Ok(get_max(&[max_height, self.actor_height]))
    }

    /// `addActorRenderingData(diagram, actors, createdActors, actorKeys,
    /// verticalPos, messages, isFooter)`.
    pub(super) fn add_actor_rendering_data(&mut self, keys: &[String], vertical_pos: f64) -> Result<()> {
        let c = self.draw.conf;
        let (mut prev_width, mut prev_margin) = (0.0_f64, 0.0_f64);
        let mut prev_box: Option<usize> = None;
        let mut max_height = 0.0_f64;
        for key in keys {
            let idx = self.actor_idx(key).context("actor key")?;
            let bx = self.actors[idx].1.seq_box;
            if let Some(p) = prev_box
                && Some(p) != bx
            {
                self.model_boxes.push(p);
                prev_margin += c.box_margin + self.boxes[p].margin;
            }
            if let Some(b) = bx
                && Some(b) != prev_box
            {
                self.boxes[b].x = prev_width + prev_margin;
                self.boxes[b].y = vertical_pos;
                prev_margin += self.boxes[b].margin;
            }
            let created = {
                let name = self.actors[idx].1.name.clone();
                self.created_at(Some(&name))
            };
            let starty = self.vertical_pos;
            let a = &mut self.actors[idx].1;
            let or = |v: f64, d: f64| if v == 0.0 || v.is_nan() { d } else { v };
            a.width = get_max(&[or(a.width, c.width), c.width]);
            a.height = get_max(&[or(a.height, self.actor_height), self.actor_height]);
            a.margin = Some(or(a.margin.unwrap_or(f64::NAN), c.actor_margin));
            max_height = get_max(&[max_height, a.height]);
            if created.is_some_and(|v| v != 0) {
                prev_margin += a.width / 2.0;
            }
            a.x = prev_width + prev_margin;
            a.starty = starty;
            let (x, w, h) = (a.x, a.width, a.height);
            let margin = a.margin.unwrap_or(c.actor_margin);
            self.insert(x, vertical_pos, x + w, h);
            prev_width += w + prev_margin;
            if let Some(b) = bx {
                self.boxes[b].width = prev_width + self.boxes[b].margin - self.boxes[b].x;
            }
            prev_margin = margin;
            prev_box = bx;
        }
        if let Some(p) = prev_box {
            self.model_boxes.push(p);
        }
        self.bump_vertical_pos(max_height);
        Ok(())
    }

    /// `buildNoteModel(msg, actors)`.
    fn build_note_model(&self, msg: &mut Msg) -> Result<NoteModel> {
        let c = self.draw.conf;
        let from = self.actor_req(msg.from.as_deref())?;
        let to = self.actor_req(msg.to.as_deref())?;
        let (startx, stopx) = (from.x, to.x);
        let wrap = msg.wrap && !msg.message.is_empty();
        let measured = if wrap {
            Cow::Owned(self.wrap(&msg.message, c.width, Font::Note)?)
        } else {
            Cow::Borrowed(msg.message.as_str())
        };
        let mut dims = self.font_dims(&measured, Font::Note)?;
        let mut m = NoteModel {
            width: if wrap {
                c.width
            } else {
                get_max(&[c.width, dims.0 + 2.0 * c.note_margin])
            },
            startx: from.x,
            ..NoteModel::default()
        };
        if msg.placement == Some(Placement::RightOf as i64) {
            m.width = if wrap {
                get_max(&[c.width, dims.0])
            } else {
                get_max(&[from.width / 2.0 + to.width / 2.0, dims.0 + 2.0 * c.note_margin])
            };
            m.startx = startx + (from.width + c.actor_margin) / 2.0;
        } else if msg.placement == Some(Placement::LeftOf as i64) {
            m.width = if wrap {
                get_max(&[c.width, dims.0 + 2.0 * c.note_margin])
            } else {
                get_max(&[from.width / 2.0 + to.width / 2.0, dims.0 + 2.0 * c.note_margin])
            };
            m.startx = startx - m.width + (from.width - c.actor_margin) / 2.0;
        } else if msg.to == msg.from {
            let text = if wrap {
                Cow::Owned(self.wrap(&msg.message, get_max(&[c.width, from.width]), Font::Note)?)
            } else {
                Cow::Borrowed(msg.message.as_str())
            };
            dims = self.font_dims(&text, Font::Note)?;
            m.width = if wrap {
                get_max(&[c.width, from.width])
            } else {
                get_max(&[from.width, c.width, dims.0 + 2.0 * c.note_margin])
            };
            m.startx = startx + (from.width - m.width) / 2.0;
        } else {
            let span = (startx + from.width / 2.0 - (stopx + to.width / 2.0)).abs() + c.actor_margin;
            let span_startx = if startx < stopx {
                startx + from.width / 2.0 - c.actor_margin / 2.0
            } else {
                stopx + to.width / 2.0 - c.actor_margin / 2.0
            };
            // Mermaid keeps the span and lets wider text overflow; the note
            // grows about the span's centre instead.
            m.width = if wrap { span } else { get_max(&[span, dims.0 + 2.0 * c.note_margin]) };
            m.startx = span_startx - (m.width - span) / 2.0;
        }
        m.message = if wrap {
            self.wrap(&msg.message, m.width - 2.0 * c.wrap_padding, Font::Note)?
        } else {
            std::mem::take(&mut msg.message)
        };
        Ok(m)
    }

    /// `buildMessageModel(msg, actors)` (`None` for non-line types).
    fn build_message_model(&self, msg: &mut Msg) -> Result<Option<MsgModel>> {
        if !LINE_TYPES.contains(&msg.kind) {
            return Ok(None);
        }
        let c = self.draw.conf;
        let (from_left, from_right) = self.activation_bounds(msg.from.as_deref())?;
        let (to_left, to_right) = self.activation_bounds(msg.to.as_deref())?;
        let right = from_left <= to_left;
        let mut startx = if right { from_right } else { from_left };
        let mut stopx = if right { to_left } else { to_right };
        let bidirectional = msg.kind.is_bidirectional();
        let offset = 3.0;
        if msg.kind != L::SolidOpen {
            stopx += if right { -offset } else { offset };
        }
        if bidirectional {
            startx += if right { offset } else { -offset };
        }
        // `calculateCentralConnectionOffset`.
        let mut offset = 0.0;
        let reverse_or_dual = msg.central == L::CentralConnectionReverse as i64 || msg.central == L::CentralConnectionDual as i64;
        if reverse_or_dual {
            offset += 4.0;
        }
        if reverse_or_dual && bidirectional {
            offset += if right { 0.0 } else { -6.0 };
        }
        startx += offset;
        let to_activation = (to_left - to_right).abs() > 2.0;
        let adjust = |v: f64| if right { -v } else { v };
        if msg.from == msg.to {
            stopx = startx;
        } else {
            if msg.activate && !to_activation {
                stopx += adjust(c.activation_width / 2.0 - 1.0);
            }
            if !matches!(
                msg.kind,
                L::SolidOpen
                    | L::DottedOpen
                    | L::StickTop
                    | L::StickBottom
                    | L::StickTopDotted
                    | L::StickBottomDotted
                    | L::SolidArrowTopReverseDotted
                    | L::SolidArrowBottomReverseDotted
                    | L::StickArrowTopReverse
                    | L::StickArrowBottomReverse
                    | L::StickArrowTopReverseDotted
                    | L::StickArrowBottomReverseDotted
                    | L::SolidArrowTopReverse
                    | L::SolidArrowBottomReverse
            ) {
                stopx += adjust(3.0);
            }
            if matches!(
                msg.kind,
                L::BidirectionalSolid
                    | L::BidirectionalDotted
                    | L::SolidArrowTopReverseDotted
                    | L::SolidArrowBottomReverseDotted
                    | L::SolidArrowTopReverse
                    | L::SolidArrowBottomReverse
            ) {
                startx -= adjust(3.0);
            }
        }
        let all = [from_left, from_right, to_left, to_right];
        let bounded = (startx - stopx).abs();
        if msg.wrap && !msg.message.is_empty() {
            msg.message = self.wrap(&msg.message, get_max(&[bounded + 2.0 * c.wrap_padding, c.width]), Font::Message)?;
        }
        let dims = self.font_dims(&msg.message, Font::Message)?;
        Ok(Some(MsgModel {
            width: get_max(&[
                if msg.wrap { 0.0 } else { dims.0 + 2.0 * c.wrap_padding },
                bounded + 2.0 * c.wrap_padding,
                c.width,
            ]),
            startx,
            stopx,
            message: std::mem::take(&mut msg.message),
            central: msg.central,
            kind: msg.kind,
            from_bounds: zonks_num::math::min_of(all.iter().copied()),
            to_bounds: zonks_num::math::max_of(all.iter().copied()),
            height: 0.0,
            starty: 0.0,
            stopy: 0.0,
            sequence_index: 0.0,
            sequence_visible: false,
            id: String::new(),
            from: String::new(),
            to: String::new(),
        }))
    }

    /// The width of the blocks of a diagram without participants: a block's
    /// label tab and the widest word of its titles beside it, so a title
    /// breaks between its words, as in Mermaid 13.
    fn bare_block_width(&self, messages: &[Msg]) -> Result<f64> {
        let c = self.draw.conf;
        let mut width = c.label_box_width;
        // The open blocks' label tabs (a `rect` has none).
        let mut tabs: Vec<f64> = vec![];
        for msg in messages {
            if let Some(label) = msg.kind.start_label() {
                tabs.push(self.draw.label_box_width(label)?);
            } else if msg.kind.end_label().is_some() {
                tabs.pop();
            }
            if !(msg.kind.starts_titled_loop() || msg.kind.starts_section()) || msg.message.is_empty() {
                continue;
            }
            let title = format!("[{}]", msg.message);
            let mut widest = 0.0;
            for word in title.split(crate::parse::js_space) {
                widest = get_max(&[widest, self.font_dims(word, Font::Message)?.0]);
            }
            let tab = tabs.last().copied().unwrap_or(c.label_box_width);
            width = get_max(&[width, tab + 2.0 * c.wrap_padding + widest]);
        }
        Ok(width)
    }

    /// `calculateLoopBounds(messages, actors)`.
    pub(super) fn calculate_loop_bounds(&mut self, messages: &mut [Msg]) -> Result<HashMap<String, LoopWidth>> {
        let c = self.draw.conf;
        if self.actors.is_empty() {
            self.bare_width = self.bare_block_width(messages)?;
        }
        let mut entries: Vec<LoopWidth> = vec![];
        let mut loops: HashMap<String, usize> = HashMap::new();
        let mut stack: Vec<(String, usize)> = vec![];
        for msg in messages {
            let kind = msg.kind;
            let id = &msg.id;
            if kind.starts_titled_loop() {
                let label = kind.start_label().context("a block start without its label")?;
                entries.push(LoopWidth {
                    from: 9007199254740991.0,
                    to: -9007199254740991.0,
                    width: 0.0,
                    tab: self.draw.label_box_width(label)?,
                });
                stack.push((id.clone(), entries.len() - 1));
            } else if kind.starts_section() {
                if !msg.message.is_empty() {
                    let current = stack.last().context("section outside a block")?;
                    loops.insert(current.0.clone(), current.1);
                    loops.insert(id.clone(), current.1);
                }
            } else if kind.end_label().is_some() {
                // An empty block spans its anchor's participant box or the
                // participants (see `layout_messages`).
                if stack.last().is_some_and(|(_, e)| entries[*e].from > entries[*e].to) {
                    let (from, to) = self.empty_block_span(msg.from.as_deref())?;
                    for (_, e) in &stack {
                        let cur = &mut entries[*e];
                        cur.from = get_min(&[cur.from, from]);
                        cur.to = get_max(&[cur.to, to]);
                        cur.width = get_max(&[cur.width, (cur.from - cur.to).abs()]) - cur.tab;
                    }
                }
                let current = stack.pop().context("block end without a start")?;
                loops.insert(current.0, current.1);
            } else if kind == L::ActiveStart {
                let from = msg.from.clone();
                let a = self.actor_req(from.as_deref())?;
                let stacked = self.actor_activations(from.as_deref()).len();
                let x = a.x + a.width / 2.0 + ((stacked as f64 - 1.0) * c.activation_width) / 2.0;
                self.activations.push(Activation {
                    startx: x,
                    starty: None,
                    stopx: x + c.activation_width,
                    stopy: None,
                    actor: from,
                    anchored: None,
                });
            } else if kind == L::ActiveEnd {
                let from = msg.from.clone();
                // `lastIndexOf` of -1 splices the last activation.
                match self.activations.iter().rposition(|a| a.actor == from) {
                    Some(idx) => {
                        self.activations.remove(idx);
                    }
                    None => {
                        self.activations.pop();
                    }
                }
            }
            self.model_and_widen_loops(msg, &stack, &mut entries)?;
        }
        self.activations.clear();
        Ok(loops.into_iter().map(|(k, e)| (k, entries[e].clone())).collect())
    }

    /// Builds the message's note or message model and widens the open
    /// loops (`stack`) of `calculateLoopBounds` by it.
    fn model_and_widen_loops(&self, msg: &mut Msg, stack: &[(String, usize)], entries: &mut [LoopWidth]) -> Result<()> {
        if msg.placement.is_some() {
            let note = self.build_note_model(msg)?;
            for (_, e) in stack {
                let cur = &mut entries[*e];
                cur.from = get_min(&[cur.from, note.startx]);
                cur.to = get_max(&[cur.to, note.startx + note.width]);
                cur.width = get_max(&[cur.width, (cur.from - cur.to).abs()]) - cur.tab;
            }
            msg.note_model = Some(note);
        } else {
            msg.msg_model = self.build_message_model(msg)?;
            if let Some(m) = &msg.msg_model {
                let truthy = crate::config::js::number_truthy;
                if truthy(m.startx) && truthy(m.stopx) && !stack.is_empty() {
                    for (_, e) in stack {
                        let cur = &mut entries[*e];
                        if m.startx == m.stopx {
                            let from = self.actor_req(msg.from.as_deref())?;
                            let to = self.actor_req(msg.to.as_deref())?;
                            cur.from = get_min(&[from.x - m.width / 2.0, from.x - from.width / 2.0, cur.from]);
                            cur.to = get_max(&[to.x + m.width / 2.0, to.x + from.width / 2.0, cur.to]);
                            cur.width = get_max(&[cur.width, (cur.to - cur.from).abs()]) - cur.tab;
                        } else {
                            cur.from = get_min(&[m.startx, cur.from]);
                            cur.to = get_max(&[m.stopx, cur.to]);
                            cur.width = get_max(&[cur.width, m.width]) - cur.tab;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

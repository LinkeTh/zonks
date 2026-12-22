//! Drawing notes, messages and actors into the bounds model.
use super::{CENTRAL, Font, L, LoopWidth, Msg, MsgModel, NoteModel, REVERSE, Renderer, get_max, round};
use crate::diagrams::sequence::svg_draw::paint::{El, MarkerKind, Placement, Tag, class, line_ends};
use crate::diagrams::sequence::svg_draw::{ACTOR_TYPE_WIDTH, RActor, Rect, TextData};
use crate::output::dom::{Dom, NodeId, num};
use crate::text::measure::split_line_breaks;
use anyhow::{Context, Result};
use std::collections::HashMap;

impl Renderer<'_> {
    /// `drawNote(elem, noteModel, id)`.
    pub(super) fn draw_note(&mut self, m: &mut NoteModel, id: &str) -> Result<()> {
        let c = self.draw.conf;
        self.bump_vertical_pos(c.box_margin);
        m.height = c.box_margin;
        m.starty = self.vertical_pos;
        let mut rect = Rect::note();
        rect.x = m.startx;
        rect.y = m.starty;
        rect.width = if m.width == 0.0 || m.width.is_nan() { c.width } else { m.width };
        rect.class = Some("note".into());
        let root = self.draw.root();
        let g = self.draw.dom.append(root, "g");
        self.draw.dom.attr(g, "data-et", "note");
        self.draw.dom.attr(g, "data-id", format!("i{id}"));
        let rect_elem = self.draw.draw_rect(g, &rect);
        self.draw.paint(rect_elem, El::new(Tag::Rect, class::NOTE).looked().in_g(true));
        let mut t = TextData {
            x: m.startx,
            y: m.starty,
            width: Some(rect.width),
            height: Some(100.0),
            dy: Some("1em".into()),
            text: std::mem::take(&mut m.message),
            class: Some("noteText".into()),
            font: Some(&c.note_font),
            anchor: Some(c.note_align.as_str().into()),
            text_margin: c.note_margin,
            valign: Some("center".into()),
            tspan: true,
            ..TextData::default()
        };
        let text_height = if let Some(label) = self.draw.math(&t.text)? {
            // `drawKatex`: centred in the note grown to the formula, its
            // whole-pixel height the text's.
            let x = (rect.x + rect.width / 2.0 - label.width / 2.0).round();
            self.draw.draw_math(g, &label, x, (m.starty + c.note_margin).round())?;
            label.height.round()
        } else {
            let elems = self.draw.draw_text(g, &mut t)?;
            round(elems.iter().map(|(_, h)| *h).sum())
        };
        self.draw.dom.attr_num(rect_elem, "height", text_height + 2.0 * c.note_margin);
        m.height += text_height + 2.0 * c.note_margin;
        self.bump_vertical_pos(text_height + 2.0 * c.note_margin);
        m.stopy = m.starty + text_height + 2.0 * c.note_margin;
        m.stopx = m.startx + rect.width;
        self.insert(m.startx, m.starty, m.stopx, m.stopy);
        Ok(())
    }

    /// `boundMessage(diagram, msgModel)`: the line's y.
    pub(super) fn bound_message(&mut self, m: &mut MsgModel) -> Result<f64> {
        let c = self.draw.conf;
        self.bump_vertical_pos(10.0);
        let lines = split_line_breaks(&m.message).len() as f64;
        let (text_width, text_height, _) = self.font_dims(&m.message, Font::Message)?;
        // KaTeX messages take no line of text height.
        if self.draw.math(&m.message)?.is_none() {
            let line_height = text_height / lines;
            m.height += line_height;
            self.bump_vertical_pos(line_height);
        }
        let mut total = text_height - 10.0;
        let line_start_y;
        if m.startx == m.stopx {
            let mut y = self.vertical_pos + total;
            if !c.right_angles {
                total += c.box_margin;
                y = self.vertical_pos + total;
            }
            line_start_y = y;
            total += 30.0;
            let dx = get_max(&[text_width / 2.0, c.width / 2.0]);
            let vp = self.vertical_pos;
            self.insert(m.startx - dx, vp - 10.0 + total, m.stopx + dx, vp + 30.0 + total);
        } else {
            total += c.box_margin;
            line_start_y = self.vertical_pos + total;
            self.insert(m.startx, line_start_y - 10.0, m.stopx, line_start_y);
        }
        self.bump_vertical_pos(total);
        m.height += total;
        m.stopy = m.starty + m.height;
        self.insert(m.from_bounds, m.starty, m.to_bounds, m.stopy);
        Ok(line_start_y)
    }

    /// `adjustCreatedDestroyedData(msg, msgModel, lineStartY, index, …)`.
    pub(super) fn adjust_created_destroyed(&mut self, msg: &Msg, m: &mut MsgModel, line_start_y: f64, index: usize) -> Result<()> {
        let c = self.draw.conf;
        let icon = |a: &RActor| matches!(a.kind.as_str(), "actor" | "control" | "entity" | "database");
        let receiver = |r: &mut Self, a: &RActor, adj: f64, m: &mut MsgModel| -> Result<()> {
            let from_x = r.actor_req(msg.from.as_deref())?.x;
            if a.x < from_x {
                r.insert(m.stopx - adj, m.starty, m.startx, m.stopy + a.height / 2.0 + c.note_margin);
                m.stopx += adj;
            } else {
                r.insert(m.startx, m.starty, m.stopx + adj, m.stopy + a.height / 2.0 + c.note_margin);
                m.stopx -= adj;
            }
            Ok(())
        };
        if self.created_at(msg.to.as_deref()) == Some(index) {
            let idx = self.actor_idx(msg.to.as_deref().unwrap_or("")).context("created actor")?;
            let a = self.actors[idx].1.clone();
            let adj = if icon(&a) { ACTOR_TYPE_WIDTH / 2.0 + 3.0 } else { a.width / 2.0 + 3.0 };
            receiver(self, &a, adj, m)?;
            self.actors[idx].1.starty = line_start_y - a.height / 2.0;
            self.bump_vertical_pos(a.height / 2.0);
        } else if self.destroyed_at(msg.from.as_deref()) == Some(index) {
            let idx = self.actor_idx(msg.from.as_deref().unwrap_or("")).context("destroyed actor")?;
            let a = self.actors[idx].1.clone();
            if c.mirror_actors {
                let adj = if icon(&a) { ACTOR_TYPE_WIDTH / 2.0 } else { a.width / 2.0 };
                let to_x = self.actor_req(msg.to.as_deref())?.x;
                if a.x < to_x {
                    self.insert(m.startx - adj, m.starty, m.stopx, m.stopy + a.height / 2.0 + c.note_margin);
                    m.startx += adj;
                } else {
                    self.insert(m.stopx, m.starty, m.startx + adj, m.stopy + a.height / 2.0 + c.note_margin);
                    m.startx -= adj;
                }
            }
            self.actors[idx].1.stopy = Some(line_start_y - a.height / 2.0);
            self.bump_vertical_pos(a.height / 2.0);
        } else if self.destroyed_at(msg.to.as_deref()) == Some(index) {
            let idx = self.actor_idx(msg.to.as_deref().unwrap_or("")).context("destroyed actor")?;
            let a = self.actors[idx].1.clone();
            if c.mirror_actors {
                let adj = if icon(&a) { ACTOR_TYPE_WIDTH / 2.0 + 3.0 } else { a.width / 2.0 + 3.0 };
                receiver(self, &a, adj, m)?;
            }
            self.actors[idx].1.stopy = Some(line_start_y - a.height / 2.0);
            self.bump_vertical_pos(a.height / 2.0);
        }
        Ok(())
    }

    /// `adjustLoopHeightForWrap(loopWidths, msg, preMargin, postMargin,
    /// addLoopFn)` (the loop function applied by the caller).
    pub(super) fn adjust_loop_height(&mut self, widths: &HashMap<String, LoopWidth>, msg: &mut Msg, pre: f64, post: f64) -> Result<f64> {
        let c = self.draw.conf;
        self.bump_vertical_pos(pre);
        let mut adjust = post;
        if !msg.id.is_empty()
            && !msg.message.is_empty()
            && let Some(w) = widths.get(&msg.id)
        {
            let width = w.width;
            msg.message = self.wrap(&format!("[{}]", msg.message), width - 2.0 * c.wrap_padding, Font::Message)?;
            msg.width = Some(width);
            msg.wrap = true;
            let (_, h, _) = self.font_dims(&msg.message, Font::Message)?;
            adjust = post + get_max(&[h, c.label_box_height]);
        }
        Ok(adjust)
    }

    /// `drawMessage(diagram, msgModel, lineStartY, diagObj, msg, id)`.
    pub(super) fn draw_message(&mut self, m: &mut MsgModel, line_start_y: f64) -> Result<()> {
        let c = self.draw.conf;
        let (text_width, _, _) = self.font_dims(&m.message, Font::Message)?;
        let mut t = TextData {
            x: m.startx.min(m.stopx),
            y: m.starty + 10.0,
            width: Some((m.stopx - m.startx).abs()),
            height: Some(100.0),
            class: Some("messageText".into()),
            dy: Some("1em".into()),
            text: std::mem::take(&mut m.message),
            font: Some(&c.message_font),
            anchor: Some(c.message_align.as_str().into()),
            valign: Some("center".into()),
            text_margin: c.wrap_padding,
            tspan: false,
            ..TextData::default()
        };
        let root = self.draw.root();
        if let Some(label) = self.draw.math(&t.text)? {
            // `drawKatex`: centred between the ends, its bottom on the line.
            let x = (m.startx.min(m.stopx) + (m.stopx - m.startx).abs() / 2.0 - label.width / 2.0).round();
            self.draw.draw_math(root, &label, x, (line_start_y - label.height).round())?;
        } else {
            self.draw.draw_text(root, &mut t)?;
        }
        let reverse = REVERSE.contains(&m.kind);
        let bidirectional = m.kind.is_bidirectional();
        let central = CENTRAL.contains(&m.central);
        let line = if m.startx == m.stopx {
            let autonumber = m.sequence_visible || c.show_sequence_numbers;
            let line_start_x = m.startx + if autonumber && (reverse || bidirectional) { 10.0 } else { 0.0 };
            self.self_message_path(m, line_start_x, line_start_y, text_width)
        } else {
            let d = &mut self.draw.dom;
            let line = d.append(root, "line");
            d.attr_num(line, "x1", m.startx);
            d.attr_num(line, "y1", line_start_y);
            d.attr_num(line, "x2", m.stopx);
            d.attr_num(line, "y2", line_start_y);
            line
        };
        if central {
            self.draw_central_connection(m, line_start_y)?;
        }
        let el = self.style_message_line(line, m)?;
        let number = (m.sequence_visible || c.show_sequence_numbers).then(|| self.draw_sequence_number(line, m, line_start_y));
        self.message_arrowheads(line, m);
        self.draw.paint(line, el);
        if let Some(number) = number {
            self.place_marker(number, MarkerKind::SequenceNumber, true, 0);
            self.draw.paint(number, El::new(Tag::Line, 0));
        }
        Ok(())
    }

    /// The message line's arrow heads, drawn in place after it in
    /// `drawMessage`'s order (its `marker-start`, then its `marker-end`).
    fn message_arrowheads(&mut self, line: NodeId, m: &MsgModel) {
        let mut placed: Vec<(bool, &str)> = vec![];
        for (attr, types, name) in MARKERS {
            if types.contains(&m.kind) {
                let start = attr == "marker-start";
                match placed.iter_mut().find(|(s, _)| *s == start) {
                    Some(at) => at.1 = name,
                    None => placed.push((start, name)),
                }
            }
        }
        for (nth, (start, name)) in placed.into_iter().enumerate() {
            let kind = MarkerKind::of(name).expect("a sequence marker");
            self.place_marker(line, kind, start, nth);
        }
    }

    /// The marker `kind` drawn at the start or end of the element `node`
    /// (a line or path of the root), as the `nth` copy after it.
    fn place_marker(&mut self, node: NodeId, kind: MarkerKind, start: bool, nth: usize) {
        let d = &mut self.draw.dom;
        let ends = match d.tag(node) {
            Some("path") => crate::output::paint::path_ends(d.get_attr(node, "d").unwrap_or_default()),
            _ => line_ends(d, node),
        };
        let Some([first, last]) = ends else { return };
        let end = if start { first } else { last };
        self.draw.theme.arrowhead(d, node, nth, kind, end, &Placement::default());
    }

    /// The path of a message to the sender itself: right angles or a curve.
    fn self_message_path(&mut self, m: &MsgModel, line_start_x: f64, line_start_y: f64, text_width: f64) -> NodeId {
        let c = self.draw.conf;
        let path = if c.right_angles {
            format!(
                "M  {},{} H {} V {} H {}",
                num(line_start_x),
                num(line_start_y),
                num(m.startx + get_max(&[c.width / 2.0, text_width / 2.0])),
                num(line_start_y + 25.0),
                num(m.startx)
            )
        } else {
            format!(
                "M {},{} C {},{} {},{} {},{}",
                num(line_start_x),
                num(line_start_y),
                num(line_start_x + 60.0),
                num(line_start_y - 10.0),
                num(m.startx + 60.0),
                num(line_start_y + 30.0),
                num(m.startx),
                num(line_start_y + 20.0)
            )
        };
        let root = self.draw.root();
        let d = &mut self.draw.dom;
        let line = d.append(root, "path");
        d.attr(line, "d", path);
        line
    }

    /// The message line's class, data attributes and stroke; its kind
    /// (painted once its arrowheads are drawn).
    fn style_message_line(&mut self, line: NodeId, m: &MsgModel) -> Result<El> {
        let d = &mut self.draw.dom;
        let tag = if d.tag(line) == Some("line") { Tag::Line } else { Tag::Other };
        let classes = if DOTTED.contains(&m.kind) {
            d.style(line, "stroke-dasharray", Some("3, 3"))?;
            d.attr(line, "class", "messageLine1");
            class::MESSAGE_LINE1
        } else {
            d.attr(line, "class", "messageLine0");
            class::MESSAGE_LINE0
        };
        d.attr(line, "data-et", "message");
        d.attr(line, "data-id", format!("i{}", m.id));
        d.attr(line, "data-from", m.from.as_str());
        d.attr(line, "data-to", m.to.as_str());
        d.attr(line, "stroke-width", "2");
        d.attr(line, "stroke", "none");
        d.style(line, "fill", Some("none"))?;
        Ok(El::new(tag, classes))
    }

    /// The autonumber circle and text of a message, shortening its line;
    /// the circle's line (its marker is drawn by the caller).
    fn draw_sequence_number(&mut self, line: NodeId, m: &MsgModel, line_start_y: f64) -> NodeId {
        const R: f64 = 6.0;
        let reverse = REVERSE.contains(&m.kind);
        let bidirectional = m.kind.is_bidirectional();
        let central = CENTRAL.contains(&m.central);
        let root = self.draw.root();
        let d = &mut self.draw.dom;
        let (startx, stopx) = (m.startx, m.stopx);
        let reverse_or_dual = m.central == L::CentralConnectionDual as i64 || m.central == L::CentralConnectionReverse as i64;
        if bidirectional {
            let mut x1 = startx;
            if startx < stopx {
                x1 = startx + R * 2.0;
            } else {
                x1 = x1 - R + if central { -5.0 } else { 0.0 };
                x1 += if reverse_or_dual { -7.5 } else { 0.0 };
            }
            d.attr_num(line, "x1", x1);
        } else if reverse {
            let mut x1 = startx;
            let mut x2;
            if stopx > startx {
                x2 = stopx - 2.0 * R;
            } else {
                x2 = stopx - R;
                x1 += if reverse_or_dual { -7.5 } else { 0.0 };
            }
            x2 += if central { 15.0 } else { 0.0 };
            d.attr_num(line, "x2", x2);
            d.attr_num(line, "x1", x1);
        } else {
            d.attr_num(line, "x1", startx + R);
        }
        let left_to_right = startx <= stopx;
        let x = if startx == stopx {
            m.from_bounds + 1.0
        } else if reverse {
            if left_to_right { m.to_bounds - 1.0 } else { m.from_bounds + 1.0 }
        } else if left_to_right {
            m.from_bounds + 1.0
        } else {
            m.to_bounds - 1.0
        };
        let index = num(m.sequence_index);
        let len = index.encode_utf16().count();
        let size = if len > 5 {
            "7px"
        } else if len > 3 {
            "9px"
        } else {
            "12px"
        };
        let n1 = d.append(root, "line");
        d.attr_num(n1, "x1", x);
        d.attr_num(n1, "y1", line_start_y);
        d.attr_num(n1, "x2", x);
        d.attr_num(n1, "y2", line_start_y);
        d.attr(n1, "stroke-width", "0");
        let n2 = d.append(root, "text");
        d.attr_num(n2, "x", x);
        d.attr_num(n2, "y", line_start_y + 4.0);
        d.attr(n2, "font-family", "sans-serif");
        d.attr(n2, "font-size", size);
        d.attr(n2, "text-anchor", "middle");
        d.attr(n2, "class", "sequenceNumber");
        self.draw.theme.write(d, n2, El::new(Tag::Text, class::SEQUENCE_NUMBER));
        d.text(n2, &index);
        n1
    }

    /// `drawCentralConnection(elem, msg, msgModel, …, lineStartY)`.
    fn draw_central_connection(&mut self, m: &MsgModel, line_start_y: f64) -> Result<()> {
        let from = self.actor_req(Some(&m.from))?;
        let to = self.actor_req(Some(&m.to))?;
        let autonumber = m.sequence_visible;
        let mut from_center = from.x + from.width / 2.0;
        let mut to_center = to.x + to.width / 2.0;
        let ltr = from_center <= to_center;
        let reverse = REVERSE.contains(&m.kind);
        let root = self.draw.root();
        let g = self.draw.dom.append(root, "g");
        let offset = |ltr: bool, reverse: bool| {
            let base = if ltr { 16.5 } else { -16.5 };
            if reverse { -base } else { base }
        };
        if autonumber {
            if m.central == L::CentralConnection as i64 {
                if reverse {
                    to_center += offset(ltr, true);
                }
            } else if m.central == L::CentralConnectionReverse as i64 {
                if !reverse {
                    from_center += offset(ltr, false);
                }
            } else if m.central == L::CentralConnectionDual as i64 {
                if reverse {
                    to_center += offset(ltr, true);
                } else {
                    from_center += offset(ltr, false);
                }
            }
        }
        let (d, theme) = (&mut self.draw.dom, &self.draw.theme);
        let circle = |d: &mut Dom, cx: f64| {
            let c = d.append(g, "circle");
            d.attr_num(c, "cx", cx);
            d.attr_num(c, "cy", line_start_y);
            d.attr(c, "r", "5");
            d.attr(c, "width", "10");
            d.attr(c, "height", "10");
            theme.write(d, c, El::new(Tag::Circle, 0));
        };
        if m.central == L::CentralConnection as i64 {
            circle(d, to_center);
        } else if m.central == L::CentralConnectionReverse as i64 {
            circle(d, from_center);
        } else if m.central == L::CentralConnectionDual as i64 {
            circle(d, from_center);
            circle(d, to_center);
        }
        Ok(())
    }

    /// `drawActors(diagram, actors, actorKeys, isFooter, …)`.
    pub(super) fn draw_actors(&mut self, keys: &[String], footer: bool, index_map: &HashMap<String, usize>) -> Result<()> {
        let c = self.draw.conf;
        if !footer {
            for key in keys {
                let idx = self.actor_idx(key).context("actor key")?;
                let mut a = self.actors[idx].1.clone();
                let i = index_map.get(&a.name).copied().unwrap_or(0);
                self.draw.draw_actor(&mut a, false, i)?;
                self.actors[idx].1 = a;
            }
            return Ok(());
        }
        let mut max_height = 0.0_f64;
        self.bump_vertical_pos(c.box_margin * 2.0);
        for key in keys {
            let idx = self.actor_idx(key).context("actor key")?;
            let mut a = self.actors[idx].1.clone();
            if a.stopy.is_none_or(|v| v == 0.0 || v.is_nan()) {
                a.stopy = Some(self.vertical_pos);
            }
            let i = index_map.get(&a.name).copied().unwrap_or(0);
            let height = self.draw.draw_actor(&mut a, true, i)?;
            max_height = get_max(&[max_height, height.unwrap_or(f64::NAN)]);
            self.actors[idx].1 = a;
        }
        self.bump_vertical_pos(max_height + c.box_margin);
        Ok(())
    }
}

/// The dotted line types (`stroke-dasharray`, class `messageLine1`).
const DOTTED: [L; 13] = [
    L::Dotted,
    L::DottedCross,
    L::DottedPoint,
    L::DottedOpen,
    L::BidirectionalDotted,
    L::SolidTopDotted,
    L::SolidBottomDotted,
    L::StickTopDotted,
    L::StickBottomDotted,
    L::SolidArrowTopReverseDotted,
    L::SolidArrowBottomReverseDotted,
    L::StickArrowTopReverseDotted,
    L::StickArrowBottomReverseDotted,
];

/// The marker attribute and marker of each line type, in `drawMessage`'s order.
const MARKERS: [(&str, &[L], &str); 13] = [
    ("marker-end", &[L::SolidTop, L::SolidTopDotted], "solidTopArrowHead"),
    ("marker-end", &[L::SolidBottom, L::SolidBottomDotted], "solidBottomArrowHead"),
    ("marker-end", &[L::StickTop, L::StickTopDotted], "stickTopArrowHead"),
    ("marker-end", &[L::StickBottom, L::StickBottomDotted], "stickBottomArrowHead"),
    (
        "marker-start",
        &[L::SolidArrowTopReverse, L::SolidArrowTopReverseDotted],
        "solidBottomArrowHead",
    ),
    (
        "marker-start",
        &[L::SolidArrowBottomReverse, L::SolidArrowBottomReverseDotted],
        "solidTopArrowHead",
    ),
    (
        "marker-start",
        &[L::StickArrowTopReverse, L::StickArrowTopReverseDotted],
        "stickBottomArrowHead",
    ),
    (
        "marker-start",
        &[L::StickArrowBottomReverse, L::StickArrowBottomReverseDotted],
        "stickTopArrowHead",
    ),
    ("marker-end", &[L::Solid, L::Dotted], "arrowhead"),
    ("marker-start", &[L::BidirectionalSolid, L::BidirectionalDotted], "arrowhead"),
    ("marker-end", &[L::BidirectionalSolid, L::BidirectionalDotted], "arrowhead"),
    ("marker-end", &[L::SolidPoint, L::DottedPoint], "filled-head"),
    ("marker-end", &[L::SolidCross, L::DottedCross], "crosshead"),
];

//! The `bounds` object: the extents, vertical position, activations and loops.
use super::{Activation, Msg, Renderer, get_max, get_min, update_val, update_val_plain};
use crate::diagrams::sequence::svg_draw::{LoopModel, Section};
use anyhow::{Context, Result};
use zonks_num::math::{max as js_max, min as js_min};

impl Renderer<'_> {
    fn update_bounds(&mut self, startx: f64, starty: f64, stopx: f64, stopy: f64) {
        let bm = self.draw.conf.box_margin;
        let len = self.sequence_items.len();
        for (cnt, item) in self.sequence_items.iter_mut().enumerate() {
            let n = (len - (cnt + 1) + 1) as f64;
            update_val_plain(&mut item.starty, starty - n * bm, js_min);
            update_val(&mut item.stopy, stopy + n * bm, js_max);
            update_val(&mut self.data.startx, startx - n * bm, js_min);
            update_val(&mut self.data.stopx, stopx + n * bm, js_max);
            update_val(&mut item.startx, startx - n * bm, js_min);
            update_val(&mut item.stopx, stopx + n * bm, js_max);
            update_val(&mut self.data.starty, starty - n * bm, js_min);
            update_val(&mut self.data.stopy, stopy + n * bm, js_max);
        }
        // The activations continue the count (`n` from 0 down).
        for (cnt, item) in self.activations.iter_mut().enumerate() {
            let n = -(cnt as f64);
            update_val(&mut item.starty, starty - n * bm, js_min);
            update_val(&mut item.stopy, stopy + n * bm, js_max);
            update_val(&mut self.data.startx, startx - n * bm, js_min);
            update_val(&mut self.data.stopx, stopx + n * bm, js_max);
        }
    }

    pub(super) fn insert(&mut self, startx: f64, starty: f64, stopx: f64, stopy: f64) {
        let sx = get_min(&[startx, stopx]);
        let ex = get_max(&[startx, stopx]);
        let sy = get_min(&[starty, stopy]);
        let ey = get_max(&[starty, stopy]);
        update_val(&mut self.data.startx, sx, js_min);
        update_val(&mut self.data.starty, sy, js_min);
        update_val(&mut self.data.stopx, ex, js_max);
        update_val(&mut self.data.stopy, ey, js_max);
        self.update_bounds(sx, sy, ex, ey);
    }

    pub(super) fn bump_vertical_pos(&mut self, bump: f64) {
        self.vertical_pos += bump;
        let stopy = self.data.stopy.unwrap_or(f64::NAN);
        self.data.stopy = Some(get_max(&[stopy, self.vertical_pos]));
    }

    pub(super) fn actor_activations(&self, actor: Option<&str>) -> Vec<&Activation> {
        self.activations.iter().filter(|a| a.actor.as_deref() == actor).collect()
    }

    pub(super) fn activation_bounds(&self, actor: Option<&str>) -> Result<(f64, f64)> {
        let a = self.actor_req(actor)?;
        let acts = self.actor_activations(actor);
        let left = acts.iter().fold(a.x + a.width / 2.0 - 1.0, |acc, act| get_min(&[acc, act.startx]));
        let right = acts.iter().fold(a.x + a.width / 2.0 + 1.0, |acc, act| get_max(&[acc, act.stopx]));
        Ok((left, right))
    }

    pub(super) fn new_activation(&mut self, msg: &Msg) -> Result<()> {
        let a = self.actor_req(msg.from.as_deref())?;
        let stacked = self.actor_activations(msg.from.as_deref()).len();
        let aw = self.draw.conf.activation_width;
        let x = a.x + a.width / 2.0 + ((stacked as f64 - 1.0) * aw) / 2.0;
        let root = self.draw.root();
        let anchored = self.draw.dom.append(root, "g");
        self.activations.push(Activation {
            startx: x,
            starty: Some(self.vertical_pos + 2.0),
            stopx: x + aw,
            stopy: None,
            actor: msg.from.clone(),
            anchored: Some(anchored),
        });
        Ok(())
    }

    pub(super) fn end_activation(&mut self, msg: &Msg) -> Result<Activation> {
        let idx = self
            .activations
            .iter()
            .rposition(|a| a.actor == msg.from)
            .context("deactivation without an activation")?;
        Ok(self.activations.remove(idx))
    }

    pub(super) fn new_loop(&mut self, title: Option<&Msg>, fill: Option<String>) {
        let loop_model = LoopModel {
            startx: None,
            starty: self.vertical_pos,
            stopx: None,
            stopy: None,
            title: title.map(|m| m.message.clone()),
            height: 0.0,
            fill,
            sections: None,
            section_titles: None,
        };
        self.sequence_items.push(loop_model);
    }

    pub(super) fn add_section_to_loop(&mut self, msg: &Msg) -> Result<()> {
        let y = self.vertical_pos;
        let l = self.sequence_items.last_mut().context("section outside a loop")?;
        l.sections.get_or_insert_with(Vec::new).push(Section { y, height: 0.0 });
        l.section_titles.get_or_insert_with(Vec::new).push(Some(msg.message.clone()));
        Ok(())
    }
}

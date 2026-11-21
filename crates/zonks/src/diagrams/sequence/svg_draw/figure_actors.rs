//! The glyph participant shapes: actor, control, entity and boundary.
use super::{ACTOR_GLYPH_BOTTOM, ACTOR_GLYPH_HEIGHT, ACTOR_TYPE_WIDTH, Draw, GLYPH_BAND_HEIGHT, RActor};
use crate::output::dom::{Dom, num};
use anyhow::Result;

impl Draw<'_> {
    pub(super) fn stick_actor(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<f64> {
        let actor_y = if footer { a.stopy.unwrap_or(f64::NAN) } else { a.starty };
        let center = a.x + a.width / 2.0;
        let bands = self.bands(a, footer, actor_y)?;
        let center_y = bands.map_or(actor_y + 80.0, |b| b.lifeline_start_y);
        let (_, act) = self.figure_groups(a, footer, center, center_y, "actor-man", true);
        if !footer {
            self.dom.attr(act, "data-et", "participant");
            self.dom.attr(act, "data-type", "actor");
            self.dom.attr(act, "data-id", a.name.as_str());
        }
        let scale = if bands.is_some() { GLYPH_BAND_HEIGHT / ACTOR_GLYPH_HEIGHT } else { 1.0 };
        let gy = |offset: f64| match bands {
            Some(b) => b.glyph_bottom_y - (ACTOR_GLYPH_BOTTOM - offset) * scale,
            None => actor_y + offset,
        };
        let gx = |offset: f64| center + offset * scale;
        let torso = self.actor_part_id("actor-man-torso", a, footer)?;
        let arms = self.actor_part_id("actor-man-arms", a, footer)?;
        let d = &mut self.dom;
        let line = |d: &mut Dom, id: Option<String>, x1: f64, y1: f64, x2: f64, y2: f64| {
            let l = d.append(act, "line");
            if let Some(id) = id {
                d.attr(l, "id", id);
            }
            d.attr_num(l, "x1", x1);
            d.attr_num(l, "y1", y1);
            d.attr_num(l, "x2", x2);
            d.attr_num(l, "y2", y2);
        };
        line(d, Some(torso), center, gy(25.0), center, gy(45.0));
        line(d, Some(arms), gx(-ACTOR_TYPE_WIDTH / 2.0), gy(33.0), gx(ACTOR_TYPE_WIDTH / 2.0), gy(33.0));
        line(d, None, gx(-ACTOR_TYPE_WIDTH / 2.0), gy(60.0), center, gy(45.0));
        line(d, None, center, gy(45.0), gx(ACTOR_TYPE_WIDTH / 2.0 - 2.0), gy(60.0));
        let circle = d.append(act, "circle");
        d.attr_num(circle, "cx", a.x + a.width / 2.0);
        d.attr_num(circle, "cy", gy(10.0));
        d.attr_num(circle, "r", 15.0 * scale);
        d.attr_num(circle, "width", a.width);
        d.attr_num(circle, "height", a.height);
        if bands.is_none() {
            a.height = ACTOR_GLYPH_HEIGHT;
        }
        if self.color_theme() {
            self.palette(act, index, true)?;
        } else {
            let border = self.conf.theme_variables["actorBorder"].as_str().map(str::to_owned);
            self.dom.style(act, "stroke", border.as_deref())?;
        }
        let description = a.description.clone();
        let y = match bands {
            Some(b) => b.label_center_y - a.height / 2.0,
            None => actor_y + 35.0,
        };
        self.text_candidate(&description, act, a.x, y, a.width, a.height, "actor actor-man")?;
        Ok(a.height)
    }

    pub(super) fn control(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<f64> {
        let actor_y = if footer { a.stopy.unwrap_or(f64::NAN) } else { a.starty };
        let center = a.x + a.width / 2.0;
        let bands = self.bands(a, footer, actor_y)?;
        let center_y = bands.map_or(actor_y + 75.0, |b| b.lifeline_start_y);
        let (_, act) = self.figure_groups(a, footer, center, center_y, "actor-man", true);
        let rect_h = a.height;
        let cx = a.x + a.width / 2.0;
        let cy = bands.map_or(actor_y + 32.0, |b| b.glyph_bottom_y - 22.0);
        let r = 22.0;
        let neo = self.neo();
        let id = self.id.clone();
        let head = self.actor_part_id("filled-head-control", a, footer)?;
        let d = &mut self.dom;
        let defs = d.append(act, "defs");
        let marker = d.append(defs, "marker");
        d.attr(marker, "id", head.as_str());
        d.attr(marker, "refX", "11");
        d.attr(marker, "refY", "5.8");
        d.attr(marker, "markerWidth", "20");
        d.attr(marker, "markerHeight", "28");
        d.attr(marker, "orient", "172.5");
        d.attr(marker, "stroke-width", "1.2");
        let path = d.append(marker, "path");
        d.attr(path, "d", "M 14.4 5.6 L 7.2 10.4 L 8.8 5.6 L 7.2 0.8 Z");
        let circle = d.append(act, "circle");
        d.attr_num(circle, "cx", cx);
        d.attr_num(circle, "cy", cy);
        d.attr_num(circle, "r", r);
        d.attr(circle, "filter", if neo { format!("url(#{id}-drop-shadow)") } else { String::new() });
        let l = d.append(act, "line");
        d.attr(l, "marker-end", format!("url(#{head})"));
        d.attr(l, "transform", format!("translate({}, {})", num(cx), num(cy - r)));
        if self.color_theme() {
            self.palette(act, index, true)?;
        } else {
            let tv = &self.conf.theme_variables;
            self.dom.style(act, "stroke", tv["actorBorder"].as_str())?;
            self.dom.style(act, "fill", tv["actorBkg"].as_str())?;
        }
        if bands.is_none() {
            // The circle's box (the arrow line is a point on its top).
            a.height = 2.0 * r + 2.0 * self.conf.sequence_label_box_height.unwrap_or(0.0);
        }
        let description = a.description.clone();
        let y = match bands {
            Some(b) => b.label_center_y - rect_h / 2.0,
            None => actor_y + r + if footer { 5.0 } else { 12.0 },
        };
        self.text_candidate(&description, act, a.x, y, a.width, rect_h, "actor actor-man")?;
        if !footer {
            self.dom.attr(act, "data-et", "participant");
            self.dom.attr(act, "data-type", "control");
            self.dom.attr(act, "data-id", a.name.as_str());
        }
        Ok(a.height)
    }

    pub(super) fn entity(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<f64> {
        let actor_y = if footer { a.stopy.unwrap_or(f64::NAN) } else { a.starty };
        let center = a.x + a.width / 2.0;
        let bands = self.bands(a, footer, actor_y)?;
        let center_y = bands.map_or(actor_y + 75.0, |b| b.lifeline_start_y);
        let (line, act) = self.figure_groups(a, footer, center, center_y, "actor", false);
        let rect_h = a.height;
        let cx = a.x + a.width / 2.0;
        let cy = bands.map_or(actor_y + if footer { 10.0 } else { 25.0 }, |b| b.glyph_bottom_y - 22.0);
        let r = 22.0;
        let d = &mut self.dom;
        let circle = d.append(act, "circle");
        d.attr_num(circle, "cx", cx);
        d.attr_num(circle, "cy", cy);
        d.attr_num(circle, "r", r);
        d.attr_num(circle, "width", a.width);
        d.attr_num(circle, "height", a.height);
        let l = d.append(act, "line");
        d.attr_num(l, "x1", cx - r);
        d.attr_num(l, "x2", cx + r);
        d.attr_num(l, "y1", cy + r);
        d.attr_num(l, "y2", cy + r);
        d.attr(l, "stroke-width", "2");
        if self.neo() {
            let s = self.drop_shadow();
            self.dom.attr(act, "filter", s);
        }
        if self.color_theme() {
            self.palette(act, index, true)?;
        }
        if bands.is_none() {
            a.height = 2.0 * r + self.conf.sequence_label_box_height.unwrap_or(0.0);
        }
        if !footer {
            self.actor_cnt += 1;
            self.lifeline(line, a, center, center_y);
            a.actor_cnt = Some(self.actor_cnt);
        }
        let description = a.description.clone();
        let y = match bands {
            Some(b) => b.label_center_y - rect_h / 2.0,
            None => actor_y + if footer { 15.0 } else { 30.0 },
        };
        self.text_candidate(&description, act, a.x, y, a.width, rect_h, "actor actor-man")?;
        if bands.is_none() {
            self.dom
                .attr(act, "transform", format!("translate(0, {})", num(if footer { r } else { r / 2.0 - 5.0 })));
        }
        if !footer {
            self.dom.attr(act, "data-et", "participant");
            self.dom.attr(act, "data-type", "entity");
            self.dom.attr(act, "data-id", a.name.as_str());
        }
        Ok(a.height)
    }

    pub(super) fn boundary(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<f64> {
        let actor_y = if footer { a.stopy.unwrap_or(f64::NAN) } else { a.starty };
        let center = a.x + a.width / 2.0;
        let bands = self.bands(a, footer, actor_y)?;
        let center_y = bands.map_or(actor_y + 80.0, |b| b.lifeline_start_y);
        let radius = 22.0;
        let icon_y = bands.map_or(actor_y + 12.0, |b| b.glyph_bottom_y - radius);
        let (_, act) = self.figure_groups(a, footer, center, center_y, "actor-man", true);
        let rect_h = a.height;
        let torso_id = self.actor_part_id("actor-man-torso", a, footer)?;
        let arms_id = self.actor_part_id("actor-man-arms", a, footer)?;
        let mid = a.x + a.width / 2.0;
        let d = &mut self.dom;
        let torso = d.append(act, "line");
        d.attr(torso, "id", torso_id);
        d.attr_num(torso, "x1", mid - radius * 2.5);
        d.attr_num(torso, "y1", icon_y);
        d.attr_num(torso, "x2", mid - 15.0);
        d.attr_num(torso, "y2", icon_y);
        let arms = d.append(act, "line");
        d.attr(arms, "id", arms_id);
        d.attr_num(arms, "x1", mid - radius * 2.5);
        d.attr_num(arms, "y1", icon_y - 10.0);
        d.attr_num(arms, "x2", mid - radius * 2.5);
        d.attr_num(arms, "y2", icon_y + 10.0);
        let circle = d.append(act, "circle");
        d.attr_num(circle, "cx", mid);
        d.attr_num(circle, "cy", icon_y);
        d.attr_num(circle, "r", radius);
        if self.neo() {
            let s = self.drop_shadow();
            self.dom.attr(act, "filter", s);
        }
        if self.color_theme() {
            self.palette(act, index, true)?;
        } else {
            let border = self.conf.theme_variables["actorBorder"].as_str().map(str::to_owned);
            self.dom.style(act, "stroke", border.as_deref())?;
        }
        if bands.is_none() {
            // Lines from x - 55 to the circle's right edge, the circle's
            // height.
            a.height = 2.0 * radius + self.conf.sequence_label_box_height.unwrap_or(0.0);
        }
        let description = a.description.clone();
        let y = match bands {
            Some(b) => b.label_center_y - rect_h / 2.0,
            None => actor_y + 15.0,
        };
        self.text_candidate(&description, act, a.x, y, a.width, rect_h, "actor actor-man")?;
        if bands.is_none() {
            self.dom.attr(act, "transform", format!("translate(0,{})", num(radius / 2.0 + 10.0)));
        }
        if !footer {
            self.dom.attr(act, "data-et", "participant");
            self.dom.attr(act, "data-type", "boundary");
            self.dom.attr(act, "data-id", a.name.as_str());
        }
        Ok(a.height)
    }
}

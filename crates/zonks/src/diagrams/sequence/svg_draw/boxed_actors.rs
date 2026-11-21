//! The box-like participant shapes: participant, collections, queue and
//! database.
use super::{Draw, GLYPH_BAND_HEIGHT, RActor, Rect};
use crate::output::dom::num;
use anyhow::Result;

impl Draw<'_> {
    pub(super) fn participant(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<f64> {
        let actor_y = if footer { a.stopy.unwrap_or(f64::NAN) } else { a.starty };
        let center = a.x + a.width / 2.0;
        let g = self.box_group(a, footer, center, actor_y + a.height);
        let mut rect = Rect::note();
        let mut class = "actor".to_owned();
        match Self::property_class(a)? {
            Some(c) => class = c,
            None => rect.fill = Some("#eaeaea".into()),
        }
        class.push_str(if footer { " actor-bottom" } else { " actor-top" });
        rect.x = a.x;
        rect.y = actor_y;
        rect.width = a.width;
        rect.height = a.height;
        rect.class = Some(class);
        rect.rx = 3.0;
        rect.ry = 3.0;
        rect.name = Some(a.name.clone());
        if self.neo() {
            rect.rx = 6.0;
            rect.ry = 6.0;
        }
        let rect_elem = self.draw_rect(g, &rect);
        if self.color_theme() {
            self.palette(rect_elem, index, true)?;
        }
        if self.neo() {
            let shadow = self.drop_shadow();
            self.dom.attr(rect_elem, "filter", shadow);
        }
        a.rect_data = Some(rect.clone());
        Self::check_icon(a)?;
        if !footer {
            self.dom.attr(g, "data-et", "participant");
            self.dom.attr(g, "data-type", "participant");
            self.dom.attr(g, "data-id", a.name.as_str());
        }
        let description = a.description.clone();
        self.text_candidate(&description, g, rect.x, rect.y, rect.width, rect.height, "actor actor-box")?;
        // `rectElem.getBBox().height`: the rect's height.
        let mut height = a.height;
        if !self.neo() {
            a.height = rect.height;
            height = rect.height;
        }
        Ok(height)
    }

    pub(super) fn collections(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<f64> {
        let actor_y = if footer { a.stopy.unwrap_or(f64::NAN) } else { a.starty };
        let center = a.x + a.width / 2.0;
        let g = self.box_group(a, footer, center, actor_y + a.height);
        let mut rect = Rect::note();
        let mut class = "actor".to_owned();
        match Self::property_class(a)? {
            Some(c) => class = c,
            None => rect.fill = Some("#eaeaea".into()),
        }
        class.push_str(if footer { " actor-bottom" } else { " actor-top" });
        rect.x = a.x;
        rect.y = actor_y;
        rect.width = a.width;
        rect.height = a.height;
        rect.class = Some(class);
        rect.name = Some(a.name.clone());
        let offset = 6.0;
        if self.neo() {
            rect.height = a.height - offset;
        }
        let mut shadow = rect.clone();
        shadow.x = rect.x - offset;
        shadow.y = rect.y + offset;
        shadow.class = Some("actor".into());
        let rect_elem = self.draw_rect(g, &rect);
        let stacked = self.draw_rect(g, &shadow);
        a.rect_data = Some(rect.clone());
        if self.neo() {
            let s = self.drop_shadow();
            self.dom.attr(g, "filter", s);
        }
        if self.color_theme() {
            self.palette(rect_elem, index, true)?;
            self.palette(stacked, index, true)?;
        }
        Self::check_icon(a)?;
        let description = a.description.clone();
        self.text_candidate(
            &description,
            g,
            rect.x - offset,
            rect.y + offset,
            rect.width,
            rect.height,
            "actor actor-box",
        )?;
        let mut height = a.height;
        if !self.neo() {
            a.height = rect.height;
            height = rect.height;
        }
        if !footer {
            self.dom.attr(g, "data-et", "participant");
            self.dom.attr(g, "data-type", "collections");
            self.dom.attr(g, "data-id", a.name.as_str());
        }
        Ok(height)
    }

    pub(super) fn queue(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<f64> {
        let actor_y = if footer { a.stopy.unwrap_or(f64::NAN) } else { a.starty };
        let center = a.x + a.width / 2.0;
        let g = self.box_group(a, footer, center, actor_y + a.height);
        let mut rect = Rect::note();
        let mut class = "actor".to_owned();
        match Self::property_class(a)? {
            Some(c) => class = c,
            None => rect.fill = Some("#eaeaea".into()),
        }
        class.push_str(if footer { " actor-bottom" } else { " actor-top" });
        self.dom.attr(g, "class", class);
        rect.x = a.x;
        rect.y = actor_y;
        rect.width = a.width;
        rect.height = a.height;
        let ry = rect.height / 2.0;
        let rx = ry / (2.5 + rect.height / 50.0);
        let cylinder = self.dom.append(g, "g");
        let arc = self.dom.append(g, "g");
        let body = format!(
            "M {},{}\n    a {},{} 0 0 0 0,{}\n    h {}\n    a {},{} 0 0 0 0,-{}\n    Z\n  ",
            num(rect.x),
            num(rect.y + ry),
            num(rx),
            num(ry),
            num(rect.height),
            num(rect.width - 2.0 * rx),
            num(rx),
            num(ry),
            num(rect.height)
        );
        let p = self.dom.append(cylinder, "path");
        self.dom.attr(p, "d", body.clone());
        let p2 = self.dom.append(arc, "path");
        self.dom.attr(
            p2,
            "d",
            format!(
                "M {},{}\n      a {},{} 0 0 0 0,{}",
                num(rect.x),
                num(rect.y + ry),
                num(rx),
                num(ry),
                num(rect.height)
            ),
        );
        self.dom
            .attr(cylinder, "transform", format!("translate({}, {})", num(rx), num(-(rect.height / 2.0))));
        self.dom.attr(
            arc,
            "transform",
            format!("translate({}, {})", num(rect.width - rx), num(-rect.height / 2.0)),
        );
        a.rect_data = Some(rect.clone());
        if self.neo() {
            let s = self.drop_shadow();
            self.dom.attr(cylinder, "filter", s);
        }
        if self.color_theme() {
            self.palette(cylinder, index, true)?;
            self.palette(arc, index, true)?;
        }
        Self::check_icon(a)?;
        let description = a.description.clone();
        self.text_candidate(&description, g, rect.x, rect.y, rect.width, rect.height, "actor actor-box")?;
        let mut height = a.height;
        if !self.neo() {
            let b = crate::svg::path::bounding_box(&body);
            a.height = b.h;
            height = a.height;
        }
        if !footer {
            self.dom.attr(g, "data-et", "participant");
            self.dom.attr(g, "data-type", "queue");
            self.dom.attr(g, "data-id", a.name.as_str());
        }
        Ok(height)
    }

    pub(super) fn database(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<f64> {
        let actor_y = if footer { a.stopy.unwrap_or(f64::NAN) } else { a.starty };
        let center = a.x + a.width / 2.0;
        let bands = self.bands(a, footer, actor_y)?;
        let center_y = match bands {
            Some(b) => b.lifeline_start_y,
            None => actor_y + a.height + 2.0 * self.conf.box_text_margin,
        };
        let g = self.box_group(a, footer, center, center_y);
        let mut rect = Rect::note();
        let mut class = "actor".to_owned();
        match Self::property_class(a)? {
            Some(c) => class = c,
            None => rect.fill = Some("#eaeaea".into()),
        }
        class.push_str(if footer { " actor-bottom" } else { " actor-top" });
        rect.x = a.x;
        rect.y = actor_y;
        rect.width = a.width;
        rect.height = a.height;
        rect.class = Some(class.clone());
        rect.name = Some(a.name.clone());
        let w = rect.width / 3.0;
        let rx = w / 2.0;
        let ry = rx / (2.5 + w / 50.0);
        let h = if bands.is_some() { GLYPH_BAND_HEIGHT } else { rect.width / 3.0 };
        let cylinder_y = match bands {
            Some(b) => b.glyph_bottom_y - h - ry,
            None => rect.y,
        };
        let cylinder = self.dom.append(g, "g");
        self.dom.attr(cylinder, "class", class);
        let d = format!(
            "\n  M {},{}\n  a {},{} 0 0 0 {},0\n  a {},{} 0 0 0 -{},0\n  l 0,{}\n  a {},{} 0 0 0 {},0\n  l 0,-{}\n",
            num(rect.x),
            num(cylinder_y + ry),
            num(rx),
            num(ry),
            num(w),
            num(rx),
            num(ry),
            num(w),
            num(h - 2.0 * ry),
            num(rx),
            num(ry),
            num(w),
            num(h - 2.0 * ry)
        );
        let p = self.dom.append(cylinder, "path");
        self.dom.attr(p, "d", d.clone());
        if self.neo() {
            let s = self.drop_shadow();
            self.dom.attr(cylinder, "filter", s);
        }
        if self.color_theme() {
            self.palette(cylinder, index, true)?;
        } else {
            let border = self.conf.theme_variables["actorBorder"].as_str().map(str::to_owned);
            self.dom.style(cylinder, "stroke", border.as_deref())?;
        }
        self.dom.attr(cylinder, "transform", format!("translate({}, {})", num(w), num(ry)));
        a.rect_data = Some(rect.clone());
        let description = a.description.clone();
        let label_y = match bands {
            Some(b) => b.label_center_y - rect.height / 2.0,
            None => rect.y + 35.0,
        };
        self.text_candidate(&description, g, rect.x, label_y, rect.width, rect.height, "actor actor-box")?;
        if bands.is_none() {
            let b = crate::svg::path::bounding_box(&d);
            a.height = b.h + self.conf.sequence_label_box_height.unwrap_or(0.0);
        }
        if !footer {
            self.dom.attr(g, "data-et", "participant");
            self.dom.attr(g, "data-type", "database");
            self.dom.attr(g, "data-id", a.name.as_str());
        }
        Ok(a.height)
    }
}

//! The C4 grid layout: boundaries and the elements inside them, row by
//! row.

use super::{Bounds, Geom, Renderer, update};
use crate::diagrams::c4::db::{Direction, Key, Val};
use crate::output::dom::Dom;
use anyhow::{Context, Result, ensure};
use zonks_num::math::{max as js_max, min as js_min};

impl<'a> Renderer<'a> {
    /// `drawInsideBoundary(diagram, parentBoundaryAlias, parentBounds,
    /// currentBoundaries)`. Its recursion into nested boundaries runs on an
    /// explicit stack of levels, so nesting depth is not bounded by the call
    /// stack: a boundary is opened (texts, position, shapes), its nested
    /// boundaries are drawn as the next level, then it is closed (drawn,
    /// and its extent added to the enclosing bounds).
    pub(super) fn draw_inside(&mut self, parent: &mut Bounds, boundaries: &[usize]) -> Result<()> {
        let mut levels = vec![Level::new(self, parent.width_limit, boundaries.to_vec(), None)];
        while let Some(level) = levels.last_mut() {
            if let Some(b) = level.open.take() {
                // Its nested boundaries are drawn: close it.
                let (level, outer) = levels.split_last_mut().expect("a level");
                let enclosing = outer.last_mut().map_or(&mut *parent, |l| &mut l.current);
                self.close_boundary(b, &level.current, enclosing)?;
                continue;
            }
            let i = level.next;
            let Some(&b) = level.boundaries.get(i) else {
                levels.pop();
                continue;
            };
            level.next += 1;
            let enclosing = match levels.split_last_mut() {
                Some((_, [.., outer])) => outer.current.clone(),
                _ => parent.clone(),
            };
            let level = levels.last_mut().expect("a level");
            let alias = self.db.boundaries[b].key("alias").unwrap_or(Key::Name(""));
            // Its own `direction`, else its parent's (Mermaid 13, #730).
            let direction = self.db.direction(alias).or(level.direction);
            self.open_boundary(i, b, &enclosing, &mut level.current, direction)?;
            level.open = Some(b);
            let nested = self.children.boundaries_in(alias);
            if !nested.is_empty() {
                let width_limit = level.current.width_limit;
                let mut nested = nested.to_vec();
                // BT and RL: the first statement comes last (approximated:
                // the boundaries' order is reversed, their rows kept).
                if matches!(direction, Some(Direction::BT | Direction::RL)) {
                    nested.reverse();
                }
                levels.push(Level::new(self, width_limit, nested, direction));
            }
        }
        Ok(())
    }

    /// The first part of `drawInsideBoundary`'s loop body for boundary `b`,
    /// the `i`th of its level: its texts, its position in `current` (the
    /// level's bounds, after `parent`'s bounds) and its shapes.
    fn open_boundary(&mut self, i: usize, b: usize, parent: &Bounds, current: &mut Bounds, direction: Option<Direction>) -> Result<()> {
        let in_row = self.db.boundary_in_row;
        let bag = &self.db.boundaries[b];
        let mut y = 0.0;
        if bag.truthy("sprite") {
            y = 48.0;
        }
        let wrap = bag.truthy("wrap") && self.conf.wrap;
        let [label_font, kind_font, descr_font] = &*self.conf.boundary;
        let limit = current.width_limit;
        // An object label: Mermaid's `calcC4ShapeTextWH` throws (`split`).
        ensure!(
            !matches!(bag.get("label"), Some(Val::Obj(_))),
            "C4 boundary labels given as $key=value fail in Mermaid"
        );
        let mut label = self.text(bag.text("label").unwrap_or(""), label_font, wrap, limit)?;
        label.y = y + 8.0;
        y = label.y + label.height;
        let mut kind = None;
        // A c4-beta boundary's type line is its own (`[Linux] x3`).
        let line = match self.db.beta.as_deref().and_then(|beta| beta.boundary_types.get(b)) {
            Some(line) => Some(line.clone()).filter(|l| !l.is_empty()),
            None => bag.text("type").filter(|t| !t.is_empty()).map(|t| format!("[{t}]")),
        };
        if let Some(line) = line {
            let mut text = self.text(&line, kind_font, wrap, limit)?;
            text.y = y + 5.0;
            y = text.y + text.height;
            kind = Some(text);
        }
        ensure!(
            bag.get("type").is_none_or(|v| matches!(v, Val::Text(_))),
            "C4 boundary types given as plain values are not implemented"
        );
        let mut descr = None;
        if let Some(t) = bag.text("descr").filter(|t| !t.is_empty()) {
            let mut text = self.text(t, descr_font, wrap, limit)?;
            text.y = y + 20.0;
            y = text.y + text.height;
            descr = Some(text);
        }
        self.boundary_texts[b] = Some((label, kind, descr));
        if i == 0 || (i as i64) % in_row == 0 {
            let x = parent.data.startx.context("bounds")? + self.conf.diagram_margin_x;
            let y0 = parent.data.stopy.context("bounds")? + self.conf.diagram_margin_y + y;
            current.set_data(x, x, y0, y0);
        } else {
            let x = if current.data.stopx != current.data.startx {
                current.data.stopx.context("bounds")? + self.conf.diagram_margin_x
            } else {
                current.data.startx.context("bounds")?
            };
            let y0 = current.data.starty.context("bounds")?;
            current.set_data(x, x, y0, y0);
        }
        let alias = bag.key("alias").unwrap_or(Key::Name(""));
        let shapes = self.children.shapes_in(alias).to_vec();
        if !shapes.is_empty() {
            let in_row = self.db.shape_in_row;
            self.draw_shapes(current, &shapes, in_row, direction)?;
        }
        Ok(())
    }

    /// The rest of the loop body for boundary `b`, after its nested
    /// boundaries: it is drawn in `current` (its level's bounds), and
    /// `parent`'s bounds grow to hold it.
    fn close_boundary(&mut self, b: usize, current: &Bounds, parent: &mut Bounds) -> Result<()> {
        if !self.db.boundaries[b].is_root() {
            self.draw_boundary(b, current)?;
        }
        let stopy = current.data.stopy.context("bounds")? + self.conf.shape_margin;
        let stopx = current.data.stopx.context("bounds")? + self.conf.shape_margin;
        parent.data.stopy = Some(js_max(stopy, parent.data.stopy.unwrap_or(f64::NAN)));
        parent.data.stopx = Some(js_max(stopx, parent.data.stopx.unwrap_or(f64::NAN)));
        self.global_max_x = js_max(self.global_max_x, parent.data.stopx.unwrap_or(f64::NAN));
        self.global_max_y = js_max(self.global_max_y, parent.data.stopy.unwrap_or(f64::NAN));
        Ok(())
    }

    /// `drawBoundary` (the renderer's, then `svgDraw.drawBoundary`).
    fn draw_boundary(&mut self, b: usize, bounds: &Bounds) -> Result<()> {
        let startx = bounds.data.startx.context("bounds")?;
        let starty = bounds.data.starty.context("bounds")?;
        let geom = Geom {
            x: startx,
            y: starty,
            width: bounds.data.stopx.context("bounds")? - startx,
            height: bounds.data.stopy.context("bounds")? - starty,
        };
        self.boundary_geom[b] = Some(geom);
        let bag = &self.db.boundaries[b];
        let fill = bag.str("bgColor").filter(|s| !s.is_empty()).unwrap_or("none").to_owned();
        let theme = self.zonks;
        let text = theme.and_then(|v| v["textColor"].as_str()).unwrap_or("#444444");
        let stroke = bag
            .str("borderColor")
            .filter(|s| !s.is_empty())
            .or_else(|| theme?["clusterBorder"].as_str())
            .unwrap_or("#444444")
            .to_owned();
        let node_type = bag.truthy("nodeType");
        let (label, kind, descr) = self.boundary_texts[b].take().context("boundary texts")?;
        let g = self.dom.append(Dom::ROOT, "g");
        // `svgDrawCommon.drawRect`.
        let rect = self.dom.append(g, "rect");
        self.dom.attr_num(rect, "x", geom.x);
        self.dom.attr_num(rect, "y", geom.y);
        self.dom.attr(rect, "fill", fill);
        self.dom.attr(rect, "stroke", stroke);
        self.dom.attr_num(rect, "width", geom.width);
        self.dom.attr_num(rect, "height", geom.height);
        self.dom.attr(rect, "rx", "2.5");
        self.dom.attr(rect, "ry", "2.5");
        self.dom.attr(rect, "stroke-width", "1");
        if !node_type {
            self.dom.attr(rect, "stroke-dasharray", "7.0,7.0");
        }
        let fonts = std::rc::Rc::clone(&self.conf.boundary);
        let [label_font, kind_font, descr_font] = &*fonts;
        self.draw_text(
            g,
            &label.text,
            (geom.x, geom.y + label.y),
            (geom.width, geom.height),
            &[("fill", text)],
            label_font,
        )?;
        if let Some(t) = kind {
            self.draw_text(
                g,
                &t.text,
                (geom.x, geom.y + t.y),
                (geom.width, geom.height),
                &[("fill", text)],
                kind_font,
            )?;
        }
        if let Some(t) = descr {
            self.draw_text(
                g,
                &t.text,
                (geom.x, geom.y + t.y),
                (geom.width, geom.height),
                &[("fill", text)],
                descr_font,
            )?;
        }
        Ok(())
    }
}

/// `Bounds.insert(c4Shape)` with `c4ShapeInRow`.
pub(super) fn insert(bounds: &mut Bounds, g: &mut Geom, margin: f64, next_line_padding_x: f64, in_row: i64) {
    bounds.cnt += 1;
    let next_stopx = bounds.next.stopx.unwrap_or(f64::NAN);
    let limit = bounds.width_limit;
    let mut startx = if bounds.next.startx == bounds.next.stopx {
        next_stopx + margin
    } else {
        next_stopx + margin * 2.0
    };
    let mut stopx = startx + g.width;
    let mut starty = bounds.next.starty.unwrap_or(f64::NAN) + margin * 2.0;
    let mut stopy = starty + g.height;
    if startx >= limit || stopx >= limit || bounds.cnt > in_row {
        startx = bounds.next.startx.unwrap_or(f64::NAN) + margin + next_line_padding_x;
        starty = bounds.next.stopy.unwrap_or(f64::NAN) + margin * 2.0;
        stopx = startx + g.width;
        bounds.next.stopx = Some(stopx);
        bounds.next.starty = bounds.next.stopy;
        stopy = starty + g.height;
        bounds.next.stopy = Some(stopy);
        bounds.cnt = 1;
    }
    g.x = startx;
    g.y = starty;
    update(&mut bounds.data.startx, startx, js_min);
    update(&mut bounds.data.starty, starty, js_min);
    update(&mut bounds.data.stopx, stopx, js_max);
    update(&mut bounds.data.stopy, stopy, js_max);
    update(&mut bounds.next.startx, startx, js_min);
    update(&mut bounds.next.starty, starty, js_min);
    update(&mut bounds.next.stopx, stopx, js_max);
    update(&mut bounds.next.stopy, stopy, js_max);
}

/// One level of `drawInsideBoundary`'s recursion: its boundaries, the next
/// one to open, the one open (its nested boundaries being drawn) and the
/// level's bounds (`currentBounds`).
struct Level {
    boundaries: Vec<usize>,
    next: usize,
    open: Option<usize>,
    current: Bounds,
    /// The fill order of the boundary that holds these boundaries.
    direction: Option<Direction>,
}

impl Level {
    /// A level of `boundaries` inside bounds of width limit `width_limit`.
    fn new(r: &Renderer<'_>, width_limit: f64, boundaries: Vec<usize>, direction: Option<Direction>) -> Self {
        let current = Bounds {
            width_limit: width_limit / (r.db.boundary_in_row.min(boundaries.len() as i64)) as f64,
            ..Bounds::default()
        };
        Self {
            boundaries,
            next: 0,
            open: None,
            current,
            direction,
        }
    }
}

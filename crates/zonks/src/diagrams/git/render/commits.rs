//! Commit placement and drawing: `drawCommits`, the commit bullets, labels
//! and tags, and the parallel-commit positions.

use super::{
    DEFAULT_POS, LAYOUT_OFFSET, PX, PY, Pos, PosOffset, REDUX_BRANCH_LABEL_PADDING_Y, Renderer, THEME_COLOR_LIMIT, TextInfo, TextKind, color_index,
    color_theme, commit_class_type, dark_theme, redux_geometry,
};
use crate::diagrams::git::db::{CHERRY_PICK, Commit, HIGHLIGHT, MERGE, REVERSE};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Context, Result};

impl<'a> Renderer<'a> {
    fn get_commit_position(&self, commit: &Commit, pos: f64, parallel: bool) -> Result<PosOffset> {
        let with_offset = if self.dir == "BT" && parallel { pos } else { pos + LAYOUT_OFFSET };
        let branch = self
            .branch_pos
            .get(&commit.branch)
            .with_context(|| format!("Position were undefined for commit {}", commit.id))?
            .pos;
        let x = if self.vertical() { branch } else { with_offset };
        let y = if self.vertical() {
            with_offset
        } else {
            branch
                + if redux_geometry(&self.theme) {
                    REDUX_BRANCH_LABEL_PADDING_Y / 2.0 + 1.0
                } else {
                    -2.0
                }
        };
        Ok(PosOffset { x, y, with_offset })
    }

    /// `findClosestParent(parents)`.
    fn closest_parent(&self, parents: &[String]) -> Option<String> {
        let mut closest = None;
        let mut target = if self.dir == "BT" { f64::INFINITY } else { 0.0 };
        for parent in parents {
            let p = self.commit_pos.get(parent).map(|p| if self.vertical() { p.y } else { p.x });
            if let Some(p) = p {
                let better = if self.dir == "BT" { p <= target } else { p >= target };
                if better {
                    closest = Some(parent.clone());
                    target = p;
                }
            }
        }
        closest
    }

    pub(super) fn draw_commits(&mut self, commits: &[&Commit], modify: bool) -> Result<()> {
        let bullets = self.dom.append(Dom::ROOT, "g");
        self.dom.attr(bullets, "class", "commit-bullets");
        crate::diagrams::git::paint::put(&mut self.dom, bullets, &self.paint.bullets);
        let labels = self.dom.append(Dom::ROOT, "g");
        self.dom.attr(labels, "class", "commit-labels");
        let mut pos = if self.vertical() { DEFAULT_POS } else { 0.0 };
        let parallel = self.conf.parallel_commits;
        let mut sorted: Vec<&Commit> = commits.to_vec();
        sorted.sort_by_key(|c| c.seq);
        if self.dir == "BT" {
            if parallel {
                self.set_parallel_bt_pos(&sorted, pos)?;
            }
            sorted.reverse();
        }
        for commit in sorted {
            if parallel {
                pos = self.calculate_position(commit)?;
            }
            let position = self.get_commit_position(commit, pos, parallel)?;
            if modify {
                let type_class = commit_class_type(commit);
                let symbol = commit.custom_type.unwrap_or(commit.kind);
                let branch_index = self.branch_pos.get(&commit.branch).map_or(0, |b| b.index);
                self.draw_bullet(bullets, commit, position, type_class, branch_index, symbol);
                self.draw_label(labels, commit, position, pos)?;
                self.draw_tags(labels, commit, position, pos)?;
            }
            let p = if self.vertical() {
                Pos {
                    x: position.x,
                    y: position.with_offset,
                }
            } else {
                Pos {
                    x: position.with_offset,
                    y: position.y,
                }
            };
            self.commit_pos.insert(commit.id.clone(), p);
            pos = if self.dir == "BT" && parallel {
                pos + self.commit_step
            } else {
                pos + self.commit_step + LAYOUT_OFFSET
            };
            if pos > self.max_pos {
                self.max_pos = pos;
            }
        }
        Ok(())
    }

    /// `calculatePosition(commit, dir, pos, commitPos)` (parallel commits).
    fn calculate_position(&self, commit: &Commit) -> Result<f64> {
        if !commit.parents.is_empty() {
            if let Some(closest) = self.closest_parent(&commit.parents) {
                let p = self.commit_pos.get(&closest).copied().unwrap_or(Pos { x: 0.0, y: 0.0 });
                return Ok(match self.dir.as_str() {
                    "TB" => p.y + self.commit_step,
                    "BT" => self.current_y(commit) - self.commit_step,
                    _ => p.x + self.commit_step,
                });
            }
            return Ok(0.0);
        }
        Ok(match self.dir.as_str() {
            "TB" => DEFAULT_POS,
            "BT" => self.current_y(commit) - self.commit_step,
            _ => 0.0,
        })
    }

    fn current_y(&self, commit: &Commit) -> f64 {
        self.commit_pos.get(&commit.id).map_or(0.0, |p| p.y)
    }

    fn branch_x(&self, commit: &Commit) -> Result<f64> {
        Ok(self
            .branch_pos
            .get(&commit.branch)
            .with_context(|| format!("Branch not found for commit {}", commit.id))?
            .pos)
    }

    /// `setParallelBTPos(sortedKeys, commits, defaultPos)`.
    fn set_parallel_bt_pos(&mut self, sorted: &[&Commit], default_pos: f64) -> Result<()> {
        let mut cur = default_pos;
        let mut max = default_pos;
        let mut roots = vec![];
        for commit in sorted {
            if commit.parents.is_empty() {
                roots.push(*commit);
            } else {
                // `calculateCommitPosition`.
                let closest = self
                    .closest_parent(&commit.parents)
                    .with_context(|| format!("Closest parent not found for commit {}", commit.id))?;
                cur = self.commit_pos[&closest].y + self.commit_step;
                max = max.max(cur);
            }
            // `setCommitPosition`.
            let x = self.branch_x(commit)?;
            self.commit_pos.insert(commit.id.clone(), Pos { x, y: cur + LAYOUT_OFFSET });
        }
        cur = max;
        for commit in roots {
            let x = self.branch_x(commit)?;
            self.commit_pos.insert(commit.id.clone(), Pos { x, y: cur + default_pos });
        }
        for commit in sorted {
            if commit.parents.is_empty() {
                continue;
            }
            // `findClosestParentBT`.
            let mut closest = None;
            let mut target = f64::INFINITY;
            for parent in &commit.parents {
                let y = self.commit_pos.get(parent).with_context(|| format!("parent commit {parent}"))?.y;
                if y <= target {
                    closest = Some(parent);
                    target = y;
                }
            }
            let closest = closest.context("closest parent")?;
            cur = self.commit_pos[closest].y - self.commit_step;
            if cur <= max {
                max = cur;
            }
            let x = self.branch_x(commit)?;
            self.commit_pos.insert(commit.id.clone(), Pos { x, y: cur - LAYOUT_OFFSET });
        }
        Ok(())
    }

    fn draw_bullet(&mut self, g: NodeId, commit: &Commit, p: PosOffset, type_class: &str, branch_index: i64, symbol: u8) {
        let redux = redux_geometry(&self.theme);
        let color = color_index(branch_index, THEME_COLOR_LIMIT, color_theme(&self.theme));
        let dark = dark_theme(&self.theme);
        let id = &commit.id;
        let slot = self.paint.slot(color);
        let put = crate::diagrams::git::paint::put;
        let d = &mut self.dom;
        if symbol == HIGHLIGHT {
            let outer = d.append(g, "rect");
            d.attr_num(outer, "x", p.x - 10.0 + if redux { 3.0 } else { 0.0 });
            d.attr_num(outer, "y", p.y - 10.0 + if redux { 3.0 } else { 0.0 });
            d.attr_num(outer, "width", if redux { 14.0 } else { 20.0 });
            d.attr_num(outer, "height", if redux { 14.0 } else { 20.0 });
            d.attr(outer, "class", format!("commit {id} commit-highlight{color} {type_class}-outer"));
            put(d, outer, &slot.highlight);
            let inner = d.append(g, "rect");
            d.attr_num(inner, "x", p.x - 6.0 + if redux { 2.0 } else { 0.0 });
            d.attr_num(inner, "y", p.y - 6.0 + if redux { 2.0 } else { 0.0 });
            d.attr_num(inner, "width", if redux { 8.0 } else { 12.0 });
            d.attr_num(inner, "height", if redux { 8.0 } else { 12.0 });
            d.attr(inner, "class", format!("commit {id} commit{color} {type_class}-inner"));
            put(d, inner, &slot.highlight_inner);
        } else if symbol == CHERRY_PICK {
            let c = d.append(g, "circle");
            d.attr_num(c, "cx", p.x);
            d.attr_num(c, "cy", p.y);
            d.attr_num(c, "r", if redux { 7.0 } else { 10.0 });
            d.attr(c, "class", format!("commit {id} {type_class}"));
            let white = if dark { "#000000" } else { "#fff" };
            for dx in [-3.0, 3.0] {
                let c = d.append(g, "circle");
                d.attr_num(c, "cx", p.x + dx);
                d.attr_num(c, "cy", p.y + 2.0);
                d.attr_num(c, "r", if redux { 2.5 } else { 2.75 });
                d.attr(c, "fill", white);
                d.attr(c, "class", format!("commit {id} {type_class}"));
            }
            for dx in [3.0, -3.0] {
                let l = d.append(g, "line");
                d.attr_num(l, "x1", p.x + dx);
                d.attr_num(l, "y1", p.y + 1.0);
                d.attr_num(l, "x2", p.x);
                d.attr_num(l, "y2", p.y - 5.0);
                d.attr(l, "stroke", white);
                d.attr(l, "class", format!("commit {id} {type_class}"));
            }
        } else {
            let c = d.append(g, "circle");
            d.attr_num(c, "cx", p.x);
            d.attr_num(c, "cy", p.y);
            d.attr_num(c, "r", if redux { 7.0 } else { 10.0 });
            d.attr(c, "class", format!("commit {id} commit{color}"));
            put(d, c, &slot.commit);
            if symbol == MERGE {
                let c2 = d.append(g, "circle");
                d.attr_num(c2, "cx", p.x);
                d.attr_num(c2, "cy", p.y);
                d.attr_num(c2, "r", if redux { 5.0 } else { 6.0 });
                d.attr(c2, "class", format!("commit {type_class} {id} commit{color}"));
                put(d, c2, &slot.merge);
            }
            if symbol == REVERSE {
                let cross = d.append(g, "path");
                let k = if redux { 4.0 } else { 5.0 };
                d.attr(
                    cross,
                    "d",
                    format!(
                        "M {},{}L{},{}M{},{}L{},{}",
                        num(p.x - k),
                        num(p.y - k),
                        num(p.x + k),
                        num(p.y + k),
                        num(p.x - k),
                        num(p.y + k),
                        num(p.x + k),
                        num(p.y - k)
                    ),
                );
                d.attr(cross, "class", format!("commit {type_class} {id} commit{color}"));
                put(d, cross, &slot.reverse);
            }
        }
    }

    fn draw_label(&mut self, g: NodeId, commit: &Commit, p: PosOffset, pos: f64) -> Result<()> {
        // Cherry picks and merges without a custom id have no label.
        if !self.shows_label(commit) {
            return Ok(());
        }
        let wrapper = self.dom.append(g, "g");
        let bkg = self.dom.append(wrapper, "rect");
        self.dom.attr(bkg, "class", "commit-label-bkg");
        let text = self.dom.append(wrapper, "text");
        self.dom.attr_num(text, "x", pos);
        self.dom.attr_num(text, "y", p.y + 25.0);
        self.dom.attr(text, "class", "commit-label");
        self.dom.text(text, &commit.id);
        let info = self.commit_label_info(commit)?;
        let b = self.text_bounds(&info, pos, p.y + 25.0)?;
        self.texts.insert(text, info);
        let (bw, bh) = (b.w, b.h);
        self.dom.attr_num(bkg, "x", p.with_offset - bw / 2.0 - PY);
        self.dom.attr_num(bkg, "y", p.y + 13.5);
        self.dom.attr_num(bkg, "width", bw + 2.0 * PY);
        self.dom.attr_num(bkg, "height", bh + 2.0 * PY);
        if self.vertical() {
            self.dom.attr_num(bkg, "x", p.x - (bw + 4.0 * PX + 5.0));
            self.dom.attr_num(bkg, "y", p.y - 12.0);
            self.dom.attr_num(text, "x", p.x - (bw + 4.0 * PX));
            self.dom.attr_num(text, "y", p.y + bh - 12.0);
        } else {
            self.dom.attr_num(text, "x", p.with_offset - bw / 2.0);
        }
        if self.conf.rotate_commit_label {
            if self.vertical() {
                let t = format!("rotate(-45, {}, {})", num(p.x), num(p.y));
                self.dom.attr(text, "transform", t.clone());
                self.dom.attr(bkg, "transform", t);
            } else {
                let rx = -7.5 - ((bw + 10.0) / 25.0) * 9.5;
                let ry = 10.0 + (bw / 25.0) * 8.5;
                self.dom.attr(
                    wrapper,
                    "transform",
                    format!("translate({}, {}) rotate(-45, {}, {})", num(rx), num(ry), num(pos), num(p.y)),
                );
            }
        }
        crate::diagrams::git::paint::put(&mut self.dom, bkg, &self.paint.commit_label_bkg);
        crate::diagrams::git::paint::put(&mut self.dom, text, &self.paint.commit_label);
        Ok(())
    }

    fn draw_tags(&mut self, g: NodeId, commit: &Commit, p: PosOffset, pos: f64) -> Result<()> {
        if commit.tags.is_empty() {
            return Ok(());
        }
        let size = self.label_size("tagLabelFontSize");
        let mut y_offset = 0.0;
        let (mut max_w, mut max_h) = (0.0f64, 0.0f64);
        let mut elements = vec![];
        // `commit.tags.reverse()` (in place; the tags are drawn once).
        for tag in commit.tags.iter().rev() {
            let rect = self.dom.append(g, "polygon");
            let hole = self.dom.append(g, "circle");
            let text = self.dom.append(g, "text");
            let y = p.y - 16.0 - y_offset;
            self.dom.attr_num(text, "y", y);
            self.dom.attr(text, "class", "tag-label");
            self.dom.text(text, tag);
            let info = TextInfo {
                kind: TextKind::Plain(tag.clone()),
                size,
                weight: 400,
                middle: false,
            };
            let b = self.text_bounds(&info, 0.0, y)?;
            self.texts.insert(text, info);
            max_w = max_w.max(b.w);
            max_h = max_h.max(b.h);
            self.dom.attr_num(text, "x", p.with_offset - b.w / 2.0);
            elements.push((text, hole, rect, y_offset));
            y_offset += 20.0;
        }
        for (text, hole, rect, y_offset) in elements {
            let h2 = max_h / 2.0;
            let ly = p.y - 19.2 - y_offset;
            self.dom.attr(rect, "class", "tag-label-bkg");
            self.dom.attr(
                rect,
                "points",
                format!(
                    "\n      {},{}  \n      {},{}\n      {},{}\n      {},{}\n      {},{}\n      {},{}",
                    num(pos - max_w / 2.0 - PX / 2.0),
                    num(ly + PY),
                    num(pos - max_w / 2.0 - PX / 2.0),
                    num(ly - PY),
                    num(p.with_offset - max_w / 2.0 - PX),
                    num(ly - h2 - PY),
                    num(p.with_offset + max_w / 2.0 + PX),
                    num(ly - h2 - PY),
                    num(p.with_offset + max_w / 2.0 + PX),
                    num(ly + h2 + PY),
                    num(p.with_offset - max_w / 2.0 - PX),
                    num(ly + h2 + PY)
                ),
            );
            self.dom.attr_num(hole, "cy", ly);
            self.dom.attr_num(hole, "cx", pos - max_w / 2.0 + PX / 2.0);
            self.dom.attr_num(hole, "r", 1.5);
            self.dom.attr(hole, "class", "tag-hole");
            if self.vertical() {
                let y_origin = pos + y_offset;
                self.dom.attr(rect, "class", "tag-label-bkg");
                self.dom.attr(
                    rect,
                    "points",
                    format!(
                        "\n        {},{}\n        {},{}\n        {},{}\n        {},{}\n        {},{}\n        {},{}",
                        num(p.x),
                        num(y_origin + 2.0),
                        num(p.x),
                        num(y_origin - 2.0),
                        num(p.x + LAYOUT_OFFSET),
                        num(y_origin - h2 - 2.0),
                        num(p.x + LAYOUT_OFFSET + max_w + 4.0),
                        num(y_origin - h2 - 2.0),
                        num(p.x + LAYOUT_OFFSET + max_w + 4.0),
                        num(y_origin + h2 + 2.0),
                        num(p.x + LAYOUT_OFFSET),
                        num(y_origin + h2 + 2.0)
                    ),
                );
                let rotate = format!("rotate(45, {},{})", num(p.x), num(pos));
                self.dom.attr(rect, "transform", format!("translate(12,12) {rotate}"));
                self.dom.attr_num(hole, "cx", p.x + PX / 2.0);
                self.dom.attr_num(hole, "cy", y_origin);
                self.dom.attr(hole, "transform", format!("translate(12,12) {rotate}"));
                self.dom.attr_num(text, "x", p.x + 5.0);
                self.dom.attr_num(text, "y", y_origin + 3.0);
                self.dom.attr(text, "transform", format!("translate(14,14) {rotate}"));
            }
            let put = crate::diagrams::git::paint::put;
            put(&mut self.dom, rect, &self.paint.tag_label_bkg);
            put(&mut self.dom, hole, &self.paint.tag_hole);
            put(&mut self.dom, text, &self.paint.tag_label);
        }
        Ok(())
    }
}

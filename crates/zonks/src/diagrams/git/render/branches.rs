//! `drawBranches`: the branch lines and their labels.

use super::{
    DEFAULT_POS, REDUX_BRANCH_LABEL_PADDING_Y, Renderer, THEME_COLOR_LIMIT, TextInfo, TextKind, attr_string, color_index, color_theme,
    redux_geometry, rows,
};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Context, Result, ensure};

impl<'a> Renderer<'a> {
    pub(super) fn draw_branches(&mut self, branches: &[String]) -> Result<()> {
        let redux = redux_geometry(&self.theme);
        let color_theme = color_theme(&self.theme);
        let limit = if redux {
            let limit = self.theme_vars["THEME_COLOR_LIMIT"]
                .as_i64()
                .context("themeVariables.THEME_COLOR_LIMIT")?;
            // `calcColorIndex` divides by the limit (less one for the
            // colour themes); smaller limits give NaN classes.
            ensure!(
                limit >= if color_theme { 2 } else { 1 },
                "themeVariables.THEME_COLOR_LIMIT {limit} is not implemented"
            );
            limit
        } else {
            THEME_COLOR_LIMIT
        };
        let g = self.dom.append(Dom::ROOT, "g");
        for (index, name) in branches.iter().enumerate() {
            let adjust = color_index(index as i64, limit, color_theme);
            let pos = self.branch_pos.get(name).context("branch position")?.pos;
            let spine = if self.vertical() {
                pos
            } else if redux {
                pos + REDUX_BRANCH_LABEL_PADDING_Y / 2.0 + 1.0
            } else {
                pos - 2.0
            };
            let line = self.dom.append(g, "line");
            self.dom.attr_num(line, "x1", 0.0);
            self.dom.attr_num(line, "y1", spine);
            self.dom.attr_num(line, "x2", self.max_pos);
            self.dom.attr_num(line, "y2", spine);
            self.dom.attr(line, "class", format!("branch branch{adjust}"));
            if self.dir == "TB" {
                self.dom.attr_num(line, "y1", DEFAULT_POS);
                self.dom.attr_num(line, "x1", pos);
                self.dom.attr_num(line, "y2", self.max_pos);
                self.dom.attr_num(line, "x2", pos);
            } else if self.dir == "BT" {
                self.dom.attr_num(line, "y1", self.max_pos);
                self.dom.attr_num(line, "x1", pos);
                self.dom.attr_num(line, "y2", DEFAULT_POS);
                self.dom.attr_num(line, "x2", pos);
            }
            self.lanes.push(spine);
            self.draw_branch_label(g, name, adjust, pos, spine, redux)?;
        }
        Ok(())
    }

    /// A branch's label and its background box.
    fn draw_branch_label(&mut self, g: NodeId, name: &str, adjust: i64, pos: f64, spine: f64, redux: bool) -> Result<()> {
        let rotate = self.conf.rotate_commit_label;
        let bkg = self.dom.append(g, "rect");
        let branch_label = self.dom.append(g, "g");
        self.dom.attr(branch_label, "class", "branchLabel");
        let label = self.dom.append(branch_label, "g");
        self.dom.attr(label, "class", format!("label branch-label{adjust}"));
        let text = self.dom.append(label, "text");
        let rows = rows(name);
        for row in &rows {
            let tspan = self.dom.append(text, "tspan");
            self.dom.attr(tspan, "xml:space", "preserve");
            self.dom.attr(tspan, "dy", "1em");
            self.dom.attr(tspan, "x", "0");
            self.dom.attr(tspan, "class", "row");
            self.dom.text(tspan, row);
        }
        let info = TextInfo {
            kind: TextKind::Rows(rows),
            size: self.label_size("fontSize")?,
            weight: self.branch_label_weight()?,
            middle: false,
        };
        let b = self.text_bounds(&info, 0.0, 0.0)?;
        self.texts.insert(text, info);
        let (bw, bh) = (b.w, b.h);
        let radius = if redux { 0.0 } else { 4.0 };
        let pad_x = if redux { 16.0 } else { 0.0 };
        let pad_y = if redux { REDUX_BRANCH_LABEL_PADDING_Y } else { 0.0 };
        if self.look == "neo" {
            self.dom.attr(bkg, "data-look", "neo");
        }
        let shift = if rotate { 30.0 } else { 0.0 };
        self.dom.attr(bkg, "class", format!("branchLabelBkg label{adjust}"));
        let style = if self.look == "neo" {
            format!(
                "filter:{}",
                if redux {
                    format!("url(#{}-drop-shadow)", self.id)
                } else {
                    attr_string(&self.theme_vars["dropShadow"])
                }
            )
        } else {
            String::new()
        };
        self.dom.attr(bkg, "style", style);
        self.dom.attr_num(bkg, "rx", radius);
        self.dom.attr_num(bkg, "ry", radius);
        self.dom.attr_num(bkg, "x", -bw - 4.0 - shift);
        self.dom.attr_num(bkg, "y", -bh / 2.0 + 10.0);
        self.dom.attr_num(bkg, "width", bw + 18.0 + pad_x);
        self.dom.attr_num(bkg, "height", bh + 4.0 + pad_y);
        self.dom.attr(
            label,
            "transform",
            format!("translate({}, {})", num(-bw - 14.0 - shift + pad_x / 2.0), num(spine - bh / 2.0 - 2.0)),
        );
        if self.dir == "TB" {
            self.dom.attr_num(bkg, "x", pos - bw / 2.0 - 10.0);
            self.dom.attr_num(bkg, "y", 0.0);
            self.dom.attr(label, "transform", format!("translate({}, 0)", num(pos - bw / 2.0 - 5.0)));
            if redux {
                self.dom.attr(
                    bkg,
                    "transform",
                    format!("translate({}, {})", num(-pad_x / 2.0 - 3.0), num(-pad_y - 10.0)),
                );
                self.dom.attr(
                    label,
                    "transform",
                    format!("translate({}, {})", num(pos - bw / 2.0 - 5.0), num(-pad_y * 2.0 + 7.0)),
                );
            }
        } else if self.dir == "BT" {
            self.dom.attr_num(bkg, "x", pos - bw / 2.0 - 10.0);
            self.dom.attr_num(bkg, "y", self.max_pos);
            self.dom.attr(
                label,
                "transform",
                format!("translate({}, {})", num(pos - bw / 2.0 - 5.0), num(self.max_pos)),
            );
            if redux {
                self.dom
                    .attr(bkg, "transform", format!("translate({}, {})", num(-pad_x / 2.0 - 3.0), num(pad_y + 10.0)));
                self.dom.attr(
                    label,
                    "transform",
                    format!("translate({}, {})", num(pos - bw / 2.0 - 5.0), num(self.max_pos + pad_y * 2.0 + 4.0)),
                );
            }
        } else {
            self.dom
                .attr(bkg, "transform", format!("translate(-19, {})", num(spine - 12.0 - pad_y / 2.0)));
        }
        Ok(())
    }
}

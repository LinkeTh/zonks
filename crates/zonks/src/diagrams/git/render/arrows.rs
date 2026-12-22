//! `drawArrows`: the commit arrows, rerouted around commits on other lanes
//! (`findLane`).

use super::{Pos, Renderer, THEME_COLOR_LIMIT, color_index, color_theme};
use crate::diagrams::git::db::{Commit, MERGE};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Context, Result};
use std::collections::HashMap;

impl<'a> Renderer<'a> {
    fn should_reroute(&self, a: &Commit, b: &Commit, p1: Pos, p2: Pos, all: &[&Commit]) -> bool {
        let b_furthest = if self.vertical() { p1.x < p2.x } else { p1.y < p2.y };
        let branch = if b_furthest { &b.branch } else { &a.branch };
        all.iter().any(|x| x.seq > a.seq && x.seq < b.seq && x.branch == *branch)
    }

    /// `findLane(y1, y2, depth)`.
    fn find_lane(&mut self, y1: f64, y2: f64, depth: u32) -> f64 {
        let candidate = y1 + (y1 - y2).abs() / 2.0;
        if depth > 5 {
            return candidate;
        }
        if self.lanes.iter().all(|l| (l - candidate).abs() >= 10.0) {
            self.lanes.push(candidate);
            return candidate;
        }
        let diff = (y1 - y2).abs();
        self.find_lane(y1, y2 - diff / 5.0, depth + 1)
    }

    pub(super) fn draw_arrows(&mut self, commits: &[&Commit]) -> Result<()> {
        let g = self.dom.append(Dom::ROOT, "g");
        self.dom.attr(g, "class", "commit-arrows");
        let by_id: HashMap<&str, &Commit> = commits.iter().map(|c| (c.id.as_str(), *c)).collect();
        for commit in commits {
            for parent in &commit.parents {
                let a = by_id.get(parent.as_str()).with_context(|| format!("parent commit {parent}"))?;
                self.draw_arrow(g, a, commit, commits)?;
            }
        }
        Ok(())
    }

    fn draw_arrow(&mut self, g: NodeId, a: &Commit, b: &Commit, all: &[&Commit]) -> Result<()> {
        let p1 = *self.commit_pos.get(&a.id).context("arrow start")?;
        let p2 = *self.commit_pos.get(&b.id).context("arrow end")?;
        let reroute = self.should_reroute(a, b, p1, p2, all);
        let index = |r: &Self, c: &Commit| r.branch_pos.get(&c.branch).map(|p| p.index);
        let mut color = index(self, b);
        let merge_other = b.kind == MERGE && b.parents.first() != Some(&a.id);
        if merge_other {
            color = index(self, a);
        }
        let line_def = if reroute {
            let (def, start_color) = self.rerouted_path(p1, p2);
            if start_color {
                color = index(self, a);
            }
            def
        } else {
            self.direct_path(p1, p2, merge_other).context("Line definition not found")?
        };
        let path = self.dom.append(g, "path");
        self.dom.attr(path, "d", line_def);
        let color = color_index(color.context("arrow colour")?, THEME_COLOR_LIMIT, color_theme(&self.theme));
        self.dom.attr(path, "class", format!("arrow arrow{color}"));
        crate::diagrams::git::paint::put(&mut self.dom, path, &self.paint.slot(color).arrow);
        Ok(())
    }

    /// The arrow path around the commits between its ends, on a free lane
    /// (`findLane`); `true` when the arrow takes the start commit's colour.
    fn rerouted_path(&mut self, p1: Pos, p2: Pos) -> (String, bool) {
        let (x1, y1, x2, y2) = (num(p1.x), num(p1.y), num(p2.x), num(p2.y));
        let mut start_color = false;
        let arc = "A 10 10, 0, 0, 0,";
        let arc2 = "A 10 10, 0, 0, 1,";
        let (radius, offset) = (10.0, 10.0);
        let line_y = if p1.y < p2.y {
            self.find_lane(p1.y, p2.y, 0)
        } else {
            self.find_lane(p2.y, p1.y, 0)
        };
        let line_x = if p1.x < p2.x {
            self.find_lane(p1.x, p2.x, 0)
        } else {
            self.find_lane(p2.x, p1.x, 0)
        };
        let line_def = match self.dir.as_str() {
            "TB" if p1.x < p2.x => format!(
                "M {x1} {y1} L {} {y1} {arc2} {} {} L {} {} {arc} {} {y2} L {x2} {y2}",
                num(line_x - radius),
                num(line_x),
                num(p1.y + offset),
                num(line_x),
                num(p2.y - radius),
                num(line_x + offset)
            ),
            "TB" => {
                start_color = true;
                format!(
                    "M {x1} {y1} L {} {y1} {arc} {} {} L {} {} {arc2} {} {y2} L {x2} {y2}",
                    num(line_x + radius),
                    num(line_x),
                    num(p1.y + offset),
                    num(line_x),
                    num(p2.y - radius),
                    num(line_x - offset)
                )
            }
            "BT" if p1.x < p2.x => format!(
                "M {x1} {y1} L {} {y1} {arc} {} {} L {} {} {arc2} {} {y2} L {x2} {y2}",
                num(line_x - radius),
                num(line_x),
                num(p1.y - offset),
                num(line_x),
                num(p2.y + radius),
                num(line_x + offset)
            ),
            "BT" => {
                start_color = true;
                format!(
                    "M {x1} {y1} L {} {y1} {arc2} {} {} L {} {} {arc} {} {y2} L {x2} {y2}",
                    num(line_x + radius),
                    num(line_x),
                    num(p1.y - offset),
                    num(line_x),
                    num(p2.y + radius),
                    num(line_x - offset)
                )
            }
            _ if p1.y < p2.y => format!(
                "M {x1} {y1} L {x1} {} {arc} {} {} L {} {} {arc2} {x2} {} L {x2} {y2}",
                num(line_y - radius),
                num(p1.x + offset),
                num(line_y),
                num(p2.x - radius),
                num(line_y),
                num(line_y + offset)
            ),
            _ => {
                start_color = true;
                format!(
                    "M {x1} {y1} L {x1} {} {arc2} {} {} L {} {} {arc} {x2} {} L {x2} {y2}",
                    num(line_y + radius),
                    num(p1.x + offset),
                    num(line_y),
                    num(p2.x - radius),
                    num(line_y),
                    num(line_y - offset)
                )
            }
        };
        (line_def, start_color)
    }

    /// The direct arrow path with one bend (`None`: Mermaid's
    /// "Line definition not found").
    fn direct_path(&self, p1: Pos, p2: Pos, merge_other: bool) -> Option<String> {
        let (x1, y1, x2, y2) = (num(p1.x), num(p1.y), num(p2.x), num(p2.y));
        let arc = "A 20 20, 0, 0, 0,";
        let arc2 = "A 20 20, 0, 0, 1,";
        let (radius, offset) = (20.0, 20.0);
        let mut def = None;
        match self.dir.as_str() {
            "TB" | "BT" => {
                let tb = self.dir == "TB";
                // TB: the bend below the start; BT: above it.
                let sign = if tb { 1.0 } else { -1.0 };
                if p1.x < p2.x {
                    def = Some(if merge_other {
                        format!(
                            "M {x1} {y1} L {x1} {} {} {} {y2} L {x2} {y2}",
                            num(p2.y - sign * radius),
                            if tb { arc } else { arc2 },
                            num(p1.x + offset)
                        )
                    } else {
                        format!(
                            "M {x1} {y1} L {} {y1} {} {x2} {} L {x2} {y2}",
                            num(p2.x - radius),
                            if tb { arc2 } else { arc },
                            num(p1.y + sign * offset)
                        )
                    });
                }
                if p1.x > p2.x {
                    def = Some(if merge_other {
                        format!(
                            "M {x1} {y1} L {x1} {} {} {} {y2} L {x2} {y2}",
                            num(p2.y - sign * radius),
                            if tb { arc2 } else { arc },
                            num(p1.x - offset)
                        )
                    } else {
                        format!(
                            "M {x1} {y1} L {} {y1} {} {x2} {} L {x2} {y2}",
                            num(p2.x + radius),
                            if tb { arc } else { arc2 },
                            num(p1.y + sign * offset)
                        )
                    });
                }
                if p1.x == p2.x {
                    def = Some(format!("M {x1} {y1} L {x2} {y2}"));
                }
            }
            _ => {
                if p1.y < p2.y {
                    def = Some(if merge_other {
                        format!("M {x1} {y1} L {} {y1} {arc2} {x2} {} L {x2} {y2}", num(p2.x - radius), num(p1.y + offset))
                    } else {
                        format!("M {x1} {y1} L {x1} {} {arc} {} {y2} L {x2} {y2}", num(p2.y - radius), num(p1.x + offset))
                    });
                }
                if p1.y > p2.y {
                    def = Some(if merge_other {
                        format!("M {x1} {y1} L {} {y1} {arc} {x2} {} L {x2} {y2}", num(p2.x - radius), num(p1.y - offset))
                    } else {
                        format!("M {x1} {y1} L {x1} {} {arc2} {} {y2} L {x2} {y2}", num(p2.y + radius), num(p1.x + offset))
                    });
                }
                if p1.y == p2.y {
                    def = Some(format!("M {x1} {y1} L {x2} {y2}"));
                }
            }
        }
        def
    }
}

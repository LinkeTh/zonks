//! zonks' commit and lane pitches: Mermaid's fixed spacing, grown where
//! labels and tags would collide
//! ([`crate::config::zonks_defaults::git_commit_pitch`],
//! [`crate::config::zonks_defaults::git_lane_pitch`]).

use super::{LAYOUT_OFFSET, PX, PY, Renderer, TextInfo, TextKind, redux_geometry};
use crate::config::zonks_defaults::{GIT_LABEL_GAP, git_commit_pitch};
use crate::diagrams::git::db::{CHERRY_PICK, Commit, MERGE};
use anyhow::Result;
use std::collections::HashMap;

/// How far a tag's polygon reaches left of its text (`drawCommitTags`):
/// its notch starts `LAYOUT_OFFSET + PX / 2` left of the box, which reaches
/// `PX` past the text on both sides.
const TAG_NOTCH: f64 = LAYOUT_OFFSET + PX / 2.0;

/// A commit bullet's radius (the redux themes draw smaller ones).
const BULLET_RADIUS: f64 = 10.0;

/// The room a lane keeps below a commit label hanging over it: the next
/// lane's commit bullet and [`GIT_LABEL_GAP`].
const LANE_CLEARANCE: f64 = BULLET_RADIUS + GIT_LABEL_GAP;

impl Renderer<'_> {
    /// Whether `drawCommitLabel` draws `commit`'s label.
    pub(super) fn shows_label(&self, commit: &Commit) -> bool {
        commit.kind != CHERRY_PICK && (commit.custom_id || commit.kind != MERGE) && self.conf.show_commit_label
    }

    /// The text of `commit`'s label (`drawCommitLabel`), to measure.
    pub(super) fn commit_label_info(&self, commit: &Commit) -> Result<TextInfo> {
        Ok(TextInfo {
            kind: TextKind::Plain(commit.id.clone()),
            size: self.label_size("commitLabelFontSize"),
            weight: self.commit_label_weight()?,
            middle: false,
        })
    }

    /// The step between two commits along the branches (Mermaid's
    /// `COMMIT_STEP` 40, a pitch of 50 with `LAYOUT_OFFSET`): in a left to
    /// right graph grown until the tags, and unrotated commit labels, of
    /// two consecutive commits on one branch do not overlap, where the cap
    /// lets them ([`git_commit_pitch`]; tags and
    /// labels of different branches lie at different heights). Each commit
    /// has a column of its own, so two commits `k` places apart in commit
    /// order share `k` pitches; with `parallelCommits`, where columns
    /// follow the parents, they count as one pitch apart. The vertical
    /// directions keep Mermaid's step: their labels and tags sit beside the
    /// commits.
    pub(super) fn grown_commit_step(&self, commits: &[&Commit]) -> Result<f64> {
        let mermaid = super::COMMIT_STEP;
        if self.vertical() {
            return Ok(mermaid);
        }
        let mut sorted = commits.to_vec();
        sorted.sort_by_key(|c| c.seq);
        // The last commit with a tag or label on each branch: its place in
        // commit order and how far it reaches right.
        let mut last: HashMap<&str, (usize, f64)> = HashMap::new();
        let mut needs = vec![];
        for (at, commit) in sorted.iter().enumerate() {
            let Some((left, right)) = self.commit_extent(commit)? else {
                continue;
            };
            if let Some((before, reach)) = last.get(commit.branch.as_str()) {
                let apart = if self.conf.parallel_commits { 1.0 } else { (at - before) as f64 };
                needs.push((reach + left + GIT_LABEL_GAP) / apart);
            }
            last.insert(&commit.branch, (at, right));
        }
        Ok(git_commit_pitch(mermaid + LAYOUT_OFFSET, needs) - LAYOUT_OFFSET)
    }

    /// How far `commit`'s widest tag or unrotated label reaches left and
    /// right of it, in a left to right graph; `None` without either.
    fn commit_extent(&self, commit: &Commit) -> Result<Option<(f64, f64)>> {
        let mut extent: Option<(f64, f64)> = None;
        let mut widen = |left: f64, right: f64| {
            let (l, r) = extent.get_or_insert((0.0, 0.0));
            *l = l.max(left);
            *r = r.max(right);
        };
        let tag_size = self.label_size("tagLabelFontSize");
        for tag in &commit.tags {
            let info = TextInfo {
                kind: TextKind::Plain(tag.clone()),
                size: tag_size,
                weight: 400,
                middle: false,
            };
            let w = self.text_bounds(&info, 0.0, 0.0)?.w;
            widen(w / 2.0 + TAG_NOTCH, w / 2.0 + PX);
        }
        if !self.conf.rotate_commit_label && self.shows_label(commit) {
            let half = self.text_bounds(&self.commit_label_info(commit)?, 0.0, 25.0)?.w / 2.0 + PY;
            widen(half, half);
        }
        Ok(extent)
    }

    /// How far below its commit each branch's lowest commit label reaches
    /// in a left to right graph, by branch (only branches with labels).
    pub(super) fn label_drops(&self, commits: &[&Commit]) -> Result<HashMap<String, f64>> {
        let mut drops: HashMap<String, f64> = HashMap::new();
        if self.vertical() {
            return Ok(drops);
        }
        let s = std::f64::consts::FRAC_1_SQRT_2;
        for commit in commits.iter().filter(|c| self.shows_label(c)) {
            let b = self.text_bounds(&self.commit_label_info(commit)?, 0.0, 25.0)?;
            let (bw, bh) = (b.w, b.h);
            // The background's bottom (`y + 13.5`, `bh + 2 PY` high) or the
            // text's, whichever is lower.
            let bottom = (13.5 + bh + 2.0 * PY).max(b.y + b.h);
            let drop = if self.conf.rotate_commit_label {
                // `translate(rx, ry) rotate(-45, pos, y)`: the bottom left
                // corner (`LAYOUT_OFFSET − PY − bw/2` from the commit) is
                // the lowest.
                let ry = 10.0 + (bw / 25.0) * 8.5;
                ry + s * (bw / 2.0 - (LAYOUT_OFFSET - PY) + bottom)
            } else {
                bottom
            };
            let entry = drops.entry(commit.branch.clone()).or_insert(0.0);
            *entry = entry.max(drop);
        }
        Ok(drops)
    }

    /// The pitch a lane needs (before [`git_lane_pitch`]'s cap): left to
    /// right, room for its lowest label (`drop`) above the next lane's
    /// bullets; top to bottom or bottom to top, room for its branch label
    /// box beside the next one (`w`, `next`: their text widths).
    ///
    /// [`git_lane_pitch`]: crate::config::zonks_defaults::git_lane_pitch
    pub(super) fn lane_needs(&self, drop: Option<f64>, w: f64, next: Option<f64>) -> f64 {
        if self.vertical() {
            // `drawBranches`: a box from `pos − bw/2 − 10`, `bw + 18 +
            // pad_x` wide (redux: shifted by `−pad_x/2 − 3`).
            let pad_x = if redux_geometry(&self.theme) { 16.0 } else { 0.0 };
            next.map_or(0.0, |next| (w + next) / 2.0 + 18.0 + pad_x + GIT_LABEL_GAP)
        } else {
            drop.map_or(0.0, |drop| drop + LANE_CLEARANCE)
        }
    }
}

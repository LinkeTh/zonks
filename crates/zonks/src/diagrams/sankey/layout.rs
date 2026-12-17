//! d3-sankey 0.12.3's layout: depths, layers, breadths and the relaxation
//! of the node positions, then the link breadths.

use super::{Align, Link, Node, sum};
use anyhow::{Context, Result, ensure};

/// d3-sankey's `sankey()` with Mermaid's settings (`iterations` 6, no node
/// or link sort).
pub(super) struct Sankey {
    pub(super) nodes: Vec<Node>,
    pub(super) links: Vec<Link>,
    pub(super) x0: f64,
    pub(super) y0: f64,
    pub(super) x1: f64,
    pub(super) y1: f64,
    pub(super) dx: f64,
    pub(super) dy: f64,
    pub(super) py: f64,
    pub(super) align: Align,
}

impl Sankey {
    /// The layout up to the node layers (`computeNodeLinks`,
    /// `computeNodeValues`, `computeNodeDepths`/`Heights` and
    /// `computeNodeLayers`): the columns, which depend on neither the
    /// extent's height nor the node padding. [`Self::finish`] completes it.
    pub(super) fn columns(&mut self) -> Result<Vec<Vec<usize>>> {
        // `computeNodeLinks`.
        for (i, l) in self.links.iter().enumerate() {
            self.nodes[l.source].source_links.push(i);
            self.nodes[l.target].target_links.push(i);
        }
        // `computeNodeValues`.
        for n in &mut self.nodes {
            let out = sum(n.source_links.iter().map(|&l| self.links[l].value));
            let inc = sum(n.target_links.iter().map(|&l| self.links[l].value));
            n.value = out.max(inc);
        }
        self.depths_and_heights()?;
        self.layers()
    }

    /// The rest of the layout over [`Self::columns`]' result: the node
    /// breadths, then the link breadths.
    pub(super) fn finish(&mut self, mut columns: Vec<Vec<usize>>) -> Result<()> {
        self.breadths(&mut columns)?;
        // `computeLinkBreadths`.
        for n in &self.nodes {
            let (mut y0, mut y1) = (n.y0, n.y0);
            for &l in &n.source_links {
                let w = self.links[l].width;
                self.links[l].y0 = y0 + w / 2.0;
                y0 += w;
            }
            for &l in &n.target_links {
                let w = self.links[l].width;
                self.links[l].y1 = y1 + w / 2.0;
                y1 += w;
            }
        }
        Ok(())
    }

    /// Longest path from a source and to a sink, without changing node or link order.
    fn depths_and_heights(&mut self) -> Result<()> {
        let mut remaining: Vec<_> = self.nodes.iter().map(|n| n.target_links.len()).collect();
        let mut order: Vec<_> = (0..self.nodes.len()).filter(|&i| remaining[i] == 0).collect();
        let mut cursor = 0;
        while let Some(&i) = order.get(cursor) {
            let next_depth = self.nodes[i].depth + 1;
            for j in 0..self.nodes[i].source_links.len() {
                let t = self.links[self.nodes[i].source_links[j]].target;
                self.nodes[t].depth = self.nodes[t].depth.max(next_depth);
                remaining[t] -= 1;
                if remaining[t] == 0 {
                    order.push(t);
                }
            }
            cursor += 1;
        }
        ensure!(order.len() == self.nodes.len(), "circular link");
        for &i in order.iter().rev() {
            self.nodes[i].height = self.nodes[i]
                .source_links
                .iter()
                .map(|&l| self.nodes[self.links[l].target].height + 1)
                .max()
                .unwrap_or(0);
        }
        Ok(())
    }

    fn align_of(&self, node: &Node, n: usize) -> f64 {
        match self.align {
            Align::Left => node.depth as f64,
            Align::Right => n as f64 - 1.0 - node.height as f64,
            Align::Justify => {
                if node.source_links.is_empty() {
                    n as f64 - 1.0
                } else {
                    node.depth as f64
                }
            }
            Align::Center => {
                if !node.target_links.is_empty() {
                    node.depth as f64
                } else if !node.source_links.is_empty() {
                    node.source_links
                        .iter()
                        .map(|&l| self.nodes[self.links[l].target].depth)
                        .min()
                        .map_or(f64::NAN, |d| d as f64)
                        - 1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// `computeNodeLayers`.
    fn layers(&mut self) -> Result<Vec<Vec<usize>>> {
        let x = self.nodes.iter().map(|n| n.depth).max().context("no nodes")? + 1;
        let kx = (self.x1 - self.x0 - self.dx) / (x as f64 - 1.0);
        let mut columns: Vec<Vec<usize>> = vec![vec![]; x];
        for i in 0..self.nodes.len() {
            let a = self.align_of(&self.nodes[i], x).floor();
            // `Math.max(0, Math.min(x - 1, Math.floor(...)))`.
            ensure!(!a.is_nan(), "NaN Sankey layers are not implemented");
            let layer = a.min(x as f64 - 1.0).max(0.0) as usize;
            let n = &mut self.nodes[i];
            n.layer = layer;
            n.x0 = self.x0 + layer as f64 * kx;
            n.x1 = n.x0 + self.dx;
            columns[layer].push(i);
        }
        // `columns` with a hole: d3's `min(columns, c => c.length …)` throws.
        ensure!(
            columns.iter().all(|c| !c.is_empty()),
            "Cannot read properties of undefined (reading 'length')"
        );
        Ok(columns)
    }

    /// `computeNodeBreadths`.
    fn breadths(&mut self, columns: &mut [Vec<usize>]) -> Result<()> {
        let longest = columns.iter().map(Vec::len).max().unwrap_or(0);
        self.py = self.dy.min((self.y1 - self.y0) / (longest as f64 - 1.0));
        self.initialize(columns);
        for i in 0..6 {
            let alpha = zonks_num::math::pow(0.99, f64::from(i));
            let beta = (1.0 - alpha).max(f64::from(i + 1) / 6.0);
            self.relax_right_to_left(columns, alpha, beta);
            self.relax_left_to_right(columns, alpha, beta);
        }
        Ok(())
    }

    /// `initializeNodeBreadths`.
    fn initialize(&mut self, columns: &[Vec<usize>]) {
        // d3's `min` skips NaN.
        let ky = columns
            .iter()
            .map(|c| (self.y1 - self.y0 - (c.len() as f64 - 1.0) * self.py) / sum(c.iter().map(|&n| self.nodes[n].value)))
            .filter(|v| !v.is_nan())
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v))));
        // All columns without flow: d3's `ky` is Infinity (or `undefined`)
        // and every breadth NaN, which draws nothing. zonks draws
        // zero-height nodes, spread over the column, instead.
        let ky = ky.filter(|k| k.is_finite()).unwrap_or(0.0);
        for nodes in columns {
            let mut y = self.y0;
            for &n in nodes {
                let node = &mut self.nodes[n];
                node.y0 = y;
                node.y1 = y + node.value * ky;
                y = node.y1 + self.py;
                for &l in &node.source_links {
                    self.links[l].width = self.links[l].value * ky;
                }
            }
            let y = (self.y1 - y + self.py) / (nodes.len() as f64 + 1.0);
            for (i, &n) in nodes.iter().enumerate() {
                self.nodes[n].y0 += y * (i as f64 + 1.0);
                self.nodes[n].y1 += y * (i as f64 + 1.0);
            }
            for &n in nodes {
                self.sort_links_of(n);
            }
        }
    }

    /// `reorderLinks` for one node: its source links by target breadth and
    /// its target links by source breadth (stable, ties by index).
    fn sort_links_of(&mut self, n: usize) {
        let mut s = std::mem::take(&mut self.nodes[n].source_links);
        s.sort_by(|&a, &b| self.by_breadth(self.links[a].target, self.links[b].target, a, b));
        self.nodes[n].source_links = s;
        let mut t = std::mem::take(&mut self.nodes[n].target_links);
        t.sort_by(|&a, &b| self.by_breadth(self.links[a].source, self.links[b].source, a, b));
        self.nodes[n].target_links = t;
    }

    /// `ascendingBreadth(a, b) || a.index - b.index`.
    fn by_breadth(&self, na: usize, nb: usize, la: usize, lb: usize) -> std::cmp::Ordering {
        let d = self.nodes[na].y0 - self.nodes[nb].y0;
        if d != 0.0 && !d.is_nan() {
            return if d < 0.0 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
        la.cmp(&lb)
    }

    /// `reorderNodeLinks`.
    fn reorder_node_links(&mut self, n: usize) {
        for i in 0..self.nodes[n].target_links.len() {
            let l = self.nodes[n].target_links[i];
            let s = self.links[l].source;
            let mut v = std::mem::take(&mut self.nodes[s].source_links);
            v.sort_by(|&a, &b| self.by_breadth(self.links[a].target, self.links[b].target, a, b));
            self.nodes[s].source_links = v;
        }
        for i in 0..self.nodes[n].source_links.len() {
            let l = self.nodes[n].source_links[i];
            let t = self.links[l].target;
            let mut v = std::mem::take(&mut self.nodes[t].target_links);
            v.sort_by(|&a, &b| self.by_breadth(self.links[a].source, self.links[b].source, a, b));
            self.nodes[t].target_links = v;
        }
    }

    fn sort_column(&self, column: &mut [usize]) {
        // `column.sort(ascendingBreadth)`: NaN differences compare equal.
        column.sort_by(|&a, &b| {
            let d = self.nodes[a].y0 - self.nodes[b].y0;
            if d < 0.0 {
                std::cmp::Ordering::Less
            } else if d > 0.0 {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
    }

    #[expect(clippy::needless_range_loop)]
    fn relax_left_to_right(&mut self, columns: &mut [Vec<usize>], alpha: f64, beta: f64) {
        for i in 1..columns.len() {
            for &target in &columns[i] {
                let (mut y, mut w) = (0.0, 0.0);
                for &l in &self.nodes[target].target_links {
                    let source = self.links[l].source;
                    let v = self.links[l].value * (self.nodes[target].layer as f64 - self.nodes[source].layer as f64);
                    y += self.target_top(source, target) * v;
                    w += v;
                }
                // `!(w > 0)`: also NaN.
                if w.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
                    continue;
                }
                let dy = (y / w - self.nodes[target].y0) * alpha;
                self.nodes[target].y0 += dy;
                self.nodes[target].y1 += dy;
                self.reorder_node_links(target);
            }
            let mut column = std::mem::take(&mut columns[i]);
            self.sort_column(&mut column);
            self.resolve_collisions(&column, beta);
            columns[i] = column;
        }
    }

    fn relax_right_to_left(&mut self, columns: &mut [Vec<usize>], alpha: f64, beta: f64) {
        let n = columns.len();
        for i in (0..n.saturating_sub(1)).rev() {
            for &source in &columns[i] {
                let (mut y, mut w) = (0.0, 0.0);
                for &l in &self.nodes[source].source_links {
                    let target = self.links[l].target;
                    let v = self.links[l].value * (self.nodes[target].layer as f64 - self.nodes[source].layer as f64);
                    y += self.source_top(source, target) * v;
                    w += v;
                }
                // `!(w > 0)`: also NaN.
                if w.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
                    continue;
                }
                let dy = (y / w - self.nodes[source].y0) * alpha;
                self.nodes[source].y0 += dy;
                self.nodes[source].y1 += dy;
                self.reorder_node_links(source);
            }
            let mut column = std::mem::take(&mut columns[i]);
            self.sort_column(&mut column);
            self.resolve_collisions(&column, beta);
            columns[i] = column;
        }
    }

    fn resolve_collisions(&mut self, nodes: &[usize], alpha: f64) {
        let i = nodes.len() >> 1;
        let subject = nodes[i];
        let (sy0, sy1) = (self.nodes[subject].y0, self.nodes[subject].y1);
        self.bottom_to_top(nodes, sy0 - self.py, i as isize - 1, alpha);
        self.top_to_bottom(nodes, sy1 + self.py, i + 1, alpha);
        self.bottom_to_top(nodes, self.y1, nodes.len() as isize - 1, alpha);
        self.top_to_bottom(nodes, self.y0, 0, alpha);
    }

    fn top_to_bottom(&mut self, nodes: &[usize], mut y: f64, from: usize, alpha: f64) {
        for &n in nodes.iter().skip(from) {
            let node = &mut self.nodes[n];
            let dy = (y - node.y0) * alpha;
            if dy > 1e-6 {
                node.y0 += dy;
                node.y1 += dy;
            }
            y = node.y1 + self.py;
        }
    }

    fn bottom_to_top(&mut self, nodes: &[usize], mut y: f64, from: isize, alpha: f64) {
        let mut i = from;
        while i >= 0 {
            let node = &mut self.nodes[nodes[i as usize]];
            let dy = (node.y1 - y) * alpha;
            if dy > 1e-6 {
                node.y0 -= dy;
                node.y1 -= dy;
            }
            y = node.y0 - self.py;
            i -= 1;
        }
    }

    /// `targetTop(source, target)`.
    fn target_top(&self, source: usize, target: usize) -> f64 {
        let s = &self.nodes[source];
        let mut y = s.y0 - (s.source_links.len() as f64 - 1.0) * self.py / 2.0;
        for &l in &s.source_links {
            if self.links[l].target == target {
                break;
            }
            y += self.links[l].width + self.py;
        }
        for &l in &self.nodes[target].target_links {
            if self.links[l].source == source {
                break;
            }
            y -= self.links[l].width;
        }
        y
    }

    /// `sourceTop(source, target)`.
    fn source_top(&self, source: usize, target: usize) -> f64 {
        let t = &self.nodes[target];
        let mut y = t.y0 - (t.target_links.len() as f64 - 1.0) * self.py / 2.0;
        for &l in &t.target_links {
            if self.links[l].source == source {
                break;
            }
            y += self.links[l].width + self.py;
        }
        for &l in &self.nodes[source].source_links {
            if self.links[l].target == target {
                break;
            }
            y -= self.links[l].width;
        }
        y
    }
}

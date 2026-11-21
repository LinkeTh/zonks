//! Mermaid's `tidy-tree` layout (`@mermaid-js/layout-tidy-tree`): the root's
//! children alternate between a left and a right tree, each laid out by
//! `non-layered-tidy-tree-layout` (van der Ploeg's algorithm, transposed so
//! depth runs horizontally), then joined around the root; edges run
//! through a shifted point beside each end.
use crate::diagrams::graph::placed::P;
use anyhow::{Context, Result};

/// A node to lay out: id, measured group box and shape.
pub(crate) struct Input<'a> {
    pub(crate) id: &'a str,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) shape: &'a str,
}

/// `algorithm.js`'s `Tree`, in an arena.
#[derive(Clone)]
struct Tree {
    w: f64,
    h: f64,
    y: f64,
    c: Vec<usize>,
    x: f64,
    prelim: f64,
    modv: f64,
    shift: f64,
    change: f64,
    tl: Option<usize>,
    tr: Option<usize>,
    el: usize,
    er: usize,
    msel: f64,
    mser: f64,
}

struct Iyl {
    low_y: f64,
    index: usize,
    next: Option<Box<Iyl>>,
}

struct Arena {
    t: Vec<Tree>,
}

impl Arena {
    fn cs(&self, i: usize) -> usize {
        self.t[i].c.len()
    }
    fn bottom(&self, i: usize) -> f64 {
        self.t[i].y + self.t[i].h
    }
    fn set_extremes(&mut self, i: usize) {
        if self.cs(i) == 0 {
            self.t[i].el = i;
            self.t[i].er = i;
            self.t[i].msel = 0.0;
            self.t[i].mser = 0.0;
        } else {
            let first = self.t[i].c[0];
            let last = *self.t[i].c.last().expect("children");
            self.t[i].el = self.t[first].el;
            self.t[i].msel = self.t[first].msel;
            self.t[i].er = self.t[last].er;
            self.t[i].mser = self.t[last].mser;
        }
    }
    fn distribute_extra(&mut self, tree: usize, i: usize, si: usize, distance: f64) {
        if si + 1 != i {
            let nr = (i - si) as f64;
            let c = self.t[tree].c.clone();
            self.t[c[si + 1]].shift += distance / nr;
            self.t[c[i]].shift -= distance / nr;
            self.t[c[i]].change -= distance - distance / nr;
        }
    }
    fn move_subtree(&mut self, tree: usize, i: usize, si: usize, distance: f64) {
        let ci = self.t[tree].c[i];
        self.t[ci].modv += distance;
        self.t[ci].msel += distance;
        self.t[ci].mser += distance;
        self.distribute_extra(tree, i, si, distance);
    }
    fn next_left(&self, i: usize) -> Option<usize> {
        if self.cs(i) == 0 { self.t[i].tl } else { Some(self.t[i].c[0]) }
    }
    fn next_right(&self, i: usize) -> Option<usize> {
        if self.cs(i) == 0 { self.t[i].tr } else { self.t[i].c.last().copied() }
    }
    fn set_left_thread(&mut self, tree: usize, i: usize, cl: usize, modsumcl: f64) {
        let c0 = self.t[tree].c[0];
        let ci = self.t[tree].c[i];
        let li = self.t[c0].el;
        self.t[li].tl = Some(cl);
        let diff = modsumcl - self.t[cl].modv - self.t[c0].msel;
        self.t[li].modv += diff;
        self.t[li].prelim -= diff;
        self.t[c0].el = self.t[ci].el;
        self.t[c0].msel = self.t[ci].msel;
    }
    fn set_right_thread(&mut self, tree: usize, i: usize, sr: usize, modsumsr: f64) {
        let ci = self.t[tree].c[i];
        let cp = self.t[tree].c[i - 1];
        let ri = self.t[ci].er;
        self.t[ri].tr = Some(sr);
        let diff = modsumsr - self.t[sr].modv - self.t[ci].mser;
        self.t[ri].modv += diff;
        self.t[ri].prelim -= diff;
        self.t[ci].er = self.t[cp].er;
        self.t[ci].mser = self.t[cp].mser;
    }
    fn seperate(&mut self, tree: usize, i: usize, mut ih: &Iyl) {
        let mut sr = Some(self.t[tree].c[i - 1]);
        let mut mssr = self.t[sr.expect("sr")].modv;
        let mut cl = Some(self.t[tree].c[i]);
        let mut mscl = self.t[cl.expect("cl")].modv;
        while let (Some(s), Some(c)) = (sr, cl) {
            if self.bottom(s) > ih.low_y
                && let Some(next) = ih.next.as_deref()
            {
                ih = next;
            }
            let distance = mssr + self.t[s].prelim + self.t[s].w - (mscl + self.t[c].prelim);
            if distance > 0.0 {
                mscl += distance;
                self.move_subtree(tree, i, ih.index, distance);
            }
            let sy = self.bottom(s);
            let cy = self.bottom(c);
            if sy <= cy {
                sr = self.next_right(s);
                if let Some(s) = sr {
                    mssr += self.t[s].modv;
                }
            }
            if sy >= cy {
                cl = self.next_left(c);
                if let Some(c) = cl {
                    mscl += self.t[c].modv;
                }
            }
        }
        match (sr, cl) {
            (None, Some(c)) => self.set_left_thread(tree, i, c, mscl),
            (Some(s), None) => self.set_right_thread(tree, i, s, mssr),
            _ => {}
        }
    }
    fn position_root(&mut self, tree: usize) {
        let c0 = self.t[tree].c[0];
        let cl = *self.t[tree].c.last().expect("children");
        self.t[tree].prelim = (self.t[c0].prelim + self.t[c0].modv + self.t[cl].modv + self.t[cl].prelim + self.t[cl].w) / 2.0 - self.t[tree].w / 2.0;
    }
    fn first_walk(&mut self, tree: usize) {
        if self.cs(tree) == 0 {
            self.set_extremes(tree);
            return;
        }
        let c0 = self.t[tree].c[0];
        self.first_walk(c0);
        let mut ih = update_iyl(self.bottom(self.t[c0].el), 0, None);
        for i in 1..self.cs(tree) {
            let ci = self.t[tree].c[i];
            self.first_walk(ci);
            let min_y = self.bottom(self.t[ci].er);
            self.seperate(tree, i, &ih);
            ih = update_iyl(min_y, i, Some(Box::new(ih)));
        }
        self.position_root(tree);
        self.set_extremes(tree);
    }
    fn add_child_spacing(&mut self, tree: usize) {
        let (mut d, mut modsumdelta) = (0.0, 0.0);
        for k in 0..self.cs(tree) {
            let c = self.t[tree].c[k];
            d += self.t[c].shift;
            modsumdelta += d + self.t[c].change;
            self.t[c].modv += modsumdelta;
        }
    }
    fn second_walk(&mut self, tree: usize, mut modsum: f64) {
        modsum += self.t[tree].modv;
        self.t[tree].x = self.t[tree].prelim + modsum;
        self.add_child_spacing(tree);
        for k in 0..self.cs(tree) {
            let c = self.t[tree].c[k];
            self.second_walk(c, modsum);
        }
    }
}

fn update_iyl(min_y: f64, i: usize, mut ih: Option<Box<Iyl>>) -> Iyl {
    while let Some(h) = ih.take() {
        if min_y >= h.low_y {
            ih = h.next;
        } else {
            ih = Some(h);
            break;
        }
    }
    Iyl {
        low_y: min_y,
        index: i,
        next: ih,
    }
}

/// A tree node to lay out (`treeData`): its box and children, with the
/// original node index (`None` for the virtual root).
struct TreeData {
    node: Option<usize>,
    width: f64,
    height: f64,
    children: Vec<TreeData>,
    x: f64,
    y: f64,
}

const GAP: f64 = 20.0;
const BOTTOM_PADDING: f64 = 40.0;

/// `Layout.layout(treeData)` with `BoundingBox(20, 40)`.
fn layout_tree(data: &mut TreeData) {
    let mut arena = Arena { t: vec![] };
    fn convert(arena: &mut Arena, d: &TreeData, y: f64) -> usize {
        let (w, h) = (d.width + GAP, d.height + BOTTOM_PADDING);
        let children: Vec<usize> = d.children.iter().map(|c| convert(arena, c, y + h)).collect();
        arena.t.push(Tree {
            w,
            h,
            y,
            c: children,
            x: 0.0,
            prelim: 0.0,
            modv: 0.0,
            shift: 0.0,
            change: 0.0,
            tl: None,
            tr: None,
            el: 0,
            er: 0,
            msel: 0.0,
            mser: 0.0,
        });
        arena.t.len() - 1
    }
    let root = convert(&mut arena, data, 0.0);
    arena.first_walk(root);
    arena.second_walk(root, 0.0);
    fn assign(arena: &Arena, t: usize, d: &mut TreeData) {
        d.x = arena.t[t].x + GAP / 2.0;
        d.y = arena.t[t].y;
        for (k, child) in d.children.iter_mut().enumerate() {
            assign(arena, arena.t[t].c[k], child);
        }
    }
    assign(&arena, root, data);
}

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Root,
    Left,
    Right,
}

struct Positioned {
    node: usize,
    x: f64,
    y: f64,
    section: Section,
}

/// The node centres (in input order) and each edge's points.
pub(crate) fn layout(nodes: &[Input], edges: &[(String, String)]) -> Result<(Vec<P>, Vec<Vec<P>>)> {
    anyhow::ensure!(!nodes.is_empty(), "No nodes found in layout data");
    let index = |id: &str| nodes.iter().position(|n| n.id == id);
    let mut children: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    let mut has_parent = vec![false; nodes.len()];
    for (s, t) in edges {
        if let (Some(p), Some(c)) = (index(s), index(t)) {
            children[p].push(c);
            has_parent[c] = true;
        }
    }
    let root = (0..nodes.len()).find(|&i| !has_parent[i]).unwrap_or(0);
    // `convertNodeToTidyTreeTransposed`: width and height swap.
    fn transposed(nodes: &[Input], children: &[Vec<usize>], i: usize) -> TreeData {
        TreeData {
            node: Some(i),
            width: nodes[i].height,
            height: nodes[i].width,
            children: children[i].iter().map(|&c| transposed(nodes, children, c)).collect(),
            x: 0.0,
            y: 0.0,
        }
    }
    let (mut left, mut right) = (vec![], vec![]);
    for (k, &c) in children[root].iter().enumerate() {
        if k % 2 == 0 { left.push(c) } else { right.push(c) }
    }
    let subtree = |ids: &[usize]| -> Option<TreeData> {
        (!ids.is_empty()).then(|| TreeData {
            node: None,
            width: 1.0,
            height: 1.0,
            children: ids.iter().map(|&c| transposed(nodes, &children, c)).collect(),
            x: 0.0,
            y: 0.0,
        })
    };
    let mut left_tree = subtree(&left);
    let mut right_tree = subtree(&right);
    if let Some(t) = left_tree.as_mut() {
        layout_tree(t);
    }
    if let Some(t) = right_tree.as_mut() {
        layout_tree(t);
    }
    // `combineAndPositionTrees`.
    let spacing = nodes[root].width / 2.0 + 30.0;
    let mut left_nodes = vec![];
    let mut right_nodes = vec![];
    fn place(d: &[TreeData], out: &mut Vec<(usize, f64, f64)>, offset_x: f64, sign: f64) {
        for n in d {
            out.push((n.node.expect("tree node"), offset_x + sign * n.y, n.x));
            place(&n.children, out, offset_x, sign);
        }
    }
    if let Some(t) = &left_tree {
        place(&t.children, &mut left_nodes, -spacing, -1.0);
    }
    if let Some(t) = &right_tree {
        place(&t.children, &mut right_nodes, spacing, 1.0);
    }
    let center = |list: &[(usize, f64, f64)], pick_max: bool| -> f64 {
        if list.is_empty() {
            return 0.0;
        }
        let first = list
            .iter()
            .map(|n| n.1)
            .fold(if pick_max { f64::NEG_INFINITY } else { f64::INFINITY }, |a, b| {
                if pick_max { a.max(b) } else { a.min(b) }
            });
        let level: Vec<_> = list.iter().filter(|n| n.1 == first).collect();
        let min = level.iter().map(|n| n.2 - nodes[n.0].height / 2.0).fold(f64::INFINITY, f64::min);
        let max = level.iter().map(|n| n.2 + nodes[n.0].height / 2.0).fold(f64::NEG_INFINITY, f64::max);
        (min + max) / 2.0
    };
    let left_offset = -center(&left_nodes, true);
    let right_offset = -center(&right_nodes, false);
    let mut positioned = vec![Positioned {
        node: root,
        x: 0.0,
        y: 20.0,
        section: Section::Root,
    }];
    for &(i, x, y) in &left_nodes {
        positioned.push(Positioned {
            node: i,
            x: x - nodes[i].width / 2.0,
            y: y + left_offset + nodes[i].height / 2.0,
            section: Section::Left,
        });
    }
    for &(i, x, y) in &right_nodes {
        positioned.push(Positioned {
            node: i,
            x: x + nodes[i].width / 2.0,
            y: y + right_offset + nodes[i].height / 2.0,
            section: Section::Right,
        });
    }
    let mut centres = vec![P { x: f64::NAN, y: f64::NAN }; nodes.len()];
    for p in &positioned {
        centres[p.node] = P { x: p.x, y: p.y };
    }
    anyhow::ensure!(
        centres.iter().all(|c| !c.x.is_nan()),
        "tidy-tree layouts of nodes outside the root's tree are not implemented"
    );
    // `calculateEdgePositions` (`intersectionShift` 30).
    let shift = 30.0;
    let info = |id: &str| -> Result<&Positioned> {
        let i = index(id).context("edge end")?;
        positioned.iter().find(|p| p.node == i).context("positioned node")
    };
    let mut paths = vec![];
    for (s, t) in edges {
        let (src, tgt) = (info(s)?, info(t)?);
        let (sn, tn) = (&nodes[src.node], &nodes[tgt.node]);
        let round = |shape: &str| matches!(shape, "circle" | "cloud" | "bang");
        let sc = P { x: src.x, y: src.y };
        let tc = P { x: tgt.x, y: tgt.y };
        // The ends as the second pass computes them (`intersection(node,
        // neighbour, centre)`); the first pass's ends are only placeholders,
        // replaced since a beside point always follows the start and
        // precedes the end.
        let end_at = |p: &Positioned, n: &Input, toward: P, centre: P| -> P {
            if round(n.shape) {
                circle_intersection(p.x, p.y, n.width, n.height, toward, centre)
            } else {
                intersection(p.x, p.y, n.width, n.height, toward, centre)
            }
        };
        let (start, end) = (sc, tc);
        let mut points = vec![start];
        let beside = |p: &Positioned, n: &Input, outward: bool| P {
            x: p.x + if outward { n.width / 2.0 + shift } else { -(n.width / 2.0) - shift },
            y: p.y,
        };
        match src.section {
            Section::Left => points.push(beside(src, sn, false)),
            Section::Right => points.push(beside(src, sn, true)),
            Section::Root => match tgt.section {
                Section::Right => points.push(beside(src, sn, true)),
                Section::Left => points.push(beside(src, sn, false)),
                Section::Root => {}
            },
        }
        match tgt.section {
            Section::Left => points.push(beside(tgt, tn, true)),
            Section::Right => points.push(beside(tgt, tn, false)),
            Section::Root => match src.section {
                Section::Right => points.push(beside(tgt, tn, true)),
                Section::Left => points.push(beside(tgt, tn, false)),
                Section::Root => {}
            },
        }
        points.push(end);
        let second = if points.len() > 1 { points[1] } else { tc };
        points[0] = end_at(src, sn, second, sc);
        let len = points.len();
        let second_last = if len > 1 { points[len - 2] } else { sc };
        points[len - 1] = end_at(tgt, tn, second_last, tc);
        paths.push(points);
    }
    Ok((centres, paths))
}

/// `computeCircleEdgeIntersection(circle, lineStart, lineEnd)`.
fn circle_intersection(x: f64, y: f64, w: f64, h: f64, start: P, end: P) -> P {
    let radius = w.min(h) / 2.0;
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length = (dx * dx + dy * dy).sqrt();
    if length == 0.0 {
        return start;
    }
    let (nx, ny) = (dx / length, dy / length);
    P {
        x: x - nx * radius,
        y: y - ny * radius,
    }
}

/// The layout's `intersection(node, outsidePoint, insidePoint)`.
fn intersection(x: f64, y: f64, width: f64, height: f64, outside: P, inside: P) -> P {
    if width == 0.0 || height == 0.0 || width.is_nan() || height.is_nan() {
        return outside;
    }
    // (`r = w ∓ |x - inside.x|` upstream is overwritten on both branches.)
    let w = width / 2.0;
    let h = height / 2.0;
    let q_big = (outside.y - inside.y).abs();
    let r_big = (outside.x - inside.x).abs();
    if (y - outside.y).abs() * w > (x - outside.x).abs() * h {
        let q = if inside.y < outside.y { outside.y - h - y } else { y - h - outside.y };
        let r = r_big * q / q_big;
        let mut res = P {
            x: if inside.x < outside.x { inside.x + r } else { inside.x - r_big + r },
            y: if inside.y < outside.y {
                inside.y + q_big - q
            } else {
                inside.y - q_big + q
            },
        };
        if r == 0.0 {
            res = outside;
        }
        if r_big == 0.0 {
            res.x = outside.x;
        }
        if q_big == 0.0 {
            res.y = outside.y;
        }
        res
    } else {
        let r = if inside.x < outside.x { outside.x - w - x } else { x - w - outside.x };
        let q = q_big * r / r_big;
        let mut px = if inside.x < outside.x {
            inside.x + r_big - r
        } else {
            inside.x - r_big + r
        };
        let mut py = if inside.y < outside.y { inside.y + q } else { inside.y - q };
        if r == 0.0 {
            px = outside.x;
            py = outside.y;
        }
        if r_big == 0.0 {
            px = outside.x;
        }
        if q_big == 0.0 {
            py = outside.y;
        }
        P { x: px, y: py }
    }
}

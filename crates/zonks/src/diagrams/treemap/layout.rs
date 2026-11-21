//! d3-hierarchy: `hierarchy`, `sum`, `sort` and the squarified treemap
//! layout.

use super::{HNode, Item, SECTION_HEADER_HEIGHT, SECTION_INNER_PADDING};
use crate::config::js::number_truthy;
use zonks_num::math::max as js_max;
use zonks_num::math::round as js_round;

/// `treemapDice(row, x0, y0, x1, y1)` (`dice`) or `treemapSlice`.
fn place(h: &mut [HNode], row: &[usize], sum: f64, b: [f64; 4], dice: bool) {
    let [x0, y0, x1, y1] = b;
    let span = if dice { x1 - x0 } else { y1 - y0 };
    // `parent.value && span / parent.value`.
    let k = if number_truthy(sum) { span / sum } else { sum };
    let mut at = if dice { x0 } else { y0 };
    for &c in row {
        if dice {
            h[c].y0 = y0;
            h[c].y1 = y1;
            h[c].x0 = at;
            at += h[c].value * k;
            h[c].x1 = at;
        } else {
            h[c].x0 = x0;
            h[c].x1 = x1;
            h[c].y0 = at;
            at += h[c].value * k;
            h[c].y1 = at;
        }
    }
}

/// `squarifyRatio(phi, parent, x0, y0, x1, y1)`.
fn squarify(h: &mut [HNode], parent: usize, mut x0: f64, mut y0: f64, x1: f64, y1: f64) {
    let ratio = (1.0 + 5.0_f64.sqrt()) / 2.0;
    let nodes = h[parent].children.clone();
    let n = nodes.len();
    let mut value = h[parent].value;
    let (mut i0, mut i1) = (0, 0);
    while i0 < n {
        let (dx, dy) = (x1 - x0, y1 - y0);
        // `do sumValue = nodes[i1++].value; while (!sumValue && i1 < n)`.
        let mut sum;
        loop {
            sum = h[nodes[i1]].value;
            i1 += 1;
            if number_truthy(sum) || i1 >= n {
                break;
            }
        }
        let (mut min, mut max) = (sum, sum);
        let alpha = js_max(dy / dx, dx / dy) / (value * ratio);
        let mut beta = sum * sum * alpha;
        let mut min_ratio = js_max(max / beta, beta / min);
        while i1 < n {
            let v = h[nodes[i1]].value;
            sum += v;
            if v < min {
                min = v;
            }
            if v > max {
                max = v;
            }
            beta = sum * sum * alpha;
            let new_ratio = js_max(max / beta, beta / min);
            if new_ratio > min_ratio {
                sum -= v;
                break;
            }
            min_ratio = new_ratio;
            i1 += 1;
        }
        let row: Vec<usize> = nodes[i0..i1].to_vec();
        // The arguments evaluate left to right: the old edge, then the
        // advanced one.
        if dx < dy {
            let top = y0;
            let bottom = if number_truthy(value) {
                y0 += dy * sum / value;
                y0
            } else {
                y1
            };
            place(h, &row, sum, [x0, top, x1, bottom], true);
        } else {
            let left = x0;
            let right = if number_truthy(value) {
                x0 += dx * sum / value;
                x0
            } else {
                x1
            };
            place(h, &row, sum, [left, y0, right, y1], false);
        }
        value -= sum;
        i0 = i1;
    }
}

/// `treemap()` with Mermaid's paddings, `round(true)`, over `h` (root 0).
pub(super) fn layout(h: &mut [HNode], width: f64, height: f64, inner: f64) {
    h[0].x0 = 0.0;
    h[0].y0 = 0.0;
    h[0].x1 = width;
    h[0].y1 = height;
    let mut padding_stack = vec![0.0_f64];
    // `eachBefore(positionNode)`: pre-order.
    let mut stack = vec![0];
    while let Some(i) = stack.pop() {
        let depth = h[i].depth;
        let p = padding_stack[depth];
        let (mut x0, mut y0, mut x1, mut y1) = (h[i].x0 + p, h[i].y0 + p, h[i].x1 - p, h[i].y1 - p);
        if x1 < x0 {
            x0 = (x0 + x1) / 2.0;
            x1 = x0;
        }
        if y1 < y0 {
            y0 = (y0 + y1) / 2.0;
            y1 = y0;
        }
        h[i].x0 = x0;
        h[i].y0 = y0;
        h[i].x1 = x1;
        h[i].y1 = y1;
        if !h[i].children.is_empty() {
            let p = inner / 2.0;
            if padding_stack.len() <= depth + 1 {
                padding_stack.resize(depth + 2, 0.0);
            }
            padding_stack[depth + 1] = p;
            // `paddingTop/Left/Right/Bottom(node)`: nodes with children.
            x0 += SECTION_INNER_PADDING - p;
            y0 += SECTION_HEADER_HEIGHT + SECTION_INNER_PADDING - p;
            x1 -= SECTION_INNER_PADDING - p;
            y1 -= SECTION_INNER_PADDING - p;
            if x1 < x0 {
                x0 = (x0 + x1) / 2.0;
                x1 = x0;
            }
            if y1 < y0 {
                y0 = (y0 + y1) / 2.0;
                y1 = y0;
            }
            squarify(h, i, x0, y0, x1, y1);
            for &c in h[i].children.iter().rev() {
                stack.push(c);
            }
        }
    }
    for node in h.iter_mut() {
        node.x0 = js_round(node.x0);
        node.y0 = js_round(node.y0);
        node.x1 = js_round(node.x1);
        node.y1 = js_round(node.y1);
    }
}

/// d3-hierarchy over the items: `hierarchy`, `sum` and `sort`.
pub(super) fn hierarchy(items: &[Item], roots: &[usize]) -> Vec<HNode> {
    // `hierarchy(root)` over `{name: '', children: outerNodes}`.
    let mut h: Vec<HNode> = vec![];
    let mut queue: Vec<(Option<usize>, Option<usize>, usize)> = vec![(None, None, 0)];
    while let Some((item, parent, depth)) = queue.pop() {
        let index = h.len();
        h.push(HNode {
            item,
            children: vec![],
            parent,
            depth,
            value: 0.0,
            x0: 0.0,
            y0: 0.0,
            x1: 0.0,
            y1: 0.0,
        });
        if let Some(p) = parent {
            h[p].children.push(index);
        }
        let kids = match item {
            None => Some(roots),
            Some(i) => items[i].children.as_deref(),
        };
        // Pre-order: the first child is popped first, so each parent's
        // children are appended in source order.
        for &k in kids.into_iter().flatten().rev() {
            queue.push((Some(k), Some(index), depth + 1));
        }
    }
    // `.sum(d => d.value ?? 0)`: post-order, children summed last to first.
    for i in (0..h.len()).rev() {
        let own = h[i].item.and_then(|k| items[k].value).unwrap_or(0.0);
        let mut sum = if own.is_nan() { 0.0 } else { own };
        for &c in h[i].children.iter().rev() {
            sum += h[c].value;
        }
        h[i].value = sum;
    }
    // `.sort((a, b) => b.value - a.value)` (stable).
    for i in 0..h.len() {
        let mut kids = std::mem::take(&mut h[i].children);
        kids.sort_by(|&a, &b| {
            let d = h[b].value - h[a].value;
            if d < 0.0 {
                std::cmp::Ordering::Less
            } else if d > 0.0 {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        h[i].children = kids;
    }
    h
}

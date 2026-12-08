//! Mermaid's block layout (`layout.ts`): block sizes from the widest and
//! tallest child, then grid positions row by row.
use super::db::{BlockDb, ROOT, Size};
use anyhow::{Result, bail};
use std::collections::BTreeMap;

/// `calculateBlockPosition(columns, position)`.
fn block_position(columns: i64, position: i64) -> Result<(i64, i64)> {
    if columns == 0 {
        bail!("Columns must be an integer !== 0.");
    }
    if position < 0 {
        bail!("Position must be a non-negative integer.{position}");
    }
    Ok(if columns < 0 {
        (position, 0)
    } else if columns == 1 {
        (0, position)
    } else {
        (position % columns, position / columns)
    })
}

/// `x || 0` for a number.
fn or_zero(v: f64) -> f64 {
    if v == 0.0 || v.is_nan() { 0.0 } else { v }
}

/// `getMaxChildSize(block)`.
fn max_child_size(db: &BlockDb, i: usize) -> (f64, f64) {
    let (mut max_w, mut max_h) = (0.0f64, 0.0f64);
    for &c in &db.blocks[i].children {
        let child = &db.blocks[c];
        let size = child.size.unwrap_or_default();
        if child.kind == "space" {
            continue;
        }
        let normalized = size.width / child.width_in_columns.unwrap_or(1) as f64;
        if normalized > max_w {
            max_w = normalized;
        }
        if size.height > max_h {
            max_h = size.height;
        }
    }
    (max_w, max_h)
}

/// `set_block_sizes` visits per work unit (a visit is cheap; there may be
/// exponentially many).
const VISITS_PER_UNIT: u64 = 16;

/// `setBlockSizes(block, db, siblingWidth, siblingHeight, padding)`. Its
/// recursion (each child sized at `(0, 0)`, then again at the largest
/// child's size) runs on an explicit stack of calls, in the same order, so
/// nesting depth is not bounded by the call stack.
fn set_block_sizes(db: &mut BlockDb, padding: f64) -> Result<()> {
    /// A call in progress: its block, sibling size, children, the pass
    /// over them (1 or 2), the next child and the largest child size.
    struct Call {
        i: usize,
        sibling: (f64, f64),
        children: Vec<usize>,
        pass: u8,
        next: usize,
        max: (f64, f64),
    }
    // Mermaid's `setBlockSizes` visits each child twice: exponential in the
    // nesting depth, so the visits are charged to the render's work budget,
    // all of them before the first: a sizing beyond the budget fails at once.
    let expected = visits(db);
    zonks_flow::meter::charge(expected / VISITS_PER_UNIT, zonks_flow::meter::Stage::BlockLayout)?;
    let mut entered = 0u64;
    let mut enter = |db: &mut BlockDb, i: usize, sibling: (f64, f64)| -> Result<Option<Call>> {
        entered += 1;
        if or_zero(db.blocks[i].size.map_or(0.0, |s| s.width)) == 0.0 {
            db.blocks[i].size = Some(Size {
                width: sibling.0,
                height: sibling.1,
                x: 0.0,
                y: 0.0,
            });
        }
        let children = db.blocks[i].children.clone();
        Ok((!children.is_empty()).then_some(Call {
            i,
            sibling,
            children,
            pass: 1,
            next: 0,
            max: (0.0, 0.0),
        }))
    };
    let mut calls: Vec<Call> = enter(db, ROOT, (0.0, 0.0))?.into_iter().collect();
    while let Some(call) = calls.last_mut() {
        if let Some(&c) = call.children.get(call.next) {
            call.next += 1;
            let sibling = if call.pass == 1 { (0.0, 0.0) } else { call.max };
            if let Some(child) = enter(db, c, sibling)? {
                calls.push(child);
            }
            continue;
        }
        if call.pass == 1 {
            // The first pass done: every child at the largest child's size.
            call.max = max_child_size(db, call.i);
            let (max_w, max_h) = call.max;
            for &c in &call.children {
                let span = db.blocks[c].width_in_columns.unwrap_or(1) as f64;
                if let Some(size) = &mut db.blocks[c].size {
                    size.width = max_w * span + padding * (span - 1.0);
                    size.height = max_h;
                    size.x = 0.0;
                    size.y = 0.0;
                }
            }
            call.pass = 2;
            call.next = 0;
            continue;
        }
        let call = calls.pop().expect("a call");
        finish_block_size(db, &call.children, call.i, call.sibling, call.max, padding);
    }
    debug_assert_eq!(entered, expected, "the charged visits are the visits made");
    Ok(())
}

/// How many blocks `set_block_sizes` enters (saturating): the root once,
/// and each child of a block once per pass over them each time the block is
/// entered. A block reached again on its own path (no sizing ends) counts
/// as `u64::MAX`.
fn visits(db: &BlockDb) -> u64 {
    // Per block: not reached, on the current path, or its count.
    #[derive(Clone, Copy)]
    enum Count {
        New,
        Open,
        Done(u64),
    }
    let mut counts = vec![Count::New; db.blocks.len()];
    // Postorder on an explicit stack: a block, and whether its children are counted.
    let mut stack = vec![(ROOT, false)];
    while let Some((i, counted)) = stack.pop() {
        if counted {
            let children = (db.blocks[i].children.iter()).map(|&c| match counts[c] {
                Count::Done(n) => n,
                Count::New | Count::Open => u64::MAX,
            });
            let n = children.fold(1u64, |n, c| n.saturating_add(c.saturating_mul(2)));
            counts[i] = Count::Done(n);
            continue;
        }
        match counts[i] {
            Count::Done(_) => continue,
            // A cycle: every count on it saturates.
            Count::Open => {
                counts[i] = Count::Done(u64::MAX);
                continue;
            }
            Count::New => counts[i] = Count::Open,
        }
        stack.push((i, true));
        for &c in db.blocks[i].children.iter().rev() {
            match counts[c] {
                Count::New => stack.push((c, false)),
                Count::Open => counts[c] = Count::Done(u64::MAX),
                Count::Done(_) => {}
            }
        }
    }
    match counts[ROOT] {
        Count::Done(n) => n,
        Count::New | Count::Open => u64::MAX,
    }
}

/// The rest of `setBlockSizes` for block `i`, after both passes over its
/// `children`: its own size, from the largest child size `max`.
fn finish_block_size(db: &mut BlockDb, children: &[usize], i: usize, (sibling_w, sibling_h): (f64, f64), (max_w, max_h): (f64, f64), padding: f64) {
    let columns = db.blocks[i].columns.unwrap_or(-1);
    let items: i64 = children.iter().map(|&c| db.blocks[c].width_in_columns.unwrap_or(1)).sum();
    let mut x_size = children.len() as i64;
    if columns > 0 && columns < items {
        x_size = columns;
    }
    let y_size = (items as f64 / x_size as f64).ceil();
    let x_size = x_size as f64;
    let mut width = x_size * (max_w + padding) + padding;
    let mut height = y_size * (max_h + padding) + padding;
    if width < sibling_w {
        width = sibling_w;
        height = sibling_h;
        let child_w = (sibling_w - x_size * padding - padding) / x_size;
        let child_h = (sibling_h - y_size * padding - padding) / y_size;
        for &c in children {
            if let Some(size) = &mut db.blocks[c].size {
                size.width = child_w;
                size.height = child_h;
                size.x = 0.0;
                size.y = 0.0;
            }
        }
    }
    let own = or_zero(db.blocks[i].size.map_or(0.0, |s| s.width));
    if width < own {
        width = own;
        // Grow the children to fit.
        let num = if columns > 0 {
            (children.len() as i64).min(columns)
        } else {
            children.len() as i64
        } as f64;
        if num > 0.0 {
            let child_w = (width - num * padding - padding) / num;
            for &c in children {
                if let Some(size) = &mut db.blocks[c].size {
                    size.width = child_w;
                }
            }
        }
    }
    db.blocks[i].size = Some(Size {
        width,
        height,
        x: 0.0,
        y: 0.0,
    });
}

/// `layoutBlocks(block, db, padding)`: each block's children placed, then
/// theirs (depth first, in order), on an explicit stack of blocks being
/// laid out, so nesting depth is not bounded by the call stack.
fn layout_blocks(db: &mut BlockDb, padding: f64) -> Result<()> {
    let mut stack: Vec<Placing> = Placing::new(db, ROOT, padding)?.into_iter().collect();
    while let Some(placing) = stack.last_mut() {
        match placing.next_child(db, padding)? {
            Some(c) => {
                // `if (child.children)`: every block has a (possibly empty)
                // list.
                if let Some(child) = Placing::new(db, c, padding)? {
                    stack.push(child);
                }
            }
            None => {
                stack.pop();
            }
        }
    }
    Ok(())
}

/// A block whose children `layoutBlocks` is placing: its rows and the
/// position reached.
struct Placing {
    i: usize,
    columns: i64,
    children: Vec<usize>,
    next: usize,
    row_heights: BTreeMap<i64, f64>,
    row_offsets: BTreeMap<i64, f64>,
    column_pos: i64,
    starting_x: f64,
    row_pos: i64,
}

impl Placing {
    /// The rows of block `i`'s children; `None` without children.
    fn new(db: &BlockDb, i: usize, padding: f64) -> Result<Option<Self>> {
        let columns = db.blocks[i].columns.unwrap_or(-1);
        let children = db.blocks[i].children.clone();
        if children.is_empty() {
            return Ok(None);
        }
        // Per-row maximum heights.
        let mut row_heights: BTreeMap<i64, f64> = BTreeMap::new();
        let mut col = 0;
        for &c in &children {
            let Some(size) = db.blocks[c].size else {
                continue;
            };
            let (_, py) = block_position(columns, col)?;
            let current = row_heights.get(&py).copied().unwrap_or(0.0);
            if size.height > current {
                row_heights.insert(py, size.height);
            }
            let mut filled = db.blocks[c].width_in_columns.unwrap_or(1);
            if columns > 0 {
                filled = filled.min(columns - col % columns);
            }
            col += filled;
        }
        let mut row_offsets: BTreeMap<i64, f64> = BTreeMap::new();
        let mut offset = 0.0;
        for (&row, &h) in &row_heights {
            row_offsets.insert(row, offset);
            offset += h + padding;
        }
        Ok(Some(Self {
            i,
            columns,
            children,
            next: 0,
            row_heights,
            row_offsets,
            column_pos: 0,
            starting_x: Self::start_x(db, i, padding),
            row_pos: 0,
        }))
    }

    fn start_x(db: &BlockDb, i: usize, padding: f64) -> f64 {
        match db.blocks[i].size {
            Some(s) if or_zero(s.x) != 0.0 => s.x + or_zero(-s.width / 2.0),
            _ => -padding,
        }
    }

    /// Places the next sized child and returns it (its own children are
    /// placed next); `None` when all are.
    fn next_child(&mut self, db: &mut BlockDb, padding: f64) -> Result<Option<usize>> {
        let (i, columns) = (self.i, self.columns);
        while let Some(&c) = self.children.get(self.next) {
            self.next += 1;
            let Some(size) = db.blocks[c].size else {
                continue;
            };
            let (_, py) = block_position(columns, self.column_pos)?;
            if py != self.row_pos {
                self.row_pos = py;
                self.starting_x = Self::start_x(db, i, padding);
            }
            if let Some(parent) = db.blocks[i].size {
                let half = size.width / 2.0;
                let x = self.starting_x + padding + half;
                self.starting_x = x + half;
                let row_offset = self.row_offsets.get(&py).copied().unwrap_or(0.0);
                let row_height = self.row_heights.get(&py).copied().unwrap_or(size.height);
                let y = parent.y - parent.height / 2.0 + row_offset + row_height / 2.0 + padding;
                let s = db.blocks[c].size.as_mut().expect("sized child");
                s.x = x;
                s.y = y;
            }
            // The column the next child starts at: the child's own
            // children change nothing it reads.
            let mut filled = db.blocks[c].width_in_columns.unwrap_or(1);
            if columns > 0 {
                filled = filled.min(columns - self.column_pos % columns);
            }
            self.column_pos += filled;
            return Ok(Some(c));
        }
        Ok(None)
    }
}

/// `findBounds(block, bounds)`, over the blocks on an explicit stack.
fn find_bounds(db: &BlockDb, b: &mut (f64, f64, f64, f64)) {
    let mut stack = vec![ROOT];
    while let Some(i) = stack.pop() {
        bound(db, i, b);
        stack.extend(db.blocks[i].children.iter().rev());
    }
}

/// `findBounds`'s own step for block `i`.
fn bound(db: &BlockDb, i: usize, b: &mut (f64, f64, f64, f64)) {
    let block = &db.blocks[i];
    if let Some(s) = block.size
        && block.id != "root"
    {
        if s.x - s.width / 2.0 < b.0 {
            b.0 = s.x - s.width / 2.0;
        }
        if s.y - s.height / 2.0 < b.1 {
            b.1 = s.y - s.height / 2.0;
        }
        if s.x + s.width / 2.0 > b.2 {
            b.2 = s.x + s.width / 2.0;
        }
        if s.y + s.height / 2.0 > b.3 {
            b.3 = s.y + s.height / 2.0;
        }
    }
}

/// `layout(db)`: the blocks' sizes and positions, and their bounds
/// (`{x, y, width, height}`).
pub(crate) fn layout(db: &mut BlockDb, padding: f64) -> Result<(f64, f64, f64, f64)> {
    set_block_sizes(db, padding)?;
    layout_blocks(db, padding)?;
    let mut b = (0.0, 0.0, 0.0, 0.0);
    find_bounds(db, &mut b);
    Ok((b.0, b.1, b.2 - b.0, b.3 - b.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visits_of(source: &str) -> u64 {
        visits(&crate::diagrams::block::parse_db(source, &serde_json::json!({})).unwrap())
    }

    /// The root once, each child twice per entry of its parent.
    #[test]
    fn visits_count_both_passes() {
        // Root and three leaves: 1 + 2 * 3.
        assert_eq!(visits_of("block-beta\n  a b c\n"), 7);
        // A chain of k blocks under the root, a leaf in the last: 2^(k+2) - 1.
        let chain = |k: usize| format!("block-beta\n{}a\n{}", "block\n".repeat(k), "end\n".repeat(k));
        assert_eq!(visits_of(&chain(1)), 7);
        assert_eq!(visits_of(&chain(5)), 127);
        // Deep enough to overflow: saturated, so the charge fails at once.
        assert_eq!(visits_of(&chain(70)), u64::MAX);
    }
}

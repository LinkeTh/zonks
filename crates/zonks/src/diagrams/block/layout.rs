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

/// `set_block_sizes` visits per work unit (a visit is cheap).
const VISITS_PER_UNIT: u64 = 16;

/// A block size's bits (`Size` compared exactly, NaN included).
type SizeBits = Option<[u64; 4]>;

fn size_bits(size: Option<Size>) -> SizeBits {
    size.map(|s| [s.width.to_bits(), s.height.to_bits(), s.x.to_bits(), s.y.to_bits()])
}

/// One finished sizing of a block with children: what it started from
/// (its own size and the sibling size) and the size it ended with.
#[derive(Clone, Copy)]
struct Sizing {
    entry: SizeBits,
    sibling: [u64; 2],
    exit: Option<Size>,
}

/// `setBlockSizes(block, db, siblingWidth, siblingHeight, padding)`. Its
/// recursion (each child sized at `(0, 0)`, then again at the largest
/// child's size) runs on an explicit stack of calls, in the same order, so
/// nesting depth is not bounded by the call stack.
///
/// Mermaid enters each child twice per entry of its parent: exponential in
/// the nesting depth. The blocks form a tree (a redeclared id never joins
/// a second parent), so a block's descendants change only while it is
/// being sized, and a sizing reads nothing but the block's own size, the
/// sibling size and its descendants. An entry whose own size and sibling
/// size equal those of an earlier sizing, with no descendant changed since
/// that sizing began, therefore ends as it did: the block takes that
/// sizing's result and its children are not entered again. Nesting then
/// costs about six entries a block; entries are charged to the render's
/// work budget as they are made.
fn set_block_sizes(db: &mut BlockDb, padding: f64) -> Result<()> {
    size_blocks(db, padding, true).map(|_| ())
}

/// [`set_block_sizes`]; `reuse` off sizes every input entry by entry (the
/// tests' reference). Returns the blocks entered.
fn size_blocks(db: &mut BlockDb, padding: f64, reuse: bool) -> Result<u64> {
    /// A call in progress: its block, sibling size, children, the pass
    /// over them (1 or 2), the next child and the largest child size; the
    /// size it was entered with, the change count before it and the
    /// changes to its own size.
    struct Call {
        i: usize,
        sibling: (f64, f64),
        children: Vec<usize>,
        pass: u8,
        next: usize,
        max: (f64, f64),
        entry: SizeBits,
        changes: u64,
        own: u64,
    }
    debug_assert!(is_tree(db), "a block joins one parent");
    // Per block: its sizings since a descendant last changed.
    let mut sizings: Vec<Vec<Sizing>> = vec![vec![]; db.blocks.len()];
    // Size writes that changed a size, over all blocks.
    let mut changes = 0u64;
    let mut entered = 0u64;
    let mut enter = |db: &mut BlockDb, sizings: &[Vec<Sizing>], changes: &mut u64, i: usize, sibling: (f64, f64)| -> Result<Option<Call>> {
        entered += 1;
        if entered.is_multiple_of(VISITS_PER_UNIT) {
            zonks_flow::meter::charge(1, zonks_flow::meter::Stage::BlockLayout)?;
        }
        let entry = size_bits(db.blocks[i].size);
        let sibling_bits = [sibling.0.to_bits(), sibling.1.to_bits()];
        if reuse && let Some(done) = sizings[i].iter().find(|s| s.entry == entry && s.sibling == sibling_bits) {
            // Entered as before, descendants as that sizing found them.
            debug_assert!(!db.blocks[i].children.is_empty());
            if size_bits(done.exit) != entry {
                *changes += 1;
            }
            db.blocks[i].size = done.exit;
            return Ok(None);
        }
        let changes_before = *changes;
        let mut own = 0;
        if or_zero(db.blocks[i].size.map_or(0.0, |s| s.width)) == 0.0 {
            let size = Some(Size {
                width: sibling.0,
                height: sibling.1,
                x: 0.0,
                y: 0.0,
            });
            if size_bits(size) != entry {
                *changes += 1;
                own += 1;
            }
            db.blocks[i].size = size;
        }
        let children = db.blocks[i].children.clone();
        Ok((!children.is_empty()).then_some(Call {
            i,
            sibling,
            children,
            pass: 1,
            next: 0,
            max: (0.0, 0.0),
            entry,
            changes: changes_before,
            own,
        }))
    };
    let mut calls: Vec<Call> = enter(db, &sizings, &mut changes, ROOT, (0.0, 0.0))?.into_iter().collect();
    while let Some(call) = calls.last_mut() {
        if let Some(&c) = call.children.get(call.next) {
            call.next += 1;
            let sibling = if call.pass == 1 { (0.0, 0.0) } else { call.max };
            if let Some(child) = enter(db, &sizings, &mut changes, c, sibling)? {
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
                    let new = Size {
                        width: max_w * span + padding * (span - 1.0),
                        height: max_h,
                        x: 0.0,
                        y: 0.0,
                    };
                    if size_bits(Some(new)) != size_bits(Some(*size)) {
                        changes += 1;
                    }
                    *size = new;
                }
            }
            call.pass = 2;
            call.next = 0;
            continue;
        }
        let call = calls.pop().expect("a call");
        let before = size_bits(db.blocks[call.i].size);
        finish_block_size(db, &call.children, call.i, call.sibling, call.max, padding, &mut changes);
        let exit = db.blocks[call.i].size;
        let own = call.own + u64::from(size_bits(exit) != before);
        if reuse {
            if changes - call.changes > own {
                // A descendant changed: no earlier sizing, nor this one,
                // started from the descendants as they are now.
                sizings[call.i].clear();
            } else {
                let sibling = [call.sibling.0.to_bits(), call.sibling.1.to_bits()];
                sizings[call.i].push(Sizing {
                    entry: call.entry,
                    sibling,
                    exit,
                });
            }
        }
    }
    Ok(entered)
}

/// Whether every block appears at most once among all blocks' children and
/// the root in none: the blocks the root reaches form a tree.
fn is_tree(db: &BlockDb) -> bool {
    let mut seen = vec![false; db.blocks.len()];
    seen[ROOT] = true;
    for block in &db.blocks {
        for &c in &block.children {
            if std::mem::replace(&mut seen[c], true) {
                return false;
            }
        }
    }
    true
}

/// The rest of `setBlockSizes` for block `i`, after both passes over its
/// `children`: its own size, from the largest child size `max`.
fn finish_block_size(
    db: &mut BlockDb,
    children: &[usize],
    i: usize,
    (sibling_w, sibling_h): (f64, f64),
    (max_w, max_h): (f64, f64),
    padding: f64,
    changes: &mut u64,
) {
    let mut set = |db: &mut BlockDb, b: usize, f: &dyn Fn(&mut Size)| {
        if let Some(size) = &mut db.blocks[b].size {
            let before = size_bits(Some(*size));
            f(size);
            if size_bits(Some(*size)) != before {
                *changes += 1;
            }
        }
    };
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
            set(db, c, &|size| {
                size.width = child_w;
                size.height = child_h;
                size.x = 0.0;
                size.y = 0.0;
            });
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
                set(db, c, &|size| size.width = child_w);
            }
        }
    }
    let own = Some(Size {
        width,
        height,
        x: 0.0,
        y: 0.0,
    });
    if size_bits(own) != size_bits(db.blocks[i].size) {
        *changes += 1;
    }
    db.blocks[i].size = own;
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

    fn db_of(source: &str) -> Result<BlockDb<'static>> {
        static CFG: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| serde_json::json!({}));
        crate::diagrams::block::parse_db(source, &CFG)
    }

    fn sizes(db: &BlockDb) -> Vec<SizeBits> {
        db.blocks.iter().map(|b| size_bits(b.size)).collect()
    }

    /// Reusing sizings gives the sizes of Mermaid's entry-by-entry
    /// recursion, on generated trees of nested blocks with columns, spans,
    /// spaces and labels of different widths.
    #[test]
    fn reused_sizings_match_entry_by_entry_sizing() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let mut checked = 0;
        for case in 0..400 {
            let mut src = String::from("block-beta\n");
            if next(2) == 0 {
                src += &format!("columns {}\n", next(4) + 1);
            }
            let (mut depth, mut id) = (0, 0);
            let max_depth = 2 + case % 9;
            for _ in 0..(4 + next(30)) {
                match next(7) {
                    0 if depth < max_depth => {
                        depth += 1;
                        src += "block\n";
                        if next(2) == 0 {
                            src += &format!("columns {}\n", next(3) + 1);
                        }
                    }
                    1 if depth > 0 => {
                        depth -= 1;
                        src += "end\n";
                    }
                    2 => src += &format!("space:{}\n", next(3) + 1),
                    _ => {
                        id += 1;
                        let label = "w".repeat(1 + next(12) as usize);
                        src += &format!("n{id}[\"{label}\"]:{}\n", next(3) + 1);
                    }
                }
            }
            src += &"end\n".repeat(depth);
            // Generated sources may close an empty block (a parse error).
            let Ok(mut reference) = db_of(&src) else { continue };
            size_blocks(&mut reference, 8.0, false).unwrap();
            let mut reused = db_of(&src).unwrap();
            size_blocks(&mut reused, 8.0, true).unwrap();
            assert_eq!(sizes(&reused), sizes(&reference), "{src}");
            checked += 1;
        }
        assert!(checked > 300, "{checked}");
    }

    /// Nesting depth costs entries linearly once sizings are reused
    /// (jdi #65: 28 levels exceeded the work budget, 2^30 entries): a
    /// chain, a full binary tree and a comb (a leaf beside each level).
    #[test]
    fn deep_nesting_sizes_in_linear_entries() {
        fn binary(depth: usize, id: &mut usize, out: &mut String) {
            *id += 1;
            if depth == 0 {
                *out += &format!("n{id}[\"{}\"]\n", "w".repeat(*id % 7 + 1));
                return;
            }
            *out += "block\n";
            binary(depth - 1, id, out);
            binary(depth - 1, id, out);
            *out += "end\n";
        }
        let chain = |k: usize| format!("block-beta\n{}a b\n{}", "block\n".repeat(k), "end\n".repeat(k));
        let comb = |k: usize| {
            format!(
                "block-beta\n{}a\n{}",
                (0..k)
                    .map(|i| format!("block\nleaf{i}[\"{}\"]\n", "w".repeat(i % 5 + 1)))
                    .collect::<String>(),
                "end\n".repeat(k)
            )
        };
        let mut tree = String::from("block-beta\n");
        binary(10, &mut 0, &mut tree);
        for src in [chain(48), chain(1000), comb(48), comb(1000), tree] {
            let mut db = db_of(&src).unwrap();
            let blocks = db.blocks.len() as u64;
            let entered = size_blocks(&mut db, 8.0, true).unwrap();
            assert!(entered <= 8 * blocks, "{entered} entries for {blocks} blocks");
        }
    }
}

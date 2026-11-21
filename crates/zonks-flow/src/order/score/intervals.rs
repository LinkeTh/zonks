//! Multi-window link intervals in starting-layer order.
use super::*;

/// Sorted by starting layer. Each slice's median stores the range of end
/// layers in that subtree, so a window can skip or take entire subtrees.
pub(super) struct Interval {
    start: usize,
    end: usize,
    pub(super) rank: i64,
    min_end: usize,
    max_end: usize,
    pub(super) link: usize,
    pub(super) edge: EdgeId,
    pub(super) piece: Piece,
}
impl Interval {
    pub(super) fn new(start: usize, end: usize, link: usize, edge: EdgeId, rank: i64, piece: Piece) -> Self {
        Self {
            start,
            end,
            min_end: end,
            max_end: end,
            link,
            edge,
            rank,
            piece,
        }
    }

    fn index(links: &mut [Self]) -> Option<(usize, usize)> {
        let (left, rest) = links.split_at_mut(links.len() / 2);
        let (mid, right) = rest.split_first_mut()?;
        for (low, high) in [Self::index(left), Self::index(right)].into_iter().flatten() {
            mid.min_end = mid.min_end.min(low);
            mid.max_end = mid.max_end.max(high);
        }
        Some((mid.min_end, mid.max_end))
    }
    fn covering(links: &[Self], w: usize, visit: &mut impl FnMut(&Self)) {
        let (left, rest) = links.split_at(links.len() / 2);
        let Some((mid, right)) = rest.split_first() else {
            return;
        };
        if links[0].start > w || mid.max_end <= w {
            return;
        }
        if links[links.len() - 1].start <= w && mid.min_end > w {
            links.iter().for_each(visit);
            return;
        }
        Self::covering(left, w, visit);
        if mid.start <= w {
            if mid.end > w {
                visit(mid);
            }
            Self::covering(right, w, visit);
        }
    }
}

/// Dense windows stream a slice. Sparse windows use 64-bit index masks,
/// or query the tree when their masks would exceed the linear space budget.
enum Window {
    All(std::ops::Range<usize>),
    Filter(std::ops::Range<usize>),
    Masks(std::ops::Range<usize>),
    Sparse,
}
#[derive(Default)]
pub(super) struct Coverage {
    windows: Vec<Window>,
    // (first interval index, membership bits)
    masks: Vec<(usize, u64)>,
}
impl Coverage {
    pub(super) fn new(links: &mut [Interval], windows: usize) -> Self {
        if links.is_empty() {
            return Self::default();
        }
        let mut expires = vec![0; windows + 1];
        for link in links.iter() {
            expires[link.end] += 1;
        }
        let (mut first, mut past, mut active) = (0, 0, 0);
        let mut sparse = false;
        let mut coverage = Self {
            windows: (0..windows)
                .map(|w| {
                    while past < links.len() && links[past].start <= w {
                        past += 1;
                        active += 1;
                    }
                    active -= expires[w];
                    while first < past && links[first].end <= w {
                        first += 1;
                    }
                    let len = past - first;
                    if len == active {
                        Window::All(first..past)
                    } else if len / 2 <= active {
                        Window::Filter(first..past)
                    } else {
                        sparse = true;
                        Window::Sparse
                    }
                })
                .collect(),
            masks: Vec::new(),
        };
        if sparse {
            coverage.sparse(links);
        }
        coverage
    }
    /// The active 64-link blocks in each sparse window. Each link starts
    /// and ends once. Store at most a linear number of block masks.
    fn sparse(&mut self, links: &mut [Interval]) {
        let mut ends: Vec<_> = (0..links.len()).collect();
        ends.sort_unstable_by_key(|&i| links[i].end);
        let (mut opened, mut closed) = (0, 0);
        let mut bits = vec![0u64; links.len().div_ceil(64)];
        let mut blocks = std::collections::BTreeSet::new();
        let limit = (self.windows.len() + links.len()).saturating_mul(4);
        let mut tree = false;
        for (w, window) in self.windows.iter_mut().enumerate() {
            while opened < links.len() && links[opened].start <= w {
                let b = opened / 64;
                if bits[b] == 0 {
                    blocks.insert(b);
                }
                bits[b] |= 1 << (opened % 64);
                opened += 1;
            }
            while closed < ends.len() && links[ends[closed]].end <= w {
                let i = ends[closed];
                let b = i / 64;
                bits[b] &= !(1 << (i % 64));
                if bits[b] == 0 {
                    blocks.remove(&b);
                }
                closed += 1;
            }
            if matches!(window, Window::Sparse) {
                if blocks.len() <= limit - self.masks.len() {
                    let start = self.masks.len();
                    self.masks.extend(blocks.iter().map(|&b| (64 * b, bits[b])));
                    *window = Window::Masks(start..self.masks.len());
                } else {
                    tree = true;
                }
            }
        }
        if tree {
            Interval::index(links);
        }
    }
    pub(super) fn is_empty(&self, w: usize) -> bool {
        self.windows.get(w).is_none_or(|it| matches!(it, Window::All(range) if range.is_empty()))
    }
    #[inline]
    pub(super) fn visit(&self, links: &[Interval], w: usize, visit: &mut impl FnMut(&Interval)) {
        match &self.windows[w] {
            Window::All(range) => links[range.clone()].iter().for_each(visit),
            Window::Filter(range) => {
                for link in &links[range.clone()] {
                    if link.end > w {
                        visit(link);
                    }
                }
            }
            Window::Masks(range) => {
                for &(start, mut bits) in &self.masks[range.clone()] {
                    while bits != 0 {
                        visit(&links[start + bits.trailing_zeros() as usize]);
                        bits &= bits - 1;
                    }
                }
            }
            Window::Sparse => Interval::covering(links, w, visit),
        }
    }
}
#[cfg(test)]
mod tests;

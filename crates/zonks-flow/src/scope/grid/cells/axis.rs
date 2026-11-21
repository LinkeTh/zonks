//! Incremental integer inequalities `after >= before + distance`.
use super::*;

#[derive(Clone)]
pub(super) struct Axis {
    pub(super) position: Vec<i64>,
    next: Vec<Vec<(usize, i64)>>,
}
impl Axis {
    pub(super) fn new(position: Vec<i64>) -> Self {
        Self {
            next: vec![Vec::new(); position.len()],
            position,
        }
    }
    /// Install a relation if compatible. Only the reachable positions that
    /// would increase are touched; a positive cycle restores their old values.
    pub(super) fn add(&mut self, a: usize, b: usize, gap: i64) -> Result<bool, LayoutError> {
        if a == b {
            return Ok(gap == 0);
        }
        let needed = self.position[a] + gap;
        if needed > self.position[b] {
            let mut changed = vec![(b, self.position[b])];
            let mut stack = vec![b];
            self.position[b] = needed;
            while let Some(u) = stack.pop() {
                charge(self.next[u].len() + 1)?;
                for &(v, d) in &self.next[u] {
                    let next = self.position[u] + d;
                    if next <= self.position[v] {
                        continue;
                    }
                    if v == a {
                        for (v, old) in changed.into_iter().rev() {
                            self.position[v] = old
                        }
                        return Ok(false);
                    }
                    changed.push((v, self.position[v]));
                    self.position[v] = next;
                    stack.push(v);
                }
            }
        }
        self.next[a].push((b, gap));
        Ok(true)
    }
    pub(super) fn equal(&mut self, a: usize, b: usize) -> Result<bool, LayoutError> {
        Ok(self.add(a, b, 0)? && self.add(b, a, 0)?)
    }
}

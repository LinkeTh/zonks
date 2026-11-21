//! Local merge feasibility (`Blocks`): block positions that solve every
//! separation constraint, kept up to date across merges.
use super::*;

/// Decisions closer than this to a threshold go to the full compaction.
const MARGIN: f64 = 1e-4;
/// Local decisions only while every block position stays below this in
/// magnitude (far beyond any layout's coordinates): rounding then stays
/// far below `MARGIN`, and hiding a positive cycle above `EPSILON` from the
/// clean-state check would take hundreds of constraints with weights below
/// one ulp at this scale (layout sizes and spacings have few fractional
/// bits). Beyond it, `compact` decides.
const SCALE: f64 = 1_048_576.0;
/// Rounding allowance per path edge at `SCALE` (four ulps).
const SLOP: f64 = 4.0 * SCALE * f64::EPSILON;

/// The block separation graph of one alignment pass, kept up to date
/// across merges: the same inequalities `compact` solves, with block
/// positions `x` that satisfy them (up to tiny residuals). A merge is
/// usually decided locally instead of by a full compaction: it is
/// infeasible when a constraint inside the merged block is violated or the
/// merge closes a positive cycle (a path from one block to the other longer
/// than their offset allows). The positions bound every path (a path from
/// `a` to `b` is at most about `x[b] - x[a]` long), so most merges need no
/// search. Only decisions clear of the thresholds by `MARGIN` are taken
/// here; anything closer, every search or repair that runs long, and blocks
/// that do not compact initially fall back to `compact` itself, whose
/// tolerances then decide.
pub(super) struct Blocks<'a> {
    g: &'a Layered,
    gap: f64,
    right: bool,
    /// `(a, b, base)`: `x(b) >= x(a) + base + shift[a] - shift[b]`, as
    /// `compact` builds them for this direction.
    constraints: Vec<(VertexIx, VertexIx, f64)>,
    outgoing: IxVec<VertexIx, Vec<usize>>,
    incoming: IxVec<VertexIx, Vec<usize>>,
    /// Each block's members, by its root vertex.
    members: IxVec<VertexIx, Vec<VertexIx>>,
    /// Each block's constraints to other blocks, for path searches and
    /// repairs: only the heaviest towards each block (a block's members
    /// shift together, so it stays the heaviest, up to rounding that the
    /// searches' `SLOP` covers, while the two blocks last). A long aligned
    /// chain thus lists its few neighbour blocks instead of every member's
    /// constraints. A list may also hold several constraints towards a
    /// block merged since, or internal ones (skipped). Each entry holds its
    /// constraint's current block edge `(c, to, weight)` (see `edge`).
    out: IxVec<VertexIx, Vec<(usize, VertexIx, f64)>>,
    x: IxVec<VertexIx, f64>,
    /// `x` is a valid (current) solution; otherwise every merge falls back.
    feasible: bool,
    /// Work allowed per search or repair before falling back.
    budget: usize,
    /// Every refused merge so far was refused locally (see `Merges`).
    pub(super) clear: bool,
    /// `longest`'s tables, kept across searches.
    paths: Paths,
    /// Work done since `take_work`: constraints visited by searches,
    /// repairs, merges and compactions ([`crate::meter`]).
    work: u64,
}
/// The tables of `Blocks::longest`, reused across its searches: per block,
/// the longest path found so far and its hops, valid where stamped with the
/// current search; and the blocks left to visit.
#[derive(Default)]
struct Paths {
    best: IxVec<VertexIx, (u32, f64, usize)>,
    search: u32,
    stack: Vec<VertexIx>,
}
impl Paths {
    /// Forgets every path for a new search over `blocks` blocks.
    fn reset(&mut self, blocks: usize) {
        if self.best.len() < blocks {
            self.best.resize(blocks, (0, 0.0, 0));
        }
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            self.best.fill((0, 0.0, 0));
            self.search = 1;
        }
        self.stack.clear();
    }
    fn get(&self, block: VertexIx) -> Option<(f64, usize)> {
        let (search, length, hops) = self.best[block];
        (search == self.search).then_some((length, hops))
    }
    fn insert(&mut self, block: VertexIx, (length, hops): (f64, usize)) {
        self.best[block] = (self.search, length, hops);
    }
}
impl<'a> Blocks<'a> {
    pub(super) fn new(g: &'a Layered, root: &IxVec<VertexIx, VertexIx>, shift: &IxVec<VertexIx, f64>, gap: f64, right: bool) -> Self {
        let n = g.nodes.len();
        let constraints = separations(g, gap, right);
        let mut outgoing = IxVec::filled(n, Vec::new());
        let mut incoming = IxVec::filled(n, Vec::new());
        for (i, &(a, b, _)) in constraints.iter().enumerate() {
            outgoing[a].push(i);
            incoming[b].push(i);
        }
        let mut members = IxVec::filled(n, Vec::new());
        for v in g.nodes.indices() {
            members[root[v]].push(v);
        }
        let budget = 16 * (n + constraints.len()) + 1024;
        let mut blocks = Self {
            g,
            gap,
            right,
            constraints,
            outgoing,
            incoming,
            members,
            out: IxVec::filled(n, Vec::new()),
            x: IxVec::filled(n, 0.0),
            feasible: false,
            budget,
            work: 0,
            clear: true,
            paths: Paths::default(),
        };
        for b in g.nodes.indices() {
            let mut list: Vec<_> = blocks.members[b]
                .iter()
                .flat_map(|&m| blocks.outgoing[m].iter().map(|&c| (c, b, 0.0)))
                .collect();
            blocks.heaviest(&mut list, root, shift);
            blocks.out[b] = list;
        }
        blocks.resync(root, shift);
        blocks
    }
    /// Block positions from a full compaction of the current blocks. Local
    /// decisions need them to solve every constraint exactly (no positive
    /// cycle); a solution `compact` only reaches within its tolerances (a
    /// tiny cycle it tolerates) leaves every later merge to `compact`.
    fn resync(&mut self, root: &IxVec<VertexIx, VertexIx>, shift: &IxVec<VertexIx, f64>) -> bool {
        self.work = self
            .work
            .saturating_add(crate::meter::count_units([self.g.nodes.len(), self.constraints.len()]));
        let Some(x) = compact_blocks(self.g, root, shift, self.gap, self.right) else {
            self.feasible = false;
            return false;
        };
        self.x = x;
        self.feasible = self.x.iter().all(|v| v.abs() < SCALE)
            && (0..self.constraints.len()).all(|c| {
                let (a, b, w) = self.edge(c, root, shift);
                a == b || self.x[b] >= self.x[a] + w
            });
        true
    }
    /// Keeps the heaviest of `list`'s constraints towards each other block
    /// (the first by index among equally heavy ones), ordered by block, with
    /// their current edges.
    fn heaviest(&self, list: &mut Vec<(usize, VertexIx, f64)>, root: &IxVec<VertexIx, VertexIx>, shift: &IxVec<VertexIx, f64>) {
        let mut keyed: Vec<(VertexIx, f64, usize)> = list
            .iter()
            .filter_map(|&(c, _, _)| {
                let (a, b, w) = self.edge(c, root, shift);
                (a != b).then_some((b, w, c))
            })
            .collect();
        keyed.sort_unstable_by(|p, q| p.0.cmp(&q.0).then_with(|| q.1.total_cmp(&p.1)).then_with(|| p.2.cmp(&q.2)));
        keyed.dedup_by_key(|e| e.0);
        list.clear();
        list.extend(keyed.into_iter().map(|(b, w, c)| (c, b, w)));
    }
    /// Refreshes the `out` entries of constraints into `moved` vertices
    /// (whose roots or shifts changed) in the lists of their source blocks.
    fn refresh(&mut self, moved: &[VertexIx], root: &IxVec<VertexIx, VertexIx>, shift: &IxVec<VertexIx, f64>) {
        for &m in moved {
            for &c in &self.incoming[m] {
                let (a, b, w) = self.edge(c, root, shift);
                for entry in &mut self.out[a] {
                    if entry.0 == c {
                        *entry = (c, b, w);
                    }
                }
            }
        }
    }
    /// Constraint `c` as a block edge `(from, to, weight)`.
    fn edge(&self, c: usize, root: &IxVec<VertexIx, VertexIx>, shift: &IxVec<VertexIx, f64>) -> (VertexIx, VertexIx, f64) {
        let (a, b, base) = self.constraints[c];
        (root[a], root[b], base + shift[a] - shift[b])
    }
    /// The longest path from block `source` to block `target`, as far as it
    /// may come near `limit`: `Some(Ok(()))` when no path comes within
    /// `MARGIN` of it, `Some(Err(true))` when a path exceeds it by more than
    /// Bellman-Ford can tolerate (`EPSILON` per edge of the cycle it closes),
    /// `Some(Err(false))` when undecided, `None` when the search runs long.
    fn longest(
        &mut self,
        root: &IxVec<VertexIx, VertexIx>,
        shift: &IxVec<VertexIx, f64>,
        source: VertexIx,
        target: VertexIx,
        limit: f64,
    ) -> Option<Result<(), bool>> {
        let mut paths = std::mem::take(&mut self.paths);
        let (found, work) = self.search_longest(&mut paths, root, shift, source, target, limit);
        self.paths = paths;
        self.work = self.work.saturating_add(crate::meter::count_units([work]));
        found
    }
    /// `longest` with the given tables, and the constraints it visited.
    fn search_longest(
        &self,
        paths: &mut Paths,
        root: &IxVec<VertexIx, VertexIx>,
        shift: &IxVec<VertexIx, f64>,
        source: VertexIx,
        target: VertexIx,
        limit: f64,
    ) -> (Option<Result<(), bool>>, usize) {
        // Paths through `v` reach at most about `paths[v] + x[target] - x[v]`.
        paths.reset(self.out.len());
        paths.insert(source, (0.0, 0));
        paths.stack.push(source);
        let mut near = false;
        let mut work = 0;
        while let Some(u) = paths.stack.pop() {
            let (d, hops) = paths.get(u).expect("a stacked block has a path");
            for &(c, b, w) in &self.out[u] {
                work += 1;
                if work > self.budget {
                    return (None, work);
                }
                debug_assert_eq!((u, b, w), self.edge(c, root, shift));
                if b == u {
                    continue;
                }
                let reach = d + w;
                if b == target {
                    // The cycle has `hops + 2` edges (with the merge's).
                    let edges = (hops + 2) as f64;
                    let tolerated = (2.0 * EPSILON + SLOP) * edges;
                    if reach > limit + tolerated + MARGIN {
                        return (Some(Err(true)), work);
                    }
                    near |= reach >= limit - MARGIN - SLOP * edges;
                    continue;
                }
                if reach + self.x[target] - self.x[b] < limit - MARGIN - SLOP * (hops + 3) as f64 {
                    continue;
                }
                if paths.get(b).is_none_or(|(old, _)| reach > old) {
                    paths.insert(b, (reach, hops + 1));
                    paths.stack.push(b);
                }
            }
        }
        (Some(if near { Err(false) } else { Ok(()) }), work)
    }
    /// The local verdict on a merge: `None` when it is not clear.
    fn decide(&mut self, root: &IxVec<VertexIx, VertexIx>, shift: &IxVec<VertexIx, f64>, from: VertexIx, to: VertexIx, offset: f64) -> Option<bool> {
        if !self.feasible {
            return None;
        }
        // Constraints internal to the merged block: those between the two
        // blocks and those inside `from`, whose shifts all change. Their
        // distances are computed with compact's own operations, so its
        // `EPSILON` test decides exactly.
        let moved = |v: VertexIx| {
            if root[v] == from { shift[v] + offset } else { shift[v] }
        };
        for &m in &self.members[from] {
            for &c in self.outgoing[m].iter().chain(&self.incoming[m]) {
                let (a, b, base) = self.constraints[c];
                if root[a] != from && root[a] != to || root[b] != from && root[b] != to {
                    continue;
                }
                if base + moved(a) - moved(b) > EPSILON {
                    return Some(false);
                }
            }
        }
        // After the merge x[from] = x[to] + offset: a path to -> from longer
        // than `offset`, or from -> to longer than `-offset`, closes a
        // positive cycle.
        let (xf, xt) = (self.x[from], self.x[to]);
        for (source, target, limit, bound) in [(to, from, offset, xf - xt), (from, to, -offset, xt - xf)] {
            if bound < limit - MARGIN {
                continue;
            }
            // A slightly longer path may close a cycle Bellman-Ford tolerates
            // (each edge below EPSILON): only clear cases decide here.
            match self.longest(root, shift, source, target, limit)? {
                Ok(()) => {}
                Err(true) => return Some(false),
                Err(false) => return None,
            }
        }
        Some(true)
    }
    /// Pushes position increases forward from block `start`; false when it
    /// runs too long (a cycle `compact` tolerates).
    fn repair(&mut self, root: &IxVec<VertexIx, VertexIx>, shift: &IxVec<VertexIx, f64>, start: VertexIx) -> bool {
        let mut stack = vec![start];
        let mut work = 0;
        while let Some(u) = stack.pop() {
            for j in 0..self.out[u].len() {
                work += 1;
                self.work = self.work.saturating_add(1);
                if work > self.budget {
                    return false;
                }
                let (c, b, w) = self.out[u][j];
                debug_assert_eq!((u, b, w), self.edge(c, root, shift));
                if u == b {
                    continue;
                }
                let need = self.x[u] + w;
                if self.x[b] < need {
                    if need.abs() >= SCALE {
                        return false;
                    }
                    self.x[b] = need;
                    stack.push(b);
                }
            }
        }
        true
    }
    /// The work done since the last call ([`crate::meter`]).
    pub(super) fn take_work(&mut self) -> u64 {
        std::mem::take(&mut self.work)
    }
    /// Merges block `from` into `to` (its members' shifts grow by `offset`)
    /// when `compact` would accept the result; false (nothing changed) when
    /// not.
    pub(super) fn merge(
        &mut self,
        root: &mut IxVec<VertexIx, VertexIx>,
        shift: &mut IxVec<VertexIx, f64>,
        from: VertexIx,
        to: VertexIx,
        offset: f64,
    ) -> bool {
        let verdict = self.decide(root, shift, from, to, offset);
        if verdict == Some(false) {
            return false;
        }
        let xt = self.x[to];
        // The moved members and the two blocks' constraint lists.
        self.work = self.work.saturating_add(crate::meter::count_units([
            self.members[from].len(),
            self.out[from].len(),
            self.out[to].len(),
        ]));
        let lists = (self.out[to].clone(), std::mem::take(&mut self.out[from]));
        let moved = std::mem::take(&mut self.members[from]);
        let saved: Vec<f64> = moved.iter().map(|&v| shift[v]).collect();
        for &v in &moved {
            root[v] = to;
            shift[v] += offset;
        }
        self.refresh(&moved, root, shift);
        let start = self.members[to].len();
        self.members[to].extend(moved);
        let mut list = std::mem::take(&mut self.out[to]);
        list.extend_from_slice(&lists.1);
        self.heaviest(&mut list, root, shift);
        self.out[to] = list;
        let accepted = if verdict.is_none() {
            // Not clear: the full compaction decides.
            self.resync(root, shift)
        } else {
            // The moved members' incoming constraints, exactly.
            let mut seed = xt;
            for i in start..self.members[to].len() {
                let m = self.members[to][i];
                for &c in &self.incoming[m] {
                    let (a, b, w) = self.edge(c, root, shift);
                    if a != b {
                        seed = seed.max(self.x[a] + w);
                    }
                }
            }
            self.x[to] = seed;
            // A clean state and a clearly negative new cycle: the repair
            // terminates; past its budget, the full compaction decides.
            (seed.abs() < SCALE && self.repair(root, shift, to)) || self.resync(root, shift)
        };
        if !accepted {
            self.clear = false;
            let moved: Vec<VertexIx> = self.members[to].drain(start..).collect();
            for (&v, &old) in moved.iter().zip(&saved) {
                root[v] = from;
                shift[v] = old;
            }
            (self.out[to], self.out[from]) = lists;
            self.refresh(&moved, root, shift);
            self.members[from] = moved;
            // Positions of the restored blocks.
            self.resync(root, shift);
        }
        accepted
    }
}

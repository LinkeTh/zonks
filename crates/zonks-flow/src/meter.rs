//! A work meter: deterministic units of work charged against a limit, so a
//! caller can stop runaway input (a host's per-render work budget) with an
//! error instead of an unbounded run.
//!
//! A layout charges the meter of its request ([`crate::LayoutRequest::meter`]),
//! which [`crate::layout`] installs for its thread with [`scope`]; [`charge`]
//! without one counts nothing, and a caller's own code can charge the same
//! meter around the layout. Units count work that is the same on every run,
//! weighted to track its time within about an order of magnitude: route
//! search expansions, ordering sweeps and moves, ranking pivots, placement
//! merges and conflict checks, placed scopes, pairwise crossing counts;
//! never time. Charges are monotone, so once the limit is crossed every later charge fails as well:
//! retries and fallbacks stop at their first charge.
//!
//! A meter changes a layout only by skipping an optional pass ([`optional`]:
//! the compaction) that runs out of the budget left for it; otherwise
//! [`crate::layout`] either completes as without it or fails with
//! [`LayoutError::WorkLimit`], also where a failing charge was caught inside
//! as an ordinary failure.
use crate::{Diagnostic, LayoutError};
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

/// What a charge pays for (named in a crossed limit's message).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Stage {
    /// Layout as a whole (a crossing found only at its end).
    Layout = 1,
    Ranking,
    Ordering,
    Placement,
    Routing,
    Improvement,
    Measurement,
    /// Text measurement (the caller's).
    TextShaping,
    /// Block diagram sizing (the caller's).
    BlockLayout,
    /// The document written (the caller's).
    Output,
}

impl Stage {
    const ALL: [Stage; 10] = [
        Stage::Layout,
        Stage::Ranking,
        Stage::Ordering,
        Stage::Placement,
        Stage::Routing,
        Stage::Improvement,
        Stage::Measurement,
        Stage::TextShaping,
        Stage::BlockLayout,
        Stage::Output,
    ];
    /// The stage's name in messages.
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Layout => "layout",
            Stage::Ranking => "layout ranking",
            Stage::Ordering => "layout ordering",
            Stage::Placement => "layout placement",
            Stage::Routing => "layout routing",
            Stage::Improvement => "layout improvement",
            Stage::Measurement => "layout measurement",
            Stage::TextShaping => "text shaping",
            Stage::BlockLayout => "block layout",
            Stage::Output => "output",
        }
    }
}

/// Units of work charged against a limit; shared by one computation.
#[derive(Debug)]
pub struct Meter {
    limit: u64,
    spent: AtomicU64,
    /// The stage of the one charge that crossed the limit (0: none yet).
    stage: AtomicU8,
    /// The meter a child's units are charged to afterwards ([`child`]).
    parent: Option<Arc<Meter>>,
    /// Units set aside for optional passes that ran out ([`optional`]):
    /// work done but not charged, which later optional passes do not get.
    aside: AtomicU64,
}

impl Meter {
    /// A meter allowing `limit` units; `None` counts without a limit.
    pub fn new(limit: Option<u64>) -> Self {
        Self {
            limit: limit.unwrap_or(u64::MAX),
            spent: AtomicU64::new(0),
            stage: AtomicU8::new(0),
            parent: None,
            aside: AtomicU64::new(0),
        }
    }
    /// The units allowed (`u64::MAX` without a limit).
    pub fn limit(&self) -> u64 {
        self.limit
    }
    /// The units charged so far (saturating).
    pub fn spent(&self) -> u64 {
        self.spent.load(Ordering::Relaxed)
    }
    /// Whether the charges crossed the limit.
    pub fn exceeded(&self) -> bool {
        self.spent() > self.limit
    }
    /// The stage of the charge that crossed the limit (exactly one charge
    /// crosses it), the same on every run, as are the units a failed layout
    /// spent before stopping.
    pub fn stage(&self) -> Option<Stage> {
        let code = self.stage.load(Ordering::Relaxed);
        Stage::ALL.into_iter().find(|s| *s as u8 == code)
    }
    /// The nearest meter above this one ([`child`]) that has crossed its
    /// limit.
    fn exhausted_ancestor(&self) -> Option<&Meter> {
        let mut above = self.parent.as_deref();
        while let Some(meter) = above {
            if meter.exceeded() {
                return Some(meter);
            }
            above = meter.parent.as_deref();
        }
        None
    }
    /// Charges `units` for `stage`; fails once the charges cross the limit.
    pub fn charge(&self, units: u64, stage: Stage) -> Result<(), WorkLimit> {
        // A child stops once any meter above it has crossed its limit (by
        // other work): that render fails anyway, so a successful one is
        // unaffected. Lock-free: atomic reads up the chain.
        if let Some(spent) = self.exhausted_ancestor() {
            return Err(WorkLimit {
                limit: spent.limit,
                stage: spent.stage().unwrap_or(stage),
            });
        }
        let before = self
            .spent
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |s| Some(s.saturating_add(units)))
            .expect("the update always succeeds");
        if before.saturating_add(units) > self.limit {
            if before <= self.limit {
                // The crossing charge: the only one that records its stage.
                self.stage.store(stage as u8, Ordering::Relaxed);
            }
            return Err(WorkLimit {
                limit: self.limit,
                stage: self.stage().unwrap_or(stage),
            });
        }
        Ok(())
    }
}

/// A crossed work limit: the limit and the stage that crossed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkLimit {
    pub limit: u64,
    pub stage: Stage,
}

impl std::fmt::Display for WorkLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the work budget of {} units is exceeded ({})", self.limit, self.stage.as_str())
    }
}

impl std::error::Error for WorkLimit {}

impl From<WorkLimit> for LayoutError {
    fn from(limit: WorkLimit) -> Self {
        LayoutError::WorkLimit(Diagnostic::new("work-limit", limit.to_string()))
    }
}

/// Route pairs a crossing count compares per unit: a pair costs about a
/// sixteenth of a search expansion (mostly a bounds test).
pub(crate) const PAIRS_PER_UNIT: u64 = 16;
/// Inner links placement's conflict checks visit per unit.
pub(crate) const CHECKS_PER_UNIT: u64 = 8;
/// Constraints placement's merges, searches and compactions visit per unit.
pub(crate) const BLOCK_WORK_PER_UNIT: u64 = 4;

/// The units of comparing every pair of `n` routes ([`PAIRS_PER_UNIT`]),
/// counted in `u64` (saturating), so 32-bit targets charge as 64-bit ones.
pub(crate) fn pair_units(n: usize) -> u64 {
    let n = n as u64;
    n.saturating_mul(n.saturating_sub(1)) / 2 / PAIRS_PER_UNIT
}

/// Segment pairs of two routes whose bounds overlap per unit of a crossing
/// count (it charges every such pair, though it tests only those that can
/// cross: `geometry::SimplifiedRoutes`).
pub(crate) const SEGMENT_TESTS_PER_UNIT: u64 = 32;

/// The sum of `counts` as units, in `u64` (saturating).
pub(crate) fn count_units(counts: impl IntoIterator<Item = usize>) -> u64 {
    counts.into_iter().fold(0u64, |sum, n| sum.saturating_add(n as u64))
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<Meter>>> = const { RefCell::new(None) };
}

/// Runs `f` with `meter` as the current thread's meter (`None`: no meter),
/// restoring the previous one afterwards, also when `f` panics.
pub fn scope<R>(meter: Option<Arc<Meter>>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Arc<Meter>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|c| *c.borrow_mut() = self.0.take());
        }
    }
    let previous = CURRENT.with(|c| c.replace(meter));
    let _restore = Restore(previous);
    f()
}

/// The current thread's meter.
pub fn current() -> Option<Arc<Meter>> {
    CURRENT.with(|c| c.borrow().clone())
}

/// Fails when the current thread's meter has crossed its limit (charges
/// nothing): checked before a computation that counts on a meter of its own.
pub fn check(stage: Stage) -> Result<(), WorkLimit> {
    charge(0, stage)
}

/// A meter for a computation whose units are charged to the current
/// thread's meter afterwards (or not at all), limited to that meter's whole
/// budget (a deterministic bound, unlike what remains of it); none without
/// a current meter. A computation that crosses it stops there; charging its
/// units then crosses the caller's limit as well. It also stops once the
/// caller's meter is exceeded by other work: the caller's computation fails
/// then, whatever the child gives.
pub fn child() -> Option<Arc<Meter>> {
    CURRENT.with(|c| {
        c.borrow().as_ref().map(|m| {
            Arc::new(Meter {
                parent: Some(m.clone()),
                ..Meter::new(Some(m.limit()))
            })
        })
    })
}

/// Runs an optional computation `f` (one the layout may do without) on a
/// meter limited to what remains of the current thread's budget, less what
/// earlier optional computations that ran out set aside and `reserve` for
/// later required work; `None` when it
/// runs out, or is not run at all because nothing remains. A computation
/// that completes charges `stage` what it spent. One that runs out stops
/// there, is charged nothing (the caller goes on with the rest of its
/// budget) and sets its allowance aside, so all the uncharged work stays
/// within the limit. Fails only when the caller's meter was crossed by
/// other work. Without a current meter `f` runs unmetered.
pub(crate) fn optional<R>(stage: Stage, reserve: u64, f: impl FnOnce() -> R) -> Result<Option<R>, WorkLimit> {
    let Some(caller) = current() else {
        return Ok(Some(f()));
    };
    caller.charge(0, stage)?;
    let allowance = caller
        .limit()
        .saturating_sub(caller.spent())
        .saturating_sub(caller.aside.load(Ordering::Relaxed))
        .saturating_sub(reserve);
    if allowance == 0 {
        return Ok(None);
    }
    let meter = Arc::new(Meter {
        parent: Some(caller.clone()),
        ..Meter::new(Some(allowance))
    });
    let result = scope(Some(meter.clone()), f);
    if meter.exceeded() {
        caller.aside.fetch_add(allowance, Ordering::Relaxed);
        return Ok(None);
    }
    caller.charge(meter.spent(), stage)?;
    Ok(Some(result))
}

/// Runs `f`, work whose units the caller charges again later (or fails
/// before), on a meter limited to what remains of the current thread's
/// budget and charged nothing: as long as every unit `f` spends is charged
/// again afterwards, `f` running out means the caller runs out, and the
/// uncharged work stays within the limit. A computation in `f` that charges
/// fails once the meter is exceeded (by `f` or, through the caller's meter,
/// by other work). Without a current meter `f` runs unmetered.
pub(crate) fn uncharged<R>(f: impl FnOnce() -> R) -> R {
    let Some(caller) = current() else {
        return f();
    };
    let meter = Arc::new(Meter {
        parent: Some(caller.clone()),
        ..Meter::new(Some(caller.limit().saturating_sub(caller.spent())))
    });
    scope(Some(meter), f)
}

/// Charges `units` for `stage` to the current thread's meter, if any.
pub fn charge(units: u64, stage: Stage) -> Result<(), WorkLimit> {
    CURRENT.with(|c| match &*c.borrow() {
        Some(meter) => meter.charge(units, stage),
        None => Ok(()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LayoutOptions, LayoutRequest, MeasuredGraph};

    #[test]
    fn charges_fail_from_the_crossing_on() {
        use Stage::*;
        let meter = Arc::new(Meter::new(Some(10)));
        scope(Some(meter.clone()), || {
            assert!(charge(6, Ranking).is_ok());
            assert!(charge(4, Ordering).is_ok());
            assert_eq!(charge(1, Routing), Err(WorkLimit { limit: 10, stage: Routing }));
            // Later charges fail with the crossing charge's stage.
            assert_eq!(charge(0, Placement).unwrap_err().stage, Routing);
        });
        assert!(meter.exceeded());
        assert_eq!(meter.stage(), Some(Routing));
        // Outside the scope nothing is charged.
        assert!(charge(100, Output).is_ok());
        assert_eq!(meter.spent(), 11);
        // A child meter is bounded by the caller's whole budget: a
        // computation counted apart stops there, and charging its units
        // crosses the caller's limit too.
        let parent = Arc::new(Meter::new(Some(10)));
        scope(Some(parent.clone()), || {
            assert!(charge(4, Ranking).is_ok());
            let child = child().expect("a current meter");
            assert_eq!(child.limit(), 10);
            let stopped = scope(Some(child.clone()), || {
                charge(8, Ordering)?;
                charge(5, Ordering)
            });
            assert_eq!(stopped.unwrap_err().stage, Ordering);
            assert!(check(Layout).is_ok());
            assert!(charge(child.spent(), Ordering).is_err());
            assert!(check(Layout).is_err());
        });
        assert_eq!(parent.spent(), 17);
        // Without a caller's meter there is no child.
        assert!(child().is_none());
        let unlimited = Meter::new(None);
        assert!(unlimited.charge(u64::MAX, Output).is_ok());
        assert!(unlimited.charge(1, Output).is_ok());
        assert!(!unlimited.exceeded());
        // Every stage reads back.
        for stage in Stage::ALL {
            let m = Meter::new(Some(0));
            assert!(m.charge(1, stage).is_err());
            assert_eq!(m.stage(), Some(stage));
        }
    }

    #[test]
    fn an_optional_computation_runs_within_the_rest_of_the_budget() {
        use Stage::*;
        let meter = Arc::new(Meter::new(Some(10)));
        scope(Some(meter.clone()), || {
            charge(6, Ranking).unwrap();
            // Within the remaining 4 units: charged.
            let r = optional(Improvement, 0, || charge(3, Improvement)).unwrap();
            assert_eq!(r, Some(Ok(())));
            assert_eq!(meter.spent(), 9);
            // Beyond them: stopped, charged nothing, its allowance set
            // aside: a later optional computation gets nothing.
            let r = optional(Improvement, 0, || charge(2, Improvement)).unwrap();
            assert_eq!(r, None);
            assert_eq!(meter.spent(), 9);
            let r = optional::<()>(Improvement, 0, || unreachable!("nothing remains")).unwrap();
            assert_eq!(r, None);
            // Ordinary charges still get the rest.
            assert!(charge(1, Output).is_ok());
        });
        assert!(!meter.exceeded());
    }

    #[test]
    fn a_spent_meter_stops_every_meter_below_it() {
        use Stage::*;
        let root = Arc::new(Meter::new(Some(10)));
        let (child, grandchild) = scope(Some(root.clone()), || {
            let child = child().expect("a current meter");
            let grandchild = scope(Some(child.clone()), super::child).expect("the child");
            (child, grandchild)
        });
        assert!(grandchild.charge(5, Ordering).is_ok());
        assert!(root.charge(11, Placement).is_err());
        // Neither the child nor the grandchild crossed its own limit, yet
        // both stop: a meter above them is spent.
        for meter in [&child, &grandchild] {
            assert_eq!(meter.charge(1, Ordering), Err(WorkLimit { limit: 10, stage: Placement }));
        }
    }

    #[test]
    fn unit_counts_are_the_same_on_every_target() {
        // 65,537 routes: the pair count overflows 32 bits, the units do not.
        assert_eq!(pair_units(65_537), 65_537 * 65_536 / 2 / PAIRS_PER_UNIT);
        assert_eq!(pair_units(65_537), 134_219_776);
        assert_eq!(pair_units(0), 0);
        assert_eq!(pair_units(1), 0);
        assert_eq!(pair_units(usize::MAX), u64::MAX / 2 / PAIRS_PER_UNIT);
        assert_eq!(count_units([usize::MAX, usize::MAX, usize::MAX]), {
            let max = usize::MAX as u64;
            max.saturating_add(max).saturating_add(max)
        });
        assert_eq!(count_units([3, 4]), 7);
    }

    /// A request charging `meter`.
    fn metered<'a>(graph: &'a MeasuredGraph, options: &'a LayoutOptions, meter: &Arc<Meter>) -> LayoutRequest<'a> {
        let mut request = LayoutRequest::new(graph, options);
        request.meter = Some(meter.clone());
        request
    }

    /// Eight nodes, every pair of neighbours and some longer spans linked.
    fn graph() -> crate::MeasuredGraph {
        use crate::*;
        let mut g = MeasuredGraph::default();
        for i in 0..8 {
            g.add_node(Node::new(i), NodeMeasurement::new(i, 60.0, 30.0));
        }
        let pairs = [(0, 1), (1, 2), (2, 3), (0, 3), (1, 4), (4, 5), (5, 6), (2, 6), (6, 7), (0, 7)];
        for (i, &(a, b)) in pairs.iter().enumerate() {
            g.add_edge(
                Edge::new(i as u32, Endpoint::Node(NodeId(a)), Endpoint::Node(NodeId(b))),
                EdgeMeasurement::new(i as u32),
            );
        }
        g
    }

    #[test]
    fn a_spent_meter_fails_the_layout_and_an_ample_one_changes_nothing() {
        use crate::*;
        let graph = graph();
        let options = LayoutOptions::default();
        let free = layout(LayoutRequest::new(&graph, &options)).unwrap();
        let ample = Arc::new(Meter::new(None));
        let charged = layout(metered(&graph, &options, &ample)).unwrap();
        assert_eq!(charged.scene, free.scene);
        let spent = ample.spent();
        assert!(spent > 0);
        // The same units on a second run.
        let again = Arc::new(Meter::new(None));
        layout(metered(&graph, &options, &again)).unwrap();
        assert_eq!(again.spent(), spent);
        let tight = Arc::new(Meter::new(Some(spent / 2)));
        let result = layout(metered(&graph, &options, &tight));
        assert!(tight.exceeded());
        assert!(matches!(result, Err(LayoutError::WorkLimit(_))), "{result:?}");
        // A meter on the caller's thread does not reach a layout whose
        // request has none.
        let ambient = Arc::new(Meter::new(Some(0)));
        let bare = scope(Some(ambient.clone()), || layout(LayoutRequest::new(&graph, &options)));
        assert_eq!(bare.unwrap().scene, free.scene);
        assert_eq!(ambient.spent(), 0);
    }
}

#[cfg(test)]
mod isolation_tests {
    use super::*;
    use crate::*;

    /// A request charging `meter`.
    fn metered<'a>(graph: &'a MeasuredGraph, options: &'a LayoutOptions, meter: &Arc<Meter>) -> LayoutRequest<'a> {
        let mut request = LayoutRequest::new(graph, options);
        request.meter = Some(meter.clone());
        request
    }

    /// A layered graph large enough for several crossing reductions and
    /// ordering options: `n` nodes in rows of six, each linked to two nodes
    /// of the next row.
    fn grid(n: u32) -> MeasuredGraph {
        let mut g = MeasuredGraph::default();
        for i in 0..n {
            g.add_node(Node::new(i), NodeMeasurement::new(i, 50.0, 24.0));
        }
        let mut e = 0;
        for i in 0..n.saturating_sub(6) {
            for j in [i + 6, i + 6 + (i * 5 + 3) % 6 - (i % 6).min(3)] {
                if j < n && j != i {
                    g.add_edge(
                        Edge::new(e, Endpoint::Node(NodeId(i)), Endpoint::Node(NodeId(j))),
                        EdgeMeasurement::new(e),
                    );
                    e += 1;
                }
            }
        }
        g
    }

    fn spent(graph: &MeasuredGraph, limit: Option<u64>) -> (u64, bool) {
        let meter = Arc::new(Meter::new(limit));
        let result = layout(metered(graph, &LayoutOptions::default(), &meter));
        if limit.is_some_and(|l| meter.spent() > l) {
            assert!(matches!(result, Err(LayoutError::WorkLimit(_))), "{result:?}");
        }
        (meter.spent(), result.is_ok())
    }

    /// Two layers of `n` nodes, every top node linked to three bottom
    /// ones: no ranking pivots, so a crossing reduction does the first
    /// charged work.
    fn bipartite(n: u32) -> MeasuredGraph {
        let mut g = MeasuredGraph::default();
        for i in 0..2 * n {
            g.add_node(Node::new(i), NodeMeasurement::new(i, 40.0, 20.0));
        }
        let mut e = 0;
        for i in 0..n {
            for k in [1, 7, 13] {
                let j = n + (i * k + 5) % n;
                g.add_edge(
                    Edge::new(e, Endpoint::Node(NodeId(i)), Endpoint::Node(NodeId(j))),
                    EdgeMeasurement::new(e),
                );
                e += 1;
            }
        }
        g
    }

    // A closed group in a chain with cross-links: the finish routes two orders.
    fn finalist_graph(components: u32) -> MeasuredGraph {
        let mut graph = MeasuredGraph::default();
        for k in 0..components {
            let base = 12 * k;
            graph.add_group(Group::new(k), GroupMeasurement::new(k));
            for i in 0..12 {
                let mut node = Node::new(base + i);
                node.parent = (i < 6).then_some(GroupId(k));
                graph.add_node(node, NodeMeasurement::new(base + i, 50.0, 24.0));
            }
            for i in 0..12 {
                for j in [i + 1, (i * 5 + 5) % 12] {
                    if j < 12 && j != i {
                        let id = graph.semantic.edges.len() as u32;
                        graph.add_edge(
                            Edge::new(id, Endpoint::Node(NodeId(base + i)), Endpoint::Node(NodeId(base + j))),
                            EdgeMeasurement::new(id),
                        );
                    }
                }
            }
        }
        graph
    }

    #[test]
    fn optional_finalist_work_leaves_room_to_measure_the_layout() {
        let graph = finalist_graph(1);
        let (full, ok) = spent(&graph, None);
        assert!(ok);
        // One unit short of finishing both orders and measuring the result
        // (74,598 at introduction). The incumbent already fits.
        let (used, ok) = spent(&graph, Some(full - 1));
        assert!(ok && used < full, "spent {used} of {}", full - 1);
    }

    #[test]
    fn disconnected_finalists_preserve_the_incumbent_budget_and_scene() {
        let graph = finalist_graph(2);
        let options = LayoutOptions::default();
        let free = layout(LayoutRequest::new(&graph, &options)).unwrap();
        // Both limits fit the two incumbents; optional finishing of their
        // challengers must not exhaust the final scene measurement.
        for limit in [148_680, 149_231, 10_000_000] {
            let meter = Arc::new(Meter::new(Some(limit)));
            let result = layout(metered(&graph, &options, &meter)).unwrap();
            assert_eq!(result, free);
        }
    }

    #[test]
    fn a_tight_budget_stops_the_layout_early() {
        // The grid crosses tight limits in its ranking, the bipartite graph
        // (no pivots) inside a crossing reduction.
        for graph in [grid(36), bipartite(24)] {
            let (full, ok) = spent(&graph, None);
            assert!(ok && full > 1000, "{full}");
            // Reductions and planned-ahead solves count on bounded meters of
            // their own: a spent budget stops the layout well before its end.
            for limit in [1, full / 100, full / 10, full / 2] {
                let (used, ok) = spent(&graph, Some(limit));
                assert!(!ok, "limit {limit}");
                assert!(used < full, "limit {limit}: {used} of {full}");
                // The same units on another run.
                assert_eq!(spent(&graph, Some(limit)), (used, false));
            }
            assert_eq!(spent(&graph, Some(full)), (full, true));
        }
    }
}

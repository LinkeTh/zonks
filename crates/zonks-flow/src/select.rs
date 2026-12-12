//! Candidate identity and selection: what a solve builds
//! (`CandidateSpec`), the complete candidate it returns, and how the engine
//! judges candidates (`Selection`, the selection rule).
//!
//! Candidates are judged in a fixed order (a round's candidates by
//! alignment).
use crate::recorder::Recorded;
use crate::{diagnostics::*, model::*, route::Router, scope::Variant};

/// What a solve builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CandidateSpec {
    /// The Brandes–Köpf alignment of coordinate assignment (0..4).
    pub alignment: usize,
    /// Align portals and label carriers to their docks before routing.
    pub align_attachments: bool,
    pub variant: Variant,
    /// The least track reserve of a rank gap (`scope::position::along`).
    pub track_floor: TrackFloor,
}
/// The least number of tracks a rank gap reserves, whatever its connectors
/// are predicted to need: the gap holds the larger of the two
/// (`scope::position::along`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrackFloor {
    /// One track per [`CONNECTORS_PER_TRACK`] connectors crossing the gap
    /// (the single candidate, and the ordering stage's placements where a
    /// scope reads its children's placements: `engine::ordering`).
    Spanning,
    /// One track per [`CONNECTORS_PER_TRACK`] connectors crossing the gap that
    /// bend, at most [`ROOM_PER_TRACK`] per track they are predicted to need,
    /// plus one; straight ones need no working room (the ordering stage's
    /// placements but where a scope reads its children's placements, and
    /// every routed order of an attempt: `engine::finish`).
    Bending,
}
/// Connectors per track of the default [`TrackFloor`]: one track per two
/// connectors, the channel planner's and the search's working room.
pub(crate) const CONNECTORS_PER_TRACK: usize = 2;
/// The most tracks the [`TrackFloor::Bending`] floor reserves per track its
/// connectors are predicted to need, plus one: the predicted track and as
/// much again as working room for the channel planner and the search.
pub(crate) const ROOM_PER_TRACK: usize = 2;
impl CandidateSpec {
    /// The `k`-th initial spec (`k` < 4): alignment `k`; all but the first
    /// align attachments.
    pub fn initial(k: usize) -> Self {
        debug_assert!(k < 4);
        Self {
            alignment: k,
            align_attachments: k > 0,
            variant: Variant::default(),
            track_floor: TrackFloor::Spanning,
        }
    }
}

/// A complete, validated solve.
#[derive(Clone)]
pub(crate) struct Candidate {
    pub scene: LayoutScene,
    pub metrics: QualityMetrics,
    pub diagnostics: Vec<Diagnostic>,
    /// Its crossing attribution (feature `attribution`).
    pub record: Recorded<Box<crate::attribution::CandidateRecord>>,
}
/// The selection order of complete, measured drawings (the fields compare
/// in this order). Area is finite and nonnegative when a scene passes
/// measurement.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct Measures {
    double_pairs: usize,
    crossings: usize,
    bends: usize,
    area: f64,
}

impl Measures {
    fn of(scene: &LayoutScene, m: &QualityMetrics, compare_pairs: bool) -> Result<Self, LayoutError> {
        let double_pairs = if compare_pairs && m.crossings >= 2 {
            crate::geometry::SimplifiedRoutes::new(scene.edges.iter().map(|edge| edge.points.as_slice())).double_pairs()?
        } else {
            0
        };
        Ok(Self {
            double_pairs,
            crossings: m.crossings,
            bends: m.bends,
            area: m.area,
        })
    }
}

/// Compare two finished drawings in the selection order; where they are
/// equal in it, the one with the shorter routes (by more than `EPSILON`) is
/// the better, as it was before the order: an exchange that only shortens
/// the routes is kept. If either has at most one crossing, total crossings
/// decide every possible pair-count difference.
pub(crate) fn compare(
    scene: &LayoutScene,
    m: &QualityMetrics,
    incumbent: &LayoutScene,
    original: &QualityMetrics,
) -> Result<std::cmp::Ordering, LayoutError> {
    let compare_pairs = m.crossings.min(original.crossings) >= 2;
    let candidate = Measures::of(scene, m, compare_pairs)?;
    let held = Measures::of(incumbent, original, compare_pairs)?;
    let order = candidate.partial_cmp(&held).expect("measurement checked finite area");
    Ok(order.then_with(|| {
        let within = crate::geometry::EPSILON;
        let (shorter, longer) = (
            m.route_length + within < original.route_length,
            original.route_length + within < m.route_length,
        );
        longer.cmp(&shorter)
    }))
}

/// A complete solve not validated yet (`engine::solve_unchecked`): the
/// selection validates a solve only when it would choose it
/// (`initial_round`, and the early alignment check in `engine::finish`), which chooses
/// the same candidates as validating each, since an invalid solve is only
/// ever left out of the choice. A build that records attribution
/// (`recorder::RECORDING`) validates every solve where it is built, so a
/// failed candidate's record keeps its outcome. A layout that defers the
/// validation to its assembled scene (`components::Validation::Deferred`)
/// takes every solve as valid but a grid's with a shared track
/// (`validate::tracks`: its retry, `Repairs::protect_stubs`, runs in every
/// build): it chooses as validating each when each is.
pub(crate) struct Unchecked {
    candidate: Candidate,
    /// Already validated (or taken as valid).
    checked: bool,
    /// Taken as valid once its tracks pass (`Validation::Deferred`).
    deferred: bool,
}
impl Unchecked {
    pub fn new(candidate: Candidate, checked: bool) -> Self {
        Self {
            candidate,
            checked,
            deferred: false,
        }
    }
    /// A solve of a deferred layout, checked only for shared tracks.
    pub fn deferred(candidate: Candidate) -> Self {
        Self {
            candidate,
            checked: false,
            deferred: true,
        }
    }
    /// The solve, for judging it before it is validated.
    pub fn get(&self) -> &Candidate {
        &self.candidate
    }
    /// Validate the solve now (`check`), keeping it unchecked only in name:
    /// a later `check` returns it at once.
    pub fn validate(&mut self, request: &LayoutRequest<'_>) -> Result<(), LayoutError> {
        if !self.checked {
            let (graph, options, scene) = (request.graph, request.options, &self.candidate.scene);
            if !self.deferred {
                crate::validate::built(graph, options, scene)?;
            } else if options.placement.is_grid() {
                crate::validate::tracks(graph, options, scene)?;
            }
            self.checked = true;
        }
        Ok(())
    }
    /// The candidate once its scene passes `validate::built` (a violated
    /// engine invariant is `LayoutError::Internal`).
    pub fn check(mut self, request: &LayoutRequest<'_>) -> Result<Candidate, LayoutError> {
        self.validate(request)?;
        Ok(self.candidate)
    }
}

/// A finished solve as the selection counts it: validated (`Candidate`) or
/// not yet (`Unchecked`).
pub(crate) trait Solved {
    fn candidate_mut(&mut self) -> &mut Candidate;
}
impl Solved for Candidate {
    fn candidate_mut(&mut self) -> &mut Candidate {
        self
    }
}
impl Solved for Unchecked {
    fn candidate_mut(&mut self) -> &mut Candidate {
        &mut self.candidate
    }
}

/// The work of every judged solve.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Work {
    /// Complete solves attempted (`QualityMetrics::candidates`).
    pub attempts: usize,
    /// Search expansions of the rounds' candidates (the component's budget).
    pub searched: usize,
    /// Every solve's other route search work.
    pub search: SearchWork,
}

impl Work {
    /// Add this work to `m` (a component's metrics that already count the
    /// work of another attempt).
    pub fn add_to(&self, m: &mut QualityMetrics) {
        m.search_expansions += self.searched;
        m.add_search_work(&self.search);
        m.candidates += self.attempts;
    }
}

/// The winner and the work spent by every solve of one component.
pub(crate) struct Selection<'a> {
    request: &'a LayoutRequest<'a>,
    /// The best valid solve of the round, with stable candidate-order ties.
    pub winner: Option<Candidate>,
    /// Engine invariant failures of discarded candidates, reported with
    /// the result.
    internal: Vec<Diagnostic>,
    /// Tests that inject an engine invariant failure: record it without
    /// failing debug builds.
    #[cfg(test)]
    pub injected: bool,
    pub work: Work,
    /// Every judged solve's record (feature `attribution`).
    pub records: Recorded<Vec<crate::attribution::CandidateRecord>>,
}
impl<'a> Selection<'a> {
    pub fn new(request: &'a LayoutRequest<'a>) -> Self {
        Self {
            request,
            winner: None,
            internal: vec![],
            #[cfg(test)]
            injected: false,
            work: Work::default(),
            records: Recorded::default(),
        }
    }

    /// Count a finished solve's work, record it (feature `attribution`) and
    /// return it with the given refinement round. An engine invariant
    /// failure is kept for the result's diagnostics (and fails debug
    /// builds).
    pub fn consider<S: Solved>(
        &mut self,
        spec: &CandidateSpec,
        result: Result<S, LayoutError>,
        router: &mut Router,
        round: usize,
    ) -> Result<S, LayoutError> {
        let mut result = result;
        self.records.with(|records| note(records, &mut result, router, round, spec));
        let w = &mut self.work;
        w.attempts += 1;
        w.searched += router.expanded;
        w.search.add(&router.work);
        if let Err(LayoutError::Internal(d)) = &result {
            self.invariant_failed(d);
        }
        result.map(|mut complete| {
            complete.candidate_mut().metrics.refinement_rounds = round;
            complete
        })
    }

    /// An engine invariant failure, kept (once) for the result's
    /// diagnostics; it fails debug builds.
    fn invariant_failed(&mut self, d: &Diagnostic) {
        #[cfg(test)]
        let injected = self.injected;
        #[cfg(not(test))]
        let injected = false;
        debug_assert!(injected, "engine invariant failed: {d:?}");
        if !self.internal.contains(d) {
            self.internal.push(d.clone());
        }
    }

    /// A failure outside a solve that discards only the work it belonged
    /// to (an order that could not be placed): kept like a discarded
    /// candidate's engine invariant failure, whatever its kind, since only
    /// invariant failures are expected there.
    pub fn discarded(&mut self, error: &LayoutError) {
        // A spent work budget is no invariant failure (the layout fails on
        // the meter).
        if matches!(error, LayoutError::WorkLimit(_)) {
            return;
        }
        if let Some(d) = error.diagnostic() {
            self.invariant_failed(d);
        }
    }

    /// Take the first valid solve in the selection order, with candidate order
    /// breaking ties. With an exhausted search budget, validate the rest too
    /// so the round can report all its errors in original candidate order.
    pub fn initial_round(&mut self, outcomes: Vec<Result<Unchecked, LayoutError>>, exact: bool) -> Result<Vec<LayoutError>, LayoutError> {
        debug_assert!(self.winner.is_none());
        let mut errors = vec![];
        let mut few = vec![];
        let mut many = vec![];
        for (i, outcome) in outcomes.into_iter().enumerate() {
            match outcome {
                Ok(u) if u.get().metrics.crossings < 2 => few.push((i, u)),
                Ok(u) => many.push((i, u)),
                Err(error) => errors.push((i, error)),
            }
        }
        // Every solve with at most one crossing beats every solve with two
        // or more. Only score the latter against one another if the former
        // all failed validation. An exact round still validates the rest.
        'groups: for (group, may_repeat) in [(few, false), (many, true)] {
            let compare_pairs = may_repeat && self.winner.is_none() && group.len() > 1;
            let mut candidates = Vec::with_capacity(group.len());
            for (i, u) in group {
                let c = u.get();
                candidates.push((Measures::of(&c.scene, &c.metrics, compare_pairs)?, i, u));
            }
            if self.winner.is_none() {
                candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("measurement checked finite area"));
            }
            for (_, i, u) in candidates {
                match self.validated(u.check(self.request)) {
                    Ok(c) => {
                        self.winner.get_or_insert(c);
                        if !exact {
                            break 'groups;
                        }
                    }
                    Err(e) => errors.push((i, e)),
                }
            }
        }
        errors.sort_unstable_by_key(|(i, _)| *i);
        Ok(errors.into_iter().map(|(_, e)| e).collect())
    }

    /// The `result` of a validation; a violated engine invariant is kept
    /// like a solve's (`invariant_failed`).
    fn validated<T>(&mut self, result: Result<T, LayoutError>) -> Result<T, LayoutError> {
        if let Err(LayoutError::Internal(d)) = &result {
            self.invariant_failed(d);
        }
        result
    }

    /// The engine invariant failures of discarded candidates (reported with
    /// the result, or with the error when no candidate completes).
    pub fn internal(&self) -> &[Diagnostic] {
        &self.internal
    }

    /// The winner, accounting for every attempted solve.
    pub fn finish(mut self) -> (Option<Candidate>, Recorded<Vec<crate::attribution::CandidateRecord>>) {
        if let Some(mut winner) = self.winner.take() {
            // A solve counts no search work in its metrics: this sets it.
            self.work.add_to(&mut winner.metrics);
            winner.diagnostics.append(&mut self.internal);
            self.records.with(|records| {
                winner.record.read(|w| {
                    if let Some(r) = records.get_mut(w.trial) {
                        r.selected = true;
                    }
                });
            });
            self.winner = Some(winner);
        }
        (self.winner, self.records)
    }
}
/// The failures of one round: its last ordinary failure, and its first
/// engine invariant failure.
#[derive(Default)]
pub(crate) struct RoundErrors {
    last: Option<LayoutError>,
    internal: Option<LayoutError>,
}
impl RoundErrors {
    pub fn note(&mut self, error: LayoutError) {
        // A scene's failure counts as an ordinary one whatever its kind
        // (`validate::scene_failures`).
        if matches!(error, LayoutError::Internal(_)) && crate::validate::scene_failures(&error).is_none() {
            self.internal.get_or_insert(error);
        } else {
            self.last = Some(error);
        }
    }
    /// What the round failed with: its last ordinary failure (an internal
    /// failure never hides another candidate's), else its internal one.
    pub fn error(self) -> Option<LayoutError> {
        self.last.or(self.internal)
    }
}

/// The error a component fails with: `error`, its diagnostic relating the
/// discarded candidates' engine invariant failures (except its own).
pub(crate) fn report(mut error: LayoutError, internal: &[Diagnostic]) -> LayoutError {
    if let Some(d) = error.diagnostic_mut() {
        let own = d.clone();
        d.relate(internal.iter().filter(|&i| *i != own).cloned());
    }
    error
}

/// Record a judged solve (crossing attribution): its round, or
/// why it failed.
fn note<S: Solved>(
    records: &mut Vec<crate::attribution::CandidateRecord>,
    result: &mut Result<S, LayoutError>,
    router: &mut Router,
    round: usize,
    spec: &CandidateSpec,
) {
    let trial = records.len();
    let partial = router.probe.get_mut().and_then(|p| p.partial.take());
    let record = match result {
        Ok(c) => {
            let r = c.candidate_mut().record.get_mut().expect("candidate records exist with the feature");
            r.trial = trial;
            r.round = round;
            r.outcome = "ok".into();
            // Every candidate is admitted: none has an incumbent.
            r.admitted = true;
            (**r).clone()
        }
        Err(error) => {
            let code = error.diagnostic().map_or(String::new(), |d| d.code.clone());
            // What the candidate completed before failing: stages it did
            // not reach are absent.
            let mut record = partial.map_or_else(|| record_of(spec), |r| *r);
            record.trial = trial;
            record.round = round;
            record.outcome = code;
            record.failure = error.diagnostic().cloned();
            record.admitted = false;
            record
        }
    };
    records.push(record);
}
/// A record holding a solve's identity.
pub(crate) fn record_of(spec: &CandidateSpec) -> crate::attribution::CandidateRecord {
    crate::attribution::CandidateRecord {
        candidate: spec.alignment,
        alignment: spec.alignment,
        variant: format!("{:?}", spec.variant),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests;

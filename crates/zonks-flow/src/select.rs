//! Candidate identity and selection: what a solve builds (`Structure`,
//! `CandidateSpec`), the complete candidate it returns, and how the engine
//! judges candidates (`Selection`, the trade rule).
//!
//! Candidates are judged in a fixed order (a round's candidates by
//! alignment, then the runners-up of a failed order, each in their own
//! order).
use crate::recorder::Recorded;
use crate::{diagnostics::*, model::*, route::Router, scope::Variant};

/// A component's layout structure, from its visible connectors and their work in each scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Structure {
    /// Below the threshold in every scope: transits (dense links, as in
    /// every structure) spaced like other vertices.
    Sparse,
    /// A transit at every layer a long connector passes, transits spaced
    /// for lines.
    Large,
    /// Below the component threshold, but one scope reaches it with its label vertices.
    LargeScope,
}
impl Structure {
    pub fn of(request: &LayoutRequest<'_>, hierarchy: &crate::hierarchy::Hierarchy) -> Self {
        let graph = request.graph;
        let threshold = request.options.large_layout_connectors;
        let visible = graph.semantic.edges.iter().filter(|e| e.visible).count();
        if visible >= threshold {
            return Self::Large;
        }
        // Each connector contributes at most one segment and one label to a scope.
        if threshold != default_large_layout_connectors() || visible < threshold.div_ceil(2) {
            return Self::Sparse;
        }
        let mut load = vec![0; hierarchy.scopes.len()];
        for (edge, plan) in graph.semantic.edges.iter().zip(&hierarchy.edges) {
            if !edge.visible {
                continue;
            }
            for segment in &plan.segments {
                load[segment.scope.0 as usize] += 1;
            }
            if graph.edge(edge.id).label.is_some() {
                load[hierarchy.layout_owner(plan).0 as usize] += 1;
            }
        }
        if load.into_iter().any(|n| n >= threshold) {
            Self::LargeScope
        } else {
            Self::Sparse
        }
    }
    pub fn large(self) -> bool {
        self != Self::Sparse
    }
}

/// What a solve builds beyond the component's structure.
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
    /// (the single candidate, and the ordering options' placements where a
    /// scope reads its children's placements: `engine::ordering`).
    Spanning,
    /// One track per [`CONNECTORS_PER_TRACK`] connectors crossing the gap that
    /// bend, at most [`ROOM_PER_TRACK`] per track they are predicted to need,
    /// plus one; straight ones need no working room (the ordering options'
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
    /// The crossings of its layer orders, summed over its layout scopes
    /// (`ScopeGeometry::order_crossings`).
    pub order_crossings: usize,
    /// Its crossing attribution (feature `attribution`).
    pub record: Recorded<Box<crate::attribution::CandidateRecord>>,
}
impl Candidate {
    pub fn measures(&self) -> Measures {
        Measures::of(&self.metrics)
    }
}

/// What the trade rule (`admitted`) compares: crossings, bends and area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Measures {
    pub crossings: usize,
    pub bends: usize,
    pub area: f64,
}
impl Measures {
    pub fn of(m: &QualityMetrics) -> Self {
        Self {
            crossings: m.crossings,
            bends: m.bends,
            area: m.area,
        }
    }
}

/// A complete solve not validated yet (`engine::solve_unchecked`): the
/// selection validates a solve only when it would choose it
/// (`initial_round`, `pick`, `settle`, `finish`; the finish when it decides
/// by one: `engine::finish`), which chooses
/// the same candidates as validating each, since an invalid solve is only
/// ever left out of the choice. A build that records attribution
/// (`recorder::RECORDING`) validates every solve where it is built, so a
/// failed candidate's record keeps its outcome.
pub(crate) struct Unchecked {
    candidate: Candidate,
    /// Already validated.
    checked: bool,
}
impl Unchecked {
    pub fn new(candidate: Candidate, checked: bool) -> Self {
        Self { candidate, checked }
    }
    /// The solve, for judging it before it is validated.
    pub fn get(&self) -> &Candidate {
        &self.candidate
    }
    /// Validate the solve now (`check`), keeping it unchecked only in name:
    /// a later `check` returns it at once.
    pub fn validate(&mut self, request: &LayoutRequest<'_>) -> Result<(), LayoutError> {
        if !self.checked {
            crate::validate::built(request.graph, request.options, &self.candidate.scene)?;
            self.checked = true;
        }
        Ok(())
    }
    /// The candidate once its scene passes `validate::built` (a violated
    /// engine invariant is `LayoutError::Internal`).
    pub fn check(self, request: &LayoutRequest<'_>) -> Result<Candidate, LayoutError> {
        if !self.checked {
            crate::validate::built(request.graph, request.options, &self.candidate.scene)?;
        }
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

/// Where in the selection a solve runs.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Phase {
    /// A candidate of a round (`engine::rounds`): its search counts against
    /// the component's budget.
    Initial,
    /// Another order of a round whose chosen order failed
    /// (`engine::rounds`): it explores beyond the budgeted search.
    RunnerUp,
}
impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Initial => "initial",
            Phase::RunnerUp => "runner-up",
        }
    }
}

/// The work of every judged solve.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Work {
    /// Complete solves attempted (`QualityMetrics::candidates`).
    pub attempts: usize,
    /// Search expansions of the rounds' candidates (the component's budget).
    pub searched: usize,
    /// Search expansions of the runners-up (the other orders of a round
    /// whose chosen order failed).
    pub explored: usize,
    /// Every solve's other route search work.
    pub search: SearchWork,
}

impl Work {
    /// Add this work to `m` (a component's metrics that already count the
    /// work of another attempt).
    pub fn add_to(&self, m: &mut QualityMetrics) {
        m.search_expansions += self.searched;
        m.exploration_expansions += self.explored;
        m.add_search_work(&self.search);
        m.candidates += self.attempts;
    }
}

/// The candidates judged for one component: the winner, every complete
/// candidate of its round, and the work spent.
pub(crate) struct Selection<'a> {
    request: &'a LayoutRequest<'a>,
    /// The best candidate so far (by `quality` among a round's candidates,
    /// then replaced only by admitted contenders, runners-up and trials).
    pub winner: Option<Candidate>,
    /// Every complete candidate of a round, for the trade-rule checks, with
    /// whether its scene is valid once known (`Unchecked`: a contender is
    /// validated only when it would replace the winner).
    contenders: Vec<(Candidate, Option<bool>)>,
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
    /// The round's winner's measures, which bound the area trades
    /// (`admitted`) once its improvement starts (`set_reference`).
    reference: Option<Measures>,
}
impl<'a> Selection<'a> {
    pub fn new(request: &'a LayoutRequest<'a>) -> Self {
        Self {
            request,
            winner: None,
            contenders: vec![],
            internal: vec![],
            #[cfg(test)]
            injected: false,
            work: Work::default(),
            records: Recorded::default(),
            reference: None,
        }
    }

    /// Fix the round's `winner` as the reference of the area trades: every
    /// later trade is bounded against it, so trades never compound.
    pub fn set_reference(&mut self, winner: &Candidate) {
        self.reference = Some(winner.measures());
    }

    /// Whether the trade rule admits `alternative` against `incumbent`, with
    /// the area trades bounded by the reference (before it is set, the
    /// incumbent: the round's winner).
    fn admits(&self, incumbent: Measures, alternative: Measures) -> bool {
        admitted(incumbent, alternative, self.reference.unwrap_or(incumbent))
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
        phase: Phase,
        round: usize,
    ) -> Result<S, LayoutError> {
        let mut result = result;
        self.records.with(|records| note(records, &mut result, router, phase, round, spec));
        let w = &mut self.work;
        w.attempts += 1;
        match phase {
            Phase::Initial => w.searched += router.expanded,
            Phase::RunnerUp => w.explored += router.expanded,
        }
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
    /// to (a left-out ordering option): kept like a discarded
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

    /// A complete candidate of a round: a contender, and the winner when its
    /// `quality` is the best so far.
    pub fn initial(&mut self, complete: Candidate) {
        self.contenders.push((complete.clone(), Some(true)));
        let score = self.quality(&complete);
        if self.winner.as_ref().is_none_or(|b| score < self.quality(b)) {
            self.winner = Some(complete);
        }
    }

    /// A round's outcomes, in candidate order: the complete solves
    /// are validated in `quality` order (candidate order on ties) up to the
    /// first valid one, which wins the round as validating each and keeping
    /// the best (`initial`) would choose; the solves after it stay unchecked
    /// contenders, which can only replace a later winner (`settle`). With
    /// `exact` (the round's errors decide what the layout reports: an
    /// exhausted budget) every solve is validated. Returns the round's
    /// errors in candidate order, a failed validation included; when no
    /// solve is valid, every one was validated, so they are all there.
    pub fn initial_round(&mut self, outcomes: Vec<Result<Unchecked, LayoutError>>, exact: bool) -> Vec<LayoutError> {
        enum State {
            Solved(Unchecked),
            Valid(Candidate),
            Failed(LayoutError),
        }
        let mut states: Vec<Option<State>> = outcomes.into_iter().map(|o| Some(o.map_or_else(State::Failed, State::Solved))).collect();
        // A score that is not finite (NaN) does not order, so the lazy scan
        // below could pick another solve than `initial` does over the valid
        // ones: then every solve is validated, in candidate order.
        let exact = exact
            || states
                .iter()
                .any(|state| matches!(state, Some(State::Solved(u)) if !self.quality(u.get()).is_finite()));
        loop {
            // The first unchecked solve of least `quality` (`initial`'s
            // choice among the valid ones when it is valid), or with `exact`
            // the first unchecked one. With finite scores the first valid
            // solve found is the one `initial` picks among the valid ones
            // (its comparison: the first solve, replaced only by a strictly
            // smaller score; invalid solves only leave the scan).
            let mut next: Option<(usize, f64)> = None;
            for (i, state) in states.iter().enumerate() {
                if let Some(State::Solved(u)) = state {
                    let score = self.quality(u.get());
                    if next.is_none_or(|(_, best)| !exact && score < best) {
                        next = Some((i, score));
                    }
                }
            }
            let Some((i, _)) = next else {
                break;
            };
            let state = match states[i].take().expect("a state") {
                State::Solved(u) => match self.validate(u) {
                    Ok(c) => State::Valid(c),
                    Err(e) => State::Failed(e),
                },
                state => state,
            };
            let valid = matches!(state, State::Valid(_));
            states[i] = Some(state);
            if valid && !exact {
                break;
            }
        }
        let mut errors = vec![];
        for state in states.into_iter().flatten() {
            match state {
                State::Valid(c) => self.initial(c),
                State::Solved(u) => self.contenders.push((u.candidate, None)),
                State::Failed(e) => errors.push(e),
            }
        }
        errors
    }

    /// `u`'s candidate once its scene is valid (`Unchecked::check`); a
    /// violated engine invariant is kept like a solve's
    /// (`invariant_failed`).
    fn validate(&mut self, u: Unchecked) -> Result<Candidate, LayoutError> {
        let result = u.check(self.request);
        if let Err(LayoutError::Internal(d)) = &result {
            self.invariant_failed(d);
        }
        result
    }

    /// Whether `challenger` replaces `holder`: admitted against it (with a
    /// smaller trade score, within the area bound when it saves only bends; a
    /// smaller area at equal crossings and bends; or as an area trade).
    pub fn beats(&self, challenger: &Candidate, holder: &Candidate) -> bool {
        self.admits(holder.measures(), challenger.measures())
    }

    /// Whether `c` is a complete candidate of a round (built from its round's
    /// placement cache; tests of the lazy validation).
    /// (A contender not validated yet with `c`'s scene would be as valid
    /// as `c`: validation reads only the scene.)
    #[cfg(test)]
    pub fn is_contender(&self, c: &Candidate) -> bool {
        self.contenders.iter().any(|(k, valid)| *valid != Some(false) && k.scene == c.scene)
    }

    /// Whether contender `i` would replace `holder` ([`Self::beats`]),
    /// validating it only then.
    fn contender_beats(&mut self, i: usize, holder: &Candidate) -> bool {
        let request = self.request;
        if !self.beats(&self.contenders[i].0, holder) {
            return false;
        }
        if let Some(valid) = self.contenders[i].1 {
            return valid;
        }
        let result = crate::validate::built(request.graph, request.options, &self.contenders[i].0.scene);
        if let Err(LayoutError::Internal(d)) = &result {
            self.invariant_failed(d);
        }
        let valid = result.is_ok();
        self.contenders[i].1 = Some(valid);
        valid
    }

    /// The engine invariant failures of discarded candidates (reported with
    /// the result, or with the error when no candidate completes).
    pub fn internal(&self) -> &[Diagnostic] {
        &self.internal
    }

    /// Let every contender the trade rule admits against the winner replace
    /// it (`finish` repeats it).
    pub fn settle(&mut self) {
        if let Some(mut winner) = self.winner.take() {
            for i in 0..self.contenders.len() {
                if self.contender_beats(i, &winner) {
                    winner = self.contenders[i].0.clone();
                }
            }
            self.winner = Some(winner);
        }
    }

    /// Settle the routed candidates, then finish the winner's geometry
    /// (compaction and balance, with no work held in reserve).
    pub fn finish(
        mut self,
        mut finish_geometry: impl FnMut(&mut Candidate, u64) -> Result<(), LayoutError>,
    ) -> Result<(Option<Candidate>, Recorded<Vec<crate::attribution::CandidateRecord>>), LayoutError> {
        self.settle();
        self.contenders.clear();
        if let Some(mut winner) = self.winner.take() {
            finish_geometry(&mut winner, 0)?;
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
        Ok((self.winner, self.records))
    }

    fn quality(&self, c: &Candidate) -> f64 {
        quality(&c.metrics, self.request.options, self.request.graph)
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

/// Bends one crossing may cost: the trade rule (`admitted`, `trade_score`)
/// and the rounds' `quality` both weigh a crossing as this many bends.
pub(crate) const BENDS_PER_CROSSING: usize = 8;

/// A bend's weight in `quality` (a crossing weighs `BENDS_PER_CROSSING` of
/// them).
const BEND_WEIGHT: f64 = 0.5;

/// Area trades: an alternative of at most this fraction of the reference's
/// area (`admitted`), one step ...
pub(crate) const AREA_TRADE: f64 = 0.8;
/// ... may have this many percent more crossings than the reference per
/// step (at least one more, rounded up) ...
pub(crate) const AREA_TRADE_CROSSINGS_PERCENT: usize = 2;
/// ... and this many percent more bends per step (rounded up): at most
/// `AREA_TRADE`^`k` of the area, `k` steps, allows `k` times as many ...
pub(crate) const AREA_TRADE_BENDS_PERCENT: usize = 10;
/// ... up to this many steps (0.8^6: about a quarter of the area). The
/// steps price area both ways: a solve that saves crossings and grows the
/// area by `k` steps must save more than `k` steps' crossings.
pub(crate) const AREA_TRADE_STEPS: usize = 6;

/// Whether an alternative may replace the incumbent (`reference`: the
/// component's round winner, `Selection::set_reference`):
/// - better: no more crossings, at most `BENDS_PER_CROSSING` more bends per
///   crossing saved and strictly better by `trade_score`; saving only bends,
///   it grows the area by at most the inverse of `AREA_TRADE` beyond the
///   smaller of the incumbent's and the reference's (so such admissions do
///   not compound); saving crossings, a solve whose area is `k` steps
///   larger than the incumbent's (`trade_steps_of`) saves more than `k`
///   steps' crossings of it (`traded_crossings`), unless it has none;
/// - or the same crossings and bends and a smaller area;
/// - or an area trade into the reference's trade region (`in_trade`: `k` ≥ 1
///   steps of its area, at most `k` times `AREA_TRADE_CROSSINGS_PERCENT`
///   more crossings and `AREA_TRADE_BENDS_PERCENT` more bends than it): from
///   an incumbent outside the region, with a smaller area and within the
///   same allowance of the incumbent's crossings and bends too.
///
/// Leaving the region takes a better solve that also saves more than the
/// incumbent's allowance (`trade_score` of the extra crossings and bends,
/// at the incumbent's steps): else the reference itself, still a contender
/// (`settle`, `finish`), would undo the trade; and a better solve within
/// the region must also lower its trade score less its own allowance
/// (`potential`: a larger area has fewer steps, so less allowance). So the
/// potential never grows, and drops or the area does with every
/// admission: admissions never cycle, and a solve in the region never
/// strays beyond the reference's allowance.
pub(crate) fn admitted(incumbent: Measures, alternative: Measures, reference: Measures) -> bool {
    let (c0, b0) = (incumbent.crossings, incumbent.bends);
    let (c, b) = (alternative.crossings, alternative.bends);
    let better = c <= c0
        && b <= b0 + BENDS_PER_CROSSING * (c0 - c)
        && trade_score(c, b) < trade_score(c0, b0)
        && (c < c0 || alternative.area * AREA_TRADE <= incumbent.area.min(reference.area))
        && (c == 0 || c == c0 || c0 - c > traded_crossings(c0, trade_steps_of(incumbent.area, alternative.area)));
    let smaller = alternative.area < incumbent.area;
    match (in_trade(incumbent, reference), in_trade(alternative, reference)) {
        (true, false) => {
            let (crossings, bends) = trade_allowance(reference, trade_steps(incumbent, reference));
            better && trade_score(c, b) + trade_score(crossings, bends) < trade_score(c0, b0)
        }
        (false, true) => {
            let (crossings, bends) = trade_allowance(reference, trade_steps(alternative, reference));
            better || (smaller && (c, b) == (c0, b0)) || (smaller && c <= c0 + crossings && b <= b0 + bends)
        }
        (true, true) => {
            let potential = |m: Measures| potential(m, reference);
            (better && potential(alternative) < potential(incumbent)) || (smaller && (c, b) == (c0, b0))
        }
        (false, false) => better || (smaller && (c, b) == (c0, b0)),
    }
}

/// A solve's trade score less the allowance of its steps (`trade_allowance`)
/// when it is in `reference`'s trade region (`admitted`'s potential).
fn potential(m: Measures, reference: Measures) -> i64 {
    let score = |(c, b): (usize, usize)| trade_score(c, b) as i64;
    let own = score((m.crossings, m.bends));
    if in_trade(m, reference) {
        own - score(trade_allowance(reference, trade_steps(m, reference)))
    } else {
        own
    }
}

/// How many area trades `area` is below `reference`: the largest `k` up to
/// `AREA_TRADE_STEPS` with at most `AREA_TRADE`^`k` of it; none unless it is
/// smaller (a NaN area or reference has none).
pub(crate) fn trade_steps_of(area: f64, reference: f64) -> usize {
    if area.partial_cmp(&reference) != Some(std::cmp::Ordering::Less) {
        return 0;
    }
    std::iter::successors(Some(reference * AREA_TRADE), |bound| Some(bound * AREA_TRADE))
        .take(AREA_TRADE_STEPS)
        .take_while(|&bound| area <= bound)
        .count()
}

fn trade_steps(m: Measures, reference: Measures) -> usize {
    trade_steps_of(m.area, reference.area)
}

/// The crossings an area trade of `steps` steps may add to `crossings`:
/// `AREA_TRADE_CROSSINGS_PERCENT` per step (rounded up), at least one;
/// none without a step. A solve that saves crossings but is `steps` larger
/// than the incumbent must save more than this many of the incumbent's.
pub(crate) fn traded_crossings(crossings: usize, steps: usize) -> usize {
    if steps == 0 {
        return 0;
    }
    (crossings * AREA_TRADE_CROSSINGS_PERCENT * steps).div_ceil(100).max(1)
}

/// The crossings and bends an area trade of `steps` steps may add to
/// `reference`'s.
fn trade_allowance(reference: Measures, steps: usize) -> (usize, usize) {
    (
        traded_crossings(reference.crossings, steps),
        (reference.bends * AREA_TRADE_BENDS_PERCENT * steps).div_ceil(100),
    )
}

/// Whether `m` is in `reference`'s trade region: at least one step of
/// `AREA_TRADE` below its area (`trade_steps`), within the
/// `trade_allowance` of its steps.
fn in_trade(m: Measures, reference: Measures) -> bool {
    let steps = trade_steps(m, reference);
    let (crossings, bends) = trade_allowance(reference, steps);
    steps > 0 && m.crossings <= reference.crossings + crossings && m.bends <= reference.bends + bends
}

/// Crossings at `BENDS_PER_CROSSING` + 1/2 bends each, in half bends.
pub(crate) fn trade_score(crossings: usize, bends: usize) -> usize {
    (2 * BENDS_PER_CROSSING + 1) * crossings + 2 * bends
}

/// The weight of the layout's area (per squared node unit) in [`quality`].
const COMPACTNESS: f64 = 0.2;

/// A round's candidates' score: bends × `BEND_WEIGHT`, crossings as
/// `BENDS_PER_CROSSING` bends, route length and area per node unit,
/// declaration displacement.
fn quality(m: &QualityMetrics, o: &LayoutOptions, graph: &MeasuredGraph) -> f64 {
    let unit = graph.nodes.iter().map(|n| (n.size.width + n.size.height) / 2.0).sum::<f64>() / (graph.nodes.len().max(1) as f64);
    let unit = unit.max(o.edge_clearance);
    m.crossings as f64 * (BENDS_PER_CROSSING as f64 * BEND_WEIGHT)
        + m.bends as f64 * BEND_WEIGHT
        + m.route_length / unit
        + COMPACTNESS * (m.area / unit / unit)
        + crate::order::DECLARATION_ORDER_WEIGHT * m.declaration_displacement as f64
}

/// Record a judged solve (crossing attribution): its phase and round, or
/// why it failed.
fn note<S: Solved>(
    records: &mut Vec<crate::attribution::CandidateRecord>,
    result: &mut Result<S, LayoutError>,
    router: &mut Router,
    phase: Phase,
    round: usize,
    spec: &CandidateSpec,
) {
    let trial = records.len();
    let partial = router.probe.get_mut().and_then(|p| p.partial.take());
    let record = match result {
        Ok(c) => {
            let r = c.candidate_mut().record.get_mut().expect("candidate records exist with the feature");
            r.trial = trial;
            r.phase = phase.name().into();
            r.round = round;
            r.outcome = "ok".into();
            // Every phase's candidates are admitted: none has an incumbent.
            r.admitted = true;
            (**r).clone()
        }
        Err(error) => {
            let code = error.diagnostic().map_or(String::new(), |d| d.code.clone());
            // What the candidate completed before failing: stages it did
            // not reach are absent.
            let mut record = partial.map_or_else(|| record_of(spec), |r| *r);
            record.trial = trial;
            record.phase = phase.name().into();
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

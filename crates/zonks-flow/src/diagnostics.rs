use crate::model::*;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub edge: Option<EdgeId>,
    pub scope: Option<ScopeId>,
    pub provenance: Option<SourceSpan>,
    #[serde(default)]
    pub space: Option<SpaceTarget>,
    /// What else went wrong on the way to this failure (a layout error's
    /// diagnostic: engine invariant failures of discarded candidates); see
    /// `related()`. Boxed, so `LayoutError` stays small.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related: Option<Box<Vec<Diagnostic>>>,
}
impl Diagnostic {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            edge: None,
            scope: None,
            provenance: None,
            space: None,
            related: None,
        }
    }
    /// The diagnostics related to this one.
    pub fn related(&self) -> &[Diagnostic] {
        self.related.as_deref().map_or(&[], Vec::as_slice)
    }
    /// Relate `others` to this diagnostic.
    pub(crate) fn relate(&mut self, others: impl IntoIterator<Item = Diagnostic>) {
        let mut others = others.into_iter().peekable();
        if others.peek().is_some() {
            self.related.get_or_insert_default().extend(others);
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LayoutError {
    InvalidInput(Vec<Diagnostic>),
    /// The input's hard constraints contradict each other.
    ConstraintConflict(Diagnostic),
    SearchExhausted(Diagnostic),
    BudgetExhausted(Diagnostic),
    InvalidGeometry(Vec<Diagnostic>),
    /// An engine invariant failed (a bug, not a property of the input): a
    /// candidate that hits one is discarded, and the layout fails with it
    /// only when no candidate completes.
    Internal(Diagnostic),
    /// The caller's work meter ([`crate::meter`]) ran out.
    WorkLimit(Diagnostic),
}
impl LayoutError {
    /// The error's (first) diagnostic.
    pub fn diagnostic(&self) -> Option<&Diagnostic> {
        match self {
            Self::InvalidInput(ds) | Self::InvalidGeometry(ds) => ds.first(),
            Self::ConstraintConflict(d) | Self::SearchExhausted(d) | Self::BudgetExhausted(d) | Self::Internal(d) | Self::WorkLimit(d) => Some(d),
        }
    }
    pub(crate) fn diagnostic_mut(&mut self) -> Option<&mut Diagnostic> {
        match self {
            Self::InvalidInput(ds) | Self::InvalidGeometry(ds) => ds.first_mut(),
            Self::ConstraintConflict(d) | Self::SearchExhausted(d) | Self::BudgetExhausted(d) | Self::Internal(d) | Self::WorkLimit(d) => Some(d),
        }
    }
}
impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for LayoutError {}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum SpaceTarget {
    #[default]
    Scope,
    RankGap {
        after_rank: i64,
    },
    BoundarySide {
        side: Side,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpaceDemand {
    pub scope: ScopeId,
    pub additional: f64,
    #[serde(default)]
    pub target: SpaceTarget,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TopologyDemand {
    pub scope: ScopeId,
    pub edge: Option<EdgeId>,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LayoutFeedback {
    NeedSpace(SpaceDemand),
    NeedTopologyRevision(TopologyDemand),
    BudgetExhausted,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QualityMetrics {
    pub crossings: usize,
    pub bends: usize,
    pub route_length: f64,
    pub area: f64,
    pub declaration_displacement: usize,
    pub feedback_arcs: usize,
    pub working_nodes: usize,
    pub rank_pivots: usize,
    pub search_expansions: usize,
    /// Route search expansions of the explorations beyond the rounds'
    /// candidates (`engine`: the other order of a round whose chosen order
    /// failed), beyond
    /// `search_expansions`: they never reduce the budget of later
    /// components.
    #[serde(default)]
    pub exploration_expansions: usize,
    #[serde(default)]
    pub sparse_searches: usize,
    #[serde(default)]
    pub complete_searches: usize,
    #[serde(default)]
    pub obstacle_tests: usize,
    pub peak_grid_vertices: usize,
    pub candidates: usize,
    pub refinement_rounds: usize,
    #[serde(default)]
    pub reused_repair_scopes: usize,
    /// How each routed segment was found.
    #[serde(default)]
    pub routing: RoutingMethods,
}

impl QualityMetrics {
    /// Add a component's work and repair reuse counts (`components::layout`; the
    /// scene's own measures come from the packed scene instead).
    pub(crate) fn accumulate(&mut self, other: &QualityMetrics) {
        self.feedback_arcs += other.feedback_arcs;
        self.working_nodes += other.working_nodes;
        self.rank_pivots += other.rank_pivots;
        self.search_expansions += other.search_expansions;
        self.exploration_expansions += other.exploration_expansions;
        self.add_search_work(&other.search_work());
        self.candidates += other.candidates;
        self.refinement_rounds += other.refinement_rounds;
        self.reused_repair_scopes += other.reused_repair_scopes;
        self.routing.add(&other.routing);
    }
    /// The route search work these metrics report.
    pub(crate) fn search_work(&self) -> SearchWork {
        SearchWork {
            sparse_searches: self.sparse_searches,
            complete_searches: self.complete_searches,
            obstacle_tests: self.obstacle_tests,
            peak_grid_vertices: self.peak_grid_vertices,
        }
    }
    /// Add `work` to the route search work these metrics report.
    pub(crate) fn add_search_work(&mut self, work: &SearchWork) {
        let mut sum = self.search_work();
        sum.add(work);
        SearchWork {
            sparse_searches: self.sparse_searches,
            complete_searches: self.complete_searches,
            obstacle_tests: self.obstacle_tests,
            peak_grid_vertices: self.peak_grid_vertices,
        } = sum;
    }
}

/// Route search work: what a router counts, a component's selection sums
/// over its solves and `QualityMetrics` reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SearchWork {
    /// Searches in a window around their ends.
    pub sparse_searches: usize,
    /// Searches over the whole routing region.
    pub complete_searches: usize,
    pub obstacle_tests: usize,
    /// The vertices of the largest search grid.
    pub peak_grid_vertices: usize,
}
impl SearchWork {
    /// Add `other`'s work (the peak is the larger one).
    pub fn add(&mut self, other: &Self) {
        self.sparse_searches += other.sparse_searches;
        self.complete_searches += other.complete_searches;
        self.obstacle_tests += other.obstacle_tests;
        self.peak_grid_vertices = self.peak_grid_vertices.max(other.peak_grid_vertices);
    }
}

/// Route segments by the method that produced them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingMethods {
    /// Segments on coordinated channel tracks.
    pub channel: usize,
    /// Long segments along their lane, with channel-planned entry and exit.
    #[serde(default)]
    pub lane: usize,
    /// Lanes whose assembled route was blocked (then routed otherwise).
    #[serde(default)]
    pub lane_rejected: usize,
    /// Long segments whose corridor bends across the flow and is no chain.
    #[serde(default)]
    pub lane_unaligned: usize,
    /// Long segments along a chain: straight runs through the layers,
    /// channel-planned pieces in every gap where their column changes.
    #[serde(default)]
    pub chain: usize,
    /// Labeled segments along their lane through the label's carrier.
    #[serde(default)]
    pub label_lane: usize,
    /// Labeled lanes along a chain (their column changes between layers;
    /// counted among `label_lane` too).
    #[serde(default)]
    pub label_chain: usize,
    /// Labeled lanes whose assembled route was blocked.
    #[serde(default)]
    pub label_lane_rejected: usize,
    /// Labeled segments without a straight lane through their carrier.
    #[serde(default)]
    pub label_lane_unaligned: usize,
    /// Segments with an end on an open group's box (however routed).
    #[serde(default)]
    pub open_box: usize,
    /// Planned channel paths rejected by the routing space (then searched).
    pub channel_rejected: usize,
    /// Clear straight or L-shaped segments.
    pub direct: usize,
    /// Segments searched along their long-edge corridor.
    pub corridor: usize,
    /// Segments searched through their label carrier.
    pub label: usize,
    /// Segments found by unrestricted search.
    pub search: usize,
    /// Track-lane retries recorded by older layouts. The current router includes lanes in its first search.
    #[serde(default)]
    pub lean_retry: usize,
    /// Segments searched again after routing because they crossed another
    /// route in their scope more than once, and replaced (fewer routes
    /// crossed twice, then fewer crossings, then fewer bends).
    #[serde(default)]
    pub rerouted: usize,
}
impl RoutingMethods {
    pub fn add(&mut self, other: &Self) {
        self.channel += other.channel;
        self.lane += other.lane;
        self.lane_rejected += other.lane_rejected;
        self.lane_unaligned += other.lane_unaligned;
        self.chain += other.chain;
        self.label_lane += other.label_lane;
        self.label_chain += other.label_chain;
        self.label_lane_rejected += other.label_lane_rejected;
        self.label_lane_unaligned += other.label_lane_unaligned;
        self.open_box += other.open_box;
        self.channel_rejected += other.channel_rejected;
        self.direct += other.direct;
        self.corridor += other.corridor;
        self.label += other.label;
        self.search += other.search;
        self.lean_retry += other.lean_retry;
        self.rerouted += other.rerouted;
    }
}

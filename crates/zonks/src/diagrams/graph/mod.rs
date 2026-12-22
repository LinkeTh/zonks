//! The shared graph renderer of every graph family (flowchart, agentflow,
//! class, state, ER, requirement, use-case, mindmap and swimlane diagrams):
//! the layout data (`data4Layout`), measurement, the layout boundary
//! (zonks-flow, the tidy tree), swimlanes and painting.
pub(crate) mod data;
pub(crate) mod embed;
pub(crate) mod flow;
pub(crate) mod general;
pub(crate) mod lanes;
pub(crate) mod layout;
pub(crate) mod measure;
pub(crate) mod paint;
pub(crate) mod placed;
pub(crate) mod wrap;

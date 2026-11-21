//! Requirement diagrams on the shared renderer: the requirement grammar
//! and `RequirementDB` build `data4Layout` for the shared graph renderer
//! ([`super::graph`]).
pub(crate) mod db;
pub(crate) mod general;
mod parser;
mod requirement_box;

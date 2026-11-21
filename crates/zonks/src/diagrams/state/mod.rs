//! State diagrams on the shared renderer: the state grammar and `StateDB`
//! build `data4Layout` for the shared graph renderer
//! ([`super::graph`]).
pub(crate) mod db;
pub(crate) mod general;
mod parser;
mod shapes;

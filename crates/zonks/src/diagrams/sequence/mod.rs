//! Sequence diagrams: Mermaid's sequence renderer (`general`), for the
//! `sequenceDiagram` grammar (`parser`) and ZenUML (`zenuml`).
mod conf;
pub(crate) mod db;
pub(crate) mod general;
mod parser;
mod renderer;
mod statement;
mod svg_draw;
mod zenuml;

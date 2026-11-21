//! Mindmaps on the shared renderer: the mindmap grammar (`parser.rs`) and `MindmapDB`
//! build `data4Layout`, laid out by the tidy tree.
pub(crate) mod db;
pub(crate) mod general;
mod parser;
pub(crate) mod tidy_tree;

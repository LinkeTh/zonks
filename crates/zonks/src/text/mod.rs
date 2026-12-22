//! OpenType font selection, shaping and measurement; Markdown strings and
//! label sanitizing.
pub(crate) mod d3_format;
pub(crate) mod fonts;
pub(crate) use zonks_html::html_tree;
pub(crate) mod inline;
pub(crate) mod linebreak;
pub(crate) mod markdown;
pub(crate) mod measure;
pub(crate) mod not_read;
pub(crate) mod sanitize;
pub(crate) use zonks_html::style_attribute;

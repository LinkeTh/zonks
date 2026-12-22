//! HTML for the zonks renderer: the label markup and links of Mermaid
//! diagrams.
//!
//! - [`html_tree`]: WHATWG tree construction (`DOMParser`, `innerHTML`
//!   fragments) and serialization.
//! - [`label`]: the label markup sanitizer (an explicit allowlist for the
//!   label subset).
//! - [`sanitize`]: Mermaid's `sanitizeText` (over [`label`]), `formatUrl`,
//!   the link check (the link policy on the decoded URL), and the checks
//!   of other attribute values.
//! - [`entities`]: Mermaid's entity placeholders decoded to the
//!   characters they stand for (the WHATWG named table from `html5ever`).
//! - [`style_attribute`]: inline `style` declarations and CSS colours; the
//!   only user of `cssparser`.
pub mod entities;
pub mod html_tree;
pub mod label;
pub mod literal;
pub mod sanitize;
pub mod style_attribute;

//! Label and link sanitization ([`zonks_html::sanitize`], the label
//! subset sanitizer [`zonks_html::label`]), and the decoding of Mermaid's
//! entity placeholders ([`zonks_html::entities`]).
use serde_json::Value;
pub(crate) use zonks_html::sanitize::{SanitizeError, format_url};

/// `common.sanitizeText(text, config)`. Its error, carried as itself into
/// an `anyhow::Error`, fails a render beyond the sanitizer's bounds as
/// `LimitExceeded` ([`crate::diagnostics::describe`]).
pub(crate) fn sanitize_text(text: &str, config: &Value) -> Result<String, SanitizeError> {
    zonks_html::sanitize::sanitize_text_classified(text, config)
}

/// The plain characters text from the diagram source stands for: its
/// entity placeholders (`#name;`, `#123;` in the source) decoded as HTML
/// decodes character references in character data. Families call it once
/// the text is plain (after its line breaks and markup are read), so that
/// a decoded `<` is text, never markup.
pub(crate) fn text_value(raw: &str) -> String {
    zonks_html::entities::decode_value(raw, zonks_html::entities::Context::Text).into_owned()
}

/// [`text_value`] for an attribute value (HTML's attribute rules for
/// legacy names without `;`).
pub(crate) fn attribute_value(raw: &str) -> String {
    zonks_html::entities::decode_value(raw, zonks_html::entities::Context::Attribute).into_owned()
}

/// What the final `DOMPurify.sanitize` of the SVG keeps of an attribute
/// value from the diagram source: decoded ([`attribute_value`]), trimmed,
/// then `_isUnsafeAttributeValue`. `None` when the attribute is removed.
/// The value is plain text. Links take [`checked_link`].
pub(crate) fn purified_attribute(name: &str, value: &str) -> Result<Option<String>, String> {
    zonks_html::sanitize::purified_attribute_value(name, &attribute_value(value))
}

/// The `xlink:href` a link from the diagram source gets, in every family
/// and under every security level (`loose` included, where Mermaid would
/// write it unchecked; state and kanban links, which Mermaid does not
/// `sanitizeUrl`, included): decoded to the characters its entity
/// placeholders stand for, then the link policy `http:`, `https:`,
/// `mailto:`, `tel:` or no scheme on the written and the decoded value
/// ([`zonks_html::sanitize::checked_link`]). `None` when the link is
/// dropped; the value is plain text. No link outside the policy survives,
/// so the output is safe for untrusted input whatever the level.
pub(crate) fn checked_link(raw: &str) -> Option<String> {
    zonks_html::sanitize::checked_link(raw)
}

/// [`checked_link`] of a link already decoded to its characters (an
/// attribute of a parsed label): the same policy, never decoded again.
pub(crate) fn checked_plain_link(value: &str) -> Option<String> {
    zonks_html::sanitize::check_link(value)
}

#[cfg(test)]
mod tests;

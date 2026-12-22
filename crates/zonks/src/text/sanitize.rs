//! Label and link sanitization ([`zonks_html::sanitize`], the label
//! subset sanitizer [`zonks_html::label`]), and the decoding of Mermaid's
//! entity placeholders ([`zonks_html::entities`]).
use serde_json::Value;
use zonks_html::sanitize::LinkPolicy;
pub(crate) use zonks_html::sanitize::{SanitizeError, format_url};

/// `common.sanitizeText(text, config)`. Its error, carried as itself into
/// an `anyhow::Error`, fails a render beyond the sanitizer's bounds as
/// `LimitExceeded` ([`crate::diagnostics::describe`]).
///
/// Tags Mermaid 13 does not draw are drawn as written, with one
/// `unsupported-markup` warning per render ([`zonks_html::literal`]).
pub(crate) fn sanitize_text(text: &str, config: &Value) -> Result<String, SanitizeError> {
    sanitized(text, config, zonks_html::sanitize::Markup::Label)
}

/// [`sanitize_text`] of markup zonks wrote around a label it read with
/// [`sanitize_text`] before (`nonMarkdownToHTML`'s paragraph, the Markdown
/// reader's paragraphs and code spans): its `p` and `code` are kept.
pub(crate) fn sanitize_internal(text: &str, config: &Value) -> Result<String, SanitizeError> {
    sanitized(text, config, zonks_html::sanitize::Markup::Internal)
}

/// The message of the warning for tags drawn as written.
pub(crate) const LITERAL_TAGS: &str = "label tags other than b, strong, i, em, u, ins, s, strike, del, sub, sup, br, a, span \
     (and img with `imageLabels`) are drawn as written text";

/// A label's own text before zonks wraps it in its markup
/// (`nonMarkdownToHTML`, `markdownToHTML`): its `p`, `code` and other
/// tags Mermaid 13 does not draw become text ([`sanitize_text`]'s rule;
/// `<img>` is decided by [`sanitize_internal`] later).
pub(crate) fn literal_label(text: &str) -> std::borrow::Cow<'_, str> {
    let (text, literal) = zonks_html::literal::literal_markup(text, zonks_html::sanitize::Markup::Label, true);
    if literal.tags {
        crate::engine::warn(crate::engine::WarningKind::UnsupportedMarkup, LITERAL_TAGS);
    }
    text
}

fn sanitized(text: &str, config: &Value, rules: zonks_html::sanitize::Markup) -> Result<String, SanitizeError> {
    let (markup, literal) = zonks_html::sanitize::sanitize_label(text, config, rules)?;
    if literal.tags {
        crate::engine::warn(crate::engine::WarningKind::UnsupportedMarkup, LITERAL_TAGS);
    }
    Ok(markup)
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
/// `mailto:` or no scheme on the written and the decoded value
/// ([`zonks_html::sanitize::checked_link`]). `None` when the link is
/// dropped; the value is plain text. No link outside the policy survives,
/// so the output is safe for untrusted input whatever the level.
/// `securityLevel: stricter` allows relative links only, `linkSchemes`
/// other schemes ([`with_link_policy`]).
pub(crate) fn checked_link(raw: &str) -> Option<String> {
    checked_plain_link(&attribute_value(raw))
}

/// [`checked_link`] of a link already decoded to its characters (an
/// attribute of a parsed label): the same policy, never decoded again.
pub(crate) fn checked_plain_link(value: &str) -> Option<String> {
    LINKS.with_borrow(|config| zonks_html::sanitize::check_link_under(value, LinkPolicy::of(config)))
}

/// An image source (a label `<img>`'s `src`, a flowchart image node's
/// `img`) as Mermaid 13's `checkImageUrl` keeps it: a raster
/// `data:image/…` URI (`zonks_html::label::data_image`), else an `http:`,
/// `https:` or relative URL (only relative under `securityLevel:
/// stricter`; `linkSchemes` is for links, not images). `None` when the
/// image is dropped; the value is plain text.
pub(crate) fn checked_image_source(value: &str) -> Option<String> {
    if zonks_html::label::data_image(value) {
        return Some(value.trim_matches(|c: char| c.is_ascii_whitespace()).to_owned());
    }
    let relative_only = LINKS.with_borrow(|config| LinkPolicy::of(config) == LinkPolicy::RelativeOnly);
    let policy = if relative_only { LinkPolicy::RelativeOnly } else { LinkPolicy::Schemes };
    zonks_html::sanitize::check_link_under(value, policy)
        .filter(|h| !h.is_empty() && !h.trim_start().get(..7).is_some_and(|p| p.eq_ignore_ascii_case("mailto:")))
}

std::thread_local! {
    /// The settings that decide the link policy ([`LinkPolicy::of`]) of the
    /// render on this thread; null for the default policy.
    static LINKS: std::cell::RefCell<Value> = const { std::cell::RefCell::new(Value::Null) };
}

/// Runs `f` with the link policy of `config` (its `securityLevel` and
/// `linkSchemes`, [`checked_link`]); the previous policy comes back
/// afterwards, also when `f` panics.
pub(crate) fn with_link_policy<T>(config: &Value, f: impl FnOnce() -> T) -> T {
    struct Restore(Value);
    impl Drop for Restore {
        fn drop(&mut self) {
            LINKS.set(self.0.take());
        }
    }
    let links = match LinkPolicy::of(config) {
        LinkPolicy::Schemes => Value::Null,
        LinkPolicy::Only(schemes) => serde_json::json!({ "linkSchemes": schemes }),
        LinkPolicy::RelativeOnly => serde_json::json!({ "securityLevel": "stricter" }),
    };
    let _restore = Restore(LINKS.replace(links));
    f()
}

#[cfg(test)]
mod tests;

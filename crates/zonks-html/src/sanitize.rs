//! Label and link sanitization: `common.sanitizeText` with the label
//! subset sanitizer ([`crate::label`]) in place of DOMPurify,
//! `utils.formatUrl`, `@braintree/sanitize-url` 7.1.2 `sanitizeUrl` with
//! the renderer's link policy, and the checks Mermaid's final DOMPurify
//! pass applies to attribute values the renderer writes.
//!
//! Security levels (labels are native SVG text, so no level lets markup
//! outside the subset through; elements of unknown names are unwrapped):
//!
//! - `strict` (the default), `antiscript`, `sandbox` and `loose`: label
//!   markup goes through the subset sanitizer. (`loose`, which lets any
//!   HTML through in Mermaid, is no exception: there is no HTML output.)
//! - any other value: `<`, `>` and `=` are escaped, so the markup shows
//!   as text, `<br>` excepted (Mermaid's fallback).
//! - links are checked by the link policy under every level.
use serde_json::Value;
use zonks_num::string::is_whitespace as js_space;

pub(crate) use crate::label::sanitize_markup;

/// Why the label sanitizer refused a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SanitizeError {
    /// Markup outside the label subset, or a configuration the sanitizer
    /// does not support.
    Unsupported(String),
    /// Markup beyond the sanitizer's resource bounds: its length, its tag
    /// count or the size of the tree it grows to (a limit of the input,
    /// not a feature the engine lacks).
    Bound(String),
}

impl SanitizeError {
    /// The message, whatever the kind.
    pub fn message(&self) -> &str {
        match self {
            Self::Unsupported(m) | Self::Bound(m) => m,
        }
    }
}

impl std::fmt::Display for SanitizeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for SanitizeError {}

impl From<String> for SanitizeError {
    fn from(message: String) -> Self {
        Self::Unsupported(message)
    }
}

impl From<SanitizeError> for String {
    fn from(error: SanitizeError) -> Self {
        match error {
            SanitizeError::Unsupported(m) | SanitizeError::Bound(m) => m,
        }
    }
}

/// `common.sanitizeText(text, config)` with HTML labels; the failure as
/// its message ([`sanitize_text_classified`] keeps its kind).
pub fn sanitize_text(text: &str, config: &Value) -> Result<String, String> {
    sanitize_text_classified(text, config).map_err(String::from)
}

/// [`sanitize_text`] with the kind of its failure: a resource bound or
/// unsupported markup.
pub fn sanitize_text_classified(text: &str, config: &Value) -> Result<String, SanitizeError> {
    if text.is_empty() {
        return Ok(String::new());
    }
    if config.get("dompurifyConfig").is_some_and(|v| !v.is_null()) {
        return Err(SanitizeError::Unsupported("dompurifyConfig is not supported".into()));
    }
    let more = sanitize_more(text, config)?;
    // `DOMPurify.sanitize(text, {FORBID_TAGS: ['style']})`: the subset
    // sanitizer.
    sanitize_markup(&more)
}

/// `sanitizeMore(text, config)`.
fn sanitize_more(text: &str, config: &Value) -> Result<String, SanitizeError> {
    let level = config.get("securityLevel").and_then(Value::as_str);
    match level {
        // `removeScript`: DOMPurify, here the subset sanitizer.
        Some("antiscript" | "strict" | "sandbox") => sanitize_markup(text),
        Some("loose") => Ok(text.to_owned()),
        _ => {
            let text = break_to_placeholder(text);
            let text = text.replace('<', "&lt;").replace('>', "&gt;").replace('=', "&equals;");
            Ok(text.replace("#br#", "<br/>"))
        }
    }
}

/// `breakToPlaceholder`: `s.replace(/<\/?br\s*\/?>/gi, '#br#')`.
fn break_to_placeholder(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let after_slash = tail.strip_prefix('/').unwrap_or(tail);
        let is_br = after_slash.get(..2).is_some_and(|b| b.eq_ignore_ascii_case("br"));
        if is_br {
            let mut t = after_slash[2..].trim_start_matches(js_space);
            t = t.strip_prefix('/').unwrap_or(t);
            if let Some(end) = t.strip_prefix('>') {
                out.push_str("#br#");
                rest = end;
                continue;
            }
        }
        out.push('<');
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// What the final `DOMPurify.sanitize` of the SVG keeps of an attribute
/// value whose references are decoded: trimmed, then
/// `_isUnsafeAttributeValue`. `None` when the attribute is removed. Links
/// take [`checked_link`] instead. Controls other than tab, line feed and
/// carriage return are stripped.
pub fn purified_attribute_value(name: &str, value: &str) -> Result<Option<String>, String> {
    let value: String = value.chars().filter(|&c| purifiable(c)).collect();
    let value = value.trim_matches(js_space).to_owned();
    if unsafe_value(name, &value) {
        return Ok(None);
    }
    Ok(Some(value))
}

/// Whether the final `DOMPurify.sanitize` of the SVG keeps the attribute
/// `name` with the value `value` (its characters, references decoded) on a
/// `tag` element as far as DOMPurify's URI check decides
/// (`_isValidAttribute` past its name checks; names it does not allow, the
/// value checks of [`purified_attribute_value`] and the link policy are
/// separate). `data-*` and `aria-*` names and `URI_SAFE_ATTRIBUTES` (`alt`,
/// `class`, `for`, `id`, `label`, `name`, `pattern`, `placeholder`,
/// `role`, `summary`, `title`, `value`, `style`, `xmlns`) are not checked.
/// Any other value, trimmed and with `ATTR_WHITESPACE` removed, must match
/// `ALLOWED_URI_REGEXP` ([`allowed_uri`]); a `data:` value of `src`, `href`
/// or `xlink:href` on `audio`, `video`, `img`, `source`, `image` or `track`
/// (`DATA_URI_TAGS`) and an empty value pass as well. DOMPurify removes the
/// attribute, never the element.
pub fn uri_check_keeps(tag: &str, name: &str, value: &str) -> bool {
    if uri_check_skips(name) {
        return true;
    }
    let value = value.trim_matches(js_space);
    if allowed_uri(value) {
        return true;
    }
    const DATA_URI_TAGS: &[&str] = &["audio", "video", "img", "source", "image", "track"];
    let data_uri = ["src", "xlink:href", "href"].iter().any(|n| name.eq_ignore_ascii_case(n))
        && DATA_URI_TAGS.iter().any(|t| tag.eq_ignore_ascii_case(t))
        && value.starts_with("data:");
    data_uri || value.is_empty()
}

/// Whether DOMPurify's URI check leaves attribute `name` alone, whatever
/// its value: `data-*` and `aria-*` names and `URI_SAFE_ATTRIBUTES`
/// ([`uri_check_keeps`] keeps every value of such a name).
pub fn uri_check_skips(name: &str) -> bool {
    const URI_SAFE: &[&str] = &[
        "alt",
        "class",
        "for",
        "id",
        "label",
        "name",
        "pattern",
        "placeholder",
        "role",
        "summary",
        "title",
        "value",
        "style",
        "xmlns",
    ];
    // `DATA_ATTR` (`^data-[\-\w.·-￿]+$`, astral characters
    // included through their surrogates) and `ARIA_ATTR`
    // (`^aria-[\-\w]+$`), on the lower-cased name.
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    let after = |prefix: &str| {
        name.get(..prefix.len())
            .filter(|p| p.eq_ignore_ascii_case(prefix))
            .map(|_| &name[prefix.len()..])
            .filter(|rest| !rest.is_empty())
    };
    after("data-").is_some_and(|rest| rest.chars().all(|c| word(c) || c == '.' || c >= '\u{b7}'))
        || after("aria-").is_some_and(|rest| rest.chars().all(word))
        || URI_SAFE.iter().any(|safe| name.eq_ignore_ascii_case(safe))
}

/// DOMPurify's `ALLOWED_URI_REGEXP`,
/// `/^(?:(?:(?:f|ht)tps?|mailto|tel|callto|sms|cid|xmpp|matrix):|[^a-z]|[a-z+.\-]+(?:[^a-z+.\-:]|$))/i`,
/// on `value` with `ATTR_WHITESPACE`
/// (`[\u0000-   ᠎ -  　]`) removed:
/// a value that starts with no ASCII letter, or whose leading run of
/// letters, `+`, `.` and `-` is not followed by `:` or is one of the
/// allowed schemes. So `red`, `#f00`, `rgb(1,2,3)` and `url(#m)` pass,
/// `foo:bar` and `java script:x` do not; an empty value does not match.
pub fn allowed_uri(value: &str) -> bool {
    let attr_whitespace = |c: char| matches!(c, '\0'..=' ' | '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{2029}' | '\u{205f}' | '\u{3000}');
    let mut chars = value.chars().filter(|&c| !attr_whitespace(c)).peekable();
    if !chars.peek().is_some_and(char::is_ascii_alphabetic) {
        return chars.peek().is_some();
    }
    // The run's first bytes: no scheme is longer than six.
    let (mut run, mut len) = ([0u8; 6], 0);
    while let Some(&c) = chars.peek().filter(|c| c.is_ascii_alphabetic() || matches!(c, '+' | '.' | '-')) {
        if let Some(slot) = run.get_mut(len) {
            *slot = c as u8;
        }
        len += 1;
        chars.next();
    }
    const SCHEMES: &[&str] = &["ftp", "ftps", "http", "https", "mailto", "tel", "callto", "sms", "cid", "xmpp", "matrix"];
    chars.peek() != Some(&':')
        || run
            .get(..len)
            .is_some_and(|run| SCHEMES.iter().any(|s| run.eq_ignore_ascii_case(s.as_bytes())))
}

/// DOMPurify's `_isUnsafeAttributeValue`: a value that could close a
/// comment or a raw-text element if the SVG were parsed as HTML.
fn unsafe_value(name: &str, value: &str) -> bool {
    let lower = value.to_lowercase();
    let comment_end = lower.contains("-->") || lower.contains("--!>") || lower.contains("]>");
    const CLOSERS: &[&str] = &["style", "script", "title", "xmp", "textarea", "noscript", "iframe", "noembed", "noframes"];
    let closer = CLOSERS.iter().any(|t| lower.contains(&format!("</{t}")));
    comment_end || closer || (name.eq_ignore_ascii_case("attributename") && value.contains("href"))
}

/// The `xlink:href` a link gets, in every family and under every security
/// level: decoded to the characters its entity placeholders stand for
/// ([`crate::entities::decode_value`]), then [`check_link`]. `None`
/// when the link is dropped; the value is plain text. No link outside the
/// policy survives, so the output is safe for untrusted input whatever the
/// level.
pub fn checked_link(raw: &str) -> Option<String> {
    use crate::entities::{Context, decode_value};
    check_link(&decode_value(raw, Context::Attribute))
}

/// A character the attribute checks are ported for (no controls but tab,
/// line feed and carriage return).
fn purifiable(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && c != '\u{7f}' && !('\u{80}'..='\u{9f}').contains(&c))
}

/// `utils.formatUrl(linkStr, config)` without its `sanitizeUrl` (which
/// upstream skips under `loose`): the trimmed link; `None` is `undefined`.
/// Callers sanitize the link when they write it, on the characters its
/// entity placeholders stand for and under every security level.
pub fn format_url(link: &str) -> Option<String> {
    let url = link.trim_matches(js_space);
    (!url.is_empty()).then(|| url.to_owned())
}

/// A link under the link policy (`link_scheme_allowed`), deciding on the
/// decoded URL but returning it as written; `None` when it is refused.
/// The decoding follows `@braintree/sanitize-url` 7.1.2 (upstream): HTML character references
/// (decoded as HTML decodes them, hexadecimal ones included), `&tab;` and
/// `&newline;`, control and invisible characters, escaped whitespace and
/// percent-encoding are decoded until none is left. Unlike upstream, the
/// scheme is the one a browser reads (`browser_scheme`), in the written
/// value and in the decoded one: only `http:`, `https:`, `mailto:`, `tel:`
/// and scheme-less (relative, fragment) URLs pass, any other scheme is
/// refused, also behind leading characters that start no URL part
/// (`unprefixed`; upstream refuses `javascript:`, `data:` and `vbscript:`
/// after any leading non-word characters, even in relative paths). The
/// host of an `http(s):` URL is not checked (upstream refuses one `URL`
/// cannot parse). Unlike upstream, which returns the decoded URL (an
/// `http(s):` one normalized by `URL`), the result is the input trimmed with its control and invisible
/// characters removed: percent-encoding, references and non-ASCII
/// characters stay as written (no normalization, no punycode). A URL still
/// encoded after `MAX_DECODE_ROUNDS` decoding rounds is refused
/// (upstream decodes without a bound), and so is a value that could close
/// a comment or a raw-text element if the SVG were parsed as HTML.
pub fn check_link(url: &str) -> Option<String> {
    let written = remove_ctrl(url.trim_matches(js_space));
    let written = written.trim_matches(js_space);
    if written.is_empty() || !link_scheme_allowed(written) || unsafe_value("href", written) {
        return None;
    }
    let decoded = decoded_for_check(url)?;
    let allowed = !decoded.is_empty()
        && link_scheme_allowed(&decoded)
        && link_scheme_allowed(unprefixed(&decoded))
        && [written, &decoded].iter().all(|v| {
            let squeezed = without_unicode_space(v);
            link_scheme_allowed(&squeezed) && link_scheme_allowed(unprefixed(&squeezed))
        });
    allowed.then(|| written.to_owned())
}

/// `value` without the non-ASCII white space a browser keeps in a URL but a
/// consumer may drop (DOMPurify's `ATTR_WHITESPACE` beyond ASCII), so that
/// `java\u{a0}script:` is refused like `javascript:`.
fn without_unicode_space(value: &str) -> String {
    value
        .chars()
        .filter(|&c| !matches!(c, '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{2029}' | '\u{205f}' | '\u{3000}'))
        .collect()
}

/// The most decoding rounds [`decoded_for_check`] runs. Each round removes
/// one layer of encoding (references, `&tab;`/`&newline;`, escaped
/// whitespace, controls, percent-encoding); a URL a person writes needs one
/// or two (an entity, perhaps itself percent-encoded), so sixteen layers
/// have no legitimate use. Upstream loops until nothing is left, which
/// takes time quadratic in the nesting depth (every round is linear).
const MAX_DECODE_ROUNDS: usize = 16;

/// The URL `sanitizeUrl` checks: decoded until no reference, control
/// character, escape or percent-encoding is left. `None` (the URL is
/// rejected) when one is still left after `MAX_DECODE_ROUNDS` rounds, so
/// that no scheme can hide behind more layers than are decoded. (Upstream
/// decodes percent-encoding once before its loop and stops when only
/// percent-encoding is left; here every round decodes one layer of it and
/// the loop goes on while one is left.)
fn decoded_for_check(url: &str) -> Option<String> {
    let mut decoded = url.trim_matches(js_space).to_owned();
    for _ in 0..MAX_DECODE_ROUNDS {
        let step = remove_whitespace_escapes(&remove_ctrl(&remove_ctrl_entities(&decode_html_characters(&decoded))));
        decoded = decode_uri(step.trim_matches(js_space));
        let pending = decoded.chars().any(is_ctrl)
            || has_reference(&decoded)
            || remove_ctrl_entities(&decoded) != decoded
            || remove_whitespace_escapes(&decoded) != decoded
            || decode_uri(&decoded) != decoded;
        if !pending {
            return Some(decoded);
        }
    }
    None
}

/// The link policy: whether a browser reads `url` as an `http:`, `https:`,
/// `mailto:` or `tel:` URL or as one without a scheme (relative or a
/// fragment). Every other scheme (`ftp:`, custom ones, `data:`,
/// `javascript:`, ...) is refused.
pub(crate) fn link_scheme_allowed(url: &str) -> bool {
    browser_scheme(url).is_none_or(|scheme| ["http", "https", "mailto", "tel"].iter().any(|s| scheme.eq_ignore_ascii_case(s)))
}

/// `url` without the leading characters that start no URL part: a scheme
/// behind them (`\u{fffd}javascript:`, `-data:`) is refused as well, as
/// upstream refuses one after leading non-word characters and a consumer
/// may drop stray characters a browser keeps. Characters that make a
/// browser read a relative reference (`/`, `\`, `.`, `?`, `#`) are kept,
/// so `#javascript:x` stays a fragment and `/a:b` a path.
fn unprefixed(url: &str) -> &str {
    url.trim_start_matches(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '\\' | '.' | '?' | '#')))
}

/// The scheme the WHATWG URL parser reads in `url`, without its `:`: leading
/// C0 controls and spaces are stripped and tabs and line breaks removed
/// anywhere, then `ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ) ":"` at the
/// start is the scheme (whatever follows, so `docs:page` has one). `None`
/// for a URL without one (relative): a first character that is no ASCII
/// letter, or a character outside the grammar before any `:`.
fn browser_scheme(url: &str) -> Option<String> {
    let mut chars = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'));
    let first = chars.next().filter(char::is_ascii_alphabetic)?;
    let mut scheme = String::from(first);
    for c in chars {
        match c {
            ':' => return Some(scheme),
            c if c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.') => scheme.push(c),
            _ => return None,
        }
    }
    None
}

/// `ctrlCharactersRegex`: `[\u0000-\u001F\u007F-\u009F -‍﻿]`.
fn is_ctrl(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{2000}'..='\u{200d}' | '\u{feff}')
}

fn remove_ctrl(s: &str) -> String {
    s.chars().filter(|&c| !is_ctrl(c)).collect()
}

/// Whether `s` holds a character reference HTML decodes (see
/// [`decode_html_characters`]).
fn has_reference(s: &str) -> bool {
    s.match_indices('&')
        .any(|(i, _)| crate::entities::character_reference(&s[i + 1..], crate::entities::Context::Attribute).is_some())
}

/// `decodeHtmlCharacters` with HTML's decoding: control characters
/// removed, then one layer of character references decoded as the
/// tokenizer decodes them in an attribute value
/// ([`crate::entities::character_reference`]: decimal and hexadecimal
/// numeric references, with or without `;`, and named ones from the WHATWG
/// table). Upstream reads `&#(\w+);?` with `String.fromCharCode`, which
/// turns a hexadecimal reference (`&#x6A;`, `Number("x6A")` is NaN) into a
/// NUL it then removes, so the check never saw the letter it stands for.
fn decode_html_characters(s: &str) -> String {
    use crate::entities::{Context, character_reference};
    let s = remove_ctrl(s);
    let mut out = String::with_capacity(s.len());
    let mut rest = &s[..];
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match character_reference(after, Context::Attribute) {
            Some((len, chars)) => {
                out.push_str(&chars);
                rest = &after[len..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `htmlCtrlEntityRegex`: remove `&newline;` and `&tab;` (any case).
fn remove_ctrl_entities(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    'outer: while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        for name in ["&newline;", "&tab;"] {
            if rest.get(i..i + name.len()).is_some_and(|t| t.eq_ignore_ascii_case(name)) {
                rest = &rest[i + name.len()..];
                continue 'outer;
            }
        }
        out.push('&');
        rest = &rest[i + 1..];
    }
    out.push_str(rest);
    out
}

/// `whitespaceEscapeCharsRegex`: remove `(\\|%5[cC])((%(6[eE]|72|74))|[nrt])`.
fn remove_whitespace_escapes(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let lead = if b[i] == b'\\' {
            Some(1)
        } else if b[i..].len() >= 3 && b[i] == b'%' && b[i + 1] == b'5' && matches!(b[i + 2], b'c' | b'C') {
            Some(3)
        } else {
            None
        };
        if let Some(l) = lead {
            let t = &b[i + l..];
            let tail = if t.len() >= 3 && t[0] == b'%' && matches!(&t[1..3], [b'6', b'e' | b'E'] | [b'7', b'2'] | [b'7', b'4']) {
                Some(3)
            } else if t.first().is_some_and(|c| matches!(c, b'n' | b'r' | b't')) {
                Some(1)
            } else {
                None
            };
            if let Some(tl) = tail {
                i += l + tl;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).expect("only ASCII sequences removed")
}

/// `decodeURIComponent(uri)`, or `uri` unchanged when it throws.
fn decode_uri(uri: &str) -> String {
    let b = uri.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
            let hex = hex.filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
            match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(v) => {
                    out.push(v);
                    i += 3;
                    continue;
                }
                None => return uri.to_owned(),
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| uri.to_owned())
}

#[cfg(test)]
mod tests;

//! Shared pieces of the hand-written diagram parsers: a byte-offset
//! [`Scanner`] over the parser input, the terminals Mermaid's grammars share
//! (titles and accessibility statements, quoted strings, hidden comments)
//! and parse failures with their source position.
//!
//! A family's `parser.rs` turns the parser input into a typed AST, and its
//! `db` step applies Mermaid's database rules to it.
#[cfg(test)]
pub(crate) mod capture;
pub(crate) mod common;
pub(crate) mod jison_lex;
pub(crate) mod letters;
pub(crate) mod lines;
pub(crate) mod tokens;

use crate::diagnostics::{ParseFailure, SourceMap};
pub(crate) use zonks_num::string::{is_whitespace as js_space, trim};

/// JavaScript's `\s` as a `regex` character class: exactly [`js_space`]
/// (the `regex` crate's `\s` is Unicode `White_Space`, which adds U+0085 and
/// lacks U+FEFF).
pub(crate) const JS_SPACE_CLASS: &str = r"[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]";

/// A cursor over a parser's input. Offsets are byte offsets into `text`.
pub(crate) struct Scanner<'a> {
    pub(crate) text: &'a str,
    pub(crate) pos: usize,
}

impl<'a> Scanner<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    pub(crate) fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    pub(crate) fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    /// Consumes `literal` if the input continues with it.
    pub(crate) fn eat(&mut self, literal: &str) -> bool {
        if self.rest().starts_with(literal) {
            self.pos += literal.len();
            true
        } else {
            false
        }
    }

    /// Consumes the longest prefix whose characters satisfy `f`.
    pub(crate) fn eat_while(&mut self, f: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let len = rest.find(|c| !f(c)).unwrap_or(rest.len());
        self.pos += len;
        &rest[..len]
    }

    /// Consumes `\r?\n`.
    pub(crate) fn newline(&mut self) -> bool {
        self.eat("\n") || self.eat("\r\n")
    }

    /// Consumes keyword `kw` when it ends the input or is followed by white
    /// space or `%%` (Mermaid's `kw(?:(?=%%)|(?!\S))` keyword tokens).
    pub(crate) fn keyword(&mut self, kw: &str) -> bool {
        if self.rest().starts_with(kw) && keyword_end(&self.rest()[kw.len()..]) {
            self.pos += kw.len();
            true
        } else {
            false
        }
    }

    /// Skips blanks (`[\t ]+`) and the hidden tokens of the Langium
    /// grammars: `%%` comments, `%%{…}%%` directives and `---` YAML blocks.
    pub(crate) fn skip_hidden(&mut self) {
        loop {
            let before = self.pos;
            self.eat_while(|c| c == ' ' || c == '\t');
            if let Some(len) = yaml_len(self.rest()).or_else(|| directive_len(self.rest())) {
                self.pos += len;
            } else if self.rest().starts_with("%%") {
                self.eat_while(|c| c != '\n' && c != '\r');
            }
            if self.pos == before {
                return;
            }
        }
    }

    /// Langium's `EOL`: `NEWLINE+ | EOF` (hidden tokens skipped).
    pub(crate) fn eol(&mut self) -> bool {
        self.skip_hidden();
        if self.at_end() {
            return true;
        }
        if !self.newline() {
            return false;
        }
        loop {
            self.skip_hidden();
            if !self.newline() {
                return true;
            }
        }
    }

    /// A failure at the current position.
    pub(crate) fn fail(&self, message: impl Into<String>) -> ParseFailure {
        failure_at(self.pos, message)
    }

    /// A failure at the current position naming what was expected and
    /// what the input has there.
    pub(crate) fn expected(&self, what: &str) -> ParseFailure {
        self.fail(format!("expected {what}, found {}", found(self.rest())))
    }
}

/// Whether a keyword may end before `rest`: at the end, before white space
/// or before `%%`.
pub(crate) fn keyword_end(rest: &str) -> bool {
    rest.starts_with("%%") || rest.chars().next().is_none_or(js_space)
}

/// `String.prototype.substring(start, end?)` in UTF-16 units (negative
/// bounds clamp to 0, swapped when `start > end`).
pub(crate) fn substring(s: &str, start: i64, end: Option<i64>) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    let len = units.len() as i64;
    let a = start.clamp(0, len) as usize;
    let b = end.unwrap_or(len).clamp(0, len) as usize;
    let (a, b) = if a > b { (b, a) } else { (a, b) };
    String::from_utf16_lossy(&units[a..b])
}

/// `Array.prototype.sort()` (UTF-16 code units).
pub(crate) fn js_sort(v: &mut [String]) {
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
}

/// A failure at byte `offset` of the parser input.
pub(crate) fn failure_at(offset: usize, message: impl Into<String>) -> ParseFailure {
    ParseFailure {
        message: message.into(),
        offset: Some(offset),
        position: None,
        limit: None,
    }
}

/// How an error message names the input at `rest`: its first token-like
/// run, a line break or the end of the input.
pub(crate) fn found(rest: &str) -> String {
    match rest.chars().next() {
        None => "the end of the input".into(),
        Some('\n' | '\r') => "a line break".into(),
        Some(c) if !c.is_alphanumeric() && c != '_' => format!("`{c}`"),
        Some(_) => {
            let word: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
                .take(40)
                .collect();
            format!("`{word}`")
        }
    }
}

/// `---[\t ]*\r?\n(?:[\S\s]*?\r?\n)?---(?:\r?\n|(?!\S))`: the length of a
/// YAML block at the start of `rest`.
fn yaml_len(rest: &str) -> Option<usize> {
    let after = rest.strip_prefix("---")?;
    let after = after.trim_start_matches([' ', '\t']);
    let body = after.strip_prefix('\n').or_else(|| after.strip_prefix("\r\n"))?;
    let start = rest.len() - body.len();
    // The closing `---` at the body start or after a line break.
    let mut at = 0;
    loop {
        let candidate = &body[at..];
        if let Some(tail) = candidate.strip_prefix("---") {
            let end = if tail.starts_with('\n') {
                1
            } else if tail.starts_with("\r\n") {
                2
            } else if tail.chars().next().is_none_or(js_space) {
                0
            } else {
                // Not a closing line: continue after the next break.
                let next = candidate.find('\n')? + 1;
                at += next;
                continue;
            };
            return Some(start + at + 3 + end);
        }
        let next = candidate.find('\n')? + 1;
        at += next;
    }
}

/// `%%{[\S\s]*?}%%(?:\r?\n|(?!\S))`: the length of a directive at the start
/// of `rest`.
fn directive_len(rest: &str) -> Option<usize> {
    if !rest.starts_with("%%{") {
        return None;
    }
    let mut from = 3;
    loop {
        let close = from + rest[from..].find("}%%")?;
        let tail = &rest[close + 3..];
        let end = if tail.starts_with('\n') {
            1
        } else if tail.starts_with("\r\n") {
            2
        } else if tail.chars().next().is_none_or(js_space) {
            0
        } else {
            from = close + 1;
            continue;
        };
        return Some(close + 3 + end);
    }
}

/// Langium's `STRING` terminal, `"([^"\\]|\\.)*"|'([^'\\]|\\.)*'`: the
/// length of a quoted string at the start of `rest`.
pub(crate) fn string_len(rest: &str) -> Option<usize> {
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let mut chars = rest.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        if c == quote {
            return Some(i + 1);
        }
        if c == '\\' {
            // `.`: any character but a line terminator.
            match chars.next() {
                Some((_, '\n' | '\r' | '\u{2028}' | '\u{2029}')) | None => return None,
                Some(_) => {}
            }
        }
    }
    None
}

/// Langium's `convertString`: the quotes removed, escapes resolved.
pub(crate) fn convert_string(token: &str) -> String {
    let inner = &token[1..token.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('v') => out.push('\u{b}'),
            Some('0') => out.push('\0'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// `parseFloat(text)`: the longest decimal prefix after leading white
/// space. The words `Infinity` and `NaN` give `None` (they are not JSON
/// numbers); a prefix beyond the range of `f64`, such as `1e400`, gives
/// `Some(inf)`, as `parseFloat` does.
pub(crate) fn parse_float(text: &str) -> Option<f64> {
    let text = text.trim_start_matches(js_space);
    text[..float_prefix(text.as_bytes())?].parse().ok()
}

/// The length of the longest prefix of `text` matching
/// `[+-]?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?`, if any.
fn float_prefix(text: &[u8]) -> Option<usize> {
    let digits = |from: usize| from + text[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let start = usize::from(matches!(text.first(), Some(b'+' | b'-')));
    let integer = digits(start);
    let mut end = if integer > start {
        match text.get(integer) {
            Some(b'.') => digits(integer + 1),
            _ => integer,
        }
    } else if text.get(start) == Some(&b'.') && digits(start + 1) > start + 1 {
        digits(start + 1)
    } else {
        return None;
    };
    if let Some(b'e' | b'E') = text.get(end) {
        let sign = end + 1 + usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(sign);
        if exponent > sign {
            end = exponent;
        }
    }
    Some(end)
}

/// `parseInt(text, radix)`: an optional sign, then the longest prefix of
/// digits after leading white space; without a radix (or with 16) a `0x`
/// prefix reads hexadecimal. NaN without any digit.
pub(crate) fn parse_int(text: &str, radix: Option<u32>) -> f64 {
    let t = text.trim_start_matches(js_space);
    let (sign, rest) = match t.strip_prefix('-') {
        Some(r) => (-1.0, r),
        None => (1.0, t.strip_prefix('+').unwrap_or(t)),
    };
    let hex = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X"));
    let (radix, rest) = match (radix, hex) {
        (None | Some(16), Some(r)) => (16, r),
        (radix, _) => (radix.unwrap_or(10), rest),
    };
    let mut value = 0.0_f64;
    let mut any = false;
    for c in rest.chars() {
        let Some(d) = c.to_digit(radix) else { break };
        value = value * f64::from(radix) + f64::from(d);
        any = true;
    }
    if any { sign * value } else { f64::NAN }
}

/// Read a diagram's YAML frontmatter or metadata using the same scalar and
/// mapping rules; a duplicate key's message names the key and its position,
/// counted from `first_line` (serde-saphyr's own suggests a library option).
/// A non-finite number (`.inf`, `.nan`, `1e400`) has no JSON value: it
/// reads as null, which a configuration merge drops, and warns.
pub(crate) fn yaml_value(text: &str, first_line: u64) -> Result<serde_json::Value, String> {
    let value = yaml_with(text, first_line, frontmatter_options())?;
    // Only a non-finite number or an empty value reads as null
    // (`null_as_string`); a second pass that rejects the former finds it.
    if has_null(&value) {
        let mut options = frontmatter_options();
        options.non_finite_float_policy = serde_saphyr::NonFiniteFloatPolicy::Reject;
        if let Err(e) = serde_saphyr::from_str_with_options::<serde_json::Value>(text, options)
            && let serde_saphyr::Error::NonFiniteFloat { value, location } = e.without_snippet()
        {
            crate::engine::warn_at(
                crate::engine::WarningKind::InvalidSetting,
                format!("the front-matter value `{value}` is not a finite number; it is ignored"),
                Some(crate::engine::Location {
                    line: (location.line() + first_line - 1) as usize,
                    column: location.column() as usize,
                }),
            );
        }
    }
    Ok(value)
}

fn has_null(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => true,
        serde_json::Value::Array(items) => items.iter().any(has_null),
        serde_json::Value::Object(map) => map.values().any(has_null),
        _ => false,
    }
}

/// The scalar and mapping rules of [`yaml_value`].
fn frontmatter_options() -> serde_saphyr::Options {
    serde_saphyr::options! {
        strict_booleans: true,
        leading_zero_numbers_as_strings: true,
        allow_numeric_underscores: false,
        null_as_string: true,
        ignore_binary_tag_for_string: true,
        non_finite_float_policy: serde_saphyr::NonFiniteFloatPolicy::PassThrough,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
        merge_keys: serde_saphyr::MergeKeyPolicy::AsOrdinary,
        reject_unsupported_tags: true,
        with_snippet: false,
    }
}

/// `text` read with `options`; a duplicate key's message as [`yaml_value`]
/// writes it.
fn yaml_with(text: &str, first_line: u64, options: serde_saphyr::Options) -> Result<serde_json::Value, String> {
    serde_saphyr::from_str_with_options(text, options).map_err(|e| match e.without_snippet() {
        serde_saphyr::Error::DuplicateMappingKey { key, location } => {
            let key = key.as_deref().map(|k| format!(" `{k}`")).unwrap_or_default();
            format!(
                "duplicate key{key} at line {}, column {}",
                location.line() + first_line - 1,
                location.column()
            )
        }
        _ => e.to_string(),
    })
}

/// `yaml.load(text, {schema: yaml.JSON_SCHEMA})`: the YAML of `@{ ... }`
/// shape data (flowchart, agentflow, kanban) and of sequence participant
/// metadata. Plain scalars resolve as Mermaid 12.4.1's js-yaml does
/// (probed): `true`/`True`/`TRUE`, `null`/`Null`/`~`, decimal integers with
/// leading zeros (`0123` is 123), lowercase `0x`/`0o`/`0b` prefixes and
/// floats are values; underscores (`1_000`), uppercase prefixes, `yes`/`on`
/// and timestamps stay text. Non-finite numbers (`.inf`, `.nan`, `1e400`;
/// js-yaml reads Infinity, NaN and the text `1e400`) have no JSON value
/// and read as null.
pub(crate) fn load_yaml(text: &str) -> Result<serde_json::Value, String> {
    let mut options = frontmatter_options();
    options.leading_zero_numbers_as_strings = false;
    options.legacy_octal_numbers = false;
    options.lowercase_radix_prefixes_only = true;
    yaml_with(text, 1, options).map_err(|e| format!("invalid shape data: {e}"))
}

/// [`load_yaml`] for flowchart and agentflow shape data, which Mermaid 13
/// reads with its own YAML reader: anchors and aliases (`&a`, `*a`) and
/// tags (`!t`) are a parse error there, where js-yaml resolved them.
pub(crate) fn load_shape_data_yaml(text: &str) -> Result<serde_json::Value, String> {
    let mut options = frontmatter_options();
    options.leading_zero_numbers_as_strings = false;
    options.legacy_octal_numbers = false;
    options.lowercase_radix_prefixes_only = true;
    let mut budget = options.budget.clone().unwrap_or_default();
    budget.max_anchors = 0;
    budget.max_aliases = 0;
    options.budget = Some(budget);
    yaml_with(text, 1, options).map_err(|e| {
        if load_yaml(text).is_ok() {
            "invalid shape data: YAML anchors, aliases and tags are not supported".to_owned()
        } else {
            format!("invalid shape data: {e}")
        }
    })
}

/// Warns that `what`, a YAML number where Mermaid needs text, is drawn as its
/// string where Mermaid fails.
pub(crate) fn warn_non_text(what: &str) {
    crate::engine::warn(
        crate::engine::WarningKind::NonTextValue,
        format!("{what} is a number, drawn as its string (Mermaid fails; quote it to keep its spelling)"),
    );
}

/// The parser input of a Langium family's preprocessed `code` (front matter and
/// directives removed, `render_text` and `parser_input` applied, a line
/// break appended as `Diagram.fromText` does) parsed with `parse`, and the
/// front matter title. Failures carry their source line and column.
pub(crate) fn langium_input_with<T>(
    code: &crate::config::Preprocessed,
    config: &serde_json::Value,
    parse: impl FnOnce(&str) -> Result<T, ParseFailure>,
) -> anyhow::Result<(T, Option<String>)> {
    langium_prepared(code, config, Ok, parse)
}

/// [`langium_input_with`] with the parser input passed through `prepare`
/// first (sankey's CSV trimming, treeview's indentation check).
pub(crate) fn langium_prepared<T>(
    code: &crate::config::Preprocessed,
    config: &serde_json::Value,
    prepare: impl FnOnce(String) -> anyhow::Result<String>,
    parse: impl FnOnce(&str) -> Result<T, ParseFailure>,
) -> anyhow::Result<(T, Option<String>)> {
    let text = crate::config::render_text(&code.cleaned, config).map_err(anyhow::Error::msg)?;
    let input = prepare(crate::config::parser_input(text))?;
    let map = SourceMap::new(code, &input);
    let ast = parse(&input).map_err(|e| located(e, &map))?;
    Ok((ast, code.title.clone()))
}

/// A family's `parse_db_with` over `source` preprocessed here (tests; a
/// render passes its own preprocessing).
#[cfg(test)]
pub(crate) fn from_source<'c, T>(
    parse_db_with: impl FnOnce(&crate::config::Preprocessed, &'c serde_json::Value) -> anyhow::Result<T>,
    source: &str,
    config: &'c serde_json::Value,
) -> anyhow::Result<T> {
    let code = crate::config::preprocess_diagram(source).map_err(anyhow::Error::msg)?;
    parse_db_with(&code, config)
}

/// A parse failure as a render error: its offset mapped to the source line
/// and column, which also lead the message.
pub(crate) fn located(mut e: ParseFailure, map: &SourceMap<'_>) -> anyhow::Error {
    e.position = e.offset.and_then(|o| map.position(o));
    e.message = match e.position {
        Some((line, column)) => {
            format!("Parse error on line {line}, column {column}: {}", e.message)
        }
        None => format!("Parse error: {}", e.message),
    };
    anyhow::Error::new(e)
}

#[cfg(test)]
mod tests;

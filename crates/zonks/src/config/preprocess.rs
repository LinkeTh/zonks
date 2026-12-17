//! Ports of Mermaid's diagram preprocessing that affects configuration:
//! `preprocessDiagram` (frontmatter, `%%{init}%%`/`%%{wrap}%%` directives),
//! `detectInit`, `detectDirective`, `removeDirectives` and `detectType`.
use super::merge::{assign_with_depth, deep_merge};
use serde_json::{Map, Value};

/// `cleanupText`: newline normalization and double-quoted tag attributes.
pub(crate) fn cleanup_text(code: &str) -> String {
    let code = code.replace("\r\n", "\n").replace('\r', "\n");
    // /<(\w+)([^>]*)>/g -> attributes `="x"` become `='x'`.
    let mut out = String::with_capacity(code.len());
    let mut rest = code.as_str();
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let name_len = after
            .char_indices()
            .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_'))
            .map_or(after.len(), |(i, _)| i);
        match after[name_len..].find('>') {
            Some(end) if name_len > 0 => {
                let attributes = &after[name_len..name_len + end];
                out.push('<');
                out.push_str(&after[..name_len]);
                out.push_str(&quote_attributes(attributes));
                out.push('>');
                rest = &after[name_len + end + 1..];
            }
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// /="([^"]*)"/g -> ='$1'
fn quote_attributes(attributes: &str) -> String {
    let mut out = String::new();
    let mut rest = attributes;
    while let Some(i) = rest.find("=\"") {
        let value = &rest[i + 2..];
        match value.find('"') {
            Some(end) => {
                out.push_str(&rest[..i]);
                out.push_str("='");
                out.push_str(&value[..end]);
                out.push('\'');
                rest = &value[end + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

pub(crate) struct FrontMatter<'a> {
    pub indent: &'a str,
    pub body: &'a str,
    /// Length of the whole block, as `text.slice(match.length)` uses it.
    pub length: usize,
}

/// `matchFrontMatter`: `/^([^\S\n\r]*)-{3}\s*[\n\r](.*?)[\n\r]\1-{3}\s*[\n\r]+/s`.
pub(crate) fn match_front_matter(text: &str) -> Option<FrontMatter<'_>> {
    let horizontal = |c: char| c.is_whitespace() && c != '\n' && c != '\r';
    let indent_len = text.find(|c: char| !horizontal(c)).unwrap_or(text.len());
    let indent = &text[..indent_len];
    let after = text[indent_len..].strip_prefix("---")?;
    let open = text.len() - after.len();
    // `\s*[\n\r]`: the body starts after the last newline of the whitespace run.
    let run = after.find(|c: char| !c.is_whitespace()).unwrap_or(after.len());
    let last_newline = after[..run].rfind(['\n', '\r'])?;
    let body_start = open + last_newline + 1;
    // Lazy body: the first `[\n\r]indent---` followed by whitespace containing a newline.
    let mut search = body_start;
    while let Some(offset) = text[search..].find(['\n', '\r']) {
        let newline = search + offset;
        let candidate = &text[newline + 1..];
        if let Some(close) = candidate.strip_prefix(indent).and_then(|c| c.strip_prefix("---")) {
            let close_start = text.len() - close.len();
            let run = close.find(|c: char| !c.is_whitespace()).unwrap_or(close.len());
            if let Some(last) = close[..run].rfind(['\n', '\r']) {
                return Some(FrontMatter {
                    indent,
                    body: &text[body_start..newline],
                    length: close_start + last + 1,
                });
            }
        }
        search = newline + 1;
    }
    None
}

pub(crate) struct Metadata {
    pub title: Option<String>,
    pub display_mode: Option<String>,
    pub config: Option<Value>,
}

/// A front matter string, other values as their JSON text (not JavaScript's
/// `String(value)`: `1.0` stays `1.0`, objects are not `[object Object]`).
fn json_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The largest front matter block a render reads.
const FRONT_MATTER_LIMIT: usize = 16 * 1024;

/// `extractFrontMatter`: the remaining text and recognized metadata. Where
/// Mermaid would coerce, it fails explicitly instead: a block over 16 KiB,
/// a `config` that is not an object, a `title` that is a mapping or a
/// sequence.
pub(crate) fn extract_front_matter(text: &str) -> Result<(&str, Metadata), String> {
    let empty = Metadata {
        title: None,
        display_mode: None,
        config: None,
    };
    let Some(front) = match_front_matter(text) else {
        return Ok((text, empty));
    };
    if front.body.len() > FRONT_MATTER_LIMIT {
        return Err("frontmatter exceeds 16 KiB".into());
    }
    let body = if front.indent.is_empty() {
        front.body.to_string()
    } else {
        front
            .body
            .split('\n')
            .map(|line| line.strip_prefix(front.indent).unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let parsed: Value = if body.trim().is_empty() {
        Value::Null
    } else {
        // The body's first line in the source.
        let first_line = 1 + text[..front.body.as_ptr().addr() - text.as_ptr().addr()].matches('\n').count() as u64;
        crate::parse::yaml_value(&body, first_line).map_err(|e| format!("invalid YAML frontmatter: {e}"))?
    };
    let mut metadata = empty;
    if let Value::Object(object) = parsed {
        if let Some(mode) = object.get("displayMode").filter(|v| super::js::truthy(v)) {
            metadata.display_mode = Some(json_text(mode));
        }
        if let Some(title) = object.get("title").filter(|v| super::js::truthy(v)) {
            if title.is_object() || title.is_array() {
                return Err("frontmatter title must be text, not a mapping or a sequence".into());
            }
            metadata.title = Some(json_text(title));
        }
        if let Some(config) = object.get("config").filter(|v| super::js::truthy(v)) {
            if !config.is_object() {
                return Err("frontmatter config must be an object".into());
            }
            metadata.config = Some(config.clone());
        }
    }
    Ok((&text[front.length..], metadata))
}

/// One `%%{type: args}%%` match of `directiveRegex`.
struct DirectiveMatch {
    start: usize,
    end: usize,
    /// Group 1 (`type:`) or group 2 (`type`).
    kind: String,
    /// Group 3 (a single word) or group 4 (the raw argument text).
    word: Option<String>,
    raw: Option<String>,
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Scanner for `/%{2}{\s*(?:(\w+)\s*:|(\w+))\s*(?:(\w+)|((?:(?!}%{2}).|\r?\n)*))?\s*(?:}%{2})?/gi`.
fn directive_matches(text: &str) -> Vec<DirectiveMatch> {
    let mut out = vec![];
    let mut from = 0;
    while let Some(offset) = text[from..].find("%%{") {
        let start = from + offset;
        let mut pos = start + 3;
        let skip_ws = |pos: usize| pos + text[pos..].find(|c: char| !c.is_whitespace()).unwrap_or(text.len() - pos);
        pos = skip_ws(pos);
        let word_len = text[pos..].find(|c: char| !is_word(c)).unwrap_or(text.len() - pos);
        if word_len == 0 {
            from = start + 1;
            continue;
        }
        let kind = text[pos..pos + word_len].to_string();
        pos += word_len;
        let after_kind = skip_ws(pos);
        if text[after_kind..].starts_with(':') {
            pos = after_kind + 1;
        }
        pos = skip_ws(pos);
        // Group 3 is tried first: a word that the rest of the pattern accepts.
        let word_len = text[pos..].find(|c: char| !is_word(c)).unwrap_or(text.len() - pos);
        let (word, raw);
        if word_len > 0 {
            word = Some(text[pos..pos + word_len].to_string());
            raw = None;
            pos += word_len;
        } else {
            // Group 4: everything up to the first `}%%`.
            let end = text[pos..].find("}%%").map_or(text.len(), |i| pos + i);
            raw = Some(text[pos..end].to_string());
            word = None;
            pos = end;
        }
        pos = skip_ws(pos);
        if text[pos..].starts_with("}%%") {
            pos += 3;
        }
        out.push(DirectiveMatch {
            start,
            end: pos,
            kind,
            word,
            raw,
        });
        from = pos.max(start + 1);
    }
    out
}

/// `removeDirectives`.
pub(crate) fn remove_directives(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in directive_matches(text) {
        out.push_str(&text[last..m.start]);
        last = m.end;
    }
    out.push_str(&text[last..]);
    out
}

struct Directive {
    kind: Option<String>,
    args: Value,
}

/// `detectDirective(text, type)`; `None` when no directive matched (upstream
/// returns `{type: text, args: null}`), `Err` when arguments fail `JSON.parse`.
fn detect_directives(text: &str, kind: &dyn Fn(&str) -> bool) -> Result<Vec<Directive>, ()> {
    let text = text.trim().replace('\'', "\"");
    let mut result = vec![];
    for m in directive_matches(&text) {
        if !kind(&m.kind) {
            continue;
        }
        let args = if let Some(word) = m.word {
            Value::String(word.trim().to_string())
        } else {
            match m.raw.map(|raw| raw.trim().to_string()) {
                Some(raw) if !raw.is_empty() => serde_json::from_str(&raw).map_err(|_| ())?,
                _ => Value::Null,
            }
        };
        result.push(Directive { kind: Some(m.kind), args });
    }
    Ok(result)
}

/// Mermaid diagram type ids in detector registration order (full build,
/// zenuml registered last as an external diagram).
/// A diagram type id and its detector.
type Detector = (&'static str, fn(&str) -> bool);

const DETECTORS: &[Detector] = &[
    ("error", |t| t.trim().eq_ignore_ascii_case("error")),
    ("---", |t| t.trim_start().to_lowercase().starts_with("---")),
    ("flowchart-elk", |t| starts(t, "flowchart-elk")),
    ("mindmap", |t| starts(t, "mindmap")),
    ("architecture", |t| starts(t, "architecture")),
    // `/^\s*agentflow(?:-beta)?(?=\s|;|$)/`.
    ("agentflow", |t| {
        let t = t.trim_start();
        ["agentflow-beta", "agentflow"].iter().any(|k| {
            t.strip_prefix(k)
                .is_some_and(|r| r.is_empty() || r.starts_with(|c| crate::parse::js_space(c) || c == ';'))
        })
    }),
    ("c4", |t| {
        starts(t, "C4Context") || ["C4Container", "C4Component", "C4Dynamic", "C4Deployment"].iter().any(|k| t.contains(k))
    }),
    ("kanban", |t| starts(t, "kanban")),
    ("classDiagram", |t| starts(t, "classDiagram")),
    ("er", |t| starts(t, "erDiagram")),
    ("gantt", |t| starts(t, "gantt")),
    ("info", |t| starts(t, "info")),
    ("pie", |t| starts(t, "pie")),
    ("requirement", |t| starts(t, "requirement")),
    ("sequence", |t| starts(t, "sequenceDiagram")),
    ("swimlane", |t| starts_word(t, "swimlane-beta")),
    ("flowchart-v2", |t| starts(t, "graph") || starts(t, "flowchart")),
    ("timeline", |t| starts(t, "timeline")),
    ("gitGraph", |t| starts(t, "gitGraph")),
    ("stateDiagram", |t| starts(t, "stateDiagram")),
    ("journey", |t| starts(t, "journey")),
    ("quadrantChart", |t| starts(t, "quadrantChart")),
    ("sankey", |t| starts(t, "sankey")),
    ("packet", |t| starts(t, "packet")),
    ("xychart", |t| starts(t, "xychart")),
    ("block", |t| starts(t, "block")),
    ("eventmodeling", |t| starts(t, "eventmodeling")),
    ("treeView", |t| starts(t, "treeView-beta")),
    ("radar", |t| starts(t, "radar-beta")),
    ("ishikawa", |t| {
        let t = t.trim_start().to_ascii_lowercase();
        t.strip_prefix("ishikawa")
            .map(|r| r.strip_prefix("-beta").unwrap_or(r))
            .is_some_and(|r| !r.starts_with(is_word))
    }),
    ("treemap", |t| starts(t, "treemap")),
    // Mermaid's railroad and wardley detectors ignore case, their Langium
    // grammars do not: an uppercase header is no diagram (render agrees).
    ("railroad", |t| starts(t, "railroad-beta")),
    ("railroadEbnf", |t| starts(t, "railroad-ebnf-beta")),
    ("railroadAbnf", |t| starts(t, "railroad-abnf-beta")),
    ("railroadPeg", |t| starts(t, "railroad-peg-beta")),
    ("venn", |t| starts(t, "venn-beta")),
    ("wardley", |t| starts(t, "wardley-beta")),
    ("cynefin", |t| {
        t.trim_start()
            .strip_prefix("cynefin-beta")
            .is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c.is_whitespace() || c == ':'))
    }),
    ("usecase", |t| {
        t.trim_start()
            .strip_prefix("usecase-beta")
            .is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace))
    }),
    ("zenuml", |t| starts(t, "zenuml")),
];

fn starts(text: &str, prefix: &str) -> bool {
    text.trim_start().starts_with(prefix)
}
fn starts_word(text: &str, prefix: &str) -> bool {
    text.trim_start().strip_prefix(prefix).is_some_and(|r| !r.starts_with(is_word))
}

/// `stripAnyComments`: `text.replace(/\s*%%.*\n/gm, '\n')`.
fn strip_any_comments(text: &str) -> String {
    // A text without `%%` has no line to change.
    if !text.contains("%%") {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match line.find("%%") {
            Some(i) if line.ends_with('\n') => {
                let kept = line[..i].trim_end();
                out.push_str(kept);
                out.push('\n');
            }
            _ => out.push_str(line),
        }
    }
    out
}

/// `detectType(text)`: the diagram type id, or `None` (UnknownDiagramError).
pub(crate) fn detect_type(text: &str) -> Option<&'static str> {
    let text = match match_front_matter(text) {
        Some(front) => &text[front.length..],
        None => text,
    };
    let text = strip_any_comments(&remove_directives(text));
    DETECTORS.iter().find(|(_, detector)| detector(&text)).map(|(id, _)| *id)
}

/// `detectInit(text)`: the merged `%%{init}%%` arguments, with `config` moved
/// to the detected diagram's section.
fn detect_init(text: &str, config_keys: &dyn Fn(&str) -> bool) -> Option<Value> {
    // /(?:init\b)|(?:initialize\b)/ anywhere in the type name.
    let bounded = |kind: &str, word: &str| kind.match_indices(word).any(|(i, _)| !kind[i + word.len()..].starts_with(is_word));
    let is_init = |kind: &str| bounded(kind, "init") || bounded(kind, "initialize");
    let mut inits = detect_directives(text, &is_init).ok()?;
    let mut results = match inits.len() {
        0 => return None,
        1 => inits.remove(0).args,
        _ => {
            let mut args = Value::Array(inits.into_iter().map(|d| d.args).collect());
            super::sanitize::sanitize_directive(&mut args, config_keys);
            assign_with_depth(Some(Value::Object(Map::new())), &args, 2)?
        }
    };
    if results.is_null() {
        return None;
    }
    if let Value::Object(object) = &mut results
        && let Some(config) = object.remove("config")
    {
        let kind = match detect_type(text) {
            Some("flowchart-v2") | None => "flowchart",
            Some(kind) => kind,
        };
        object.insert(kind.to_string(), config);
    }
    Some(results)
}

/// The directive part of `processDirectives(code)`: the merged `init`
/// arguments plus `wrap` (unsanitized; `addDirective` sanitizes).
pub(crate) fn directive_config(text: &str, config_keys: &dyn Fn(&str) -> bool) -> Value {
    let mut directive = detect_init(text, config_keys).unwrap_or_else(|| Value::Object(Map::new()));
    let wraps = detect_directives(text, &|kind| kind.contains("wrap")).unwrap_or_default();
    if let Value::Object(object) = &mut directive {
        if wraps.len() > 1 {
            object.insert("wrap".into(), Value::Bool(wraps.iter().any(|d| d.kind.as_deref() == Some("wrap"))));
        } else if wraps.first().is_some_and(|d| d.kind.as_deref() == Some("wrap")) {
            object.insert("wrap".into(), Value::Bool(true));
        }
    }
    directive
}

/// The result of `preprocessDiagram`: merged configuration, the
/// comment-stripped code (`code.cleaned`) and the frontmatter title; also
/// the normalized source (`cleanupText`), which detection reads. A render
/// computes it once (`engine::preprocess`; renderers read it through
/// `Resolved::code_for`).
#[derive(Clone)]
pub(crate) struct Preprocessed {
    pub config: Value,
    /// `cleanupText(code)`: the source with normalized line breaks.
    pub normalized: String,
    /// The byte length of the front matter block at the start of
    /// [`Self::normalized`] (0 without one).
    pub front_matter: usize,
    pub cleaned: String,
    /// `code.withComments`: the code before `cleanupComments`.
    pub with_comments: String,
    pub title: Option<String>,
    /// `detectType` of [`Self::normalized`], computed once: the "---" check
    /// (`engine::preprocess`), the configuration scope and the diagram type
    /// the render resolves read it.
    pub detected: Option<&'static str>,
}

/// The configuration part of `preprocessDiagram(code)`.
pub(crate) fn preprocess(code: &str, config_keys: &dyn Fn(&str) -> bool) -> Result<Preprocessed, String> {
    let normalized = cleanup_text(code);
    let (text, metadata) = extract_front_matter(&normalized)?;
    let mut front_config = metadata.config.unwrap_or_else(|| Value::Object(Map::new()));
    if let Some(mode) = metadata.display_mode
        && let Value::Object(object) = &mut front_config
    {
        let gantt = object.entry("gantt").or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(gantt) = gantt {
            gantt.insert("displayMode".into(), Value::String(mode));
        }
    }
    let directive = directive_config(text, config_keys);
    // cleanAndMerge(frontMatter.config, directive) = merge({}, a, b)
    let mut config = Value::Object(Map::new());
    deep_merge(&mut config, &front_config);
    deep_merge(&mut config, &directive);
    let with_comments = remove_directives(text);
    let title = metadata.title;
    let front_matter = normalized.len() - text.len();
    let detected = detect_type(&normalized);
    Ok(Preprocessed {
        config,
        cleaned: cleanup_comments(&with_comments),
        with_comments,
        title,
        front_matter,
        normalized,
        detected,
    })
}

/// `cleanupComments`: `text.replace(/^\s*%%(?!{)[^\n]+\n?/gm, '').trimStart()`.
pub(crate) fn cleanup_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut copied, mut pos) = (0, 0);
    while pos < text.len() {
        // Multiline `^`: the start or just after a line terminator. A match
        // never needs a shorter `\s*`: the character it would stop at is
        // whitespace, not `%`.
        let line_start = pos == 0
            || text[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'));
        if line_start {
            let rest = &text[pos..];
            let marker = rest.len() - rest.trim_start_matches(crate::parse::js_space).len();
            let after = &rest[marker..];
            if let Some(tail) = after.strip_prefix("%%")
                && tail.chars().next().is_some_and(|c| c != '{' && c != '\n')
            {
                let line = tail.find('\n').map_or(tail.len(), |n| n + 1);
                out.push_str(&text[copied..pos]);
                pos += marker + 2 + line;
                copied = pos;
                continue;
            }
            // Every line start inside this white space run reaches the
            // same `after`: none of them matches either (linear time).
            if marker > 0 {
                pos += marker;
                continue;
            }
        }
        pos += text[pos..].chars().next().map_or(1, char::len_utf8);
    }
    out.push_str(&text[copied..]);
    out.trim_start_matches(crate::parse::js_space).to_owned()
}

/// Mermaid's replacement text when the cleaned code exceeds `maxTextSize`.
pub(crate) const MAX_TEXTLENGTH_EXCEEDED_MSG: &str = "graph TB;a[Maximum text size in diagram exceeded];style a fill:#faa";

/// The text `render` parses: the cleaned code, or
/// [`MAX_TEXTLENGTH_EXCEEDED_MSG`] when its UTF-16 length exceeds
/// `config.maxTextSize ?? 50000` (the comparison coerces with `Number`).
pub(crate) fn render_text<'a>(cleaned: &'a str, config: &Value) -> Result<&'a str, String> {
    let limit = max_text_size(config)?;
    // `length > NaN` is false.
    Ok(if cleaned.encode_utf16().count() as f64 > limit {
        MAX_TEXTLENGTH_EXCEEDED_MSG
    } else {
        cleaned
    })
}

/// `maxTextSize` for every family: a cleaned code whose UTF-16 length
/// exceeds `limit` ([`max_text_size`]) fails as a limit of the input
/// (Mermaid draws a placeholder flowchart instead).
pub(crate) fn check_text_size(cleaned: &str, limit: f64) -> anyhow::Result<()> {
    let length = cleaned.encode_utf16().count();
    // `length > NaN` is false.
    if length as f64 > limit {
        return Err(crate::diagnostics::input_limit(
            "input size",
            format!(
                "Maximum text size in diagram exceeded: {length} UTF-16 units, maxTextSize {}",
                zonks_num::number::to_string(limit)
            ),
        ));
    }
    Ok(())
}

/// `config.maxTextSize ?? 50000` as `Number` coerces it (NaN for what it
/// cannot read); a value Mermaid would coerce in ways not reproduced fails.
pub(crate) fn max_text_size(config: &Value) -> Result<f64, String> {
    Ok(match config.get("maxTextSize") {
        None | Some(Value::Null) => 50_000.0,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::String(s)) => {
            let t = s.trim_matches(crate::parse::js_space);
            if t.is_empty() {
                0.0
            } else if t.bytes().all(|b| b.is_ascii_digit() || b == b'.') && t.bytes().filter(|&b| b == b'.').count() <= 1 && t != "." {
                t.parse().map_err(|_| format!("unsupported maxTextSize {s:?}"))?
            } else {
                return Err(format!("unsupported maxTextSize {s:?}"));
            }
        }
        Some(other) => return Err(format!("unsupported maxTextSize {other}")),
    })
}

/// The text `Diagram.fromText` hands to the parser: `encodeEntities(source) + '\n'`.
pub(crate) fn parser_input(source: &str) -> String {
    let mut text = std::borrow::Cow::Borrowed(source);
    for keyword in ["style", "classDef"] {
        // A text without the keyword has no line to change.
        if text.contains(keyword) {
            text = std::borrow::Cow::Owned(drop_declaration_semicolons(&text, keyword));
        }
    }
    // /#\w+;/g -> `ﬂ°°digits¶ß` or `ﬂ°name¶ß`.
    let mut out = String::with_capacity(text.len() + 1);
    let mut rest = &*text;
    while let Some(hash) = rest.find('#') {
        out.push_str(&rest[..hash]);
        let after = &rest[hash + 1..];
        let word = after
            .bytes()
            .position(|b| !(b.is_ascii_alphanumeric() || b == b'_'))
            .unwrap_or(after.len());
        if word > 0 && after[word..].starts_with(';') {
            let inner = &after[..word];
            out.push_str(if inner.bytes().all(|b| b.is_ascii_digit()) { "ﬂ°°" } else { "ﬂ°" });
            out.push_str(inner);
            out.push_str("¶ß");
            rest = &after[word + 1..];
        } else {
            out.push('#');
            rest = after;
        }
    }
    out.push_str(rest);
    out.push('\n');
    out
}

/// `txt.replace(/<keyword>.*:\S*#.*;/g, s => s.substring(0, s.length - 1))`.
/// `.` and `\S` never cross a line terminator, so each line matches at most
/// once: when it contains `keyword`, then a `:` followed by non-space
/// characters up to a `#`, then a `;`. The greedy match ends at the line's
/// last `;`, which is dropped.
fn drop_declaration_semicolons(text: &str, keyword: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest
            .find(['\n', '\r', '\u{2028}', '\u{2029}'])
            .map_or(rest.len(), |i| i + rest[i..].chars().next().unwrap().len_utf8());
        let line = &rest[..end];
        match declaration_semicolon(line, keyword) {
            Some(semi) => {
                out.push_str(&line[..semi]);
                out.push_str(&line[semi + 1..]);
            }
            None => out.push_str(line),
        }
        rest = &rest[end..];
    }
    out
}

fn declaration_semicolon(line: &str, keyword: &str) -> Option<usize> {
    let start = line.find(keyword)? + keyword.len();
    let last_semi = line.rfind(';')?;
    let matched = line.char_indices().any(|(hash, c)| {
        c == '#'
            && hash >= start
            && hash < last_semi
            && line[start..hash]
                .char_indices()
                .rev()
                .take_while(|(_, c)| !crate::parse::js_space(*c))
                .any(|(_, c)| c == ':')
    });
    matched.then_some(last_semi)
}

#[cfg(test)]
mod tests;

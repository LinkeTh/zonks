//! The `yaml` diagram's parser (Mermaid 13 `diagram-json/src/parser/
//! yaml.ts`, `yaml-build.ts`): the header, statements before the body, and
//! one YAML document read with `granit-parser`'s events into the JSON
//! diagram's model. Anchors and aliases are kept (an alias is drawn as
//! `*name` with an edge to its anchored box); tags, complex keys and a
//! second document fail as in Mermaid 13. Plain scalars resolve as Mermaid
//! 13's YAML 1.2 JSON schema does.
use super::model::{Kind, Member, Model, ROOT_PATH, Value, index_path, key_path};
use super::statements::{Fail, Parsed, Statements, Warned, expect_line_end, fail, line_end, newline_at, skip_blanks};
use super::strict::{duplicate, header, skip_trivia};
use granit_parser::{Event, Parser, ScalarStyle, Span};

/// Parses a `yaml` diagram `src` (front matter and directives removed).
pub(super) fn parse(src: &str, title: Option<String>) -> Parsed<(Model, Vec<Warned>)> {
    let prefix = |mut f: Fail| {
        if !f.message.starts_with("Invalid") {
            f.message = format!("Invalid YAML: {}", f.message);
        }
        f
    };
    let mut i = skip_trivia(src, 0);
    i = header(src, i, "yaml").map_err(prefix)?;
    // The statements: lines before the first line of the body.
    let mut statements = Statements::default();
    let mut line = i + super::statements::line_end(src, i) - i;
    line += newline_at(src, line);
    let body = loop {
        if line >= src.len() {
            break src.len();
        }
        let at = skip_blanks(src, line);
        let nl = newline_at(src, at);
        if at >= src.len() {
            break src.len();
        }
        if nl > 0 {
            line = at + nl;
            continue;
        }
        if src[at..].starts_with("%%") {
            line = line_end(src, at);
            line += newline_at(src, line);
            continue;
        }
        if !Statements::yaml_starts(src, at) {
            break line;
        }
        let end = statements.statement(src, at, "YAML").map_err(prefix)?.unwrap_or(at);
        expect_line_end(src, end, "the statement").map_err(prefix)?;
        line = line_end(src, end);
        line += newline_at(src, line);
    };
    let (start, end) = body_slice(src, body)?;
    let mut warnings = vec![];
    let root = read_document(src, start, end, &mut warnings)?;
    warnings.sort_by_key(|w| w.2);
    Ok((statements.model(root, title, &mut warnings), warnings))
}

const SECOND_DOC: &str = "Invalid YAML: a YAML diagram holds a single document";
const EMPTY_BODY: &str = "Invalid YAML: expected a YAML value, got the end of the text";

/// Lines of `src` from `from`: `(start, end)` of each, without its break.
fn lines(src: &str, from: usize) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut pos = from;
    while pos < src.len() {
        let end = line_end(src, pos);
        out.push((pos, end));
        let nl = newline_at(src, end);
        if nl == 0 {
            break;
        }
        pos = end + nl;
    }
    out
}

/// A document marker line: `---` or `...`, alone (a comment may follow).
fn marker(text: &str, indent: usize, mark: &str) -> Option<bool> {
    let rest = text
        .get(indent..)
        .filter(|_| text.bytes().take(indent).all(|c| c == b' '))?
        .strip_prefix(mark)?;
    if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let rest = rest.trim_start_matches([' ', '\t']);
    Some(rest.is_empty() || rest.starts_with('#'))
}

/// The document's text in `src[body..]`: after a leading `---`, up to a
/// `...`; a second document or content after `...` fails.
fn body_slice(src: &str, body: usize) -> Parsed<(usize, usize)> {
    let all = lines(src, body);
    let content = |from: usize| {
        (from..all.len()).find(|&k| {
            let t = src[all[k].0..all[k].1].trim();
            !t.is_empty() && !t.starts_with('#')
        })
    };
    let Some(first) = content(0) else {
        return fail(src.len(), EMPTY_BODY);
    };
    let text = |k: usize| &src[all[k].0..all[k].1];
    let indent_of = |k: usize| text(k).bytes().take_while(|c| *c == b' ').count();
    let mut start_line = first;
    let first_indent = indent_of(first);
    match (marker(text(first), first_indent, "---"), marker(text(first), first_indent, "...")) {
        (Some(true), _) => match content(first + 1) {
            Some(k) => start_line = k,
            None => return fail(src.len(), EMPTY_BODY),
        },
        (Some(false), _) => return fail(all[first].0, "Invalid YAML: start the YAML document on the next line after `---`"),
        (_, Some(true)) => {
            return match content(first + 1) {
                Some(k) => fail(all[k].0, SECOND_DOC),
                None => fail(src.len(), EMPTY_BODY),
            };
        }
        (_, Some(false)) => return fail(all[first].0, "Invalid YAML: unexpected content after `...`"),
        _ => {}
    }
    let indent = indent_of(start_line).min(first_indent);
    for k in start_line + 1..all.len() {
        if marker(text(k), indent, "---").is_some() {
            return fail(all[k].0, SECOND_DOC);
        }
        match marker(text(k), indent, "...") {
            Some(true) => {
                if let Some(after) = content(k + 1) {
                    return fail(all[after].0, SECOND_DOC);
                }
                return Ok((all[start_line].0, all[k].0));
            }
            Some(false) => return fail(all[k].0, "Invalid YAML: unexpected content after `...`"),
            None => {}
        }
    }
    Ok((all[start_line].0, src.len()))
}

/// A node read from the events.
enum Node {
    Scalar {
        value: String,
        style: ScalarStyle,
        at: usize,
        anchor: usize,
    },
    Seq {
        items: Vec<Node>,
        at: usize,
        anchor: usize,
    },
    Map {
        pairs: Vec<(Node, Node)>,
        at: usize,
        anchor: usize,
    },
    Alias {
        id: usize,
        name: String,
        at: usize,
    },
}

impl Node {
    fn at(&self) -> usize {
        match self {
            Node::Scalar { at, .. } | Node::Seq { at, .. } | Node::Map { at, .. } | Node::Alias { at, .. } => *at,
        }
    }
}

/// The YAML of `src[start..end]` as the model's root value.
fn read_document(src: &str, start: usize, end: usize, warnings: &mut Vec<Warned>) -> Parsed<Value> {
    let text = &src[start..end];
    let mut options = granit_parser::Options::default();
    options.emit_comments = false;
    let mut events = Parser::new_from_str_with_options(text, options).peekable();
    let offset = |span: &Span| start + span.start.byte_offset().unwrap_or(0);
    let mut next = move || -> Parsed<Option<(Event<'_>, Span)>> {
        match events.next() {
            None => Ok(None),
            Some(Ok(e)) => Ok(Some(e)),
            Some(Err(e)) => fail(start + e.marker().byte_offset().unwrap_or(0), format!("Invalid YAML: {}", e.info())),
        }
    };
    let mut root = None;
    let mut documents = 0;
    while let Some((event, span)) = next()? {
        match event {
            Event::DocumentStart { .. } => {
                documents += 1;
                if documents > 1 {
                    return fail(offset(&span), SECOND_DOC);
                }
            }
            Event::StreamStart { .. } | Event::StreamEnd { .. } | Event::DocumentEnd { .. } | Event::Anchor { .. } => {}
            event => {
                let node = node(event, span, src, start, &mut next)?;
                if root.is_some() {
                    return fail(node.at(), SECOND_DOC);
                }
                root = Some(node);
            }
        }
    }
    let Some(root) = root else {
        return fail(src.len(), EMPTY_BODY);
    };
    let mut built = Built { anchors: vec![], warnings };
    built.value(&root, ROOT_PATH, ROOT_PATH)
}

type Next<'n, 'e> = dyn FnMut() -> Parsed<Option<(Event<'e>, Span)>> + 'n;

/// The node that starts with `event`, its children read from `next`.
fn node<'e>(event: Event<'e>, span: Span, src: &str, start: usize, next: &mut Next<'_, 'e>) -> Parsed<Node> {
    let at = start + span.start.byte_offset().unwrap_or(0);
    let no_tag = |tag: bool| {
        if tag {
            fail(at, "Invalid YAML: tags (`!`) are not supported")
        } else {
            Ok(())
        }
    };
    let child = |next: &mut Next<'_, 'e>| -> Parsed<Option<Node>> {
        let Some((event, span)) = next()? else {
            return fail(src.len(), "Invalid YAML: unexpected end of the document");
        };
        match event {
            Event::SequenceEnd { .. } | Event::MappingEnd { .. } => Ok(None),
            event => node(event, span, src, start, next).map(Some),
        }
    };
    match event {
        Event::Scalar {
            value,
            style,
            anchor_id,
            tag,
            ..
        } => {
            no_tag(tag.is_some())?;
            Ok(Node::Scalar {
                value: value.into_owned(),
                style,
                at,
                anchor: anchor_id,
            })
        }
        Event::Alias { anchor_id, .. } => {
            let name = span
                .slice(&src[start..])
                .map_or_else(String::new, |s| s.trim_start_matches('*').to_owned());
            Ok(Node::Alias { id: anchor_id, name, at })
        }
        Event::SequenceStart { anchor_id, tag, .. } => {
            no_tag(tag.is_some())?;
            let mut items = vec![];
            while let Some(item) = child(next)? {
                items.push(item);
            }
            Ok(Node::Seq {
                items,
                at,
                anchor: anchor_id,
            })
        }
        Event::MappingStart { anchor_id, tag, .. } => {
            no_tag(tag.is_some())?;
            let mut pairs = vec![];
            while let Some(key) = child(next)? {
                let Some(value) = child(next)? else {
                    return fail(key.at(), "Invalid YAML: a mapping key without a value");
                };
                pairs.push((key, value));
            }
            Ok(Node::Map {
                pairs,
                at,
                anchor: anchor_id,
            })
        }
        _ => fail(at, "Invalid YAML: unexpected content"),
    }
}

/// The YAML 1.2 JSON-schema value of a plain scalar: null, a boolean or a
/// number (as written), else its text.
fn plain(text: &str) -> Kind {
    let s = text.trim_matches([' ', '\t']);
    match s {
        "" | "~" | "null" | "Null" | "NULL" => return Kind::Null,
        "true" | "True" | "TRUE" => return Kind::Bool(true),
        "false" | "False" | "FALSE" => return Kind::Bool(false),
        _ => {}
    }
    if number(s) {
        Kind::Number(s.to_owned())
    } else {
        Kind::String {
            value: text.to_owned(),
            multiline: false,
        }
    }
}

/// `yaml-scalar.ts` `plainNumber`: decimal ints and floats, `0x`, `0o`,
/// `0b`, `.inf` and `.nan`.
fn number(s: &str) -> bool {
    let unsigned = s.strip_prefix(['-', '+']).unwrap_or(s);
    let all = |t: &str, f: fn(&u8) -> bool| !t.is_empty() && t.bytes().all(|c| f(&c));
    if let Some(h) = unsigned.strip_prefix("0x") {
        return all(h, u8::is_ascii_hexdigit);
    }
    if let Some(o) = unsigned.strip_prefix("0o") {
        return all(o, |c| (b'0'..=b'7').contains(c));
    }
    if let Some(b) = unsigned.strip_prefix("0b") {
        return all(b, |c| matches!(c, b'0' | b'1'));
    }
    if matches!(unsigned, ".inf" | ".Inf" | ".INF") || matches!(s, ".nan" | ".NaN" | ".NAN") {
        return true;
    }
    // `(?:[0-9][0-9]*(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][-+]?[0-9]+)?`.
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(e) => (&unsigned[..e], Some(&unsigned[e + 1..])),
        None => (unsigned, None),
    };
    let mantissa_ok = match mantissa.split_once('.') {
        Some((int, frac)) => {
            (all(int, u8::is_ascii_digit) && (frac.is_empty() || all(frac, u8::is_ascii_digit))) || (int.is_empty() && all(frac, u8::is_ascii_digit))
        }
        None => all(mantissa, u8::is_ascii_digit),
    };
    mantissa_ok && exponent.is_none_or(|e| all(e.strip_prefix(['-', '+']).unwrap_or(e), u8::is_ascii_digit))
}

/// What the build has seen: each anchor's id with the AST id and scalar
/// value of its node.
struct Built<'w> {
    anchors: Vec<(usize, String, Option<Value>)>,
    warnings: &'w mut Vec<Warned>,
}

impl Built<'_> {
    fn anchor(&mut self, id: usize, ast: &str, scalar: Option<&Value>) {
        if id != 0 {
            self.anchors.retain(|(a, ..)| *a != id);
            self.anchors.push((id, ast.to_owned(), scalar.cloned()));
        }
    }

    fn value(&mut self, node: &Node, path: &str, ast: &str) -> Parsed<Value> {
        let make = |at: usize, kind: Kind| Value {
            path: path.to_owned(),
            ast: ast.to_owned(),
            at,
            kind,
        };
        Ok(match node {
            Node::Scalar { value, style, at, anchor } => {
                let kind = match style {
                    ScalarStyle::Plain { .. } => plain(value),
                    ScalarStyle::Literal { .. } => Kind::String {
                        value: value.clone(),
                        multiline: true,
                    },
                    _ => Kind::String {
                        value: value.clone(),
                        multiline: false,
                    },
                };
                let v = make(*at, kind);
                self.anchor(*anchor, ast, Some(&v));
                v
            }
            Node::Alias { id, name, at } => {
                let Some((_, target, scalar)) = self.anchors.iter().find(|(a, ..)| a == id).cloned() else {
                    return fail(*at, format!("Invalid YAML: unidentified alias `{name}`"));
                };
                make(
                    *at,
                    Kind::Alias {
                        name: name.clone(),
                        target,
                        scalar: scalar.map(Box::new),
                    },
                )
            }
            Node::Seq { items, at, anchor } => {
                self.anchor(*anchor, ast, None);
                let items = items
                    .iter()
                    .enumerate()
                    .map(|(n, item)| self.value(item, &index_path(path, n), &index_path(ast, n)))
                    .collect::<Parsed<Vec<_>>>()?;
                make(*at, Kind::Array(items))
            }
            Node::Map { pairs, at, anchor } => {
                self.anchor(*anchor, ast, None);
                let mut seen: Vec<(String, usize)> = vec![];
                let mut members = vec![];
                for (key, value) in pairs {
                    let key_text = self.key(key)?;
                    let n = match seen.iter_mut().find(|(k, _)| *k == key_text) {
                        Some(entry) => {
                            entry.1 += 1;
                            entry.1
                        }
                        None => {
                            seen.push((key_text.clone(), 1));
                            1
                        }
                    };
                    if n > 1 {
                        self.warnings.push(duplicate(&key_text, key.at()));
                    }
                    let id = key_path(ast, &key_text);
                    let child_ast = if n == 1 { id } else { format!("{id}@{n}") };
                    let value = self.value(value, &key_path(path, &key_text), &child_ast)?;
                    members.push(Member { key: key_text, value });
                }
                make(*at, Kind::Object(members))
            }
        })
    }

    /// A mapping key as text (`String(value)` of its scalar).
    fn key(&mut self, key: &Node) -> Parsed<String> {
        let scalar = match key {
            Node::Scalar { value, style, .. } => match style {
                ScalarStyle::Plain { .. } => plain(value),
                _ => Kind::String {
                    value: value.clone(),
                    multiline: false,
                },
            },
            Node::Alias { id, name, at } => match self.anchors.iter().find(|(a, ..)| a == id) {
                Some((_, _, Some(v))) => v.kind.clone(),
                Some(_) => return fail(*at, "Invalid YAML: complex (`?`) mapping keys are not supported"),
                None => return fail(*at, format!("Invalid YAML: unidentified alias `{name}`")),
            },
            _ => return fail(key.at(), "Invalid YAML: complex (`?`) mapping keys are not supported"),
        };
        Ok(match scalar {
            Kind::Null => "null".into(),
            Kind::Bool(b) => b.to_string(),
            Kind::Number(text) => number_key(&text),
            Kind::String { value, .. } => value,
            _ => String::new(),
        })
    }
}

/// `String(Number(text))` of a YAML number key (`1.0` is `1`, `0x10` is
/// `16`).
fn number_key(text: &str) -> String {
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let radix = [("0x", 16), ("0o", 8), ("0b", 2)]
        .into_iter()
        .find_map(|(p, r)| unsigned.strip_prefix(p).map(|d| (d, r)));
    let n = match radix {
        Some((digits, r)) => u64::from_str_radix(digits, r).map_or(f64::INFINITY, |v| v as f64),
        None => match unsigned.to_ascii_lowercase().as_str() {
            ".inf" => f64::INFINITY,
            ".nan" => f64::NAN,
            u => u.parse().unwrap_or(f64::NAN),
        },
    };
    zonks_num::number::to_string(if negative { -n } else { n })
}

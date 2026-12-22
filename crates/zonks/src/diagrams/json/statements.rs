//! The statements of JSON and YAML diagrams (Mermaid 13
//! `diagram-json/src/parser/statements.ts`, `styles.ts`): `direction`,
//! `classDef`, `class`, `style`, `path@{ view: … }`, `accTitle` and
//! `accDescr`, each on a line of its own; and their resolution against
//! the document once it is read.
use super::model::{Direction, Kind, Model, ROOT_PATH, Styled, Value, read_path};
use crate::engine::WarningKind;

/// A parse failure: the message and the byte offset of the input it is at;
/// `limit` marks a nesting limit of the input rather than a syntax error.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Fail {
    pub(super) message: String,
    pub(super) at: usize,
    pub(super) limit: bool,
}

pub(super) type Parsed<T> = Result<T, Fail>;

pub(super) fn fail<T>(at: usize, message: impl Into<String>) -> Parsed<T> {
    Err(Fail {
        message: message.into(),
        at,
        limit: false,
    })
}

/// A warning the parse found, at a byte offset of the input.
pub(super) type Warned = (WarningKind, String, usize);

/// A blank: space or tab.
pub(super) fn blank(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

/// A character of a keyword or name: letters, digits, `-`, `_`.
pub(super) fn word_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_'
}

pub(super) fn skip_blanks(src: &str, mut i: usize) -> usize {
    while src.as_bytes().get(i).copied().is_some_and(blank) {
        i += 1;
    }
    i
}

/// The end of the line `i` is on (before its line break).
pub(super) fn line_end(src: &str, i: usize) -> usize {
    src[i..].find(['\n', '\r']).map_or(src.len(), |n| i + n)
}

/// The length of the line break at `i` (0 when none is there).
pub(super) fn newline_at(src: &str, i: usize) -> usize {
    match src.as_bytes().get(i) {
        Some(b'\r') if src.as_bytes().get(i + 1) == Some(&b'\n') => 2,
        Some(b'\r' | b'\n') => 1,
        _ => 0,
    }
}

/// Where a `%%` comment starts on the line of `i`, from `i`; or the line's end.
fn comment_or_line_end(src: &str, i: usize) -> usize {
    let end = line_end(src, i);
    src[i..end].find("%%").map_or(end, |n| i + n)
}

/// How a statement or a value's text is named in an error.
pub(super) fn found(src: &str, i: usize) -> String {
    if i >= src.len() {
        return "the end of the text".into();
    }
    if newline_at(src, i) > 0 {
        return "a line break".into();
    }
    // A word (letters, digits, `-`, `_`), else one character.
    let word = src[i..].bytes().take_while(|c| word_char(*c)).count();
    let text: String = if word > 0 {
        src[i..i + word].chars().take(24).collect()
    } else {
        src[i..].chars().next().map(String::from).unwrap_or_default()
    };
    format!("`{text}`")
}

/// After a statement or the value: only blanks and a `%%` comment before
/// the line break; else an error.
pub(super) fn expect_line_end(src: &str, i: usize, what: &str) -> Parsed<()> {
    let j = skip_blanks(src, i);
    if j >= src.len() || newline_at(src, j) > 0 || src[j..].starts_with("%%") {
        return Ok(());
    }
    fail(j, format!("expected the end of the line after {what}, got {}", found(src, j)))
}

/// `^[A-Za-z_][\w-]*$`.
fn class_name(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty() && (b[0].is_ascii_alphabetic() || b[0] == b'_') && b.iter().all(|c| word_char(*c))
}

/// The end of the double-quoted string opening at `i`: after its closing
/// quote, or the end of its line.
pub(super) fn quoted_end(src: &str, i: usize) -> usize {
    let stop = line_end(src, i);
    let b = src.as_bytes();
    let mut j = i + 1;
    while j < stop {
        match b[j] {
            b'"' => return j + 1,
            b'\\' => j += 2,
            _ => j += 1,
        }
    }
    stop
}

/// Where the path at `i` ends when `@{` follows it right away (a fold).
fn fold_path_end(src: &str, i: usize) -> Option<usize> {
    let b = src.as_bytes();
    let mut j = i;
    while j < b.len() {
        match b[j] {
            b'"' => j = quoted_end(src, j),
            c if c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'.' | b'[' | b']') => j += 1,
            _ => break,
        }
    }
    (j > i && src[j..].starts_with("@{")).then_some(j)
}

/// The end of a name or path at `i`: the next blank or line break, outside
/// quoted keys when `path`.
fn token_end(src: &str, i: usize, path: bool) -> usize {
    let b = src.as_bytes();
    let mut j = i;
    while j < b.len() && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r') {
        j = if path && b[j] == b'"' { quoted_end(src, j) } else { j + 1 };
    }
    j.min(src.len())
}

/// `oneLine`: trimmed, runs of blanks as one space.
fn one_line(text: &str) -> String {
    let mut out = String::new();
    for word in text.split([' ', '\t']).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// A path a statement named.
#[derive(Debug, Clone)]
struct Named {
    path: String,
    text: String,
    at: usize,
    class: Option<String>,
    styles: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum View {
    Collapsed,
    Expanded,
}

/// The statements read so far.
#[derive(Debug, Default)]
pub(super) struct Statements {
    direction: Direction,
    acc_title: String,
    acc_descr: String,
    defs: Vec<(String, Vec<String>)>,
    named: Vec<Named>,
    folds: Vec<(Named, View)>,
}

impl Statements {
    /// Whether a YAML statement starts at `i` (`isYamlStatementStart`): a
    /// keyword with an operand, not a YAML key (`direction: LR`).
    pub(super) fn yaml_starts(src: &str, i: usize) -> bool {
        if fold_path_end(src, i).is_some() {
            return true;
        }
        let end = i + src[i..].bytes().take_while(|c| word_char(*c)).count();
        let word = &src[i..end];
        let next = src.as_bytes().get(skip_blanks(src, end)).copied();
        match word {
            "accTitle" => next == Some(b':'),
            "accDescr" => matches!(next, Some(b':' | b'{')),
            "direction" | "classDef" | "class" | "style" => {
                end == src.len()
                    || newline_at(src, end) > 0
                    || src[end..].starts_with("%%")
                    || (src.as_bytes().get(end).copied().is_some_and(blank) && !matches!(next, Some(b':' | b'#')))
            }
            _ => false,
        }
    }

    /// The statement at `i` (a line's first character), if one starts
    /// there: the offset after it. The caller checks the line's end.
    pub(super) fn statement(&mut self, src: &str, i: usize, diagram: &str) -> Parsed<Option<usize>> {
        if let Some(end) = fold_path_end(src, i) {
            return self.fold(src, i, end, diagram).map(Some);
        }
        let end = i + src[i..].bytes().take_while(|c| word_char(*c)).count();
        match &src[i..end] {
            "accTitle" | "accDescr" => self.accessibility(src, i, end).map(Some),
            "direction" => {
                let at = skip_blanks(src, end);
                let stop = at + src[at..].bytes().take_while(|c| word_char(*c)).count();
                self.direction = match &src[at..stop] {
                    "LR" => Direction::Lr,
                    "RL" => Direction::Rl,
                    "TB" | "TD" => Direction::Tb,
                    "BT" => Direction::Bt,
                    _ => {
                        return fail(
                            at,
                            format!("expected `TB`, `TD`, `BT`, `LR` or `RL` after `direction`, got {}", found(src, at)),
                        );
                    }
                };
                Ok(Some(stop))
            }
            "classDef" => {
                let at = self.operand(src, end, "a class name")?;
                let stop = token_end(src, at, false);
                let names: Vec<String> = src[at..stop].split(',').map(str::to_owned).collect();
                if let Some(bad) = names.iter().find(|n| !class_name(n)) {
                    return fail(
                        at,
                        format!("`{bad}` is not a class name; a class name is letters, digits, `_` and `-`, starting with a letter or `_`"),
                    );
                }
                let (styles, stop) = self.styles(src, stop)?;
                for name in names {
                    match self.defs.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, list)) => list.extend(styles.iter().cloned()),
                        None => self.defs.push((name, styles.clone())),
                    }
                }
                Ok(Some(stop))
            }
            keyword @ ("class" | "style") => {
                let at = self.operand(src, end, "a path")?;
                let stop = token_end(src, at, true);
                let paths = paths(src, at, stop)?;
                if keyword == "style" {
                    if paths.len() > 1 {
                        return fail(at, "`style` names one path; use `class` and a `classDef` for several");
                    }
                    let (styles, stop) = self.styles(src, stop)?;
                    self.named.extend(paths.into_iter().map(|mut n| {
                        n.styles = styles.clone();
                        n
                    }));
                    return Ok(Some(stop));
                }
                let name_at = self.operand(src, stop, "a class name")?;
                let name_end = token_end(src, name_at, false);
                let name = &src[name_at..name_end];
                if !class_name(name) {
                    return fail(
                        name_at,
                        format!("`{name}` is not a class name; a class name is letters, digits, `_` and `-`, starting with a letter or `_`"),
                    );
                }
                self.named.extend(paths.into_iter().map(|mut n| {
                    n.class = Some(name.to_owned());
                    n
                }));
                Ok(Some(name_end))
            }
            _ => Ok(None),
        }
    }

    /// The next operand of a statement after `i` on its line.
    fn operand(&self, src: &str, i: usize, what: &str) -> Parsed<usize> {
        let at = skip_blanks(src, i);
        if at >= src.len() || newline_at(src, at) > 0 || src[at..].starts_with("%%") {
            return fail(at, format!("expected {what}, got {}", found(src, at)));
        }
        Ok(at)
    }

    /// The styles after `i`, to a `%%` comment or the line's end, split at
    /// commas; and where they end.
    fn styles(&self, src: &str, i: usize) -> Parsed<(Vec<String>, usize)> {
        let at = self.operand(src, i, "the styles, such as `fill:#f96,stroke:#333`")?;
        let end = comment_or_line_end(src, at);
        let text = src[at..end].trim_end_matches([' ', '\t']);
        Ok((text.split(',').map(|s| s.trim().to_owned()).collect(), at + text.len()))
    }

    /// `path@{ view: collapsed | expanded }`.
    fn fold(&mut self, src: &str, i: usize, end: usize, diagram: &str) -> Parsed<usize> {
        let text = &src[i..end];
        let path = read_path(text).or_else(|(at, m)| fail(i + at, m))?;
        let stop = line_end(src, end);
        let close = src[end..stop].find('}').map_or(stop, |n| end + n + 1);
        let data = &src[end..close];
        let view = fold_view(data).map_or_else(
            || {
                fail(
                    end,
                    format!("`@{{ … }}` in a {diagram} diagram takes only `view: collapsed` or `view: expanded`, which fold or open a subtree"),
                )
            },
            Ok,
        )?;
        let named = Named {
            path,
            text: text.to_owned(),
            at: i,
            class: None,
            styles: vec![],
        };
        self.folds.push((named, view));
        Ok(close)
    }

    /// `accTitle: …`, `accDescr: …` or `accDescr { … }`.
    fn accessibility(&mut self, src: &str, i: usize, end: usize) -> Parsed<usize> {
        let title = &src[i..end] == "accTitle";
        let at = skip_blanks(src, end);
        match src.as_bytes().get(at) {
            Some(b':') => {
                let stop = comment_or_line_end(src, at + 1);
                let text = one_line(&src[at + 1..stop]);
                if title {
                    self.acc_title = text;
                } else {
                    self.acc_descr = text;
                }
                Ok(stop)
            }
            Some(b'{') if !title => {
                let Some(close) = src[at..].find('}').map(|n| at + n) else {
                    return fail(i, "the `accDescr {` has no closing `}`");
                };
                let lines: Vec<String> = src[at + 1..close].lines().map(one_line).filter(|l| !l.is_empty()).collect();
                self.acc_descr = lines.join("\n");
                Ok(close + 1)
            }
            _ => fail(
                at,
                format!(
                    "expected a value: a string, a number, an object, an array, `true`, `false` or `null`, got {}",
                    found(src, i)
                ),
            ),
        }
    }

    /// The model of `root`, the statements resolved against it: a path
    /// that names nothing warns and is left out.
    pub(super) fn model(self, root: Value, title: Option<String>, warnings: &mut Vec<Warned>) -> Model {
        let mut values: Vec<(&str, &Value)> = vec![];
        by_path(&root, &mut values);
        let find = |path: &str| values.iter().find(|(p, _)| *p == path).map(|(_, v)| *v);
        let unknown = |n: &Named, what: &str| -> Warned {
            (
                WarningKind::UnknownTarget,
                format!("No {what} has the path `{}`, so the statement leaves it out", n.text),
                n.at,
            )
        };
        let mut styled: Vec<Styled> = vec![];
        for n in &self.named {
            let Some(value) = find(&n.path) else {
                warnings.push(unknown(n, "value"));
                continue;
            };
            let at = match styled.iter().position(|s| s.ast == value.ast) {
                Some(at) => at,
                None => {
                    styled.push(Styled {
                        ast: value.ast.clone(),
                        ..Styled::default()
                    });
                    styled.len() - 1
                }
            };
            styled[at].classes.extend(n.class.clone());
            styled[at].styles.extend(n.styles.iter().cloned());
        }
        // The last statement for a value wins; the first statement's order is kept.
        let mut views: Vec<(String, View)> = vec![];
        for (n, view) in &self.folds {
            let value = find(&n.path);
            if *view == View::Collapsed && n.path == ROOT_PATH {
                warnings.push((
                    WarningKind::IgnoredStatement,
                    "The root cannot be folded: it has no row to show the fold, so the statement is ignored".into(),
                    n.at,
                ));
            } else if let Some(value) = value.filter(|v| v.collection()) {
                if !value.nested() {
                    warnings.push((
                        WarningKind::IgnoredStatement,
                        format!("The value at `{}` is empty: it has nothing to fold, so the statement is ignored", n.text),
                        n.at,
                    ));
                } else {
                    match views.iter_mut().find(|(a, _)| *a == value.ast) {
                        Some(entry) => entry.1 = *view,
                        None => views.push((value.ast.clone(), *view)),
                    }
                }
            } else {
                warnings.push(unknown(n, "object or array"));
            }
        }
        let pick = |want: View| views.iter().filter(|(_, v)| *v == want).map(|(a, _)| a.clone()).collect();
        Model {
            folded: pick(View::Collapsed),
            expanded: pick(View::Expanded),
            root: Some(root),
            title,
            direction: self.direction,
            class_defs: self.defs,
            styled,
            acc_title: self.acc_title,
            acc_descr: self.acc_descr,
        }
    }
}

/// The value of each path, the first of a path winning; a repeated key's
/// later values, and all under them, are named by no path.
fn by_path<'a>(value: &'a Value, out: &mut Vec<(&'a str, &'a Value)>) {
    if !out.iter().any(|(p, _)| *p == value.path) {
        out.push((&value.path, value));
    }
    match &value.kind {
        Kind::Object(members) => {
            let mut seen: Vec<&str> = vec![];
            for m in members {
                if seen.contains(&m.key.as_str()) {
                    continue;
                }
                seen.push(&m.key);
                by_path(&m.value, out);
            }
        }
        Kind::Array(items) => items.iter().for_each(|v| by_path(v, out)),
        _ => {}
    }
}

/// The paths of a `class` list `src[at..stop]`, split at commas outside
/// quoted keys.
fn paths(src: &str, at: usize, stop: usize) -> Parsed<Vec<Named>> {
    let token = &src[at..stop];
    let b = token.as_bytes();
    let mut out = vec![];
    let mut from = 0;
    while from <= token.len() {
        let mut quoted = false;
        let mut end = token.len();
        let mut j = from;
        while j < b.len() {
            match b[j] {
                b'\\' if quoted => j += 1,
                b'"' => quoted = !quoted,
                b',' if !quoted => {
                    end = j;
                    break;
                }
                _ => {}
            }
            j += 1;
        }
        let text = &token[from..end];
        let path = read_path(text).or_else(|(p, m)| fail(at + from + p, m))?;
        out.push(Named {
            path,
            text: text.to_owned(),
            at: at + from,
            class: None,
            styles: vec![],
        });
        from = end + 1;
    }
    Ok(out)
}

/// `foldView`: the view `data` (`@{ … }` as written) names when it is
/// closed and holds exactly `view: collapsed` or `view: expanded`.
fn fold_view(data: &str) -> Option<View> {
    let inner = data.strip_prefix('@')?;
    if !inner.ends_with('}') {
        return None;
    }
    let value = crate::parse::load_yaml(inner).ok()?;
    let map = value.as_object().filter(|m| m.len() == 1)?;
    match map.get("view")?.as_str()? {
        "collapsed" => Some(View::Collapsed),
        "expanded" => Some(View::Expanded),
        _ => None,
    }
}

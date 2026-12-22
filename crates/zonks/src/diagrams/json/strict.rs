//! The `json` diagram's parser (Mermaid 13 `diagram-json/src/parser/
//! parser.ts`, `lexer.ts`, `text.ts`): the header, statements on lines of
//! their own before and after the value, and one strict RFC 8259 value.
//! The first problem in the value fails the parse at its position.
use super::model::{Kind, Member, Model, ROOT_PATH, Value, index_path, key_path};
use super::statements::{Fail, Parsed, Statements, Warned, blank, expect_line_end, fail, found, newline_at, quoted_end, skip_blanks, word_char};
use crate::engine::WarningKind;

/// How deep objects and arrays may nest.
pub(super) const MAX_DEPTH: usize = 256;

const A_VALUE: &str = "a value: a string, a number, an object, an array, `true`, `false` or `null`";

/// Skips blank lines, blanks and `%%` comments outside the value; the
/// offset of the next content (or the end).
pub(super) fn skip_trivia(src: &str, mut i: usize) -> usize {
    loop {
        i = skip_blanks(src, i);
        if src[i..].starts_with("%%") {
            i = super::statements::line_end(src, i);
        }
        match newline_at(src, i) {
            0 => return i,
            n => i += n,
        }
    }
}

/// The diagram's header word (`json`, `yaml`, with `-beta`) at `i`: where
/// it ends, the rest of its line checked.
pub(super) fn header(src: &str, i: usize, name: &str) -> Parsed<usize> {
    let end = i + src[i..].bytes().take_while(|c| word_char(*c)).count();
    let word = &src[i..end];
    if word != name && word.strip_suffix("-beta") != Some(name) {
        return fail(i, format!("expected `{name}` or `{name}-beta`, got {}", found(src, i)));
    }
    let j = skip_blanks(src, end);
    if !(j >= src.len() || newline_at(src, j) > 0 || src[j..].starts_with("%%")) {
        return fail(
            j,
            format!(
                "the header stands alone on its line; start the document on the next line, not with {} here",
                found(src, j)
            ),
        );
    }
    Ok(end)
}

/// Parses a `json` diagram `src` (front matter and directives removed).
pub(super) fn parse(src: &str, title: Option<String>) -> Parsed<(Model, Vec<Warned>)> {
    let mut i = skip_trivia(src, 0);
    i = header(src, i, "json").map_err(prefix)?;
    let mut statements = Statements::default();
    let mut warnings = vec![];
    let mut root: Option<Value> = None;
    loop {
        i = skip_trivia(src, i);
        if i >= src.len() {
            let Some(root) = root else {
                return fail(i, format!("Invalid JSON: expected a JSON value, got {}", found(src, i)));
            };
            return Ok((statements.model(root, title, &mut warnings), warnings));
        }
        if let Some(end) = statements.statement(src, i, "JSON").map_err(prefix)? {
            expect_line_end(src, end, "the statement").map_err(prefix)?;
            i = end;
            continue;
        }
        if root.is_some() {
            return fail(
                i,
                format!(
                    "Invalid JSON: unexpected {} after the JSON value; a JSON diagram holds one JSON value after its header",
                    found(src, i)
                ),
            );
        }
        let mut reader = Reader {
            src,
            i,
            warnings: &mut warnings,
        };
        let value = reader.value(ROOT_PATH, ROOT_PATH, 0).map_err(prefix)?;
        i = reader.i;
        let j = skip_blanks(src, i);
        if !(j >= src.len() || newline_at(src, j) > 0 || src[j..].starts_with("%%")) {
            return fail(
                j,
                format!(
                    "Invalid JSON: unexpected {} after the JSON value; a JSON diagram holds one JSON value after its header",
                    found(src, j)
                ),
            );
        }
        root = Some(value);
    }
}

fn prefix(mut f: Fail) -> Fail {
    if !f.message.starts_with("Invalid") {
        f.message = format!("Invalid JSON: {}", f.message);
    }
    f
}

struct Reader<'a> {
    src: &'a str,
    i: usize,
    warnings: &'a mut Vec<Warned>,
}

impl Reader<'_> {
    /// Skips JSON white space (blanks and line breaks).
    fn space(&mut self) {
        while self.src.as_bytes().get(self.i).is_some_and(|c| blank(*c) || *c == b'\n' || *c == b'\r') {
            self.i += 1;
        }
    }

    fn expected<T>(&self, what: &str, hint: &str) -> Parsed<T> {
        fail(self.i, format!("expected {what}, got {}{hint}", self.got()))
    }

    /// How an error names the token at the cursor.
    fn got(&self) -> String {
        let b = self.src.as_bytes();
        match b.get(self.i) {
            None => "the end of the text".into(),
            Some(b'{' | b'}' | b'[' | b']' | b':' | b',') => format!("`{}`", b[self.i] as char),
            Some(b'"') => "a string".into(),
            Some(c) if c.is_ascii_digit() || *c == b'-' => "a number".into(),
            _ => found(self.src, self.i),
        }
    }

    fn value(&mut self, path: &str, ast: &str, depth: usize) -> Parsed<Value> {
        let at = self.i;
        let b = self.src.as_bytes();
        let kind = match b.get(at) {
            Some(b'{') => return self.object(path, ast, depth),
            Some(b'[') => return self.array(path, ast, depth),
            Some(b'"') => Kind::String {
                value: self.string()?,
                multiline: false,
            },
            Some(c) if c.is_ascii_digit() || *c == b'-' => {
                let len = self.src[at..]
                    .bytes()
                    .take_while(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E'))
                    .count();
                let text = &self.src[at..at + len];
                if !json_number(text) {
                    return fail(
                        at,
                        "this is not a JSON number; write it as `12`, `-0.5` or `1e3`, with no leading zero and digits on both sides of the point",
                    );
                }
                self.i += len;
                Kind::Number(text.to_owned())
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let len = self.src[at..].bytes().take_while(|c| word_char(*c)).count();
                let kind = match &self.src[at..at + len] {
                    "true" => Kind::Bool(true),
                    "false" => Kind::Bool(false),
                    "null" => Kind::Null,
                    _ => return self.expected(A_VALUE, ""),
                };
                self.i += len;
                kind
            }
            _ => return self.expected(A_VALUE, ""),
        };
        Ok(Value {
            path: path.to_owned(),
            ast: ast.to_owned(),
            at,
            kind,
        })
    }

    /// The string at the cursor, which it consumes.
    fn string(&mut self) -> Parsed<String> {
        let end = quoted_end(self.src, self.i);
        let image = &self.src[self.i..end];
        let text = read_string(image).or_else(|(at, m)| fail(self.i + at, m))?;
        self.i = end;
        Ok(text)
    }

    fn open(&mut self, depth: usize) -> Parsed<()> {
        if depth >= MAX_DEPTH {
            return Err(Fail {
                message: format!("the value is nested deeper than {MAX_DEPTH} levels"),
                at: self.i,
                limit: true,
            });
        }
        self.i += 1;
        self.space();
        Ok(())
    }

    fn object(&mut self, path: &str, ast: &str, depth: usize) -> Parsed<Value> {
        let at = self.i;
        self.open(depth)?;
        let mut members = vec![];
        let mut seen: Vec<(String, usize)> = vec![];
        if self.src.as_bytes().get(self.i) != Some(&b'}') {
            loop {
                if self.src.as_bytes().get(self.i) != Some(&b'"') {
                    let first = members.is_empty();
                    let hint = if self.src.as_bytes().get(self.i) == Some(&b'}') {
                        "; JSON allows no comma after the last entry"
                    } else {
                        ""
                    };
                    return self.expected(
                        if first {
                            "a key in double quotes or `}`"
                        } else {
                            "a key in double quotes"
                        },
                        hint,
                    );
                }
                let key_at = self.i;
                let key = self.string()?;
                self.space();
                if self.src.as_bytes().get(self.i) != Some(&b':') {
                    return self.expected("`:` after the key", "");
                }
                self.i += 1;
                self.space();
                let n = match seen.iter_mut().find(|(k, _)| *k == key) {
                    Some(entry) => {
                        entry.1 += 1;
                        entry.1
                    }
                    None => {
                        seen.push((key.clone(), 1));
                        1
                    }
                };
                if n > 1 {
                    self.warnings.push(duplicate(&key, key_at));
                }
                let id = key_path(ast, &key);
                let child_ast = if n == 1 { id } else { format!("{id}@{n}") };
                let value = self.value(&key_path(path, &key), &child_ast, depth + 1)?;
                members.push(Member { key, value });
                self.space();
                match self.src.as_bytes().get(self.i) {
                    Some(b',') => {
                        self.i += 1;
                        self.space();
                    }
                    Some(b'}') => break,
                    _ => return self.expected("`,` or `}`", ""),
                }
            }
        }
        self.i += 1;
        Ok(Value {
            path: path.to_owned(),
            ast: ast.to_owned(),
            at,
            kind: Kind::Object(members),
        })
    }

    fn array(&mut self, path: &str, ast: &str, depth: usize) -> Parsed<Value> {
        let at = self.i;
        self.open(depth)?;
        let mut items = vec![];
        if self.src.as_bytes().get(self.i) != Some(&b']') {
            loop {
                if self.src.as_bytes().get(self.i) == Some(&b']') {
                    return self.expected("a value", "; JSON allows no comma after the last entry");
                }
                let n = items.len();
                items.push(self.value(&index_path(path, n), &index_path(ast, n), depth + 1)?);
                self.space();
                match self.src.as_bytes().get(self.i) {
                    Some(b',') => {
                        self.i += 1;
                        self.space();
                    }
                    Some(b']') => break,
                    _ => return self.expected("`,` or `]`", ""),
                }
            }
        }
        self.i += 1;
        Ok(Value {
            path: path.to_owned(),
            ast: ast.to_owned(),
            at,
            kind: Kind::Array(items),
        })
    }
}

/// The warning for a repeated key at `at`.
pub(super) fn duplicate(key: &str, at: usize) -> Warned {
    (
        WarningKind::DuplicateKey,
        format!("The key \"{key}\" is used more than once; every row is drawn"),
        at,
    )
}

/// `-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?`, whole.
fn json_number(text: &str) -> bool {
    let b = text.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    let digits = |i: &mut usize| {
        let start = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i - start
    };
    let int_start = i;
    let n = digits(&mut i);
    if n == 0 || (n > 1 && b[int_start] == b'0') {
        return false;
    }
    if b.get(i) == Some(&b'.') {
        i += 1;
        if digits(&mut i) == 0 {
            return false;
        }
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return false;
        }
    }
    i == b.len()
}

/// The text of the string token `image` (quotes included), escapes
/// decoded, or the offset in `image` of its first problem and the message.
/// A lone surrogate escape is kept as its escape, as it is drawn.
pub(super) fn read_string(image: &str) -> Result<String, (usize, String)> {
    const CONTROL: &str = "a string cannot hold a tab or another control character as written; write it as an escape such as `\\t` or `\\u0009`";
    const BAD_ESCAPE: &str = "unknown escape; a `\\` is followed by one of `\"`, `\\`, `/`, `b`, `f`, `n`, `r`, `t` or `u` and four hex digits";
    let b = image.as_bytes();
    let hex4 = |at: usize| -> Option<u32> {
        let h = image.get(at..at + 4)?;
        if h.bytes().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(h, 16).ok()
        } else {
            None
        }
    };
    let mut out = String::new();
    let mut j = 1;
    while j < b.len() {
        let c = b[j];
        if c == b'"' && j == b.len() - 1 {
            return Ok(out);
        }
        if c < 0x20 {
            return Err((j, CONTROL.into()));
        }
        if c != b'\\' {
            let ch = image[j..].chars().next().expect("a character");
            out.push(ch);
            j += ch.len_utf8();
            continue;
        }
        let simple = match b.get(j + 1) {
            Some(b'"') => Some('"'),
            Some(b'\\') => Some('\\'),
            Some(b'/') => Some('/'),
            Some(b'b') => Some('\u{8}'),
            Some(b'f') => Some('\u{c}'),
            Some(b'n') => Some('\n'),
            Some(b'r') => Some('\r'),
            Some(b't') => Some('\t'),
            _ => None,
        };
        if let Some(ch) = simple {
            out.push(ch);
            j += 2;
            continue;
        }
        if b.get(j + 1) != Some(&b'u') {
            return Err((j, BAD_ESCAPE.into()));
        }
        let Some(unit) = hex4(j + 2) else {
            return Err((j, BAD_ESCAPE.into()));
        };
        j += 6;
        if (0xd800..0xdc00).contains(&unit)
            && image[j..].starts_with("\\u")
            && let Some(low) = hex4(j + 2).filter(|l| (0xdc00..0xe000).contains(l))
        {
            out.push(char::from_u32(0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00)).expect("a surrogate pair"));
            j += 6;
            continue;
        }
        match char::from_u32(unit) {
            Some(ch) => out.push(ch),
            None => out.push_str(&format!("\\u{unit:04x}")),
        }
    }
    Err((0, "this string has no closing `\"`".into()))
}

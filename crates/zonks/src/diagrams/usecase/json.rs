//! `parseOrderedJsonObject` for valid input: `JSON.parse`'s value with the
//! source order of each object's keys (`PropertyOrderCollector`). A
//! repeated key keeps its first position and its last value. Invalid JSON
//! is a parse error where the reader stopped (V8's messages are not
//! reproduced).

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

struct Reader<'a> {
    s: &'a [u8],
    text: &'a str,
    at: usize,
    depth: usize,
    /// Whether the value nested deeper than [`MAX_DEPTH`].
    too_deep: bool,
}

/// Nesting beyond this fails explicitly (V8 would parse deeper).
const MAX_DEPTH: usize = 256;

type Res<T> = Result<T, ()>;

impl Reader<'_> {
    fn space(&mut self) {
        while self.s.get(self.at).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Res<Json> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.too_deep = true;
            return Err(());
        }
        let v = self.value_inner();
        self.depth -= 1;
        v
    }

    fn value_inner(&mut self) -> Res<Json> {
        self.space();
        match self.s.get(self.at).ok_or(())? {
            b'{' => {
                self.at += 1;
                let mut entries: Vec<(String, Json)> = vec![];
                self.space();
                if self.s.get(self.at) == Some(&b'}') {
                    self.at += 1;
                    return Ok(Json::Object(entries));
                }
                loop {
                    self.space();
                    if self.s.get(self.at) != Some(&b'"') {
                        return Err(());
                    }
                    let key = self.string()?;
                    self.space();
                    if self.s.get(self.at) != Some(&b':') {
                        return Err(());
                    }
                    self.at += 1;
                    let value = self.value()?;
                    match entries.iter_mut().find(|(k, _)| *k == key) {
                        Some(entry) => entry.1 = value,
                        None => entries.push((key, value)),
                    }
                    self.space();
                    match self.s.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {
                            self.at += 1;
                            return Ok(Json::Object(entries));
                        }
                        _ => return Err(()),
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut items = vec![];
                self.space();
                if self.s.get(self.at) == Some(&b']') {
                    self.at += 1;
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    self.space();
                    match self.s.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b']') => {
                            self.at += 1;
                            return Ok(Json::Array(items));
                        }
                        _ => return Err(()),
                    }
                }
            }
            b'"' => Ok(Json::Str(self.string()?)),
            b't' => self.literal("true", Json::Bool(true)),
            b'f' => self.literal("false", Json::Bool(false)),
            b'n' => self.literal("null", Json::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(()),
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Res<Json> {
        if self.s[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(())
        }
    }

    fn number(&mut self) -> Res<Json> {
        let start = self.at;
        let digits = |r: &mut Self| {
            let from = r.at;
            while r.s.get(r.at).is_some_and(u8::is_ascii_digit) {
                r.at += 1;
            }
            r.at > from
        };
        if self.s.get(self.at) == Some(&b'-') {
            self.at += 1;
        }
        match self.s.get(self.at) {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => {
                digits(self);
            }
            _ => return Err(()),
        }
        if self.s.get(self.at) == Some(&b'.') {
            self.at += 1;
            if !digits(self) {
                return Err(());
            }
        }
        if matches!(self.s.get(self.at), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.s.get(self.at), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if !digits(self) {
                return Err(());
            }
        }
        self.text[start..self.at].parse().map(Json::Number).map_err(|_| ())
    }

    fn string(&mut self) -> Res<String> {
        self.at += 1;
        let mut units: Vec<u16> = vec![];
        loop {
            let c = self.text[self.at..].chars().next().ok_or(())?;
            self.at += c.len_utf8();
            match c {
                '"' => return String::from_utf16(&units).map_err(|_| ()),
                c if (c as u32) < 0x20 => return Err(()),
                '\\' => {
                    let e = *self.s.get(self.at).ok_or(())?;
                    self.at += 1;
                    let unit = match e {
                        b'"' => 0x22,
                        b'\\' => 0x5c,
                        b'/' => 0x2f,
                        b'b' => 0x08,
                        b'f' => 0x0c,
                        b'n' => 0x0a,
                        b'r' => 0x0d,
                        b't' => 0x09,
                        b'u' => {
                            let hex = self.text.get(self.at..self.at + 4).ok_or(())?;
                            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                                return Err(());
                            }
                            self.at += 4;
                            u16::from_str_radix(hex, 16).map_err(|_| ())?
                        }
                        _ => return Err(()),
                    };
                    units.push(unit);
                }
                c => {
                    let mut buf = [0u16; 2];
                    units.extend_from_slice(c.encode_utf16(&mut buf));
                }
            }
        }
    }
}

/// The object literal `text` at offset `base` of the parser input, or a
/// parse error for invalid JSON (including lone surrogates, which a Rust
/// string cannot hold) and a limit of the input for JSON nested deeper
/// than [`MAX_DEPTH`].
pub(crate) fn parse_object(text: &str, base: usize) -> Result<Json, super::Failure> {
    let mut r = Reader {
        s: text.as_bytes(),
        text,
        at: 0,
        depth: 0,
        too_deep: false,
    };
    let value = r.value();
    r.space();
    match value {
        Ok(v @ Json::Object(_)) if r.at == text.len() => Ok(v),
        _ if r.too_deep => Err(super::Failure::Limit(format!(
            "usecase JSON nested deeper than {MAX_DEPTH} levels is not implemented"
        ))),
        _ => Err(super::Failure::Error(crate::diagnostics::ParseFailure {
            offset: Some(base + r.at),
            ..format!("Invalid JSON at position {}", r.at).into()
        })),
    }
}

/// `displayJsonScalar(value)`.
fn display(value: &Json) -> String {
    match value {
        Json::Str(s) => s.clone(),
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) if n.is_infinite() => if *n > 0.0 { "Infinity" } else { "-Infinity" }.into(),
        Json::Number(n) => crate::svg::common::number(*n),
        _ => unreachable!("scalars only"),
    }
}

/// A row of `flattenJsonRows`: key, accessible key and value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub(crate) key: String,
    pub(crate) accessible_key: String,
    pub(crate) value: String,
}

/// `flattenJsonRows(value, propertyOrder)` (unsanitized).
pub(crate) fn rows(value: &Json) -> Vec<Row> {
    fn visit(current: &Json, path: &str, out: &mut Vec<Row>) {
        let mut push = |key: &str, value: String| {
            out.push(Row {
                key: key.to_owned(),
                accessible_key: path.to_owned(),
                value,
            })
        };
        match current {
            Json::Array(items) if items.is_empty() => push(path, "[]".into()),
            Json::Array(items) if items.iter().all(|i| !matches!(i, Json::Array(_) | Json::Object(_))) => {
                for (i, item) in items.iter().enumerate() {
                    push(if i == 0 { path } else { "" }, display(item));
                }
            }
            Json::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    visit(item, &format!("{path}[{i}]"), out);
                }
            }
            Json::Object(entries) if entries.is_empty() => push(path, "{}".into()),
            Json::Object(entries) => {
                for (key, value) in entries {
                    let child = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                    visit(value, &child, out);
                }
            }
            scalar => push(path, display(scalar)),
        }
    }
    let mut out = vec![];
    visit(value, "", &mut out);
    out
}

#[cfg(test)]
mod tests;

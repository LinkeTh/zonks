//! The quadrant chart grammar (`quadrant.jison`): its lexer rules in order
//! (the first rule matching at the position wins, keywords compare ASCII
//! letters without case) with the lexer states, and its statements.
//!
//! ```text
//! start: (eol | SPACE)* "quadrantChart" (statement eol)* $end
//! statement: SPACE* ( | "classDef" SPACE idString SPACE styles
//!          | ("x-axis" | "y-axis") text ("-->" text?)? | "quadrant-N" text
//!          | text (":::" class)? ": [" x "," y "]" styles?
//!          | "title" TEXT | "accTitle:" TEXT | "accDescr:" TEXT | "accDescr{" TEXT "}")
//! eol: NEWLINE | ";" | EOF
//! ```
use super::{Db, Text};
use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::{Lexer, Rule, Token, Tokens, line_len, spaces_len as js_spaces, word};
use crate::parse::lines::keyword;
use crate::parse::{failure_at, found, js_space, trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Newline,
    Semi,
    /// The `<<EOF>>` rule's token (`eol`).
    Eof,
    /// The lexer's end (`$end`).
    End,
    Title,
    TitleValue,
    AccTitle,
    AccTitleValue,
    AccDescr,
    AccDescrValue,
    AccDescrMultiline,
    XAxis,
    YAxis,
    Delimiter,
    Quadrant(usize),
    ClassDef,
    MdStr,
    Str,
    ClassName,
    PointStart,
    PointX,
    PointY,
    Header,
    Alpha,
    Unicode,
    Colon,
    Plus,
    Comma,
    Equals,
    Mult,
    Brkt,
    Underscore,
    Dot,
    Amp,
    Minus,
    Num,
    Space,
    Punctuation,
}

impl K {
    fn eol(self) -> bool {
        matches!(self, K::Newline | K::Semi | K::Eof)
    }

    /// `alphaNumToken`.
    fn alpha_num(self) -> bool {
        matches!(
            self,
            K::Punctuation | K::Amp | K::Num | K::Alpha | K::Comma | K::Plus | K::Equals | K::Mult | K::Dot | K::Brkt | K::Underscore | K::Unicode
        )
    }

    /// The first token of a `text`.
    fn text_start(self) -> bool {
        self.alpha_num() || matches!(self, K::Str | K::MdStr)
    }

    /// `textNoTagsToken`.
    fn text_more(self) -> bool {
        self.alpha_num() || matches!(self, K::Space | K::Minus)
    }

    /// `idStringToken` (of the produced tokens).
    fn id_string(self) -> bool {
        matches!(
            self,
            K::Alpha | K::Num | K::Minus | K::Comma | K::Colon | K::Amp | K::Brkt | K::Mult | K::Unicode
        )
    }

    /// `styleComponent` (of the produced tokens).
    fn style(self) -> bool {
        matches!(self, K::Alpha | K::Num | K::Colon | K::Space | K::Brkt | K::Minus)
    }
}

/// The exclusive lexer states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Title,
    AccTitle,
    AccDescr,
    AccDescrMultiline,
    MdString,
    String,
    ClassName,
    PointStart,
    PointX,
    PointY,
}

fn blanks(rest: &str) -> usize {
    rest.len() - rest.trim_start_matches(' ').len()
}

/// `" "*kw" "*`: the length.
fn padded(rest: &str, kw: &str) -> Option<usize> {
    let lead = blanks(rest);
    keyword(&rest[lead..], kw).then(|| lead + kw.len() + blanks(&rest[lead + kw.len()..]))
}

/// `" "*\-\-+\>" "*`: the length.
fn delimiter(rest: &str) -> Option<usize> {
    let lead = blanks(rest);
    let dashes = rest[lead..].len() - rest[lead..].trim_start_matches('-').len();
    let end = lead + dashes;
    (dashes >= 2 && rest[end..].starts_with('>')).then(|| end + 1 + blanks(&rest[end + 1..]))
}

/// `(1)|(0(.\d+)?)`: a coordinate's length.
fn coordinate(rest: &str) -> Option<usize> {
    if rest.starts_with('1') {
        return Some(1);
    }
    let after = rest.strip_prefix('0')?;
    // `.`: any character but a line terminator.
    let fraction = after
        .chars()
        .next()
        .filter(|c| !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
        .and_then(|c| {
            let digits = after[c.len_utf8()..]
                .find(|d: char| !d.is_ascii_digit())
                .unwrap_or(after.len() - c.len_utf8());
            (digits > 0).then_some(c.len_utf8() + digits)
        });
    Some(1 + fraction.unwrap_or(0))
}

/// `kw\s*` followed by `sep\s*`: the length.
fn spaced(rest: &str, kw: &str, sep: char) -> Option<usize> {
    if !keyword(rest, kw) {
        return None;
    }
    let at = kw.len() + js_spaces(&rest[kw.len()..]);
    rest[at..].starts_with(sep).then(|| at + 1 + js_spaces(&rest[at + 1..]))
}

type Lx<'a> = Lexer<'a, State>;

fn initial(lx: &mut Lx<'_>, rest: &str) -> Rule<K> {
    let Some(first) = rest.chars().next() else {
        return Some((0, Some(K::Eof)));
    };
    let after = &rest[first.len_utf8()..];
    if let Some(tail) = rest.strip_prefix("%%")
        && !tail.starts_with('{')
    {
        return Some((line_len(rest), None));
    }
    // `[^\}]%%[^\n]*`: one UTF-16 unit before the comment.
    if first != '}' && first.len_utf16() == 1 && after.starts_with("%%") {
        let start = first.len_utf8() + 2;
        return Some((start + line_len(&rest[start..]), None));
    }
    if matches!(first, '\n' | '\r') {
        let len = rest.len() - rest.trim_start_matches(['\n', '\r']).len();
        return Some((len, Some(K::Newline)));
    }
    if rest.starts_with("%%") {
        return Some((line_len(rest), None));
    }
    if word(rest, "title") {
        lx.begin(State::Title);
        return Some((5, Some(K::Title)));
    }
    if let Some(len) = spaced(rest, "accTitle", ':') {
        lx.begin(State::AccTitle);
        return Some((len, Some(K::AccTitle)));
    }
    if let Some(len) = spaced(rest, "accDescr", ':') {
        lx.begin(State::AccDescr);
        return Some((len, Some(K::AccDescr)));
    }
    if let Some(len) = spaced(rest, "accDescr", '{') {
        lx.begin(State::AccDescrMultiline);
        return Some((len, None));
    }
    for (kw, kind) in [("x-axis", K::XAxis), ("y-axis", K::YAxis)] {
        if let Some(len) = padded(rest, kw) {
            return Some((len, Some(kind)));
        }
    }
    if let Some(len) = delimiter(rest) {
        return Some((len, Some(K::Delimiter)));
    }
    for n in 1..=4 {
        if let Some(len) = padded(rest, &format!("quadrant-{n}")) {
            return Some((len, Some(K::Quadrant(n))));
        }
    }
    if word(rest, "classDef") {
        return Some((8, Some(K::ClassDef)));
    }
    if rest.starts_with("\"`") {
        lx.begin(State::MdString);
        return Some((2, None));
    }
    if first == '"' {
        lx.begin(State::String);
        return Some((1, None));
    }
    if rest.starts_with(":::") {
        lx.begin(State::ClassName);
        return Some((3, None));
    }
    // `\s*:\s*\[\s*`.
    let lead = js_spaces(rest);
    if let Some(tail) = rest[lead..].strip_prefix(':') {
        let gap = js_spaces(tail);
        if tail[gap..].starts_with('[') {
            let at = rest.len() - tail.len() + gap + 1;
            lx.begin(State::PointStart);
            return Some((at + js_spaces(&rest[at..]), Some(K::PointStart)));
        }
    }
    if let Some(len) = padded(rest, "quadrantChart") {
        return Some((len, Some(K::Header)));
    }
    let run = |f: fn(char) -> bool| rest.find(|c| !f(c)).unwrap_or(rest.len());
    if first.is_ascii_alphabetic() {
        return Some((run(|c| c.is_ascii_alphabetic()), Some(K::Alpha)));
    }
    if !first.is_ascii() {
        return Some((run(|c| !c.is_ascii()), Some(K::Unicode)));
    }
    if first.is_ascii_digit() {
        return Some((run(|c| c.is_ascii_digit()), Some(K::Num)));
    }
    let kind = match first {
        ':' => K::Colon,
        '+' => K::Plus,
        ',' => K::Comma,
        '=' => K::Equals,
        '*' => K::Mult,
        '#' => K::Brkt,
        '_' => K::Underscore,
        '.' => K::Dot,
        '&' => K::Amp,
        '-' => K::Minus,
        c if js_space(c) => K::Space,
        ';' => K::Semi,
        '!' | '$' | '%' | '\'' | '`' | '?' | '\\' | '/' => K::Punctuation,
        _ => return None,
    };
    Some((1, Some(kind)))
}

fn rules<'a>(lx: &mut Lx<'a>, rest: &'a str) -> Rule<K> {
    let Some(state) = lx.state() else {
        return initial(lx, rest);
    };
    match state {
        State::Title | State::AccTitle | State::AccDescr => {
            lx.pop();
            let kind = match state {
                State::Title => K::TitleValue,
                State::AccTitle => K::AccTitleValue,
                _ => K::AccDescrValue,
            };
            Some((line_len(rest), Some(kind)))
        }
        State::AccDescrMultiline => {
            if rest.starts_with('}') {
                lx.pop();
                return Some((1, None));
            }
            let len = rest.find('}').unwrap_or(rest.len());
            Some((len, Some(K::AccDescrMultiline)))
        }
        State::MdString => {
            let len = rest.find(['`', '"']).unwrap_or(rest.len());
            if len > 0 {
                return Some((len, Some(K::MdStr)));
            }
            rest.starts_with("`\"").then(|| {
                lx.pop();
                (2, None)
            })
        }
        State::String => {
            if rest.starts_with('"') {
                lx.pop();
                return Some((1, None));
            }
            Some((rest.find('"').unwrap_or(rest.len()), Some(K::Str)))
        }
        State::ClassName => {
            let len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
            (len > 0).then(|| {
                lx.pop();
                (len, Some(K::ClassName))
            })
        }
        State::PointStart => {
            if let Some(len) = coordinate(rest) {
                lx.begin(State::PointX);
                return Some((len, Some(K::PointX)));
            }
            // `\s*\]" "*`.
            let lead = js_spaces(rest);
            rest[lead..].starts_with(']').then(|| {
                lx.pop();
                (lead + 1 + blanks(&rest[lead + 1..]), None)
            })
        }
        State::PointX => {
            let lead = js_spaces(rest);
            rest[lead..].starts_with(',').then(|| {
                lx.pop();
                lx.begin(State::PointY);
                (lead + 1 + js_spaces(&rest[lead + 1..]), None)
            })
        }
        State::PointY => coordinate(rest).map(|len| {
            lx.pop();
            (len, Some(K::PointY))
        }),
    }
}

struct Parser<'a> {
    tokens: Tokens<'a, State, K>,
}

type Tok<'a> = Token<'a, K>;

/// How an error names a token.
fn describe(t: &Tok<'_>, input: &str) -> String {
    match t.kind {
        K::Eof | K::End => "the end of the input".into(),
        K::Str | K::MdStr => "a string".into(),
        _ => found(&input[t.at..]),
    }
}

impl<'a> Parser<'a> {
    fn peek(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.peek()
    }

    fn bump(&mut self) -> Result<Tok<'a>, ParseFailure> {
        self.tokens.bump()
    }

    fn error(&self, t: &Tok<'_>, what: &str) -> ParseFailure {
        // A string's position is its opening quote's.
        let quote = match t.kind {
            K::Str => 1,
            K::MdStr => 2,
            _ => 0,
        };
        failure_at(t.at - quote, format!("expected {what}, found {}", describe(t, self.tokens.text())))
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.error(&t, what)) }
    }

    /// `text`: the concatenated token texts.
    fn text(&mut self) -> Result<Text, ParseFailure> {
        let t = self.bump()?;
        if !t.kind.text_start() {
            return Err(self.error(&t, "a text"));
        }
        let mut out = t.text.to_owned();
        while self.peek()?.kind.text_more() {
            out.push_str(self.bump()?.text);
        }
        Ok(Text {
            text: out,
            markdown: t.kind == K::MdStr,
        })
    }

    /// `stylesOpt`: the trimmed styles.
    fn styles(&mut self) -> Result<Vec<String>, ParseFailure> {
        let mut styles = vec![];
        loop {
            let t = self.bump()?;
            if !t.kind.style() {
                return Err(self.error(&t, "a style"));
            }
            let mut style = t.text.to_owned();
            while self.peek()?.kind.style() {
                style.push_str(self.bump()?.text);
            }
            styles.push(trim(&style).to_owned());
            if self.peek()?.kind != K::Comma {
                return Ok(styles);
            }
            self.bump()?;
        }
    }

    fn statement(&mut self, db: &mut Db) -> Result<(), ParseFailure> {
        while self.peek()?.kind == K::Space {
            self.bump()?;
        }
        let t = self.peek()?;
        let db_error = |m: String| failure_at(t.at, m);
        match t.kind {
            k if k.eol() => {}
            K::ClassDef => {
                self.bump()?;
                self.expect(K::Space, "a space")?;
                let first = self.bump()?;
                if !first.kind.id_string() {
                    return Err(self.error(&first, "a class name"));
                }
                let mut name = first.text.to_owned();
                while self.peek()?.kind.id_string() {
                    name.push_str(self.bump()?.text);
                }
                self.expect(K::Space, "a space")?;
                let styles = self.styles()?;
                db.add_class(&name, &styles).map_err(db_error)?;
            }
            K::XAxis | K::YAxis => {
                self.bump()?;
                let first = self.text()?;
                let mut second = None;
                let mut arrow = false;
                if self.peek()?.kind == K::Delimiter {
                    self.bump()?;
                    arrow = true;
                    if self.peek()?.kind.text_start() {
                        second = Some(self.text()?);
                    }
                }
                let mut first = db.text(&first).map_err(db_error)?;
                if arrow && second.is_none() {
                    first = first.suffixed(" ⟶");
                }
                let second = second.map(|s| db.text(&s)).transpose().map_err(db_error)?;
                if t.kind == K::XAxis {
                    db.x_left = first;
                    if let Some(s) = second {
                        db.x_right = s;
                    }
                } else {
                    db.y_bottom = first;
                    if let Some(s) = second {
                        db.y_top = s;
                    }
                }
            }
            K::Quadrant(n) => {
                self.bump()?;
                let text = self.text()?;
                db.quadrants[n - 1] = db.text(&text).map_err(db_error)?;
            }
            K::Title => {
                self.bump()?;
                let v = self.expect(K::TitleValue, "a title")?;
                db.set_diagram_title(trim(v.text)).map_err(db_error)?;
            }
            K::AccTitle => {
                self.bump()?;
                let v = self.expect(K::AccTitleValue, "an accessible title")?;
                db.set_acc_title(trim(v.text)).map_err(db_error)?;
            }
            K::AccDescr => {
                self.bump()?;
                let v = self.expect(K::AccDescrValue, "an accessible description")?;
                db.set_acc_description(trim(v.text)).map_err(db_error)?;
            }
            K::AccDescrMultiline => {
                self.bump()?;
                db.set_acc_description(trim(t.text)).map_err(db_error)?;
            }
            k if k.text_start() => {
                let text = self.text()?;
                let class = if self.peek()?.kind == K::ClassName { self.bump()?.text } else { "" };
                self.expect(K::PointStart, "`: [`")?;
                let x = self.expect(K::PointX, "an x coordinate (`0`..`1`)")?;
                let y = self.expect(K::PointY, "a y coordinate (`0`..`1`)")?;
                let styles = if self.peek()?.kind.style() { self.styles()? } else { vec![] };
                db.add_point(&text, class, x.text, y.text, &styles).map_err(db_error)?;
            }
            _ => return Err(self.error(&t, "a statement")),
        }
        Ok(())
    }
}

/// Parses the parser input into `db`.
pub(super) fn parse(input: &str, db: &mut Db) -> Result<(), ParseFailure> {
    let mut p = Parser {
        tokens: Tokens::new(input, rules, K::End, "quadrant chart"),
    };
    loop {
        let t = p.bump()?;
        match t.kind {
            K::Header => break,
            k if k.eol() || k == K::Space => {}
            _ => return Err(p.error(&t, "`quadrantChart`")),
        }
    }
    loop {
        if p.peek()?.kind == K::End {
            return Ok(());
        }
        p.statement(db)?;
        let t = p.bump()?;
        if !t.kind.eol() {
            return Err(p.error(&t, "a line break or `;`"));
        }
    }
}

#[cfg(test)]
mod tests;

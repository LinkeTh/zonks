//! The stylesheet writer: flat rules confined to the SVG (`#id` before every
//! selector), with `${name}` placeholders filled from theme variables. The
//! output is minified the way Mermaid's stylis pass writes it: whitespace
//! only where it separates tokens, empty declarations and rules dropped.
use super::Options;
use crate::cache::{TextMemo, per_text};
use crate::theme::vars::Res;
use std::sync::{Arc, LazyLock};

pub(crate) struct Sheet {
    namespace: String,
    out: String,
}

impl Sheet {
    /// A sheet confined to `namespace` (the SVG's `#id`).
    pub(crate) fn new(namespace: &str) -> Self {
        Self {
            namespace: namespace.to_owned(),
            out: String::new(),
        }
    }

    /// Template lines (one rule or at-rule per line), `${name}` filled from
    /// `locals`, then from the theme variables.
    pub(crate) fn template(&mut self, text: &'static str, o: &Options, locals: &[(&str, &str)]) -> Res<()> {
        self.template_with(text, &|name| match locals.iter().find(|(k, _)| *k == name) {
            Some((_, v)) => (*v).to_owned(),
            None => o.text(crate::theme::vars::Key::name(name)),
        })
    }

    /// Template lines with `${name}` filled by `lookup`. The template is
    /// trusted and gives the structure (rules, at-rules, declarations); a
    /// filled value must be a single value that keeps it.
    ///
    /// Each template is analysed once per process ([`plans`]): a rule line
    /// whose filled values are all [`inert`] is written from its plan,
    /// which gives the bytes the general path (filling, then [`Self::line`])
    /// gives; any other line takes the general path.
    pub(crate) fn template_with(&mut self, text: &'static str, lookup: &dyn Fn(&str) -> String) -> Res<()> {
        let plans = plans(text);
        // Each name's value and whether a slot of each kind takes it, once
        // per call (`lookup` is a pure function of the name).
        let mut filled: Vec<Filled> = Vec::new();
        let mut line_values: Vec<usize> = Vec::new();
        for (line, plan) in text.lines().map(str::trim).filter(|l| !l.is_empty()).zip(plans.iter()) {
            if let Plan::Rule(rule) = plan {
                line_values.clear();
                let mut takes = true;
                for slot in &rule.slots {
                    let at = match filled.iter().position(|f| f.name == slot.name) {
                        Some(at) => at,
                        None => {
                            filled.push(Filled {
                                name: slot.name,
                                value: lookup(slot.name),
                                takes: [None; 8],
                            });
                            filled.len() - 1
                        }
                    };
                    let f = &mut filled[at];
                    takes &= *f.takes[slot.kind()].get_or_insert_with(|| slot.takes(&f.value));
                    line_values.push(at);
                }
                if takes {
                    let values: Vec<&str> = line_values.iter().map(|&at| filled[at].value.as_str()).collect();
                    self.write_planned(rule, &values);
                    continue;
                }
            }
            let filled = fill(line, lookup)?;
            if line.starts_with('@') {
                self.out.push_str(&filled);
            } else {
                self.line(&filled)?;
            }
        }
        Ok(())
    }

    /// [`Self::template_with`] without plans: every line filled and written
    /// by the general path.
    #[cfg(test)]
    pub(crate) fn template_general(&mut self, text: &str, lookup: &dyn Fn(&str) -> String) -> Res<()> {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let filled = fill(line, lookup)?;
            if line.starts_with('@') {
                self.out.push_str(&filled);
            } else {
                self.line(&filled)?;
            }
        }
        Ok(())
    }

    /// A planned rule with its placeholders' `values`.
    fn write_planned(&mut self, rule: &RulePlan, values: &[&str]) {
        if rule.selectors.is_empty() || rule.declarations.is_empty() {
            return;
        }
        for (i, s) in rule.selectors.iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            self.out.push_str(&self.namespace);
            self.out.push(' ');
            self.write_pieces(s, values);
        }
        self.out.push('{');
        self.write_pieces(&rule.declarations, values);
        self.out.push('}');
    }

    fn write_pieces(&mut self, pieces: &[Piece], values: &[&str]) {
        for piece in pieces {
            match piece {
                Piece::Text(text) => self.out.push_str(text),
                Piece::Value(slot) => self.out.push_str(values[*slot]),
            }
        }
    }

    /// One rule (`selectors{declarations}`) or an at-rule kept as written.
    pub(crate) fn line(&mut self, line: &str) -> Res<()> {
        if line.starts_with('@') {
            self.out.push_str(line);
            return Ok(());
        }
        let (selectors, body) = line
            .split_once('{')
            .and_then(|(s, b)| Some((s, b.strip_suffix('}')?)))
            .ok_or_else(|| format!("invalid stylesheet rule {line:?}"))?;
        self.rule(selectors, body)
    }

    /// A rule: every selector of the list confined to the SVG (`&` is the SVG
    /// itself); declarations minified, empty ones (and an empty rule) dropped.
    /// A rule on the SVG itself only sets its font and text colour, so it
    /// cannot place or size the SVG over the host page.
    ///
    /// [`plan`] and [`inert`] mirror this rule writing and [`minify_into`]:
    /// a change here needs the same change there.
    pub(crate) fn rule(&mut self, selectors: &str, body: &str) -> Res<()> {
        check_value(selectors)?;
        check_value(body)?;
        let mut declarations = String::new();
        let mut scratch = String::new();
        for part in split_top(body, b';') {
            push_declaration(part, &mut scratch, &mut declarations);
        }
        if declarations.is_empty() {
            return Ok(());
        }
        let selectors = minify(selectors);
        let selectors: Vec<&str> = split_top(&selectors, b',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if selectors.contains(&"&") {
            for part in split_top(body, b';') {
                let mut d = String::new();
                if !push_declaration(part, &mut scratch, &mut d) {
                    continue;
                }
                let property = d.split(':').next().unwrap_or_default();
                if !["font-family", "font-size", "fill"].contains(&property) {
                    return Err(format!("unsupported declaration {d:?} on the SVG itself"));
                }
            }
        }
        if selectors.is_empty() {
            return Ok(());
        }
        for (i, s) in selectors.into_iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            self.out.push_str(&self.namespace);
            if s != "&" {
                self.out.push(' ');
                self.out.push_str(s);
            }
        }
        self.out.push('{');
        self.out.push_str(&declarations);
        self.out.push('}');
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn finish(self) -> String {
        self.out
    }
}

/// The analysis of one template line ([`Sheet::template_with`]).
enum Plan {
    /// Filled, then written by the general path.
    General,
    Rule(RulePlan),
}

/// A rule line: what [`Sheet::rule`] writes for it, values left open.
struct RulePlan {
    /// The placeholders in fill order.
    slots: Vec<Slot>,
    /// The selectors as `rule` writes them after the namespace and a space
    /// (none is `&`).
    selectors: Vec<Vec<Piece>>,
    /// The declarations `rule` keeps, placeholders open; empty when it
    /// keeps none.
    declarations: Vec<Piece>,
}

/// A placeholder and where it stands in the template (what
/// [`check_substitution`] is told).
struct Slot {
    name: &'static str,
    quoted: bool,
    ends_declaration: bool,
    /// In the selectors, where a value also must not split the list or
    /// make a selector the SVG itself.
    in_selectors: bool,
}

/// A name's filled value in one [`Sheet::template_with`] call, with
/// whether a slot of each [`Slot::kind`] takes it.
struct Filled {
    name: &'static str,
    value: String,
    takes: [Option<bool>; 8],
}

impl Slot {
    /// What [`Self::takes`] depends on besides the value.
    fn kind(&self) -> usize {
        usize::from(self.quoted) | usize::from(self.ends_declaration) << 1 | usize::from(self.in_selectors) << 2
    }

    /// Whether the plan holds with `value` here: it is [`inert`], the
    /// general path's check accepts it as it is and, in the selectors, it
    /// holds no `,` or `&` and has no white space at its ends (`rule` trims
    /// selectors of Unicode white space).
    fn takes(&self, value: &str) -> bool {
        // For an inert value `check_substitution` can only refuse a
        // resource reference, which needs a `(`.
        inert(value)
            && !(self.in_selectors && (value.contains([',', '&']) || value.starts_with(char::is_whitespace) || value.ends_with(char::is_whitespace)))
            && (!value.contains('(') || check_substitution(value, self.quoted, self.ends_declaration).is_ok_and(|v| v.len() == value.len()))
    }
}

enum Piece {
    Text(Box<str>),
    /// The value of the slot with this index.
    Value(usize),
}

/// The plans of a template's lines, computed once per process. Templates
/// are `'static` text, so the text's address identifies it.
fn plans(text: &'static str) -> Arc<[Plan]> {
    static PLANS: TextMemo<Arc<[Plan]>> = LazyLock::new(Default::default);
    per_text(&PLANS, text, |text| {
        text.lines().map(str::trim).filter(|l| !l.is_empty()).map(plan).collect()
    })
}

/// Whether the single line `text` is written from its plan with `lookup`.
#[cfg(test)]
pub(crate) fn takes_plan(text: &'static str, lookup: &dyn Fn(&str) -> String) -> bool {
    matches!(&plans(text)[..], [Plan::Rule(rule)] if rule.slots.iter().all(|slot| slot.takes(&lookup(slot.name))))
}

/// The first private-use character: slot `i`'s stand-in in a planned line
/// is `SENTINEL + i`. A stand-in is one ordinary (token class 0, non-white)
/// character to the minifier, as an [`inert`] value is a run of them.
const SENTINEL: u32 = 0xE000;
const MAX_SLOTS: usize = 0x1000;

fn sentinel(slot: usize) -> char {
    char::from_u32(SENTINEL + slot as u32).expect("a private-use character")
}

fn sentinel_slot(c: char) -> Option<usize> {
    let code = u32::from(c);
    (SENTINEL..SENTINEL + MAX_SLOTS as u32)
        .contains(&code)
        .then(|| (code - SENTINEL) as usize)
}

/// A template line's plan: [`Plan::Rule`] for a rule whose selectors are
/// not the SVG itself and which the general path accepts with stand-ins
/// for its values.
fn plan(line: &'static str) -> Plan {
    if line.starts_with('@') || line.chars().any(|c| sentinel_slot(c).is_some()) {
        return Plan::General;
    }
    // The line with stand-ins, as `fill` walks it.
    let mut slots = vec![];
    let mut standing = String::with_capacity(line.len());
    let mut rest = line;
    let mut quote = None;
    while let Some(start) = rest.find("${") {
        quote = quote_after(quote, &rest[..start]);
        standing.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            return Plan::General;
        };
        let name = &rest[start + 2..start + end];
        rest = &rest[start + end + 1..];
        if slots.len() == MAX_SLOTS {
            return Plan::General;
        }
        standing.push(sentinel(slots.len()));
        slots.push(Slot {
            name,
            quoted: quote.is_some(),
            ends_declaration: rest.trim_start().starts_with([';', '}']),
            in_selectors: !standing.contains('{'),
        });
    }
    standing.push_str(rest);
    let Some((selectors, body)) = standing.split_once('{').and_then(|(s, b)| Some((s, b.strip_suffix('}')?))) else {
        return Plan::General;
    };
    if check_value(selectors).is_err() || check_value(body).is_err() {
        return Plan::General;
    }
    let mut kept = String::new();
    let mut scratch = String::new();
    for part in split_top(body, b';') {
        push_declaration(part, &mut scratch, &mut kept);
    }
    let minified = minify(selectors);
    let selectors: Vec<&str> = split_top(&minified, b',').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>();
    if selectors.contains(&"&") {
        return Plan::General;
    }
    Plan::Rule(RulePlan {
        slots,
        selectors: selectors.into_iter().map(pieces).collect(),
        declarations: pieces(&kept),
    })
}

/// Planned text split at its stand-ins.
fn pieces(planned: &str) -> Vec<Piece> {
    let mut pieces = vec![];
    let mut text = String::new();
    for c in planned.chars() {
        match sentinel_slot(c) {
            Some(slot) => {
                if !text.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut text).into()));
                }
                pieces.push(Piece::Value(slot));
            }
            None => text.push(c),
        }
    }
    if !text.is_empty() {
        pieces.push(Piece::Text(text.into()));
    }
    pieces
}

/// A value that, filled into a planned line, leaves its rule's structure
/// and minification as its stand-in leaves them, so the rule is the plan
/// with the value in the stand-in's place: not empty; no control
/// characters, braces, brackets, quotes, escapes, `;` or `:` (no
/// declaration or property boundary, no group the template's groups could
/// end in); balanced parentheses and no comment, also not across its ends;
/// not starting with white space or a stylis delimiter and not ending with
/// one or a `:`; and already minified (so it reads the same inside and
/// outside a group the minifier copies as written).
fn inert(value: &str) -> bool {
    let bytes = value.as_bytes();
    let (Some(&first), Some(&last)) = (bytes.first(), bytes.last()) else {
        return false;
    };
    !bytes
        .iter()
        .any(|&c| c < 0x20 || c == 0x7F || matches!(c, b'\\' | b'{' | b'}' | b'[' | b']' | b'"' | b'\'' | b';' | b':'))
        && token(Some(first)) <= 3
        && token(Some(last)) <= 2
        && first != b'*'
        && last != b'/'
        && !value.contains("/*")
        && check_value(value).is_ok()
        && minify(value) == value
}

/// `${name}` placeholders replaced by `lookup`, each value checked in its
/// place in the template ([`check_substitution`]). The quote state is
/// tracked over the template text only, so a value cannot open or close one.
fn fill(line: &str, lookup: &dyn Fn(&str) -> String) -> Res<String> {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    let mut quote = None;
    while let Some(start) = rest.find("${") {
        quote = quote_after(quote, &rest[..start]);
        out.push_str(&rest[..start]);
        let end = rest[start..].find('}').ok_or_else(|| format!("unterminated placeholder in {line:?}"))?;
        let name = &rest[start + 2..start + end];
        rest = &rest[start + end + 1..];
        let value = lookup(name);
        let ends_declaration = rest.trim_start().starts_with([';', '}']);
        out.push_str(check_substitution(&value, quote.is_some(), ends_declaration)?);
    }
    out.push_str(rest);
    Ok(out)
}

/// The open quote after `text`, starting with `quote` open.
fn quote_after(mut quote: Option<char>, text: &str) -> Option<char> {
    for c in text.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            _ => {}
        }
    }
    quote
}

/// A value filled into a template. In a quoted template string: string text
/// without quotes, escapes, braces or line breaks. Elsewhere one property
/// value: structurally sound ([`check_value`]), no top-level `;` (a trailing
/// one, as the neo theme's `dropShadow` has, is dropped where the template
/// ends the declaration anyway), and no resource references (`url()` only to
/// a fragment of this document).
pub(crate) fn check_substitution(value: &str, quoted: bool, ends_declaration: bool) -> Res<&str> {
    let bad = || Err(format!("unsupported stylesheet value {value:?}"));
    if quoted {
        if value.contains(['"', '\'', '\\', '{', '}', '\n', '\r', '\x0C']) {
            return bad();
        }
        return Ok(value);
    }
    check_value(value)?;
    let value = match value.trim_end().strip_suffix(';') {
        Some(head) if ends_declaration => head,
        _ => value,
    };
    if top_positions(value, b';').next().is_some() {
        return bad();
    }
    let lower = value.to_ascii_lowercase();
    let external = lower
        .match_indices("url(")
        .any(|(at, _)| !lower[at + 4..].trim_start_matches(CSS_WHITESPACE).starts_with('#'));
    let fetching = ["src(", "image(", "image-set(", "cross-fade(", "element("]
        .iter()
        .any(|f| lower.contains(f));
    if external || fetching {
        return bad();
    }
    Ok(value)
}

/// CSS whitespace (CR and FF before input preprocessing).
const CSS_WHITESPACE: [char; 5] = [' ', '\t', '\n', '\r', '\x0C'];

/// A value placed into a rule: it must not change the rule's structure. No
/// braces, escapes or comments, balanced brackets, and quoted strings that
/// end on their line: an unescaped line break ends a CSS string as a bad
/// string, and a later quote could then swallow the rules after it.
pub(crate) fn check_value(value: &str) -> Res<()> {
    let bad = || Err(format!("unsupported stylesheet value {value:?}"));
    // Every byte that matters is ASCII: UTF-8 continuation and lead bytes
    // never equal one, so the byte scan is the character scan.
    let bytes = value.as_bytes();
    let mut stack = vec![];
    let mut quote = None;
    for (i, &c) in bytes.iter().enumerate() {
        if matches!(c, b'{' | b'}' | b'\\') || (c == b'/' && bytes.get(i + 1) == Some(&b'*')) {
            return bad();
        }
        match (quote, c) {
            (Some(_), b'\n' | b'\r' | b'\x0C') => return bad(),
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(c),
            (None, b'(') => stack.push(b')'),
            (None, b'[') => stack.push(b']'),
            (None, b')' | b']') if stack.pop() != Some(c) => return bad(),
            _ => {}
        }
    }
    if quote.is_some() || !stack.is_empty() {
        return bad();
    }
    Ok(())
}

/// Appends the minified declaration `text` with its `;` to `out` (`scratch`
/// is a reused buffer); `false` when it has no property or no value.
fn push_declaration(text: &str, scratch: &mut String, out: &mut String) -> bool {
    scratch.clear();
    minify_into(text, scratch);
    let Some(colon) = top_positions(scratch, b':').last() else {
        return false;
    };
    // No space between the property and its colon.
    let colon = match scratch[..colon].strip_suffix(' ') {
        Some(property) => {
            scratch.remove(property.len());
            colon - 1
        }
        None => colon,
    };
    if colon + 1 < scratch.len() && colon > 0 {
        out.push_str(scratch);
        out.push(';');
        true
    } else {
        false
    }
}

/// stylis' token classes (`Tokenizer.js` `token`); `None` is the end. A
/// non-ASCII byte (part of a non-ASCII character) is an ordinary character.
fn token(c: Option<u8>) -> u8 {
    match c {
        None | Some(b'\t' | b'\n' | b'\r' | b' ') => 5,
        Some(b'!' | b'+' | b',' | b'/' | b'>' | b'@' | b'~' | b';' | b'{' | b'}') => 4,
        Some(b':') => 3,
        Some(b'"' | b'\'' | b'(' | b'[') => 2,
        Some(b')' | b']') => 1,
        _ => 0,
    }
}

/// stylis' whitespace handling: a run of whitespace becomes one space unless
/// the token before or after delimits anyway; bracketed and quoted groups
/// are kept as written.
pub(crate) fn minify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    minify_into(text, &mut out);
    out
}

/// [`minify`] appending to `out` ([`inert`] relies on its token
/// decisions). It works on bytes: every delimiter is
/// ASCII and the text is cut only before or after one, so the copied runs
/// stay whole characters.
fn minify_into(text: &str, out: &mut String) {
    let bytes = text.as_bytes();
    // Text starts after a `;`, `{` or `}`.
    let mut previous = Some(b';');
    // The start of the run copied as written.
    let mut copied = 0;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b'(' | b'[' | b'"' | b'\'' => i = group_end(bytes, i),
            b'\t' | b'\n' | b'\r' | b' ' => {
                out.push_str(&text[copied..i]);
                while i < bytes.len() && bytes[i] <= 32 && bytes[i] != 0 {
                    i += 1;
                }
                if token(previous) <= 2 && token(bytes.get(i).copied()) <= 3 {
                    out.push(' ');
                }
                copied = i;
            }
            _ => i += 1,
        }
        previous = Some(c);
    }
    out.push_str(&text[copied..]);
}

/// The end (exclusive) of the bracketed or quoted group opening at `start`.
fn group_end(bytes: &[u8], start: usize) -> usize {
    let close = match bytes[start] {
        b'(' => b')',
        b'[' => b']',
        q => q,
    };
    let mut i = start + 1;
    while i < bytes.len() {
        let c = bytes[i];
        if c == close {
            return i + 1;
        }
        match c {
            b'"' | b'\'' if close != b'"' && close != b'\'' => i = group_end(bytes, i) - 1,
            b'(' if close == b')' => i = group_end(bytes, i) - 1,
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

/// Byte offsets of `separator` (ASCII) outside brackets and quotes.
fn top_positions(text: &str, separator: u8) -> impl Iterator<Item = usize> + '_ {
    let bytes = text.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < bytes.len() {
            match bytes[i] {
                b'(' | b'[' | b'"' | b'\'' => {
                    i = group_end(bytes, i);
                    continue;
                }
                c if c == separator => {
                    i += 1;
                    return Some(i - 1);
                }
                _ => {}
            }
            i += 1;
        }
        None
    })
}

/// `text` split at `separator` (ASCII) outside brackets and quotes.
fn split_top(text: &str, separator: u8) -> impl Iterator<Item = &str> + '_ {
    let mut positions = top_positions(text, separator);
    let mut from = Some(0);
    std::iter::from_fn(move || {
        let start = from?;
        match positions.next() {
            Some(at) => {
                from = Some(at + 1);
                Some(&text[start..at])
            }
            None => {
                from = None;
                Some(&text[start..])
            }
        }
    })
}

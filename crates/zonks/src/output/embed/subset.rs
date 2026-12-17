//! Subsetting embedded faces to the characters the SVG draws with them
//! (skera, the fontations port of HarfBuzz's subsetter).
//!
//! A face keeps the glyphs of its characters and everything its default
//! layout features reach from them (ligatures, contextual forms, marks), so
//! a viewer shapes the text as the measurement did. CSS that changes the
//! drawn characters or the features in the viewer widens what is kept
//! ([`Widening`]); where those characters cannot be determined, and for
//! faces that cannot be subset ([`unsubsettable`]), the face is embedded
//! whole.
use anyhow::{Result, anyhow};
use read_fonts::collections::IntSet;
use read_fonts::types::{NameId, Tag};
use read_fonts::{FontRef, TableProvider};
use roxmltree::Document;
use std::collections::BTreeSet;

use super::css;

/// What the document's CSS adds to the characters and features of the
/// shadowed lists' faces.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Widening {
    /// `text-transform` or small caps: the case variants of the drawn
    /// characters.
    pub(super) case: bool,
    /// `font-variant` or `font-feature-settings`: every layout feature.
    pub(super) features: bool,
    /// Characters generated content (`content`, `text-overflow`, `hyphens`)
    /// draws.
    pub(super) chars: BTreeSet<char>,
    /// Why the characters cannot be determined (the declaration); the
    /// faces are embedded whole.
    pub(super) whole: Option<String>,
}

impl Widening {
    /// The widening the declarations of `doc` call for: its stylesheets
    /// (every rule, whichever elements it matches), `style` attributes and
    /// `font-variant` presentation attributes.
    pub(super) fn of(doc: &Document) -> Self {
        let mut widening = Self::default();
        for node in doc.descendants().filter(|n| n.is_element()) {
            if node.tag_name().name() == "style" {
                let text: String = node.children().filter_map(|c| c.text()).collect();
                for declaration in css::all_declarations(&text) {
                    widening.add(&declaration.name, &declaration.value);
                }
            }
            for attribute in node.attributes().filter(|a| a.namespace().is_none()) {
                match attribute.name() {
                    "style" => {
                        for declaration in css::declarations(attribute.value()) {
                            widening.add(&declaration.name, &declaration.value);
                        }
                    }
                    "font-variant" => widening.add("font-variant", attribute.value()),
                    _ => {}
                }
            }
        }
        widening
    }

    fn add(&mut self, name: &str, value: &str) {
        let value = value.trim();
        let lower = value.to_ascii_lowercase();
        let defaulted = matches!(
            lower.as_str(),
            "" | "none" | "normal" | "initial" | "inherit" | "unset" | "revert" | "revert-layer"
        );
        let name = name.strip_prefix("-webkit-").or_else(|| name.strip_prefix("-moz-")).unwrap_or(name);
        let relevant = matches!(
            name,
            "text-transform"
                | "content"
                | "quotes"
                | "text-overflow"
                | "hyphens"
                | "text-emphasis"
                | "text-emphasis-style"
                | "font-feature-settings"
                | "font"
        ) || name.starts_with("font-variant");
        if !relevant || defaulted {
            return;
        }
        let mut whole = || {
            if self.whole.is_none() {
                self.whole = Some(format!("{name}: {value}"));
            }
        };
        if lower.contains("var(") {
            if name != "font" {
                whole();
            }
            return;
        }
        match name {
            "text-transform" => {
                if lower
                    .split_ascii_whitespace()
                    .all(|w| matches!(w, "uppercase" | "lowercase" | "capitalize"))
                {
                    self.case = true;
                } else {
                    whole();
                }
            }
            "content" | "quotes" => match content_chars(value) {
                Some(chars) => self.chars.extend(chars),
                None => whole(),
            },
            // The marks: a string, or the keywords' (filled and open).
            "text-emphasis" | "text-emphasis-style" => {
                if value.contains(['"', '\'']) {
                    match content_chars(value.split(['"', '\'']).nth(1).map(|s| format!("\"{s}\"")).as_deref().unwrap_or("")) {
                        Some(chars) => self.chars.extend(chars),
                        None => whole(),
                    }
                } else {
                    self.chars.extend(['•', '◦', '●', '○', '◉', '◎', '▲', '△', '\u{fe45}', '\u{fe46}']);
                }
            }
            "text-overflow" => {
                for item in lower.split_ascii_whitespace() {
                    match item {
                        "clip" => {}
                        "ellipsis" => {
                            self.chars.insert('…');
                        }
                        _ => match content_chars(value) {
                            Some(chars) => self.chars.extend(chars),
                            None => whole(),
                        },
                    }
                }
            }
            "hyphens" => {
                if lower != "manual" {
                    self.chars.extend(['-', '\u{2010}']);
                }
            }
            // The shorthand sets `font-variant-caps` only.
            "font" => {
                if lower.split_ascii_whitespace().any(|w| w == "small-caps") {
                    self.case = true;
                    self.features = true;
                }
            }
            _ => {
                self.case = true;
                self.features = true;
            }
        }
    }
}

/// The characters a `content` (or `text-overflow`) value draws: its
/// strings and quote marks; `None` for values that read the document or
/// counters (`attr()`, `counter()`, images).
fn content_chars(value: &str) -> Option<BTreeSet<char>> {
    let mut out = BTreeSet::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '"' | '\'' => {
                let quote = c;
                loop {
                    match chars.next()? {
                        c if c == quote => break,
                        '\\' => match chars.next()? {
                            '\n' => {}
                            h if h.is_ascii_hexdigit() => {
                                let mut code = h.to_digit(16)?;
                                for _ in 0..5 {
                                    match chars.peek().and_then(|d| d.to_digit(16)) {
                                        Some(d) => {
                                            code = code * 16 + d;
                                            chars.next();
                                        }
                                        None => break,
                                    }
                                }
                                if chars.peek().is_some_and(|c| c.is_whitespace()) {
                                    chars.next();
                                }
                                out.insert(char::from_u32(code).filter(|&c| c != '\0').unwrap_or('\u{fffd}'));
                            }
                            other => {
                                out.insert(other);
                            }
                        },
                        other => {
                            out.insert(other);
                        }
                    }
                }
            }
            _ => {
                let mut word = String::from(c);
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || c == '"' || c == '\'' {
                        break;
                    }
                    word.push(c);
                    chars.next();
                }
                match word.to_ascii_lowercase().as_str() {
                    "open-quote" | "close-quote" => out.extend(['"', '\'', '“', '”', '‘', '’', '«', '»', '‹', '›', '„', '‚']),
                    "no-open-quote" | "no-close-quote" => {}
                    _ => return None,
                }
            }
        }
    }
    Some(out)
}

/// `chars` with the case variants of each (`text-transform`, small caps):
/// upper and lower case, the titlecase digraphs `capitalize` draws and
/// the Turkish dotted and dotless i (`lang="tr"`).
pub(super) fn with_cases(chars: &BTreeSet<char>) -> BTreeSet<char> {
    const TITLECASE: [[char; 3]; 4] = [['Ǆ', 'ǅ', 'ǆ'], ['Ǉ', 'ǈ', 'ǉ'], ['Ǌ', 'ǋ', 'ǌ'], ['Ǳ', 'ǲ', 'ǳ']];
    let mut out = chars.clone();
    for &c in chars {
        out.extend(c.to_uppercase());
        out.extend(c.to_lowercase());
        if let Some(forms) = TITLECASE.iter().find(|forms| forms.contains(&c)) {
            out.extend(forms);
        }
        if matches!(c, 'i' | 'I') {
            out.extend(['İ', 'ı']);
        }
    }
    out
}

/// Why `font` cannot be subset without changing how a viewer draws it, if
/// it cannot: its OS/2 `fsType` forbids subsetting, or it has tables the
/// subsetter would drop that draw or shape text (OpenType-SVG colour
/// glyphs, bitmap glyphs without outlines, AAT or Graphite layout, a
/// legacy `kern` table that shaping applies because GPOS has no `kern`
/// feature).
pub(super) fn unsubsettable(font: &FontRef) -> Option<&'static str> {
    if font.os2().is_ok_and(|os2| os2.fs_type() & 0x0100 != 0) {
        return Some("its OS/2 fsType does not allow subsetting");
    }
    let has = |tag: &[u8; 4]| font.table_data(Tag::new(tag)).is_some();
    if has(b"SVG ") {
        return Some("it has OpenType-SVG glyphs, which cannot be subset");
    }
    if [b"morx", b"mort", b"kerx"].into_iter().any(has) {
        return Some("it has AAT layout tables, which cannot be subset");
    }
    if [b"Silf", b"Glat", b"Gloc", b"Feat", b"Sill"].into_iter().any(has) {
        return Some("it has Graphite tables, which cannot be subset");
    }
    if has(b"EBDT") && ![b"glyf", b"CFF ", b"CFF2"].into_iter().any(has) {
        return Some("it has bitmap glyphs only, which cannot be subset");
    }
    let gpos_kerns = font.gpos().is_ok_and(|gpos| {
        gpos.feature_list()
            .is_ok_and(|list| list.feature_records().iter().any(|r| r.feature_tag() == Tag::new(b"kern")))
    });
    if has(b"kern") && !gpos_kerns {
        return Some("it kerns with a kern table, which cannot be subset");
    }
    None
}

/// `font` reduced to the glyphs of `chars` and their layout closure (the
/// default features, or all with `features`), keeping the name records a
/// viewer and the OFL need.
pub(super) fn subset(font: &FontRef, chars: &BTreeSet<char>, features: bool) -> Result<Vec<u8>> {
    let mut unicodes = IntSet::<u32>::empty();
    unicodes.extend(chars.iter().map(|&c| u32::from(c)));
    // Family, style, unique and full name, version, PostScript name,
    // copyright and trademark; the licence description and URL (OFL).
    let mut names = IntSet::<NameId>::empty();
    names.insert_range(NameId::new(0)..=NameId::new(7));
    names.insert_range(NameId::new(13)..=NameId::new(14));
    // English: Windows and Macintosh.
    let mut languages = IntSet::<u16>::empty();
    languages.insert(0x0409);
    languages.insert(0);
    // HarfBuzz's defaults; AAT, Graphite and SVG faces are never subset
    // (`unsubsettable`), and the bitmap strikes are dropped.
    let drop: IntSet<Tag> = skera::DEFAULT_DROP_TABLES.iter().copied().collect();
    let features: IntSet<Tag> = if features {
        IntSet::all()
    } else {
        skera::DEFAULT_LAYOUT_FEATURES.iter().copied().collect()
    };
    let plan = skera::Plan::new(
        &IntSet::empty(),
        &unicodes,
        font,
        skera::SubsetFlags::default(),
        &drop,
        &IntSet::all(),
        &features,
        &names,
        &languages,
    );
    skera::subset_font(font, &plan).map_err(|e| anyhow!("{e}"))
}

#[cfg(test)]
mod tests;

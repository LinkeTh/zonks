//! The CSS cascade of the font properties (`font-family`, `font-weight`,
//! `font-style` and the custom properties their `var()`s read) over an
//! SVG document, so font embedding knows which face each piece of text
//! draws with.
//!
//! Supported: style rules with type, `*`, `#id`, `.class` and attribute
//! selectors, the descendant, `>`, `+` and `~` combinators, the structural
//! pseudo-classes (`:root`, `:first-child`, `:nth-of-type(an+b)`, …) and
//! `:not()`; dynamic pseudo-classes (`:hover`, …) and pseudo-elements never
//! match a static render. Rules inside `@media`/`@supports`/`@layer` count
//! as unconditional; other at-rules are skipped. Inline `style`
//! attributes, presentation attributes and `!important` take their usual
//! precedence. A rule that declares a font property (or a custom property
//! a `var()` reads) under a selector outside this subset, and a winning
//! `font` shorthand, fail explicitly.
//!
//! [`Keep::All`] keeps every declaration instead, for inlining the
//! cascade into `style` attributes (`super::inline`); there any selector
//! outside the subset fails.
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;

/// An element as the cascade reads it: the parsed document's
/// (`roxmltree`) and the renderers' tree's (`output::dom`).
pub(in crate::output) trait Element: Copy {
    fn is_element(&self) -> bool {
        true
    }
    /// The local name.
    fn tag(&self) -> &str;
    fn attribute(&self, name: &str) -> Option<&str>;
    fn parent_element(&self) -> Option<Self>;
    fn prev_element(&self) -> Option<Self>;
    fn next_element(&self) -> Option<Self>;
    /// Whether this is the document's root element.
    fn is_root(&self) -> bool;
}

impl Element for Node<'_, '_> {
    fn is_element(&self) -> bool {
        Node::is_element(self)
    }
    fn tag(&self) -> &str {
        self.tag_name().name()
    }
    fn attribute(&self, name: &str) -> Option<&str> {
        Node::attribute(self, name)
    }
    fn parent_element(&self) -> Option<Self> {
        Node::parent_element(self)
    }
    fn prev_element(&self) -> Option<Self> {
        self.prev_sibling_element()
    }
    fn next_element(&self) -> Option<Self> {
        self.next_sibling_element()
    }
    fn is_root(&self) -> bool {
        self.parent().is_some_and(|p| p.is_root())
    }
}
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// The font properties of an element after the cascade and inheritance.
#[derive(Clone, Debug)]
pub(in crate::output) struct Computed {
    /// The `font-family` list; `None` for the viewer's default font.
    pub(in crate::output) families: Option<String>,
    pub(in crate::output) weight: u16,
    pub(in crate::output) italic: bool,
    /// Custom properties in scope (raw values).
    vars: Rc<BTreeMap<String, String>>,
}

impl Computed {
    /// The initial values (the root's parent).
    pub(in crate::output) fn initial() -> Self {
        Self {
            families: None,
            weight: 400,
            italic: false,
            vars: Rc::default(),
        }
    }
}

/// The parsed font-relevant rules of a document's stylesheets.
pub(in crate::output) struct Sheet {
    rules: Vec<Rule>,
    index: RuleIndex,
    /// The candidate list [`Sheet::winners`] reuses from element to element.
    scratch: std::cell::RefCell<Vec<usize>>,
}

/// The rules by what their selectors' subjects require (an id, else a
/// class, else a type, else nothing), so an element is matched against the
/// rules that can apply to it only.
#[derive(Default)]
struct RuleIndex {
    ids: HashMap<String, Vec<usize>>,
    classes: HashMap<String, Vec<usize>>,
    tags: HashMap<String, Vec<usize>>,
    any: Vec<usize>,
}

impl RuleIndex {
    fn new(rules: &[Rule]) -> Self {
        let mut index = Self::default();
        for (i, rule) in rules.iter().enumerate() {
            for selector in &rule.selectors {
                let Some((_, subject)) = selector.compounds.last() else {
                    index.any.push(i);
                    continue;
                };
                if subject.never {
                    continue;
                }
                let bucket = if let Some(id) = subject.ids.first() {
                    index.ids.entry(id.clone()).or_default()
                } else if let Some(class) = subject.classes.first() {
                    index.classes.entry(class.clone()).or_default()
                } else if let Some(tag) = &subject.tag {
                    index.tags.entry(tag.clone()).or_default()
                } else {
                    &mut index.any
                };
                if bucket.last() != Some(&i) {
                    bucket.push(i);
                }
            }
        }
        index
    }

    /// The indices of the rules that may match `node`, ascending.
    fn candidates<E: Element>(&self, node: E, out: &mut Vec<usize>) {
        out.clear();
        out.extend(&self.any);
        if let Some(rules) = node.attribute("id").and_then(|id| self.ids.get(id)) {
            out.extend(rules);
        }
        for class in node.attribute("class").unwrap_or_default().split_ascii_whitespace() {
            if let Some(rules) = self.classes.get(class) {
                out.extend(rules);
            }
        }
        if let Some(rules) = self.tags.get(node.tag()) {
            out.extend(rules);
        }
        out.sort_unstable();
        out.dedup();
    }
}

struct Rule {
    selectors: Vec<Selector>,
    declarations: Vec<Declaration>,
}

#[derive(Clone)]
pub(in crate::output) struct Declaration {
    pub(in crate::output) name: String,
    pub(in crate::output) value: String,
    pub(in crate::output) important: bool,
}

/// A complex selector: compounds left to right, each with the combinator
/// that joins it to the one before (the first has none).
struct Selector {
    compounds: Vec<(Combinator, Compound)>,
    specificity: (u32, u32, u32),
    /// A key (id, class or type) of each compound that must be an ancestor
    /// of the subject.
    ancestors: Bloom,
}

/// A Bloom filter of element keys (ids, classes, types): a set that may
/// claim a key it does not hold, never the reverse. An element's ancestors'
/// keys let a selector whose ancestor compounds cannot all be there be
/// skipped without walking the tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::output) struct Bloom([u64; 4]);

impl Bloom {
    /// Holds every key: filters nothing.
    pub(in crate::output) const ALL: Self = Self([u64::MAX; 4]);

    fn add(&mut self, kind: u8, key: &str) {
        // FNV-1a, two bits per key.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in std::iter::once(kind).chain(key.bytes()) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        for bit in [h & 255, (h >> 8) & 255] {
            self.0[(bit / 64) as usize] |= 1 << (bit % 64);
        }
    }

    fn holds(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).all(|(a, b)| a & b == *b)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Combinator {
    Descendant,
    Child,
    Next,
    Subsequent,
}

#[derive(Default)]
struct Compound {
    tag: Option<String>,
    ids: Vec<String>,
    classes: Vec<String>,
    attributes: Vec<Attribute>,
    pseudos: Vec<Pseudo>,
    /// A dynamic pseudo-class or a pseudo-element: never matches an
    /// element of a static render.
    never: bool,
}

struct Attribute {
    name: String,
    test: Option<(String, String, bool)>,
}

enum Pseudo {
    Root,
    Nth { a: i64, b: i64, of_type: bool, from_end: bool },
    Only { of_type: bool },
    Not(Vec<Compound>),
}

/// Whether a property takes part in font resolution.
fn relevant(name: &str, referenced: &BTreeSet<String>) -> bool {
    matches!(name, "font-family" | "font-weight" | "font-style" | "font") || (name.starts_with("--") && referenced.contains(name))
}

/// The paint and colour properties.
pub(in crate::output) const COLOURS: &[&str] = &["fill", "stroke", "color", "stop-color", "flood-color", "lighting-color"];

/// Whether CSS keeps the declaration `name: value` (its `!important`
/// read): not empty, no `!` left (a second `!important`), and a colour
/// property's value a colour, a keyword, a `url()` or a `var()`. CSS
/// drops the others when it parses them, so they take no part in the
/// cascade.
pub(crate) fn readable(name: &str, value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.contains('!') {
        return false;
    }
    if !COLOURS.contains(&name) {
        return true;
    }
    const KEYWORDS: [&str; 10] = [
        "none",
        "currentcolor",
        "transparent",
        "inherit",
        "initial",
        "unset",
        "revert",
        "revert-layer",
        "context-fill",
        "context-stroke",
    ];
    KEYWORDS.iter().any(|k| value.eq_ignore_ascii_case(k))
        || value.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("url("))
        || value.as_bytes().windows(4).any(|w| w.eq_ignore_ascii_case(b"var("))
        || is_colour(value)
}

/// [`zonks_html::style_attribute::is_colour`], remembered by value on this
/// thread: the painters check the same few theme colours in every render.
/// A memo of a function of the text alone, bounded by [`COLOURS_KEPT`].
fn is_colour(value: &str) -> bool {
    std::thread_local! {
        static SEEN: std::cell::RefCell<rustc_hash::FxHashMap<Box<str>, bool>> = Default::default();
    }
    if value.len() > COLOUR_KEY_BYTES {
        return zonks_html::style_attribute::is_colour(value);
    }
    if let Some(known) = SEEN.with(|seen| seen.borrow().get(value).copied()) {
        return known;
    }
    let colour = zonks_html::style_attribute::is_colour(value);
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        if seen.len() >= COLOURS_KEPT {
            seen.clear();
        }
        seen.insert(value.into(), colour);
    });
    colour
}

/// How many values [`is_colour`] remembers.
const COLOURS_KEPT: usize = 4096;

/// The longest value [`is_colour`] remembers.
const COLOUR_KEY_BYTES: usize = 128;

/// Which rules a [`Sheet`] keeps.
#[derive(Clone, Copy)]
pub(in crate::output) enum Keep<'a> {
    /// Font properties and the custom properties `var()`s read (these
    /// names: those some `var()` of the document reads); a selector
    /// outside the subset fails.
    Fonts(&'a BTreeSet<String>),
    /// Every declaration; a selector outside the subset fails.
    All,
}

/// Custom properties in scope (raw values), shared down the tree.
pub(in crate::output) type Vars = Rc<BTreeMap<String, String>>;

/// An element's specified declarations (`Sheet::specified`).
pub(in crate::output) struct Specified {
    /// Name and value, `var()`s substituted, custom properties left out.
    pub(in crate::output) declarations: Vec<(String, String)>,
    /// The custom properties in scope for its children.
    pub(in crate::output) vars: Vars,
    /// Whether a rule (not only the inline `style`) won some property.
    pub(in crate::output) from_rule: bool,
}

/// The precedence of a candidate declaration: (tier, specificity, order),
/// the greatest wins. Tiers: presentation attribute, rule, inline,
/// important rule, important inline.
type Rank = (u8, (u32, u32, u32), usize);

impl Sheet {
    /// The rules of the `<style>` elements of `doc` that `keep` keeps.
    pub(in crate::output) fn parse(doc: &roxmltree::Document, keep: Keep<'_>) -> Result<Self> {
        let mut rules = vec![];
        for style in doc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "style") {
            let text: String = style.children().filter_map(|c| c.text()).collect();
            parse_rules(&strip_comments(&text), keep, &mut rules)?;
        }
        let index = RuleIndex::new(&rules);
        Ok(Self {
            rules,
            index,
            scratch: Default::default(),
        })
    }

    /// The winning declaration of each property of `node` among the
    /// presentation attributes `presentation`, the rules and the inline
    /// `style`, with its rank.
    fn winners<E: Element>(&self, node: E, presentation: &[&str], ancestors: &Bloom) -> BTreeMap<String, (Rank, String)> {
        let mut winners: BTreeMap<String, (Rank, String)> = BTreeMap::new();
        // An empty value is an invalid declaration, which CSS drops.
        let mut offer = |name: &str, rank: Rank, value: &str| {
            if readable(name, value) && winners.get(name).is_none_or(|(r, _)| rank >= *r) {
                winners.insert(name.to_owned(), (rank, value.to_owned()));
            }
        };
        for name in presentation {
            if let Some(value) = node.attribute(name) {
                offer(name, (0, (0, 0, 0), 0), value);
            }
        }
        let mut order = 0;
        let mut candidates = self.scratch.take();
        self.index.candidates(node, &mut candidates);
        for rule in candidates.iter().map(|&i| &self.rules[i]) {
            let specificity = rule
                .selectors
                .iter()
                .filter(|s| ancestors.holds(&s.ancestors) && s.matches(node))
                .map(|s| s.specificity)
                .max();
            if let Some(specificity) = specificity {
                for d in &rule.declarations {
                    order += 1;
                    offer(&d.name, (if d.important { 3 } else { 1 }, specificity, order), &d.value);
                }
            }
        }
        self.scratch.replace(candidates);
        if let Some(style) = node.attribute("style") {
            for d in declarations(style) {
                order += 1;
                offer(&d.name, (if d.important { 4 } else { 2 }, (0, 0, 0), order), &d.value);
            }
        }
        winners
    }

    /// The specified (not inherited) declarations of `node` from its rules
    /// and inline `style`, `var()`s substituted from the custom properties
    /// in scope (`parent` holds its parent's). A declaration whose `var()`
    /// resolves to nothing is invalid and dropped, as CSS does at
    /// computed-value time.
    pub(in crate::output) fn specified<E: Element>(&self, node: E, parent: &Vars) -> Specified {
        self.specified_within(node, parent, &Bloom::ALL)
    }

    /// [`Self::specified`] where `ancestors` holds the keys of `node`'s
    /// ancestors ([`Bloom::with`] from the root down).
    pub(in crate::output) fn specified_within<E: Element>(&self, node: E, parent: &Vars, ancestors: &Bloom) -> Specified {
        let winners = self.winners(node, &[], ancestors);
        let mut vars = parent.clone();
        for (name, (_, value)) in winners.iter().filter(|(name, _)| name.starts_with("--")) {
            Rc::make_mut(&mut vars).insert(name.clone(), value.clone());
        }
        let from_rule = winners
            .iter()
            .any(|(name, ((tier, ..), _))| !name.starts_with("--") && matches!(tier, 1 | 3));
        let declarations = winners
            .into_iter()
            .filter(|(name, _)| !name.starts_with("--"))
            .filter_map(|(name, (_, value))| Some((name, substitute(&value, &vars).ok()?)))
            .collect();
        Specified {
            declarations,
            vars,
            from_rule,
        }
    }

    /// The computed font properties of `node` given its parent's.
    pub(in crate::output) fn compute<E: Element>(&self, node: E, parent: &Computed) -> Result<Computed> {
        let winners = self.winners(node, &["font-family", "font-weight", "font-style"], &Bloom::ALL);
        let font = winners.get("font").map(|(rank, _)| *rank);
        let mut vars = parent.vars.clone();
        for (name, (_, value)) in winners.iter().filter(|(name, _)| name.starts_with("--")) {
            Rc::make_mut(&mut vars).insert(name.clone(), value.clone());
        }
        let value = |name: &str| -> Result<Option<String>> {
            let rank = winners.get(name).map(|(rank, _)| *rank);
            ensure!(
                font.is_none_or(|f| rank.is_some_and(|r| f < r)),
                "the CSS `font` shorthand is not supported by font embedding"
            );
            let Some((_, value)) = winners.get(name) else {
                return Ok(None);
            };
            let value = substitute(value, &vars)?;
            let value = value.trim();
            Ok((!matches!(value, "inherit" | "unset")).then(|| value.to_owned()))
        };
        let mut out = Computed {
            vars: vars.clone(),
            ..parent.clone()
        };
        if let Some(families) = value("font-family")? {
            out.families = (families != "initial").then_some(families);
        }
        if let Some(weight) = value("font-weight")? {
            out.weight = match weight.as_str() {
                "initial" => 400,
                w => crate::text::fonts::css_font_weight(w, parent.weight).with_context(|| format!("font-weight {w:?} cannot be embedded"))?,
            };
        }
        if let Some(style) = value("font-style")? {
            out.italic = match style.as_str() {
                "normal" | "initial" => false,
                "italic" => true,
                s if s.starts_with("oblique") => true,
                s => bail!("font-style {s:?} cannot be embedded"),
            };
        }
        Ok(out)
    }
}

/// `var()` substitutions one declaration may make, and the bytes its value may
/// grow to, so references that fan out (sibling `var()`s on every level) fail
/// instead of expanding exponentially.
const SUBSTITUTIONS: usize = 10_000;
const SUBSTITUTED_BYTES: usize = 1 << 20;

/// `value` with its `var(--name[, fallback])` references replaced.
pub(in crate::output) fn substitute(value: &str, vars: &BTreeMap<String, String>) -> Result<String> {
    let mut budget = SUBSTITUTIONS;
    substitute_in(value, vars, 0, &mut budget)
}

fn substitute_in(value: &str, vars: &BTreeMap<String, String>, depth: usize, budget: &mut usize) -> Result<String> {
    let mut out = String::new();
    let mut rest = value;
    // Sibling references are a loop; only nested ones add depth.
    while let Some(at) = rest.find("var(") {
        ensure!(depth < 16, "cyclic CSS custom properties in {value:?}");
        *budget = budget
            .checked_sub(1)
            .with_context(|| format!("too many CSS var() substitutions in {value:?}"))?;
        let inner_start = at + "var(".len();
        let mut level = 1;
        let mut end = None;
        for (i, c) in rest[inner_start..].char_indices() {
            match c {
                '(' => level += 1,
                ')' => {
                    level -= 1;
                    if level == 0 {
                        end = Some(inner_start + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end.with_context(|| format!("unterminated var() in {value:?}"))?;
        let inner = &rest[inner_start..end];
        let (name, fallback) = match inner.split_once(',') {
            Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
            None => (inner.trim(), None),
        };
        let replacement = match (vars.get(name), fallback) {
            (Some(v), _) => substitute_in(v, vars, depth + 1, budget)?,
            (None, Some(f)) => substitute_in(f, vars, depth + 1, budget)?,
            (None, None) => bail!("CSS custom property {name} is not defined"),
        };
        out.push_str(&rest[..at]);
        out.push_str(&replacement);
        ensure!(
            out.len() <= SUBSTITUTED_BYTES,
            "CSS var() substitutions in {value:?} grow past {SUBSTITUTED_BYTES} bytes"
        );
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The custom property names `var()` reads in `text`.
pub(in crate::output) fn var_references(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("var(") {
        rest = &rest[at + "var(".len()..];
        let name: String = rest
            .trim_start()
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        if name.starts_with("--") {
            out.insert(name);
        }
    }
    out
}

/// Every declaration of the stylesheet `css`, also those inside at-rule
/// blocks, nested rules and under any selector, in order. Selectors and
/// statement at-rules are read as declarations of unknown names, which
/// no caller looks for.
pub(in crate::output) fn all_declarations(css: &str) -> Vec<Declaration> {
    fn walk(css: &str, out: &mut Vec<Declaration>) {
        let mut start = 0;
        let mut quote = None;
        let mut chars = css.char_indices();
        while let Some((i, c)) = chars.next() {
            match (quote, c) {
                (Some(_), '\\') => {
                    chars.next();
                }
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, ';') => {
                    out.extend(declarations(&css[start..i]));
                    start = i + 1;
                }
                (None, '{') => {
                    // The text before is a selector or an at-rule prelude.
                    let end = block_end(css, i + 1).unwrap_or(css.len());
                    walk(&css[i + 1..end], out);
                    start = (end + 1).min(css.len());
                    while chars.next().is_some_and(|(j, _)| j < end) {}
                }
                _ => {}
            }
        }
        out.extend(declarations(&css[start..]));
    }
    let mut out = vec![];
    walk(&strip_comments(css), &mut out);
    out
}

/// The declarations of a `style` attribute or rule body.
pub(in crate::output) fn declarations(body: &str) -> Vec<Declaration> {
    declarations_in(body)
        .map(|(name, value, important)| Declaration {
            name: name.into_owned(),
            value: value.to_owned(),
            important,
        })
        .collect()
}

/// [`declarations`] borrowed from `body` (a name is copied only when it
/// has upper-case letters): name, value and whether it is `!important`.
pub(in crate::output) fn declarations_in(body: &str) -> impl Iterator<Item = (std::borrow::Cow<'_, str>, &str, bool)> {
    split_top(body, ';').into_iter().filter_map(|d| {
        let (name, value) = d.split_once(':')?;
        let name = name.trim();
        let name = if name.starts_with("--") || !name.bytes().any(|b| b.is_ascii_uppercase()) {
            std::borrow::Cow::Borrowed(name)
        } else {
            std::borrow::Cow::Owned(name.to_ascii_lowercase())
        };
        let value = value.trim();
        let (value, important) = match value.rsplit_once('!') {
            Some((v, flag)) if flag.trim().eq_ignore_ascii_case("important") => (v.trim(), true),
            _ => (value, false),
        };
        Some((name, value, important))
    })
}

/// `text` split at top-level `separator`s (outside strings and brackets).
fn split_top(text: &str, separator: char) -> Vec<&str> {
    // Without strings and brackets every separator is at the top level.
    if !text.bytes().any(|b| matches!(b, b'"' | b'\'' | b'(' | b')' | b'[' | b']')) {
        return text.split(separator).collect();
    }
    let mut out = vec![];
    let mut depth = 0i32;
    let mut quote = None;
    let mut start = 0;
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match (quote, c) {
            (Some(_), '\\') => {
                chars.next();
            }
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, c) if c == separator && depth == 0 => {
                out.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            _ => {}
        }
    }
    out.push(&text[start..]);
    out
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find("/*") {
        out.push_str(&rest[..at]);
        rest = rest[at + 2..].find("*/").map_or("", |end| &rest[at + 2 + end + 2..]);
        out.push(' ');
    }
    out.push_str(rest);
    out
}

/// The index of the `}` closing the block opened just before `from`.
fn block_end(css: &str, from: usize) -> Option<usize> {
    let mut depth = 1;
    let mut quote = None;
    let mut chars = css[from..].char_indices();
    while let Some((i, c)) = chars.next() {
        match (quote, c) {
            (Some(_), '\\') => {
                chars.next();
            }
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '{') => depth += 1,
            (None, '}') => {
                depth -= 1;
                if depth == 0 {
                    return Some(from + i);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_rules(css: &str, keep: Keep<'_>, out: &mut Vec<Rule>) -> Result<()> {
    let mut rest = css.trim_start();
    while !rest.is_empty() {
        let open = rest.find(['{', ';']);
        let Some(open) = open else { break };
        let prelude = rest[..open].trim();
        if rest[open..].starts_with(';') {
            // A statement at-rule (`@import …;`) or stray text.
            rest = rest[open + 1..].trim_start();
            continue;
        }
        let end = block_end(rest, open + 1).context("unterminated CSS block")?;
        let body = &rest[open + 1..end];
        if let Some(at_rule) = prelude.strip_prefix('@') {
            let name = at_rule
                .split(|c: char| c.is_whitespace() || c == '(')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if matches!(name.as_str(), "media" | "supports" | "layer") {
                parse_rules(body, keep, out)?;
            }
        } else {
            let declarations: Vec<Declaration> = declarations(body)
                .into_iter()
                .filter(|d| match keep {
                    Keep::Fonts(referenced) => relevant(&d.name, referenced),
                    Keep::All => true,
                })
                .collect();
            if !declarations.is_empty() {
                let purpose = match keep {
                    Keep::Fonts(_) => "font embedding",
                    Keep::All => "style inlining",
                };
                let selectors = split_top(prelude, ',')
                    .into_iter()
                    .map(|s| parse_selector(s.trim()).with_context(|| format!("the CSS selector {:?} cannot be resolved for {purpose}", s.trim())))
                    .collect::<Result<_>>()?;
                out.push(Rule { selectors, declarations });
            }
        }
        rest = rest[end + 1..].trim_start();
    }
    Ok(())
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii()
}

/// Splits a leading identifier off `s`.
fn ident(s: &str) -> Result<(&str, &str)> {
    let end = s.find(|c: char| !is_name_char(c)).unwrap_or(s.len());
    ensure!(end > 0, "expected a name at {s:?}");
    ensure!(!s[end..].starts_with('\\'), "CSS escapes are not supported");
    Ok(s.split_at(end))
}

fn parse_selector(s: &str) -> Result<Selector> {
    ensure!(!s.is_empty(), "empty selector");
    let mut compounds = vec![];
    let mut rest = s;
    let mut combinator = Combinator::Descendant;
    loop {
        let (compound, after) = parse_compound(rest)?;
        compounds.push((combinator, compound));
        let trimmed = after.trim_start();
        if trimmed.is_empty() {
            break;
        }
        let had_space = trimmed.len() < after.len();
        combinator = match trimmed.chars().next() {
            Some('>') => Combinator::Child,
            Some('+') => Combinator::Next,
            Some('~') => Combinator::Subsequent,
            _ if had_space => Combinator::Descendant,
            _ => bail!("unexpected {trimmed:?}"),
        };
        rest = if combinator == Combinator::Descendant {
            trimmed
        } else {
            trimmed[1..].trim_start()
        };
    }
    let mut specificity = (0, 0, 0);
    for (_, c) in &compounds {
        let s = c.specificity();
        specificity = (specificity.0 + s.0, specificity.1 + s.1, specificity.2 + s.2);
    }
    let mut ancestors = Bloom::default();
    for i in (0..compounds.len().saturating_sub(1)).rev() {
        if !matches!(compounds[i + 1].0, Combinator::Descendant | Combinator::Child) {
            break;
        }
        let c = &compounds[i].1;
        if let Some(id) = c.ids.first() {
            ancestors.add(b'#', id);
        } else if let Some(class) = c.classes.first() {
            ancestors.add(b'.', class);
        } else if let Some(tag) = &c.tag {
            ancestors.add(b't', tag);
        }
    }
    Ok(Selector {
        compounds,
        specificity,
        ancestors,
    })
}

fn parse_compound(s: &str) -> Result<(Compound, &str)> {
    let mut c = Compound::default();
    let mut rest = s;
    if let Some(r) = rest.strip_prefix('*') {
        rest = r;
    } else if rest.starts_with(is_name_char) {
        let (name, r) = ident(rest)?;
        c.tag = Some(name.to_owned());
        rest = r;
    }
    ensure!(!rest.starts_with('|'), "namespaced selectors are not supported");
    loop {
        if let Some(r) = rest.strip_prefix('#') {
            let (name, r) = ident(r)?;
            c.ids.push(name.to_owned());
            rest = r;
        } else if let Some(r) = rest.strip_prefix('.') {
            let (name, r) = ident(r)?;
            c.classes.push(name.to_owned());
            rest = r;
        } else if let Some(r) = rest.strip_prefix('[') {
            let end = split_top(r, ']')
                .first()
                .map(|s| s.len())
                .filter(|&end| end < r.len())
                .context("unterminated attribute selector")?;
            c.attributes.push(parse_attribute(&r[..end])?);
            rest = &r[end + 1..];
        } else if let Some(r) = rest.strip_prefix("::") {
            let (_, r) = ident(r)?;
            c.never = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix(':') {
            let (name, r) = ident(r)?;
            let name = name.to_ascii_lowercase();
            let (argument, r) = match r.strip_prefix('(') {
                Some(r) => {
                    let end = split_top(r, ')')
                        .first()
                        .map(|s| s.len())
                        .filter(|&end| end < r.len())
                        .context("unterminated pseudo-class")?;
                    (Some(r[..end].trim()), &r[end + 1..])
                }
                None => (None, r),
            };
            rest = r;
            match (name.as_str(), argument) {
                ("root", None) => c.pseudos.push(Pseudo::Root),
                ("first-child" | "first-of-type", None) => c.pseudos.push(Pseudo::Nth {
                    a: 0,
                    b: 1,
                    of_type: name.ends_with("type"),
                    from_end: false,
                }),
                ("last-child" | "last-of-type", None) => c.pseudos.push(Pseudo::Nth {
                    a: 0,
                    b: 1,
                    of_type: name.ends_with("type"),
                    from_end: true,
                }),
                ("only-child" | "only-of-type", None) => c.pseudos.push(Pseudo::Only {
                    of_type: name.ends_with("type"),
                }),
                ("nth-child" | "nth-of-type" | "nth-last-child" | "nth-last-of-type", Some(argument)) => {
                    let (a, b) = parse_nth(argument)?;
                    c.pseudos.push(Pseudo::Nth {
                        a,
                        b,
                        of_type: name.ends_with("type"),
                        from_end: name.starts_with("nth-last"),
                    });
                }
                ("not", Some(argument)) => c.pseudos.push(Pseudo::Not(
                    split_top(argument, ',')
                        .into_iter()
                        .map(|s| {
                            let (compound, rest) = parse_compound(s.trim())?;
                            ensure!(rest.trim().is_empty(), "complex :not() arguments are not supported");
                            Ok(compound)
                        })
                        .collect::<Result<_>>()?,
                )),
                (
                    "hover" | "active" | "focus" | "focus-within" | "focus-visible" | "visited" | "link" | "any-link" | "target" | "checked"
                    | "disabled" | "before" | "after",
                    None,
                ) => c.never = true,
                _ => bail!("pseudo-class :{name} is not supported"),
            }
        } else {
            break;
        }
    }
    ensure!(rest.len() < s.len(), "expected a selector at {s:?}");
    Ok((c, rest))
}

fn parse_attribute(s: &str) -> Result<Attribute> {
    let s = s.trim();
    let Some(op_at) = s.find(['=', '~', '|', '^', '$', '*']) else {
        let (name, rest) = ident(s)?;
        ensure!(rest.trim().is_empty(), "unsupported attribute selector [{s}]");
        return Ok(Attribute {
            name: name.to_owned(),
            test: None,
        });
    };
    let name = s[..op_at].trim();
    let (op, value) = if s[op_at..].starts_with('=') {
        ("=", &s[op_at + 1..])
    } else {
        ensure!(s[op_at + 1..].starts_with('='), "unsupported attribute selector [{s}]");
        (&s[op_at..op_at + 1], &s[op_at + 2..])
    };
    let value = value.trim();
    let (value, flag) = match value.rsplit_once(char::is_whitespace) {
        Some((v, f)) if f.eq_ignore_ascii_case("i") || f.eq_ignore_ascii_case("s") => (v.trim(), f.eq_ignore_ascii_case("i")),
        _ => (value, false),
    };
    let unquoted = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
        .unwrap_or(value);
    ensure!(!unquoted.contains('\\'), "CSS escapes are not supported");
    Ok(Attribute {
        name: ident(name)?.0.to_owned(),
        test: Some((op.to_owned(), unquoted.to_owned(), flag)),
    })
}

/// The `an+b` of a `:nth-*()` argument (`odd`, `even`, `3`, `2n+1`, `-n+3`).
fn parse_nth(s: &str) -> Result<(i64, i64)> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    let number = |t: &str| t.parse::<i64>().with_context(|| format!("unsupported :nth argument {s:?}"));
    Ok(match s.as_str() {
        "odd" => (2, 1),
        "even" => (2, 0),
        _ => match s.split_once('n') {
            None => (0, number(&s)?),
            Some((a, b)) => {
                let a = match a {
                    "" | "+" => 1,
                    "-" => -1,
                    a => number(a)?,
                };
                let b = if b.is_empty() { 0 } else { number(b.strip_prefix('+').unwrap_or(b))? };
                (a, b)
            }
        },
    })
}

impl Compound {
    fn specificity(&self) -> (u32, u32, u32) {
        let mut s = (
            self.ids.len() as u32,
            (self.classes.len() + self.attributes.len()) as u32,
            u32::from(self.tag.is_some()),
        );
        for p in &self.pseudos {
            match p {
                Pseudo::Not(list) => {
                    let max = list.iter().map(Compound::specificity).max().unwrap_or_default();
                    s = (s.0 + max.0, s.1 + max.1, s.2 + max.2);
                }
                _ => s.1 += 1,
            }
        }
        s
    }

    fn matches<E: Element>(&self, node: E) -> bool {
        if self.never || !node.is_element() {
            return false;
        }
        if self.tag.as_ref().is_some_and(|t| t != node.tag()) {
            return false;
        }
        if !self.ids.iter().all(|id| node.attribute("id") == Some(id.as_str())) {
            return false;
        }
        let classes = node.attribute("class").unwrap_or_default();
        if !self.classes.iter().all(|c| classes.split_ascii_whitespace().any(|k| k == c)) {
            return false;
        }
        self.attributes.iter().all(|a| a.matches(node)) && self.pseudos.iter().all(|p| p.matches(node))
    }
}

impl Attribute {
    fn matches<E: Element>(&self, node: E) -> bool {
        let Some(actual) = node.attribute(self.name.as_str()) else {
            return false;
        };
        let Some((op, value, insensitive)) = &self.test else {
            return true;
        };
        let (actual, value) = if *insensitive {
            (actual.to_lowercase(), value.to_lowercase())
        } else {
            (actual.to_owned(), value.clone())
        };
        match op.as_str() {
            "=" => actual == value,
            "~" => actual.split_ascii_whitespace().any(|w| w == value),
            "|" => actual == value || actual.starts_with(&format!("{value}-")),
            "^" => !value.is_empty() && actual.starts_with(&value),
            "$" => !value.is_empty() && actual.ends_with(&value),
            _ => !value.is_empty() && actual.contains(&value),
        }
    }
}

impl Pseudo {
    fn matches<E: Element>(&self, node: E) -> bool {
        let of_type = matches!(self, Pseudo::Nth { of_type: true, .. } | Pseudo::Only { of_type: true });
        let same = |n: &E| !of_type || n.tag() == node.tag();
        // The siblings before (or after) `node` that count, at most `limit`.
        let count = |from_end: bool, limit: usize| {
            let step = |n: &E| if from_end { n.next_element() } else { n.prev_element() };
            let mut k = 0;
            let mut at = step(&node);
            while let Some(n) = at {
                if k == limit {
                    break;
                }
                if same(&n) {
                    k += 1;
                }
                at = step(&n);
            }
            k
        };
        match self {
            Pseudo::Root => node.is_root(),
            Pseudo::Only { .. } => count(false, 1) == 0 && count(true, 1) == 0,
            Pseudo::Nth { a, b, from_end, .. } => {
                if *a == 0 {
                    // Only the first `b` siblings decide (no quadratic count
                    // over long sibling lists).
                    let Ok(limit) = usize::try_from(*b) else {
                        return false;
                    };
                    if limit == 0 {
                        return false;
                    }
                    return count(*from_end, limit) == limit - 1;
                }
                let index = 1 + count(*from_end, usize::MAX) as i64;
                // i128: `index - b` and `n / a` overflow i64 at its extremes.
                let (n, a) = (i128::from(index) - i128::from(*b), i128::from(*a));
                n % a == 0 && n / a >= 0
            }
            Pseudo::Not(list) => !list.iter().any(|c| c.matches(node)),
        }
    }
}

impl Selector {
    fn matches<E: Element>(&self, node: E) -> bool {
        matches_from(&self.compounds, node)
    }
}

/// Whether `compounds` (their last one at `node`) match.
fn matches_from<E: Element>(compounds: &[(Combinator, Compound)], node: E) -> bool {
    let Some(((combinator, last), before)) = compounds.split_last() else {
        return true;
    };
    if !last.matches(node) {
        return false;
    }
    if before.is_empty() {
        return true;
    }
    match combinator {
        Combinator::Child => node.parent_element().is_some_and(|p| matches_from(before, p)),
        Combinator::Descendant => {
            let mut at = node.parent_element();
            while let Some(p) = at {
                if matches_from(before, p) {
                    return true;
                }
                at = p.parent_element();
            }
            false
        }
        Combinator::Next => node.prev_element().is_some_and(|p| matches_from(before, p)),
        Combinator::Subsequent => {
            let mut at = node.prev_element();
            while let Some(p) = at {
                if matches_from(before, p) {
                    return true;
                }
                at = p.prev_element();
            }
            false
        }
    }
}

#[cfg(test)]
mod tests;

//! The label markup sanitizer: an explicit allowlist for the label subset.
//!
//! Labels reach it through Mermaid 13's tag reading
//! ([`crate::literal::literal_markup`]), which has already made every tag
//! outside the drawn set text: what remains are the drawn tags (and, from
//! zonks's own markup, `p` and `code`). The checks below of other elements
//! stay as a second line. Attribute values outside their rules are
//! dropped, never a failure.
//!
//! Labels are drawn as native SVG text, never as HTML, so the sanitizer
//! does not emulate a browser library: it parses the markup with html5ever
//! ([`super::html_tree`]), checks every node against the subset and
//! returns the tree serialized. Known elements outside the subset,
//! presentational attributes that would change the rendering
//! (`PRESENTATIONAL`) and subset attributes with values outside their
//! rules fail explicitly. Elements of unknown names (`KNOWN_ELEMENTS`)
//! are unwrapped as DOMPurify unwraps them: the element and its attributes
//! are dropped, its children are kept and checked as usual.
//! Every other attribute (event handlers, `srcdoc`, `xlink:href`,
//! `href`/`src` on other elements, unknown names) is removed, as
//! DOMPurify removes what it does not allow, and so is a link the link
//! policy refuses.
//!
//! The subset:
//!
//! - elements [`ELEMENTS`] (HTML namespace only): `b`/`strong`,
//!   `i`/`em`, `code`, `u`, `s`/`del`, `sup`/`sub`, `span`, `br`, `p` (the
//!   markdown paragraphs), `a`, `img`;
//! - on every element: `title` (text), `class` and `id` (identifiers),
//!   `style` (per-property allowlist `STYLE_PROPERTIES`, values of
//!   numbers, lengths, identifiers, hash colours and colour functions
//!   only), `dir` (`ltr`, `rtl`, `auto`), `lang` (a language tag),
//!   `data-*` and `aria-*` (text);
//! - on `a`: `href` (the link policy, [`super::sanitize::checked_link_under`];
//!   a refused link is removed) and `target` (`_blank`, `_self`,
//!   `_parent`, `_top`);
//! - on `img`: `src` (the link policy, removed when refused), `alt`
//!   (text), `width` and `height` (non-negative numbers, `px` or `%`).
//!
//! Before parsing, a token gate rejects every known tag outside the subset,
//! comments (CDATA sections and bogus tags tokenize as comments),
//! doctypes and NUL characters, so that nothing the parser would move,
//! drop or treat as raw text or foreign content (`script`, `style`, `svg`,
//! `math`, `template`, …) is ever accepted. Attribute values are trimmed
//! (JavaScript `trim`). Nesting deeper than [`MAX_DEPTH`] and characters
//! XML does not allow (from references such as `&#1;`) fail.
//!
//! Resources are bounded before and during parsing: markup longer than
//! `MAX_MARKUP_BYTES` or with more than `MAX_TAGS` tags fails in the
//! gate, and tree construction stops with an error once it has created
//! `MAX_NODES` nodes (misnested formatting elements are reconstructed
//! in every later paragraph, so a tree can outgrow its source).
use super::html_tree::{Ampersand, Kind, NodeId, Token, Tree, ampersand_contexts, tokens};
use super::sanitize::{LinkPolicy, SanitizeError};
use super::style_attribute::{Component, declarations, functions_are_colours};
use serde_json::Value;
use zonks_num::string::trim as js_trim;

/// The elements of the label subset.
pub const ELEMENTS: &[&str] = &[
    "b", "strong", "i", "em", "code", "u", "ins", "s", "strike", "del", "sup", "sub", "span", "br", "p", "a", "img",
];

/// The known element names (lower case, sorted): the WHATWG HTML
/// elements, obsolete ones included (every name html5ever's tree builder
/// or tokenizer treats specially is one), and every name of DOMPurify
/// 3.4.17's element lists (`html`, `svg`, `svgFilters`, `svgDisallowed`,
/// `mathMl`, `mathMlDisallowed`) and of its `FORBID_CONTENTS`. Content
/// MathML (`apply`, `ci`, `plus`, …) is not listed: browsers do not
/// implement it and DOMPurify does not know it, so it is unknown there too.
/// DOMPurify's `svg` list also holds the attribute names `enterkeyhint`,
/// `exportparts`, `inputmode` and `part` (so it removes such elements):
/// they are listed, and fail.
///
/// A known element outside [`ELEMENTS`] fails; any other name (a typo, a
/// custom element such as `x-y`) is unwrapped as DOMPurify unwraps an
/// element it does not allow: the element and its attributes are dropped,
/// its children are kept (DOMPurify's `KEEP_CONTENT`; none of its
/// `FORBID_CONTENTS` names is unknown, and custom elements are not allowed
/// by Mermaid's configuration).
pub(crate) const KNOWN_ELEMENTS: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "altglyph",
    "altglyphdef",
    "altglyphitem",
    "animate",
    "animatecolor",
    "animatemotion",
    "animatetransform",
    "annotation",
    "annotation-xml",
    "applet",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "base",
    "basefont",
    "bdi",
    "bdo",
    "bgsound",
    "big",
    "blink",
    "blockquote",
    "body",
    "br",
    "button",
    "canvas",
    "caption",
    "center",
    "circle",
    "cite",
    "clippath",
    "code",
    "col",
    "colgroup",
    "color-profile",
    "content",
    "cursor",
    "data",
    "datalist",
    "dd",
    "decorator",
    "defs",
    "del",
    "desc",
    "details",
    "dfn",
    "dialog",
    "dir",
    "discard",
    "div",
    "dl",
    "dt",
    "element",
    "ellipse",
    "em",
    "embed",
    "enterkeyhint",
    "exportparts",
    "feblend",
    "fecolormatrix",
    "fecomponenttransfer",
    "fecomposite",
    "feconvolvematrix",
    "fediffuselighting",
    "fedisplacementmap",
    "fedistantlight",
    "fedropshadow",
    "feflood",
    "fefunca",
    "fefuncb",
    "fefuncg",
    "fefuncr",
    "fegaussianblur",
    "feimage",
    "femerge",
    "femergenode",
    "femorphology",
    "feoffset",
    "fepointlight",
    "fespecularlighting",
    "fespotlight",
    "fetile",
    "feturbulence",
    "fieldset",
    "figcaption",
    "figure",
    "filter",
    "font",
    "font-face",
    "font-face-format",
    "font-face-name",
    "font-face-src",
    "font-face-uri",
    "footer",
    "foreignobject",
    "form",
    "frame",
    "frameset",
    "g",
    "glyph",
    "glyphref",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hatch",
    "hatchpath",
    "head",
    "header",
    "hgroup",
    "hkern",
    "hr",
    "html",
    "i",
    "iframe",
    "image",
    "img",
    "input",
    "inputmode",
    "ins",
    "isindex",
    "kbd",
    "keygen",
    "label",
    "legend",
    "li",
    "line",
    "lineargradient",
    "link",
    "listing",
    "maction",
    "main",
    "maligngroup",
    "malignmark",
    "map",
    "mark",
    "marker",
    "marquee",
    "mask",
    "math",
    "menclose",
    "menu",
    "menuitem",
    "merror",
    "mesh",
    "meshgradient",
    "meshpatch",
    "meshrow",
    "meta",
    "metadata",
    "meter",
    "mfenced",
    "mfrac",
    "mglyph",
    "mi",
    "missing-glyph",
    "mlabeledtr",
    "mlongdiv",
    "mmultiscripts",
    "mn",
    "mo",
    "mover",
    "mpadded",
    "mpath",
    "mphantom",
    "mprescripts",
    "mroot",
    "mrow",
    "ms",
    "mscarries",
    "mscarry",
    "msgroup",
    "msline",
    "mspace",
    "msqrt",
    "msrow",
    "mstack",
    "mstyle",
    "msub",
    "msubsup",
    "msup",
    "mtable",
    "mtd",
    "mtext",
    "mtr",
    "multicol",
    "munder",
    "munderover",
    "nav",
    "nextid",
    "nobr",
    "noembed",
    "noframes",
    "none",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "param",
    "part",
    "path",
    "pattern",
    "picture",
    "plaintext",
    "polygon",
    "polyline",
    "pre",
    "progress",
    "q",
    "radialgradient",
    "rb",
    "rect",
    "rp",
    "rt",
    "rtc",
    "ruby",
    "s",
    "samp",
    "script",
    "search",
    "section",
    "select",
    "selectedcontent",
    "semantics",
    "set",
    "shadow",
    "slot",
    "small",
    "solidcolor",
    "source",
    "spacer",
    "span",
    "stop",
    "strike",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "svg",
    "switch",
    "symbol",
    "table",
    "tbody",
    "td",
    "template",
    "text",
    "textarea",
    "textpath",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "tref",
    "tspan",
    "tt",
    "u",
    "ul",
    "unknown",
    "use",
    "var",
    "video",
    "view",
    "vkern",
    "wbr",
    "xmp",
];

/// DOMPurify's `FORBID_CONTENTS`: elements it removes with their
/// content. All are in `KNOWN_ELEMENTS`, so they fail here.
pub const FORBID_CONTENTS: &[&str] = &[
    "annotation-xml",
    "audio",
    "colgroup",
    "desc",
    "foreignobject",
    "head",
    "iframe",
    "math",
    "mi",
    "mn",
    "mo",
    "ms",
    "mtext",
    "noembed",
    "noframes",
    "noscript",
    "plaintext",
    "script",
    "selectedcontent",
    "style",
    "svg",
    "template",
    "thead",
    "title",
    "video",
    "xmp",
];

/// Whether `name` (a tag name as the tokenizer gives it, ASCII lower case)
/// is unknown: neither an HTML, SVG nor MathML element name
/// (`KNOWN_ELEMENTS`).
pub(crate) fn is_unknown_element(name: &str) -> bool {
    KNOWN_ELEMENTS.binary_search(&name).is_err()
}

/// The style properties a label element may set: paint (`color`,
/// backgrounds) and a paragraph's line height and vertical margins (the
/// measurers check the values further). Custom properties (`--x`) are
/// allowed too: nothing reads them.
pub(crate) const STYLE_PROPERTIES: &[&str] = &["color", "background", "background-color", "line-height", "margin-top", "margin-bottom"];

/// Presentational attributes outside the subset that would change how a
/// label looks: rejected rather than removed.
pub(crate) const PRESENTATIONAL: &[&str] = &[
    "hidden",
    "align",
    "valign",
    "width",
    "height",
    "bgcolor",
    "color",
    "face",
    "size",
    "border",
    "nowrap",
    "background",
    "clear",
];

/// The deepest element nesting a label may have.
pub const MAX_DEPTH: usize = 32;

/// The longest label markup (in bytes) the sanitizer parses: above what a
/// label of the engine's longest source (1 MiB) becomes once entity
/// placeholders (up to four times their source) are encoded.
pub(crate) const MAX_MARKUP_BYTES: usize = 8 << 20;

/// The most tags (start and end) label markup may have.
pub(crate) const MAX_TAGS: usize = 2048;

/// The most nodes tree construction may create for label markup.
pub(crate) const MAX_NODES: usize = 4 * MAX_TAGS;

/// The label markup `dirty` checked against the subset and serialized
/// (`innerHTML` of the parsed fragment). Text without `<` is returned as
/// it is.
/// Markup beyond a resource bound fails as [`SanitizeError::Bound`].
/// `config` decides the link policy ([`LinkPolicy::of`]).
pub(crate) fn sanitize_markup(dirty: &str, config: &Value) -> Result<String, SanitizeError> {
    if !dirty.contains('<') {
        return Ok(dirty.to_owned());
    }
    if dirty.len() > MAX_MARKUP_BYTES {
        return Err(SanitizeError::Bound(format!(
            "label markup of {} bytes exceeds the limit of {MAX_MARKUP_BYTES}",
            dirty.len()
        )));
    }
    if plain_paragraph(dirty).is_some() {
        // One paragraph of plain text (what a markdown label is): parsed
        // and serialized as written.
        return Ok(dirty.to_owned());
    }
    if let Some(lines) = plain_breaks(dirty) {
        return Ok(lines);
    }
    // A render meets the same markup again (a label measured more than
    // once, a stage that leaves it as it was, repeated labels): within a
    // render (`markup_memo`) the results of this pure function are kept by
    // input, up to `MEMO_BYTES` of inputs and outputs (then dropped
    // together). Never an output as an input: sanitizing it again may
    // change it.
    let cached = MEMO.with(|memo| memo.borrow().as_ref().map(|m| m.entries.get(dirty).cloned()));
    let Some(cached) = cached else {
        return parsed_markup(dirty, config);
    };
    if let Some(result) = cached {
        return result;
    }
    let result = parsed_markup(dirty, config);
    MEMO.with(|memo| {
        if let Some(memo) = memo.borrow_mut().as_mut() {
            let size = dirty.len() + result.as_ref().map_or_else(|e| e.message().len(), String::len);
            if memo.bytes + size > MEMO_BYTES {
                *memo = Memo::default();
            }
            memo.bytes += size;
            memo.entries.insert(dirty.to_owned(), result.clone());
        }
    });
    result
}

/// Runs `f` with [`sanitize_markup`] keeping its results by input, and
/// drops them afterwards (also when `f` panics): one render's labels, which
/// have one link policy, share them, the next render starts afresh. Nested calls share the outer memo.
pub fn markup_memo<R>(f: impl FnOnce() -> R) -> R {
    struct Clear(bool);
    impl Drop for Clear {
        fn drop(&mut self) {
            if self.0 {
                MEMO.with(|memo| *memo.borrow_mut() = None);
            }
        }
    }
    let outer = MEMO.with(|memo| {
        let mut memo = memo.borrow_mut();
        let outer = memo.is_some();
        memo.get_or_insert_with(Memo::default);
        outer
    });
    let _clear = Clear(!outer);
    f()
}

/// The bytes of inputs and outputs [`sanitize_markup`] keeps in a render.
const MEMO_BYTES: usize = 4 << 20;

/// [`sanitize_markup`]'s results by input.
#[derive(Default)]
struct Memo {
    entries: std::collections::HashMap<String, Result<String, SanitizeError>>,
    bytes: usize,
}

thread_local! {
    static MEMO: std::cell::RefCell<Option<Memo>> = const { std::cell::RefCell::new(None) };
}

/// [`sanitize_markup`] through the parser.
fn parsed_markup(dirty: &str, config: &Value) -> Result<String, SanitizeError> {
    let fail = |why| failure(why, dirty);
    // Parsed as a document, as Mermaid's DOMPurify call parses it: a stray
    // `</p>` before any content is ignored there (a fragment would get an
    // empty paragraph). The leading `[\r\n\t ]+` the parser drops before
    // `<body>` is kept, as DOMPurify keeps it.
    let leading = dirty.find(|c| !matches!(c, '\r' | '\n' | '\t' | ' ')).unwrap_or(dirty.len());
    // The gate's tag checks read the parse's own tokens: with every tag of
    // the subset or unknown, and no comment, doctype or NUL, the tree
    // builder changed no tokenizer state (every name it treats so is
    // known and outside the subset), so they are the gate's tokens. Any
    // other tally, or a parse stopped early, runs the gate on its own,
    // before the parse's error, as the checks always ran first.
    let (parsed, tally) = Tree::parse_document_tallied(dirty, MAX_NODES, |name| ELEMENTS.contains(&name) || is_unknown_element(name));
    if !tally.is_some_and(|t| t.clean && t.tags <= MAX_TAGS) {
        gate_tags(dirty).map_err(fail)?;
    }
    gate_references(dirty).map_err(|why| fail(why.into()))?;
    // The parse fails only at the node bound.
    let mut tree = parsed.map_err(|why| fail(SanitizeError::Bound(why)))?;
    let body = tree.body().ok_or_else(|| fail("a document without a body".to_owned().into()))?;
    clean(&mut tree, body, config).map_err(|why| fail(why.into()))?;
    Ok(format!("{}{}", &dirty[..leading], tree.inner_html(body)))
}

/// The failure of [`parsed_markup`] for `dirty`, from the reason `why`
/// (of its kind).
fn failure(why: SanitizeError, dirty: &str) -> SanitizeError {
    match why {
        SanitizeError::Unsupported(why) => SanitizeError::Unsupported(format!("unsupported markup ({why}) in label {dirty:?}")),
        SanitizeError::Bound(why) => SanitizeError::Bound(format!("label markup beyond the sanitizer's bounds ({why}) in label {dirty:?}")),
    }
}

/// The only text node of an unadorned paragraph that the HTML fragment
/// parser reads and serializes unchanged.
pub fn plain_paragraph(markup: &str) -> Option<&str> {
    markup.strip_prefix("<p>")?.strip_suffix("</p>").filter(|text| plain_text(text))
}

/// Plain text lines ([`plain_text`]) separated by `<br>` or `<br/>`
/// (what a label with line breaks becomes), serialized as the parser and
/// `innerHTML` would: each break as `<br>`, the text unchanged (the white
/// space the document parser drops before the body is put back, as
/// [`parsed_markup`] does). `None` for anything else, also beyond
/// `MAX_TAGS` breaks.
fn plain_breaks(markup: &str) -> Option<String> {
    let mut pieces = markup.split('<');
    let first = pieces.next()?;
    if !plain_text(first) {
        return None;
    }
    let mut out = String::with_capacity(markup.len());
    out.push_str(first);
    for (count, piece) in pieces.enumerate() {
        let text = piece.strip_prefix("br>").or_else(|| piece.strip_prefix("br/>"))?;
        if count >= MAX_TAGS || !plain_text(text) {
            return None;
        }
        out.push_str("<br>");
        out.push_str(text);
    }
    Some(out)
}

/// Text that the HTML parser reads as one text node, [`clean`] accepts
/// and `innerHTML` writes back unchanged: XML characters only, no markup
/// or character references (`<`, `&`), nothing the serializer escapes
/// (`>`, U+00A0), and no carriage return (read as a line feed), other
/// control character than tab and line feed, or DEL.
fn plain_text(text: &str) -> bool {
    text.chars()
        .all(|c| super::entities::xml_char(c) && !matches!(c, '<' | '>' | '&' | '\r' | '\u{7f}' | '\u{a0}') && (c >= ' ' || matches!(c, '\t' | '\n')))
}

/// The token gate: at most `MAX_TAGS` tags, of [`ELEMENTS`] or unknown
/// names only (unknown names do not change the tokenizer state), no
/// comments, doctypes or NUL characters, and named character references
/// in text and in every attribute value of elements that remain (also of
/// attributes the sanitizer then removes, such as `onclick`) only exact
/// (`&name;`) or plain text (a prefix match such as `&notanentity;` or a
/// legacy reference without `;` decodes differently in text and in
/// attribute values).
#[cfg(test)]
fn gate(dirty: &str) -> Result<(), SanitizeError> {
    gate_tags(dirty)?;
    Ok(gate_references(dirty)?)
}

/// [`gate`]'s checks of the tags (their count a bound), comments,
/// doctypes and NULs.
fn gate_tags(dirty: &str) -> Result<(), SanitizeError> {
    let tokens = tokens(dirty);
    let tags = tokens.iter().filter(|t| matches!(t, Token::Start(_) | Token::End(_))).count();
    if tags > MAX_TAGS {
        return Err(SanitizeError::Bound(format!("{tags} tags, more than {MAX_TAGS}")));
    }
    for token in tokens {
        match token {
            Token::Start(name) | Token::End(name) if !ELEMENTS.contains(&name.as_str()) && !is_unknown_element(&name) => {
                return Err(format!("element {name}").into());
            }
            Token::Comment => return Err("comment or bogus tag".to_owned().into()),
            Token::Doctype => return Err("doctype".to_owned().into()),
            Token::Null => return Err("NUL".to_owned().into()),
            _ => {}
        }
    }
    Ok(())
}

/// [`gate`]'s checks of the character references.
fn gate_references(dirty: &str) -> Result<(), String> {
    // Only references in text and in the attribute values of elements that
    // remain must pass (`onclick` included, though it is removed later); a
    // name, an end tag's attribute, a dropped duplicate or an unwrapped
    // element's attribute decodes into nothing kept. The contexts are found
    // once, only for a reference that fails.
    let mut contexts = None;
    let mut terminated_name = String::new();
    let mut rest = dirty;
    let mut index = 0;
    while let Some(i) = rest.find('&') {
        rest = &rest[i + 1..];
        index += 1;
        let len = rest.bytes().take_while(u8::is_ascii_alphanumeric).count();
        if len == 0 {
            continue;
        }
        let name = &rest[..len];
        let terminated = rest.as_bytes().get(len) == Some(&b';');
        // Test the complete spelling even when its semicolon is missing:
        // the gate rejects an unterminated known name, including non-legacy ones.
        let spelling = if terminated {
            &rest[..=len]
        } else {
            terminated_name.clear();
            terminated_name.push_str(name);
            terminated_name.push(';');
            &terminated_name
        };
        if super::entities::named_reference(spelling).is_none_or(|(consumed, ..)| terminated && consumed == spelling.len()) {
            continue;
        }
        let contexts = match &mut contexts {
            Some(c) => c,
            None => contexts.insert(ampersand_contexts(dirty, |tag| !is_unknown_element(tag))?),
        };
        let kept = match contexts.get(index - 1) {
            Some(Ampersand::Text) => true,
            Some(Ampersand::Attribute { kept }) => *kept,
            Some(Ampersand::Other) => false,
            None => return Err("an ampersand the tokenizer did not place".into()),
        };
        if kept {
            return Err(format!("character reference &{name}"));
        }
    }
    Ok(())
}

/// Checks every node under `root` (iteratively: the nesting is bounded
/// here, before any recursive consumer walks the tree), unwraps elements
/// of unknown names (their children take their place, at their depth) and
/// replaces each remaining element's attributes by their checked values.
fn clean(tree: &mut Tree, root: NodeId, config: &Value) -> Result<(), String> {
    let mut stack: Vec<(NodeId, usize)> = tree.nodes[root].children.iter().map(|&c| (c, 1)).collect();
    while let Some((id, depth)) = stack.pop() {
        let element = match &tree.nodes[id].kind {
            // Controls in text pass: the SVG output and the measurement
            // read them as U+FFFD.
            Kind::Text(_) => continue,
            Kind::Element(e) => e,
            Kind::Comment(_) => return Err("comment".into()),
            _ => return Err("a non-element node".into()),
        };
        let html = element.html && element.template.is_none();
        if html && is_unknown_element(&element.name) {
            let children = unwrap_element(tree, id)?;
            stack.extend(children.into_iter().map(|c| (c, depth)));
            continue;
        }
        if !(html && ELEMENTS.contains(&element.name.as_str())) {
            return Err(format!("element {}", element.name));
        }
        if depth > MAX_DEPTH {
            return Err(format!("nesting deeper than {MAX_DEPTH} elements"));
        }
        let tag = element.name.clone();
        let mut attrs = vec![];
        // A value outside its rules is dropped, never a failure: Mermaid 13
        // reads past a drawn tag's attributes.
        for (name, value) in &element.attrs {
            if xml_text(value).is_err() {
                continue;
            }
            if let Ok(Some(value)) = attribute(&tag, name, js_trim(value), config) {
                attrs.push((name.clone(), value));
            }
        }
        if let Some(e) = tree.element_mut(id) {
            e.attrs = attrs;
        }
        stack.extend(tree.nodes[id].children.iter().map(|&c| (c, depth + 1)));
    }
    Ok(())
}

/// Replaces element `id` by its children in its parent and returns them.
fn unwrap_element(tree: &mut Tree, id: NodeId) -> Result<Vec<NodeId>, String> {
    let parent = tree.nodes[id].parent.ok_or("an unwrapped element without a parent")?;
    let index = tree.nodes[parent]
        .children
        .iter()
        .position(|&c| c == id)
        .ok_or("an unwrapped element its parent does not hold")?;
    let children = std::mem::take(&mut tree.nodes[id].children);
    for &c in &children {
        tree.nodes[c].parent = Some(parent);
    }
    tree.nodes[id].parent = None;
    tree.nodes[parent].children.splice(index..=index, children.iter().copied());
    Ok(children)
}

/// Text the SVG can hold: XML characters only (a reference such as
/// `&#1;` decodes to a control character XML does not allow).
fn xml_text(text: &str) -> Result<(), String> {
    match text.chars().find(|&c| !super::entities::xml_char(c)) {
        Some(c) => Err(format!("the character U+{:04X}", u32::from(c))),
        None => Ok(()),
    }
}

/// The checked value of attribute `name` on element `tag`: `None` when
/// the attribute is removed (outside the subset, or a link the policy
/// refuses); an error for a subset value outside its rules or a
/// `PRESENTATIONAL` attribute.
fn attribute(tag: &str, name: &str, value: &str, config: &Value) -> Result<Option<String>, String> {
    let keep = |ok: bool| {
        if ok {
            Ok(Some(value.to_owned()))
        } else {
            Err(format!("attribute {name}={value:?} on {tag}"))
        }
    };
    match (tag, name) {
        (_, "title") => keep(true),
        (_, "class") => keep(value.split_ascii_whitespace().all(identifier)),
        (_, "id") => keep(value.is_empty() || identifier(value)),
        (_, "style") => {
            check_style(value)?;
            keep(true)
        }
        (_, "dir") => keep(["ltr", "rtl", "auto"].iter().any(|d| value.eq_ignore_ascii_case(d))),
        (_, "lang") => keep(value.len() <= 35 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')),
        (_, n) if is_data_attribute(n) || is_aria_attribute(n) => keep(true),
        // DOMPurify keeps `data:` URIs on images (`DATA_URI_TAGS`); here
        // an allowlist of raster image types only (no SVG: no markup
        // reaches the output). Its value checks still apply, the link
        // policy does not.
        ("img", "src") if data_image(value) => super::sanitize::purified_attribute_value("src", value),
        // `linkSchemes` is for links, not images.
        ("a", "href") => Ok(super::sanitize::checked_link_under(value, LinkPolicy::of(config))),
        ("img", "src") => Ok(super::sanitize::checked_link(value)),
        ("a", "target") => keep(["_blank", "_self", "_parent", "_top"].iter().any(|t| value.eq_ignore_ascii_case(t))),
        ("img", "alt") => keep(true),
        ("img", "width" | "height") => keep(dimension(value)),
        (_, n) if PRESENTATIONAL.contains(&n) => Err(format!("attribute {name} on {tag}")),
        _ => Ok(None),
    }
}

/// A raster `data:image/…` URI: one of `RASTER_TYPES` (any case), as a
/// browser's URL parser reads it (leading whitespace trimmed; tabs and line
/// breaks anywhere removed, so `s<TAB>vg+xml` is SVG and refused).
pub fn data_image(value: &str) -> bool {
    let v: String = value
        .trim_start_matches(|c: char| c.is_ascii_whitespace())
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect::<String>()
        .to_ascii_lowercase();
    v.strip_prefix("data:image/").is_some_and(|rest| {
        RASTER_TYPES
            .iter()
            .any(|t| rest.strip_prefix(t).is_some_and(|after| after.starts_with([';', ','])))
    })
}

/// The `image/*` subtypes a label's `data:` image may have (an allowlist:
/// no SVG, no markup).
const RASTER_TYPES: &[&str] = &["png", "jpeg", "jpg", "gif", "webp", "avif", "bmp", "x-icon", "vnd.microsoft.icon"];

/// A class name or id: a CSS identifier in ASCII (`-?[_a-zA-Z][_a-zA-Z0-9-]*`).
fn identifier(s: &str) -> bool {
    let s = s.strip_prefix('-').unwrap_or(s);
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c == '_' || c.is_ascii_alphabetic()) && chars.all(|c| c == '_' || c == '-' || c.is_ascii_alphanumeric())
}

/// An image dimension: a non-negative decimal number, optionally `px` or `%`.
fn dimension(s: &str) -> bool {
    let s = s.strip_suffix("px").or_else(|| s.strip_suffix('%')).unwrap_or(s);
    let mut parts = s.splitn(2, '.');
    let int = parts.next().unwrap_or("");
    let frac = parts.next();
    s.len() <= 16
        && (!int.is_empty() || frac.is_some_and(|f| !f.is_empty()))
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.is_none_or(|f| f.chars().all(|c| c.is_ascii_digit()))
}

/// An inline `style`: declarations of `STYLE_PROPERTIES` (or custom
/// properties; empty values are skipped) whose values hold only numbers, lengths, percentages,
/// identifiers, hash colours and colour functions
/// ([`is_colour`](super::style_attribute::is_colour)). `url()`,
/// `expression()`, `image-set()`, `var()`, strings, at-rules and blocks
/// fail.
fn check_style(style: &str) -> Result<(), String> {
    for d in declarations(style)? {
        // An empty value is invalid CSS: dropped, it sets nothing.
        if d.value.is_empty() {
            continue;
        }
        if !d.name.starts_with("--") && !STYLE_PROPERTIES.contains(&d.name.as_str()) {
            return Err(format!("style property {}", d.name));
        }
        let plain = d.value.iter().all(|c| match c {
            Component::Number(_) | Component::Dimension(..) | Component::Percentage(_) | Component::Ident(_) | Component::Hash(_) => true,
            Component::Function(..) => true,
            Component::Comma | Component::Delim(_) | Component::Other => false,
        }) && functions_are_colours(&d.source);
        if !plain {
            return Err(format!("style value {}: {}", d.name, d.source));
        }
    }
    Ok(())
}

/// `data-` followed by name characters (`[-\w.·-￿]+`).
fn is_data_attribute(name: &str) -> bool {
    name.strip_prefix("data-").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .chars()
                .all(|c| c == '-' || c == '.' || c == '_' || c.is_ascii_alphanumeric() || c >= '\u{b7}')
    })
}

/// `aria-` followed by `[-\w]+`.
fn is_aria_attribute(name: &str) -> bool {
    name.strip_prefix("aria-")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c == '-' || c == '_' || c.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests;

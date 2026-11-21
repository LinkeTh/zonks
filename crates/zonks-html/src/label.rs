//! The label markup sanitizer: an explicit allowlist for the label subset.
//!
//! Labels are drawn as native SVG text, never as HTML, so the sanitizer
//! does not emulate a browser library: it parses the markup with html5ever
//! ([`super::html_tree`]), checks every node against the subset and
//! returns the tree serialized. Known elements outside the subset,
//! presentational attributes that would change the rendering
//! ([`PRESENTATIONAL`]) and subset attributes with values outside their
//! rules fail explicitly. Elements of unknown names ([`KNOWN_ELEMENTS`])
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
//!   `style` (per-property allowlist [`STYLE_PROPERTIES`], values of
//!   numbers, lengths, identifiers, hash colours and colour functions
//!   only), `dir` (`ltr`, `rtl`, `auto`), `lang` (a language tag),
//!   `data-*` and `aria-*` (text);
//! - on `a`: `href` (the link policy, [`super::sanitize::checked_link`];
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
//! [`MAX_MARKUP_BYTES`] or with more than [`MAX_TAGS`] tags fails in the
//! gate, and tree construction stops with an error once it has created
//! [`MAX_NODES`] nodes (misnested formatting elements are reconstructed
//! in every later paragraph, so a tree can outgrow its source).
use super::html_tree::{Ampersand, Kind, NodeId, Token, Tree, ampersand_contexts, tokens};
use super::style_attribute::{Component, declarations};
use zonks_num::string::trim as js_trim;

/// The elements of the label subset.
pub const ELEMENTS: &[&str] = &[
    "b", "strong", "i", "em", "code", "u", "s", "del", "sup", "sub", "span", "br", "p", "a", "img",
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
pub const KNOWN_ELEMENTS: &[&str] = &[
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
/// content. All are in [`KNOWN_ELEMENTS`], so they fail here.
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
/// ([`KNOWN_ELEMENTS`]).
pub fn is_unknown_element(name: &str) -> bool {
    KNOWN_ELEMENTS.binary_search(&name).is_err()
}

/// The style properties a label element may set: paint (`color`,
/// backgrounds) and a paragraph's line height and vertical margins (the
/// measurers check the values further). Custom properties (`--x`) are
/// allowed too: nothing reads them.
pub const STYLE_PROPERTIES: &[&str] = &["color", "background", "background-color", "line-height", "margin-top", "margin-bottom"];

/// Presentational attributes outside the subset that would change how a
/// label looks: rejected rather than removed.
pub const PRESENTATIONAL: &[&str] = &[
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
pub const MAX_MARKUP_BYTES: usize = 8 << 20;

/// The most tags (start and end) label markup may have.
pub const MAX_TAGS: usize = 2048;

/// The most nodes tree construction may create for label markup.
pub const MAX_NODES: usize = 4 * MAX_TAGS;

/// The label markup `dirty` checked against the subset and serialized
/// (`innerHTML` of the parsed fragment). Text without `<` is returned as
/// it is.
pub fn sanitize_markup(dirty: &str) -> Result<String, String> {
    if !dirty.contains('<') {
        return Ok(dirty.to_owned());
    }
    if dirty.len() > MAX_MARKUP_BYTES {
        return Err(format!("label markup of {} bytes exceeds the limit of {MAX_MARKUP_BYTES}", dirty.len()));
    }
    if dirty
        .strip_prefix("<p>")
        .and_then(|rest| rest.strip_suffix("</p>"))
        .is_some_and(plain_text)
    {
        // One paragraph of plain text (what a markdown label is): parsed
        // and serialized as written.
        return Ok(dirty.to_owned());
    }
    parsed_markup(dirty)
}

/// [`sanitize_markup`] through the parser.
fn parsed_markup(dirty: &str) -> Result<String, String> {
    let fail = |why: String| format!("unsupported markup ({why}) in label {dirty:?}");
    gate(dirty).map_err(fail)?;
    // Parsed as a document, as Mermaid's DOMPurify call parses it: a stray
    // `</p>` before any content is ignored there (a fragment would get an
    // empty paragraph). The leading `[\r\n\t ]+` the parser drops before
    // `<body>` is kept, as DOMPurify keeps it.
    let leading = dirty.find(|c| !matches!(c, '\r' | '\n' | '\t' | ' ')).unwrap_or(dirty.len());
    let mut tree = Tree::parse_document_bounded(dirty, MAX_NODES).map_err(fail)?;
    let body = tree.body().ok_or_else(|| fail("a document without a body".into()))?;
    clean(&mut tree, body).map_err(fail)?;
    Ok(format!("{}{}", &dirty[..leading], tree.inner_html(body)))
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

/// The token gate: at most [`MAX_TAGS`] tags, of [`ELEMENTS`] or unknown
/// names only (unknown names do not change the tokenizer state), no
/// comments, doctypes or NUL characters, and named character references
/// in text and in every attribute value of elements that remain (also of
/// attributes the sanitizer then removes, such as `onclick`) only exact
/// (`&name;`) or plain text (a prefix match such as `&notanentity;` or a
/// legacy reference without `;` decodes differently in text and in
/// attribute values).
fn gate(dirty: &str) -> Result<(), String> {
    let tokens = tokens(dirty);
    let tags = tokens.iter().filter(|t| matches!(t, Token::Start(_) | Token::End(_))).count();
    if tags > MAX_TAGS {
        return Err(format!("{tags} tags, more than {MAX_TAGS}"));
    }
    for token in tokens {
        match token {
            Token::Start(name) | Token::End(name) if !ELEMENTS.contains(&name.as_str()) && !is_unknown_element(&name) => {
                return Err(format!("element {name}"));
            }
            Token::Comment => return Err("comment or bogus tag".into()),
            Token::Doctype => return Err("doctype".into()),
            Token::Null => return Err("NUL".into()),
            _ => {}
        }
    }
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
fn clean(tree: &mut Tree, root: NodeId) -> Result<(), String> {
    let mut stack: Vec<(NodeId, usize)> = tree.nodes[root].children.iter().map(|&c| (c, 1)).collect();
    while let Some((id, depth)) = stack.pop() {
        let element = match &tree.nodes[id].kind {
            Kind::Text(text) => {
                xml_text(text)?;
                continue;
            }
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
        for (name, value) in &element.attrs {
            xml_text(value)?;
            if let Some(value) = attribute(&tag, name, js_trim(value))? {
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
/// [`PRESENTATIONAL`] attribute.
fn attribute(tag: &str, name: &str, value: &str) -> Result<Option<String>, String> {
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
        ("a", "href") | ("img", "src") => Ok(super::sanitize::checked_link(value)),
        ("a", "target") => keep(["_blank", "_self", "_parent", "_top"].iter().any(|t| value.eq_ignore_ascii_case(t))),
        ("img", "alt") => keep(true),
        ("img", "width" | "height") => keep(dimension(value)),
        (_, n) if PRESENTATIONAL.contains(&n) => Err(format!("attribute {name} on {tag}")),
        _ => Ok(None),
    }
}

/// A raster `data:image/…` URI: one of [`RASTER_TYPES`] (any case), as a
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

/// An inline `style`: declarations of [`STYLE_PROPERTIES`] (or custom
/// properties; empty values are skipped) whose values hold only numbers, lengths, percentages,
/// identifiers, hash colours and the colour functions `rgb`, `rgba`,
/// `hsl`, `hsla`. `url()`, `expression()`, `image-set()`, `var()`, strings,
/// at-rules and blocks fail.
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
            Component::Function(f, arguments) => colour_function(f, arguments),
            Component::Comma | Component::Delim(_) | Component::Other => false,
        });
        if !plain {
            return Err(format!("style value {}: {}", d.name, d.source));
        }
    }
    Ok(())
}

/// A colour function call whose arguments follow its grammar: `rgb`/`rgba`
/// with three numbers or three percentages separated by commas, or three
/// numbers or percentages separated by spaces; `hsl`/`hsla` with a hue (a
/// number or an angle) and two percentages separated by commas, or a hue
/// and two numbers or percentages separated by spaces; an optional alpha
/// (a number or percentage) after a fourth comma or a `/`. Identifiers
/// (`none`, relative colours), nested functions, strings and blocks fail.
fn colour_function(name: &str, arguments: &[Component]) -> bool {
    let finite = |c: &Component| match c {
        Component::Number(n) | Component::Percentage(n) | Component::Dimension(n, _) => n.is_finite(),
        _ => false,
    };
    let number = |c: &Component| matches!(c, Component::Number(_)) && finite(c);
    let percentage = |c: &Component| matches!(c, Component::Percentage(_)) && finite(c);
    let number_or_percentage = |c: &Component| number(c) || percentage(c);
    let hue = |c: &Component| {
        number(c)
            || matches!(c, Component::Dimension(_, unit)
                if matches!(unit.as_str(), "deg" | "grad" | "rad" | "turn"))
                && finite(c)
    };
    let hsl = match name {
        "rgb" | "rgba" => false,
        "hsl" | "hsla" => true,
        _ => return false,
    };
    let (channels, alpha) = if arguments.contains(&Component::Comma) {
        // Legacy syntax: `a, b, c[, alpha]`.
        let items: Vec<&[Component]> = arguments.split(|c| *c == Component::Comma).collect();
        if !matches!(items.len(), 3 | 4) || items.iter().any(|i| i.len() != 1) {
            return false;
        }
        let values: Vec<&Component> = items.iter().map(|i| &i[0]).collect();
        let channels_ok = if hsl {
            hue(values[0]) && percentage(values[1]) && percentage(values[2])
        } else {
            values[..3].iter().all(|c| number(c)) || values[..3].iter().all(|c| percentage(c))
        };
        (channels_ok, values.get(3).copied())
    } else {
        // Modern syntax: `a b c[ / alpha]`.
        let (channels, alpha) = match arguments {
            [a, b, c] => ([a, b, c], None),
            [a, b, c, Component::Delim('/'), alpha] => ([a, b, c], Some(alpha)),
            _ => return false,
        };
        let channels_ok = if hsl {
            hue(channels[0]) && channels[1..].iter().all(|c| number_or_percentage(c))
        } else {
            channels.iter().all(|c| number_or_percentage(c))
        };
        (channels_ok, alpha)
    };
    channels && alpha.is_none_or(number_or_percentage)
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

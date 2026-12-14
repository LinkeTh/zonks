//! Native TeX/HTML parsers for MathML labels.
//! Shared semantic and source-sanitized label serialization.
use crate::text::html_tree::{ElementRef, Kind, Tree};
use anyhow::{Context, Result, ensure};
use std::fmt::Write;
use std::sync::LazyLock;

const MATHML: &str = "http://www.w3.org/1998/Math/MathML";

/// Writes `el` as XML; an element without written children self-closes.
fn element(el: ElementRef<'_>, parent_ns: &str, xml: &mut String, depth: usize) -> Result<()> {
    if depth > MAX_MATHML_DEPTH {
        return Err(crate::diagnostics::input_limit(
            "math labels",
            "math label tree depth exceeds native bound",
        ));
    }
    if el.name() == "annotation" {
        return Ok(());
    }
    let value = el.value();
    let ns = value.namespace.as_str();
    ensure!(ns == "http://www.w3.org/1999/xhtml" || ns == MATHML, "unexpected math namespace");
    let escape = crate::svg::escape;
    write!(xml, "<{}", el.name())?;
    if ns != parent_ns {
        write!(xml, " xmlns=\"{}\"", escape(ns))?;
    }
    // Ordered by qualified name, as the serialization always wrote them.
    for (name, val) in value.attrs_by_name() {
        if name != "xmlns" {
            write!(xml, " {name}=\"{}\"", escape(val))?;
        }
    }
    let mut open = false;
    for child in el.children() {
        let child_el = child.element();
        // DOMPurify (Mermaid's sanitizer) removes an HTML element named like a MathML one inside MathML with its
        // content: KaTeX's `\overset`/`\underset`/`\stackrel` wrap `<mover>` in `<mo>`, which HTML parses as HTML.
        // shortcut: every HTML child of MathML is dropped (KaTeX nests only MathML names there).
        if ns == MATHML && child_el.is_some_and(|c| c.value().namespace.as_str() != MATHML) {
            continue;
        }
        if !open && child_el.is_none_or(|c| c.name() != "annotation") {
            xml.push('>');
            open = true;
        }
        match child.kind() {
            Kind::Text(text) => xml.push_str(&escape(text)),
            Kind::Element(_) => element(child_el.expect("an element node"), ns, xml, depth + 1)?,
            _ => anyhow::bail!("unexpected math DOM node"),
        }
    }
    if open {
        write!(xml, "</{}>", el.name())?;
    } else {
        xml.push_str("/>");
    }
    Ok(())
}
/// The deepest recursion of KaTeX's parser (`Settings::max_nesting`, the
/// vendored crate's bound): expressions and groups within each other,
/// macro expansions included. A nested group takes two levels, so about 64
/// groups (or `\sqrt{…}`, `\left…\right`, environments) nest.
pub(crate) const MAX_MATH_NESTING: usize = 128;

/// The deepest MathML tree the labels serialize and lay out. Within the
/// parser's bound KaTeX's trees reach about two levels per parser level
/// (nested `matrix` environments: 257), so this bound only guards the
/// recursion; it never rejects a formula the parser accepts. The parser
/// needs the most stack for such formulas, not the tree walks.
pub(crate) const MAX_MATHML_DEPTH: usize = 4 * MAX_MATH_NESTING;

/// The longest math expression (in bytes) a label may have.
pub(crate) const MAX_MATH_BYTES: usize = 4096;

/// The most nodes the MathML tree of a label may have. Without macros the
/// densest formulas found within [`MAX_MATH_BYTES`] reach about four nodes
/// a byte (`CD` arrows such as `@=`: 16,302; what math layout accepts,
/// accented letters with primes in groups: 10,898), so this bound, twice
/// that, rejects none of them. Macro expansion (`\def`, up to the parser's
/// `max_expand` expansions of a body each) reaches millions of nodes: such
/// formulas fail here as a limit of the input. Math layout bounds rows and
/// tables on its own; trees within this bound lay out in milliseconds.
pub(crate) const MAX_MATHML_NODES: usize = 8 * MAX_MATH_BYTES;

/// The most tokens KaTeX's macro expansions may produce for one label
/// (`Settings::max_expanded_tokens`, the vendored crate's bound). `max_expand`
/// counts expansions, not their size, so `\def` bodies expanded up to that
/// count would build millions of MathML nodes before [`MAX_MATHML_NODES`]
/// rejects them (seconds a label). This bound fails them while expanding,
/// within milliseconds. Built-in macros filling [`MAX_MATH_BYTES`] need at
/// most about 39,000 (`\bmod`, `\TeX`), so this bound, 1.7 times that,
/// rejects none of them.
pub(crate) const MAX_EXPANDED_TOKENS: usize = 2 * MAX_MATHML_NODES;

pub(crate) fn render(tex: &str) -> Result<String> {
    ensure!(!tex.is_empty() && !tex.contains('\0'), "nonempty math expression without NUL required");
    if tex.len() > MAX_MATH_BYTES {
        return Err(crate::diagnostics::input_limit(
            "math labels",
            format!("math expression exceeds {MAX_MATH_BYTES} bytes"),
        ));
    }
    static CONTEXT: LazyLock<katex::KatexContext> = LazyLock::new(katex::KatexContext::default);
    let settings = katex::Settings::builder()
        .display_mode(true)
        .output(katex::OutputFormat::Mathml)
        .throw_on_error(true)
        .max_expand(1000usize)
        .max_nesting(MAX_MATH_NESTING)
        .max_expanded_tokens(MAX_EXPANDED_TOKENS)
        .build();
    // KaTeX's `TooDeeplyNested` and `TooManyExpandedTokens` are limits of
    // the input (`LimitExceeded`).
    let raw = katex::render_to_string(&CONTEXT, tex, &settings)
        .map_err(|err| {
            let message = format!("native math: {err}");
            match *err.kind {
                katex::types::ParseErrorKind::TooDeeplyNested { .. } | katex::types::ParseErrorKind::TooManyExpandedTokens { .. } => {
                    crate::diagnostics::input_limit("math labels", message)
                }
                _ => anyhow::Error::msg(message),
            }
        })?
        .replace('\n', " ");
    let html = Tree::parse_fragment_scripting(
        &format!("<div style=\"display: flex; align-items: center; justify-content: center; white-space: nowrap;\">{raw}</div>"),
        "body",
    );
    if html.nodes.len() > MAX_MATHML_NODES {
        return Err(crate::diagnostics::input_limit("math labels", "math label tree exceeds native bound"));
    }
    let el = html
        .node(html.fragment_root())
        .children()
        .find_map(|n| n.element())
        .context("math label wrapper")?;
    let mut xml = String::new();
    element(el, "", &mut xml, 0)?;
    Ok(xml)
}

#[cfg(test)]
mod tests;

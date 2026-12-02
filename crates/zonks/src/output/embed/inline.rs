//! The stylesheet cascade written into each element's `style` attribute,
//! for consumers that match CSS selectors only partly (rasterizers): every
//! element a rule styles gets the winning declarations of its rules and its
//! own `style` (`var()`s substituted), and the `<style>` elements go.
//! Presentation attributes, inheritance and everything else stay as
//! written; the text is edited in place.
use super::css::{Keep, Sheet, Specified, Vars};
use crate::output::dom::escape_attribute;
use roxmltree::Node;

/// Why [`inline_styles`] fails.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InlineStylesError {
    /// The SVG is not well-formed XML (the parser's message).
    Xml(String),
    /// A stylesheet cannot be resolved: a selector outside the supported
    /// subset, or malformed CSS.
    Css(String),
}

impl std::fmt::Display for InlineStylesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Xml(message) => write!(f, "the SVG is not well-formed XML: {message}"),
            Self::Css(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for InlineStylesError {}

/// `svg` (well-formed XML) with its stylesheet rules resolved into `style`
/// attributes and its `<style>` elements removed. A selector outside the
/// cascade's subset (`css` module) fails, as does malformed CSS.
pub fn inline_styles(svg: &str) -> Result<String, InlineStylesError> {
    let doc = roxmltree::Document::parse(svg).map_err(|e| InlineStylesError::Xml(e.to_string()))?;
    let sheet = Sheet::parse(&doc, Keep::All).map_err(|e| InlineStylesError::Css(format!("{e:#}")))?;
    // Byte ranges of the source and their replacements, in document order.
    let mut edits: Vec<(std::ops::Range<usize>, String)> = vec![];
    visit(svg, doc.root_element(), &sheet, &mut edits);
    let mut out = String::with_capacity(svg.len());
    let mut at = 0;
    for (range, text) in edits {
        out.push_str(&svg[at..range.start]);
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(&svg[at..]);
    Ok(out)
}

/// The edits of `root` and its descendants, in document order (an explicit
/// stack: documents nest deeper than the call stack allows).
fn visit(svg: &str, root: Node, sheet: &Sheet, edits: &mut Vec<(std::ops::Range<usize>, String)>) {
    // Custom properties of visited elements; the stack refers to them by index.
    let mut scopes: Vec<Vars> = vec![Vars::default()];
    let mut stack: Vec<(Node, usize)> = vec![(root, 0)];
    while let Some((node, parent)) = stack.pop() {
        if node.tag_name().name() == "style" {
            edits.push((node.range(), String::new()));
            continue;
        }
        let Specified {
            declarations,
            vars,
            from_rule,
        } = sheet.specified(node, &scopes[parent]);
        let inline = node.attributes().find(|a| a.name() == "style");
        // Only elements a rule styles change, or whose own style reads a var().
        if from_rule || inline.is_some_and(|a| a.value().contains("var(")) {
            let style = declarations
                .iter()
                .map(|(name, value)| format!("{name}: {value}"))
                .collect::<Vec<_>>()
                .join("; ");
            let style = escape_attribute(&style);
            match inline {
                Some(a) => edits.push((a.range_value(), style)),
                None => {
                    // Right after the tag's qualified name as written.
                    let start = node.range().start + 1;
                    let name_len = svg[start..].find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(0);
                    let at = start + name_len;
                    edits.push((at..at, format!(" style=\"{style}\"")));
                }
            }
        }
        let index = scopes.len();
        scopes.push(vars);
        let children: Vec<Node> = node.children().filter(Node::is_element).collect();
        stack.extend(children.into_iter().rev().map(|c| (c, index)));
    }
}

#[cfg(test)]
mod tests;

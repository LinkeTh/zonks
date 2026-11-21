//! The stylesheet cascade written into each element's `style` attribute,
//! for consumers that match CSS selectors only partly (rasterizers): every
//! element a rule styles gets the winning declarations of its rules and its
//! own `style` (`var()`s substituted), and the `<style>` elements go.
//! Presentation attributes, inheritance and everything else stay as
//! written; the text is edited in place.
use super::css::{Sheet, Specified, Vars};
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
    let sheet = Sheet::parse_all(&doc).map_err(|e| InlineStylesError::Css(format!("{e:#}")))?;
    // Byte ranges of the source and their replacements, in document order.
    let mut edits: Vec<(std::ops::Range<usize>, String)> = vec![];
    visit(svg, doc.root_element(), &sheet, &Vars::default(), &mut edits);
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

fn visit(svg: &str, node: Node, sheet: &Sheet, vars: &Vars, edits: &mut Vec<(std::ops::Range<usize>, String)>) {
    if node.tag_name().name() == "style" {
        edits.push((node.range(), String::new()));
        return;
    }
    let Specified {
        declarations,
        vars,
        from_rule,
    } = sheet.specified(node, vars);
    let inline = node.attributes().find(|a| a.name() == "style");
    // Only elements a rule styles change, or whose own style reads a var().
    if from_rule || inline.is_some_and(|a| a.value().contains("var(")) {
        let style = declarations
            .iter()
            .map(|(name, value)| format!("{name}: {value}"))
            .collect::<Vec<_>>()
            .join("; ");
        let style = escape(&style);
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
    for child in node.children().filter(Node::is_element) {
        visit(svg, child, sheet, &vars, edits);
    }
}

/// `text` as an attribute value in either quote (an existing `style` keeps
/// its quotes).
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests;

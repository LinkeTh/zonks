//! Node and edge styles: `styles2String`, label-style checks and the label
//! font settings read from styles.
use crate::diagrams::graph::data::{LayoutEdge, LayoutNode};
use anyhow::{Context, Result, bail, ensure};

/// `isLabelStyle`.
pub(crate) fn is_label_style(key: &str) -> bool {
    matches!(
        key,
        "color"
            | "font-size"
            | "font-family"
            | "font-weight"
            | "font-style"
            | "text-decoration"
            | "text-align"
            | "text-transform"
            | "line-height"
            | "letter-spacing"
            | "word-spacing"
            | "text-shadow"
            | "text-overflow"
            | "white-space"
            | "word-wrap"
            | "word-break"
            | "overflow-wrap"
            | "hyphens"
    )
}

/// `styles2String(node)` over `cssCompiledStyles`, `cssStyles` and the
/// (empty) initial `labelStyle`: a `Map` keyed by the trimmed text before
/// the first `:` (later entries overwrite in place), joined back with
/// ` !important`.
pub(crate) fn styles_to_strings(node: &LayoutNode) -> (String, String) {
    split_styles(node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten()))
}

/// `styles2String(edge)`: `compileStyles` reads the edge's compiled class
/// styles and its `labelStyle` list (the `linkStyle` styles, which the
/// layout data also keeps as `style`).
pub(crate) fn edge_styles_to_strings(edge: &LayoutEdge) -> (String, String) {
    split_styles(edge.css_compiled_styles.iter().chain(&edge.style))
}

/// `compileStyles(node).stylesArray`: each key once, at its first
/// position, with its last value.
pub(super) fn style_map<'a>(styles: impl Iterator<Item = &'a String>) -> Vec<(String, Option<String>)> {
    let mut map: Vec<(String, Option<String>)> = vec![];
    for style in styles {
        let mut parts = style.split(':');
        let key = parts.next().unwrap_or("").trim().to_owned();
        let value = parts.next().map(|v| v.trim().to_owned());
        match map.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => map.push((key, value)),
        }
    }
    map
}

/// `styles2String(node)`'s `borderStyles` (keys containing `stroke`) and
/// `backgroundStyles` (`fill`), each value marked `!important`.
pub(crate) fn border_and_background_styles(node: &LayoutNode) -> (Vec<String>, Vec<String>) {
    let (mut border, mut background) = (vec![], vec![]);
    for (key, value) in style_map(node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten())) {
        if is_label_style(&key) {
            continue;
        }
        let text = format!("{key}:{} !important", value.unwrap_or_default());
        if key.contains("stroke") {
            border.push(text.clone());
        }
        if key == "fill" {
            background.push(text);
        }
    }
    (border, background)
}

/// The label and other styles of a `compileStyles` map, each value
/// marked `!important`.
fn split_styles<'a>(styles: impl Iterator<Item = &'a String>) -> (String, String) {
    let map = style_map(styles);
    let (mut label, mut shape) = (vec![], vec![]);
    for (key, value) in map {
        let text = format!("{key}:{} !important", value.unwrap_or_default());
        if is_label_style(&key) {
            label.push(text);
        } else {
            shape.push(text);
        }
    }
    (label.join(";"), shape.join(";"))
}

/// `attr("style", handleUndefinedAttr(cssStyles))`: the array's
/// `toString()`, absent when undefined.
pub(crate) fn css_style(node: &LayoutNode) -> Option<String> {
    node.css_styles.as_ref().map(|styles| styles.join(","))
}

/// `if (cssStyles) style = cssStyles; if (nodeStyles) style = nodeStyles`.
pub(crate) fn css_then_node_style(node: &LayoutNode) -> Option<String> {
    let (_, node_styles) = styles_to_strings(node);
    if !node_styles.is_empty() {
        Some(node_styles)
    } else {
        node.css_styles.as_ref().map(|styles| styles.join(","))
    }
}

/// The node's label-wide `font-weight` (its span style): bold or not.
pub(super) fn label_bold(node: &LayoutNode) -> Result<bool> {
    // A use-case font's weight applies unless the node's own styles set
    // one (their `!important` inline style wins).
    let configured = node.usecase.as_ref().and_then(|u| u.font.as_ref()).is_some_and(|f| f.2);
    let styles = style_map(node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten()));
    match styles
        .iter()
        // `isLabelStyle` compares keys case-sensitively.
        .find(|(k, _)| k == "font-weight")
        .map(|(_, v)| v.as_deref().unwrap_or(""))
    {
        None => Ok(configured),
        Some("normal" | "400") => Ok(false),
        Some("bold" | "700") => Ok(true),
        Some(other) => bail!("font-weight {other} is not implemented"),
    }
}

/// Whether the node's styles set `font-style: italic` on its label
/// (`normal` is upright; other values are refused).
pub(super) fn label_italic(node: &LayoutNode) -> Result<bool> {
    let styles = style_map(node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten()));
    match styles.iter().find(|(k, _)| k == "font-style").map(|(_, v)| v.as_deref().unwrap_or("")) {
        None | Some("normal") => Ok(false),
        Some("italic") => Ok(true),
        Some(other) => bail!("font-style {other} is not implemented"),
    }
}

/// The node's label-wide `font-size` (its span and `div` style), in pixels.
pub(super) fn label_font_size(node: &LayoutNode) -> Result<Option<f64>> {
    let styles = style_map(node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten()));
    match styles.iter().find(|(k, _)| k == "font-size").map(|(_, v)| v.as_deref().unwrap_or("")) {
        None => Ok(None),
        Some(value) => {
            // Whole pixels only: fractional sizes need Blink's layout
            // rounding of the line height.
            let size = value
                .strip_suffix("px")
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|v| (1..=1000).contains(v))
                .map(f64::from)
                .with_context(|| format!("font-size {value} is not implemented"))?;
            Ok(Some(size))
        }
    }
}

/// Node and edge styles: only paint properties, which change neither the
/// label metrics nor the shape geometry, are supported.
/// Whether the node's own styles set `white-space: nowrap` (on the label
/// span, as class diagram notes do).
pub(super) fn label_nowrap(node: &LayoutNode) -> bool {
    node.css_styles.iter().flatten().any(|s| {
        let mut parts = s.splitn(2, ':');
        parts.next().is_some_and(|k| k.trim() == "white-space") && parts.next().is_some_and(|v| v.trim() == "nowrap")
    })
}

/// The alignment the node's own last `text-align` style gives its label's
/// lines (`left`, as class diagram notes set it, or `start`, or `center`);
/// `None` without one. Other values are refused.
pub(super) fn label_align(node: &LayoutNode) -> Result<Option<crate::output::svg_text::Align>> {
    use crate::output::svg_text::Align;
    let value = node.css_styles.iter().flatten().rev().find_map(|s| {
        let (key, value) = s.split_once(':')?;
        (key.trim() == "text-align").then(|| value.trim().trim_end_matches("!important").trim().to_ascii_lowercase())
    });
    match value.as_deref() {
        None => Ok(None),
        Some("left" | "start") => Ok(Some(Align::Start)),
        Some("center") => Ok(Some(Align::Center)),
        Some(other) => bail!("text-align {other} labels are not implemented"),
    }
}

pub(crate) fn check_label_styles<'a>(styles: impl Iterator<Item = &'a String>) -> Result<()> {
    const PAINT: &[&str] = &[
        "fill",
        "fill-opacity",
        "stroke",
        "stroke-width",
        "stroke-opacity",
        "stroke-dasharray",
        "stroke-dashoffset",
        "stroke-linecap",
        "stroke-linejoin",
        "color",
        "opacity",
        "background",
        "background-color",
        // Corner radii only change how a rect is painted, not its box.
        "rx",
        "ry",
        // Not a CSS property: Chromium ignores it.
        "shape",
        // Mermaid writes it on the SVG shape, where it changes nothing
        // (probed in Mermaid 12.2.0). Safe only while class definitions
        // refuse it (`theme::classes`): a `.cls span` rule would pad labels.
        "padding",
    ];
    for style in styles {
        let key = style.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
        ensure!(
            key.is_empty() || key == "undefined" || PAINT.contains(&key.as_str()),
            "style {key} on measured elements is not implemented"
        );
    }
    Ok(())
}

/// Whether an inline `style` cannot change text metrics: custom
/// properties, empty values (Chromium drops them) and paint-only colours.
pub(super) fn inert_style(style: &str) -> bool {
    crate::text::style_attribute::declarations(style).is_ok_and(|declarations| {
        declarations
            .iter()
            .all(|d| d.name.starts_with("--") || d.value.is_empty() || matches!(d.name.as_str(), "color" | "background" | "background-color"))
    })
}

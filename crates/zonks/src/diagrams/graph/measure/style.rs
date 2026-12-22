//! Node and edge styles: `styles2String` and the label
//! font settings read from styles.
use crate::diagrams::graph::data::{LayoutEdge, LayoutNode};
use anyhow::Result;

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
pub(crate) fn style_map<'a>(styles: impl Iterator<Item = &'a String>) -> Vec<(String, Option<String>)> {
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

/// `compileStyles`' map without the label styles Chromium drops: those a
/// parenthesis a comma split left open takes along in the label's inline
/// style (`color:rgb(1 !important;font-weight:bold !important`), unless
/// a class rule of the stylesheet, where the parenthesis closes, sets
/// them again.
fn label_style_map(node: &LayoutNode) -> Vec<(String, Option<String>)> {
    let styles = || node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten());
    let mut map = style_map(styles());
    if !styles().any(|s| s.contains('(')) {
        return map;
    }
    let (label, _) = styles_to_strings(node);
    let kept = crate::theme::classes::drop_open_parentheses(&label);
    if kept.len() != label.len() {
        let classes = crate::theme::classes::drop_split_values(&node.css_compiled_styles).0;
        let class_keys = classes.iter().filter_map(|d| d.split_once(':'));
        let keys: Vec<&str> = kept
            .split(';')
            .filter_map(|d| d.split_once(':'))
            .chain(class_keys)
            .map(|(k, _)| k.trim())
            .collect();
        map.retain(|(k, _)| !is_label_style(k) || keys.contains(&k.as_str()));
    }
    map
}

/// The node's label-wide computed `font-weight` (its span style; the
/// span's parent has the normal weight, 400).
pub(super) fn label_weight(node: &LayoutNode) -> u16 {
    // A use-case font's weight applies unless the node's own styles set
    // one (their `!important` inline style wins).
    let configured = node.usecase.as_ref().and_then(|u| u.font.as_ref()).map_or(400, |f| f.2);
    let styles = label_style_map(node);
    styles
        .iter()
        // `isLabelStyle` compares keys case-sensitively.
        .find(|(k, _)| k == "font-weight")
        .and_then(|(_, v)| crate::text::fonts::css_font_weight(v.as_deref()?.trim_end_matches("!important"), 400))
        // Absent or unreadable: the configured weight.
        .unwrap_or(configured)
}

/// The node's label-wide `font-family` (its span style), without `!important`.
pub(super) fn label_font_family(node: &LayoutNode) -> Option<String> {
    let styles = label_style_map(node);
    let (_, value) = styles.into_iter().find(|(k, _)| k == "font-family")?;
    let value = value?;
    let value = value.trim_end_matches("!important").trim();
    (!matches!(value, "" | "inherit" | "initial" | "unset")).then(|| value.to_owned())
}

/// Whether the node's styles set `font-style: italic` on its label (any
/// other value is upright).
pub(super) fn label_italic(node: &LayoutNode) -> bool {
    let styles = label_style_map(node);
    styles.iter().any(|(k, v)| k == "font-style" && v.as_deref() == Some("italic"))
}

/// The node's label-wide `font-size` (its span and `div` style), in pixels.
/// Whole pixels are measured as given; fractional pixels (which need
/// Blink's layout rounding of the line height) are measured rounded, other
/// values (`50%`, `2em`) at the inherited size, each with an
/// `unsupported-style` warning.
pub(super) fn label_font_size(node: &LayoutNode) -> Result<Option<f64>> {
    let styles = label_style_map(node);
    let Some(value) = styles.iter().find(|(k, _)| k == "font-size").map(|(_, v)| v.as_deref().unwrap_or("")) else {
        return Ok(None);
    };
    let px = value
        .strip_suffix("px")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| (1.0..=1000.0).contains(v));
    if let Some(whole) = px.filter(|v| v.fract() == 0.0) {
        return Ok(Some(whole));
    }
    let (size, how) = match px {
        Some(v) => (Some(v.round()), format!("measured as {}px", v.round())),
        None => (None, "measured at the inherited size".to_owned()),
    };
    crate::engine::warn(
        crate::engine::WarningKind::UnsupportedStyle,
        format!("node {}: label style `font-size: {value}` is {how}", node.id),
    );
    Ok(size)
}

/// Whether the node's own styles set `white-space: nowrap` (on the label
/// span, as class diagram notes do).
pub(super) fn label_nowrap(node: &LayoutNode) -> bool {
    node.css_styles.iter().flatten().any(|s| {
        let mut parts = s.splitn(2, ':');
        parts.next().is_some_and(|k| k.trim() == "white-space") && parts.next().is_some_and(|v| v.trim() == "nowrap")
    })
}

/// The node's own last `text-align` style (lowercase, without
/// `!important`): `styles2String` keeps only the last one per property.
pub(super) fn label_text_align(node: &LayoutNode) -> Option<String> {
    node.css_styles.iter().flatten().rev().find_map(|s| {
        let (key, value) = s.split_once(':')?;
        (key.trim() == "text-align").then(|| value.trim().trim_end_matches("!important").trim().to_ascii_lowercase())
    })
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

/// Warns once per property for label styles that change the text's
/// metrics but are not measured (`letter-spacing`, say); the label is laid
/// out without them. Node labels (`edge: false`) measure `font-size`,
/// `font-family`, `font-weight`, `font-style: italic` and
/// `white-space: nowrap`; edge labels none of them.
pub(super) fn warn_unmeasured_label_styles<'a>(styles: impl Iterator<Item = &'a String>, edge: bool) {
    for (key, value) in style_map(styles) {
        let value = value.unwrap_or_default();
        let value = value.trim_end_matches("!important").trim();
        let measured = match key.as_str() {
            // Paint only.
            "color" | "text-decoration" | "text-shadow" | "text-overflow" | "text-align" => true,
            _ if matches!(value, "" | "normal" | "none" | "initial" | "inherit" | "unset") => true,
            _ if edge => false,
            "font-size" | "font-family" => true,
            "font-weight" => crate::text::fonts::css_font_weight(value, 400).is_some(),
            "font-style" => value == "italic",
            "white-space" => value == "nowrap",
            _ => false,
        };
        if !measured && is_label_style(&key) {
            ignored_style(&key);
        }
    }
}

/// The `unsupported-style` warning for a label style property.
pub(super) fn ignored_style(name: &str) {
    crate::engine::warn(
        crate::engine::WarningKind::UnsupportedStyle,
        format!("label style `{name}` is not measured; the label is laid out without it"),
    );
}

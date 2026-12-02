//! The marker assets (`insertMarkers`) as tree fragments, and the coloured
//! clones `addEdgeMarker` appends. The assets (`marker_shapes.rs`) stay SVG
//! source; each is parsed once per process, its placeholders filled per
//! render.
use super::edges::ColoredMarker;
use crate::cache::{TextMemo, per_text};
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::sync::{Arc, LazyLock};

/// The theme variables the assets name as `MERMAID_THEME_<name>`.
const THEME_KEYS: [&str; 3] = ["transitionColor", "strokeWidth", "mainBkg"];

/// The marker asset `asset` as a fragment: `MERMAID_THEME_<name>` filled
/// with the theme variable (`${themeVariables.name}`), `MERMAID_NATIVE_ID`
/// with the render id `id` and, with `diagram_type`, Mermaid's
/// `flowchart-v2` with it (`insertMarkers(element, markers, diagramType,
/// id)`), in that order. Mermaid writes a missing, `null`, boolean or
/// object variable as `undefined`, `null`, `true` or `[object Object]`,
/// values a browser rejects (drawing the attribute's default); such an
/// attribute is left out instead.
pub(super) fn marker_assets(asset: &'static str, config: &Value, id: &str, diagram_type: Option<&str>) -> Result<Fragment> {
    let theme: Vec<(String, Option<String>)> = THEME_KEYS
        .iter()
        .map(|key| {
            let value = match config.pointer(&format!("/themeVariables/{key}")) {
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Number(v)) => Some(n(v.as_f64().unwrap_or(f64::NAN))),
                _ => None,
            };
            (format!("MERMAID_THEME_{key}"), value)
        })
        .collect();
    let mut fragment = Fragment::new();
    let Some(nodes) = parsed(asset) else {
        // Not an element tree: parsed again for the error.
        let wrapped = format!("<svg>{asset}</svg>");
        let doc = roxmltree::Document::parse(&wrapped).context("marker asset")?;
        for child in doc.root_element().children() {
            check_asset_node(child)?;
        }
        // Unreachable: the asset is cached as `None` only when one of the
        // checks above fails.
        anyhow::bail!("marker asset check disagrees with its parsed cache");
    };
    for node in nodes.iter() {
        append_asset_node(&mut fragment, Fragment::ROOT, node, &theme, id, diagram_type);
    }
    Ok(fragment)
}

/// A marker asset element: its name, attributes (values unescaped) and
/// child elements.
struct AssetNode {
    name: Box<str>,
    attributes: Vec<(Box<str>, Box<str>)>,
    children: Vec<AssetNode>,
}

/// The asset's elements, parsed once per process (each asset is `'static`
/// text, so its address identifies it); `None` when it is not XML holding
/// un-namespaced elements only.
fn parsed(asset: &'static str) -> Option<Arc<[AssetNode]>> {
    static PARSED: TextMemo<Option<Arc<[AssetNode]>>> = LazyLock::new(Default::default);
    per_text(&PARSED, asset, |asset| {
        let wrapped = format!("<svg>{asset}</svg>");
        let doc = roxmltree::Document::parse(&wrapped).ok()?;
        let roots = doc.root_element().children();
        roots.clone().try_for_each(check_asset_node).ok()?;
        Some(roots.filter(roxmltree::Node::is_element).map(asset_node).collect())
    })
}

/// A checked node ([`check_asset_node`]) as an [`AssetNode`].
fn asset_node(node: roxmltree::Node) -> AssetNode {
    AssetNode {
        name: node.tag_name().name().into(),
        attributes: node.attributes().map(|a| (a.name().into(), a.value().into())).collect(),
        children: node.children().filter(roxmltree::Node::is_element).map(asset_node).collect(),
    }
}

/// Marker assets hold un-namespaced elements separated by optional XML whitespace.
fn check_asset_node(node: roxmltree::Node) -> Result<()> {
    if node.is_text() && node.text().is_some_and(|text| text.trim_ascii().is_empty()) {
        return Ok(());
    }
    ensure!(node.is_element(), "marker assets hold elements only (no text, comments or instructions)");
    ensure!(
        node.tag_name().namespace().is_none(),
        "namespaced marker asset elements are not implemented"
    );
    for a in node.attributes() {
        ensure!(a.namespace().is_none(), "namespaced marker asset attributes are not implemented");
    }
    for child in node.children() {
        check_asset_node(child)?;
    }
    Ok(())
}

/// One parsed asset node appended to `parent`, its attribute values
/// filled ([`marker_assets`]).
fn append_asset_node(dom: &mut Dom, parent: NodeId, node: &AssetNode, theme: &[(String, Option<String>)], id: &str, diagram_type: Option<&str>) {
    let element = dom.append(parent, &node.name);
    'attributes: for (name, value) in &node.attributes {
        // Every placeholder starts with `MERMAID_`.
        if !value.contains("MERMAID_") && diagram_type.is_none_or(|t| t == "flowchart-v2" || !value.contains("flowchart-v2")) {
            dom.attr(element, name, value.to_string());
            continue;
        }
        let mut value = value.to_string();
        for (placeholder, theme_value) in theme {
            if !value.contains(placeholder.as_str()) {
                continue;
            }
            match theme_value {
                Some(v) => value = value.replace(placeholder.as_str(), v),
                None if value == *placeholder => continue 'attributes,
                None => {}
            }
        }
        value = value.replace("MERMAID_NATIVE_ID", id);
        if let Some(diagram_type) = diagram_type {
            value = value.replace("flowchart-v2", diagram_type);
        }
        dom.attr(element, name, value);
    }
    for child in &node.children {
        append_asset_node(dom, element, child, theme, id, diagram_type);
    }
}

/// The clone of `markers`' marker `m.original` (the first marker with that
/// id): the new id, then `stroke` (and `fill` for filled markers) after the
/// attributes of its `path`, `circle` and `line` elements, the colour
/// trimmed (the id keeps the space).
pub(super) fn clone_marker(markers: &Fragment, m: &ColoredMarker) -> Result<Fragment> {
    let original = markers
        .descendants(Fragment::ROOT)
        .into_iter()
        .find(|&node| {
            markers.tag(node) == Some("marker")
                && markers.attr_index(node, "id") == Some(0)
                && markers.get_attr(node, "id") == Some(m.original.as_str())
        })
        .with_context(|| format!("marker {} is not defined", m.original))?;
    let mut clone = Fragment::new();
    let marker = clone.append_copy(Fragment::ROOT, markers, original);
    clone.attr(marker, "id", m.id.as_str());
    let color = m.color.trim_matches(crate::parse::js_space);
    for node in clone.descendants(marker) {
        if !matches!(clone.tag(node), Some("path" | "circle" | "line")) {
            continue;
        }
        for name in ["stroke", "fill"].iter().take(if m.fill { 2 } else { 1 }) {
            ensure!(
                clone.get_attr(node, name).is_none(),
                "coloured markers whose shapes set their own {name} are not implemented"
            );
            clone.attr(node, name, color);
        }
    }
    Ok(clone)
}

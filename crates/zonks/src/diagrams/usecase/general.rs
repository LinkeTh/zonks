//! Use-case diagrams on the shared renderer (`usecaseRenderer.ts` `draw`):
//! the layout data, `render`, `annotateUsecaseElements`,
//! `applyUsecaseFonts` and the viewport.
use super::db::{Data, Edge, Node};
use crate::config::RenderConfig;
use crate::config::zonks_defaults::GRAPH_NODE_WRAP;
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode, UsecaseFields};
use crate::diagrams::graph::general::{self, Front, render_front_dom};
use crate::output::dom::Dom;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// `usecaseDomId(diagramId, modelId)`.
fn dom_id(diagram_id: &str, model_id: &str) -> String {
    let safe = |v: &str| {
        let id = super::generate_dom_id(v);
        id["usecase-".len()..].to_owned()
    };
    format!("usecase-{}-{}", safe(diagram_id), safe(model_id))
}

fn kind(node: &Node) -> &'static str {
    if node.is_group {
        "boundary"
    } else if node.shape.starts_with("usecaseActor") {
        "actor"
    } else if node.shape == "note" {
        "note"
    } else if node.shape == "usecaseJsonTable" {
        "json"
    } else {
        "usecase"
    }
}

/// The `usecase` setting `key` (`actorFontSize`) in pixels: a positive
/// number, also with `px`; the default for any other size (with a warning).
pub(crate) fn font_px(conf: &Value, key: &str) -> f64 {
    let path = format!("usecase.{key}");
    let value = conf.get(key);
    let size = crate::diagrams::px_size(value).unwrap_or_else(|| crate::config::number_or_default(value, &path));
    if size > 0.0 {
        size
    } else {
        crate::config::number_or_default(None, &path)
    }
}

/// The CSS font of a node's label (`.usecase-actor .nodeLabel`,
/// `.usecase-element .nodeLabel`).
fn label_font(node: &Node, conf: &Value) -> Result<Option<(String, f64, u16)>> {
    let prefix = if node.shape.starts_with("usecaseActor") {
        "actor"
    } else if node.css_classes.split(' ').any(|c| c == "usecase-element") {
        "usecase"
    } else {
        return Ok(None);
    };
    // The rule sets the label span's weight (its parent's is normal); an
    // unreadable one is normal.
    let weight = conf[format!("{prefix}FontWeight")]
        .as_str()
        .and_then(|w| crate::text::fonts::css_font_weight(w, 400))
        .unwrap_or(400);
    let family = conf[format!("{prefix}FontFamily")]
        .as_str()
        .with_context(|| format!("usecase.{prefix}FontFamily"))?;
    let size = font_px(conf, &format!("{prefix}FontSize"));
    Ok(Some((family.to_owned(), size, weight)))
}

fn layout_node(node: &Node, conf: &Value) -> Result<LayoutNode> {
    Ok(LayoutNode {
        id: node.id.clone(),
        label: node.label.clone(),
        label_type: node.label_type.to_owned(),
        parent_id: node.parent_id.clone(),
        padding: Value::from(node.padding),
        css_styles: Some(node.css_styles.clone()),
        css_compiled_styles: node.css_compiled_styles.clone(),
        css_classes: node.css_classes.clone(),
        dom_id: Some(node.dom_id.clone()),
        look: Some(node.look.clone()),
        // The icon actor draws its icon itself; its label has none.
        icon: None,
        is_group: node.is_group,
        shape: node.shape.clone(),
        min_width: node.min_width.clone(),
        color_index: node.color_index,
        wrapping_width: Some(node.wrapping_width.clone()),
        usecase: Some(Box::new(UsecaseFields {
            actor_type: node.actor_type.clone(),
            icon: node.icon.clone(),
            business: node.business == Some(true),
            stereotype: node.stereotype.clone(),
            note_target: node.note_target.clone(),
            json_rows: node
                .json_rows
                .as_ref()
                .map(|rows| rows.iter().map(|r| (r.key.clone(), r.accessible_key.clone(), r.value.clone())).collect()),
            boundary_type: node.boundary_type.clone(),
            folded_stereotype: node.has_folded_stereotype,
            font: label_font(node, conf)?,
            kind: kind(node),
            accessible_name: node.accessible_name.clone(),
        })),
        ..LayoutNode::default()
    })
}

fn layout_edge(edge: &Edge) -> LayoutEdge {
    LayoutEdge {
        id: edge.id.clone(),
        is_user_defined_id: edge.is_user_defined_id,
        start: edge.source.clone(),
        end: edge.target.clone(),
        kind: "edge".into(),
        label: edge.label.clone().unwrap_or_default(),
        label_type: edge.label_type.unwrap_or("text").to_owned(),
        label_undefined: edge.label.is_none(),
        thickness: Some("normal".into()),
        minlen: Some(edge.minlen),
        classes: edge.classes.clone(),
        arrow_type_start: edge.arrow_type_start.to_owned(),
        arrow_type_end: edge.arrow_type_end.to_owned(),
        css_compiled_styles: edge.css_compiled_styles.clone(),
        style: edge.style.clone(),
        pattern: Some(edge.pattern.to_owned()),
        look: Some(edge.look.clone()),
        animate: Some(Value::Bool(edge.animate)),
        animation: edge.animation.clone().map(Value::from),
        label_font_size: Some(10.0),
        label_padding_x: 2.0,
        ..LayoutEdge::default()
    }
}

/// `annotateUsecaseElements(svg, data, accessibleNames)`.
fn annotate(dom: &mut Dom, data: &Data, id: &str) -> Result<()> {
    // The final DOMPurify pass trims attribute values; the names are
    // decoded to their characters.
    let attr = |v: &str| crate::text::sanitize::attribute_value(v.trim_matches(crate::parse::js_space));
    // Mermaid annotates `select('#' + domId)`: with ids that collide
    // (`A`, `_A`) the first element twice and the others not at all.
    for node in &data.nodes {
        let element_id = format!("{id}-{}", node.dom_id);
        let element = dom
            .select_id(Dom::ROOT, &element_id)
            .with_context(|| format!("use-case node {} in the SVG", node.id))?;
        let after_id = dom.attr_index(element, "id").context("element id")? + 1;
        let data_attrs = |dom: &mut Dom| {
            dom.attr(element, "data-usecase-id", node.id.as_str());
            dom.attr(element, "data-usecase-kind", kind(node));
        };
        let name = attr(&node.accessible_name);
        if node.shape.starts_with("usecaseActor") {
            // `renderUsecaseActor` set `role` and `aria-label` after the id.
            dom.attr_at(element, after_id, "role", "img");
            dom.attr_at(element, after_id + 1, "aria-label", name);
            data_attrs(dom);
        } else if node.shape == "usecaseJsonTable" {
            // `role` after the id; the name comes with the annotations.
            dom.attr_at(element, after_id, "role", "img");
            data_attrs(dom);
            dom.attr(element, "aria-label", name);
        } else if node.shape == "usecaseBusiness" {
            // After the colour slot, if the theme stamps one, else after
            // the id.
            let at = dom.attr_index(element, "data-color-id").map_or(after_id, |at| at + 1);
            dom.attr_at(element, at, "role", "img");
            dom.attr_at(element, at + 1, "aria-label", name);
            data_attrs(dom);
        } else {
            data_attrs(dom);
            dom.attr(element, "role", "img");
            dom.attr(element, "aria-label", name);
        }
        // A folded stereotype (`<<primary>>`) is the first text of the
        // label, drawn as SVG text like the rest: Mermaid's
        // `usecase-stereotype` span only repeats the label's colour.
    }
    for edge in &data.edges {
        let path = dom
            .descendants(Dom::ROOT)
            .into_iter()
            .find(|&n| {
                dom.tag(n) == Some("path") && dom.get_attr(n, "data-et") == Some("edge") && dom.get_attr(n, "data-id") == Some(edge.id.as_str())
            })
            .with_context(|| format!("use-case edge {} in the SVG", edge.id))?;
        ensure!(dom.get_attr(path, "id").is_some(), "edge path id");
        dom.attr(path, "id", dom_id(id, &edge.id));
        dom.attr(path, "data-usecase-id", edge.id.as_str());
        dom.attr(path, "data-usecase-kind", if edge.internal { "note-connector" } else { "relationship" });
        if edge.internal {
            dom.attr(path, "aria-hidden", "true");
        } else {
            dom.attr(path, "role", "img");
            dom.attr(path, "aria-label", attr(&edge.accessible_name));
        }
    }
    Ok(())
}

/// `applyUsecaseFonts(svg, data)`'s rewrite of the root `style`: the
/// CSSOM serializes the `max-width` it re-writes with six significant
/// digits, and another root style is dropped. Its font custom properties
/// are not written: the painter resolved the rules' `var()`s already
/// (`style::usecase`).
fn apply_fonts(dom: &mut Dom) {
    let Some(value) = dom.get_attr(Dom::ROOT, "style") else {
        return;
    };
    let value = value
        .strip_prefix("max-width: ")
        .and_then(|v| v.strip_suffix("px;"))
        .and_then(|v| v.parse::<f64>().ok())
        .map_or_else(String::new, |width| format!("max-width: {}px;", crate::svg::values::css_number(width)));
    dom.attr(Dom::ROOT, "style", value);
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let (src, settings) = general::source(config, source, id, &["usecase"], "usecase")?;
    let (code, text) = (&src.code, src.text());
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let model = match super::parse(&input, &map) {
        Ok(model) => model,
        Err(super::Failure::Error(e)) => return Err(crate::parse::located(e, &map)),
        Err(super::Failure::Limit(message)) => {
            return Err(crate::diagnostics::input_limit("use-case parsing", message));
        }
    };
    let data = super::db::data(&model, cfg).map_err(anyhow::Error::msg)?;
    let conf = &data.config;
    let mut layout = LayoutData {
        nodes: data.nodes.iter().map(|n| layout_node(n, conf)).collect::<Result<_>>()?,
        edges: data.edges.iter().map(layout_edge).collect(),
    };
    crate::diagrams::graph::wrap::grow_node_labels(&mut layout.nodes, config, "usecase.wrappingWidth", GRAPH_NODE_WRAP);
    let acc_title = crate::parse::common::acc_title(&model.acc_title);
    let acc_description = crate::parse::common::acc_description(&model.acc_description);
    let site = |kind: crate::diagnostics::Element, id: &str| map.site(model.declared_at(kind, id)?);
    let mut dom = render_front_dom(
        Front {
            data: layout,
            settings,
            direction: Some(data.direction.clone()),
            title: code.title.clone().unwrap_or_default(),
            acc_title,
            acc_description,
            site: &site,
            class_defs: None,
        },
        id,
        config,
        fonts,
        icons,
    )?;
    annotate(&mut dom, &data, id)?;
    apply_fonts(&mut dom);
    // Characters XML 1.0 cannot represent become U+FFFD in the common
    // output pass (`output::xml_chars`).
    Ok(general::finish(dom, id))
}

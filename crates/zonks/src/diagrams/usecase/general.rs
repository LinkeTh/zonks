//! Use-case diagrams on the shared renderer (`usecaseRenderer.ts` `draw`):
//! the layout data, `render`, `annotateUsecaseElements`,
//! `applyUsecaseFonts` and the viewport.
use super::db::{Data, Edge, Node};
use crate::config::RenderConfig;
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode, UsecaseFields};
use crate::diagrams::graph::general::{self, Front, render_front_dom};
use crate::output::dom::Dom;
use anyhow::{Context, Result, bail, ensure};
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

/// The CSS font of a node's label (`.usecase-actor .nodeLabel`,
/// `.usecase-element .nodeLabel`).
fn label_font(node: &Node, conf: &Value) -> Result<Option<(String, f64, bool)>> {
    let prefix = if node.shape.starts_with("usecaseActor") {
        "actor"
    } else if node.css_classes.split(' ').any(|c| c == "usecase-element") {
        "usecase"
    } else {
        return Ok(None);
    };
    let bold = match conf[format!("{prefix}FontWeight")].as_str() {
        Some("normal" | "400") => false,
        Some("bold" | "700") => true,
        _ => bail!("use-case font weights other than normal and bold are not implemented"),
    };
    let family = conf[format!("{prefix}FontFamily")]
        .as_str()
        .with_context(|| format!("usecase.{prefix}FontFamily"))?;
    let size = conf[format!("{prefix}FontSize")]
        .as_f64()
        .filter(|s| s.fract() == 0.0 && *s > 0.0)
        .with_context(|| format!("whole-pixel usecase.{prefix}FontSize"))?;
    Ok(Some((family.to_owned(), size, bold)))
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
            business: node.business == Some(true),
            stereotype: node.stereotype.clone(),
            note_target: node.note_target.clone(),
            json_rows: node
                .json_rows
                .as_ref()
                .map(|rows| rows.iter().map(|r| (r.key.clone(), r.accessible_key.clone(), r.value.clone())).collect()),
            boundary_type: node.boundary_type.clone(),
            spread_ports: node.spread_ports,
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
    for (i, node) in data.nodes.iter().enumerate() {
        ensure!(
            data.nodes[..i].iter().all(|n| n.dom_id != node.dom_id),
            "use-case elements with colliding DOM ids are not implemented"
        );
    }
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

/// `applyUsecaseFonts(svg, data)`: the font custom properties on the root
/// `style` (after `max-width`, which `setupViewPortForSVG` replaced it
/// with).
fn apply_fonts(dom: &mut Dom, conf: &Value) -> Result<()> {
    let px = |key: &str| -> Result<String> {
        let v = conf[key].as_f64().with_context(|| format!("numeric usecase.{key}"))?;
        Ok(format!("{}px", crate::svg::common::number(v)))
    };
    let s = |key: &str| -> Result<String> { Ok(conf[key].as_str().with_context(|| format!("usecase.{key}"))?.to_owned()) };
    let vars = format!(
        " --mermaid-usecase-actor-font-size: {}; --mermaid-usecase-actor-font-family: {}; --mermaid-usecase-actor-font-weight: {}; --mermaid-usecase-font-size: {}; --mermaid-usecase-font-family: {}; --mermaid-usecase-font-weight: {};",
        px("actorFontSize")?,
        s("actorFontFamily")?,
        s("actorFontWeight")?,
        px("usecaseFontSize")?,
        s("usecaseFontFamily")?,
        s("usecaseFontWeight")?,
    );
    let Some(value) = dom.get_attr(Dom::ROOT, "style") else {
        // Without `useMaxWidth` the variables are the root's only style,
        // set before the viewport's attributes but after the others.
        dom.attr(Dom::ROOT, "style", vars.trim_start());
        return Ok(());
    };
    // The CSSOM serializes the declarations it re-writes: `max-width` with
    // six significant digits.
    let value = match value
        .strip_prefix("max-width: ")
        .and_then(|v| v.strip_suffix("px;"))
        .and_then(|v| v.parse::<f64>().ok())
    {
        Some(width) => format!("max-width: {}px;", crate::svg::values::css_number(width)),
        None => bail!("use-case root style {value:?} is not implemented"),
    };
    dom.attr(Dom::ROOT, "style", format!("{value}{vars}"));
    Ok(())
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<String> {
    let cfg = &config.resolved.config;
    let (src, settings) = general::source(config, source, id, &["usecase"], "usecase")?;
    let (code, text) = (&src.code, src.text());
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let model = match super::parse(&input, &map) {
        Ok(model) => model,
        Err(super::Failure::Error(e)) => return Err(crate::parse::located(e, &map)),
        Err(super::Failure::Unsupported(message)) => bail!(message),
        Err(super::Failure::Limit(message)) => {
            return Err(crate::diagnostics::input_limit("use-case parsing", message));
        }
    };
    let data = super::db::data(&model, cfg).map_err(anyhow::Error::msg)?;
    // `drawIconActor` draws the unknown icon unless a registered pack has
    // the actor's icon (`isIconAvailable`, a bare name in `fa`); drawing
    // registered icons is not implemented.
    for node in data.nodes.iter().filter(|n| n.shape == "usecaseActorIcon") {
        let icon = node.icon.as_deref().unwrap_or("");
        let (prefix, name) = icon.split_once(':').unwrap_or(("fa", icon));
        ensure!(
            !icons.resolves(prefix, name),
            "use-case icon actors with icons from registered icon packs are not implemented"
        );
    }
    let conf = &data.config;
    let layout = LayoutData {
        nodes: data.nodes.iter().map(|n| layout_node(n, conf)).collect::<Result<_>>()?,
        edges: data.edges.iter().map(layout_edge).collect(),
    };
    // `commit`: commonDb's `setAccTitle` (sanitized, leading white space
    // dropped) and `setAccDescription` (white space after line breaks
    // dropped).
    let sanitize = |t: &str| crate::text::sanitize::sanitize_text(t, cfg).map_err(anyhow::Error::msg);
    let acc_title = sanitize(&model.acc_title)?.trim_start_matches(crate::parse::js_space).to_owned();
    let mut acc_description = String::new();
    let mut rest = sanitize(&model.acc_description)?;
    while let Some(i) = rest.find('\n') {
        acc_description.push_str(&rest[..=i]);
        let after = &rest[i + 1..];
        let trimmed = after.trim_start_matches(crate::parse::js_space);
        if trimmed.len() == after.len() {
            rest = after.to_owned();
        } else {
            rest = trimmed.to_owned();
        }
    }
    acc_description.push_str(&rest);
    let site = |_: crate::diagnostics::Element, _: &str| None;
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
    apply_fonts(&mut dom, conf)?;
    let svg = crate::diagrams::graph::paint::document(dom);
    // Mermaid's markup may hold characters XML 1.0 cannot represent.
    ensure!(
        svg.chars()
            .all(|c| matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)),
        "use-case text with characters XML cannot represent is not implemented"
    );
    Ok(svg)
}

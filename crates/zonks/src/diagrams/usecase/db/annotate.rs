//! `draw`'s accessible names and `prepareUsecaseLayoutData`'s escaping and
//! stereotype folding.
use super::{Edge, Node, escape_markdown, escape_plain};
use crate::diagrams::usecase::{LabelType, generate_dom_id};

/// The plain text of a label for its accessible name (markdown flattened).
fn accessible(label: &str, label_type: &str) -> Result<String, String> {
    if label_type != "markdown" {
        return Ok(label.to_owned());
    }
    let lines = crate::diagrams::graph::measure::svg_markdown_lines(label).map_err(|e| format!("{e:#}"))?;
    Ok(lines
        .iter()
        .map(|l| l.iter().map(|w| w.content.as_str()).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `draw`'s accessible names, before `prepareUsecaseLayoutData`.
pub(super) fn accessible_names(nodes: &mut [Node], edges: &mut [Edge]) -> Result<(), String> {
    let mut labels: Vec<(String, String)> = vec![];
    for node in nodes.iter() {
        labels.push((node.id.clone(), accessible(&node.label, node.label_type)?));
    }
    let label_of = |id: &str| labels.iter().find(|(k, _)| k == id).map(|(_, v)| v.clone());
    for node in nodes.iter_mut() {
        let label = label_of(&node.id).unwrap_or_default();
        node.accessible_name = node_accessible_name(node, label, &label_of);
    }
    for edge in edges.iter_mut() {
        if edge.relationship_type == "note" {
            continue;
        }
        let relation = match (&edge.label, edge.relationship_type) {
            (Some(label), "association") => format!("association {}", accessible(label, edge.label_type.unwrap_or("text"))?),
            _ => edge.relationship_type.to_owned(),
        };
        let source = label_of(&edge.source).unwrap_or_else(|| edge.source_label.clone());
        let target = label_of(&edge.target).unwrap_or_else(|| edge.target_label.clone());
        edge.accessible_name = format!("{relation} from {source} to {target}");
    }
    Ok(())
}

/// A node's `aria-label` from its accessible `label`.
fn node_accessible_name(node: &Node, label: String, label_of: &dyn Fn(&str) -> Option<String>) -> String {
    let stereotype = node.stereotype.as_ref().map(|s| format!(", stereotype {s}")).unwrap_or_default();
    let business = if node.business == Some(true) { "business " } else { "" };
    if node.is_group {
        format!("{} system boundary {label}", node.boundary_type.as_deref().unwrap_or(""))
    } else if node.shape.starts_with("usecaseActor") {
        let variant = match node.actor_type.as_deref() {
            Some(t) if t != "normal" => format!("{t} "),
            _ => String::new(),
        };
        format!("{business}{variant}actor {label}{stereotype}")
    } else if node.shape == "note" {
        let target = node.note_target.as_deref().unwrap_or("");
        format!("Note for {}: {label}", label_of(target).unwrap_or_else(|| target.to_owned()))
    } else if node.shape == "usecaseJsonTable" {
        let rows = node
            .json_rows
            .iter()
            .flatten()
            .map(|r| format!("{}: {}", r.accessible_key, r.value))
            .collect::<Vec<_>>()
            .join("; ");
        if rows.is_empty() { label } else { format!("{label}: {rows}") }
    } else {
        format!("{business}use case {label}{stereotype}")
    }
}

/// `prepareUsecaseLayoutData`: dom ids, escaped plain labels and the
/// stereotypes folded into ellipse and rect labels.
pub(super) fn prepare_layout(nodes: &mut [Node], edges: &mut [Edge]) {
    for node in nodes.iter_mut() {
        node.dom_id = generate_dom_id(&node.id);
        if node.label_type == "text" {
            node.label = escape_plain(&node.label);
        }
        if let Some(s) = &mut node.stereotype {
            *s = escape_plain(s);
        }
        if let Some(rows) = &mut node.json_rows {
            for row in rows {
                row.key = escape_plain(&row.key);
                row.value = escape_plain(&row.value);
            }
        }
        if !node.is_group
            && matches!(node.shape.as_str(), "usecaseEllipse" | "rect")
            && let Some(stereotype) = node.stereotype.take()
        {
            let label = if node.label_type == "text" {
                escape_markdown(&node.label)
            } else {
                node.label.clone()
            };
            node.label = format!("\u{ab}{}\u{bb}<br/>{label}", escape_markdown(&stereotype));
            node.label_type = LabelType::Markdown.name();
            node.has_folded_stereotype = true;
        }
    }
    for edge in edges.iter_mut() {
        if edge.label_type == Some("text")
            && let Some(label) = &mut edge.label
        {
            *label = escape_plain(label);
        }
    }
}

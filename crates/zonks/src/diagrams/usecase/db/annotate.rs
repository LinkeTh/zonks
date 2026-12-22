//! `draw`'s accessible names and `prepareUsecaseLayoutData`'s stereotype
//! folding. Mermaid escapes the plain labels there (`escapePlainLabel`);
//! here they are sanitized markup already, whose tags and character
//! references Mermaid 13 draws.
use super::{Edge, Node, as_written};
use crate::diagrams::usecase::generate_dom_id;

/// The plain text of a label for its accessible name.
fn accessible(label: &str, label_type: &str) -> Result<String, String> {
    crate::diagrams::graph::measure::label_text(label, label_type == "markdown").map_err(|e| format!("{e:#}"))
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

/// `prepareUsecaseLayoutData`: dom ids, the texts drawn as written and the
/// stereotypes folded into ellipse and rect labels.
pub(super) fn prepare_layout(nodes: &mut [Node]) {
    for node in nodes.iter_mut() {
        node.dom_id = generate_dom_id(&node.id);
        if let Some(s) = &mut node.stereotype {
            *s = as_written(s);
        }
        if let Some(rows) = &mut node.json_rows {
            for row in rows {
                row.key = as_written(&row.key);
                row.value = as_written(&row.value);
            }
        }
        if !node.is_group
            && matches!(node.shape.as_str(), "usecaseEllipse" | "rect")
            && let Some(stereotype) = node.stereotype.take()
        {
            // Mermaid folds into a Markdown label, its own Markdown escaped;
            // the label keeps its type here.
            node.label = format!("\u{ab}{stereotype}\u{bb}<br/>{}", node.label);
            node.has_folded_stereotype = true;
        }
    }
}

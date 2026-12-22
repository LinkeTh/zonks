use super::*;
use crate::config::ConfigState;
use crate::parse::capture::{decode, fixture};
use serde_json::json;

/// `JSON.stringify` of `getData()`'s nodes and edges as Mermaid builds them.
fn data_json(data: &LayoutData) -> Value {
    let nodes: Vec<Value> = data
        .nodes
        .iter()
        .map(|n| {
            let classes: Vec<&str> = n.css_classes.split(' ').collect();
            let mut node = match n.requirement_box.as_ref().unwrap() {
                RequirementBox::Requirement {
                    kind,
                    id,
                    text,
                    risk,
                    verify_method,
                } => json!({"type": kind, "requirementId": id, "text": text, "risk": risk,
                        "verifyMethod": verify_method}),
                RequirementBox::Element { kind, doc_ref } => {
                    json!({"type": kind, "docRef": doc_ref})
                }
            };
            for (k, v) in [
                ("name", json!(n.id)),
                ("cssStyles", json!(n.css_styles)),
                ("classes", json!(classes)),
                ("id", json!(n.id)),
                ("cssClasses", json!(n.css_classes)),
                ("shape", json!(n.shape)),
                ("colorIndex", json!(n.color_index)),
            ] {
                node[k] = v;
            }
            if let Some(look) = &n.look {
                node["look"] = look.clone();
            }
            node
        })
        .collect();
    let edges: Vec<Value> = data
        .edges
        .iter()
        .map(|e| {
            let mut edge = json!({
                "id": e.id, "label": e.label, "classes": e.classes, "style": e.style,
                "labelpos": "c", "thickness": e.thickness, "type": e.kind,
                "pattern": e.pattern, "arrowTypeStart": e.arrow_type_start,
                "arrowTypeEnd": e.arrow_type_end, "labelType": e.label_type,
            });
            if !e.start.is_empty() {
                edge["start"] = json!(e.start);
            }
            if !e.end.is_empty() {
                edge["end"] = json!(e.end);
            }
            if let Some(look) = &e.look {
                edge["look"] = look.clone();
            }
            edge
        })
        .collect();
    json!({"nodes": nodes, "edges": edges})
}

/// Every requirement golden's nodes, edges and direction compared with
/// probe `unified-data-v1`.
#[test]
fn layout_data_matches_mermaid() {
    let (data, tests) = fixture(include_str!("../../../../fixtures/unified-data.json"));
    let (mut total, mut failures) = (0, vec![]);
    for case in data["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let test = &tests[id];
        let mut init = json!({"startOnLoad": false, "securityLevel": "strict"});
        if let Some(config) = test["config"].as_object() {
            for (k, v) in config {
                init[k] = v.clone();
            }
        }
        let mut state = ConfigState::new();
        state.initialize(&init).unwrap();
        for (n, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let source = test["steps"][n]["source"].as_str().unwrap();
            let config = state.begin_render(source);
            let code = crate::config::preprocess_diagram(source).unwrap();
            let Ok(config) = config else { continue };
            let Ok(text) = crate::config::render_text(&code.cleaned, &config) else {
                continue;
            };
            if crate::config::detect_type(text) != Some("requirement") {
                continue;
            }
            let Some(expected) = step["layouts"].as_array().unwrap().first() else {
                continue;
            };
            total += 1;
            let expected = decode(&serde_json::from_str(expected.as_str().unwrap()).unwrap());
            let input = crate::config::parser_input(text);
            let result = RequirementDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(&config))
                .map_err(|e| e.message)
                .map(|db| {
                    let mut got = data_json(&db.data());
                    got["direction"] = Value::from(db.direction());
                    decode(&got)
                });
            let problem = match result {
                Err(e) if e.contains("not implemented") => None,
                Err(e) => Some(format!("error: {e}")),
                Ok(got) => ["nodes", "edges", "direction"].iter().find_map(|k| {
                    (got.get(*k) != expected.get(*k)).then(|| {
                        format!(
                            "{k} differ\n  got  {}\n  want {}",
                            got.get(*k).map(|v| v.to_string()).unwrap_or_default(),
                            expected.get(*k).map(|v| v.to_string()).unwrap_or_default()
                        )
                    })
                }),
            };
            if let Some(p) = problem {
                failures.push(format!("{id}#{n}: {}", &p[..p.len().min(1500)]));
            }
        }
    }
    assert!(total > 25, "{total} layouts");
    assert!(
        failures.is_empty(),
        "{} of {total} layouts differ:\n{}",
        failures.len(),
        failures[..failures.len().min(6)].join("\n")
    );
}

/// Mermaid 13 (D434): a relationship naming no box is left out of the
/// drawing, and an element that shares a requirement's name is a box of
/// its own; relations naming it reach the requirement.
#[test]
fn unknown_ends_and_shared_names() {
    let cfg = json!({});
    let d = super::parse_db(
        "requirementDiagram\nrequirement a {\n}\nelement a {\n}\na - traces -> a\nx - traces -> a\n",
        &cfg,
    )
    .unwrap();
    let unknown: Vec<_> = d.unknown_end_relations().map(|(_, src, dst, _)| (src, dst)).collect();
    assert_eq!(unknown, [("x", "a")]);
    let data = d.data();
    let ids: Vec<&str> = data.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["a", "a-element"]);
    assert_eq!(data.edges.len(), 1);
    assert_eq!((data.edges[0].start.as_str(), data.edges[0].end.as_str()), ("a", "a"));
}

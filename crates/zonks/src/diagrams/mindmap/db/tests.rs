use super::*;
use crate::config::ConfigState;
use crate::parse::capture::{decode, fixture};
use serde_json::json;

/// `JSON.stringify` of the nodes and edges `draw` hands to `render`
/// (after its per-shape adjustments).
fn data_json(db: &mut MindmapDb) -> Value {
    let data = db.data();
    let mut order = vec![];
    fn walk(db: &MindmapDb, n: usize, out: &mut Vec<usize>) {
        out.push(n);
        for &c in &db.nodes[n].children {
            walk(db, c, out);
        }
    }
    if !db.nodes.is_empty() {
        walk(db, 0, &mut order);
    }
    let nodes: Vec<Value> = data
        .nodes
        .iter()
        .zip(order)
        .map(|(l, i)| {
            let m = &db.nodes[i];
            let mut node = json!({
                "id": l.id, "domId": l.dom_id, "label": l.label, "labelType": l.label_type,
                "isGroup": false, "shape": l.shape, "width": m.width, "height": 0,
                "padding": m.padding, "cssClasses": l.css_classes, "cssStyles": [],
                "centerLabel": true, "level": m.level, "nodeId": m.node_id, "type": m.kind,
            });
            if let Some(look) = &l.look {
                node["look"] = look.clone();
            }
            if let Some(icon) = &l.icon {
                node["icon"] = json!(icon);
            }
            if let Some(s) = m.section {
                node["section"] = json!(s);
            }
            // `draw`'s adjustments.
            match l.shape.as_str() {
                "rounded" => {
                    node["radius"] = json!(15);
                    node["taper"] = json!(15);
                    node["stroke"] = json!("none");
                    node["width"] = json!(0);
                    node["padding"] = json!(15);
                }
                "mindmapCircle" => {}
                "rect" => {
                    node["width"] = json!(0);
                    node["padding"] = json!(10);
                }
                "hexagon" => {
                    node["width"] = json!(0);
                    node["height"] = json!(0);
                }
                _ => {}
            }
            node
        })
        .collect();
    let edges: Vec<Value> = data
        .edges
        .iter()
        .map(|e| {
            let parent = e.start.parse::<usize>().unwrap();
            let child = e.end.parse::<usize>().unwrap();
            let mut edge = json!({
                "id": e.id, "start": e.start, "end": e.end, "type": "normal",
                "curve": "basis", "thickness": "normal", "classes": e.classes,
                "depth": db.nodes[parent].level,
            });
            if let Some(look) = &e.look {
                edge["look"] = look.clone();
            }
            if let Some(s) = db.nodes[child].section {
                edge["section"] = json!(s);
            }
            edge
        })
        .collect();
    json!({"nodes": nodes, "edges": edges})
}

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
            if crate::config::detect_type(text) != Some("mindmap") {
                continue;
            }
            let Some(expected) = step["layouts"].as_array().unwrap().first() else {
                continue;
            };
            total += 1;
            let expected = decode(&serde_json::from_str(expected.as_str().unwrap()).unwrap());
            let input = crate::config::parser_input(text);
            let result = MindmapDb::from_input(&input, &config)
                .map_err(|e| e.message)
                .map(|mut db| decode(&data_json(&mut db)));
            let problem = match result {
                Err(e) if e.contains("not implemented") => None,
                Err(e) => Some(format!("error: {e}")),
                Ok(got) => ["nodes", "edges"].iter().find_map(|k| {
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
    assert!(total > 6, "{total} layouts");
    assert!(
        failures.is_empty(),
        "{} of {total} layouts differ:\n{}",
        failures.len(),
        failures[..failures.len().min(4)].join("\n")
    );
}

use super::*;
use crate::config::ConfigState;
use crate::parse::capture::{decode, fixture};
use serde_json::{Map, json};

/// `JSON.stringify` of `getData()`'s nodes and edges as Mermaid builds them.
fn data_json(data: &LayoutData) -> Value {
    fn put(m: &mut Map<String, Value>, k: &str, v: Option<Value>) {
        if let Some(v) = v {
            m.insert(k.into(), v);
        }
    }
    let nodes: Vec<Value> = data
        .nodes
        .iter()
        .map(|n| {
            let mut m = Map::new();
            put(&mut m, "id", Some(json!(n.id)));
            put(&mut m, "label", Some(json!(n.label)));
            put(&mut m, "labelType", Some(json!(n.label_type)));
            put(&mut m, "parentId", n.parent_id.clone().map(Value::from));
            put(&mut m, "cssCompiledStyles", Some(json!(n.css_compiled_styles)));
            put(&mut m, "cssStyles", n.css_styles.clone().map(Value::from));
            put(&mut m, "cssClasses", Some(json!(n.css_classes)));
            put(&mut m, "shape", Some(json!(n.shape)));
            put(&mut m, "isGroup", Some(json!(n.is_group)));
            put(&mut m, "look", n.look.clone());
            if let Some(b) = &n.er_box {
                let attributes: Vec<Value> = b
                    .attributes
                    .iter()
                    .map(|a| json!({"type": a.kind, "name": a.name, "keys": a.keys, "comment": a.comment}))
                    .collect();
                put(&mut m, "attributes", Some(json!(attributes)));
                put(&mut m, "alias", Some(json!(b.alias)));
                put(&mut m, "colorIndex", n.color_index.map(Value::from));
            } else {
                put(&mut m, "labelStyle", Some(json!("")));
                put(&mut m, "padding", Some(n.padding.clone()));
                put(&mut m, "dir", n.dir.clone().map(Value::from));
            }
            Value::Object(m)
        })
        .collect();
    let edges: Vec<Value> = data
        .edges
        .iter()
        .map(|e| {
            json!({
                "id": e.id, "type": e.kind, "curve": e.curve, "start": e.start,
                "end": e.end, "label": e.label, "labelpos": "c", "thickness": e.thickness,
                "classes": e.classes, "arrowTypeStart": e.arrow_type_start,
                "arrowTypeEnd": e.arrow_type_end, "pattern": e.pattern, "look": e.look,
                "labelType": e.label_type,
            })
        })
        .collect();
    json!({"nodes": nodes, "edges": edges})
}

/// Every ER golden's nodes, edges and direction compared with probe
/// `unified-data-v1`.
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
            if crate::config::detect_type(text) != Some("er") {
                continue;
            }
            let Some(expected) = step["layouts"].as_array().unwrap().first() else {
                continue;
            };
            total += 1;
            let expected = decode(&serde_json::from_str(expected.as_str().unwrap()).unwrap());
            let input = crate::config::parser_input(text);
            let result = ErDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(&config))
                .map_err(|e| e.message)
                .and_then(|db| {
                    let mut got = data_json(&db.data()?);
                    got["direction"] = Value::from(db.direction());
                    Ok(decode(&got))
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

/// `addSubGraph` dedupes members by their trimmed names but keeps the
/// names as written.
#[test]
fn subgraph_members_keep_their_names() {
    let mut db = ErDb::new(std::borrow::Cow::Owned(serde_json::json!({})));
    db.add_sub_graph("S", &[Item::Name(" A ".into()), Item::Name("A".into()), Item::Name("B".into())], "S")
        .unwrap();
    assert_eq!(db.sub_graphs[0].nodes, vec![" A ".to_owned(), "B".to_owned()]);
}

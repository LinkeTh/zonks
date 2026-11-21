use super::*;
use crate::config::ConfigState;
use crate::parse::capture::{decode, fixture};

#[test]
fn layout_data_matches_mermaid() {
    let (data, tests) = fixture(include_str!("../../../../../fixtures/unified-data.json"));
    let (mut total, mut failures) = (0, vec![]);
    for case in data["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let test = &tests[id];
        let mut init = serde_json::json!({"startOnLoad": false, "securityLevel": "strict"});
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
            if crate::config::detect_type(text) != Some("agentflow") {
                continue;
            }
            let Some(expected) = step["layouts"].as_array().unwrap().first() else {
                continue;
            };
            total += 1;
            let expected = decode(&serde_json::from_str(expected.as_str().unwrap()).unwrap());
            let input = crate::diagrams::flowchart::parser::Dialect::Agentflow.parser_input(text);
            let result = AgentflowDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(&config))
                .map_err(|e| e.message)
                .and_then(|db| Ok(decode(&db.data()?.to_json())));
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
                failures.push(format!("{id}#{n}: {}", &p[..p.len().min(2500)]));
            }
        }
    }
    assert!(total > 10, "{total} layouts");
    assert!(
        failures.is_empty(),
        "{} of {total} layouts differ:\n{}",
        failures.len(),
        failures[..failures.len().min(2)].join("\n")
    );
}

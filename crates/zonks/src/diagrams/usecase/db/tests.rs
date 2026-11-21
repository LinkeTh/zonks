use super::*;
use crate::config::ConfigState;
use crate::parse::capture::{decode, fixture};

#[test]
fn layout_data_matches_mermaid() {
    let (capture, tests) = fixture(include_str!("../../../../fixtures/unified-data.json"));
    let (mut total, mut failures, mut skipped) = (0, vec![], vec![]);
    for case in capture["cases"].as_array().unwrap() {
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
            if crate::config::detect_type(text) != Some("usecase") {
                continue;
            }
            let input = crate::config::parser_input(text);
            let map = crate::diagnostics::SourceMap::new(&code, &input);
            let Some(expected) = step["layouts"].as_array().unwrap().first() else {
                // Mermaid's error text is not reproduced: the input fails too.
                if let Some(want) = step["error"].as_str() {
                    total += 1;
                    if !matches!(super::super::parse(&input, &map), Err(super::super::Failure::Error(_))) {
                        failures.push(format!("{id}#{n}: no error\n  want {want:?}"));
                    }
                }
                continue;
            };
            total += 1;
            let expected = decode(&serde_json::from_str(expected.as_str().unwrap()).unwrap());
            let result = match super::super::parse(&input, &map) {
                Err(super::super::Failure::Unsupported(e) | super::super::Failure::Limit(e)) => Err(format!("unsupported {e}")),
                Err(super::super::Failure::Error(e)) => Err(format!("error: {e}")),
                Ok(model) => data(&model, &config).map(|d| decode(&d.to_json())),
            };
            let problem = match result {
                Err(e) if e.starts_with("unsupported") => {
                    skipped.push(format!("{id}: {e}"));
                    None
                }
                Err(e) => Some(e),
                Ok(got) => ["nodes", "edges"].iter().find_map(|k| {
                    let (g, w) = (&got[*k], &expected[*k]);
                    (g != w).then(|| {
                        let (ga, wa) = (g.as_array().unwrap(), w.as_array().unwrap());
                        let detail = ga
                            .iter()
                            .zip(wa)
                            .find(|(a, b)| a != b)
                            .map(|(a, b)| format!("\n  got  {a}\n  want {b}"))
                            .unwrap_or_else(|| format!(" (lengths {} vs {})", ga.len(), wa.len()));
                        format!("{k} differ{detail}")
                    })
                }),
            };
            if let Some(p) = problem {
                failures.push(format!("{id}#{n}: {}", &p[..p.len().min(1500)]));
            }
        }
    }
    eprintln!("{total} layouts; skipped {skipped:#?}");
    assert!(total > 10, "{total} layouts");
    assert!(skipped.len() < 3, "{skipped:?}");
    assert!(
        failures.is_empty(),
        "{} of {total} layouts differ:\n{}",
        failures.len(),
        failures[..failures.len().min(4)].join("\n")
    );
}

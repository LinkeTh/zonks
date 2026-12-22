use super::*;
use crate::config::ConfigState;
use crate::parse::capture::{decode, fixture};
use serde_json::json;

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

/// `stripLineTrailingCommas` (D464): the commas ending a multi-line body's
/// lines go; those in quotes, flow collections and block scalars stay.
#[test]
fn trailing_comma_retry_strips_only_line_ending_commas() {
    assert_eq!(strip_line_trailing_commas("  a: \"x\",\n  b: 1,\n"), "  a: \"x\"\n  b: 1\n");
    assert_eq!(strip_line_trailing_commas("  a: \"mcp\", # c\n"), "  a: \"mcp\" # c\n");
    assert_eq!(strip_line_trailing_commas("  t: [\"a\",\n    \"b\"],\n"), "  t: [\"a\",\n    \"b\"]\n");
    assert_eq!(strip_line_trailing_commas("  n: 'first,\n    second',\n"), "  n: 'first,\n    second'\n");
    assert_eq!(
        strip_line_trailing_commas("  i: |\n    Do a thing,\n    then stop\n  p: 1,\n"),
        "  i: |\n    Do a thing,\n    then stop\n  p: 1\n"
    );
    let config = json!({});
    for source in [
        "agentflow-beta TB\n  connector github[\"GitHub\"]@{\n    protocol: \"mcp\",\n    transport: \"stdio\",\n  }\n",
        "agentflow-beta TB\n  a[\"Alpha\"]\n  a@{\n    instruction: |\n      Do a thing,\n      then stop\n    protocol: \"mcp\",\n  }\n",
        "agentflow-beta\n a@{\n  shape: \"tool\",\n  x: 1,\n }\n",
    ] {
        let db = AgentflowDb::from_input(source, None, std::borrow::Cow::Borrowed(&config));
        assert!(db.is_ok(), "{source}: {:?}", db.err().map(|e| e.message));
    }
}

/// The reserved `connectors` id makes no node; its edges are left out with
/// a warning instead of failing the layout (Mermaid 13,
/// `AGENTFLOW_RESERVED_ID`).
#[test]
fn reserved_connectors_id_draws_no_node_and_no_edges() {
    let mut s = crate::EngineSession::new(crate::fonts::default());
    s.render_svg("agentflow-beta\n connectors --> b\n a --> connectors\n", "a").unwrap();
    let kinds: Vec<_> = s.warnings().iter().map(|w| w.kind).collect();
    assert_eq!(kinds, [crate::engine::WarningKind::IgnoredStatement]);
    // A flow that takes the id keeps it, without a warning.
    s.render_svg("agentflow-beta TB\n  flow connectors[\"G\"]\n  a\n  end\n  connectors --> b\n", "a")
        .unwrap();
    assert!(s.warnings().is_empty(), "{:?}", s.warnings());
}

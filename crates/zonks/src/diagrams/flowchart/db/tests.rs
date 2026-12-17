use super::*;
use crate::config::ConfigState;
use crate::diagrams::graph::data::LayoutSettings;
use crate::parse::capture::{decode, fixture};

#[test]
fn layout_settings_name_the_layout_that_runs() {
    let settings = |config: Value| LayoutSettings::new("flowchart-v2", &config, "id");
    // Mermaid's names, unknown and missing ones are zonks-flow.
    for layout in [
        serde_json::json!("unknown"),
        serde_json::json!("dagre"),
        serde_json::json!("elk"),
        serde_json::json!(5),
        serde_json::json!(["elk"]),
        Value::Null,
    ] {
        let s = settings(serde_json::json!({"layout": layout})).unwrap();
        assert_eq!(s.layout_algorithm, "zonks-flow", "{layout}");
    }
    let s = settings(serde_json::json!({"layout": "elk.stress",
        "flowchart": {"nodeSpacing": 0, "rankSpacing": "100"}}))
    .unwrap();
    assert_eq!(s.layout_algorithm, "zonks-flow");
    // A configured 0 counts as unset, as under Mermaid's `|| 50`, but takes
    // zonks' flowchart default 10, not 50 (jdi #329); so do `null`,
    // `false` and `""`.
    assert_eq!(s.node_spacing, Value::from(10));
    assert_eq!(s.rank_spacing, Value::from("100"));
    for unset in [Value::Null, Value::Bool(false), Value::from("")] {
        let s = settings(serde_json::json!({"flowchart": {"nodeSpacing": unset}})).unwrap();
        assert_eq!(s.node_spacing, Value::from(10), "{unset}");
    }
    // Mindmaps: the tidy tree.
    let mindmap = |layout: &str| LayoutSettings::new("mindmap", &serde_json::json!({"layout": layout}), "id").map(|s| s.layout_algorithm);
    assert_eq!(mindmap("cose-bilkent").as_deref(), Ok("tidy-tree"));
    assert_eq!(mindmap("dagre").as_deref(), Ok("tidy-tree"));
    assert!(mindmap("zonks-flow").is_err());
}

/// The text the jison parser receives (probe `flowchart-yy-v1`, after
/// the parser wrapper's brace rewrite), from the case source through
/// `preprocessDiagram`, the `maxTextSize` check and `encodeEntities`.
#[test]
fn parser_input_matches_mermaid() {
    let (yy, tests) = fixture(include_str!("../../../../fixtures/flowchart-yy.json"));
    let (mut total, mut failures) = (0, vec![]);
    for case in yy["cases"].as_array().unwrap() {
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
            for record in step["layouts"].as_array().unwrap() {
                if record["name"] != "$parse" {
                    continue;
                }
                total += 1;
                let args: Value = serde_json::from_str(record["args"].as_str().unwrap()).unwrap();
                let want = args[0].as_str().unwrap();
                let code = crate::config::preprocess_diagram(source).unwrap();
                let config = config.as_ref().unwrap();
                let text = crate::config::render_text(&code.cleaned, config).unwrap();
                let got = super::super::parser::Dialect::Flowchart.parser_input(text);
                if got != want {
                    failures.push(format!("{id}#{n}:\n  got  {got:?}\n  want {want:?}"));
                }
            }
        }
    }
    assert!(total > 40, "{total} parses");
    assert!(
        failures.is_empty(),
        "{} of {total} parser inputs differ:\n{}",
        failures.len(),
        failures[..failures.len().min(8)].join("\n")
    );
}

/// Every flowchart golden's layout data (`data4Layout` nodes, edges and
/// direction and the renderer's fields), compared with probe
/// `flowchart-data-v1`, from the case source through preprocessing,
/// parsing, `getData()` and [`LayoutSettings`].
#[test]
#[ignore = "zonks no longer targets Mermaid's layout data identically (its own spacing defaults)"]
fn layout_data_matches_mermaid() {
    const FIELDS: [&str; 9] = [
        "nodes",
        "edges",
        "direction",
        "other",
        "type",
        // Not `layoutAlgorithm`: Mermaid's names are aliases of zonks-flow.
        "nodeSpacing",
        "rankSpacing",
        "markers",
        "diagramId",
    ];
    let (data, tests) = fixture(include_str!("../../../../fixtures/flowchart-data.json"));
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
            let layouts = step["layouts"].as_array().unwrap();
            let Some(expected) = layouts.first() else {
                continue;
            };
            total += 1;
            let code = crate::config::preprocess_diagram(source).unwrap();
            let expected = decode(&serde_json::from_str(expected.as_str().unwrap()).unwrap());
            let result = config.and_then(|config| {
                let text = crate::config::render_text(&code.cleaned, &config)?;
                let diagram_type = crate::config::detect_type(text).ok_or("no type")?;
                let input = super::super::parser::Dialect::Flowchart.parser_input(text);
                let db = FlowDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(&config)).map_err(|e| e.message)?;
                let mut got = db.data()?.to_json();
                if let Some(d) = db.direction() {
                    got["direction"] = Value::from(d);
                }
                let render_id = test["steps"][n]["render_id"].as_str().unwrap();
                let settings = LayoutSettings::new(diagram_type, &config, render_id)?;
                for (k, v) in settings.to_json().as_object().unwrap() {
                    got[k] = v.clone();
                }
                Ok(decode(&got))
            });
            let problem = match result {
                Err(e) => Some(format!("error: {e}")),
                Ok(got) => FIELDS.iter().find_map(|k| {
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
    assert!(total > 30, "{total} layouts");
    assert!(
        failures.is_empty(),
        "{} of {total} layouts differ:\n{}",
        failures.len(),
        failures[..failures.len().min(8)].join("\n")
    );
}

/// Generated edge ids stay Mermaid's (`L_<start>_<end>_<n>`, `n` skipping 1)
/// and are bumped only where Mermaid's would repeat.
#[test]
fn generated_edge_ids_are_unique() {
    let input = super::super::parser::Dialect::Flowchart.parser_input("flowchart LR\nA_B --> C\nA --> B_C\nA_B --> C\nX --> Y\nX --> Y");
    let db = FlowDb::from_input(&input, None, Cow::Owned(serde_json::json!({}))).unwrap();
    let ids: Vec<&str> = db.edges.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["L_A_B_C_0", "L_A_B_C_1", "L_A_B_C_2", "L_X_Y_0", "L_X_Y_2"]);
}

/// Shape data reads `0012` as js-yaml does (the number 12), a label Mermaid
/// 12.4.1 fails on (probed: a TypeError) and zonks draws as its string with
/// a `non-text-value` warning; quoted, it is text.
#[test]
fn shape_data_labels_resolve_as_js_yaml() {
    let db = |source: &str| {
        let input = super::super::parser::Dialect::Flowchart.parser_input(source);
        FlowDb::from_input(&input, None, Cow::Owned(serde_json::json!({})))
    };
    let Ok(numeric) = db("flowchart TD\nA@{ label: 0012 }") else {
        panic!("a numeric label");
    };
    assert_eq!(numeric.vertices[0].text.as_deref(), Some("12"));
    let Ok(zero) = db("flowchart TD\nA@{ label: 0, icon: x }") else {
        panic!("a zero label");
    };
    assert_eq!(zero.vertices[0].text.as_deref(), Some("0"));
    let Err(e) = db("flowchart TD\nA@{ label: true }") else {
        panic!("a boolean label");
    };
    assert!(e.message.contains("unsupported shape data label"), "{}", e.message);
    let Ok(quoted) = db("flowchart TD\nA@{ label: '0012' }") else {
        panic!("a quoted label");
    };
    assert_eq!(quoted.vertices[0].text.as_deref(), Some("0012"));
    // Other fields take a number as its string (Mermaid draws `icon: 12`
    // as the unknown icon); non-finite numbers read as null.
    let Ok(icon) = db("flowchart TD\nA@{ icon: 0012, pos: 0x1F, w: .inf }") else {
        panic!("numeric fields");
    };
    assert_eq!(icon.vertices[0].icon.as_deref(), Some("12"));
    assert_eq!(icon.vertices[0].pos.as_deref(), Some("31"));
}

use super::*;
use crate::config::ConfigState;
use crate::diagrams::graph::data::{LayoutData, LayoutSettings};
use crate::parse::capture::{decode, fixture};
use serde_json::{Map, json};

/// The probe's `generateId()` result (`Math.random` digits) for a
/// diagram's last concurrency region, which the database names with the
/// next divider id instead.
const GENERATED_ID: &str = "id-0kepmrhgd43j-1";

/// `case` with Mermaid's generated region id replaced by the database's.
fn with_divider_ids(case: &Value) -> Value {
    let text = case.to_string();
    if !text.contains(GENERATED_ID) {
        return case.clone();
    }
    let last = text
        .split("divider-id-")
        .skip(1)
        .filter_map(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<usize>().ok()
        })
        .max()
        .unwrap_or(0);
    let text = text.replace(GENERATED_ID, &format!("divider-id-{}", last + 1));
    serde_json::from_str(&text).unwrap()
}

/// `JSON.stringify` of `getData()`'s nodes and edges as Mermaid builds them.
fn data_json(db: &StateDb, data: &LayoutData) -> Value {
    fn put(m: &mut Map<String, Value>, k: &str, v: Option<Value>) {
        if let Some(v) = v {
            m.insert(k.into(), v);
        }
    }
    let kinds = db.kinds();
    let nodes: Vec<Value> = data
        .nodes
        .iter()
        .zip(kinds)
        .map(|(n, kind)| {
            let mut m = Map::new();
            put(&mut m, "id", Some(json!(n.id)));
            put(&mut m, "labelStyle", Some(json!("")));
            put(&mut m, "shape", Some(json!(n.shape)));
            put(&mut m, "label", Some(json!(n.label)));
            put(&mut m, "cssClasses", Some(json!(n.css_classes)));
            put(&mut m, "cssCompiledStyles", Some(json!(n.css_compiled_styles)));
            put(&mut m, "cssStyles", n.css_styles.clone().map(Value::from));
            put(&mut m, "domId", n.dom_id.clone().map(Value::from));
            put(&mut m, "isGroup", Some(json!(n.is_group)));
            put(&mut m, "type", kind.map(Value::from));
            put(&mut m, "dir", n.dir.clone().map(Value::from));
            put(&mut m, "colorIndex", n.color_index.map(Value::from));
            if !n.padding.is_null() {
                put(&mut m, "padding", Some(n.padding.clone()));
            }
            put(&mut m, "rx", n.rx.map(Value::from));
            put(&mut m, "ry", n.ry.map(Value::from));
            put(&mut m, "look", n.look.clone());
            if !n.label_type.is_empty() {
                put(&mut m, "labelType", Some(json!(n.label_type)));
            }
            if n.center_label {
                put(&mut m, "centerLabel", Some(json!(true)));
            }
            put(&mut m, "parentId", n.parent_id.clone().map(Value::from));
            put(&mut m, "position", n.position.clone().map(Value::from));
            put(&mut m, "description", n.description.clone().map(Value::from));
            put(&mut m, "wrappingWidth", n.wrapping_width.clone());
            put(&mut m, "minWidth", n.min_width.clone());
            Value::Object(m)
        })
        .collect();
    let edges: Vec<Value> = data
        .edges
        .iter()
        .map(|e| {
            let mut m = Map::new();
            put(&mut m, "id", Some(json!(e.id)));
            put(&mut m, "start", Some(json!(e.start)));
            put(&mut m, "end", Some(json!(e.end)));
            put(&mut m, "arrowhead", e.arrowhead.clone().map(Value::from));
            put(&mut m, "arrowTypeEnd", Some(json!(e.arrow_type_end)));
            put(&mut m, "style", Some(json!(e.style.concat())));
            put(&mut m, "labelStyle", Some(json!("")));
            if !e.label_undefined {
                put(&mut m, "label", Some(json!(e.label)));
            }
            put(&mut m, "arrowheadStyle", Some(json!("fill: #333")));
            put(&mut m, "labelpos", Some(json!("c")));
            put(&mut m, "labelType", Some(json!(e.label_type)));
            put(&mut m, "thickness", e.thickness.clone().map(Value::from));
            put(&mut m, "classes", Some(json!(e.classes)));
            put(&mut m, "pattern", e.pattern.clone().map(Value::from));
            put(&mut m, "look", e.look.clone());
            Value::Object(m)
        })
        .collect();
    json!({"nodes": nodes, "edges": edges})
}

/// Every state golden's layout data compared with probe
/// `unified-data-v1`, generated region ids mapped to the database's.
#[test]
fn layout_data_matches_mermaid() {
    const FIELDS: [&str; 8] = [
        "nodes",
        "edges",
        "direction",
        "type",
        // Not `layoutAlgorithm`: Mermaid's names are aliases of zonks-flow.
        "nodeSpacing",
        "rankSpacing",
        "markers",
        "diagramId",
    ];
    let (data, tests) = fixture(include_str!("../../../../fixtures/unified-data.json"));
    let (mut total, mut failures) = (0, vec![]);
    for case in data["cases"].as_array().unwrap() {
        let case = &with_divider_ids(case);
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
            if crate::config::detect_type(text) != Some("stateDiagram") {
                continue;
            }
            let layouts = step["layouts"].as_array().unwrap();
            let input = crate::config::parser_input(text);
            let parsed = StateDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(&config));
            let Some(expected) = layouts.first() else {
                continue;
            };
            total += 1;
            let expected = decode(&serde_json::from_str(expected.as_str().unwrap()).unwrap());
            let result = parsed.map_err(|e| e.message).and_then(|mut db| {
                let data = db.data()?;
                let mut got = data_json(&db, &data);
                got["direction"] = Value::from(db.direction());
                let render_id = test["steps"][n]["render_id"].as_str().unwrap();
                let settings = LayoutSettings::new("stateDiagram", &config, render_id)?;
                for (k, v) in settings.to_json().as_object().unwrap() {
                    got[k] = v.clone();
                }
                Ok(decode(&got))
            });
            let problem = match result {
                // Inputs outside the port fail explicitly.
                Err(e) if e.contains("not implemented") => None,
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
    assert!(total > 10, "{total} layouts");
    assert!(
        failures.is_empty(),
        "{} of {total} layouts differ:\n{}",
        failures.len(),
        failures[..failures.len().min(6)].join("\n")
    );
}

/// `click` statements reach `setRootDoc` like Mermaid's and register one
/// link each.
#[test]
fn click_statements_register_links() {
    let config = |source: &str| {
        crate::config::Resolved::render(&crate::config::ConfigState::new(), source)
            .unwrap()
            .config
            .as_ref()
            .clone()
    };
    let plain = "stateDiagram-v2\nstate A {\nx\n--\ny\n}\n";
    let clicked = format!("{plain}click A \"https://example.com\" \"tip\"\n");
    let input = crate::config::parser_input(plain);
    let db = StateDb::from_input(&input, None, std::borrow::Cow::Owned(config(plain))).unwrap();
    assert!(db.links.is_empty());
    let input = crate::config::parser_input(&clicked);
    let db = StateDb::from_input(&input, None, std::borrow::Cow::Owned(config(&clicked))).unwrap();
    assert_eq!(
        db.links,
        [super::Link {
            state: "A".into(),
            url: "\"https://example.com\"".into(),
            tooltip: "\"tip\"".into()
        }]
    );
}

#[test]
fn documents_copy_and_drop_without_recursion() {
    let state = |id: &str, doc: Option<Doc>| StateStmt {
        id: id.into(),
        doc,
        ..StateStmt::default()
    };
    // A nested document whose transitions' states both hold documents,
    // nested in turn.
    let build = |levels: usize| {
        let mut doc = Doc::new(vec![Stmt::Dir("LR".into())]);
        for i in 0..levels {
            let first = Doc::new(vec![
                Stmt::Other(format!("x{i}")),
                Stmt::State(state("deep", Some(Doc::new(vec![Stmt::Other("y".into())])))),
            ]);
            let second = Doc::new(vec![Stmt::Other(format!("z{i}"))]);
            doc = Doc::new(vec![
                Stmt::State(state(&format!("s{i}"), Some(doc))),
                Stmt::Relation {
                    state1: state("a", Some(first)),
                    state2: state("b", Some(second)),
                    description: Some("d".into()),
                },
                Stmt::Other("after".into()),
            ]);
        }
        doc
    };
    let doc = build(5);
    assert_eq!(format!("{:?}", doc.clone()), format!("{:?}", build(5)));
    // Deep enough to overflow a recursive copy or drop on this stack.
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            let mut doc = Doc::new(vec![]);
            for _ in 0..200_000 {
                doc = Doc::new(vec![Stmt::State(state("s", Some(doc)))]);
            }
            drop(doc.clone());
        })
        .expect("a thread")
        .join()
        .expect("copied and dropped");
}

#[test]
fn later_descriptions_repeat_sanitization_on_changed_lines() {
    let mut db = StateDb::new(Cow::Owned(json!({"htmlLabels": true})));
    // The numeric references become the break placeholder only after the
    // first pass. The next description converts that placeholder to a break.
    let lines = ["Order title", "&#35;br&#35;<br>", "line three", "line four"];
    let statements = lines
        .into_iter()
        .map(|line| {
            Stmt::State(StateStmt {
                id: "Order".into(),
                description: Some(Description::One(line.into())),
                ..Default::default()
            })
        })
        .collect();
    db.extract(statements).unwrap();
    let node = &db.nodes[0].node;
    assert_eq!(node.label, "Order title");
    assert_eq!(node.description.as_deref().unwrap(), ["<br><br>", "line three", "line four"]);
}

/// A composite whose last concurrency region is empty draws without
/// regions, with one warning (Mermaid 13, D115); 12.4.1 failed with
/// `No such shape: divider`.
#[test]
fn trailing_empty_region_draws_without_regions() {
    for source in [
        "stateDiagram-v2\nstate X {\n a --> b\n --\n c\n --\n}\n",
        "stateDiagram-v2\nstate X {\n --\n}\nstate Y {\n a\n --\n}\n",
    ] {
        let mut s = crate::EngineSession::new(crate::fonts::default());
        let svg = s.render_svg(source, "a").unwrap_or_else(|e| panic!("{source}: {e}"));
        assert!(!svg.contains("divider-id"), "{source}");
        let warnings: Vec<_> = s.warnings().iter().map(|w| w.kind).collect();
        assert_eq!(warnings, [crate::engine::WarningKind::IgnoredStatement], "{source}");
    }
}

/// Every region of a composite is drawn with its states, without a warning.
#[test]
fn concurrency_regions_draw_their_states() {
    let source = "stateDiagram-v2\nstate X {\n one --> two\n --\n state three {\n  four\n  --\n  five\n }\n --\n six\n}\n";
    let mut s = crate::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "a").unwrap();
    for state in ["X", "one", "two", "three", "four", "five", "six"] {
        assert!(svg.contains(&format!(">{state}<")), "{state}: {svg}");
    }
    assert!(s.warnings().is_empty(), "{:?}", s.warnings());
}

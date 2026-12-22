use super::*;
use crate::config::ConfigState;
use crate::diagrams::graph::data::{LayoutData, LayoutSettings};
use crate::parse::capture::{decode, fixture};
use serde_json::{Map, json};

fn member_json(m: &ClassMember) -> Value {
    let mut o = json!({
        "memberType": m.member_type,
        "visibility": m.visibility,
        "classifier": m.classifier,
        "text": m.text,
        "id": m.id,
    });
    if let Some(p) = &m.parameters {
        o["parameters"] = json!(p);
    }
    if let Some(r) = &m.return_type {
        o["returnType"] = json!(r);
    }
    o
}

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
            put(&mut m, "isGroup", Some(json!(n.is_group)));
            put(&mut m, "shape", Some(json!(n.shape)));
            put(&mut m, "look", n.look.clone());
            put(&mut m, "parentId", n.parent_id.clone().map(Value::from));
            put(&mut m, "cssStyles", n.css_styles.clone().map(Value::from));
            if !n.padding.is_null() {
                put(&mut m, "padding", Some(n.padding.clone()));
            }
            if !n.label_type.is_empty() {
                put(&mut m, "labelType", Some(json!(n.label_type)));
            }
            if let Some(b) = &n.class_box {
                put(&mut m, "text", Some(json!(b.text)));
                put(&mut m, "cssClasses", Some(json!(n.css_classes)));
                let list = |l: &[ClassMember]| Value::from(l.iter().map(member_json).collect::<Vec<_>>());
                put(&mut m, "methods", Some(list(&b.methods)));
                put(&mut m, "members", Some(list(&b.members)));
                put(&mut m, "annotations", Some(json!(b.annotations)));
                put(&mut m, "styles", Some(json!(b.styles)));
                put(&mut m, "domId", n.dom_id.clone().map(Value::from));
                put(&mut m, "parent", b.parent.clone().map(Value::from));
                put(&mut m, "link", n.link.clone().map(Value::from));
                put(&mut m, "linkTarget", n.link_target.clone().map(Value::from));
                put(&mut m, "tooltip", n.tooltip.clone().map(Value::from));
                put(&mut m, "haveCallback", b.have_callback.map(Value::from));
                put(&mut m, "colorIndex", n.color_index.map(Value::from));
            }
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
            put(&mut m, "type", Some(json!(e.kind)));
            put(&mut m, "thickness", e.thickness.clone().map(Value::from));
            put(&mut m, "classes", Some(json!(e.classes)));
            put(&mut m, "arrowTypeStart", Some(json!(e.arrow_type_start)));
            put(&mut m, "arrowTypeEnd", Some(json!(e.arrow_type_end)));
            put(&mut m, "arrowheadStyle", Some(json!("")));
            put(&mut m, "labelStyle", e.label_style.clone().map(Value::from));
            put(&mut m, "pattern", e.pattern.clone().map(Value::from));
            put(&mut m, "look", e.look.clone());
            if e.id.starts_with("edgeNote") {
                put(&mut m, "style", Some(json!(e.style)));
            } else {
                put(&mut m, "style", Some(json!("")));
                if !e.label_undefined {
                    put(&mut m, "label", Some(json!(e.label)));
                }
                put(&mut m, "labelpos", Some(json!("c")));
                put(&mut m, "startLabelRight", Some(json!(e.start_label_right)));
                put(&mut m, "endLabelLeft", Some(json!(e.end_label_left)));
                put(&mut m, "labelType", Some(json!(e.label_type)));
            }
            Value::Object(m)
        })
        .collect();
    json!({"nodes": nodes, "edges": edges})
}

/// Every class golden's layout data compared with probe
/// `unified-data-v1`, from the case source through preprocessing,
/// parsing, `getData()` and [`LayoutSettings`]. The module-level
/// `classCounter` runs on across a case's steps.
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
        let id = case["id"].as_str().unwrap();
        let test = &tests[id];
        // Mermaid 12's class labels are Markdown: Mermaid 13's
        // `class.markdownAlwaysOn` keeps them so.
        let mut init = json!({"startOnLoad": false, "securityLevel": "strict", "class": {"markdownAlwaysOn": true}});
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
            if crate::config::detect_type(text) != Some("classDiagram") {
                continue;
            }
            let input = crate::config::parser_input(text);
            let parsed = ClassDb::from_input(&input, code.title.as_deref(), std::borrow::Cow::Borrowed(&config));
            let layouts = step["layouts"].as_array().unwrap();
            let Some(expected) = layouts.first() else {
                continue;
            };
            total += 1;
            let expected = decode(&serde_json::from_str(expected.as_str().unwrap()).unwrap());
            let result = parsed.map_err(|e| e.message).and_then(|db| {
                let mut got = data_json(&db.data()?);
                got["direction"] = Value::from(db.direction());
                let render_id = test["steps"][n]["render_id"].as_str().unwrap();
                let settings = LayoutSettings::new("classDiagram", &config, render_id)?;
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
    assert!(total > 15, "{total} layouts");
    assert!(
        failures.is_empty(),
        "{} of {total} layouts differ:\n{}",
        failures.len(),
        failures[..failures.len().min(8)].join("\n")
    );
}

#[test]
fn generic_types_pair_tildes_like_mermaid() {
    assert_eq!(parse_generic_types("List~int~"), "List<int>");
    assert_eq!(parse_generic_types("Map~K, V~"), "Map<K, V>");
    assert_eq!(parse_generic_types("A~B~C~D~"), "A<B<C>D>");
    assert_eq!(parse_generic_types("~a~b~"), "~a<b>");
    assert_eq!(parse_generic_types("x~"), "x~");
}

#[test]
fn members_parse_like_class_member() {
    let m = parse_member("+getName(int id) String$", "method").unwrap();
    assert_eq!((m.visibility.as_str(), m.id.as_str(), m.classifier.as_str()), ("+", "getName", "$"));
    assert_eq!(m.return_type.as_deref(), Some("String"));
    assert_eq!(m.text, "\\+getName(int id) : String");
    let a = parse_member("-List~int~ ids*", "attribute").unwrap();
    assert_eq!((a.id.as_str(), a.classifier.as_str()), ("List~int~ ids", "*"));
    assert_eq!(a.text, "\\-List&lt;int&gt; ids");
}

/// Namespaces, notes and lollipop interfaces carry no class of their own:
/// no `undefined` token (Mermaid's undefined `cssClasses`). A note colour
/// the theme leaves unset falls back to the `default` theme's, where
/// Mermaid writes `undefined` into the style.
#[test]
fn namespaces_notes_and_interfaces_have_no_undefined_class_or_style() {
    let source = "classDiagram\nnamespace N {\nclass A\n}\nnote for A \"hi\"\nA ()-- B\n";
    let config = json!({"themeVariables": {"noteBkgColor": "#123456", "noteBorderColor": "#654321"}});
    let db = ClassDb::from_input(source, None, std::borrow::Cow::Borrowed(&config)).unwrap();
    let data = db.data().unwrap();
    let of = |shape: &str| data.nodes.iter().find(|n| n.shape == shape).unwrap();
    for shape in ["note", "rect"] {
        assert_eq!(of(shape).css_classes, "", "{shape}");
    }
    let namespace = data.nodes.iter().find(|n| n.is_group).unwrap();
    assert_eq!(namespace.css_classes, "");
    assert!(data.nodes.iter().all(|n| !n.css_classes.contains("undefined")));
    let styles = |data: &LayoutData| data.nodes.iter().find(|n| n.shape == "note").unwrap().css_styles.clone().unwrap();
    assert_eq!(styles(&data)[2..], ["fill: #123456", "stroke: #654321"]);
    // Without the theme's note colours: the `default` theme's.
    let bare = json!({});
    let db = ClassDb::from_input(source, None, std::borrow::Cow::Borrowed(&bare)).unwrap();
    assert_eq!(styles(&db.data().unwrap())[2..], ["fill: #fff5ad", "stroke: #aaaa33"]);
}

/// Mermaid 13 applies a `classDef` to every class with its CSS class,
/// wherever the `classDef` stands; 12.4.1 only to the classes that had the
/// CSS class when the `classDef` was read.
#[test]
fn class_defs_apply_regardless_of_line_order() {
    let styles = |source: &str| {
        let config = json!({});
        let db = ClassDb::from_input(source, None, std::borrow::Cow::Borrowed(&config)).unwrap();
        db.class_defs().into_iter().map(|c| (c.id, c.styles)).collect::<Vec<_>>()
    };
    let pet = |id: &str| (id.to_owned(), vec!["fill:#f96".to_owned()]);
    assert_eq!(styles("classDiagram\nclass Cat:::pet\nclassDef pet fill:#f96\n"), [pet("Cat")]);
    assert_eq!(styles("classDiagram\nclassDef pet fill:#f96\nclass Cat:::pet\n"), [pet("Cat")]);
    assert_eq!(
        styles("classDiagram\nclassDef pet fill:#f96\nclass Dog\ncssClass \"Dog\" pet\n"),
        [pet("Dog")]
    );
    // The class's own `style` comes last and wins.
    assert_eq!(
        styles("classDiagram\nclassDef pet fill:#f96\nclass Cat:::pet\nstyle Cat fill:#000\n"),
        [("Cat".to_owned(), vec!["fill:#f96".to_owned(), "fill:#000".to_owned()])]
    );
}

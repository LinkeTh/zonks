//! Mermaid 13's `diagram-json` specs (`parse.spec.ts`, `yaml.spec.ts`,
//! `classes.spec.ts`, `fold.spec.ts`, `boxes`) and its docs examples.
use super::boxes::{RowKind, boxes};
use super::model::{Direction, Kind, Model, Value};
use super::{strict as json, yaml};
use crate::engine::{EngineSession, ErrorCategory, WarningKind};

fn parse_json(src: &str) -> Model {
    json::parse(src, None).unwrap_or_else(|f| panic!("{src:?}: {}", f.message)).0
}

fn parse_yaml(src: &str) -> Model {
    yaml::parse(src, None).unwrap_or_else(|f| panic!("{src:?}: {}", f.message)).0
}

/// The first problem's line, column and message.
type Parse = fn(&str, Option<String>) -> super::statements::Parsed<(Model, Vec<super::statements::Warned>)>;

fn problem(parse: Parse, src: &str) -> (usize, usize, String) {
    let f = parse(src, None).map(|_| ()).expect_err(src);
    let (line, column) = crate::diagnostics::line_column(src, f.at);
    (line, column, f.message)
}

fn root(m: &Model) -> &Value {
    m.root.as_ref().expect("a root")
}

fn members(v: &Value) -> Vec<(&str, &Kind)> {
    match &v.kind {
        Kind::Object(m) => m.iter().map(|m| (m.key.as_str(), &m.value.kind)).collect(),
        other => panic!("not an object: {other:?}"),
    }
}

#[test]
fn invalid_json_is_one_error_at_its_line_and_column() {
    for (src, line, column, text) in [
        ("json\n{\n  \"a\": 1,\n}", 4, 1, "no comma after the last entry"),
        ("json\n{ a: 1 }", 2, 3, "expected a key in double quotes"),
        ("json\n{ \"a\": 'x' }", 2, 8, "expected a value"),
        ("json\n{\n  // no\n  \"a\": 1 }", 3, 3, "expected a key in double quotes"),
        ("json\n{\n  %% no\n  \"a\": 1 }", 3, 3, "expected a key"),
        ("json\n{ \"a\" 1 }", 2, 7, "expected `:` after the key"),
        ("json\n[1 2]", 2, 4, "expected `,` or `]`"),
        ("json\n{ \"a\": 1", 2, 9, "expected `,` or `}`, got the end of the text"),
        ("json\n{ \"a\": \"x\n}", 2, 8, "no closing `\"`"),
        ("json\n[\"a\\qb\"]", 2, 4, "unknown escape"),
        ("json\n[\"a\tb\"]", 2, 4, "control character"),
        ("json\n[012]", 2, 2, "not a JSON number"),
        ("json\n[1.]", 2, 2, "not a JSON number"),
        ("json\n[NaN]", 2, 2, "expected a value"),
        ("json\n{}\n{}", 3, 1, "after the JSON value"),
        ("json\n[1,\u{a0}2]", 2, 4, "expected a value"),
        ("json\n[json]", 2, 2, "got `json`"),
        ("json {\"a\": 1}", 1, 6, "the header stands alone on its line"),
        ("json\ndirection TR\n{}", 2, 11, "expected `TB`, `TD`, `BT`, `LR` or `RL`"),
        ("json\ndirection\n{}", 2, 10, "got a line break"),
        ("json\ndirection TB {}", 2, 14, "the end of the line"),
        ("json\n{} direction TB", 2, 4, "after the JSON value"),
        ("json\n[direction]", 2, 2, "got `direction`"),
        ("json\n{ \"a\": TB }", 2, 8, "got `TB`"),
        ("json\n{ \"a\": accTitle }", 2, 8, "expected a value"),
        ("json\naccTitle Order\n{}", 2, 10, "expected a value"),
        ("json\n[TD]", 2, 2, "expected a value"),
    ] {
        let (l, c, message) = problem(json::parse, src);
        assert_eq!((l, c), (line, column), "{src:?}: {message}");
        assert!(message.starts_with("Invalid JSON: ") && message.contains(text), "{src:?}: {message}");
    }
    // A header alone is no diagram (D838).
    for src in ["json", "json-beta\n", "\n\n  json  \n\n", "json\naccTitle: A\n"] {
        let (.., message) = problem(json::parse, src);
        assert_eq!(message, "Invalid JSON: expected a JSON value, got the end of the text", "{src:?}");
    }
    // The depth limit (D836), a limit of the input.
    let f = json::parse(&format!("json\n{}", "[".repeat(1000)), None).map(|_| ()).unwrap_err();
    assert!(f.limit && f.message.contains("nested deeper than 256 levels"));
    assert_eq!(crate::diagnostics::line_column(&format!("json\n{}", "[".repeat(1000)), f.at), (2, 257));
    parse_json(&format!("json\n{}1{}", "[".repeat(256), "]".repeat(256)));
}

#[test]
fn valid_json_values_statements_and_escapes() {
    for body in [
        "{}",
        "[]",
        "\"s\"",
        "0",
        "-0",
        "-1.5e-10",
        "1E+2",
        "true",
        "false",
        "null",
        "{\"a\":{\"b\":[1,[2,{\"c\":null}]]}}",
        " \t{ \"a\" :\r\n 1 ,\n\n \"b\" : [ ] }  \n\n",
        r#""\"\\\/\b\f\n\r\t\u00e9\ud83d\ude00""#,
    ] {
        parse_json(&format!("json\n{body}"));
    }
    let m = parse_json("json\naccTitle: A\n{ \"a\": 1 }\naccTitle:   B   two  %% note\naccDescr {\n  x\n\n   y\n}\n");
    assert_eq!((m.acc_title.as_str(), m.acc_descr.as_str()), ("B two", "x\ny"));
    let m = parse_json("json\n\ndirection TB %% down\n{ \"a\": 1 }\n\ndirection BT\n");
    assert_eq!(m.direction, Direction::Bt);
    assert_eq!(parse_json("json\ndirection TD\n{ \"a\": 1 }").direction, Direction::Tb);
    // Comments around the value, never inside it.
    let m = parse_json("%% before\njson %% the header\n{ \"a\": \"100%% sure\" }\n%% after");
    assert!(matches!(members(root(&m))[0].1, Kind::String { value, .. } if value == "100%% sure"));
    let m = parse_json(
        r#"json
{ "k\u0041\n": "a\tb\"c\\ \/ \ud83d\ude00" }"#,
    );
    let (key, value) = members(root(&m))[0];
    assert_eq!(key, "kA\n");
    assert!(matches!(value, Kind::String { value, .. } if value == "a\tb\"c\\ / 😀"));
}

#[test]
fn values_have_paths_and_repeated_keys_their_ast_ids() {
    let (m, warnings) = json::parse("json\n{ \"a\": 1, \"first name\": [true, { \"b\": null }], \"a\": 2 }", None).unwrap();
    assert_eq!(warnings.iter().map(|w| w.0).collect::<Vec<_>>(), [WarningKind::DuplicateKey]);
    let mut paths = vec![];
    fn walk(v: &Value, out: &mut Vec<(String, String)>) {
        out.push((v.path.clone(), v.ast.clone()));
        match &v.kind {
            Kind::Object(m) => m.iter().for_each(|m| walk(&m.value, out)),
            Kind::Array(i) => i.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    walk(root(&m), &mut paths);
    let expected = [
        ("$", "$"),
        ("a", "a"),
        ("[\"first name\"]", "[\"first name\"]"),
        ("[\"first name\"][0]", "[\"first name\"][0]"),
        ("[\"first name\"][1]", "[\"first name\"][1]"),
        ("[\"first name\"][1].b", "[\"first name\"][1].b"),
        ("a", "a@2"),
    ];
    assert_eq!(paths, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
}

#[test]
fn class_style_and_fold_statements_resolve_their_paths() {
    let src = "json\nclassDef hot fill:#f96,stroke:#333\nclassDef hot,cold color:red\nclass a,[\"first name\"][1].b hot\nstyle $ stroke:#123\nnope.x@{ view: collapsed }\n$@{ view: collapsed }\ne@{ view: collapsed }\nf@{ view: collapsed }\nf@{ view: expanded }\n{ \"a\": 1, \"first name\": [true, { \"b\": null }], \"e\": {}, \"f\": [1] }";
    let (m, warnings) = json::parse(src, None).unwrap();
    assert_eq!(
        m.class_defs,
        [
            ("hot".to_owned(), vec!["fill:#f96".to_owned(), "stroke:#333".into(), "color:red".into()]),
            ("cold".to_owned(), vec!["color:red".to_owned()])
        ]
    );
    let styled: Vec<_> = m.styled.iter().map(|s| (s.ast.as_str(), s.classes.clone(), s.styles.clone())).collect();
    assert_eq!(
        styled,
        [
            ("a", vec!["hot".to_owned()], vec![]),
            ("[\"first name\"][1].b", vec!["hot".to_owned()], vec![]),
            ("$", vec![], vec!["stroke:#123".to_owned()])
        ]
    );
    assert_eq!((m.folded.clone(), m.expanded.clone()), (vec![], vec!["f".to_owned()]));
    let kinds: Vec<_> = warnings.iter().map(|w| w.0).collect();
    assert_eq!(
        kinds,
        [WarningKind::UnknownTarget, WarningKind::IgnoredStatement, WarningKind::IgnoredStatement]
    );
    // Bad statements fail.
    for (src, text) in [
        ("json\nclassDef 1bad fill:red\n{}", "is not a class name"),
        ("json\nclassDef hot\n{}", "expected the styles"),
        ("json\nstyle a,b fill:red\n{}", "`style` names one path"),
        ("json\nclass a..b hot\n{}", "this is not a path"),
        ("json\na@{ view: open }\n{}", "takes only `view: collapsed` or `view: expanded`"),
        ("json\na@{ view: collapsed } x\n{}", "the end of the line"),
    ] {
        let (.., message) = problem(json::parse, src);
        assert!(message.contains(text), "{src:?}: {message}");
    }
}

#[test]
fn yaml_documents_read_into_the_model() {
    let m = parse_yaml("yaml\n---\na: 1\n...\n# done\n");
    assert!(matches!(members(root(&m))[..], [("a", Kind::Number(n))] if n == "1"));
    let m = parse_yaml("  yaml\n  ---\n  services:\n    web: nginx\n");
    assert_eq!(members(root(&m))[0].0, "services");
    parse_yaml("yaml\r\na: 1\r\nb: [2, 3]\r\n");
    let m = parse_yaml("yaml\na: ?x\nc: \"hello ? world\"\ne: foo!bar\ng: |\n  ? in block\n  ---\n  !tag\n---foo: 1\n...bar: 2\n---#baz: 3\n");
    let keys: Vec<_> = members(root(&m)).iter().map(|(k, _)| *k).collect();
    assert_eq!(keys, ["a", "c", "e", "g", "---foo", "...bar", "---#baz"]);
    // Literal blocks keep their lines; folded and quoted strings do not.
    let m = parse_yaml("yaml\nclip: |\n  line 1\n  line 2\nfolded: >\n  joined\n  line\nquoted: \"a\\nb\"\n");
    let kinds: Vec<_> = members(root(&m)).into_iter().map(|(_, k)| k.clone()).collect();
    assert_eq!(
        kinds,
        [
            Kind::String {
                value: "line 1\nline 2\n".into(),
                multiline: true
            },
            Kind::String {
                value: "joined line\n".into(),
                multiline: false
            },
            Kind::String {
                value: "a\nb".into(),
                multiline: false
            },
        ]
    );
    // Numbers as written; the JSON schema's scalars.
    let m = parse_yaml(
        "yaml\nfloat: 1.0 # c\nhex: 0x1F\ninf: -.Inf\nnan: .nan\nzero: 0123\nb: [True, FALSE]\nn: [Null, ~]\nempty:\ns: [\"1.0\", 1.2.3, 1_000, Infinity, yes]\n",
    );
    let m = members(root(&m));
    for (k, text) in [("float", "1.0"), ("hex", "0x1F"), ("inf", "-.Inf"), ("nan", ".nan"), ("zero", "0123")] {
        assert!(m.iter().any(|(key, v)| *key == k && matches!(v, Kind::Number(t) if t == text)), "{k}");
    }
    assert!(matches!(m.iter().find(|(k, _)| *k == "empty").unwrap().1, Kind::Null));
    let Kind::Array(strings) = m.iter().find(|(k, _)| *k == "s").unwrap().1 else {
        panic!()
    };
    assert!(strings.iter().all(|v| matches!(v.kind, Kind::String { .. })));
    // Statements before the body; `direction: LR` is a key.
    let m = parse_yaml("yaml\ndirection TB\nclass a hot\ndirection: LR\na: 1\n");
    assert_eq!(m.direction, Direction::Tb);
    assert_eq!(members(root(&m))[0].0, "direction");
    // Duplicate keys are kept, with warnings.
    let (m, w) = yaml::parse("yaml\na: 1\nb: { k: 10, k : 20 }\na:\n  x: 2\na: 3\n", None).unwrap();
    assert_eq!(w.len(), 3);
    assert_eq!(members(root(&m)).len(), 4);
}

#[test]
fn yaml_errors() {
    for (src, line, column) in [
        ("yaml\na: [1, 2", 2, 4),
        ("yaml\na:\n  b: 1\n c: 2", 4, 2),
        ("yaml a: 1", 1, 6),
        ("yaml\na: !str 1", 2, 4),
        ("yaml\n[ !tag 1 ]", 2, 3),
        ("yaml\nreplica: *db", 2, 10),
        ("yaml\na: 1\n---\nb: 2", 3, 1),
        ("yaml\n--- a: 1", 2, 1),
        ("yaml\n---\na: 1\n---\nb: 2", 4, 1),
        ("yaml\na: 1\n...\nb: 2", 4, 1),
        ("yaml\n...\na: 1", 3, 1),
        ("yaml\n", 2, 1),
    ] {
        let f = yaml::parse(src, None).map(|_| ()).expect_err(src);
        let (l, c) = crate::diagnostics::line_column(src, f.at);
        assert!(f.message.starts_with("Invalid YAML"), "{src:?}: {}", f.message);
        // granit-parser reports its own positions for syntax errors; the
        // line is the same.
        assert_eq!(l, line, "{src:?}: {} (column {c}, expected {column})", f.message);
    }
}

#[test]
fn yaml_aliases_link_to_their_anchors() {
    let m = parse_yaml("yaml\nbase: &b\n  x: 1\ncopy: *b\nname: &n hello\nagain: *n\n");
    let m2 = members(root(&m));
    assert!(matches!(m2[1].1, Kind::Alias { name, target, scalar: None } if name == "b" && target == "base"));
    assert!(matches!(m2[3].1, Kind::Alias { name, scalar: Some(_), .. } if name == "n"));
    let model = parse_yaml("yaml\nbase: &b\n  x: 1\ncopy: *b\nname: &n \"#ff0000\"\nagain: *n\n");
    let b = boxes(&model, None);
    let rows = &b[0].rows;
    assert_eq!(rows[1].lines, ["*b"]);
    assert_eq!(rows[1].aliases, ["base"]);
    assert_eq!(rows[3].lines, ["#ff0000 (*n)"]);
    assert_eq!(rows[3].swatch_text.as_deref(), Some("#ff0000"));
}

#[test]
fn boxes_fan_out_fold_and_summarize() {
    let m = parse_json(
        "json\nb@{ view: collapsed }\nlist[1]@{ view: collapsed }\n{ \"a\": [1, \"x\"], \"b\": { \"c\": 1 }, \"list\": [{ \"k\": 1 }, { \"k\": 2 }], \"e\": [], \"n\": null, \"s\": \"a\\nb\" }",
    );
    let b = boxes(&m, None);
    let headers: Vec<_> = b.iter().map(|b| (b.header.clone(), b.stub)).collect();
    assert_eq!(
        headers,
        [
            (None, false),
            (Some("a".to_owned()), false),
            (Some("list[0]".to_owned()), false),
            (Some("list[1]".to_owned()), true)
        ]
    );
    let rows: Vec<_> = b[0].rows.iter().map(|r| (r.lines[0].as_str(), r.kind, r.folded)).collect();
    assert_eq!(
        rows,
        [
            ("[2 items]", RowKind::Summary, false),
            ("{1 key}", RowKind::Summary, true),
            ("[2 items]", RowKind::Summary, false),
            ("[ ]", RowKind::Empty, false),
            ("null", RowKind::Null, false),
            ("a\\nb", RowKind::String, false),
        ]
    );
    assert_eq!(b[0].rows[2].children, ["list[0]", "list[1]"]);
    assert!(b[1].rows[0].index);
    // `json.collapseDepth`, with `view: expanded` keeping a subtree open.
    let m = parse_json("json\nx@{ view: expanded }\n{ \"x\": { \"y\": { \"z\": 1 } }, \"w\": { \"v\": 1 } }");
    let b = boxes(&m, Some(0.0));
    assert_eq!(b.iter().map(|b| b.path.as_str()).collect::<Vec<_>>(), ["$", "x", "x.y"]);
    assert!(b[0].rows[1].folded);
}

fn render(src: &str) -> (String, Vec<crate::engine::Warning>) {
    let mut session = EngineSession::new(crate::fonts::default());
    let svg = session.render_svg(src, "j").unwrap_or_else(|e| panic!("{src}: {e}"));
    roxmltree::Document::parse(&svg).unwrap();
    (svg, session.warnings().to_vec())
}

#[test]
fn json_and_yaml_render_their_content() {
    assert_eq!(crate::detect("json\n{}").unwrap().family, "json");
    assert_eq!(crate::detect("%% c\njson-beta\n{}").unwrap().family, "json");
    assert_eq!(crate::detect("yaml\na: 1").unwrap().family, "yaml");
    assert!(crate::detect("jsonx\n{}").is_none() && crate::detect("{\"a\": 1}").is_none());
    let (svg, _) = render(
        "---\ntitle: Service Manifest\n---\njson\ndirection LR\nclassDef accent fill:#fef3c7,stroke:#d97706\n\n{\n  \"service\": \"checkout\",\n  \"color\": \"#ff8800\",\n  \"regions\": [\"us-east\", \"eu-west\"],\n  \"retry\": { \"attempts\": 3 }\n}\n\nclass retry accent\n",
    );
    for text in [
        ">Service Manifest<",
        ">service<",
        ">checkout<",
        ">[2 items]<",
        ">us-east<",
        ">attempts<",
        ">3<",
        "class=\"json-swatch\"",
        "fill=\"#ff8800\"",
        "fill:#fef3c7",
        "aria-roledescription=\"json\"",
    ] {
        assert!(svg.contains(text) || svg.contains(&text.replace("fill:", "fill=\"")), "{text}: {svg}");
    }
    let (svg, warnings) = render("yaml\nbase: &b\n  x: 1\ncopy: *b\na: 1\na: 2\n");
    assert!(svg.contains("json-edge json-alias") && svg.contains(">*b<"), "{svg}");
    assert!(
        warnings.iter().any(|w| w.kind == WarningKind::DuplicateKey && w.location.is_some()),
        "{warnings:?}"
    );
    // Every direction lays out.
    for d in ["LR", "RL", "TB", "BT"] {
        render(&format!(
            "json\ndirection {d}\n{{ \"a\": {{ \"b\": [{{ \"c\": 1 }}, {{ \"d\": 2 }}] }}, \"e\": [1, 2] }}"
        ));
    }
    // A parse error is located in the source, front matter included.
    let mut session = EngineSession::new(crate::fonts::default());
    let e = session.render_svg("---\ntitle: T\n---\njson\n{ \"a\": }", "j").unwrap_err();
    assert_eq!(e.category, ErrorCategory::Parse, "{e}");
    assert!(e.to_string().contains("line 5, column 8"), "{e}");
    // An unsupported style declaration is left out with a warning.
    let (_, warnings) = render("json\nstyle a stroke-dashoffset:3\n{ \"a\": 1 }");
    assert!(warnings.iter().any(|w| w.kind == WarningKind::UnsupportedStyle), "{warnings:?}");
}

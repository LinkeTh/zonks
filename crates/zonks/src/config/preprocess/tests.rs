use super::*;
use serde_json::json;

#[test]
fn front_matter_matches_the_upstream_regex() {
    let text = "---\ntitle: T\nconfig:\n  theme: dark\n---\ngraph TD\n";
    let front = match_front_matter(text).unwrap();
    assert_eq!(front.body, "title: T\nconfig:\n  theme: dark");
    assert_eq!(&text[front.length..], "graph TD\n");
    assert!(match_front_matter("---graph").is_none());
    assert!(match_front_matter("---\na: 1\n----\nx").is_none());
    let duplicate = extract_front_matter("---\ntitle: A\ntitle: B\n---\ngraph TD\n").err().unwrap();
    assert_eq!(duplicate, "invalid YAML frontmatter: duplicate key `title` at line 3, column 1");
}

#[test]
fn directives_merge_into_config_with_wrap_and_relocation() {
    let keys = |_: &str| true;
    let out = preprocess(
        "%%{init: {'theme': 'dark', 'config': {'curve': 'basis'}}}%%\n%%{wrap}%%\ngraph TD\nA",
        &keys,
    )
    .unwrap();
    assert_eq!(out.config, json!({"theme": "dark", "flowchart": {"curve": "basis"}, "wrap": true}));
    assert_eq!(remove_directives("%%{init: {}}%%\ngraph TD"), "\ngraph TD");
    assert_eq!(detect_type("%% c\ngraph TD"), Some("flowchart-v2"));
    assert_eq!(detect_type("sequenceDiagram"), Some("sequence"));
    assert_eq!(detect_type("nothing"), None);
    // Headers are case-sensitive like the renderers' (Mermaid's railroad
    // and wardley grammars reject what their detectors accept).
    assert_eq!(detect_type("railroad-ebnf-beta"), Some("railroadEbnf"));
    for head in ["RAILROAD-BETA", "Railroad-ebnf-beta", "WARDLEY-BETA"] {
        assert_eq!(detect_type(head), None, "{head}");
    }
}

#[test]
fn max_text_size_coerces_like_javascript() {
    let swap = |v: Value| render_text("ab", &serde_json::json!({ "maxTextSize": v }));
    assert_eq!(swap(json!(1)).unwrap(), MAX_TEXTLENGTH_EXCEEDED_MSG);
    assert_eq!(swap(json!("1")).unwrap(), MAX_TEXTLENGTH_EXCEEDED_MSG);
    assert_eq!(swap(json!(false)).unwrap(), MAX_TEXTLENGTH_EXCEEDED_MSG);
    assert_eq!(swap(json!(" 2 ")).unwrap(), "ab");
    assert_eq!(swap(Value::Null).unwrap(), "ab");
    assert!(swap(json!("0x1")).is_err());
    assert!(swap(json!([1])).is_err());
}

#[test]
fn strips_comments_and_encodes_entities_like_mermaid() {
    // Expectations from the upstream functions in Node.
    assert_eq!(cleanup_comments("\n\n%% a\nA\n"), "A\n");
    assert_eq!(cleanup_comments("%%\nA"), "%%\nA");
    assert_eq!(cleanup_comments("  %%{x}\n%%y"), "%%{x}\n");
    assert_eq!(cleanup_comments("A\n  \t%% c\nB %% d\n%%"), "A\nB %% d\n%%");
    assert_eq!(cleanup_comments("\u{2028}%% x\nB"), "B");
    assert_eq!(cleanup_comments("\u{a0}%%z\n\u{feff}Q"), "Q");
    assert_eq!(cleanup_comments("%%{init}%%\n%% x"), "%%{init}%%\n");
    assert_eq!(
        parser_input("style a fill:#f00;stroke:#0f0;"),
        "style a fill:\u{fb02}\u{b0}f00\u{b6}\u{df}stroke:#0f0\n"
    );
    assert_eq!(parser_input("style a fill: #f00;"), "style a fill: \u{fb02}\u{b0}f00\u{b6}\u{df}\n");
    assert_eq!(
        parser_input("A[#quot; x #35;] ;"),
        "A[\u{fb02}\u{b0}quot\u{b6}\u{df} x \u{fb02}\u{b0}\u{b0}35\u{b6}\u{df}] ;\n"
    );
    assert_eq!(
        parser_input("classDef c fill:#fff;\nstyle x color:#000 ; done;"),
        "classDef c fill:#fff\nstyle x color:#000 ; done\n"
    );
    assert_eq!(parser_input("stylex:#a;b;"), "stylex:\u{fb02}\u{b0}a\u{b6}\u{df}b\n");
    assert_eq!(parser_input("#;#_;#\u{e9};"), "#;\u{fb02}\u{b0}_\u{b6}\u{df}#\u{e9};\n");
    assert_eq!(parser_input("style:#a;\u{2028}x;"), "style:#a\u{2028}x;\n");
    assert_eq!(parser_input("x style a:b #c; d:#e;f"), "x style a:b \u{fb02}\u{b0}c\u{b6}\u{df} d:#ef\n");
}

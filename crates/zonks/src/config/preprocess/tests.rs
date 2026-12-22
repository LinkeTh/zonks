use super::*;
use serde_json::json;

#[test]
fn front_matter_is_read_as_mermaid_13_reads_it() {
    let text = "---\ntitle: T\nconfig:\n  theme: dark\n---\ngraph TD\n";
    let front = match_front_matter(text).unwrap();
    assert_eq!(front.body, Some("title: T\nconfig:\n  theme: dark"));
    assert_eq!(&text[front.end..], "graph TD\n");
    assert!(match_front_matter("---graph").is_none());
    assert!(match_front_matter("---\na: 1\n----\nx").is_none());
    let duplicate = preprocess("---\ntitle: A\ntitle: B\n---\ngraph TD\n", &|_| true).err().unwrap();
    assert_eq!(duplicate, "invalid YAML frontmatter: duplicate key `title` at line 3, column 1");

    // The title, the theme, whether a block is skipped, and the text left.
    let read = |source: &str| {
        let code = preprocess(source, &|_| true).unwrap();
        assert_eq!(code.detected, Some("pie"), "{source:?}");
        assert_eq!(code.cleaned, "pie\n", "{source:?}");
        let theme = code.config.get("theme").and_then(|t| t.as_str()).map(str::to_owned);
        (code.title, theme, code.unread_front_matter)
    };
    let title = Some("T".to_owned());
    let dark = Some("dark".to_owned());
    for (source, want) in [
        // After blank lines, comments and whole directives, which apply; one
        // in a comment line does not.
        ("\n---\ntitle: T\n---\npie\n", (title.clone(), None, None)),
        ("\n    ---\n    title: T\n    ---  \n    pie\n", (title.clone(), None, None)),
        (
            "%% c\n%%{init: {\"theme\": \"dark\"}}%%\n---\ntitle: T\n---\npie\n",
            (title.clone(), dark.clone(), None),
        ),
        (
            "%% %%{init: {\"theme\": \"dark\"}}%%\n---\ntitle: T\n---\npie\n",
            (title.clone(), None, None),
        ),
        // Empty, and with the document start marker of its YAML.
        ("---\n---\npie\n", (None, None, None)),
        ("---\n\n---\npie\n", (None, None, None)),
        ("---\n\n---\ntitle: T\n---\npie\n", (title.clone(), None, None)),
        // Closed at another indentation, and a second block: skipped.
        ("  ---\n  title: T\n---\npie\n", (None, None, Some(0))),
        ("---\ntitle: T\n---\n---\ntitle: U\n---\npie\n", (title.clone(), None, Some(17))),
        (
            "%%{init: {\"theme\":\n\"dark\"}}%%\n---\ntitle: T\n---\npie\n",
            (None, dark.clone(), Some(30)),
        ),
    ] {
        assert_eq!(read(source), want, "{source:?}");
    }
    // Never closed.
    for source in ["---\ntitle: T\npie\n", "\n  ---\n  title: T\npie\n", "---\n", "\n\n"] {
        assert!(match_front_matter(source).is_none(), "{source:?}");
    }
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

#[test]
fn detects_mermaid_13_headers() {
    for (text, want) in [
        ("venn", Some("venn")),
        ("venn-betax", Some("venn")),
        ("vennx", None),
        ("venn-x", None),
        ("treeView\n", Some("treeView")),
        ("radar: x", Some("radar")),
        ("radarx", None),
        ("wardley", Some("wardley")),
        ("swimlane LR", Some("swimlane")),
        ("swimlane-beta TD", Some("swimlane")),
        ("swimlanes", None),
        ("cynefin:", Some("cynefin")),
        ("cynefin\n", Some("cynefin")),
        ("cynefinx", None),
        ("usecase\n", Some("usecase")),
        ("usecase-x", None),
        ("railroad\n", Some("railroad")),
        ("railroad-ebnf", Some("railroadEbnf")),
        ("railroad-abnf-beta", Some("railroadAbnf")),
        ("railroad-peg\n", Some("railroadPeg")),
        ("railroad-x", None),
        ("architecture", Some("architecture")),
        ("zenuml", Some("zenuml")),
        ("zenumlx", None),
        // D451: C4 headers anchored and word-bounded.
        ("C4Container\n", Some("c4")),
        ("C4Contextx", None),
        ("graph TD\nC4Container --> B", Some("flowchart-v2")),
        ("sequenceDiagram\nC4Dynamic->>B: x", Some("sequence")),
    ] {
        assert_eq!(detect_type(text), want, "{text:?}");
    }
}

#[test]
fn a_byte_order_mark_is_no_text() {
    const BOM: char = '\u{feff}';
    let read = |source: &str| {
        let code = crate::config::preprocess_diagram(source).unwrap();
        (code.detected, code.title, code.cleaned, code.config)
    };
    let source = "---\ntitle: T\nconfig:\n  theme: forest\n---\npie\n  \"a\": 1\n";
    assert_eq!(read(&format!("{BOM}{source}")), read(source));
    assert_eq!(detect_type(&format!("{BOM}{source}")), Some("pie"));
    let source = "%%{init: {\"theme\": \"dark\"}}%%\nflowchart LR\n  A\n";
    assert_eq!(read(&format!("{BOM}{source}")), read(source));
    // White space to the detectors elsewhere before the header.
    for source in [
        "\u{feff}sequenceDiagram\n",
        "\u{feff}\u{feff}sequenceDiagram\n",
        "\n \u{feff}sequenceDiagram\n",
        "---\ntitle: T\n---\n\u{feff}sequenceDiagram\n",
    ] {
        assert_eq!(detect_type(source), Some("sequence"), "{source:?}");
        assert_eq!(read(source).2, "sequenceDiagram\n", "{source:?}");
    }
}

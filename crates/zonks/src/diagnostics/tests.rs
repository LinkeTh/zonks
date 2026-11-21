use super::*;

#[test]
fn sites_become_message_suffix_and_typed_fields() {
    let error = Err::<(), _>(anyhow::anyhow!("shape bowTieRect is not implemented"))
        .at(Site::Node { id: "C".into() })
        .at(Site::Source { line: 3, column: 9 })
        .at(Site::Stage("flowchart measurement"))
        .unwrap_err();
    let d = describe(&error);
    assert_eq!(
        d.message,
        "shape bowTieRect is not implemented [node `C`; line 3, column 9; flowchart measurement]"
    );
    assert_eq!(d.location, Some(crate::engine::Location { line: 3, column: 9 }));
    assert_eq!(
        d.sites,
        crate::engine::Sites {
            node: Some("C".into()),
            stage: Some("flowchart measurement".into()),
            ..Default::default()
        }
    );
    assert!(!d.parse);
    let plain = describe(&anyhow::anyhow!("x").context("while y"));
    assert_eq!(
        (plain.message.as_str(), plain.sites, plain.location),
        ("while y: x", crate::engine::Sites::default(), None)
    );
}

#[test]
fn source_positions_survive_preprocessing() {
    let pre = |source: &str| crate::config::preprocess_diagram(source).unwrap();
    let source = "---\ntitle: T\n---\nflowchart TD\n  %% B is special\n  A --> B\n  B --> Cx\n";
    let code = pre(source);
    let cleaned = code.cleaned.as_str();
    assert_eq!(cleaned, "flowchart TD\n  A --> B\n  B --> Cx\n");
    let input = format!("{cleaned}\n");
    let map = SourceMap::new(&code, &input);
    // `B` on line 3 of the cleaned text is line 6 of the source, not
    // the comment.
    let b = cleaned.find("B\n").unwrap();
    assert_eq!(map.position(b), Some((6, 9)));
    assert_eq!(map.position(cleaned.find("Cx").unwrap()), Some((7, 9)));
    // An input with other lines maps nothing.
    let other = SourceMap::new(&code, "flowchart TD\n  A --> B\n");
    assert_eq!(other.position(0), None);
    assert_eq!(line_column("ab\ncd", 4), (2, 2));
    // The front matter is the one preprocessing found: CRLF line breaks,
    // an indented block and a `---` inside its body.
    for source in [
        "---\r\ntitle: T\r\n---\r\nflowchart TD\r\n  A --> Cx\r\n",
        "  ---\n  title: T\n  ---\nflowchart TD\n  A --> Cx\n",
        "---\ntitle: T\n  ---\n---\nflowchart TD\n  A --> Cx\n",
        // A lone CR is a line break of the normalized source.
        "---\rtitle: T\r---\rflowchart TD\n  A --> Cx\n",
    ] {
        let code = pre(source);
        let input = format!("{}\n", code.cleaned);
        let map = SourceMap::new(&code, &input);
        let lines = source.matches(['\n', '\r']).count() - source.matches("\r\n").count();
        assert_eq!(map.position(input.find("Cx").unwrap()), Some((lines, 9)), "{source:?}");
    }
    // A line rewritten in place (entity placeholders) maps up to the
    // rewrite; after it, nothing.
    let source = "flowchart TD\n  A[\"#35;\"] --> B)\n  C --> D)\n";
    let code = pre(source);
    let input = crate::config::parser_input(&code.cleaned);
    let map = SourceMap::new(&code, &input);
    assert_eq!(map.position(input.find("A[").unwrap()), Some((2, 3)));
    assert_eq!(map.position(input.find("B)").unwrap()), None);
    assert_eq!(map.position(input.find("D)").unwrap()), Some((3, 9)));
    assert_eq!(map.position(input.len()), Some((3, 11)));
    // A dropped declaration semicolon: the offset at the deletion maps
    // nothing, the end of the input is the end of the content.
    let source = "flowchart TD\n  style A fill:#fff;)\n  style B fill:#fff;";
    let code = pre(source);
    let input = crate::config::parser_input(&code.cleaned);
    let map = SourceMap::new(&code, &input);
    assert_eq!(map.position(input.find(')').unwrap()), None);
    assert_eq!(map.position(input.find("fill").unwrap()), Some((2, 11)));
    assert_eq!(map.position(input.len() - 1), Some((3, 21)));
    // Other rewrites (lines joined or dropped) map nothing, even with
    // balanced line counts.
    let source = "flowchart TD\nA{B}\n\n)\n";
    let code = pre(source);
    let map = SourceMap::new(&code, "flowchart TD\nA{B}\n)\n\n");
    assert_eq!(map.position("flowchart TD\nA{B}\n".len()), None);
}

#[test]
fn layout_errors_read_as_their_kind_and_messages() {
    let input = anyhow::Error::new(zonks_flow::LayoutError::InvalidInput(vec![
        zonks_flow::Diagnostic::new("a", "first"),
        zonks_flow::Diagnostic::new("b", "second"),
    ]))
    .context("flowchart layout (zonks-flow)");
    assert_eq!(
        describe(&input).cause,
        "flowchart layout (zonks-flow): invalid layout input: first; second"
    );
    let budget = anyhow::Error::new(zonks_flow::LayoutError::BudgetExhausted(zonks_flow::Diagnostic::new(
        "route-search-budget",
        "",
    )));
    assert_eq!(describe(&budget).cause, "layout budget exhausted: route-search-budget");
}

use super::lexer::{K, tokens};
use super::*;

#[test]
fn rewrites_closing_braces_like_javascript() {
    assert_eq!(rewrite_closing_braces("a}  \n \nb} c\n"), "a}\nb} c\n");
    assert_eq!(rewrite_closing_braces("a}  \n\nb"), "a}\nb");
}

#[test]
fn agentflow_keeps_blank_lines_after_closing_braces() {
    assert_eq!(rewrite_closing_braces_on_line("a}  \n\nb} \r\nc}x"), "a}\n\nb}\nc}x");
}

fn kinds(text: &str, dialect: Dialect) -> Vec<(K, &str)> {
    let (tokens, error) = tokens(text, dialect);
    assert_eq!(error, None, "{text:?}");
    tokens.into_iter().map(|t| (t.kind, t.text)).collect()
}

#[test]
fn lexes_links_with_the_rules_backtracking() {
    use K::*;
    let flow = |t| kinds(t, Dialect::Flowchart);
    assert_eq!(
        flow("graph TD\na--->b"),
        [
            (Graph, "graph"),
            (Dir, " TD"),
            (Newline, "\n"),
            (NodeString, "a"),
            (Link, "--->"),
            (NodeString, "b"),
            (Eof, "")
        ]
    );
    // `--+[-xo>]`: the last dash may end the link; `-->` needs two.
    assert_eq!(flow("graph\na---b")[3], (Link, "---"));
    assert_eq!(flow("graph\na-- x -->b")[3..6], [(StartLink, "-- "), (EdgeText, "x"), (Link, " -->")]);
    assert_eq!(flow("graph\na -.-> b")[3], (Link, " -.-> "));
    assert_eq!(flow("graph\na ~~~ b")[3], (Link, " ~~~ "));
    // `[^\s"]+@(?=[^{"])`: the run's last such `@`.
    assert_eq!(flow("graph\na@b@{ x }")[2..4], [(LinkId, "a@"), (NodeString, "b")]);
    assert_eq!(flow("graph\ne1@-->b")[2..4], [(LinkId, "e1@"), (Link, "-->")]);
    // Brackets, parentheses, braces and `|` end the run (12.3.0's rule,
    // jdi #692): `A[me@example.com]` is a node with a text.
    assert_eq!(flow("graph\nA[me@example.com] --> B")[2..4], [(NodeString, "A"), (Sqs, "[")]);
    assert_eq!(flow("graph\nA(x@y) --> B")[2], (NodeString, "A"));
    // Agentflow keeps `[^\s"]+@(?=[^{"])`.
    let (agentflow, _) = tokens("agentflow\nA[me@example.com] --> B", Dialect::Agentflow);
    assert_eq!((agentflow[2].kind, agentflow[2].text), (LinkId, "A[me@"));
}

#[test]
fn lexes_direction_statements_by_the_lines_last_direction() {
    use K::*;
    let flow = |t| kinds(t, Dialect::Flowchart);
    assert_eq!(
        flow("graph\nx direction LR y direction TB z")[2],
        (Direction("TB"), "x direction LR y direction TB z")
    );
    assert_eq!(flow("graph\nx direction LR y")[2], (Direction("LR"), "x direction LR y"));
}

#[test]
fn reads_the_direction_after_the_first_graph_keyword_only() {
    use K::*;
    let flow = kinds("graph LR\nsubgraph graph\nend", Dialect::Flowchart);
    assert_eq!(flow[1], (Dir, " LR"));
    assert_eq!(flow[5], (Graph, "graph"));
    assert_eq!(flow[6], (Newline, "\n"));
}

#[test]
fn agentflow_lexes_comments_and_single_spaces() {
    use K::*;
    assert_eq!(
        kinds("agentflow-beta\n  a %% note\n", Dialect::Agentflow)[2..],
        [
            (Space, " "),
            (Space, " "),
            (NodeString, "a"),
            (Comment, " %% note"),
            (Newline, "\n"),
            (Eof, "")
        ]
    );
}

fn error(src: &str) -> (String, usize) {
    let input = Dialect::Flowchart.parser_input(src);
    let db = crate::diagrams::flowchart::db::FlowDb::from_input(&input, None, std::borrow::Cow::Owned(serde_json::json!({})));
    let e = db.err().expect("a parse failure");
    (e.message, e.offset.expect("an offset"))
}

#[test]
fn failures_name_the_token_found() {
    // A quoted label after label text (`text -> text textToken` takes no
    // string).
    assert_eq!(
        error("graph\nb[x \"y\"]\n"),
        ("expected the end of the shape, found a quoted string".into(), 11)
    );
    assert_eq!(error("graph\na --> b)\n"), ("unexpected `)` in a flowchart".into(), 13));
}

#[test]
fn a_link_that_starts_a_line_is_named_where_it_starts() {
    // `x--` lexes as a link with an `x` arrowhead (as in Mermaid), taking
    // the line break before it.
    let (message, offset) = error("flowchart TB\nx-->y\n");
    assert!(
        message.starts_with("expected a line break, found the link `x-->`; a node named `x` or `o`"),
        "{message}"
    );
    assert_eq!(offset, 13);
}

/// The `Direction*` rules are skipped only where they cannot match: the
/// tokens equal those of trying them everywhere.
#[test]
fn direction_look_ahead_keeps_the_tokens() {
    use super::lexer::tokens_trying_directions;
    let texts = [
        "direction TB\nflowchart LR\nA-->B",
        "flowchart LR\nsubgraph s\ndirection BT\nA-->B\nend\n",
        "flowchart LR\nsubgraph s\n  direction\n  RL\nA\nend\n",
        "flowchart LR\nA[direction LR] --> B[\"direction TD\"]\nsubgraph x [direction]\ndirection TD\nend",
        "graph TD\nA-- direction LR -->B\nB---|direction\tRL|C\nC-.direction BT.->D\nD==direction TB==>E",
        "flowchart TB\ndirection RL direction LR\ndirectionLR\ndirection\r\nTB\u{2028}direction BT",
        "flowchart LR\nA@{ label: \"direction LR\" }\n%% direction TB\naccTitle: direction BT\nclick A call f(\"direction LR\")\n",
        "flowchart LR\nsubgraph a\ndirection LR\nsubgraph b\ndirection TB\nend\nend\nA:::direction --> direction",
        "flowchart LR\nA --> B\ndirect",
        "flowchart LR\nA --> Bdirection",
        "direction",
        "",
    ];
    fn key<'a>((tokens, error): (Vec<crate::parse::jison_lex::Token<'a, K>>, Option<usize>)) -> (Vec<(K, &'a str, usize)>, Option<usize>) {
        (tokens.into_iter().map(|t| (t.kind, t.text, t.at)).collect(), error)
    }
    for text in texts {
        for dialect in [Dialect::Flowchart, Dialect::Agentflow] {
            assert_eq!(key(tokens(text, dialect)), key(tokens_trying_directions(text, dialect)), "{text:?}");
        }
    }
}

/// The edges (`id`, `start`, `end`) of a flowchart.
fn edges(source: &str) -> Result<Vec<(String, String, String)>, String> {
    let config = serde_json::json!({});
    let db = super::super::db::FlowDb::from_input(source, None, std::borrow::Cow::Borrowed(&config)).map_err(|e| e.message)?;
    let data = db.data()?;
    Ok(data.edges.into_iter().map(|e| (e.id, e.start, e.end)).collect())
}

/// Mermaid 12.3+'s edge id rule `[^\s"\[\](){}|]+@(?=[^{"])` and 12.4.1's
/// `withShape spaceList` (#7032, `flow-edges.spec.js`): an edge id right
/// after a node's brackets or shape data, an `@` inside a label.
#[test]
fn edge_ids_follow_node_brackets_and_shape_data() {
    let e1 = |a: &str, b: &str| ("e1".to_owned(), a.to_owned(), b.to_owned());
    for graph in [
        "A[bla] e1@--> B",
        "A[bla]e1@--> B",
        "A@{shape:circle, label: bla}e1@--> B",
        "A@{shape:circle, label: bla} e1@--> B",
        "A@{shape:circle, }e1@--> B",
        "A@{shape:circle,}e1@--> B",
        "A@{shape:circle}e1@--> B",
        "A(bla)e1@--> B",
        "A{bla}e1@--> B",
        "A((bla))e1@--> B",
        "A>bla]e1@--> B",
        "A([bla])e1@--> B",
        "A[[bla]]e1@--> B",
        "A[(bla)]e1@--> B",
        "A{{bla}}e1@--> B",
        "A[/bla/]e1@--> B",
    ] {
        assert_eq!(edges(&format!("flowchart TD\n{graph}\n")), Ok(vec![e1("A", "B")]), "{graph}");
    }
    let chain = edges("flowchart TD\nA@{shape:circle} e1@--> B@{shape:circle} e2@--> C\n").unwrap();
    assert_eq!(chain, [e1("A", "B"), ("e2".to_owned(), "B".to_owned(), "C".to_owned())]);
    assert_eq!(edges("flowchart TD\nA@{shape:circle}   \n"), Ok(vec![]));
    // Edge ids may not contain node bracket characters.
    assert!(edges("flowchart TD\nA e[1]@--> B\n").is_err());
    // Agentflow keeps 12.2.0's rule.
    use K::*;
    assert_eq!(kinds("agentflow\ne[1]@-->b", Dialect::Agentflow)[2], (LinkId, "e[1]@"));
    // and rejects blanks after shape data (Mermaid 13 too).
    let config = serde_json::json!({});
    let af = |s: &str| super::super::db::agentflow::AgentflowDb::from_input(s, None, std::borrow::Cow::Borrowed(&config)).is_ok();
    assert!(!af("agentflow-beta\n a@{ shape: rect } e1@--> b\n"));
}

/// A bare `subgraph` takes a generated id (Mermaid 13; 12.4.1 failed
/// reading `undefined.text`).
#[test]
fn bare_subgraphs_take_generated_ids() {
    let config = serde_json::json!({});
    let db = super::super::db::FlowDb::from_input(
        "flowchart TD\nsubgraph\n  a --> b\nend\nsubgraph\n  c\nend\n",
        None,
        std::borrow::Cow::Borrowed(&config),
    )
    .unwrap();
    let data = db.data().unwrap();
    let groups: Vec<_> = data
        .nodes
        .iter()
        .filter(|n| n.is_group)
        .map(|n| (n.id.as_str(), n.label.as_str()))
        .collect();
    assert_eq!(groups, [("subGraph1", ""), ("subGraph0", "")]);
    let parent = |id: &str| data.nodes.iter().find(|n| n.id == id).unwrap().parent_id.clone();
    assert_eq!(parent("a").as_deref(), Some("subGraph0"));
    assert_eq!(parent("c").as_deref(), Some("subGraph1"));
}

/// `A(-text-)` draws an ellipse (Mermaid 13); `ellipse` stays no shape-data
/// name.
#[test]
fn ellipse_vertices_draw() {
    let mut s = crate::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("graph TD\nA(-this is an ellipse-)-->B\n", "a").unwrap();
    assert!(svg.contains("this is an ellipse"), "{svg}");
    let e = s.render_svg("flowchart TD\nA@{shape: ellipse}\n", "a").unwrap_err();
    assert!(e.to_string().contains("No such shape: ellipse."), "{e}");
}

/// Mermaid 13 (D463): a lone `%` in agentflow text is text; `%%` still
/// starts a comment.
#[test]
fn agentflow_text_takes_a_lone_percent() {
    let config = serde_json::json!({});
    let af = |s: &str| super::super::db::agentflow::AgentflowDb::from_input(s, None, std::borrow::Cow::Borrowed(&config)).map(|_| ());
    for source in [
        "agentflow-beta\n a[50% done]\n",
        "agentflow-beta\n a[%x]\n",
        "agentflow-beta\n a[x%]\n b\n",
        "agentflow-beta\n a[/50% x/]\n",
        "agentflow-beta\n a(50%)\n",
        "agentflow-beta\n a{50%}\n",
        "agentflow-beta\n a -->|50%| b\n",
        "agentflow-beta\n a[1% and 2%]\n",
    ] {
        assert!(af(source).is_ok(), "{source}");
    }
    use K::*;
    let text: Vec<_> = kinds("agentflow-beta\n a[50% x %% note\n", Dialect::Agentflow)
        .into_iter()
        .filter(|(k, _)| *k == Text)
        .collect();
    assert_eq!(text[0], (Text, "50% x "));
}

/// Mermaid 13 (D691): a comment before agentflow's header is skipped
/// whatever it holds (12.4.1 read `direction` and edge ids in it).
#[test]
fn agentflow_comments_before_the_header_are_skipped() {
    use K::*;
    for source in [
        "%% direction LR\nagentflow-beta TB\n  a --> b",
        "\n  %% intent: direction LR flow\n\t%% c\n\nagentflow-beta\n  a --> b",
        "%%x@y\nagentflow-beta TB\n  a --> b",
    ] {
        let tokens = kinds(source, Dialect::Agentflow);
        let header = tokens.iter().position(|(k, _)| *k == Graph).unwrap_or_else(|| panic!("{source}"));
        assert!(
            tokens[..header].iter().all(|(k, _)| matches!(k, Space | Newline | Comment)),
            "{source}: {tokens:?}"
        );
    }
}

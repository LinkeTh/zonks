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
    // `subgraph` without a title reads `undefined.text` in FlowDB.
    assert_eq!(error("graph\nsubgraph\nend\n").0, "Cannot read properties of undefined (reading 'text')");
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

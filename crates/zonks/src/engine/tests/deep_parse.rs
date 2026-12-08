//! The parsers and databases of the families whose rendering lays out
//! nested clusters are stack-safe at the depths a source can reach: each
//! nesting construct as deep as `maxTextSize` (50,000 characters) allows,
//! and sources ending in an error (parsed and dropped half built) as deep
//! as the 1 MiB source limit allows, parsed on a thread with a 1 MiB stack
//! (the WebAssembly module's). Their full renders, whose layout is slow at
//! that depth, are checked shallower in `tests/deep_nesting.rs`.
use crate::diagrams::{block, class, flowchart, sequence, state};
use serde_json::json;
use std::sync::Arc;

/// A parse to its database: its error text, or `None`.
type Parse = fn(&str) -> Option<String>;

/// A construct's source at a depth.
type Source = Arc<dyn Fn(usize) -> String + Send + Sync>;

/// How deep a case goes: the deepest source under a size, or a depth.
#[derive(Clone, Copy)]
enum Size {
    Bytes(usize),
    Depth(usize),
}

/// The default `maxTextSize`.
const TEXT: Size = Size::Bytes(50_000);
/// The source limit (`MAX_SOURCE_BYTES`).
const SOURCE: Size = Size::Bytes(crate::engine::MAX_SOURCE_BYTES);

struct Case {
    name: &'static str,
    source: Source,
    parse: Parse,
    sizes: &'static [Size],
    /// Part of the error the source ends in; `None`: it parses.
    error: Option<&'static str>,
}

fn nested(header: &'static str, open: impl Fn(usize) -> String + Send + Sync + 'static, inner: &'static str, close: &'static str) -> Source {
    Arc::new(move |n| {
        let opens: String = (0..n).map(&open).collect();
        format!("{header}\n{opens}{inner}{}", close.repeat(n))
    })
}

/// The depth of `source` at `size`.
fn depth(source: &Source, size: Size) -> usize {
    let limit = match size {
        Size::Depth(n) => return n,
        Size::Bytes(limit) => limit,
    };
    let (mut lo, mut hi) = (1, 2);
    while source(hi).len() < limit {
        lo = hi;
        hi *= 2;
    }
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if source(mid).len() < limit {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

fn cases() -> Vec<Case> {
    let flowchart: Parse = |s| {
        let input = flowchart::parser::Dialect::Flowchart.parser_input(s);
        flowchart::db::FlowDb::from_input(&input, None, std::borrow::Cow::Owned(json!({})))
            .err()
            .map(|e| e.message)
    };
    let agentflow: Parse = |s| {
        let input = flowchart::parser::Dialect::Agentflow.parser_input(s);
        flowchart::db::agentflow::AgentflowDb::from_input(&input, None, std::borrow::Cow::Owned(json!({})))
            .err()
            .map(|e| e.message)
    };
    let state: Parse = |s| {
        let input = crate::config::parser_input(s);
        state::db::StateDb::from_input(&input, None, std::borrow::Cow::Owned(json!({})))
            .err()
            .map(|e| e.message)
    };
    let class: Parse = |s| {
        let input = crate::config::parser_input(s);
        class::db::ClassDb::from_input(&input, None, std::borrow::Cow::Owned(json!({})))
            .err()
            .map(|e| e.message)
    };
    // `maxTextSize` raised to the source limit.
    let sequence: Parse = |s| {
        crate::parse::from_source(
            |code, cfg| sequence::general::parse_db_with(code, &std::sync::Arc::new(cfg.clone())),
            s,
            &json!({"maxTextSize": 2_000_000}),
        )
        .err()
        .map(|e| format!("{e:#}"))
    };
    // `maxTextSize` raised to the source limit.
    let block: Parse = |s| block::parse_db(s, &json!({"maxTextSize": 2_000_000})).err().map(|e| format!("{e:#}"));
    let state_open = |i| format!("state s{i} {{\n");
    vec![
        Case {
            name: "flowchart subgraphs",
            source: nested("flowchart TD", |i| format!("subgraph s{i}\n"), "a-->b\n", "end\n"),
            parse: flowchart,
            sizes: &[TEXT],
            error: None,
        },
        Case {
            name: "flowchart subgraphs left open",
            source: nested("flowchart TD", |i| format!("subgraph s{i}\n"), "a-->b\n", ""),
            parse: flowchart,
            sizes: &[TEXT, SOURCE],
            error: Some("`end`"),
        },
        Case {
            name: "agentflow flows",
            source: nested("agentflow-beta TB", |i| format!("flow f{i}[\"F\"]\n"), "a[\"A\"]\n", "end\n"),
            parse: agentflow,
            sizes: &[TEXT],
            error: None,
        },
        Case {
            name: "state composites",
            source: nested("stateDiagram-v2", state_open, "x-->y\n", "}\n"),
            parse: state,
            sizes: &[TEXT],
            error: None,
        },
        Case {
            name: "state composites with concurrency",
            source: nested("stateDiagram-v2", state_open, "x-->y\n--\nz\n", "}\n"),
            parse: state,
            sizes: &[TEXT],
            error: None,
        },
        Case {
            name: "state composites before a parse error",
            source: nested("stateDiagram-v2", state_open, "x-->y\n", "}\n--\n"),
            parse: state,
            sizes: &[TEXT, SOURCE],
            error: Some("expected a statement, found `-`"),
        },
        Case {
            name: "state composites left open",
            source: nested("stateDiagram-v2", state_open, "x-->y\n", ""),
            parse: state,
            sizes: &[TEXT, SOURCE],
            error: Some("found the end of the input"),
        },
        // The class database's namespaces are slow when this deep: a depth
        // the former recursion already overflowed at in debug builds.
        Case {
            name: "class namespaces",
            source: nested("classDiagram", |i| format!("namespace N{i} {{\n"), "class A\n", "}\n"),
            parse: class,
            sizes: &[Size::Depth(500)],
            error: None,
        },
        Case {
            name: "block nesting",
            source: nested("block-beta", |_| "block\n".into(), "a\n", "end\n"),
            parse: block,
            sizes: &[TEXT, SOURCE],
            error: None,
        },
        Case {
            name: "block nesting before a parse error",
            source: nested("block-beta", |_| "block\n".into(), "a\n", "end\nend\n"),
            parse: block,
            sizes: &[TEXT, SOURCE],
            error: Some("found `end`"),
        },
        Case {
            name: "sequence alt",
            source: nested("sequenceDiagram", |_| "alt x\n".into(), "A->>B: m\nelse y\nA->>B: n\n", "end\n"),
            parse: sequence,
            sizes: &[TEXT, SOURCE],
            error: None,
        },
    ]
}

#[test]
fn deep_nesting_parses_on_a_1_mib_stack() {
    let runs: Vec<_> = cases()
        .into_iter()
        .flat_map(|case| {
            case.sizes.iter().map(move |&size| {
                let depth = depth(&case.source, size);
                let (source, parse) = (case.source.clone(), case.parse);
                let thread = std::thread::Builder::new()
                    .name(format!("{} at depth {depth}", case.name))
                    .stack_size(1 << 20)
                    .spawn(move || parse(&source(depth)))
                    .expect("a thread");
                (case.name, depth, case.error, thread)
            })
        })
        .collect();
    let mut wrong = vec![];
    for (name, depth, expected, thread) in runs {
        let result = thread.join().unwrap_or_else(|_| panic!("{name} at depth {depth}: the parse returns"));
        let as_expected = match (&result, expected) {
            (None, None) => true,
            (Some(error), Some(part)) => error.contains(part),
            _ => false,
        };
        if !as_expected {
            wrong.push(format!("{name} at depth {depth}: {result:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

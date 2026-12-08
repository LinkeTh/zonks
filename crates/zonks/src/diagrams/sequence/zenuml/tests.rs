use super::super::db::{LineType, MessageText, SequenceDb};
use super::super::general::parse_db_with;
use serde_json::json;

fn db(source: &str) -> anyhow::Result<SequenceDb> {
    crate::parse::from_source(|code, cfg| parse_db_with(code, &std::sync::Arc::new(cfg.clone())), source, &json!({}))
}

/// The messages as `from to type text` (blocks and signals without actors
/// as `- - type text`).
fn messages(d: &SequenceDb) -> Vec<String> {
    d.messages
        .iter()
        .map(|m| {
            let text = match &m.message {
                MessageText::Text(t) => t.as_str(),
                MessageText::Autonumber { .. } => "#",
            };
            let actor = |a: &Option<String>| a.clone().unwrap_or_else(|| "-".into());
            format!("{} {} {} {text}", actor(&m.from), actor(&m.to), m.kind as i64)
                .trim_end()
                .to_owned()
        })
        .collect()
}

fn kinds(d: &SequenceDb) -> Vec<(&str, &str, &str)> {
    d.actors
        .iter()
        .map(|(k, a)| (k.as_str(), a.kind.as_str(), a.description.as_str()))
        .collect()
}

#[test]
fn title_annotators_and_async_messages() {
    let d = db("zenuml\n    title Annotators\n    @Actor Alice\n    @Database Bob\n    Alice->Bob: Hi Bob\n    Bob->Alice: Hi Alice\n").unwrap();
    assert_eq!(d.diagram_title, "Annotators");
    assert_eq!(kinds(&d), [("Alice", "actor", "Alice"), ("Bob", "database", "Bob")]);
    let point = LineType::SolidPoint as i64;
    assert_eq!(messages(&d), [format!("Alice Bob {point} Hi Bob"), format!("Bob Alice {point} Hi Alice")]);
}

#[test]
fn every_annotator_and_alias() {
    let d = db("zenuml\n@Boundary A\n@Control B as \"Big B\"\n@Entity C as Cee\n@Collections D\n@Queue E\nF as Eff\nG\n").unwrap();
    assert_eq!(
        kinds(&d),
        [
            ("A", "boundary", "A"),
            ("B", "control", "Big B"),
            ("C", "entity", "Cee"),
            ("D", "collections", "D"),
            ("E", "queue", "E"),
            ("F", "participant", "Eff"),
            ("G", "participant", "G"),
        ]
    );
}

#[test]
fn nested_calls_activate_the_callee_and_return_to_the_caller() {
    let d = db("zenuml\n Client.checkout(cart, 2) { Cart.validate() { verify() { return Ok } } }").unwrap();
    // The starter (an unnamed actor) is drawn first.
    assert_eq!(kinds(&d)[0], ("_STARTER_", "actor", ""));
    let (solid, dotted, on, off) = (
        LineType::Solid as i64,
        LineType::Dotted as i64,
        LineType::ActiveStart as i64,
        LineType::ActiveEnd as i64,
    );
    assert_eq!(
        messages(&d),
        [
            format!("_STARTER_ Client {solid} checkout(cart, 2)"),
            format!("Client - {on}"),
            format!("Client Cart {solid} validate()"),
            format!("Cart - {on}"),
            format!("Cart Cart {solid} verify()"),
            format!("Cart - {on}"),
            format!("Cart Cart {dotted} Ok"),
            format!("Cart - {off}"),
            format!("Cart - {off}"),
            format!("Client - {off}"),
        ]
    );
}

#[test]
fn assignments_reply_unless_the_block_returns() {
    let d = db("zenuml\nA->B.get()\nx = B.load(id)\ny = B.fetch() { return z; }\n").unwrap();
    let (solid, dotted, on, off) = (
        LineType::Solid as i64,
        LineType::Dotted as i64,
        LineType::ActiveStart as i64,
        LineType::ActiveEnd as i64,
    );
    assert_eq!(
        messages(&d),
        [
            // Without a block or an assignment: no activation.
            format!("A B {solid} get()"),
            format!("_STARTER_ B {solid} load(id)"),
            format!("B - {on}"),
            format!("B _STARTER_ {dotted} x"),
            format!("B - {off}"),
            format!("_STARTER_ B {solid} fetch()"),
            format!("B - {on}"),
            format!("B _STARTER_ {dotted} z"),
            format!("B - {off}"),
        ]
    );
}

#[test]
fn creation_and_reply_annotation() {
    let d = db("zenuml\nA.run() {\n  b = new B(1)\n  @return A->C: done\n}\n").unwrap();
    assert_eq!(d.created_actors, [("B".to_owned(), 2)]);
    let m = messages(&d);
    assert_eq!(m[2], format!("A B {} «create»(1)", LineType::DottedPoint as i64));
    assert!(m.contains(&format!("A C {} done", LineType::Dotted as i64)), "{m:?}");
}

#[test]
fn fragments_map_to_sequence_blocks() {
    let d = db("zenuml\n\
        // a comment\n\
        A.m() {\n\
          if(x > 1) { B.n() } else if (y) { C.o() } else { D.p() }\n\
          opt { B.n() }\n\
          while(more) { B.n() }\n\
          for(i) { B.n() } forEach(e) { B.n() } loop { B.n() }\n\
          par { B.n(); C.o() }\n\
          try { B.n() } catch(e) { C.o() } finally { D.p() }\n\
        }\n")
    .unwrap();
    let blocks: Vec<String> = messages(&d).into_iter().filter(|m| m.starts_with("- -")).collect();
    let b = |line: LineType, text: &str| format!("- - {} {text}", line as i64).trim_end().to_owned();
    use LineType::*;
    assert_eq!(
        blocks,
        [
            b(AltStart, "x > 1"),
            b(AltElse, "y"),
            b(AltElse, "else"),
            b(AltEnd, ""),
            b(OptStart, ""),
            b(OptEnd, ""),
            b(LoopStart, "more"),
            b(LoopEnd, ""),
            b(LoopStart, "i"),
            b(LoopEnd, ""),
            b(LoopStart, "e"),
            b(LoopEnd, ""),
            b(LoopStart, ""),
            b(LoopEnd, ""),
            b(ParStart, ""),
            b(ParEnd, ""),
            b(CriticalStart, "try"),
            b(CriticalOption, "catch(e)"),
            b(CriticalOption, "finally"),
            b(CriticalEnd, ""),
        ]
    );
}

#[test]
fn unsupported_input_fails_at_its_position() {
    for (source, line, column) in [
        ("zenuml\n@EC2 Server\n", 2, 1),
        ("zenuml\n@Starter(Alice)\n", 2, 1),
        ("zenuml\nreturn x\n", 2, 1),
        // At the end of the input.
        ("zenuml\nA.m() {\n  B.n()\n", 3, 8),
        ("zenuml\nA.m(\n", 2, 4),
        ("zenuml\nA.m() {\n  #color\n}\n", 3, 3),
        ("zenuml\nString x = A.m()\n", 2, 8),
        ("zenuml\nA.\n", 2, 3),
        ("zenuml\nif {\n}\n", 2, 4),
        ("zenuml\nA.m()\nx = new A()\n", 3, 5),
        ("zenuml\n\"A B\".m()\n", 2, 1),
        ("zenuml\nA as \"open\n", 2, 6),
    ] {
        let Err(e) = db(source) else { panic!("{source:?} parsed") };
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

#[test]
fn nesting_is_bounded() {
    let deep = |n: usize| format!("zenuml\n{}A.m(){}", "if(x) {\n".repeat(n), "}\n".repeat(n));
    assert!(db(&deep(16)).is_ok());
    let Err(e) = db(&deep(17)) else { panic!("17 levels parsed") };
    let failure = e.downcast_ref::<crate::diagnostics::ParseFailure>().unwrap();
    assert_eq!(failure.limit, Some("ZenUML parsing"), "{e}");
}

/// The position of `source`'s parse failure.
fn failure(source: &str) -> Option<(usize, usize)> {
    let Err(e) = db(source) else { panic!("{source:?} parsed") };
    e.downcast_ref::<crate::diagnostics::ParseFailure>()
        .unwrap_or_else(|| panic!("{source:?}: {e:#}"))
        .position
}

#[test]
fn statements_that_are_not_zenuml_fail_where_they_go_wrong() {
    for (source, line, column) in [
        // A figure or label for a participant the diagram already has.
        ("zenuml\nA.m()\n@Database A\n", 3, 1),
        ("zenuml\n@Database A\n@Actor A\n", 3, 1),
        ("zenuml\nA.m()\nA as Alpha\n", 3, 1),
        // Section keywords without their block.
        ("zenuml\nA.m()\nelse\n", 3, 1),
        ("zenuml\ncatch {\n}\n", 2, 1),
        ("zenuml\nfinally\n", 2, 1),
        // Declarations inside a block.
        ("zenuml\nA.m() { 1 }\n", 2, 9),
        ("zenuml\nA.m() { x }\n", 2, 9),
        ("zenuml\nA.m() {\n  @Actor B\n}\n", 3, 3),
        // The starter's key is not a name users can write.
        ("zenuml\n_STARTER_.m()\n", 2, 1),
        ("zenuml\n@Actor _STARTER_\n", 2, 8),
        // An annotator's participant on its line.
        ("zenuml\n@Actor\n\nA\n", 2, 7),
        // A failure of the sequence database at its statement.
        ("zenuml\nA.m()\n__proto__.m()\n", 3, 1),
    ] {
        assert_eq!(failure(source), Some((line, column)), "{source:?}");
    }
}

#[test]
fn labels_and_values_end_where_zenuml_ends_them() {
    // A plain declaration of a declared participant keeps its figure.
    let d = db("zenuml\n@Database A\nA\n").unwrap();
    assert_eq!(kinds(&d), [("A", "database", "A")]);
    // `title` needs white space: `title.m()` calls a participant.
    let d = db("zenuml\ntitle.m()\n").unwrap();
    assert_eq!(d.diagram_title, "");
    assert!(d.actor("title").is_some());
    let dotted = LineType::Dotted as i64;
    // Asynchronous labels end at the block's `}`.
    let d = db("zenuml\nA.m() { B->C: hi }\nA.m() { B.n() { @return B->A: r } }\n").unwrap();
    let m = messages(&d);
    assert!(m.contains(&format!("B C {} hi", LineType::SolidPoint as i64)), "{m:?}");
    assert!(m.contains(&format!("B A {dotted} r")), "{m:?}");
    // A quoted return value keeps its `}`.
    let d = db("zenuml\nA.m() { return \"a}b\" }\n").unwrap();
    assert!(messages(&d).contains(&format!("A _STARTER_ {dotted} \"a}}b\"")));
    // `@return` is the block's reply: no automatic one for `x`.
    let d = db("zenuml\nx = A.m() { @return A->S: v }\n").unwrap();
    let m = messages(&d);
    assert!(m.contains(&format!("A S {dotted} v")) && !m.iter().any(|m| m.ends_with(" x")), "{m:?}");
}

#[test]
fn titles_quotes_and_semicolons_are_not_misread() {
    // A `title` without its text, and a `return` value's open quote.
    assert_eq!(failure("zenuml\ntitle\nA.m()\n"), Some((2, 1)));
    assert_eq!(failure("zenuml\ntitle   \nA.m()\n"), Some((2, 1)));
    assert_eq!(failure("zenuml\nA.m() { return \"open\n}\n"), Some((2, 16)));
    // A `;` ends an asynchronous message as it ends other statements.
    let point = LineType::SolidPoint as i64;
    let d = db("zenuml\nA.m() { B->C: hi; D.p() }\nB->C: top; C->B: next\n").unwrap();
    let m = messages(&d);
    assert!(m.contains(&format!("B C {point} hi")), "{m:?}");
    assert!(m.contains(&format!("A D {} p()", LineType::Solid as i64)), "{m:?}");
    assert!(
        m.contains(&format!("B C {point} top")) && m.contains(&format!("C B {point} next")),
        "{m:?}"
    );
}

#[test]
fn a_semicolon_ends_a_message_only_before_another_statement() {
    let point = LineType::SolidPoint as i64;
    let dotted = LineType::Dotted as i64;
    let d = db("zenuml\nA->B: a &amp; b\nA->B: Hello; world\nA->B: \"a;b\"\nA.m() { B->C: hi; D.p() }\n").unwrap();
    let m = messages(&d);
    for label in ["a &amp; b", "Hello; world", "a;b"] {
        assert!(m.contains(&format!("A B {point} {label}")), "{label}: {m:?}");
    }
    assert!(
        m.contains(&format!("B C {point} hi")) && m.contains(&format!("A D {} p()", LineType::Solid as i64)),
        "{m:?}"
    );
    assert!(d.actor("world").is_none() && d.actor("b").is_none());
    // An apostrophe inside a return value is text.
    let d = db("zenuml\nA.m() { return it's; B.n() }\n").unwrap();
    assert!(messages(&d).contains(&format!("A _STARTER_ {dotted} it's")));
    // A quoted message text must close and end its statement.
    assert_eq!(failure("zenuml\nA->B: \"open\n"), Some((2, 7)));
    assert_eq!(failure("zenuml\nA->B: \"a\" b\n"), Some((2, 11)));
}

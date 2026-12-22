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
            format!("_STARTER_ Client {solid} checkout(cart,2)"),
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
fn assignments_reply_after_the_block() {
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
            // Mermaid 13 draws the block's reply and the assignment's.
            format!("B _STARTER_ {dotted} z"),
            format!("B _STARTER_ {dotted} y"),
            format!("B - {off}"),
        ]
    );
}

#[test]
fn creation_and_reply_annotation() {
    let d = db("zenuml\nA.run() {\n  b = new B(1)\n  @return A->C: done\n}\n").unwrap();
    assert_eq!(d.created_actors, [("b:B".to_owned(), 2)]);
    let m = messages(&d);
    assert_eq!(m[2], format!("A b:B {} «1»", LineType::DottedPoint as i64));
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
        ("zenuml\nA.m() {\n  #color\n}\n", 3, 3),
        ("zenuml\nA.\nB\n", 2, 3),
        ("zenuml\nA as \"open\n", 2, 6),
    ] {
        let Err(e) = db(source) else { panic!("{source:?} parsed") };
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

/// Blocks nest 100 deep, as Mermaid 13's default `maxDepth` allows, in a
/// call stack that does not grow with them.
#[test]
fn nesting_is_bounded() {
    let deep = |open: &str, n: usize| format!("zenuml\n{}B.n(){}", format!("{open}\n").repeat(n), "}\n".repeat(n));
    let forms = [
        "if(x) {",
        "if(x) {} else if(y) {",
        "try {} catch(e) {",
        "loop {",
        "{",
        "A.m() {",
        "m {",
        "x = A->new B() {",
    ];
    for open in forms {
        let Err(e) = db(&deep(open, 101)) else {
            panic!("101 levels of {open} parsed")
        };
        let failure = e.downcast_ref::<crate::diagnostics::ParseFailure>().unwrap();
        assert_eq!(failure.limit, Some("ZenUML parsing"), "{e}");
    }
    // The whole render, in a quarter of WebAssembly's default stack.
    let render = move || {
        for open in forms {
            let svg = crate::EngineSession::new(crate::fonts::default()).render_svg(&deep(open, 100), "z");
            assert!(svg.unwrap().contains("n()"), "{open}");
        }
    };
    let thread = std::thread::Builder::new().stack_size(256 * 1024).spawn(render).unwrap();
    thread.join().unwrap();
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
        // Section keywords without their block.
        ("zenuml\nA.m()\nelse\n", 3, 1),
        ("zenuml\ncatch {\n}\n", 2, 1),
        ("zenuml\nfinally\n", 2, 1),
        // A number is no statement.
        ("zenuml\nA.m() { 1 }\n", 2, 9),
        // The starter's key is not a name users can write.
        ("zenuml\n_STARTER_.m()\n", 2, 1),
        ("zenuml\n@Actor _STARTER_\n", 2, 8),
        // An annotator's participant on its line.
        ("zenuml\n@Actor\n\nA\n", 2, 7),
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
    // A quoted return value keeps its `}` (and, as the whole value, loses its quotes).
    let d = db("zenuml\nA.m() { return \"a}b\" }\n").unwrap();
    assert!(messages(&d).contains(&format!("A _STARTER_ {dotted} a}}b")));
}

/// An assignment replies its variable at the call's end, whatever its block
/// replies (checked against what Mermaid 13.0.0 draws).
#[test]
fn an_assigned_call_replies_after_its_block() {
    for (body, drawn) in [
        ("r = A.m() { return y }", "A | *->A m(), A-->* y, A-->* r"),
        ("r = A.m() { return y\nreturn z }", "A | *->A m(), A-->* y, A-->* z, A-->* r"),
        ("r = A.m() { return r }", "A | *->A m(), A-->* r, A-->* r"),
        ("r = A.m() { return }", "A | *->A m(), A-->*, A-->* r"),
        (
            "r = A.m() { if(c) { return y } else { return z }\nB.k() }",
            "A, B | *->A m(), alt c, A-->* y, else else, A-->* z, end, A->B k(), A-->* r",
        ),
        ("r = A.m() { @return A->B: q }", "A, B | *->A m(), A-->B q, A-->* r"),
        ("r = A.m() { @reply A->B: q }", "A, B | *->A m(), A-->B q, A-->* r"),
        ("r = A.m() { A-->B: q }", "A, B | *->A m(), A-->B q, A-->* r"),
        (
            "r = A.m() { s = B.k() { return t }\nreturn s }",
            "A, B | *->A m(), A->B k(), B-->A t, B-->A s, A-->* s, A-->* r",
        ),
        ("T r = new A() { return y }", "r:A | *->r:A «create», r:A-->* y, r:A-->* r : T"),
        ("A.m() { return y }", "A | *->A m(), A-->* y"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
}

#[test]
fn titles_quotes_and_semicolons_are_not_misread() {
    // A `title` without its text is an empty title (not a participant);
    // a `return` value's open quote fails.
    for source in ["zenuml\ntitle\nA.m()\n", "zenuml\ntitle   \nA.m()\n", "zenuml\ntitle"] {
        let d = db(source).unwrap();
        assert!(d.diagram_title.is_empty() && d.actor("title").is_none(), "{source:?}");
    }
    assert_eq!(failure("zenuml\nA.m() { return \"open\n}\n"), Some((2, 16)));
}

#[test]
fn a_message_text_runs_to_the_end_of_its_line() {
    let point = LineType::SolidPoint as i64;
    let dotted = LineType::Dotted as i64;
    let d = db("zenuml\nA->B: a &amp; b\nA->B: Hello; world\nA->B: \"a;b\"\n").unwrap();
    let m = messages(&d);
    for label in ["a ﬂ°°38¶ß b", "Hello; world", "\"a;b\""] {
        assert!(m.contains(&format!("A B {point} {label}")), "{label}: {m:?}");
    }
    assert!(d.actor("world").is_none() && d.actor("b").is_none());
    // An apostrophe inside a return value is text.
    let d = db("zenuml\nA.m() { return it's; B.n() }\n").unwrap();
    assert!(messages(&d).contains(&format!("A _STARTER_ {dotted} it's")));
    // A quote that does not close, or not at the text's end, is text.
    let d = db("zenuml\nA->B: \"open\nA->B: \"a\" b\n").unwrap();
    assert_eq!(messages(&d), [format!("A B {point} \"open"), format!("A B {point} \"a\" b")]);
}

#[test]
fn starter_annotator_names_the_caller_of_top_level_calls() {
    let solid = LineType::Solid as i64;
    let d = db("zenuml\n@Actor Bob\n@Starter(Alice)\nBob.hi()\nm()\n").unwrap();
    // `@Starter`'s participant is drawn first; there is no implicit starter.
    assert_eq!(kinds(&d), [("Alice", "participant", "Alice"), ("Bob", "actor", "Bob")]);
    assert_eq!(messages(&d), [format!("Alice Bob {solid} hi()"), format!("Alice Alice {solid} m()")]);
    // It keeps the figure of its declaration; a quoted name and `@starter`.
    let d = db("zenuml\nB\n@Actor A\n@starter(A)\nB.m()\n").unwrap();
    assert_eq!(kinds(&d), [("A", "actor", "A"), ("B", "participant", "B")]);
    let d = db("zenuml\n@Starter(\"Big A\")\nB.m()\n").unwrap();
    assert_eq!(messages(&d), [format!("Big A B {solid} m()")]);
    // Without a name the implicit starter stays.
    let d = db("zenuml\n@Starter()\nB.m()\n").unwrap();
    assert_eq!(kinds(&d)[0], ("_STARTER_", "actor", ""));
    // A later one is the caller of the calls after it, as in Mermaid 13.
    let solid = LineType::Solid as i64;
    for source in [
        "zenuml\nA.m()\n@Starter(B)\nA.n()\n",
        "zenuml\n@Starter(_)\n@Starter(B)\nA.n()\n",
        "zenuml\nA.m() {\n  @Starter(B)\n}\nA.n()\n",
    ] {
        let m = messages(&db(source).unwrap());
        assert!(m.contains(&format!("B A {solid} n()")), "{source:?}: {m:?}");
    }
    assert_eq!(failure("zenuml\n@Starter(A\n->"), Some((3, 1)));
}

#[test]
fn quoted_participant_names_are_their_content() {
    let (solid, point) = (LineType::Solid as i64, LineType::SolidPoint as i64);
    let d = db("zenuml\n@Actor \"Big A\" as Alpha\n\"Big A\"->\"Big B\".m() {\n  \"Big B\"->C: hi\n}\nx = \"Big B\".get()\n").unwrap();
    assert_eq!(
        kinds(&d),
        [
            ("_STARTER_", "actor", ""),
            ("Big A", "actor", "Alpha"),
            ("Big B", "participant", "Big B"),
            ("C", "participant", "C"),
        ]
    );
    let m = messages(&d);
    assert!(m.contains(&format!("Big A Big B {solid} m()")), "{m:?}");
    assert!(m.contains(&format!("Big B C {point} hi")), "{m:?}");
    assert!(m.contains(&format!("_STARTER_ Big B {solid} get()")), "{m:?}");
    // Empty, unclosed and reserved names fail.
    assert_eq!(failure("zenuml\n\"\".m()\n"), Some((2, 1)));
    assert_eq!(failure("zenuml\nA->\"B.m()\n"), Some((2, 4)));
    assert_eq!(failure("zenuml\n\"_STARTER_\".m()\n"), Some((2, 1)));
}

#[test]
fn empty_blocks_and_fragments_render() {
    let (on, off) = (LineType::ActiveStart as i64, LineType::ActiveEnd as i64);
    // An empty call block activates the callee.
    let d = db("zenuml\nA.m() {}\n").unwrap();
    assert_eq!(messages(&d)[1..], [format!("A - {on}"), format!("A - {off}")]);
    // An empty fragment ends anchored to the participant it runs at; one
    // with messages, and Mermaid's blocks, have no anchor.
    let d = db("zenuml\nA.m() { if(x) {} else {} opt { B.n() } }\nloop {}\n").unwrap();
    let ends: Vec<Option<&str>> = d
        .messages
        .iter()
        .filter(|m| matches!(m.kind, LineType::AltEnd | LineType::OptEnd | LineType::LoopEnd))
        .map(|m| m.from.as_deref())
        .collect();
    assert_eq!(ends, [Some("A"), None, Some("_STARTER_")]);
    // A nested empty fragment anchors the outer one too (it has no
    // messages); the renderer draws both.
    for source in [
        "zenuml\nA.m() { if(x) {} }\n",
        "zenuml\nif(x) {}\n",
        "zenuml\nA.m() { par { opt {} } try {} catch(e) {} finally {} }\nB.n()\n",
        "zenuml\nwhile(x) { for(y) {} }\n",
    ] {
        let svg = crate::render(source, "t").unwrap_or_else(|e| panic!("{source:?}: {e}"));
        assert!(svg.contains("loopLine"), "{source:?}");
    }
}

#[test]
fn typed_assignments_reply_with_the_type() {
    let (solid, dotted) = (LineType::Solid as i64, LineType::Dotted as i64);
    // A type is a name: generics are not read.
    assert_eq!(failure("zenuml\nList<B> b = new B()\n"), Some((2, 5)));
    let d = db("zenuml\nint x = A.get()\nB b = new B()\nA->C: hi\nString s = C.n()\n").unwrap();
    let m = messages(&d);
    assert!(
        m.contains(&format!("_STARTER_ A {solid} get()")) && m.contains(&format!("A _STARTER_ {dotted} x : int")),
        "{m:?}"
    );
    assert!(m.contains(&format!("b:B _STARTER_ {dotted} b : B")), "{m:?}");
    assert!(m.contains(&format!("A C {} hi", LineType::SolidPoint as i64)), "{m:?}");
    assert!(m.contains(&format!("C _STARTER_ {dotted} s : String")), "{m:?}");
    assert!(d.actor("int").is_none() && d.actor("String").is_none());
}

/// `group` blocks are sequence boxes: a label (words, quoted texts,
/// shortcodes) and a `#hex` colour, their participants declared inside; a
/// participant named `group` stays.
#[test]
fn groups_are_boxes() {
    let d = db("zenuml\n  group Backend #F5F5F5 {\n    OrderService\n    @Database OrdersDB as \"Orders DB\"\n  }\n  group { Web }\n  group [rocket] \"Core\" Services {\n  }\n  Client->OrderService: call\n").unwrap();
    let boxes: Vec<_> = d
        .boxes
        .iter()
        .map(|b| (b.name.as_deref(), b.fill.as_str(), b.actor_keys.clone()))
        .collect();
    assert_eq!(
        boxes,
        [
            (Some("Backend"), "#F5F5F5", vec!["OrderService".to_owned(), "OrdersDB".to_owned()]),
            (None, "transparent", vec!["Web".to_owned()]),
            (Some("🚀 Core Services"), "transparent", vec![]),
        ]
    );
    assert_eq!(d.actor("OrdersDB").unwrap().kind, "database");
    // Several on a line, in a block, nested (the outer group ends there).
    let d = db("zenuml\ngroup B { API DB }\nA.m() {\n  group Inner { C }\n}\ngroup O { X group N { Y } Z }\n").unwrap();
    let boxes: Vec<_> = d
        .boxes
        .iter()
        .map(|b| (b.name.clone().unwrap_or_default(), b.actor_keys.clone()))
        .collect();
    assert_eq!(boxes[0], ("B".to_owned(), vec!["API".to_owned(), "DB".to_owned()]));
    assert_eq!(boxes[1], ("Inner".to_owned(), vec!["C".to_owned()]));
    assert_eq!(boxes[2], ("O".to_owned(), vec!["X".to_owned()]));
    assert_eq!(boxes[3], ("N".to_owned(), vec!["Y".to_owned()]));
    assert!(d.actor("Z").unwrap().seq_box.is_none());
    for source in [
        "zenuml\ngroup\n",
        "zenuml\ngroup->B: x\n",
        "zenuml\ngroup -> B: x\n",
        "zenuml\ngroup.m()\n",
        "zenuml\ngroup as G\n",
    ] {
        let d = db(source).unwrap_or_else(|e| panic!("{source:?}: {e:#}"));
        assert!(d.actors.iter().any(|(k, _)| k == "group"), "{source:?}");
    }
    assert_eq!(failure("zenuml\ngroup G\nA\n"), Some((3, 1)));
    for source in ["zenuml\ngroup G #F5F5F5 {\n  A\n}\nA->B: x\n", "zenuml\ngroup {}\nA->B: x\n"] {
        let svg = crate::render(source, "t").unwrap_or_else(|e| panic!("{source:?}: {e}"));
        assert!(svg.contains("A"), "{source:?}");
    }
}

/// Mermaid 13's ZenUML reads what `@zenuml/core` 4.17.0 draws: several
/// participants on a line, later figures and labels, styles (not drawn).
#[test]
fn declarations_follow_zenuml_core() {
    let d = db("zenuml\nA B C\n@Actor D @Database E <<svc>> F #fff G 120 H\nI as X J\n").unwrap();
    assert_eq!(
        kinds(&d),
        [
            ("A", "participant", "A"),
            ("B", "participant", "B"),
            ("C", "participant", "C"),
            ("D", "actor", "D"),
            ("E", "database", "E"),
            ("F", "participant", "«svc» F"),
            ("G", "participant", "G"),
            ("H", "participant", "H"),
            ("I", "participant", "X"),
            ("J", "participant", "J"),
        ]
    );
    // A later declaration gives a participant its figure and label; the
    // last figure wins. Unknown annotators draw a participant.
    let d = db("zenuml\nAPI->DB: lookup\nAPI as \"Public Gateway\"\n@Database DB\n@Actor DB\n@EC2 Server\n").unwrap();
    assert_eq!(
        kinds(&d),
        [
            ("API", "participant", "Public Gateway"),
            ("DB", "actor", "DB"),
            ("Server", "participant", "Server")
        ]
    );
    // Declarations inside a block declare too.
    let d = db("zenuml\nA.m() {\n  @Actor B\n}\n").unwrap();
    assert_eq!(kinds(&d)[2], ("B", "actor", "B"));
    // Quoted text escapes: `\n`, `""`.
    let d = db("zenuml\nA as \"a\"\"b\\\"c\"\n").unwrap();
    assert_eq!(kinds(&d), [("A", "participant", "a\"b\"c")]);
    let d = db("zenuml\naccTitle: Call\naccDescr {\n  many\n}\nA->B: x\n").unwrap();
    assert_eq!((d.acc_title.as_str(), d.acc_description.as_str()), ("Call", "many"));
}

/// After the head (its first message, fragment or `@Starter(…)`), and in
/// blocks, a bare name is a self call; calls may drop their parentheses
/// and chain; `C: text` and `A-->B: text` are messages.
#[test]
fn message_forms_follow_zenuml_core() {
    let (solid, dotted, point) = (LineType::Solid as i64, LineType::Dotted as i64, LineType::SolidPoint as i64);
    let d = db("zenuml\nA.m() {\n  doWork {\n    B.x()\n  }\n  C: hello there\n}\nB C\nA.m1.m2\nA.m1().m2(x)\n\"A B\"(x)\n").unwrap();
    let m = messages(&d);
    for expected in [
        format!("_STARTER_ A {solid} m()"),
        format!("A A {solid} doWork"),
        format!("A B {solid} x()"),
        format!("A C {point} hello there"),
        format!("_STARTER_ _STARTER_ {solid} B"),
        format!("_STARTER_ _STARTER_ {solid} C"),
        format!("_STARTER_ A {solid} m1.m2"),
        format!("_STARTER_ A {solid} m1().m2(x)"),
        format!("_STARTER_ _STARTER_ {solid} A B(x)"),
    ] {
        assert!(m.contains(&expected), "{expected:?} in {m:?}");
    }
    assert!(d.actor("C").is_some() && d.actor("doWork").is_none());
    // `-->` and `@return` on its own line reply; `return` outside a call
    // replies to the participant itself; a quoted value loses its quotes.
    let d = db("zenuml\nA.m() {\n  B-->A: r1\n}\n@return\nA->B: r2\nreturn \"done\"\nA->new C(x)\n").unwrap();
    let m = messages(&d);
    for expected in [
        format!("B A {dotted} r1"),
        format!("A B {dotted} r2"),
        format!("_STARTER_ _STARTER_ {dotted} done"),
        format!("A C {} «x»", LineType::DottedPoint as i64),
    ] {
        assert!(m.contains(&expected), "{expected:?} in {m:?}");
    }
}

/// The quotes of a `"…"` are drawn in a message's text, a condition and a
/// divider, and are syntax around a name, a return value and a fragment's or
/// section's label (checked against what Mermaid 13.0.0 draws).
#[test]
fn quotes_are_drawn_where_mermaid_draws_them() {
    for (body, drawn) in [
        ("A->B: \"quoted\"", "A, B | A->>B \"quoted\""),
        ("A->B: \"a \\\"b\\\"\"  ", "A, B | A->>B \"a \\\"b\\\"\""),
        ("A->B: \"\"", "A, B | A->>B \"\""),
        ("A->B: \"a\" \"b\"", "A, B | A->>B \"a\" \"b\""),
        ("A.m() { A->B: \"q\" }", "A, B | *->A m(), A->>B \"q\""),
        ("A.m() { A->B: \"a } b\" }", "A, B | *->A m(), A->>B \"a } b\""),
        ("@return A->B: \"q\"", "A, B | A-->B \"q\""),
        // Read as Markdown when drawn, but not at the message of a participant to itself.
        ("A->B: \"`**b**`\"", "A, B | A->>B \"`**b**`\""),
        ("A->A: \"`**b**`\"", "A | A->>A \"ﬂ°°96¶ßﬂ°°42¶ßﬂ°°42¶ßbﬂ°°42¶ßﬂ°°42¶ßﬂ°°96¶ß\""),
        ("A.m() { return \"x\" }", "A | *->A m(), A-->* x"),
        ("A.m() { return \"x\" + \"y\" }", "A | *->A m(), A-->* \"x\" + \"y\""),
        ("if(\"x\") { A.m() }", "A | alt \"x\", *->A m(), end"),
        ("loop(\"x\") { A.m() }", "A | loop \"x\", *->A m(), end"),
        ("opt \"x\" { A.m() }", "A | opt x, *->A m(), end"),
        ("section(\"x\") { A.m() }", "A | opt x, *->A m(), end"),
        ("frame(\"a \\\"b\\\"\") { A.m() }", "A | opt a \"b\", *->A m(), end"),
        ("section(\"x\" + y) { A.m() }", "A | opt \"x\" + y, *->A m(), end"),
        (
            "try { A.m() } catch(\"e\") { A.n() }",
            "A | critical try, *->A m(), else catch(\"e\"), *->A n(), end",
        ),
        ("// \"c\"\nA.m()", "A | note \"c\", *->A m()"),
        ("A.m()\n== \"d\" ==", "A | *->A m(), note \"d\""),
        (
            "A.m()\n== \"`**d**`\" ==",
            "A | *->A m(), note \"ﬂ°°96¶ßﬂ°°42¶ßﬂ°°42¶ßdﬂ°°42¶ßﬂ°°42¶ßﬂ°°96¶ß\"",
        ),
        ("\"A B\"->\"C\": x", "A B, C | A B->>C x"),
        ("A.\"m n\"(\"x\")", "A | *->A m n(\"x\")"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
    let mut s = crate::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("zenuml\nA->B: \"`**b** x`\"\n", "z").unwrap();
    assert!(svg.contains("<tspan font-weight=\"700\">b</tspan>"), "{svg}");
}

/// Emoji shortcodes: a participant's is drawn before its label, one in a
/// text is its emoji; an unknown one stays as written.
#[test]
fn emoji_shortcodes_follow_zenuml_core() {
    let d = db("zenuml\n[rocket]Prod [nosuch]C\n@Database [fire] HotDB\nProd->C.[fire]save()\nC->Prod: [check] ok [nosuch] x\n[lock]A.[lock]auth().[fire]process()\n[x]D\n").unwrap();
    assert_eq!(
        kinds(&d)[1..4],
        [
            ("Prod", "participant", "🚀 Prod"),
            ("C", "participant", "nosuch C"),
            ("HotDB", "database", "🔥 HotDB")
        ]
    );
    assert_eq!(d.actor("A").unwrap().description, "🔒 A");
    let solid = LineType::Solid as i64;
    let m = messages(&d);
    for expected in [
        format!("Prod C {solid} 🔥save()"),
        format!("C Prod {} ✅ ok [nosuch] x", LineType::SolidPoint as i64),
        format!("_STARTER_ A {solid} 🔒auth().🔥process()"),
        // After the head a bare name is a self call: its shortcode stays in the method.
        format!("_STARTER_ _STARTER_ {solid} ❌D"),
    ] {
        assert!(m.contains(&expected), "{expected:?} in {m:?}");
    }
    assert!(d.actor("D").is_none());
    let d = db("zenuml\ntitle [rocket] Deploy\nwhile([rocket] deploying) {\n  A->[database]B.check()\n}\n").unwrap();
    assert_eq!(d.diagram_title, "🚀 Deploy");
    assert!(messages(&d).contains(&format!("- - {} 🚀 deploying", LineType::LoopStart as i64)));
    assert_eq!(d.actor("B").unwrap().description, "🗄️ B");
}

#[test]
fn emoji_resolve_as_zenuml_does() {
    use super::emoji::resolve;
    assert_eq!(resolve("[rocket] go [nosuch] [a, check]"), "🚀 go [nosuch] ✅");
    assert_eq!(resolve("[red] status [red, check] [:red:]"), "[red] status ✅ 🔴");
    assert_eq!(resolve("[[rocket]] [] ["), "[🚀] [] [");
}

/// The notes as `actors: text`.
fn notes(d: &SequenceDb) -> Vec<String> {
    d.notes.iter().map(|n| format!("{}: {}", n.actor, n.message)).collect()
}

/// `ref(Title, A, B)` is a note over the participants it names; `== x ==`
/// a note across all of them.
#[test]
fn refs_and_dividers_are_notes() {
    let d = db("zenuml\nOuter A Between B After\n// Shipping note\nref (\"Shipping Flow\", A, B) A->B.dispatch()\nB->After: next\nA.m() {\n  ref(x)\n}\n== [fire] Phase ==\nref (\"\", Between)\nref(\"a\"\"b\", A,\n  B,)\n").unwrap();
    assert_eq!(
        notes(&d),
        [
            r#"["A","B"]: Shipping note"#,
            r#"["A","B"]: ref Shipping Flow"#,
            r#"["A","A"]: ref x"#,
            r#"["_STARTER_","After"]: 🔥 Phase"#,
            r#"["Between","Between"]: ref"#,
            r#"["A","B"]: ref a"b"#,
        ]
    );
    assert!(messages(&d).contains(&format!("A B {} dispatch()", LineType::Solid as i64)));
    // A title after the parentheses fails; a statement after them stays.
    assert_eq!(failure("zenuml\nA B\nref(A, B) \"Shipping Flow\"\n"), Some((3, 11)));
    assert_eq!(failure("zenuml\nA B\nref(A, B) [rocket] Checkout\n"), Some((3, 11)));
    assert!(db("zenuml\nA B\nref(A, B) [rocket] B.go()\n").is_ok());
    assert!(failure("zenuml\nref()\n").is_some());
    assert!(failure("zenuml\nref([lock] Shared, A, B)\n").is_some());
    // A participant named `ref`.
    assert!(db("zenuml\nref->A: x\n").unwrap().actor("ref").is_some());
}

/// An assigned creation names its participant `name:Type`; a participant
/// only declared so far is created where the creation is, one already in
/// use gets the creation as a message.
#[test]
fn creations_follow_zenuml_core() {
    let d = db("zenuml\nA.init() {\n  r = new Repo()\n  r.save()\n  r2 = new Repo()\n  new Plain()\n  Repo r3 = new Repo(x)\n}\n").unwrap();
    let keys: Vec<_> = d.actors.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["_STARTER_", "A", "r:Repo", "r", "r2:Repo", "Plain", "r3:Repo"]);
    assert_eq!(d.created_actors.len(), 4);
    let d = db("zenuml\n\"r:Repo\"\nA.m() {\n  r = new Repo()\n}\n").unwrap();
    assert_eq!(d.actors.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["_STARTER_", "A", "r:Repo"]);
    assert!(d.created_actors.iter().any(|(k, _)| k == "r:Repo"));
    let d = db("zenuml\nAPI->Worker: start\nAPI.spawn() {\n  new Worker()\n}\n").unwrap();
    assert!(d.created_actors.is_empty());
    assert!(messages(&d).contains(&format!("API Worker {} «create»", LineType::DottedPoint as i64)));
}

/// `critical`, `section`/`frame` (drawn as `opt`) and `{ … }` fragments;
/// single-section fragments take a `(…)`, `"…"` or word label.
#[test]
fn fragments_follow_zenuml_core() {
    use LineType::*;
    let d = db("zenuml\ncritical(lock) {\n  A.m()\n}\nsection [rocket] Deploy {\n  A.n()\n}\nframe \"a\"\"b\" {\n  A.o()\n}\n{\n  A.p()\n}\nopt Some guard 2 {\n  A.q()\n}\nsection.m()\ncritical->B: x\n").unwrap();
    let blocks: Vec<_> = messages(&d).into_iter().filter(|m| m.starts_with("- -")).collect();
    let b = |t: LineType, label: &str| format!("- - {} {label}", t as i64).trim_end().to_owned();
    assert_eq!(
        blocks,
        [
            b(CriticalStart, "lock"),
            b(CriticalEnd, ""),
            b(OptStart, "🚀 Deploy"),
            b(OptEnd, ""),
            b(OptStart, "a\"b"),
            b(OptEnd, ""),
            b(OptStart, ""),
            b(OptEnd, ""),
            b(OptStart, "Some guard 2"),
            b(OptEnd, ""),
        ]
    );
    assert!(d.actor("section").is_some() && d.actor("critical").is_some());
}

/// PlantUML wrappers, modifiers and `$` in names, as ZenUML reads them.
#[test]
fn wrappers_and_modifiers_are_skipped() {
    let solid = LineType::Solid as i64;
    let d = db("zenuml\n@startuml\nconst x = A.m()\nawait B.n()\ny = await $C.o()\nstatic int z = A.p()\n@enduml\n").unwrap();
    let m = messages(&d);
    for expected in [
        format!("_STARTER_ A {solid} m()"),
        format!("_STARTER_ B {solid} n()"),
        format!("_STARTER_ $C {solid} o()"),
        format!("_STARTER_ A {solid} p()"),
    ] {
        assert!(m.contains(&expected), "{expected:?} in {m:?}");
    }
    assert!(d.actor("startuml").is_none() && d.actor("const").is_none() && d.actor("int").is_none());
}

/// What `source` draws, in Mermaid 13's terms: its participants (without
/// the starter) as `key` or `key=label`, `|`, then its messages, notes and
/// fragments.
fn outline(source: &str) -> String {
    let d = db(source).unwrap_or_else(|e| panic!("{source:?}: {e:#}"));
    let actors = d.actors.iter().filter(|(k, _)| k != "_STARTER_").map(|(k, a)| {
        if *k == a.description {
            k.clone()
        } else {
            format!("{k}={}", a.description)
        }
    });
    let actor = |a: &Option<String>| a.clone().unwrap_or_default().replace("_STARTER_", "*");
    let events = d.messages.iter().filter_map(|m| {
        use LineType::*;
        let MessageText::Text(text) = &m.message else { return None };
        let sent = |arrow: &str| format!("{}{arrow}{} {text}", actor(&m.from), actor(&m.to));
        Some(match m.kind {
            Solid | DottedPoint => sent("->"),
            Dotted => sent("-->"),
            SolidPoint => sent("->>"),
            Note => format!("note {text}"),
            AltStart => format!("alt {text}"),
            CriticalStart => format!("critical {text}"),
            OptStart => format!("opt {text}"),
            ParStart => format!("par {text}"),
            LoopStart => format!("loop {text}"),
            AltElse | CriticalOption => format!("else {text}"),
            AltEnd | CriticalEnd | OptEnd | ParEnd | LoopEnd => "end".into(),
            _ => return None,
        })
    });
    let trimmed = |parts: Vec<String>| parts.iter().map(|p| p.trim()).collect::<Vec<_>>().join(", ");
    format!("{} | {}", trimmed(actors.collect()), trimmed(events.collect())).trim().to_owned()
}

/// Text still being typed draws what Mermaid 13.0.0 draws of it (checked
/// against its `parseZenuml`).
#[test]
fn unfinished_text_draws_what_mermaid_draws() {
    for (body, drawn) in [
        // A fragment without its body.
        ("par", "| par, end"),
        ("opt\n", "| opt, end"),
        ("critical", "| critical, end"),
        ("section", "| opt, end"),
        ("frame", "| opt, end"),
        ("while", "| loop, end"),
        ("while(no more retries)", "| loop no more retries, end"),
        ("loop until done", "| loop until done, end"),
        ("if(x)", "| alt x, end"),
        ("if()", "| alt, end"),
        ("if(x) {} else", "| alt x, else else, end"),
        ("if(x) {} else if", "| alt x, else, end"),
        ("if(x) {} else if(y)", "| alt x, else y, end"),
        ("par\nA->B: x", "A, B | par, end, A->>B x"),
        ("par return x", "| par, end, *-->* x"),
        ("A.m() {\n  if()\n  return receipt\n}", "A | *->A m(), alt, end, A-->* receipt"),
        // A block, a group or a parenthesis that is not closed.
        ("A.m() {\n  B.n()", "A, B | *->A m(), A->B n()"),
        ("x = A.m() {", "A | *->A m(), A-->* x"),
        ("opt {\n  if(x) {\n    A.m()\n", "A | opt, alt x, *->A m(), end, end"),
        ("try {\n  A.m()\n} catch(e) {", "A | critical try, *->A m(), else catch(e), end"),
        ("{", "| opt, end"),
        ("group Services {\n  A\n  B", "A, B |"),
        ("group {", "|"),
        ("group G {\n  A -", "A |"),
        ("A.m(1, 2", "A | *->A m(1,2)"),
        ("A.m(1, (2)\nB.n()", "A, B | *->A m(1,(2)), *->B n()"),
        ("if(x ==\nB.c()\nB.d()", "B | alt x ==, end, *->B c(), *->B d()"),
        ("x = new A(", "x:A | *->x:A «create», x:A-->* x"),
        // A call without its method, half an arrow, a missing label.
        ("A.", "A | *->A"),
        ("A->B.\n\n", "A, B | A->B"),
        ("A->B: x\nB. /* more */", "A, B | A->>B x, *->B"),
        ("A -", "A |"),
        ("@Actor A as \"Al\" -\n", "A=Al |"),
        ("A as", "A |"),
        ("@Database DB as\n", "DB |"),
        // Messages stay whole while the line goes on.
        ("A->B", "A, B | A->>B"),
        ("A->B:", "A, B | A->>B"),
        ("A->B: \"hi", "A, B | A->>B \"hi"),
        ("A->B: hi; B->", "A, B | A->>B hi; B->"),
        ("A->B: hi; x =", "A, B | A->>B hi; x ="),
        ("A->B: wait; if you like", "A, B | A->>B wait; if you like"),
        ("return", "| *-->*"),
        // Statements after a declaration on its line.
        ("A B->C: x", "A, B, C | B->>C x"),
        ("A { B.m() }", "A, B | opt, *->B m(), end"),
        (";; A.m();;", "A | *->A m()"),
        // The starter may change, or be a declaration.
        ("A->B: x\n@Starter(B)\nA.m()", "A, B | A->>B x, B->A m()"),
        ("@Starter A\nB.m()", "A, B | A->B m()"),
        ("== alone ==", "| note alone"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
}

/// What Mermaid 13.0.0 rejects fails as well, where it is unfinished.
#[test]
fn unfinished_text_mermaid_rejects_fails() {
    for (body, line, column) in [
        ("A->", 2, 4),
        ("A->\nB->C: x", 2, 4),
        ("A-->\nB-->C: x", 2, 5),
        ("A->B: x\nA -", 3, 3),
        ("x =", 2, 4),
        ("x = new", 2, 8),
        ("new", 2, 4),
        ("if", 2, 3),
        ("group A", 2, 8),
        ("@Actor", 2, 7),
        ("@return A->", 2, 12),
        ("try", 2, 4),
        ("try {} catch", 2, 13),
        ("}", 2, 1),
        ("A.m() }", 2, 7),
        ("A.m(\"x)\nB.n()", 2, 5),
        ("accDescr {abc", 2, 10),
    ] {
        assert_eq!(failure(&format!("zenuml\n{body}")), Some((line, column)), "{body:?}");
    }
}

/// `/* … */` is a comment between any two words, not in texts; one that is
/// not closed runs to the end.
#[test]
fn block_comments_are_skipped() {
    for (body, drawn) in [
        ("/* a\n b */\nA->B: y", "A, B | A->>B y"),
        ("A /* x */ -> /* y */ B /* z */: hi", "A, B | A->>B hi"),
        ("A->B: x /* kept */", "A, B | A->>B x /* kept */"),
        ("A.m() /* } */ {\n  B.n() /* { */\n}", "A, B | *->A m(), A->B n()"),
        ("A.m(1 /* ) */)", "A | *->A m(1 /*) */)"),
        ("A.m() { return x /* } */ }", "A | *->A m(), A-->* x"),
        ("opt /* why */ {} /* open\nA.m()", "| opt, end"),
        ("A.m() {\n  return x /* a\n b */\n}", "A | *->A m(), A-->* x"),
        ("return x /* open", "| *-->* x"),
        // A path is no comment.
        ("A.get(/api/*)\nB.m()", "A, B | *->A get(/api/*), *->B m()"),
        ("A.m() { return /api/* }", "A | *->A m(), A-->* /api/*"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
}

/// A `;` separates statements, but is text after a `:`, as in Mermaid 13.
#[test]
fn a_semicolon_separates_statements_but_not_texts() {
    for (body, drawn) in [
        ("A->B: hi; B->C: x", "A, B | A->>B hi; B->C: x"),
        ("A->B: hi;", "A, B | A->>B hi;"),
        ("A->B: \"hi\"; B->C: x", "A, B | A->>B \"hi\"; B->C: x"),
        ("A->B: \"hi\" // c", "A, B | A->>B \"hi\" // c"),
        ("B: hi; C.m()", "B | *->>B hi; C.m()"),
        ("A-->B: hi; C.m()", "A, B | A-->B hi; C.m()"),
        ("@return A->B: hi; C.m()", "A, B | A-->B hi; C.m()"),
        ("A.m() { A->B: {x; y}; z } C.n()", "A, B, C | *->A m(), A->>B {x; y}; z, *->C n()"),
        ("return a: b; C.m()", "| *-->* a: b; C.m()"),
        ("A.m() { return a: b; c } C.m()", "A, C | *->A m(), A-->* a: b; c, *->C m()"),
        ("@return; A->B: x", "A, B | A-->B x"),
        // Without a text it ends the statement.
        ("A->B; B->C: x", "A, B, C | A->>B, B->>C x"),
        (
            "A.m(); x = B.n(); new C(); return x; D.o()",
            "A, B, C, D | *->A m(), *->B n(), B-->* x, *->C «create», *-->* x, *->D o()",
        ),
        ("D; E as \"e\"; if(x) { A.m(); }; B.n()", "D, E=e, A, B | alt x, *->A m(), end, *->B n()"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
}

/// `#fff;` after a participant is its colour and a `;`, not an entity, and
/// `#35;` in a text is as written.
#[test]
fn a_colour_before_a_semicolon_is_no_entity() {
    for (body, drawn) in [
        ("A #fff;", "A |"),
        ("A#fff;", "A |"),
        ("A #fff; B #red; C", "A, B, C |"),
        ("A as \"a\" 120 #123456;\nA.m()", "A=a | *->A m()"),
        ("group G { A #fff; B }", "A, B |"),
        ("A.m() { B #fff;; B.n() }", "A, B | *->A m(), A->B n()"),
        ("A->B: x\nC #fff; C.m()", "A, B, C | A->>B x, *->C m()"),
        ("A->B: a #35; b", "A, B | A->>B a #35; b"),
        ("A.m(#lt;)", "A | *->A m(#lt;)"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
    let mut s = crate::EngineSession::new(crate::fonts::default());
    s.render_svg("zenuml\nA #123456;\nA->B: x", "z").unwrap();
    let warnings: Vec<_> = s.warnings().iter().map(|w| w.message.as_str()).collect();
    assert_eq!(warnings, ["the ZenUML participant style `#123456` is not drawn"]);
}

/// `&…;` references are decoded where Mermaid 13.0.0 decodes them, `#…;` codes
/// nowhere (checked against what it draws). A decoded character is a
/// placeholder here, so that it is never markup.
#[test]
fn character_references_follow_mermaid() {
    let lt = "ﬂ°°60¶ß";
    // Not decoded: the `&` is the placeholder.
    let raw = "ﬂ°°38¶ßlt;";
    for (body, drawn) in [
        ("A->B: a &lt; #lt; b", format!("A, B | A->>B a {lt} #lt; b")),
        (
            "A->B: &copyright &alpha; &num &#x3c;",
            format!("A, B | A->>B ﬂ°°169¶ßright &alpha; &num {lt}"),
        ),
        ("A.m(&lt; #35;)", format!("A | *->A m({lt}#35;)")),
        ("A.m() { return &lt }", format!("A | *->A m(), A-->* {lt}")),
        // A `;` ends the value and the statement.
        ("A.m() { return a #35; b }", "A | *->A m(), A-->* a #35, A->A b".into()),
        ("@return A->B: &lt;", format!("A, B | A-->B {lt}")),
        ("// a &lt; #35;\nA.m()", format!("A | note a {lt} #35;, *->A m()")),
        ("\"&lt; #35;\".m()", format!("&lt; #35;={lt} #35; | *->&lt; #35; m()")),
        ("<<&lt;>> A as \"&lt;\"\nA.m()", format!("A=«{lt}» {lt} | *->A m()")),
        ("ref(\"&lt; #35;\", A)", format!("A | note ref {lt} #35;")),
        // As written: a message to itself, a creation's arguments, a
        // fragment's label or condition and a divider.
        ("A->A: &lt; a & b", format!("A | A->>A {raw} a & b")),
        ("A.m() { n(&lt;) }", format!("A | *->A m(), A->A n({raw})")),
        ("new A(&lt;)", format!("A | *->A «{raw}»")),
        (
            "if(&lt; #35;) { A.m() } else if(&lt;) { A.n() }",
            format!("A | alt {raw} #35;, *->A m(), else {raw}, *->A n(), end"),
        ),
        ("section \"&lt;\" { A.m() }", format!("A | opt {raw}, *->A m(), end")),
        (
            "try { A.m() } catch(&lt;) { A.n() }",
            format!("A | critical try, *->A m(), else catch({raw}), *->A n(), end"),
        ),
        ("A.m()\n== &lt; #35; ==", format!("A | *->A m(), note {raw} #35;")),
        // TeX is left alone, and the text beside it reads no placeholders.
        ("A->B: $$a &lt; b$$ &lt; &#36;", "A, B | A->>B $$a &lt; b$$ < &#36;".into()),
        ("A->A: $$a$$ &lt;", "A | A->>A $$a$$ &lt;".into()),
        ("A->B: style x:#a; b;", "A, B | A->>B style x:#a; b;".into()),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
    let d = db("zenuml\ntitle a &lt; #35;\naccTitle: a &lt; #35;\ngroup \"&lt;\" { A }\n@Starter(\"&lt;\")\nA.m()").unwrap();
    assert_eq!(d.diagram_title, format!("a {lt} #35;"));
    assert_eq!(d.acc_title, "a &lt; #35;");
    assert_eq!(d.boxes[0].name.as_deref(), Some(raw));
    assert_eq!(kinds(&d)[0], ("&lt;", "participant", lt));
    let mut s = crate::EngineSession::new(crate::fonts::default());
    let svg = s
        .render_svg("zenuml\nA->B: a &lt;b&gt; &#35; #35;\nif(x &lt; y) { A->A: &amp; }\n", "z")
        .unwrap();
    for text in [">a &lt;b&gt; # #35;<", "x &amp;lt; y", ">&amp;amp;<"] {
        assert!(svg.contains(text), "{text}: {svg}");
    }
}

/// A bare `&` is drawn as one `&` in every text, a title's too.
#[test]
fn an_ampersand_is_drawn_once() {
    let mut s = crate::EngineSession::new(crate::fonts::default());
    for source in [
        "zenuml\ntitle R&D\nA->B: h",
        "---\ntitle: R&D &amp; &lt;x&gt;\n---\nzenuml\nA->B: h",
        "zenuml\nA->B: R&D",
        "zenuml\nA->A: R&D",
        "zenuml\nA.m(R&D) { return R&D }",
        "zenuml\nif(R&D) { A.m() } else if(R&D) { A.n() }",
        "zenuml\nsection \"R&D\" { A.m() }",
        "zenuml\ntry { A.m() } catch(R&D) { A.n() }",
        "zenuml\n// R&D\nA.m()",
        "zenuml\nA.m()\n== R&D ==",
        "zenuml\ngroup \"R&D\" { \"R&D\" }\n\"R&D\"->B: h",
        "zenuml\nref(\"R&D\", A)",
    ] {
        let svg = s.render_svg(source, "z").unwrap();
        assert!(svg.contains("R&amp;D") && !svg.contains("&amp;amp;"), "{source}: {svg}");
    }
    let d = db("zenuml\ntitle R&D &lt;x&gt; &amp; Q\nA->B: h").unwrap();
    assert_eq!(d.diagram_title, "R&D ﬂ°°60¶ßxﬂ°°62¶ß ﬂ°°38¶ß Q");
}

/// A `{` on the next line belongs to a fragment, but not to a call or a
/// creation, as in Mermaid 13.
#[test]
fn a_block_on_the_next_line() {
    for (body, drawn) in [
        ("A.m()\n{ B.n() }", "A, B | *->A m(), opt, *->B n(), end"),
        ("A.m() // c\n{ B.n() }", "A, B | *->A m(), note c, opt, *->B n(), end"),
        ("A->B.m()\n{ C.n() }", "A, B, C | A->B m(), opt, *->C n(), end"),
        ("x = A.m()\n{ B.n() }", "A, B | *->A m(), A-->* x, opt, *->B n(), end"),
        ("x = new A()\n{ B.n() }", "x:A, B | *->x:A «create», x:A-->* x, opt, *->B n(), end"),
        ("m()\n{ B.n() }", "B | *->* m(), opt, *->B n(), end"),
        ("A.m()\nself\n{ B.n() }", "A, B | *->A m(), *->* self, opt, *->B n(), end"),
        ("A.m() /* c */ { B.n() }", "A, B | *->A m(), A->B n()"),
        ("A.m() {\n}\n", "A | *->A m()"),
        (
            "if(x)\n{ A.m() }\nelse if(y)\n\n{ A.n() }\nelse\n{ A.o() }",
            "A | alt x, *->A m(), else y, *->A n(), else else, *->A o(), end",
        ),
        (
            "try\n{ A.m() }\ncatch(e)\n{ A.n() }\nfinally\n{ A.o() }",
            "A | critical try, *->A m(), else catch(e), *->A n(), else finally, *->A o(), end",
        ),
        ("loop 3 times\n{ A.m() }", "A | loop 3 times, *->A m(), end"),
        // A comment before the `{` ends the fragment's header.
        ("if(x) // c\n{ A.m() }", "A | alt x, end, note c, opt, *->A m(), end"),
        ("opt\n// c\n{ A.m() }", "A | opt, end, note c, opt, *->A m(), end"),
        // Mermaid 13 rejects the `else` after it.
        (
            "if(x) // {\n{ A.m(\"}\") /* } */ }\nelse { A.n() }",
            "A | alt x, *->A m(\"}\"), else else, *->A n(), end",
        ),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
}

/// A participant two groups name is drawn in the first, with a warning.
#[test]
fn a_participant_stays_in_its_first_group() {
    let d = db("zenuml\ngroup 1st { A B }\ngroup H { B C }\ngroup E { A }\nA.m()\n").unwrap();
    let boxes: Vec<_> = d.boxes.iter().map(|b| b.name.as_deref()).collect();
    assert_eq!(boxes, [Some("1st"), Some("H")]);
    let actors: Vec<_> = d.actors.iter().map(|(k, a)| (k.as_str(), a.seq_box)).collect();
    assert_eq!(actors, [("_STARTER_", None), ("A", Some(0)), ("B", Some(0)), ("C", Some(1))]);

    assert_eq!(db("zenuml\ngroup\n\n{ A }\n").unwrap().boxes.len(), 1);

    let mut s = crate::EngineSession::new(crate::fonts::default());
    s.render_svg("zenuml\ngroup G { A }\ngroup H { A }\n", "z").unwrap();
    assert!(s.warnings().iter().any(|w| w.message.contains("`A` is already in a group")));
}

/// `//` lines are drawn above the statement they stand before, as Mermaid
/// 13 draws them; what they do not belong to drops them.
#[test]
fn comments_are_notes_above_their_statement() {
    for (body, drawn) in [
        ("// c\nA->B: x", "A, B | note c, A->>B x"),
        ("// one\n\n@startuml\n;/* c */\n//  two \nA.m()", "A | note one<br/>two, *->A m()"),
        ("A.m() // next\nA.n()", "A | *->A m(), note next, *->A n()"),
        ("A->B: x // text\nA.n()", "A, B | A->>B x // text, *->A n()"),
        (
            "A.m() {\n// c\nself()\n// r\nreturn x\n// dropped\n}\nA.n()",
            "A | *->A m(), note c, A->A self(), note r, A-->* x, *->A n()",
        ),
        ("// c\nx = new A() { B.m() }", "x:A, B | note c, *->x:A «create», x:A->B m(), x:A-->* x"),
        ("A->B: x\n// c\n@return\n// d\nB->A: y", "A, B | A->>B x, note c<br/>d, B-->A y"),
        // Above a fragment's frame; its sections take none.
        ("// c\nif(x) { A.m() }", "A | note c, alt x, *->A m(), end"),
        (
            "// c\ntry { A.m() } catch { A.n() }",
            "A | note c, critical try, *->A m(), else catch, *->A n(), end",
        ),
        ("// c\nloop { }", "| note c, loop, end"),
        ("// c\n{ A.m() }", "A | note c, opt, *->A m(), end"),
        ("// c\nref(\"T\", A, B)", "A, B | note c, note ref T"),
        ("A.m()\n// c\n== D ==", "A | *->A m(), note c, note D"),
        // Nothing that draws none.
        ("// c\ntitle T\nA.m()", "A | *->A m()"),
        ("// c\nA as B\nA.m()", "A=B | *->A m()"),
        ("// c\ngroup G { A }\n//\nA.m()\n// end", "A | *->A m()"),
        // Markdown, code spans and what Mermaid leaves as text.
        ("// a **b** [c](d)\nA.m()", "A | note \"`a **b** ﬂ°°91¶ßc](d)`\", *->A m()"),
        ("// `a_b*` ` _c_\nA.m()", "A | note \"`aﬂ°°95¶ßbﬂ°°42¶ß ﬂ°°96¶ß _c_`\", *->A m()"),
        (
            "// - a\n// # *b*\n// 1. c\nA.m()",
            "A | note \"`- a\nﬂ°°35¶ß *b*\nﬂ°°49¶ß. c`\", *->A m()",
        ),
        ("// a\\nb # c :rocket:\nA.m()", "A | note a<br/>b # c :rocket:, *->A m()"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
    // At the sender, outside any call at the first participant.
    let d = db("zenuml\n// a\nA->B: x\nB.m() {\n  // b\n  opt { C.n() }\n}\n// c\n== D ==\n").unwrap();
    let notes: Vec<_> = d
        .messages
        .iter()
        .filter(|m| m.kind == LineType::Note)
        .map(|m| (m.from.as_deref(), m.to.as_deref()))
        .collect();
    let at = |a, b| (Some(a), Some(b));
    assert_eq!(notes, [at("A", "A"), at("B", "B"), at("_STARTER_", "_STARTER_"), at("_STARTER_", "C")]);
}

/// Names, arguments and texts of whole statements read as in Mermaid 13.
#[test]
fn names_and_texts_follow_mermaid() {
    for (body, drawn) in [
        ("order-service->Pay-2: x", "order-service, Pay-2 | order-service->>Pay-2 x"),
        ("3rdParty.m()", "3rdParty | *->3rdParty m()"),
        ("A.m(it's)\nB.n(it's)", "A, B | *->A m(it's), *->B n(it's)"),
        ("A.m(')')", "A | *->A m(')')"),
        ("A.m(\"a\\\")\")", "A | *->A m(\"a\\\")\")"),
        ("A.m() { return \"a;b\" + c // why\n}", "A | *->A m(), A-->* \"a;b\" + c"),
        ("A.m() {\n  A->B: use {id} now }", "A, B | *->A m(), A->>B use {id} now"),
        ("new \"My Repo\"()", "My Repo | *->My Repo «create»"),
        ("if { A.m() }", "A | alt, *->A m(), end"),
        ("title.m()", "title | *->title m()"),
        ("Order x = A.m()", "A | *->A m(), A-->* x : Order"),
        ("A as \"a\"\"\nA.m()", "A=a\" | *->A m()"),
        ("if(x) {} @startuml\nelse\n@ENDUML\n{ A.m() }", "A | alt x, else else, *->A m(), end"),
        ("opt a try { A.m() }", "A | opt a, end, critical try, *->A m(), end"),
        ("opt accTitle: T\nA.m()", "A | opt, end, *->A m()"),
        ("Order\nString x = A.m()", "Order, A | *->A m(), A-->* x : String"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
}

/// An assignee may be quoted: its content is the variable.
#[test]
fn an_assignee_may_be_quoted() {
    for (body, drawn) in [
        ("\"r s\" = A.m()", "A | *->A m(), A-->* r s"),
        ("A.m()\n\"r s\" = B.n()", "A, B | *->A m(), *->B n(), B-->* r s"),
        ("const \"r s\" = A.m()", "A | *->A m(), A-->* r s"),
        ("\"r s\" = new B()", "r s:B | *->r s:B «create», r s:B-->* r s"),
        // A type is a name: before a quoted assignee it is a participant.
        ("T \"r s\" = A.m()", "T, A | *->A m(), A-->* r s"),
        ("\"T\" r = A.m()", "T, A | *->A m(), A-->* r"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
    assert!(failure("zenuml\n\"r s\" =").is_some());
}

/// A call to oneself is labelled with its assignment and replies nothing;
/// a typed variable's reply names the type.
#[test]
fn assignments_are_drawn_as_mermaid_draws_them() {
    for (body, drawn) in [
        ("r = m()", "| *->* r = m()"),
        ("A.k() { r = m }", "A | *->A k(), A->A r = m"),
        ("A.k() { T r = m() { return 1 } }", "A | *->A k(), A->A r:T = m(), A-->A 1"),
        ("A.k() { r = A.m() }", "A | *->A k(), A->A r = m()"),
        ("r = A->A.m()", "A | A->A r = m()"),
        ("Ret r = A.m()", "A | *->A m(), A-->* r : Ret"),
        ("const Ret r = A.m() { return x }", "A | *->A m(), A-->* x, A-->* r : Ret"),
        ("Ret r = new A()", "r:A | *->r:A «create», r:A-->* r : Ret"),
        // A creation of the participant it runs at replies nothing either.
        ("r = new B() { r = new B(2) }", "r:B | *->r:B «create», r:B->r:B «2», r:B-->* r"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
    // Without a reply or a block nothing is activated.
    let d = db("zenuml\nr = m()\n").unwrap();
    assert_eq!(d.messages.len(), 1);
}

/// The blanks of a signature with arguments, and a creation's label.
#[test]
fn signatures_are_spaced_as_mermaid_spaces_them() {
    for (body, drawn) in [
        ("A.m( 1 , 2 ; 3 . 4 (5) )", "A | *->A m(1,2;3.4(5))"),
        ("A.m(a = b,\n  \"c,  d\")", "A | *->A m(a = b,\"c,d\")"),
        ("A.m(a, b).n( c , d )", "A | *->A m(a,b).n(c,d)"),
        // Without arguments last, as written.
        ("A.m(a, b).n", "A | *->A m(a, b).n"),
        ("A->B: a , b", "A, B | A->>B a , b"),
        ("A.m() { return a , b }", "A | *->A m(), A-->* a , b"),
        ("new A( )", "A | *->A «create»"),
        ("new A(1 , f( 2 ))", "A | *->A «1,f(2)»"),
        // A shortcode is no emoji in a creation's arguments.
        ("new A([rocket] x)", "A | *->A «[rocket] x»"),
        ("A.m([rocket] x)", "A | *->A m(🚀 x)"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
}

/// Tags, a written `\n` and Markdown are drawn as written in conditions,
/// labels, dividers, group names, creations and messages to oneself, and
/// read in the other texts.
#[test]
fn texts_mermaid_draws_as_written() {
    let mut s = crate::EngineSession::new(crate::fonts::default());
    let mut render = |body: &str, config: &str| {
        let svg = s.render_svg(&format!("{config}zenuml\n{body}\n"), "z").unwrap();
        (svg, s.warnings().iter().map(|w| w.message.clone()).collect::<Vec<_>>())
    };
    let places = [
        ("A->A: ", ""),
        ("return ", ""),
        ("m(", ")"),
        ("new A(", ")"),
        ("if(", ") { A.m() }"),
        ("if(x) { A.m() } else if(", ") { A.m() }"),
        ("loop(", ") { A.m() }"),
        ("section(", ") { A.m() }"),
        ("try { A->B: x } catch(", ") { A->C: x }"),
        ("A.m()\n== ", " =="),
    ];
    for (before, after) in places {
        let (svg, warnings) = render(&format!("{before}<b>x</b><br>y\\nz{after}"), "");
        assert!(svg.contains("&lt;b&gt;x&lt;/b&gt;&lt;br&gt;y\\nz"), "{before}: {svg}");
        assert!(warnings.is_empty(), "{before}: {warnings:?}");
        let (svg, warnings) = render(&format!("{before}\"`**b**`\"{after}"), "");
        assert!(svg.contains("`**b**`"), "{before}: {svg}");
        assert!(warnings.is_empty(), "{before}: {warnings:?}");
        let always = "---\nconfig:\n  markdownAlwaysOn: true\n---\n";
        let (svg, _) = render(&format!("{before}**b**{after}"), always);
        assert!(svg.contains("**b**"), "{before}: {svg}");
        // Plain Markdown and undrawn tags warn as in other labels.
        let (_, warnings) = render(&format!("{before}**b** <div>x</div>{after}"), "");
        assert_eq!(warnings.len(), 2, "{before}: {warnings:?}");
    }
    // A name's escapes are read: its line break is a space here.
    let (svg, warnings) = render("group \"<b>x</b>\\nz\" { A }\ngroup \"\\\"`**b**`\\\"\" { B }", "");
    assert!(svg.contains("&lt;b&gt;x&lt;/b&gt; z") && svg.contains("`**b**`"), "{svg}");
    assert!(warnings.is_empty(), "{warnings:?}");
    for body in ["A.m(<b>x</b>)", "A.m() { return <b>x</b> }", "A->B: <b>x</b>", "ref(\"<b>x</b>\", A)"] {
        let (svg, _) = render(body, "");
        assert!(svg.contains("<tspan font-weight=\"700\">x</tspan>"), "{body}: {svg}");
    }
    // The `=` left at a divider's ends are not drawn.
    assert_eq!(outline("zenuml\nA.m()\n=== a == b ==="), "A | *->A m(), note a == b");
}

/// An escaped `\n` in a name breaks the line of a label that reads breaks.
#[test]
fn escaped_line_breaks_break_labels() {
    for (body, drawn) in [
        ("A.\"m\\nn\"", "A | *->A m<br/>n"),
        ("\"r\\ns\" = A.m()", "A | *->A m(), A-->* r<br/>s"),
        ("A.m() { return \"a\\nb\" }", "A | *->A m(), A-->* a<br/>b"),
        ("A as \"a\\nb\"\nA.m()", "A=a<br/>b | *->A m()"),
        ("A.m() { \"m\\nn\" }", "A | *->A m(), A->A m n"),
        ("if(a\n  b) { A.m() }", "A | alt a b, *->A m(), end"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
}

/// A stereotype runs to the first `>>` of its line, a `>` or a tag
/// included; a blank one is none.
#[test]
fn a_stereotype_ends_at_its_closing_brackets() {
    for (body, drawn) in [
        ("<<a > b>> A", "A=«a > b» A |"),
        ("<<a>b>> A <<b > c>> B", "A=«a>b» A, B=«b > c» B |"),
        ("<<a <b>x</b> c>> A", "A=«a <b>x</b> c» A |"),
        ("<< >> A", "A |"),
    ] {
        assert_eq!(outline(&format!("zenuml\n{body}")), drawn, "{body:?}");
    }
    // The first `>>` closes: one more `>` is left over.
    assert_eq!(failure("zenuml\n<<a <b>x</b>>> A"), Some((2, 14)));
    for source in ["zenuml\n<<>> A", "zenuml\n<<a> A", "zenuml\n<<a\n>> A"] {
        assert_eq!(failure(source), Some((2, 1)), "{source:?}");
    }
}

/// Each kind of recovery warns once, at its first place.
#[test]
fn recoveries_warn_where_the_text_is_unfinished() {
    let mut s = crate::EngineSession::new(crate::fonts::default());
    s.render_svg("zenuml\nA.m() {\n  opt\n  opt\n  B.n(x\n  B.", "z").unwrap();
    let found: Vec<_> = s
        .warnings()
        .iter()
        .map(|w| {
            (
                w.kind,
                w.location.map(|l| (l.line, l.column)),
                w.message.split(' ').take(4).collect::<Vec<_>>().join(" "),
            )
        })
        .collect();
    let ignored = crate::engine::WarningKind::IgnoredStatement;
    assert_eq!(
        found,
        [
            (ignored, Some((3, 6)), "a ZenUML fragment has".into()),
            (ignored, Some((5, 6)), "a ZenUML `(` is".into()),
            (ignored, Some((6, 5)), "a ZenUML call has".into()),
            (ignored, Some((2, 7)), "a ZenUML `{` is".into()),
        ]
    );
    s.render_svg("zenuml\nA.m() {\n  opt {\n    B.n(x)\n  }\n}", "z").unwrap();
    assert!(s.warnings().is_empty(), "{:?}", s.warnings());
}

/// `xorshift64*`: a seeded sequence, the same on every machine.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        usize::try_from(self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33).unwrap() % n
    }
}

const WHOLE: &str = "title Order flow\n@Actor User\n@Database DB as \"Orders DB\"\n<<service>> API #fff 120\n\
    group Backend #abc {\n  Billing\n  @Queue Jobs\n}\nUser->API: place \"it\"; API->DB: x\nAPI.create(order, 2) {\n  // check\n\
    \x20 ok = DB.insert(it's, \"a)\").then(x)\n  if (ok) {\n    Jobs->Billing: charge {id}\n    return \"id\" + 1\n\
    \x20 } else if (retry) {\n    API.again()\n  } else {\n    fail\n  }\n}\n/* a\n b */\ntry { r = new Repo(1) } catch (e) {\n\
    \x20 @return B->A: failed\n} finally { close() }\n== Phase 2 ==\nwhile (more) { A->B.next() }\npar { A.x(); B.y() }\n\
    @Starter(User)\nref(\"Shared\", A, B)\nframe [rocket] Go loop { C->new D() { E.f() } }\naccDescr { long\ntext }\nString y = await é.m()\n";

/// Cut, mutated and shuffled text parses or fails at a position, and never
/// panics; every prefix of a line of whole text is a diagram or an error.
#[test]
fn malformed_text_never_panics() {
    let check = |body: &str| {
        if let Err(e) = db(&format!("zenuml\n{body}")) {
            let failure = e.downcast_ref::<crate::diagnostics::ParseFailure>();
            assert!(failure.is_some_and(|f| !f.message.is_empty()), "{body:?}: {e:#}");
        }
    };
    assert!(db(&format!("zenuml\n{WHOLE}")).is_ok());
    for (cut, _) in WHOLE.char_indices() {
        check(&WHOLE[..cut]);
        check(&WHOLE[cut..]);
    }
    let tokens = [
        "{",
        "}",
        "(",
        ")",
        "\"",
        "'",
        "/*",
        "*/",
        "//",
        "\\",
        "->",
        "-->",
        "-",
        ".",
        ":",
        ";",
        "=",
        "==",
        "@",
        "@Starter(",
        "@return ",
        "<<",
        ">>",
        "[",
        "]",
        "#",
        "#fff;",
        "&lt;",
        "&",
        "$$",
        ",",
        "\n",
        " ",
        "as ",
        "new ",
        "if",
        "else",
        "try",
        "catch",
        "opt",
        "group ",
        "ref(",
        "return ",
        "title ",
        "await ",
        "1",
        "é",
        "🚀",
        "\u{0}",
    ];
    let whole: Vec<char> = WHOLE.chars().collect();
    let mut rng = Rng(0x5eed);
    for _ in 0..4000 {
        let start = rng.below(whole.len());
        let end = (start + 1 + rng.below(160)).min(whole.len());
        let mut parts: Vec<String> = whole[start..end].iter().map(char::to_string).collect();
        for _ in 0..=rng.below(4) {
            let at = rng.below(parts.len());
            match rng.below(3) {
                0 => parts[at].clear(),
                1 => parts[at] = tokens[rng.below(tokens.len())].into(),
                _ => parts[at].push_str(tokens[rng.below(tokens.len())]),
            }
        }
        check(&parts.concat());
        let soup: String = (0..rng.below(12)).map(|_| tokens[rng.below(tokens.len())]).collect();
        check(&soup);
    }
}

/// Long malformed text takes time in proportion to its length: scans that
/// start over at every statement would take minutes here.
#[test]
fn malformed_text_parses_in_linear_time() {
    let started = std::time::Instant::now();
    let config = json!({"maxTextSize": 1_000_000});
    let check = |source: String| {
        let read = crate::parse::from_source(|code, cfg| parse_db_with(code, &std::sync::Arc::new(cfg.clone())), &source, &config);
        // An error text in place of the source would be no sequence diagram.
        if let Err(e) = read {
            assert!(e.downcast_ref::<crate::diagnostics::ParseFailure>().is_some(), "{e:#}");
        }
    };
    for piece in [
        "if(\n",
        "A.m(\n",
        "A.m((\n",
        "A.m( 'x \"y\\\" ",
        "A.m(')\n",
        "opt\n",
        "/*",
        "/* */",
        "A.m(/*",
        "group {",
        "group {\n}\n",
        "const ",
        "title ",
        "A->B: x;",
        "A->B: &lt $$ ",
        "A->B: ;opt",
        "return \"\\\"",
        "== ",
        "new A()\n",
        "@Starter(A)\n",
        "A;",
        "[",
        "\"",
        "<<",
        "; ",
        "-",
        "a-",
        "A.",
        "{",
        "if(x) // c\n{",
        "opt // c\n{}",
    ] {
        check(format!("zenuml\n{}", piece.repeat(200_000 / piece.len())));
        check(format!("zenuml\nA->B: x\nif(\n{}", piece.repeat(200_000 / piece.len())));
    }
    let took = started.elapsed();
    assert!(took.as_secs() < 60, "{took:?}");
}

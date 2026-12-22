use super::*;

fn rules(input: &str, d: Dialect) -> Vec<Ast> {
    let parsed = parse(input, d).unwrap_or_else(|e| panic!("{}: {:?}", e.message, e.offset));
    parsed.rules.into_iter().map(|r| r.definition).collect()
}

#[test]
fn dialects() {
    let t = |v: &str| Ast::Terminal(v.into());
    let n = |v: &str| Ast::NonTerminal(v.into());
    assert_eq!(
        rules(
            "railroad-beta\ntitle \"T\"\nr = sequence(terminal(\"a\\tb\"), zeroOrMore(nonterminal('x'))); /* c */\n",
            Dialect::Ir
        ),
        [Ast::Sequence(vec![t("a\tb"), repetition(n("x"), 0.0)])]
    );
    assert_eq!(
        rules("railroad-abnf-beta\nr = 2*3 \"a\" / [b] %x41-5A ; note\n;\n", Dialect::Abnf),
        [Ast::Choice(vec![
            Ast::Repetition {
                element: Box::new(t("a")),
                min: 2.0,
                max: 3.0
            },
            Ast::Sequence(vec![Ast::Optional(Box::new(n("b"))), t("%x41-5A")]),
        ])]
    );
    assert_eq!(
        rules("railroad-ebnf-beta\nr ::= a, ? any ?, (* c *) b - \"x\" | {c}+ ;\n", Dialect::Ebnf),
        [Ast::Choice(vec![
            Ast::Sequence(vec![n("a"), Ast::Special("any".into()), Ast::Sequence(vec![n("b"), t("-"), t("x")]),]),
            repetition(repetition(n("c"), 0.0), 1.0),
        ])]
    );
    assert_eq!(
        rules("railroad-peg-beta\nr <- !\"a\" b* / . # c\n;\n", Dialect::Peg),
        [Ast::Choice(vec![
            Ast::Sequence(vec![Ast::Special("!\"a\"".into()), repetition(n("b"), 0.0)]),
            Ast::Special(".".into()),
        ])]
    );
    let p = parse("railroad-beta\ntitle \"A\\\"B\"\n", Dialect::Ir).unwrap();
    assert_eq!(p.common.title.as_deref(), Some("A\"B"));
}

#[test]
fn bare_headers() {
    for (input, d) in [
        ("railroad\nrailroad = terminal(\"a\");\n", Dialect::Ir),
        ("railroad-abnf\nrailroad = \"a\" ;\n", Dialect::Abnf),
        ("railroad-ebnf\nrailroad ::= \"a\" ;\n", Dialect::Ebnf),
        ("railroad-peg%% c\nrailroad <- \"a\" ;\n", Dialect::Peg),
    ] {
        let parsed = parse(input, d).unwrap_or_else(|e| panic!("{input:?}: {}: {:?}", e.message, e.offset));
        assert_eq!(parsed.rules[0].name, "railroad", "{input:?}");
    }
}

#[test]
fn errors() {
    for (input, d, offset) in [
        // An ABNF `;` followed by text is a comment.
        ("railroad-abnf-beta\nr = a ;x\n", Dialect::Abnf, 28),
        ("railroad-beta\nchoice = terminal(\"a\");\n", Dialect::Ir, 14),
        ("railroad-peg-beta\nr <- ;\n", Dialect::Peg, 23),
        ("railroadx\n", Dialect::Ir, 0),
        ("railroad-ebnf\n", Dialect::Ir, 0),
        ("railroad-beta\nrailroad = terminal(\"a\");\nrailroad\n", Dialect::Ir, 49),
    ] {
        let e = parse(input, d).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
    let deep = format!("railroad-peg-beta\nr <- {}a{} ;\n", "(".repeat(10_000), ")".repeat(10_000));
    let e = parse(&deep, Dialect::Peg).unwrap_err();
    assert!(e.message.contains("nested groups"), "{}", e.message);
}

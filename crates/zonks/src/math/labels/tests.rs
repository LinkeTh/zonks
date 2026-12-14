use super::*;

#[test]
fn independent_mathml_semantics() {
    // KaTeX's MathML for these sources, captured once.
    let capture: serde_json::Value = serde_json::from_str(include_str!("../../../fixtures/mathml-labels.json")).unwrap();
    for case in capture["cases"].as_array().unwrap() {
        let actual = render(case["tex"].as_str().unwrap()).unwrap();
        let expected = case["xml"].as_str().unwrap();
        let left = roxmltree::Document::parse(expected).unwrap();
        let right = roxmltree::Document::parse(&actual).unwrap();
        assert_eq!(left.descendants().count(), right.descendants().count(), "{}", case["name"]);
        for (a, b) in left.descendants().zip(right.descendants()) {
            assert_eq!(a.node_type(), b.node_type());
            assert_eq!(a.tag_name(), b.tag_name());
            assert_eq!(a.children().count(), b.children().count());
            assert_eq!(a.text(), b.text());
            assert_eq!(a.attributes().len(), b.attributes().len());
            for attr in a.attributes() {
                assert_eq!(b.attribute(attr.name()), Some(attr.value()));
            }
        }
    }
    assert!(render(r"\frac{x}{").is_err());
    assert!(render("").is_err());
}

#[test]
fn the_parser_bounds_its_recursion() {
    let nested = |e: &str| e.contains(&format!("Nested deeper than {MAX_MATH_NESTING}"));
    let error = |tex: &str| render(tex).err().map(|e| e.to_string()).unwrap_or_default();
    // Groups: the root expression, two levels per group and the atom.
    let deep = |n: usize| format!("{}x{}", "{".repeat(n), "}".repeat(n));
    let depth = (MAX_MATH_NESTING - 2) / 2;
    assert!(!nested(&error(&deep(depth))));
    assert!(nested(&error(&deep(depth + 1))), "{}", error(&deep(depth + 1)));
    // What a look at the source cannot see is bounded too: macro
    // expansion, style switches, `\bgroup`.
    for tex in [
        r"\def\f{\sqrt{\f}}\f".to_owned(),
        format!("{}x", r"\textstyle ".repeat(300)),
        format!("{}x{}", r"\bgroup ".repeat(250), r"\egroup ".repeat(250)),
    ] {
        assert!(nested(&error(&tex)), "{tex}: {}", error(&tex));
    }
    // Braces in a comment do not nest.
    assert!(render(&format!("{{x}} % {}\n", "{".repeat(200))).is_ok());
}

#[test]
fn labels_share_the_registry_but_keep_macros_local() {
    assert!(render(r"\gdef\zonkstest{x}\zonkstest").is_ok());
    assert!(render(r"\zonkstest").is_err());
}

/// [`MAX_MATHML_NODES`] holds the densest formulas found within
/// [`MAX_MATH_BYTES`] without macros; macro expansion goes beyond any
/// such bound and fails as a limit.
#[test]
fn the_node_bound_holds_dense_formulas_without_macros() {
    let nodes = |tex: &str| {
        let raw = katex::render_to_string(
            &katex::KatexContext::default(),
            tex,
            &katex::Settings::builder().display_mode(true).output(katex::OutputFormat::Mathml).build(),
        )
        .unwrap();
        Tree::parse_fragment_scripting(&raw, "body").nodes.len()
    };
    let groups = |unit: &str, per: usize| format!("{{{}}}", unit.repeat(per)).repeat(8);
    // Commutative diagram arrows: four nodes a byte (the densest found;
    // math layout refuses `CD`). Accented letters with primes in groups
    // of rows within math layout's bound: the densest it lays out.
    let cd = format!(r"\begin{{CD}}{}\end{{CD}}", "@=".repeat((MAX_MATH_BYTES - 23) / 2));
    let accents = groups("é'", 170);
    for tex in [&cd, &accents] {
        assert!(tex.len() <= MAX_MATH_BYTES);
        assert!(nodes(tex) > 10_000, "{}", nodes(tex));
        assert!(render(tex).is_ok(), "{tex}");
    }
    assert!(nodes(&cd) > 16_000, "{}", nodes(&cd));
    // A macro's body, expanded up to `max_expand` times.
    let amplified = format!(r"\def\a{{{}}}{}", "x".repeat(100), r"\a".repeat(400));
    let e = render(&amplified).unwrap_err();
    assert!(e.to_string().contains("math label tree exceeds native bound"), "{e}");
    assert_eq!(crate::diagnostics::describe(&e).limit, Some("math labels"));
}

/// `\def` bodies expanded `max_expand` times fail while KaTeX expands them,
/// as a limit of the input, before any MathML is built (jdi #260: about
/// 4,000,000 nodes and 1.6 s a label before the bound). So does a body that
/// pastes one long argument many times in a single expansion.
#[test]
fn macro_amplification_fails_while_expanding() {
    let long_body = format!(r"\def\a{{{}}}{}", "x".repeat(2000), r"\a".repeat(1000));
    let pasted = format!(r"\def\a#1{{{}}}\a{{{}}}", "#1".repeat(1000), "x".repeat(2000));
    for tex in [long_body, pasted] {
        assert!(tex.len() <= MAX_MATH_BYTES);
        let e = render(&tex).unwrap_err();
        assert!(
            e.to_string()
                .contains(&format!("Macro expansions produce more than {MAX_EXPANDED_TOKENS} tokens")),
            "{e}"
        );
        assert_eq!(crate::diagnostics::describe(&e).limit, Some("math labels"));
    }
}

/// [`MAX_EXPANDED_TOKENS`] holds the built-in macros that expand the most
/// within [`MAX_MATH_BYTES`] (each needs more than 32,768 tokens).
#[test]
fn the_expansion_bound_holds_dense_built_in_macros() {
    for unit in [r"\TeX ", r"\bmod ", r"{\bmod}", r"{\minuso}"] {
        let tex = unit.repeat(MAX_MATH_BYTES / unit.len());
        assert!(render(&tex).is_ok(), "{unit}");
    }
}

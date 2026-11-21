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

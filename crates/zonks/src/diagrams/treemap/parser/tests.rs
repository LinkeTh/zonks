use super::*;

fn db_of(input: &str) -> Result<Db> {
    let ast = parse(input).map_err(|e| anyhow::anyhow!("{} at {:?}", e.message, e.offset))?;
    db(ast, None, &serde_json::json!({}))
}

#[test]
fn rows() {
    let d =
        db_of("treemap-beta\n\"A\":::hot\n  \"B\" , 1,000.5:::hot\n  \"C\"\n    \"D\": 2\n\"E\": .\nclassDef hot fill:red,color:blue;\n").unwrap();
    let a = &d.root.children[0];
    let children = a.children.as_ref().unwrap();
    assert_eq!(children[0].value, Some(1000.5));
    assert_eq!(
        children[0].css_compiled_styles.as_deref(),
        Some(&["fill:red".to_owned(), "color:blue".to_owned()][..])
    );
    assert_eq!(children[1].children.as_ref().unwrap()[0].name, "D");
    assert!(d.root.children[1].value.unwrap().is_nan());
    assert_eq!(d.classes[0].id, "hot");
}

#[test]
fn errors() {
    for (input, offset) in [
        ("treemap\n\"A\": 1e5\n", 14),
        ("treemap\n\"A\" ::: x\n", 12),
        ("treemap\n\"A\": 1   \n", 18),
        ("tree\n", 0),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}

/// `CLASS_DEF` names have two or more characters; a shorter one leaves
/// `classDef` an `ID2` (a parse error in Mermaid too), named as such.
#[test]
fn one_character_class_names_fail_clearly() {
    for input in ["treemap\n\"A\": 1\nclassDef c\n", "treemap\nclassDef x color:red\n\"A\": 1\n"] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, input.find("classDef"), "{input:?}");
        assert!(e.message.contains("at least two characters"), "{}", e.message);
    }
    assert_eq!(db_of("treemap\n\"A\": 1\nclassDef cc\n").unwrap().classes[0].id, "cc");
}

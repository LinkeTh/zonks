use super::*;

#[test]
fn statements() {
    let ast = parse(
        "architecture-beta\ngroup api(cloud)[API]\nservice db(database)[\"A \\\"b\\\"\"] in api\nservice s \"txt\" [S]\njunction j in api\ndb{group}:L <-[reads]-> R:s\nalign row db s j\n",
    )
    .unwrap();
    assert_eq!(ast.groups[0].icon.as_deref(), Some("cloud"));
    assert_eq!(ast.services[0].title.as_deref(), Some("A \"b\""));
    assert_eq!(ast.services[1].icon_text.as_deref(), Some("txt"));
    let e = &ast.edges[0];
    assert!(e.lhs_group && e.lhs_into && e.rhs_into && !e.rhs_group);
    assert_eq!(e.title.as_deref(), Some("reads"));
    assert_eq!(ast.alignments[0].members, ["db", "s", "j"]);
}

#[test]
fn errors() {
    for (input, offset) in [
        // `B` is an `ARROW_DIRECTION` before `ID`, as in Mermaid.
        ("architecture-beta\nservice Bob\n", 26),
        ("architecture-beta\na:L - R:b\n", 24),
        ("architecture-beta\nalign row a\n", 29),
        ("architectures\n", 0),
        ("architecture-betax\n", 0),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}

#[test]
fn bare_header() {
    let ast = parse("architecture\nservice architecture(server)[A]\nservice db\narchitecture:R -- L:db\n").unwrap();
    assert_eq!(ast.services[0].id, "architecture");
    assert_eq!(ast.edges.len(), 1);
}

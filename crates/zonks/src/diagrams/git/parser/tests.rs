use super::*;

#[test]
fn statements() {
    let ast = parse(
        "gitGraph TB:\naccTitle: A\ncommit id: \"a\" \"msg\" tag: \"t\" type: HIGHLIGHT\nbranch feature/x-1 order: 2\nswitch main\nmerge \"feature/x-1\" id: \"m\" type: REVERSE\ncherry-pick id: \"a\" parent: \"p\"\n",
    )
    .unwrap();
    assert_eq!(ast.dir.as_deref(), Some("TB"));
    assert_eq!(ast.statements.len(), 5);
    match &ast.statements[0] {
        Statement::Commit { id, message, kind, .. } => {
            assert_eq!(id.as_deref(), Some("a"));
            assert_eq!(message.as_deref(), Some("msg"));
            assert_eq!(kind.as_deref(), Some("HIGHLIGHT"));
        }
        other => panic!("{other:?}"),
    }
    match &ast.statements[1] {
        Statement::Branch { name, order } => {
            assert_eq!(name, "feature/x-1");
            assert_eq!(*order, Some(2.0));
        }
        other => panic!("{other:?}"),
    }
}

/// Long inputs parse in linear time (no recursion per token).
#[test]
fn long_inputs() {
    let text = format!("gitGraph\n{}{}", "  commit\n".repeat(20_000), "\n".repeat(400_000));
    let start = std::time::Instant::now();
    assert_eq!(parse(&text).unwrap().statements.len(), 20_000);
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

#[test]
fn errors() {
    for (input, offset) in [
        ("gitGraph\nbranch 0x\n", 16),
        ("gitGraph LR\ncommit\n", 11),
        ("gitGraph\ncommit type: OTHER\n", 22),
        ("gitGraph\ncommits\n", 9),
        ("git\n", 0),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}

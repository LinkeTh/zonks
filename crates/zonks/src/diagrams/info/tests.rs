use super::*;

#[test]
fn grammar() {
    for ok in [
        "info\n",
        "\n info showInfo\n",
        "info\nshowInfo\n\ntitle T\naccTitle: a\naccDescr {\nx\n}\n",
        "info %% c\n",
        "info title a\n",
    ] {
        assert!(parse(ok).is_ok(), "{ok:?}");
    }
    for (bad, offset) in [("info x\n", 5), ("information\n", 0), ("info\ntitle a\nshowInfo\n", 13)] {
        let e = parse(bad).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{bad:?}: {}", e.message);
    }
}

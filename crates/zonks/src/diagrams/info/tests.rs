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

#[test]
fn draws_the_dragon_and_both_versions() {
    let mut session = crate::EngineSession::new(crate::fonts::default());
    session.initialize(None);
    let svg = session.render_svg("info\n", "i").unwrap();
    assert!(svg.contains("href=\"data:image/png;base64,iVBOR"), "{svg}");
    assert!(svg.contains(&format!(">zonks {}</text>", env!("CARGO_PKG_VERSION"))), "{svg}");
    assert!(svg.contains(">Mermaid syntax 12.4.1</text>"), "{svg}");
}

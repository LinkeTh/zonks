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
    assert!(svg.contains(">Mermaid syntax 13.0.0</text>"), "{svg}");
}

#[test]
fn info_and_error_write_mermaid_13s_structure() {
    let mut session = crate::EngineSession::new(crate::fonts::default());
    session.initialize(None);
    session.set_embed_fonts(false);
    let svg = session.render_svg("info\n", "i").unwrap();
    assert!(!svg.contains("<style"), "{svg}");
    assert!(
        svg.contains(r##"class="mermaid mermaid-info" role="img" aria-roledescription="info""##),
        "{svg}"
    );
    assert!(svg.contains(r##" fill="#333""##), "{svg}");
    let svg = session.render_svg("error\n", "e").unwrap();
    assert!(
        svg.contains(r##"<circle class="error-icon" cx="180" cy="36" r="22" fill="#552222"></circle>"##),
        "{svg}"
    );
    assert!(
        svg.contains(r##"<text class="error-text" x="212" y="96" font-size="36" fill="#552222" stroke="#552222">"##),
        "{svg}"
    );
    // The render id `id` leaves the root without an id: the stylesheet's
    // rules, scoped by it, reached nothing.
    let svg = session.render_svg("error\n", "id").unwrap();
    assert!(!svg.contains("#552222") && !svg.contains(r##" fill="#333""##), "{svg}");
}

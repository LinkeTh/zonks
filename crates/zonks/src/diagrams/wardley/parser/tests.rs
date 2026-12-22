use super::*;

#[test]
fn statements() {
    let ast = parse(
        "wardley-beta\ntitle T\nsize [800, 600]\nevolution Genesis @ 0.25 / Concept -> \"Custom\" -> Product\nanchor User [0.9, 0.5]\ncomponent Cup of Tea [0.8, 0.6] label [-10, 5] (build) (inertia)\nUser +> -.-> Cup of Tea ; serves\npipeline Cup of Tea {\n  component Kettle [0.3] label [1, 2]\n}\nnotebook \"x\" [0.1, 0.2]\n",
    );
    // `notebook` lexes as `note` and `book`, as in Mermaid.
    let e = ast.unwrap_err();
    assert_eq!(e.offset, Some(282), "{}", e.message);
    let ast = parse(
        "wardley-beta\ntitle T\nsize [800, 600]\nevolution Genesis @ 0.25 / Concept -> \"Custom\" -> Product\nanchor User [0.9, 0.5]\ncomponent Cup of Tea [0.8, 0.6] label [-10, 5] (build) (inertia)\nUser +> -.-> Cup of Tea ; serves\npipeline Cup of Tea {\n  component Kettle [0.3] label [1, 2]\n}\n",
    )
    .unwrap();
    assert_eq!(ast.size, Some((800.0, 600.0)));
    let stages = ast.evolution.as_ref().unwrap();
    assert_eq!(stages[0].second_name.as_deref(), Some("Concept"));
    assert_eq!(stages[1].name, "Custom");
    let c = &ast.components[0];
    assert_eq!(c.name, "Cup of Tea");
    assert_eq!(c.label.map(|l| l.x), Some(-10.0));
    assert_eq!(c.strategy.as_deref(), Some("build"));
    assert!(c.inertia);
    let l = &ast.links[0];
    assert_eq!(l.from_port.as_deref(), Some("+>"));
    assert_eq!(l.arrow.as_deref(), Some("-.->"));
    assert_eq!(l.label.as_deref(), Some("serves"));
    assert_eq!(ast.pipelines[0].components[0].name, "Kettle");
}

#[test]
fn bare_header() {
    let ast = parse("wardley\ncomponent wardley [0.5, 0.5]\n").unwrap();
    assert_eq!(ast.components[0].name, "wardley");
}

#[test]
fn errors() {
    for (input, offset) in [
        ("wardley-beta\nanchor A [1, 2]\n", 23),
        ("wardley-beta\nsize [1.5, 2]\n", 19),
        ("wardley-beta\nevolution A\n", 24),
        ("wardleyx\n", 0),
        ("wardley-x\n", 0),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}

#[test]
fn links_between_coinciding_components_fail() {
    for source in [
        "wardley-beta\ncomponent A [0.5, 0.5]\ncomponent B [0.5, 0.5]\nA -> B\n",
        "wardley-beta\ncomponent A [0.5, 0.5]\nA -> A\n",
    ] {
        let mut s = crate::engine::EngineSession::new(crate::fonts::default());
        let e = s.render_svg(source, "m").unwrap_err();
        assert!(format!("{e:?}").contains("share a position"), "{e:?}");
    }
}

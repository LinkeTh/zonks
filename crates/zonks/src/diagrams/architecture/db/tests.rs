use crate::engine::WarningKind;

fn render(source: &str) -> (Result<String, crate::RenderError>, Vec<crate::engine::Warning>) {
    crate::engine::collect_warnings(|| crate::render(source, "arch"))
}

/// D504: two edges with one ordered pair both draw (v12's cytoscape failed on the
/// second `a-b` element), on separate routes.
#[test]
fn repeated_edges_between_one_pair_draw_apart() {
    let (svg, _) = render("architecture-beta\n  service a\n  service b\n  a:R --> L:b\n  a:R --> L:b\n");
    let svg = svg.unwrap();
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let paths: Vec<_> = xml
        .descendants()
        .filter(|n| n.attribute("class") == Some("edge"))
        .map(|n| (n.attribute("data-id").unwrap().to_owned(), n.attribute("d").unwrap().to_owned()))
        .collect();
    assert_eq!(paths.len(), 2);
    assert_eq!((paths[0].0.as_str(), paths[1].0.as_str()), ("L_a_b_0", "L_a_b_1"));
    assert_ne!(paths[0].1, paths[1].1);
    // An id that equals an edge's `lhs-rhs` stem no longer collides either.
    assert!(
        render("architecture-beta\n  service a\n  service b\n  service a-b\n  a:R -- L:b\n")
            .0
            .is_ok()
    );
}

/// D504: an edge end that names a group fails with v13's message, not v12's `TypeError`.
#[test]
fn an_edge_end_naming_a_group_reports_it() {
    for (edge, side) in [("g:R --> L:a", "left"), ("a:R --> L:g", "right")] {
        let source = format!("architecture-beta\n  group g\n  service a\n  service b in g\n  {edge}\n");
        let err = render(&source).0.unwrap_err().to_string();
        assert!(
            err.contains(&format!(
                "The {side}-hand id [g] is a group. Add {{group}} to a service inside it instead."
            )),
            "{err}"
        );
    }
}

/// D504: `{group}` on an end in no group is ignored with one warning naming every such end.
#[test]
fn group_modifier_on_an_ungrouped_end_is_ignored_with_a_warning() {
    let parse = |source: &str| {
        crate::engine::collect_warnings(|| {
            crate::parse::from_source(super::super::parse_db_with, source, &serde_json::json!({}))
                .unwrap()
                .1
        })
    };
    let (db, warnings) =
        parse("architecture-beta\n  group g\n  service a\n  service c\n  service b in g\n  a{group}:R --> L:b{group}\n  c{group}:B -- T:b\n");
    assert!(!db.edges[0].lhs_group && db.edges[0].rhs_group && !db.edges[1].lhs_group);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let w = &warnings[0];
    assert_eq!(w.kind, WarningKind::ConflictingConstraint);
    assert!(
        w.message.starts_with("`{group}` after `a` is ignored") && w.message.contains("`{group}` after `c` is ignored"),
        "{}",
        w.message
    );
    assert_eq!(w.location.map(|l| (l.line, l.column)), Some((6, 4)));
    let (_, none) = parse("architecture-beta\n  group g\n  group h\n  service a in h\n  service b in g\n  a{group}:R --> L:b{group}\n");
    assert!(none.is_empty(), "{none:?}");
}

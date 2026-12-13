use super::super::{Db, parse_db_with};

fn db(source: &str) -> anyhow::Result<Db<'static>> {
    crate::parse::from_source(parse_db_with, source, Box::leak(Box::new(serde_json::json!({}))))
}

#[test]
fn statements() {
    let d = db("quadrantChart\n  title  Reach %% c\nx-axis Low --> High\ny-axis a -->\n\
         quadrant-1 \"We should\" expand\nclassDef c1 color: #109060, radius : 10\n\
         A:::c1: [0.3, 0.6] radius: 12\nB : [ 1 ,0.25 ]\n")
    .unwrap();
    assert_eq!(d.title, "Reach %% c");
    assert_eq!((d.x_left.as_str(), d.x_right.as_str()), ("Low", "High"));
    assert_eq!(d.y_bottom, "a ⟶");
    assert_eq!(d.quadrants[0], "We should expand");
    assert_eq!(d.classes[0].1.radius, Some(10.0));
    // `addPoints` prepends.
    assert_eq!(d.points[0].text, "B");
    assert_eq!((d.points[1].x, d.points[1].styles.radius), (0.3, Some(12.0)));
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("quadrantChart\nx-axis\ta\n", 2, 7),
        ("quadrantChart\nA: [1.0, 0.3]\n", 2, 6),
        ("quadrantChart\nquadrant-1 a\"b\"\n", 2, 13),
        ("quadrantChart\naccDescr {\n abc\n", 3, 5),
        ("quadrantChart\nA: [0.1, 0.2] size: 3\n", 2, 1),
        ("quadrant\n", 1, 1),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

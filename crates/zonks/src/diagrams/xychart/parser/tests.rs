use super::super::db::{Axis, XyDb};
use super::super::parse_db_with;

fn db(source: &str) -> anyhow::Result<XyDb<'static>> {
    let cfg = crate::config::Resolved::render(&crate::config::ConfigState::new(), source)
        .map_err(anyhow::Error::msg)?
        .config;
    crate::parse::from_source(parse_db_with, source, Box::leak(Box::new(cfg)))
}

#[test]
fn statements() {
    let d = db("xychart horizontal\ntitle Sales Q1\nx-axis [jan, \"feb 2\"] \
         \ny-axis \"Revenue\" 0 --> 10\nline [1, -2.5 \"low\"]; bar b [3, .5]\n")
    .unwrap();
    assert!(d.horizontal);
    // Blanks between the tokens of a text are one space (Mermaid 13).
    assert_eq!(d.title, "Sales Q1");
    let Axis::Band { categories, .. } = &d.x_axis else {
        panic!("{:?}", d.x_axis)
    };
    assert_eq!(categories, &["jan", "feb 2"]);
    assert!(matches!(d.y_axis, Axis::Linear { min: 0.0, max: 10.0, .. }));
    assert_eq!(d.plots.len(), 2);
    assert_eq!(d.plots[0].data[1], ("feb 2".to_owned(), -2.5));
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("xychart\nx-axis Year 2020\n", 2, 17),
        ("xychart\nline [1, a]\n", 2, 10),
        ("xychart\nbar [1 2]\n", 2, 8),
        ("xychart\n`x`\n", 2, 1),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

#[test]
fn line_and_bar_series_share_the_palette_order() {
    use super::super::db::PlotKind;
    let d = db("---\nconfig:\n  themeVariables:\n    xyChart:\n      plotColorPalette: 'red, blue'\n---\nxychart\nline [1]\nbar [2]\nline [3]\n")
        .unwrap();
    let colors: Vec<_> = d
        .plots
        .iter()
        .map(|p| match &p.kind {
            PlotKind::Line { stroke_fill, .. } => stroke_fill.as_str(),
            PlotKind::Bar { fill } => fill.as_str(),
        })
        .collect();
    assert_eq!(colors, ["red", "blue", "red"]);
}

#[test]
fn blanks_inside_unquoted_text_are_one_space() {
    let d = db("xychart\ntitle   Sales   Report  \nx-axis [jan feb, janfeb, a+b, a + b]\nbar [1, 2, 3, 4]\n").unwrap();
    assert_eq!(d.title, "Sales Report");
    let Axis::Band { categories, .. } = &d.x_axis else {
        panic!("{:?}", d.x_axis)
    };
    assert_eq!(categories, &["jan feb", "janfeb", "a+b", "a + b"]);
    // A line break after a blank is one of the blanks; without a blank it
    // ends the statement.
    let d = db("xychart\ntitle Sales \nReport\nbar [1]\n").unwrap();
    assert_eq!(d.title, "Sales Report");
    let d = db("xychart\ntitle Sales\nbar [1]\n").unwrap();
    assert_eq!(d.title, "Sales");
}

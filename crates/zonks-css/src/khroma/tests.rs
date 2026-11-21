use super::*;

#[test]
fn known_khroma_results() {
    // Values from Mermaid's default theme.
    assert_eq!(adjust("#ECECFF", &[('h', -160.0)]).unwrap(), "hsl(80, 100%, 96.2745098039%)");
    assert_eq!(invert("#ECECFF", 100.0).unwrap(), "#131300");
    assert_eq!(darken("#ECECFF", 10.0).unwrap(), "hsl(240, 100%, 86.2745098039%)");
    assert_eq!(lighten("white", 0.0).unwrap(), "#ffffff");
    assert!(!is_dark("#ECECFF").unwrap());
    assert!(is_dark("#333").unwrap());
    assert_eq!(rgba("#ffffff", 0.5).unwrap(), "rgba(255, 255, 255, 0.5)");
    assert_eq!(
        adjust("hsl(80, 100%, 96.2745098039%)", &[('s', -40.0), ('l', -10.0)]).unwrap(),
        "hsl(80, 60%, 86.2745098039%)"
    );
    assert_eq!(invert("hsl(240, 100%, 46.2745098039%)", 100.0).unwrap(), "rgb(255, 255, 19.0000000001)");
    assert_eq!(darken("red", 300.0).unwrap(), "hsl(0, 100%, 0%)");
    assert_eq!(adjust("#fff", &[('h', 30.0), ('l', -5.0)]).unwrap(), "hsl(30, 0%, 95%)");
    assert_eq!(rgba("rgb(1.5, 2, 3)", 0.25).unwrap(), "rgba(1.5, 2, 3, 0.25)");
    assert!(parse("nonsense").is_err());
}

/// khroma 2.1.0's `transparentize` (Mermaid's hand-drawn Venn fills).
#[test]
fn transparentize_follows_khroma() {
    for (color, amount, expected) in [
        ("#ECECFF", 0.7, "rgba(236, 236, 255, 0.3)"),
        (
            "hsl(240, 100%, 96.2745098039%)",
            0.7,
            "hsla(240, 100%, 96.2745098039%, 0.30000000000000004)",
        ),
        ("red", 0.3, "rgba(255, 0, 0, 0.7)"),
        ("#ff000080", 0.3, "rgba(255, 0, 0, 0.2019607843)"),
        ("rgba(10, 20, 30, 0.5)", 0.7, "rgba(10, 20, 30, 0)"),
    ] {
        assert_eq!(transparentize(color, amount).unwrap(), expected, "{color}");
    }
}

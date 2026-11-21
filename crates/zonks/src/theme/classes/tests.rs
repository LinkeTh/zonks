use super::*;

#[test]
fn flowchart_class_rules_keep_the_declarations_a_browser_keeps() {
    let class = ClassDef {
        id: "a".into(),
        styles: ["fill:#bbf", "stroke:#f66", "stroke-width:2px", "color:White", "stroke-dasharray: 5 5"]
            .map(String::from)
            .into(),
        text_styles: vec!["color:White".into()],
    };
    let body = "fill:#bbf!important;stroke:#f66!important;stroke-width:2px!important;color:White!important;stroke-dasharray:5 5!important;";
    assert_eq!(
        class_rules(&[class]).unwrap(),
        [
            (".a > *".to_owned(), body.to_owned()),
            (".a span".to_owned(), body.to_owned()),
            (".a tspan".to_owned(), "fill:White!important;".to_owned()),
        ]
    );
}

#[test]
fn text_color_none_paints_labels() {
    let class = ClassDef {
        id: "a".into(),
        styles: vec!["color:none".into()],
        text_styles: vec!["color:none".into()],
    };
    // A browser drops `color:none` from the span Mermaid's HTML label has.
    let html = class_rules(&[class]).unwrap();
    assert!(html.iter().all(|(_, body)| body.is_empty()), "{html:?}");
}

#[test]
fn unsupported_class_styles_fail_explicitly() {
    for styles in [
        vec!["fill:url(#x)".to_string()],
        vec!["fill:#12".into()],
        vec!["transform:scale(2)".into()],
        vec!["fill:red !important x".into()],
    ] {
        assert!(declaration_block(&styles).is_err(), "{styles:?}");
    }
    for dashes in ["5,,5", ",5", "5,", "5 ,"] {
        assert!(!dasharray(dashes), "{dashes}");
    }
    assert!(dasharray("5 , 3 2"));
    // Only CSS white space separates: U+00A0 is part of the value.
    for dashes in ["5\u{a0}3", "5\u{a0},3", "5\u{2003}3"] {
        assert!(!dasharray(dashes), "{dashes:?}");
    }
    for styles in ["stroke-dasharray:5\u{a0}3", "fill:red\u{a0}", "stroke:\u{1}red"] {
        assert!(declaration_block(&[styles.to_string()]).is_err(), "{styles:?}");
        assert!(serialize_inline_style(styles).is_err(), "{styles:?}");
    }
    let invalid = ClassDef {
        id: "1x".into(),
        styles: vec!["fill:red".into()],
        text_styles: vec![],
    };
    assert!(class_rules(&[invalid]).is_err());
}

#[test]
fn semicolons_end_the_important_declaration() {
    let styles = ["fill:red".to_string(), "stroke:#FFD600;".into()];
    assert_eq!(declaration_block(&styles).unwrap(), "fill:red!important;stroke:#FFD600;");
}

#[test]
fn duplicates_keep_the_last_and_unknown_properties_drop() {
    let block = declaration_block(&["fill:red".into(), "radius:4".into(), "stroke:blue".into(), "fill:#000".into()]).unwrap();
    assert_eq!(block, "stroke:blue!important;fill:#000!important;");
}

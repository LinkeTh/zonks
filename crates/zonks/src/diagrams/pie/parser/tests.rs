use super::*;

#[test]
fn sections_titles_and_numbers() {
    let ast = parse("pie showData title Pets\n\"Dogs\" : 386\n'Cats': 85.5\n\n accTitle: t\n").unwrap();
    assert!(ast.show_data);
    assert_eq!(ast.common.title.as_deref(), Some("Pets"));
    assert_eq!(ast.common.acc_title.as_deref(), Some("t"));
    assert_eq!(ast.sections, [("Dogs".to_owned(), 386.0), ("Cats".to_owned(), 85.5)]);
}

#[test]
fn errors_name_the_position() {
    for (input, offset) in [
        ("pie\n\"a\" 1\n", 8),
        ("pie\n\"a\": 1.2.3\n", 9),
        ("pie\n\"a\": 007\n", 10),
        ("pies\n", 0),
        ("pie\n\"a\": 1 2\n", 11),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}

use super::*;

fn kinds(text: &str) -> Vec<Kind> {
    tokenize(text).unwrap().iter().map(|t| t.kind).collect()
}

#[test]
fn longer_alternatives_and_order_follow_chevrotain() {
    use Kind::*;
    assert_eq!(kinds("actor actors"), [Actor, Identifier]);
    assert_eq!(kinds("1mg 1.5px"), [Identifier, Number]);
    assert_eq!(kinds("end-x"), [End, Dash, Identifier]);
    assert_eq!(kinds("a-b x-->y"), [CssIdentifier, BackwardCross, LabelPunctuation, Identifier]);
    assert_eq!(kinds("A ..> :include"), [Identifier, DependencyArrow, Colon, Include]);
    assert_eq!(
        kinds("a <<s t>> :::c"),
        [Identifier, StereotypeStart, StereotypeText, StereotypeEnd, ClassSeparator, Identifier]
    );
    assert_eq!(kinds("json j @ {\"a\": \"}\"}"), [JsonDeclarationStart, JsonObjectLiteral]);
    assert_eq!(kinds("  %% c\na %% d"), [Comment, NewLine, Identifier, Percent, Percent, Identifier]);
}

#[test]
fn unexpected_characters_report_the_skipped_run() {
    let e = tokenize("usecase-beta\n a \"b").unwrap_err();
    assert_eq!(
        (e.message.as_str(), e.offset),
        (
            "Error lexing usecase diagram: unexpected character ->\"<-, skipped 1 characters",
            Some(16)
        )
    );
}

use super::*;

/// The segments of `text` between its break opportunities.
fn segments(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut start = 0;
    for at in opportunities(&chars).unwrap() {
        out.push(chars[start..at].iter().collect());
        start = at;
    }
    out.push(chars[start..].iter().collect());
    out
}

#[test]
fn breaks_follow_uax_14() {
    assert_eq!(segments("lined-rectangle shape"), ["lined-", "rectangle ", "shape"]);
    // Spaces stay with the segment before them; no break inside numbers
    // or before closing punctuation.
    assert_eq!(segments("a  b"), ["a  ", "b"]);
    assert_eq!(segments("12.5% (x)"), ["12.5% ", "(x)"]);
    // Ideographs break between each other.
    assert_eq!(segments("漢漢漢"), ["漢", "漢", "漢"]);
    assert_eq!(segments("a/b"), ["a/", "b"]);
    // Non-breaking spaces and word joiners keep words together.
    assert_eq!(segments("a\u{a0}b c"), ["a\u{a0}b ", "c"]);
    // Thai has no dictionary here: no break inside the word.
    assert_eq!(segments("สวัสดี"), ["สวัสดี"]);
    assert!(opportunities(&['a', '\u{ad}', 'b']).is_err());
    assert!(opportunities(&[]).unwrap().is_empty());
}
